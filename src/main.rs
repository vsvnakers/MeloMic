#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Result;
use eframe::egui;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("melomic=info")),
        )
        .with_target(false)
        .init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("MeloMic — 零回声语音伴奏台")
            .with_inner_size([468.0, 695.0])
            .with_min_inner_size([430.0, 640.0])
            .with_icon(Arc::new(melomic::ui::build_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "MeloMic",
        options,
        Box::new(|cc| Ok(Box::new(melomic::ui::MeloMicApp::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("Failed to launch MeloMic GUI: {e}"))?;

    Ok(())
}
