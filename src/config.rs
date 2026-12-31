use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Persistent / initial engine configuration (serializable for future GUI/Tauri IPC).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineConfig {
    /// Target process ID to capture via WASAPI Process Loopback.
    pub target_pid: u32,
    /// Optional human-readable app name (for logging / UI display).
    pub target_app_name: Option<String>,
    /// Optional substring filter for physical microphone device name.
    /// `None` uses the system default input device.
    pub mic_device: Option<String>,
    /// Optional substring filter for virtual cable output device name.
    /// `None` auto-detects common virtual audio cables (e.g. "CABLE Input").
    pub output_device: Option<String>,
    /// Initial mixer parameters.
    pub mixer: MixerParams,
}

/// Snapshot of user-facing mixer parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MixerParams {
    /// Gain applied to physical microphone (0.0 ..= 2.0, default 1.0).
    pub mic_gain: f32,
    /// Gain applied to captured music sent to friends (0.0 ..= 2.0, default 0.30).
    pub music_gain: f32,
    /// Mute music feed to friends without pausing local playback.
    pub music_muted: bool,
    /// Mute microphone feed.
    pub mic_muted: bool,
    /// Enable automatic music ducking while speaking.
    pub ducking_enabled: bool,
    /// Microphone RMS threshold (linear, 0.0..1.0) above which ducking activates.
    pub ducking_threshold: f32,
    /// Multiplier applied to music volume while speaking (e.g. 0.25 = 25% of normal).
    pub ducking_ratio: f32,
    /// Hold time (ms) before music starts fading back up after speech ends.
    pub ducking_hold_ms: u32,
}

impl Default for MixerParams {
    fn default() -> Self {
        Self {
            mic_gain: 1.0,
            music_gain: 0.30,
            music_muted: false,
            mic_muted: false,
            ducking_enabled: true,
            ducking_threshold: 0.025, // roughly -32 dBFS
            ducking_ratio: 0.25,
            ducking_hold_ms: 350,
        }
    }
}

/// Lock-free atomic handle shared between UI/CLI threads and the real-time audio callback.
#[derive(Debug)]
pub struct SharedMixerState {
    mic_gain: AtomicU32,
    music_gain: AtomicU32,
    music_muted: AtomicBool,
    mic_muted: AtomicBool,
    ducking_enabled: AtomicBool,
    ducking_threshold: AtomicU32,
    ducking_ratio: AtomicU32,
    ducking_hold_ms: AtomicU32,

    // Real-time metering outputs (updated by audio callback, read by UI/CLI).
    mic_peak: AtomicU32,
    music_peak: AtomicU32,
    output_peak: AtomicU32,
    current_duck_gain: AtomicU32,
}

/// Snapshot of real-time audio levels for UI level meters.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AudioLevels {
    pub mic_peak: f32,
    pub music_peak: f32,
    pub output_peak: f32,
    pub current_duck_gain: f32,
}

impl SharedMixerState {
    pub fn new(params: &MixerParams) -> Arc<Self> {
        Arc::new(Self {
            mic_gain: AtomicU32::new(params.mic_gain.clamp(0.0, 2.0).to_bits()),
            music_gain: AtomicU32::new(params.music_gain.clamp(0.0, 2.0).to_bits()),
            music_muted: AtomicBool::new(params.music_muted),
            mic_muted: AtomicBool::new(params.mic_muted),
            ducking_enabled: AtomicBool::new(params.ducking_enabled),
            ducking_threshold: AtomicU32::new(params.ducking_threshold.clamp(0.001, 0.5).to_bits()),
            ducking_ratio: AtomicU32::new(params.ducking_ratio.clamp(0.05, 1.0).to_bits()),
            ducking_hold_ms: AtomicU32::new(params.ducking_hold_ms),
            mic_peak: AtomicU32::new(0.0f32.to_bits()),
            music_peak: AtomicU32::new(0.0f32.to_bits()),
            output_peak: AtomicU32::new(0.0f32.to_bits()),
            current_duck_gain: AtomicU32::new(1.0f32.to_bits()),
        })
    }

    pub fn mic_gain(&self) -> f32 {
        f32::from_bits(self.mic_gain.load(Ordering::Relaxed))
    }

    pub fn set_mic_gain(&self, gain: f32) {
        self.mic_gain
            .store(gain.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn music_gain(&self) -> f32 {
        f32::from_bits(self.music_gain.load(Ordering::Relaxed))
    }

    pub fn set_music_gain(&self, gain: f32) {
        self.music_gain
            .store(gain.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }

    pub fn music_muted(&self) -> bool {
        self.music_muted.load(Ordering::Relaxed)
    }

    pub fn set_music_muted(&self, muted: bool) {
        self.music_muted.store(muted, Ordering::Relaxed);
    }

    pub fn toggle_music_muted(&self) -> bool {
        let prev = self.music_muted.fetch_xor(true, Ordering::Relaxed);
        !prev
    }

    pub fn mic_muted(&self) -> bool {
        self.mic_muted.load(Ordering::Relaxed)
    }

    pub fn set_mic_muted(&self, muted: bool) {
        self.mic_muted.store(muted, Ordering::Relaxed);
    }

    pub fn ducking_enabled(&self) -> bool {
        self.ducking_enabled.load(Ordering::Relaxed)
    }

    pub fn set_ducking_enabled(&self, enabled: bool) {
        self.ducking_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn toggle_ducking(&self) -> bool {
        let prev = self.ducking_enabled.fetch_xor(true, Ordering::Relaxed);
        !prev
    }

    pub fn ducking_threshold(&self) -> f32 {
        f32::from_bits(self.ducking_threshold.load(Ordering::Relaxed))
    }

    pub fn set_ducking_threshold(&self, threshold: f32) {
        self.ducking_threshold
            .store(threshold.clamp(0.002, 0.30).to_bits(), Ordering::Relaxed);
    }

    pub fn ducking_ratio(&self) -> f32 {
        f32::from_bits(self.ducking_ratio.load(Ordering::Relaxed))
    }

    pub fn set_ducking_ratio(&self, ratio: f32) {
        self.ducking_ratio
            .store(ratio.clamp(0.05, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn ducking_hold_ms(&self) -> u32 {
        self.ducking_hold_ms.load(Ordering::Relaxed)
    }

    pub fn set_ducking_hold_ms(&self, hold_ms: u32) {
        self.ducking_hold_ms
            .store(hold_ms.clamp(50, 2000), Ordering::Relaxed);
    }

    pub fn update_levels(&self, levels: AudioLevels) {
        self.mic_peak
            .store(levels.mic_peak.to_bits(), Ordering::Relaxed);
        self.music_peak
            .store(levels.music_peak.to_bits(), Ordering::Relaxed);
        self.output_peak
            .store(levels.output_peak.to_bits(), Ordering::Relaxed);
        self.current_duck_gain
            .store(levels.current_duck_gain.to_bits(), Ordering::Relaxed);
    }

    pub fn levels(&self) -> AudioLevels {
        AudioLevels {
            mic_peak: f32::from_bits(self.mic_peak.load(Ordering::Relaxed)),
            music_peak: f32::from_bits(self.music_peak.load(Ordering::Relaxed)),
            output_peak: f32::from_bits(self.output_peak.load(Ordering::Relaxed)),
            current_duck_gain: f32::from_bits(self.current_duck_gain.load(Ordering::Relaxed)),
        }
    }

    pub fn snapshot_params(&self) -> MixerParams {
        MixerParams {
            mic_gain: self.mic_gain(),
            music_gain: self.music_gain(),
            music_muted: self.music_muted(),
            mic_muted: self.mic_muted(),
            ducking_enabled: self.ducking_enabled(),
            ducking_threshold: self.ducking_threshold(),
            ducking_ratio: self.ducking_ratio(),
            ducking_hold_ms: self.ducking_hold_ms(),
        }
    }
}

/// Persisted desktop UI preferences stored in `%APPDATA%\MeloMic\settings.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    pub last_app_exe: Option<String>,
    pub last_mic_device: Option<String>,
    pub last_output_device: Option<String>,
    pub mixer: MixerParams,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            last_app_exe: Some("cloudmusic.exe".to_string()),
            last_mic_device: None,
            last_output_device: None,
            mixer: MixerParams::default(),
        }
    }
}

pub fn settings_file_path() -> std::path::PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let mut p = std::path::PathBuf::from(appdata);
        p.push("MeloMic");
        p.push("settings.json");
        return p;
    }
    std::path::PathBuf::from("melomic_settings.json")
}

pub fn load_user_settings() -> UserSettings {
    let path = settings_file_path();
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_user_settings(settings: &UserSettings) {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
    }
}
