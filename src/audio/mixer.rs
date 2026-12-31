use crate::config::{AudioLevels, SharedMixerState};

/// Real-time stereo mixer with speech-triggered music ducking and soft limiting.
#[derive(Debug)]
pub struct AudioMixer {
    sample_rate: f32,
    /// Current smoothed ducking multiplier in [ducking_ratio, 1.0].
    duck_gain: f32,
    /// Remaining hold frames before music fades back up after speech stops.
    hold_frames_remaining: u32,
}

impl AudioMixer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1) as f32,
            duck_gain: 1.0,
            hold_frames_remaining: 0,
        }
    }

    /// Soft-clipping limiter to avoid harsh digital distortion when mic + music sum > 1.0.
    #[inline]
    fn soft_limit(x: f32) -> f32 {
        if x.abs() <= 0.85 {
            x
        } else {
            x.tanh()
        }
    }

    /// Mix `mic_stereo` and `music_stereo` into `out_stereo` (all interleaved stereo `f32`).
    ///
    /// Both inputs must have length >= `out_stereo.len()` (or will be treated as silence if shorter).
    pub fn process_block(
        &mut self,
        mic_stereo: &[f32],
        music_stereo: &[f32],
        out_stereo: &mut [f32],
        state: &SharedMixerState,
    ) {
        let frames = out_stereo.len() / 2;
        if frames == 0 {
            return;
        }

        let mic_gain = if state.mic_muted() {
            0.0
        } else {
            state.mic_gain()
        };
        let music_gain = if state.music_muted() {
            0.0
        } else {
            state.music_gain()
        };
        let ducking_enabled = state.ducking_enabled();
        let duck_threshold = state.ducking_threshold();
        let duck_ratio = state.ducking_ratio();
        let hold_frames = ((state.ducking_hold_ms() as f32 / 1000.0) * self.sample_rate) as u32;

        // 1. Measure mic RMS and peak for this block.
        let mut mic_sq_sum = 0.0f32;
        let mut mic_peak = 0.0f32;
        for f in 0..frames {
            let l = mic_stereo.get(f * 2).copied().unwrap_or(0.0) * mic_gain;
            let r = mic_stereo.get(f * 2 + 1).copied().unwrap_or(0.0) * mic_gain;
            let mono = 0.5 * (l + r);
            mic_sq_sum += mono * mono;
            mic_peak = mic_peak.max(l.abs()).max(r.abs());
        }
        let mic_rms = (mic_sq_sum / frames as f32).sqrt();

        // 2. Determine target ducking gain.
        let target_duck = if !ducking_enabled {
            self.hold_frames_remaining = 0;
            1.0
        } else if mic_rms >= duck_threshold {
            self.hold_frames_remaining = hold_frames;
            duck_ratio
        } else if self.hold_frames_remaining > 0 {
            self.hold_frames_remaining = self.hold_frames_remaining.saturating_sub(frames as u32);
            duck_ratio
        } else {
            1.0
        };

        // Per-sample exponential smoothing coefficients:
        // Attack (~20 ms): fast dip when speaking starts.
        // Release (~280 ms): smooth recovery when speaking stops.
        let attack_coeff = 1.0 - (-1.0 / (0.020 * self.sample_rate)).exp();
        let release_coeff = 1.0 - (-1.0 / (0.280 * self.sample_rate)).exp();

        let mut music_peak = 0.0f32;
        let mut output_peak = 0.0f32;

        for f in 0..frames {
            let coeff = if target_duck < self.duck_gain {
                attack_coeff
            } else {
                release_coeff
            };
            self.duck_gain += (target_duck - self.duck_gain) * coeff;

            let mic_l = mic_stereo.get(f * 2).copied().unwrap_or(0.0) * mic_gain;
            let mic_r = mic_stereo.get(f * 2 + 1).copied().unwrap_or(0.0) * mic_gain;

            let eff_music_gain = music_gain * self.duck_gain;
            let mus_l = music_stereo.get(f * 2).copied().unwrap_or(0.0) * eff_music_gain;
            let mus_r = music_stereo.get(f * 2 + 1).copied().unwrap_or(0.0) * eff_music_gain;

            music_peak = music_peak.max(mus_l.abs()).max(mus_r.abs());

            let out_l = Self::soft_limit(mic_l + mus_l);
            let out_r = Self::soft_limit(mic_r + mus_r);
            output_peak = output_peak.max(out_l.abs()).max(out_r.abs());

            out_stereo[f * 2] = out_l;
            out_stereo[f * 2 + 1] = out_r;
        }

        state.update_levels(AudioLevels {
            mic_peak,
            music_peak,
            output_peak,
            current_duck_gain: self.duck_gain,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MixerParams;

    #[test]
    fn ducking_reduces_music_when_speaking() {
        let params = MixerParams {
            mic_gain: 1.0,
            music_gain: 0.5,
            ducking_enabled: true,
            ducking_threshold: 0.05,
            ducking_ratio: 0.2,
            ducking_hold_ms: 100,
            ..Default::default()
        };
        let state = SharedMixerState::new(&params);
        let mut mixer = AudioMixer::new(48_000);

        // Simulate 100ms of loud speech + steady music.
        let frames = 4_800;
        let mic = vec![0.3f32; frames * 2];
        let music = vec![0.4f32; frames * 2];
        let mut out = vec![0.0f32; frames * 2];

        mixer.process_block(&mic, &music, &mut out, &state);
        let levels = state.levels();
        assert!(
            levels.current_duck_gain < 0.30,
            "expected duck gain to dip near 0.2, got {}",
            levels.current_duck_gain
        );
    }

    #[test]
    fn mute_music_passes_only_mic() {
        let params = MixerParams {
            mic_gain: 1.0,
            music_gain: 0.8,
            music_muted: true,
            ducking_enabled: false,
            ..Default::default()
        };
        let state = SharedMixerState::new(&params);
        let mut mixer = AudioMixer::new(48_000);

        let mic = vec![0.2f32; 128];
        let music = vec![0.9f32; 128];
        let mut out = vec![0.0f32; 128];

        mixer.process_block(&mic, &music, &mut out, &state);
        for &s in &out {
            assert!((s - 0.2).abs() < 1e-4, "expected 0.2, got {s}");
        }
    }
}
