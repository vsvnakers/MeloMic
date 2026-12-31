pub mod capture;
pub mod devices;
pub mod engine;
pub mod mixer;
pub mod resample;

/// Internal canonical audio pipeline format: 48 kHz, Stereo, 32-bit IEEE Float.
pub const INTERNAL_SAMPLE_RATE: u32 = 48_000;
pub const INTERNAL_CHANNELS: u16 = 2;
