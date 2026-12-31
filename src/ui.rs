use crate::{
    list_candidate_apps, list_devices, load_user_settings, save_user_settings, AudioLevels,
    CandidateApp, DeviceList, EngineConfig, MeloMicEngine, MixerParams, UserSettings,
};
use eframe::egui::{
    self, Align, Color32, FontData, FontDefinitions, FontFamily, Frame, IconData, Layout, Margin,
    Pos2, Rect, RichText, Rounding, Sense, Shape, Stroke, Vec2,
};
use std::time::{Duration, Instant};

// === Midnight Audio Studio Palette ===
const BG_CANVAS: Color32 = Color32::from_rgb(11, 14, 20);
const BG_CARD: Color32 = Color32::from_rgb(19, 24, 35);
const BG_SURFACE: Color32 = Color32::from_rgb(26, 33, 48);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 48, 68);
const ACCENT_VIOLET: Color32 = Color32::from_rgb(124, 92, 255);
const ACCENT_CYAN: Color32 = Color32::from_rgb(45, 212, 191);
const ACCENT_ROSE: Color32 = Color32::from_rgb(244, 63, 94);
const ACCENT_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

/// Build a crisp, dependency-free 64x64 RGBA app icon (violet-cyan gradient + equalizer wave).
pub fn build_app_icon() -> IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];

    let corner_r = 15.0f32;
    let half = (size as f32) * 0.5;

    // Equalizer bar heights (5 symmetric audio bars inside the badge)
    let bars: &[(f32, f32)] = &[
        (16.0, 10.0),
        (24.0, 18.0),
        (32.0, 26.0),
        (40.0, 18.0),
        (48.0, 10.0),
    ];

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;

            // Signed distance to rounded square
            let dx = (fx - half).abs() - (half - corner_r - 1.0);
            let dy = (fy - half).abs() - (half - corner_r - 1.0);
            let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                + dx.max(dy).min(0.0)
                - corner_r;

            let alpha = (0.5 - outside).clamp(0.0, 1.0);
            if alpha <= 0.001 {
                continue;
            }

            // Diagonal gradient from deep violet (#6D28D9) -> cyan (#14B8A6)
            let t = ((fx + fy) / (2.0 * size as f32)).clamp(0.0, 1.0);
            let mut r = 109.0 * (1.0 - t) + 20.0 * t;
            let mut g = 40.0 * (1.0 - t) + 184.0 * t;
            let mut b = 217.0 * (1.0 - t) + 166.0 * t;

            // Subtle inner dark studio vignette for depth
            let dist_center = ((fx - half).powi(2) + (fy - half).powi(2)).sqrt() / half;
            let glow = (1.0 - dist_center * 0.25).clamp(0.75, 1.05);
            r = (r * glow).min(255.0);
            g = (g * glow).min(255.0);
            b = (b * glow).min(255.0);

            // Draw crisp white pill equalizer bars
            let mut on_bar = 0.0f32;
            for &(bx, bh) in bars {
                let half_w = 2.4f32;
                let half_h = bh * 0.5;
                let bar_dx = (fx - bx).abs() - (half_w - 2.0).max(0.0);
                let bar_dy = (fy - half).abs() - (half_h - 2.0).max(0.0);
                let bar_d = (bar_dx.max(0.0).powi(2) + bar_dy.max(0.0).powi(2)).sqrt()
                    + bar_dx.max(bar_dy).min(0.0)
                    - 2.2;
                on_bar = on_bar.max((0.5 - bar_d).clamp(0.0, 1.0));
            }

            r = r * (1.0 - on_bar) + 250.0 * on_bar;
            g = g * (1.0 - on_bar) + 252.0 * on_bar;
            b = b * (1.0 - on_bar) + 255.0 * on_bar;

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = r.round() as u8;
            rgba[idx + 1] = g.round() as u8;
            rgba[idx + 2] = b.round() as u8;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Configure crisp Chinese UI typography (Windows Microsoft YaHei) + Midnight Studio dark theme.
pub fn configure_style_and_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load native Windows CJK font so Chinese app/device names render crisply without tofu boxes.
    let font_candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyhl.ttc",
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
    ];
    for path in font_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_cjk".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "win_cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("win_cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_CANVAS;
    visuals.panel_fill = BG_CANVAS;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.extreme_bg_color = Color32::from_rgb(14, 18, 27);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(124, 92, 255, 80);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_VIOLET);

    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(33, 42, 61);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(33, 42, 61);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_VIOLET);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = Color32::from_rgb(44, 54, 78);
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, ACCENT_CYAN);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    visuals.popup_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 8.0),
        blur: 20.0,
        spread: 0.0,
        color: Color32::from_black_alpha(150),
    };

    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.slider_width = 180.0;
    style.spacing.combo_height = 240.0;
    ctx.set_style(style);
}

pub struct MeloMicApp {
    apps: Vec<CandidateApp>,
    devices: DeviceList,
    selected_app_exe: Option<String>,
    selected_mic: Option<String>,
    selected_output: Option<String>,
    show_all_processes: bool,

    params: MixerParams,
    engine: Option<MeloMicEngine>,
    error_message: Option<String>,
    status_toast: Option<(String, Instant)>,

    // Smoothed meter values for fluid 60fps needle decay
    smooth_mic: f32,
    smooth_music: f32,
    smooth_out: f32,
    smooth_duck: f32,
    started_at: Instant,
    last_auto_refresh: Instant,
    settings_dirty: bool,
}

impl MeloMicApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        configure_style_and_fonts(&cc.egui_ctx);

        let saved = load_user_settings();
        let mut app = Self {
            apps: Vec::new(),
            devices: DeviceList {
                inputs: Vec::new(),
                outputs: Vec::new(),
            },
            selected_app_exe: saved.last_app_exe,
            selected_mic: saved.last_mic_device,
            selected_output: saved.last_output_device,
            show_all_processes: false,
            params: saved.mixer,
            engine: None,
            error_message: None,
            status_toast: None,
            smooth_mic: 0.0,
            smooth_music: 0.0,
            smooth_out: 0.0,
            smooth_duck: 1.0,
            started_at: Instant::now(),
            last_auto_refresh: Instant::now(),
            settings_dirty: false,
        };
        app.refresh_sources();
        app
    }

    fn refresh_sources(&mut self) {
        if let Ok(devs) = list_devices() {
            self.devices = devs;
        }
        if let Ok(apps) = list_candidate_apps() {
            self.apps = apps;
        }

        // Auto-select default physical microphone if unset or disconnected
        let mic_exists = self
            .selected_mic
            .as_deref()
            .map(|sel| self.devices.inputs.iter().any(|d| d.name == sel))
            .unwrap_or(false);
        if !mic_exists {
            self.selected_mic = self
                .devices
                .inputs
                .iter()
                .find(|d| d.is_default && !d.is_virtual_cable)
                .or_else(|| self.devices.inputs.iter().find(|d| !d.is_virtual_cable))
                .or_else(|| self.devices.inputs.first())
                .map(|d| d.name.clone());
        }

        // Auto-select virtual cable output (e.g. VB-Cable "CABLE Input")
        let out_exists = self
            .selected_output
            .as_deref()
            .map(|sel| self.devices.outputs.iter().any(|d| d.name == sel))
            .unwrap_or(false);
        if !out_exists {
            self.selected_output = self
                .devices
                .outputs
                .iter()
                .find(|d| d.is_virtual_cable)
                .or_else(|| self.devices.outputs.first())
                .map(|d| d.name.clone());
        }

        // Auto-select music app: prefer saved exe if running, else first playing/known music app
        let app_exists = self
            .selected_app_exe
            .as_deref()
            .map(|sel| {
                self.apps
                    .iter()
                    .any(|a| a.exe_name.eq_ignore_ascii_case(sel))
            })
            .unwrap_or(false);
        if !app_exists {
            self.selected_app_exe = self
                .apps
                .iter()
                .find(|a| a.is_known_music_app || a.is_playing_audio)
                .map(|a| a.exe_name.clone());
        }
    }

    fn current_selected_app(&self) -> Option<&CandidateApp> {
        let exe = self.selected_app_exe.as_deref()?;
        self.apps
            .iter()
            .find(|a| a.exe_name.eq_ignore_ascii_case(exe))
    }

    fn has_virtual_cable(&self) -> bool {
        self.devices.outputs.iter().any(|d| d.is_virtual_cable)
    }

    fn sync_params_to_engine(&mut self) {
        if let Some(engine) = &self.engine {
            engine.state.set_mic_gain(self.params.mic_gain);
            engine.state.set_music_gain(self.params.music_gain);
            engine.state.set_mic_muted(self.params.mic_muted);
            engine.state.set_music_muted(self.params.music_muted);
            engine.state.set_ducking_enabled(self.params.ducking_enabled);
            engine
                .state
                .set_ducking_threshold(self.params.ducking_threshold);
            engine.state.set_ducking_ratio(self.params.ducking_ratio);
            engine
                .state
                .set_ducking_hold_ms(self.params.ducking_hold_ms);
        }
        self.settings_dirty = true;
    }

    fn persist_settings_if_dirty(&mut self) {
        if self.settings_dirty {
            save_user_settings(&UserSettings {
                last_app_exe: self.selected_app_exe.clone(),
                last_mic_device: self.selected_mic.clone(),
                last_output_device: self.selected_output.clone(),
                mixer: self.params.clone(),
            });
            self.settings_dirty = false;
        }
    }

    fn start_engine(&mut self) {
        self.error_message = None;
        self.refresh_sources();

        let Some(app) = self.current_selected_app().cloned() else {
            self.error_message =
                Some("请先打开网易云音乐（或其他播放器），再点击「刷新」选择它。".into());
            return;
        };

        let cfg = EngineConfig {
            target_pid: app.preferred_capture_pid(),
            target_app_name: Some(app.display_label()),
            mic_device: self.selected_mic.clone(),
            output_device: self.selected_output.clone(),
            mixer: self.params.clone(),
        };

        match MeloMicEngine::start(cfg) {
            Ok(engine) => {
                self.engine = Some(engine);
                self.status_toast = Some((
                    format!("已接入 {}，朋友现在可以听到你的 BGM 啦！", app.display_label()),
                    Instant::now(),
                ));
                self.settings_dirty = true;
                self.persist_settings_if_dirty();
            }
            Err(err) => {
                self.error_message = Some(format!("启动失败：{err:#}"));
            }
        }
    }

    fn stop_engine(&mut self) {
        if self.engine.take().is_some() {
            self.status_toast = Some(("已停止分享，麦克风恢复待机。".into(), Instant::now()));
        }
    }

    fn restart_if_running(&mut self) {
        if self.engine.is_some() {
            self.engine = None;
            self.start_engine();
        }
    }

    fn update_meters(&mut self) {
        let levels = self
            .engine
            .as_ref()
            .map(|e| e.state.levels())
            .unwrap_or(AudioLevels {
                mic_peak: 0.0,
                music_peak: 0.0,
                output_peak: 0.0,
                current_duck_gain: 1.0,
            });

        // Fast rise, graceful exponential fall for tactile VU meter feel
        let smooth = |cur: f32, target: f32| -> f32 {
            // Boost quiet linear peaks visually (perceptual curve)
            let mapped = target.clamp(0.0, 1.0).powf(0.55);
            if mapped > cur {
                cur + (mapped - cur) * 0.55
            } else {
                (cur * 0.86).max(mapped)
            }
        };

        self.smooth_mic = smooth(self.smooth_mic, levels.mic_peak);
        self.smooth_music = smooth(self.smooth_music, levels.music_peak);
        self.smooth_out = smooth(self.smooth_out, levels.output_peak);
        self.smooth_duck = self.smooth_duck + (levels.current_duck_gain - self.smooth_duck) * 0.3;
    }

    fn draw_header(&mut self, ui: &mut egui::Ui) {
        let is_live = self.engine.is_some();
        let t = self.started_at.elapsed().as_secs_f32();

        ui.horizontal(|ui| {
            // Custom mini gradient waveform emblem
            let (badge_rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(badge_rect, Rounding::same(10.0), ACCENT_VIOLET);
            p.rect_stroke(
                badge_rect,
                Rounding::same(10.0),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(45, 212, 191, 140)),
            );

            let cx = badge_rect.center().x;
            let cy = badge_rect.center().y;
            let heights = [8.0f32, 15.0, 21.0, 14.0, 8.0];
            for (i, base_h) in heights.iter().enumerate() {
                let anim = if is_live {
                    0.75 + 0.35 * ((t * 7.0 + i as f32 * 1.1).sin() * 0.5 + 0.5)
                } else {
                    1.0
                };
                let h = base_h * anim;
                let x = cx + (i as f32 - 2.0) * 5.2;
                let bar = Rect::from_center_size(Pos2::new(x, cy), Vec2::new(2.8, h));
                p.rect_filled(bar, Rounding::same(1.4), Color32::WHITE);
            }

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    RichText::new("MeloMic")
                        .size(20.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("零回声语音 BGM 伴奏台")
                        .size(11.5)
                        .color(TEXT_SECONDARY),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Refresh button
                if ui
                    .add(
                        egui::Button::new(RichText::new("刷新").size(12.0).color(TEXT_PRIMARY))
                            .min_size(Vec2::new(50.0, 28.0))
                            .rounding(Rounding::same(8.0)),
                    )
                    .on_hover_text("重新扫描正在运行的音乐软件与音频设备")
                    .clicked()
                {
                    self.refresh_sources();
                    self.status_toast = Some(("已刷新应用与音频设备列表".into(), Instant::now()));
                }

                ui.add_space(4.0);

                // Live status pill
                let (pill_bg, dot_color, label) = if is_live {
                    let pulse = (t * 4.0).sin() * 0.5 + 0.5;
                    let alpha = (150.0 + pulse * 105.0) as u8;
                    (
                        Color32::from_rgba_unmultiplied(45, 212, 191, 30),
                        Color32::from_rgba_unmultiplied(45, 212, 191, alpha),
                        "广播中",
                    )
                } else {
                    (
                        Color32::from_rgba_unmultiplied(100, 116, 139, 30),
                        TEXT_MUTED,
                        "待机中",
                    )
                };

                Frame::none()
                    .fill(pill_bg)
                    .stroke(Stroke::new(
                        1.0,
                        if is_live {
                            Color32::from_rgba_unmultiplied(45, 212, 191, 100)
                        } else {
                            BORDER_SUBTLE
                        },
                    ))
                    .rounding(Rounding::same(14.0))
                    .inner_margin(Margin::symmetric(10.0, 5.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 4.0, dot_color);
                            ui.label(
                                RichText::new(label)
                                    .size(12.0)
                                    .strong()
                                    .color(if is_live { ACCENT_CYAN } else { TEXT_SECONDARY }),
                            );
                        });
                    });
            });
        });
    }

    fn draw_routing_card(&mut self, ui: &mut egui::Ui) {
        studio_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("音频路由")
                        .size(13.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.checkbox(
                        &mut self.show_all_processes,
                        RichText::new("显示全部进程").size(11.0).color(TEXT_MUTED),
                    );
                });
            });

            ui.add_space(4.0);

            // Quick chips for detected music / playing apps
            let quick_apps: Vec<CandidateApp> = self
                .apps
                .iter()
                .filter(|a| a.is_known_music_app || a.is_playing_audio)
                .take(4)
                .cloned()
                .collect();

            if !quick_apps.is_empty() {
                ui.label(RichText::new("音乐来源（快捷选择）").size(11.5).color(TEXT_SECONDARY));
                ui.horizontal_wrapped(|ui| {
                    for app in &quick_apps {
                        let is_selected = self
                            .selected_app_exe
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case(&app.exe_name))
                            .unwrap_or(false);
                        let title = app
                            .friendly_name
                            .clone()
                            .unwrap_or_else(|| app.exe_name.clone());
                        let chip_text = if app.is_playing_audio {
                            format!("● {title} · 播放中")
                        } else {
                            title
                        };

                        let bg = if is_selected {
                            Color32::from_rgba_unmultiplied(124, 92, 255, 55)
                        } else {
                            BG_SURFACE
                        };
                        let stroke = if is_selected {
                            Stroke::new(1.2, ACCENT_VIOLET)
                        } else if app.is_playing_audio {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(45, 212, 191, 110))
                        } else {
                            Stroke::new(1.0, BORDER_SUBTLE)
                        };
                        let txt_color = if is_selected {
                            Color32::WHITE
                        } else if app.is_playing_audio {
                            ACCENT_CYAN
                        } else {
                            TEXT_SECONDARY
                        };

                        let resp = ui.add(
                            egui::Button::new(RichText::new(chip_text).size(12.0).color(txt_color))
                                .fill(bg)
                                .stroke(stroke)
                                .rounding(Rounding::same(14.0)),
                        );
                        if resp.clicked() && !is_selected {
                            self.selected_app_exe = Some(app.exe_name.clone());
                            self.settings_dirty = true;
                            self.restart_if_running();
                        }
                    }
                });
                ui.add_space(4.0);
            }

            // Full app dropdown
            let selected_app_text = self
                .current_selected_app()
                .map(|a| {
                    let tag = if a.is_playing_audio { " [播放中]" } else { "" };
                    format!("{}{}  (PID {})", a.display_label(), tag, a.preferred_capture_pid())
                })
                .unwrap_or_else(|| "未检测到音乐播放器（请先打开网易云等）".to_string());

            let apps_snapshot: Vec<CandidateApp> = self
                .apps
                .iter()
                .filter(|a| {
                    self.show_all_processes
                        || a.is_known_music_app
                        || a.is_playing_audio
                        || a.audio_session_pid.is_some()
                })
                .cloned()
                .collect();

            let mut changed_app = false;
            egui::ComboBox::from_id_salt("music_source_combo")
                .width(ui.available_width())
                .selected_text(RichText::new(selected_app_text).size(12.5))
                .show_ui(ui, |ui| {
                    if apps_snapshot.is_empty() {
                        ui.label(RichText::new("暂无可捕获的应用").color(TEXT_MUTED));
                    }
                    for app in &apps_snapshot {
                        let tag = if app.is_playing_audio { " [正在播放]" } else { "" };
                        let label = format!(
                            "{}{}  ·  PID {}",
                            app.display_label(),
                            tag,
                            app.preferred_capture_pid()
                        );
                        let is_sel = self
                            .selected_app_exe
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case(&app.exe_name))
                            .unwrap_or(false);
                        if ui.selectable_label(is_sel, label).clicked() && !is_sel {
                            self.selected_app_exe = Some(app.exe_name.clone());
                            self.settings_dirty = true;
                            changed_app = true;
                        }
                    }
                });
            if changed_app {
                self.restart_if_running();
            }

            ui.add_space(6.0);

            // Physical Mic & Virtual Cable Output
            let avail_w = ui.available_width();
            let col_w = ((avail_w - 10.0) * 0.5).max(140.0);
            let mut changed_device = false;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.label(RichText::new("我的麦克风（输入）").size(11.5).color(TEXT_SECONDARY));
                    let sel_mic = self
                        .selected_mic
                        .clone()
                        .unwrap_or_else(|| "默认麦克风".into());
                    egui::ComboBox::from_id_salt("mic_device_combo")
                        .width(col_w)
                        .selected_text(RichText::new(truncate_label(&sel_mic, 22)).size(12.0))
                        .show_ui(ui, |ui| {
                            for dev in &self.devices.inputs {
                                let mut name = dev.name.clone();
                                if dev.is_default {
                                    name.push_str(" [默认]");
                                }
                                let is_sel = self.selected_mic.as_deref() == Some(dev.name.as_str());
                                if ui.selectable_label(is_sel, name).clicked() && !is_sel {
                                    self.selected_mic = Some(dev.name.clone());
                                    self.settings_dirty = true;
                                    changed_device = true;
                                }
                            }
                        });
                });

                ui.add_space(2.0);

                ui.vertical(|ui| {
                    ui.set_width(col_w);
                    ui.label(
                        RichText::new("虚拟声卡（输出目标）")
                            .size(11.5)
                            .color(TEXT_SECONDARY),
                    );
                    let sel_out = self
                        .selected_output
                        .clone()
                        .unwrap_or_else(|| "未检测到虚拟声卡".into());
                    egui::ComboBox::from_id_salt("out_device_combo")
                        .width(col_w)
                        .selected_text(RichText::new(truncate_label(&sel_out, 22)).size(12.0))
                        .show_ui(ui, |ui| {
                            for dev in &self.devices.outputs {
                                let mut name = dev.name.clone();
                                if dev.is_virtual_cable {
                                    name.push_str(" ★");
                                }
                                let is_sel =
                                    self.selected_output.as_deref() == Some(dev.name.as_str());
                                if ui.selectable_label(is_sel, name).clicked() && !is_sel {
                                    self.selected_output = Some(dev.name.clone());
                                    self.settings_dirty = true;
                                    changed_device = true;
                                }
                            }
                        });
                });
            });

            if changed_device {
                self.restart_if_running();
            }

            ui.add_space(6.0);

            if self.has_virtual_cable() {
                Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(45, 212, 191, 18))
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(45, 212, 191, 55),
                    ))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "提示：在微信 / QQ / Discord / 游戏中，把麦克风选为「CABLE Output」即可让朋友听到歌。",
                            )
                            .size(11.5)
                            .color(ACCENT_CYAN),
                        );
                    });
            } else {
                Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(245, 158, 11, 22))
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(245, 158, 11, 80),
                    ))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 6.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "未检测到 VB-Cable 虚拟声卡，请先安装 https://vb-audio.com/Cable/ 后点击右上角「刷新」。",
                            )
                            .size(11.5)
                            .color(ACCENT_AMBER),
                        );
                    });
            }
        });
    }

    fn draw_mixer_card(&mut self, ui: &mut egui::Ui) {
        studio_card(ui, |ui| {
            ui.label(
                RichText::new("实时混音台")
                    .size(13.5)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.add_space(6.0);

            let mut changed = false;

            // --- Music channel ---
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("传给朋友的音乐音量")
                        .size(12.5)
                        .strong()
                        .color(ACCENT_CYAN),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mute_label = if self.params.music_muted {
                        "已暂停推送"
                    } else {
                        "推送中"
                    };
                    let mute_btn = egui::Button::new(
                        RichText::new(mute_label)
                            .size(11.5)
                            .color(if self.params.music_muted {
                                ACCENT_ROSE
                            } else {
                                ACCENT_CYAN
                            }),
                    )
                    .fill(if self.params.music_muted {
                        Color32::from_rgba_unmultiplied(244, 63, 94, 30)
                    } else {
                        Color32::from_rgba_unmultiplied(45, 212, 191, 25)
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if self.params.music_muted {
                            ACCENT_ROSE
                        } else {
                            Color32::from_rgba_unmultiplied(45, 212, 191, 90)
                        },
                    ))
                    .rounding(Rounding::same(12.0));
                    if ui.add(mute_btn).clicked() {
                        self.params.music_muted = !self.params.music_muted;
                        changed = true;
                    }

                    ui.label(
                        RichText::new(format!("{:.0}%", self.params.music_gain * 100.0))
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                });
            });

            draw_led_meter(ui, self.smooth_music, ACCENT_CYAN);
            let mut music_pct = self.params.music_gain * 100.0;
            ui.spacing_mut().slider_width = ui.available_width() - 8.0;
            if ui
                .add(
                    egui::Slider::new(&mut music_pct, 0.0..=150.0)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                self.params.music_gain = music_pct / 100.0;
                changed = true;
            }

            ui.add_space(10.0);

            // --- Microphone channel ---
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("我的麦克风人声")
                        .size(12.5)
                        .strong()
                        .color(ACCENT_VIOLET),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mute_label = if self.params.mic_muted {
                        "已闭麦"
                    } else {
                        "开麦中"
                    };
                    let mute_btn = egui::Button::new(
                        RichText::new(mute_label)
                            .size(11.5)
                            .color(if self.params.mic_muted {
                                ACCENT_ROSE
                            } else {
                                TEXT_PRIMARY
                            }),
                    )
                    .fill(if self.params.mic_muted {
                        Color32::from_rgba_unmultiplied(244, 63, 94, 30)
                    } else {
                        BG_SURFACE
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if self.params.mic_muted {
                            ACCENT_ROSE
                        } else {
                            BORDER_SUBTLE
                        },
                    ))
                    .rounding(Rounding::same(12.0));
                    if ui.add(mute_btn).clicked() {
                        self.params.mic_muted = !self.params.mic_muted;
                        changed = true;
                    }

                    ui.label(
                        RichText::new(format!("{:.0}%", self.params.mic_gain * 100.0))
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                });
            });

            draw_led_meter(ui, self.smooth_mic, ACCENT_VIOLET);
            let mut mic_pct = self.params.mic_gain * 100.0;
            ui.spacing_mut().slider_width = ui.available_width() - 8.0;
            if ui
                .add(
                    egui::Slider::new(&mut mic_pct, 0.0..=150.0)
                        .show_value(false)
                        .trailing_fill(true),
                )
                .changed()
            {
                self.params.mic_gain = mic_pct / 100.0;
                changed = true;
            }

            ui.add_space(10.0);

            // --- Master Output Monitor ---
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("最终混音输出")
                        .size(12.0)
                        .color(TEXT_SECONDARY),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.engine.is_some()
                        && self.params.ducking_enabled
                        && self.smooth_duck < 0.92
                    {
                        ui.label(
                            RichText::new(format!(
                                "正在闪避 · BGM {:.0}%",
                                self.smooth_duck * 100.0
                            ))
                            .size(11.5)
                            .strong()
                            .color(ACCENT_AMBER),
                        );
                    } else {
                        ui.label(
                            RichText::new("软限幅防爆音已启用")
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    }
                });
            });
            draw_led_meter(ui, self.smooth_out, ACCENT_GREEN);

            if changed {
                self.sync_params_to_engine();
            }
        });
    }

    fn draw_ducking_card(&mut self, ui: &mut egui::Ui) {
        studio_card(ui, |ui| {
            let mut changed = false;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        RichText::new("说话自动压低音乐（Audio Ducking）")
                            .size(13.0)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new("检测到你开口说话时自动柔和压低 BGM，说完自动恢复")
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, &mut self.params.ducking_enabled).changed() {
                        changed = true;
                    }
                });
            });

            if self.params.ducking_enabled {
                ui.add_space(8.0);
                let avail_w = ui.available_width();
                let half_w = ((avail_w - 14.0) * 0.5).max(140.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(half_w);
                        let mut keep_pct = self.params.ducking_ratio * 100.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("说话时音乐保留").size(11.5).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{keep_pct:.0}%"))
                                        .size(11.5)
                                        .strong()
                                        .color(ACCENT_AMBER),
                                );
                            });
                        });
                        ui.spacing_mut().slider_width = half_w - 6.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut keep_pct, 10.0..=80.0)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.params.ducking_ratio = keep_pct / 100.0;
                            changed = true;
                        }
                    });

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.set_width(half_w);
                        // Convert threshold [0.005..0.08] -> intuitive sensitivity [100%..0%]
                        let mut sensitivity =
                            ((0.08 - self.params.ducking_threshold) / (0.08 - 0.005) * 100.0)
                                .clamp(0.0, 100.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("触发灵敏度").size(11.5).color(TEXT_SECONDARY));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{sensitivity:.0}%"))
                                        .size(11.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                            });
                        });
                        ui.spacing_mut().slider_width = half_w - 6.0;
                        if ui
                            .add(
                                egui::Slider::new(&mut sensitivity, 0.0..=100.0)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                            .changed()
                        {
                            self.params.ducking_threshold =
                                0.08 - (sensitivity / 100.0) * (0.08 - 0.005);
                            changed = true;
                        }
                    });
                });
            }

            if changed {
                self.sync_params_to_engine();
            }
        });
    }

    fn draw_action_footer(&mut self, ui: &mut egui::Ui) {
        if let Some(err) = &self.error_message {
            Frame::none()
                .fill(Color32::from_rgba_unmultiplied(244, 63, 94, 28))
                .stroke(Stroke::new(1.0, ACCENT_ROSE))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::symmetric(10.0, 7.0))
                .show(ui, |ui| {
                    ui.label(RichText::new(err).size(11.5).color(Color32::from_rgb(254, 205, 211)));
                });
            ui.add_space(6.0);
        } else if let Some((msg, at)) = &self.status_toast {
            if at.elapsed() < Duration::from_secs(6) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(msg).size(11.5).color(TEXT_SECONDARY));
                });
                ui.add_space(4.0);
            }
        }

        let is_live = self.engine.is_some();
        let desired_size = Vec2::new(ui.available_width(), 46.0);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        let (c_left, c_right, text) = if is_live {
            (
                Color32::from_rgb(190, 18, 60),
                ACCENT_ROSE,
                "■   停止分享音乐",
            )
        } else {
            (
                Color32::from_rgb(109, 40, 217),
                Color32::from_rgb(37, 99, 235),
                "▶   开始把音乐传进麦克风",
            )
        };

        let hover_boost = if response.hovered() { 18i16 } else { 0 };
        let tint = |c: Color32| {
            Color32::from_rgb(
                (c.r() as i16 + hover_boost).clamp(0, 255) as u8,
                (c.g() as i16 + hover_boost).clamp(0, 255) as u8,
                (c.b() as i16 + hover_boost).clamp(0, 255) as u8,
            )
        };

        // Paint smooth GPU-interpolated gradient hero button with subtle inner highlight
        let p = ui.painter();
        let steps = 16usize;
        let step_w = rect.width() / steps as f32;
        let c0 = tint(c_left);
        let c1 = tint(c_right);
        p.rect_filled(rect, Rounding::same(12.0), c0);
        for i in 0..steps {
            let t = i as f32 / (steps - 1) as f32;
            let c = Color32::from_rgb(
                (c0.r() as f32 * (1.0 - t) + c1.r() as f32 * t).round() as u8,
                (c0.g() as f32 * (1.0 - t) + c1.g() as f32 * t).round() as u8,
                (c0.b() as f32 * (1.0 - t) + c1.b() as f32 * t).round() as u8,
            );
            let x0 = rect.min.x + i as f32 * step_w;
            let x1 = if i == steps - 1 {
                rect.max.x
            } else {
                x0 + step_w + 0.6
            };
            let slice_rect = Rect::from_min_max(Pos2::new(x0, rect.min.y), Pos2::new(x1, rect.max.y));
            let rounding = if i == 0 {
                Rounding { nw: 12.0, sw: 12.0, ne: 0.0, se: 0.0 }
            } else if i == steps - 1 {
                Rounding { nw: 0.0, sw: 0.0, ne: 12.0, se: 12.0 }
            } else {
                Rounding::ZERO
            };
            p.rect_filled(slice_rect, rounding, c);
        }
        p.rect_stroke(
            rect,
            Rounding::same(12.0),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if response.hovered() { 95 } else { 42 },
                ),
            ),
        );

        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(14.5),
            Color32::WHITE,
        );

        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if response.clicked() {
            if is_live {
                self.stop_engine();
            } else {
                self.start_engine();
            }
        }
    }
}

impl eframe::App for MeloMicApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_meters();

        // Periodically refresh playing-app badges when idle (every 3s)
        if self.engine.is_none() && self.last_auto_refresh.elapsed() >= Duration::from_secs(3) {
            self.refresh_sources();
            self.last_auto_refresh = Instant::now();
        }

        self.persist_settings_if_dirty();

        egui::CentralPanel::default()
            .frame(Frame::none().fill(BG_CANVAS).inner_margin(Margin::same(16.0)))
            .show(ctx, |ui| {
                self.draw_header(ui);
                ui.add_space(12.0);
                self.draw_routing_card(ui);
                ui.add_space(10.0);
                self.draw_mixer_card(ui);
                ui.add_space(10.0);
                self.draw_ducking_card(ui);
                ui.add_space(12.0);
                self.draw_action_footer(ui);
            });

        if self.engine.is_some() {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings_dirty = true;
        self.persist_settings_if_dirty();
        self.engine = None;
    }
}

/// Reusable dark glass card container.
fn studio_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::same(13.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

/// Segmented glowing LED VU level meter (28 segments).
fn draw_led_meter(ui: &mut egui::Ui, level: f32, base_accent: Color32) {
    let desired = Vec2::new(ui.available_width(), 10.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();

    let segments = 28usize;
    let gap = 2.5f32;
    let seg_w = ((rect.width() - gap * (segments as f32 - 1.0)) / segments as f32).max(2.0);
    let active_segs = ((level.clamp(0.0, 1.0)) * segments as f32).round() as usize;

    for i in 0..segments {
        let x0 = rect.min.x + i as f32 * (seg_w + gap);
        let seg_rect = Rect::from_min_size(Pos2::new(x0, rect.min.y), Vec2::new(seg_w, rect.height()));
        let frac = i as f32 / segments as f32;

        let color = if i < active_segs {
            if frac > 0.85 {
                ACCENT_ROSE
            } else if frac > 0.68 {
                ACCENT_AMBER
            } else {
                base_accent
            }
        } else {
            Color32::from_rgb(28, 35, 50)
        };

        painter.add(Shape::rect_filled(seg_rect, Rounding::same(2.5), color));
    }
}

/// Smooth iOS-style toggle switch.
fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired_size = Vec2::new(42.0, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let how_on = ui.ctx().animate_bool(response.id, *on);
    let radius = 0.5 * rect.height();

    let bg = if *on { ACCENT_VIOLET } else { BG_SURFACE };
    let border = if *on { ACCENT_VIOLET } else { BORDER_SUBTLE };

    let painter = ui.painter();
    painter.rect(rect, Rounding::same(radius), bg, Stroke::new(1.0, border));
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    painter.circle_filled(
        Pos2::new(knob_x, rect.center().y),
        radius - 3.0,
        Color32::WHITE,
    );

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
