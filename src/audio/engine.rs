use crate::audio::capture::{start_process_loopback, ProcessCaptureHandle};
use crate::audio::devices::{resolve_input_device, resolve_output_device};
use crate::audio::mixer::AudioMixer;
use crate::audio::resample::{write_stereo_to_channels, StereoResampler};
use crate::audio::{INTERNAL_CHANNELS, INTERNAL_SAMPLE_RATE};
use crate::config::{EngineConfig, SharedMixerState};
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;
use std::sync::Arc;
use tracing::{info, warn};

/// Summary of the active audio routing once started.
#[derive(Debug, Clone)]
pub struct RunningRouteInfo {
    pub target_pid: u32,
    pub target_app_name: Option<String>,
    pub mic_device_name: String,
    pub output_device_name: String,
}

/// Active MeloMic audio engine owning all real-time audio streams.
///
/// Dropping this handle cleanly stops process capture, microphone input, and virtual cable output.
pub struct MeloMicEngine {
    pub route: RunningRouteInfo,
    pub state: Arc<SharedMixerState>,
    _loopback: ProcessCaptureHandle,
    _mic_stream: Stream,
    _out_stream: Stream,
}

impl MeloMicEngine {
    /// Start the full audio pipeline:
    /// `[Target Music App (WASAPI Process Loopback)] + [Physical Mic] -> [Mixer + Ducking] -> [Virtual Cable]`
    pub fn start(config: EngineConfig) -> Result<Self> {
        let state = SharedMixerState::new(&config.mixer);

        // 1. Resolve physical microphone and virtual cable output.
        let (mic_dev, mic_name) = resolve_input_device(config.mic_device.as_deref())?;
        let (out_dev, out_name) = resolve_output_device(config.output_device.as_deref())?;

        // 2. Allocate lock-free SPSC ring buffers (~250 ms capacity at 48kHz stereo).
        let rb_samples = (INTERNAL_SAMPLE_RATE as usize) * (INTERNAL_CHANNELS as usize) / 4;
        let (mut mic_prod, mut mic_cons) = HeapRb::<f32>::new(rb_samples).split();
        let (music_prod, mut music_cons) = HeapRb::<f32>::new(rb_samples).split();

        // 3. Start WASAPI Process Loopback for the selected music app.
        let loopback = start_process_loopback(config.target_pid, music_prod)?;

        // 4. Start physical microphone input stream via cpal.
        let mic_supported = mic_dev
            .default_input_config()
            .context("Failed to query default microphone format")?;
        let mic_rate = mic_supported.sample_rate().0;
        let mic_channels = mic_supported.channels() as usize;
        let mic_fmt = mic_supported.sample_format();
        let mic_stream_cfg: StreamConfig = mic_supported.into();

        let err_fn = |err| warn!("Audio stream error: {err}");

        let mic_stream = match mic_fmt {
            SampleFormat::F32 => {
                let mut resampler = StereoResampler::new(mic_rate, mic_channels, INTERNAL_SAMPLE_RATE);
                let mut tmp = Vec::with_capacity(2048);
                mic_dev.build_input_stream(
                    &mic_stream_cfg,
                    move |data: &[f32], _| {
                        resampler.process(data, &mut tmp);
                        let _ = mic_prod.push_slice(&tmp);
                    },
                    err_fn,
                    None,
                )
            }
            SampleFormat::I16 => {
                let mut resampler = StereoResampler::new(mic_rate, mic_channels, INTERNAL_SAMPLE_RATE);
                let mut f32_in = Vec::with_capacity(2048);
                let mut tmp = Vec::with_capacity(2048);
                mic_dev.build_input_stream(
                    &mic_stream_cfg,
                    move |data: &[i16], _| {
                        f32_in.clear();
                        f32_in.extend(data.iter().map(|&s| s as f32 / i16::MAX as f32));
                        resampler.process(&f32_in, &mut tmp);
                        let _ = mic_prod.push_slice(&tmp);
                    },
                    err_fn,
                    None,
                )
            }
            SampleFormat::U16 => {
                let mut resampler = StereoResampler::new(mic_rate, mic_channels, INTERNAL_SAMPLE_RATE);
                let mut f32_in = Vec::with_capacity(2048);
                let mut tmp = Vec::with_capacity(2048);
                mic_dev.build_input_stream(
                    &mic_stream_cfg,
                    move |data: &[u16], _| {
                        f32_in.clear();
                        f32_in.extend(data.iter().map(|&s| (s as f32 / u16::MAX as f32) * 2.0 - 1.0));
                        resampler.process(&f32_in, &mut tmp);
                        let _ = mic_prod.push_slice(&tmp);
                    },
                    err_fn,
                    None,
                )
            }
            other => {
                return Err(anyhow!("Unsupported microphone sample format: {other:?}"));
            }
        }
        .context("Failed to build microphone input stream")?;

        // 5. Start virtual cable output stream via cpal.
        let out_supported = out_dev
            .default_output_config()
            .context("Failed to query default output device format")?;
        let out_rate = out_supported.sample_rate().0;
        let out_channels = out_supported.channels() as usize;
        let out_fmt = out_supported.sample_format();
        let out_stream_cfg: StreamConfig = out_supported.into();

        if out_rate != INTERNAL_SAMPLE_RATE {
            warn!(
                out_rate,
                expected = INTERNAL_SAMPLE_RATE,
                "Virtual cable output sample rate differs from 48kHz; prototype will still run \
                 with lightweight output resampling. Setting VB-Cable to 48000 Hz in Windows Sound \
                 settings is recommended for lowest latency."
            );
        }

        let state_cb = Arc::clone(&state);
        let mut mixer = AudioMixer::new(INTERNAL_SAMPLE_RATE);
        let mut out_resampler = StereoResampler::new(INTERNAL_SAMPLE_RATE, 2, out_rate);

        // Pre-allocated scratch buffers so the real-time callback avoids per-block heap churn.
        let mut mic_buf = vec![0.0f32; 4096];
        let mut music_buf = vec![0.0f32; 4096];
        let mut mixed_buf = vec![0.0f32; 4096];
        let mut resampled_out = Vec::<f32>::with_capacity(4096);

        let mut render_stereo_into = move |dst_frames: usize, target_stereo: &mut Vec<f32>| {
            let needed_internal_frames = if out_rate == INTERNAL_SAMPLE_RATE {
                dst_frames
            } else {
                ((dst_frames as f64) * (INTERNAL_SAMPLE_RATE as f64 / out_rate as f64)).ceil()
                    as usize
                    + 1
            };
            let needed_samples = needed_internal_frames * 2;

            if mic_buf.len() < needed_samples {
                mic_buf.resize(needed_samples, 0.0);
                music_buf.resize(needed_samples, 0.0);
                mixed_buf.resize(needed_samples, 0.0);
            }

            // Clock-drift / latency watermark protection:
            // If producer clocks run slightly faster than output, discard stale excess frames
            // so end-to-end latency stays snappy (~25–85 ms) even during multi-hour calls.
            let max_watermark = ((INTERNAL_SAMPLE_RATE as usize) * 2) * 85 / 1000;
            let target_watermark = ((INTERNAL_SAMPLE_RATE as usize) * 2) * 25 / 1000;
            if mic_cons.occupied_len() > max_watermark {
                let drop_count = (mic_cons.occupied_len() - target_watermark) & !1;
                let _ = mic_cons.skip(drop_count);
            }
            if music_cons.occupied_len() > max_watermark {
                let drop_count = (music_cons.occupied_len() - target_watermark) & !1;
                let _ = music_cons.skip(drop_count);
            }

            let mic_slice = &mut mic_buf[..needed_samples];
            let mic_read = mic_cons.pop_slice(mic_slice);
            mic_slice[mic_read..].fill(0.0);

            let music_slice = &mut music_buf[..needed_samples];
            let music_read = music_cons.pop_slice(music_slice);
            music_slice[music_read..].fill(0.0);

            let mix_slice = &mut mixed_buf[..needed_samples];
            mixer.process_block(mic_slice, music_slice, mix_slice, &state_cb);

            if out_rate == INTERNAL_SAMPLE_RATE {
                target_stereo.clear();
                target_stereo.extend_from_slice(mix_slice);
            } else {
                out_resampler.process(mix_slice, target_stereo);
            }
        };

        let out_stream = match out_fmt {
            SampleFormat::F32 => out_dev.build_output_stream(
                &out_stream_cfg,
                move |data: &mut [f32], _| {
                    let frames = data.len() / out_channels.max(1);
                    render_stereo_into(frames, &mut resampled_out);
                    for f in 0..frames {
                        let l = resampled_out.get(f * 2).copied().unwrap_or(0.0);
                        let r = resampled_out.get(f * 2 + 1).copied().unwrap_or(0.0);
                        let dst = &mut data[f * out_channels..(f + 1) * out_channels];
                        write_stereo_to_channels(l, r, dst);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => out_dev.build_output_stream(
                &out_stream_cfg,
                move |data: &mut [i16], _| {
                    let frames = data.len() / out_channels.max(1);
                    render_stereo_into(frames, &mut resampled_out);
                    let mut tmp_frame = [0.0f32; 8];
                    let ch = out_channels.min(8);
                    for f in 0..frames {
                        let l = resampled_out.get(f * 2).copied().unwrap_or(0.0);
                        let r = resampled_out.get(f * 2 + 1).copied().unwrap_or(0.0);
                        write_stereo_to_channels(l, r, &mut tmp_frame[..ch]);
                        let dst = &mut data[f * out_channels..(f + 1) * out_channels];
                        for c in 0..out_channels {
                            let sample = if c < ch { tmp_frame[c] } else { 0.0 };
                            dst[c] = (sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                        }
                    }
                },
                err_fn,
                None,
            ),
            other => {
                return Err(anyhow!("Unsupported output sample format: {other:?}"));
            }
        }
        .context("Failed to build output stream")?;

        mic_stream.play().context("Failed to start microphone stream")?;
        out_stream.play().context("Failed to start output stream")?;

        let route = RunningRouteInfo {
            target_pid: config.target_pid,
            target_app_name: config.target_app_name,
            mic_device_name: mic_name,
            output_device_name: out_name,
        };

        info!(
            target_pid = route.target_pid,
            mic = %route.mic_device_name,
            output = %route.output_device_name,
            "MeloMic audio engine is running"
        );

        Ok(Self {
            route,
            state,
            _loopback: loopback,
            _mic_stream: mic_stream,
            _out_stream: out_stream,
        })
    }
}
