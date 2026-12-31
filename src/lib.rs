//! MeloMic core library.

pub mod audio;
pub mod config;
pub mod process;
pub mod ui;

pub use audio::devices::{list_devices, AudioDeviceInfo, DeviceList};
pub use audio::engine::{MeloMicEngine, RunningRouteInfo};
pub use config::{
    load_user_settings, save_user_settings, AudioLevels, EngineConfig, MixerParams,
    SharedMixerState, UserSettings,
};
pub use process::{find_app_by_query, list_candidate_apps, CandidateApp};
