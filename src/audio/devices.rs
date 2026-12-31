use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait};
use cpal::Device;
use serde::{Deserialize, Serialize};

/// Known virtual audio cable output device keywords (case-insensitive).
const VIRTUAL_CABLE_KEYWORDS: &[&str] = &[
    "cable input",       // VB-Audio Virtual Cable (most popular)
    "vb-audio",          // VB-Audio variants / Hi-Fi Cable
    "voicemeeter input", // Voicemeeter virtual input
    "virtual audio",     // Generic virtual audio cable
    "blackhole",         // macOS BlackHole (future cross-platform)
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub is_virtual_cable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceList {
    pub inputs: Vec<AudioDeviceInfo>,
    pub outputs: Vec<AudioDeviceInfo>,
}

pub fn is_virtual_cable_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    VIRTUAL_CABLE_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// List all available audio input (microphone) and output (speaker/virtual cable) devices.
pub fn list_devices() -> Result<DeviceList> {
    let host = cpal::default_host();

    let default_in = host.default_input_device().and_then(|d| d.name().ok());
    let default_out = host.default_output_device().and_then(|d| d.name().ok());

    let mut inputs = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                inputs.push(AudioDeviceInfo {
                    is_default: default_in.as_deref() == Some(name.as_str()),
                    is_virtual_cable: is_virtual_cable_name(&name),
                    name,
                });
            }
        }
    }

    let mut outputs = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                outputs.push(AudioDeviceInfo {
                    is_default: default_out.as_deref() == Some(name.as_str()),
                    is_virtual_cable: is_virtual_cable_name(&name),
                    name,
                });
            }
        }
    }

    Ok(DeviceList { inputs, outputs })
}

/// Resolve the physical microphone input device.
pub fn resolve_input_device(filter: Option<&str>) -> Result<(Device, String)> {
    let host = cpal::default_host();
    if let Some(q) = filter {
        let q_lower = q.to_lowercase();
        let mut matches = host
            .input_devices()
            .context("failed to enumerate input devices")?
            .filter_map(|d| d.name().ok().map(|n| (d, n)))
            .filter(|(_, n)| n.to_lowercase().contains(&q_lower));
        matches
            .next()
            .ok_or_else(|| anyhow!("No input microphone matching '{q}' found"))
    } else {
        let dev = host
            .default_input_device()
            .ok_or_else(|| anyhow!("No default input microphone found"))?;
        let name = dev.name().unwrap_or_else(|_| "Default Mic".into());
        Ok((dev, name))
    }
}

/// Resolve the target output device (defaults to auto-detecting VB-Cable `CABLE Input`).
pub fn resolve_output_device(filter: Option<&str>) -> Result<(Device, String)> {
    let host = cpal::default_host();
    let devices: Vec<(Device, String)> = host
        .output_devices()
        .context("failed to enumerate output devices")?
        .filter_map(|d| d.name().ok().map(|n| (d, n)))
        .collect();

    if let Some(q) = filter {
        let q_lower = q.to_lowercase();
        devices
            .into_iter()
            .find(|(_, n)| n.to_lowercase().contains(&q_lower))
            .ok_or_else(|| anyhow!("No output device matching '{q}' found"))
    } else {
        devices
            .into_iter()
            .find(|(_, n)| is_virtual_cable_name(n))
            .ok_or_else(|| {
                anyhow!(
                    "No virtual audio cable (e.g. VB-Cable 'CABLE Input') detected.\n\
                     Please install VB-Cable (https://vb-audio.com/Cable/) or specify --out <device>."
                )
            })
    }
}
