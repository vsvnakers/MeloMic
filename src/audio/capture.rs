use anyhow::Result;
use ringbuf::traits::Producer;
use ringbuf::HeapProd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

/// Handle to a running background process-loopback capture thread.
pub struct ProcessCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ProcessCaptureHandle {
    pub fn stop(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ProcessCaptureHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Start capturing audio exclusively from `target_pid` (and its child process tree)
/// using Windows 10/11 native WASAPI Process Loopback.
///
/// Captured audio is automatically converted by Windows to our internal canonical
/// format (`48 kHz / Stereo / f32`) and pushed into `music_prod`.
#[cfg(windows)]
pub fn start_process_loopback(
    target_pid: u32,
    music_prod: HeapProd<f32>,
) -> Result<ProcessCaptureHandle> {
    use crate::audio::{INTERNAL_CHANNELS, INTERNAL_SAMPLE_RATE};
    use anyhow::{anyhow, Context};
    use std::mem::{size_of, ManuallyDrop};
    use std::sync::mpsc;
    use tracing::{error, info, warn};
    use windows::core::{implement, Interface, HRESULT};
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::Media::Audio::{
        ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
        IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl,
        IAudioCaptureClient, IAudioClient, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
        AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
        AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        WAVEFORMATEX,
    };
    use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, IAgileObject, IAgileObject_Impl, BLOB, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::Variant::VT_BLOB;
    use windows_core::PROPVARIANT;

    #[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
    struct ActivationHandler {
        tx: std::sync::Mutex<Option<mpsc::SyncSender<()>>>,
    }

    impl IAgileObject_Impl for ActivationHandler_Impl {}

    impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationHandler_Impl {
        fn ActivateCompleted(
            &self,
            _activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
        ) -> windows::core::Result<()> {
            if let Ok(mut guard) = self.tx.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
            Ok(())
        }
    }

    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);

    let thread = std::thread::Builder::new()
        .name(format!("melomic-loopback-{target_pid}"))
        .spawn(move || {
            let mut prod = music_prod;
            let run_result = (|| -> Result<()> {
                unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED)
                        .ok()
                        .context("CoInitializeEx failed")?;
                }

                // Ensure CoUninitialize runs even on early error returns.
                struct ComGuard;
                impl Drop for ComGuard {
                    fn drop(&mut self) {
                        unsafe { CoUninitialize() };
                    }
                }
                let _com_guard = ComGuard;

                let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
                    ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                    Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                        ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                            TargetProcessId: target_pid,
                            ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                        },
                    },
                };

                // Wrap in ManuallyDrop so Drop does NOT call PropVariantClear/CoTaskMemFree on stack memory.
                #[repr(C)]
                struct PropVariantBlobLayout {
                    vt: u16,
                    reserved1: u16,
                    reserved2: u16,
                    reserved3: u16,
                    blob: BLOB,
                }
                debug_assert!(size_of::<PropVariantBlobLayout>() <= size_of::<PROPVARIANT>());

                let mut prop_variant = ManuallyDrop::new(PROPVARIANT::new());
                unsafe {
                    let raw_ptr = (&mut *prop_variant as *mut PROPVARIANT)
                        .cast::<PropVariantBlobLayout>();
                    (*raw_ptr).vt = VT_BLOB.0;
                    (*raw_ptr).blob = BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS)
                            .cast::<u8>(),
                    };
                }

                let (act_tx, act_rx) = mpsc::sync_channel::<()>(1);
                let handler: IActivateAudioInterfaceCompletionHandler = ActivationHandler {
                    tx: std::sync::Mutex::new(Some(act_tx)),
                }
                .into();

                let async_op = unsafe {
                    ActivateAudioInterfaceAsync(
                        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                        &IAudioClient::IID,
                        Some(&*prop_variant),
                        &handler,
                    )
                    .context("ActivateAudioInterfaceAsync failed (requires Windows 10 Build 20348+ / Windows 11)")?
                };

                act_rx
                    .recv()
                    .map_err(|_| anyhow!("WASAPI activation callback channel closed"))?;

                let mut activate_hr = HRESULT(0);
                let mut activated_unknown = None;
                unsafe {
                    async_op
                        .GetActivateResult(&mut activate_hr, &mut activated_unknown)
                        .context("GetActivateResult failed")?;
                    activate_hr
                        .ok()
                        .context("Process loopback activation returned error HRESULT")?;
                }

                let audio_client: IAudioClient = activated_unknown
                    .ok_or_else(|| anyhow!("Activated IAudioClient interface was null"))?
                    .cast()
                    .context("Failed to cast activated interface to IAudioClient")?;

                // Process Loopback does NOT support GetMixFormat; pass our target format directly
                // and let Windows WASAPI handle sample-rate/channel conversion automatically.
                let block_align = INTERNAL_CHANNELS * (size_of::<f32>() as u16);
                let wave_format = WAVEFORMATEX {
                    wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
                    nChannels: INTERNAL_CHANNELS,
                    nSamplesPerSec: INTERNAL_SAMPLE_RATE,
                    nAvgBytesPerSec: INTERNAL_SAMPLE_RATE * block_align as u32,
                    nBlockAlign: block_align,
                    wBitsPerSample: 32,
                    cbSize: 0,
                };

                let stream_flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;

                // 20 ms buffer duration (in 100-nanosecond units)
                let buffer_duration_100ns = 200_000;

                unsafe {
                    audio_client
                        .Initialize(
                            AUDCLNT_SHAREMODE_SHARED,
                            stream_flags,
                            buffer_duration_100ns,
                            0,
                            &wave_format,
                            None,
                        )
                        .context("IAudioClient::Initialize failed for process loopback")?;
                }

                let sample_event = unsafe {
                    CreateEventW(None, false, false, None).context("CreateEventW failed")?
                };
                struct EventGuard(windows::Win32::Foundation::HANDLE);
                impl Drop for EventGuard {
                    fn drop(&mut self) {
                        unsafe {
                            let _ = CloseHandle(self.0);
                        }
                    }
                }
                let _event_guard = EventGuard(sample_event);

                unsafe {
                    audio_client
                        .SetEventHandle(sample_event)
                        .context("IAudioClient::SetEventHandle failed")?;
                }

                let capture_client: IAudioCaptureClient = unsafe {
                    audio_client
                        .GetService()
                        .context("IAudioClient::GetService<IAudioCaptureClient> failed")?
                };

                unsafe {
                    audio_client
                        .Start()
                        .context("IAudioClient::Start failed")?;
                }

                info!(
                    target_pid,
                    sample_rate = INTERNAL_SAMPLE_RATE,
                    channels = INTERNAL_CHANNELS,
                    "WASAPI Process Loopback capture started"
                );
                let _ = ready_tx.send(Ok(()));

                let mut silent_buf = vec![0.0f32; 4096];

                while !stop_clone.load(Ordering::Relaxed) {
                    let wait = unsafe { WaitForSingleObject(sample_event, 50) };
                    if wait != WAIT_OBJECT_0 {
                        continue;
                    }

                    loop {
                        let packet_frames = unsafe {
                            match capture_client.GetNextPacketSize() {
                                Ok(n) => n,
                                Err(e) => {
                                    warn!("GetNextPacketSize error: {e:?}");
                                    break;
                                }
                            }
                        };
                        if packet_frames == 0 {
                            break;
                        }

                        let mut data_ptr = std::ptr::null_mut();
                        let mut frames_available = 0u32;
                        let mut flags = 0u32;

                        unsafe {
                            if let Err(e) = capture_client.GetBuffer(
                                &mut data_ptr,
                                &mut frames_available,
                                &mut flags,
                                None,
                                None,
                            ) {
                                warn!("IAudioCaptureClient::GetBuffer error: {e:?}");
                                break;
                            }

                            let sample_count =
                                (frames_available as usize) * (INTERNAL_CHANNELS as usize);
                            if (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0
                                || data_ptr.is_null()
                            {
                                if silent_buf.len() < sample_count {
                                    silent_buf.resize(sample_count, 0.0);
                                }
                                let _ = prod.push_slice(&silent_buf[..sample_count]);
                            } else {
                                let samples =
                                    std::slice::from_raw_parts(data_ptr as *const f32, sample_count);
                                let _ = prod.push_slice(samples);
                            }

                            let _ = capture_client.ReleaseBuffer(frames_available);
                        }
                    }
                }

                unsafe {
                    let _ = audio_client.Stop();
                }
                info!(target_pid, "WASAPI Process Loopback capture stopped");
                Ok(())
            })();

            if let Err(err) = run_result {
                error!("Process loopback capture failed: {err:#}");
                let _ = ready_tx.send(Err(err));
            }
        })
        .context("Failed to spawn WASAPI capture thread")?;

    match ready_rx.recv() {
        Ok(Ok(())) => Ok(ProcessCaptureHandle {
            stop_flag,
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(anyhow!("Capture thread exited unexpectedly before startup"))
        }
    }
}

#[cfg(not(windows))]
pub fn start_process_loopback(
    _target_pid: u32,
    _music_prod: HeapProd<f32>,
) -> Result<ProcessCaptureHandle> {
    anyhow::bail!("Process loopback capture is currently only implemented on Windows 10/11")
}
