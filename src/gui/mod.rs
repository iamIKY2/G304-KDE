use std::time::Duration;

use anyhow::Result;
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Layout,
    Margin, RichText, Stroke, Vec2,
};

use crate::config::{AppConfig, ControlMode, SensitivityPreset};
use crate::daemon::{ConnectionState, EngineCommand, EngineHandle, LiveState};
use crate::hidpp::features::{LedMode, PollingRate};
use crate::kde::kwin::AccelProfile;

// KDE Plasma 6 Breeze Dark palette
const BG_WINDOW: Color32 = Color32::from_rgb(27, 30, 32);
const BG_CARD: Color32 = Color32::from_rgb(35, 38, 41);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(60, 66, 72);
const PLASMA_BLUE: Color32 = Color32::from_rgb(61, 174, 233);
const TEXT_MUTED: Color32 = Color32::from_rgb(154, 165, 177);
const COLOR_OK: Color32 = Color32::from_rgb(39, 174, 96);
const COLOR_WARN: Color32 = Color32::from_rgb(246, 116, 0);
const COLOR_ERR: Color32 = Color32::from_rgb(218, 68, 83);

const APP_ICON_SIZE: u32 = 64;
const APP_ICON_RGBA: &[u8] = include_bytes!("../../assets/icons/g304-kde-64.rgba");

fn app_window_icon() -> egui::IconData {
    egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: APP_ICON_SIZE,
        height: APP_ICON_SIZE,
    }
}

fn blend_card_tint(base: Color32, accent: Color32, alpha: f32) -> Color32 {
    let inv = 1.0 - alpha;
    Color32::from_rgb(
        (base.r() as f32 * inv + accent.r() as f32 * alpha).round() as u8,
        (base.g() as f32 * inv + accent.g() as f32 * alpha).round() as u8,
        (base.b() as f32 * inv + accent.b() as f32 * alpha).round() as u8,
    )
}

fn contrasting_text(bg: Color32) -> Color32 {
    let luma = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if luma > 165.0 {
        Color32::from_rgb(20, 23, 26)
    } else {
        Color32::WHITE
    }
}

/// Launch the interactive GUI window (native Wayland / X11 on KDE Plasma 6.3.6).
pub fn run_gui(initial_config: AppConfig) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("g304-kde")
            .with_title("Logitech G304 • KDE Plasma 6.3.6")
            .with_icon(app_window_icon())
            .with_inner_size([880.0, 780.0])
            .with_min_inner_size([740.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "g304-kde",
        options,
        Box::new(move |cc| {
            setup_breeze_style_and_fonts(&cc.egui_ctx);
            Ok(Box::new(G304App::new(initial_config, &cc.egui_ctx)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Không thể khởi chạy giao diện GUI: {e}"))
}

fn load_system_vietnamese_font() -> Option<Vec<u8>> {
    let font_candidates = [
        // Debian / Ubuntu / Parrot OS
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        // Fedora / RHEL
        "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
        "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
        // Arch Linux / Manjaro / openSUSE
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    ];
    for path in font_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }

    // Fallback via Fontconfig (`fc-match`) for any other Linux distro layout
    if let Ok(output) = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "sans-serif:lang=vi"])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let lower = path.to_lowercase();
            if lower.ends_with(".ttf") || lower.ends_with(".otf") {
                if let Ok(bytes) = std::fs::read(&path) {
                    return Some(bytes);
                }
            }
        }
    }

    None
}

fn setup_breeze_style_and_fonts(ctx: &egui::Context) {
    if let Some(bytes) = load_system_vietnamese_font() {
        let mut fonts = FontDefinitions::default();
        fonts
            .font_data
            .insert("system_vi".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "system_vi".to_owned());
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .push("system_vi".to_owned());
        ctx.set_fonts(fonts);
    }

    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = BG_WINDOW;
    visuals.panel_fill = BG_WINDOW;
    visuals.extreme_bg_color = Color32::from_rgb(20, 22, 24);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(44, 49, 54);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(54, 62, 69);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, PLASMA_BLUE);
    visuals.widgets.active.bg_fill = PLASMA_BLUE;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(61, 174, 233, 90);
    visuals.selection.stroke = Stroke::new(1.0_f32, PLASMA_BLUE);
    ctx.set_visuals(visuals);
}

struct G304App {
    engine: EngineHandle,
    draft_config: AppConfig,
    dirty: bool,
    last_synced_preset: usize,
    logo_texture: egui::TextureHandle,
}

impl G304App {
    fn new(initial_config: AppConfig, ctx: &egui::Context) -> Self {
        let engine = EngineHandle::connect_or_spawn(initial_config);
        let snap = engine.snapshot();
        let last_synced_preset = snap.active_preset;
        let logo_image = egui::ColorImage::from_rgba_unmultiplied(
            [APP_ICON_SIZE as usize, APP_ICON_SIZE as usize],
            APP_ICON_RGBA,
        );
        let logo_texture =
            ctx.load_texture("g304-kde-logo", logo_image, egui::TextureOptions::LINEAR);
        Self {
            engine,
            draft_config: snap.config,
            dirty: false,
            last_synced_preset,
            logo_texture,
        }
    }

    fn commit_config(&mut self) {
        self.draft_config.sanitize();
        self.engine
            .send(EngineCommand::UpdateConfig(self.draft_config.clone()));
        self.dirty = false;
    }

    fn render_header(&mut self, ui: &mut egui::Ui, snap: &LiveState) {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new((
                    self.logo_texture.id(),
                    Vec2::splat(44.0),
                )));
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Logitech G304 Controller")
                                .size(20.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        if snap.shared_daemon_connected {
                            draw_status_dot(ui, COLOR_OK, 4.5);
                            ui.label(
                                RichText::new("Daemon nền đang chạy (tắt app vẫn hoạt động)")
                                    .size(11.5)
                                    .strong()
                                    .color(COLOR_OK),
                            )
                            .on_hover_text(
                                "Dịch vụ nền đang chạy độc lập — bạn có thể đóng cửa sổ này mà nút DPI, đèn LED và KWin vẫn hoạt động ngầm.",
                            );
                        } else {
                            draw_status_dot(ui, PLASMA_BLUE, 4.5);
                            ui.label(
                                RichText::new("Chế độ trực tiếp (IPC sẵn sàng)")
                                    .size(11.5)
                                    .color(PLASMA_BLUE),
                            );
                        }
                    });
                    ui.label(
                        RichText::new(
                            "HID++ 2.0 • Đồng bộ nút DPI vật lý, đèn LED RGB (0x8070) & KWin Plasma 6.3.6",
                        )
                        .size(12.0)
                        .color(TEXT_MUTED),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Thử KDE OSD").clicked() {
                        self.engine.send(EngineCommand::TestOsd);
                    }
                    if ui.button("Làm mới").clicked() {
                        self.engine.send(EngineCommand::RefreshTelemetry);
                    }
                    let [r, g, b] = snap.current_led_color;
                    let active_btn_col = Color32::from_rgb(r, g, b);
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Chuyển mức DPI")
                                    .color(contrasting_text(active_btn_col))
                                    .strong(),
                            )
                            .fill(active_btn_col),
                        )
                        .clicked()
                    {
                        if self.dirty {
                            self.commit_config();
                        }
                        self.engine.send(EngineCommand::CycleNextPreset);
                    }
                });
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            ui.columns(2, |cols| {
                // Left column: G304 Hardware + Live LED indicator
                cols[0].vertical(|ui| {
                    let (dot_color, title, subtitle) = match &snap.connection {
                        ConnectionState::Connected {
                            hidraw_path,
                            device_name,
                            serial,
                            protocol,
                            has_led_control,
                            has_button_spy,
                            ..
                        } => (
                            COLOR_OK,
                            format!("Đã kết nối: {device_name}"),
                            format!(
                                "{hidraw_path} • {protocol} • Serial: {} • Spy(0x8110): {} • LED(0x8070): {}",
                                if serial.is_empty() { "N/A" } else { serial },
                                if *has_button_spy { "OK" } else { "Không" },
                                if *has_led_control { "OK" } else { "Không" },
                            ),
                        ),
                        ConnectionState::Connecting => (
                            PLASMA_BLUE,
                            "Đang dò chuột Logitech G304...".to_string(),
                            "Kiểm tra /dev/hidraw* (046d:4074)".to_string(),
                        ),
                        ConnectionState::PermissionDenied { hidraw_path } => (
                            COLOR_WARN,
                            format!("Thiếu quyền truy cập {hidraw_path}"),
                            "Chạy: ./scripts/install.sh rồi rút/cắm lại đầu thu USB".to_string(),
                        ),
                        ConnectionState::Disconnected { reason } => (
                            COLOR_ERR,
                            "Chưa kết nối được G304".to_string(),
                            reason.clone(),
                        ),
                    };

                    ui.horizontal(|ui| {
                        draw_status_dot(ui, dot_color, 5.5);
                        ui.label(RichText::new(title).strong().color(Color32::WHITE));
                    });
                    ui.label(RichText::new(subtitle).size(11.5).color(TEXT_MUTED));

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if let Some(cur_dpi) = snap.current_hardware_dpi {
                            ui.label(
                                RichText::new(format!("DPI cảm biến: {cur_dpi} DPI"))
                                    .size(12.0)
                                    .strong()
                                    .color(PLASMA_BLUE),
                            );
                            ui.label(RichText::new("•").color(TEXT_MUTED));
                        }
                        let [r, g, b] = snap.current_led_color;
                        let led_col = if matches!(snap.led_mode, LedMode::Off) {
                            Color32::from_rgb(70, 75, 80)
                        } else {
                            Color32::from_rgb(r, g, b)
                        };
                        draw_status_dot(ui, led_col, 6.0);
                        ui.label(
                            RichText::new(format!("Đèn G304: #{r:02X}{g:02X}{b:02X}"))
                                .size(12.0)
                                .color(Color32::WHITE),
                        );
                    });
                });

                // Right column: Battery Telemetry
                cols[1].vertical(|ui| {
                    if let Some(bat) = &snap.battery {
                        let bat_color = if bat.percentage >= 50 {
                            COLOR_OK
                        } else if bat.percentage >= 20 {
                            COLOR_WARN
                        } else {
                            COLOR_ERR
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Pin AA G304:").strong());
                            ui.label(
                                RichText::new(format!("{}% ({})", bat.percentage, bat.status))
                                    .strong()
                                    .color(bat_color),
                            );
                            if let Some(mv) = bat.voltage_mv {
                                ui.label(
                                    RichText::new(format!(
                                        "• {:.2}V ({mv} mV)",
                                        mv as f32 / 1000.0
                                    ))
                                    .size(11.5)
                                    .color(TEXT_MUTED),
                                );
                            }
                        });
                        ui.add_space(4.0);
                        let progress = egui::ProgressBar::new(bat.percentage as f32 / 100.0)
                            .fill(bat_color)
                            .desired_height(10.0)
                            .corner_radius(CornerRadius::same(5));
                        ui.add(progress);
                        ui.label(
                            RichText::new(format!("Nguồn đo: {}", bat.source))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    } else {
                        ui.label(
                            RichText::new("Pin AA G304: Đang chờ dữ liệu...").color(TEXT_MUTED),
                        );
                        ui.label(
                            RichText::new("Hãy di chuột G304 để đánh thức cảm biến")
                                .size(11.5)
                                .color(TEXT_MUTED),
                        );
                    }
                });
            });

            if let ConnectionState::PermissionDenied { hidraw_path } = &snap.connection {
                ui.add_space(8.0);
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(246, 116, 0, 30))
                    .stroke(Stroke::new(1.0_f32, COLOR_WARN))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "Cảnh báo: Không thể mở {hidraw_path} do quyền hidraw. Cài udev rule một lần duy nhất bằng lệnh:"
                            ))
                            .color(Color32::from_rgb(255, 200, 130))
                            .strong(),
                        );
                        ui.code("./scripts/install.sh");
                    });
            }
        });
    }

    fn render_mode_and_polling(&mut self, ui: &mut egui::Ui, snap: &LiveState) {
        ui.columns(2, |cols| {
            // Mode card
            card_frame().show(&mut cols[0], |ui| {
                ui.label(
                    RichText::new("Cơ chế điều chỉnh khi ấn nút DPI")
                        .strong()
                        .size(14.0),
                );
                ui.add_space(6.0);
                for mode in [
                    ControlMode::Combined,
                    ControlMode::HardwareDpi,
                    ControlMode::KwinOnly,
                ] {
                    if ui
                        .radio_value(&mut self.draft_config.mode, mode, mode.label_vi())
                        .changed()
                    {
                        self.dirty = true;
                    }
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(self.draft_config.mode.description_vi())
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            });

            // Polling rate, Physical LED & KDE Plasma 6.3.6 options card
            card_frame().show(&mut cols[1], |ui| {
                ui.label(
                    RichText::new("Polling Rate, Đèn LED G304 & KDE Plasma 6.3.6")
                        .strong()
                        .size(14.0),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label("Tần số phản hồi:");
                    let active_rate = snap.polling_rate.unwrap_or(self.draft_config.polling_rate);
                    for rate in PollingRate::ALL {
                        let selected = active_rate == rate;
                        let btn = egui::Button::new(format!("{} Hz", rate.hz())).fill(if selected {
                            PLASMA_BLUE
                        } else {
                            Color32::from_rgb(44, 49, 54)
                        });
                        if ui.add(btn).clicked() {
                            self.draft_config.polling_rate = rate;
                            self.engine.send(EngineCommand::SetPollingRate(rate));
                        }
                    }
                });

                ui.add_space(6.0);

                // Physical G304 LED Mode selector
                ui.horizontal(|ui| {
                    ui.label("Đèn LED G304:");
                    let prev_led_mode = self.draft_config.led_mode;
                    egui::ComboBox::from_id_salt("g304_led_mode_combo")
                        .width(240.0)
                        .selected_text(self.draft_config.led_mode.label_vi())
                        .show_ui(ui, |ui| {
                            for m in [
                                LedMode::Static,
                                LedMode::FlashOnSwitch,
                                LedMode::Breathing,
                                LedMode::Off,
                            ] {
                                ui.selectable_value(
                                    &mut self.draft_config.led_mode,
                                    m,
                                    m.label_vi(),
                                );
                            }
                        });
                    if self.draft_config.led_mode != prev_led_mode {
                        let color = self.draft_config.current_preset().color;
                        self.engine.send(EngineCommand::SetLed {
                            color,
                            mode: self.draft_config.led_mode,
                        });
                        self.dirty = true;
                    }
                });

                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut self.draft_config.sync_led_with_preset,
                        "Đồng bộ màu đèn LED chuột G304 theo màu của từng mức DPI",
                    )
                    .changed()
                {
                    self.commit_config();
                }
                if ui
                    .checkbox(
                        &mut self.draft_config.show_kde_osd,
                        "Hiện thông báo OSD KDE Plasma 6 khi đổi mức DPI",
                    )
                    .changed()
                {
                    self.dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.draft_config.capture_dpi_button,
                        "Bắt trực tiếp nút DPI vật lý trên G304 (Host Mode + 0x8110)",
                    )
                    .changed()
                {
                    self.dirty = true;
                }
                if ui
                    .checkbox(
                        &mut self.draft_config.persist_kcminputrc,
                        "Ghi đè độ nhạy KWin vào kcminputrc (kwriteconfig6)",
                    )
                    .changed()
                {
                    self.dirty = true;
                }
            });
        });
    }

    fn render_presets(&mut self, ui: &mut egui::Ui, snap: &LiveState) {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Các mức độ nhạy & màu đèn LED (Liên kết chung khi ấn nút DPI)")
                        .strong()
                        .size(14.5),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_add = self.draft_config.presets.len() < 5;
                    if ui
                        .add_enabled(can_add, egui::Button::new("+ Thêm mức (tối đa 5)"))
                        .clicked()
                    {
                        self.draft_config.presets.push(SensitivityPreset {
                            name: format!("Mức {}", self.draft_config.presets.len() + 1),
                            color: [61, 174, 233],
                            hardware_dpi: 1200,
                            kwin_accel: 0.0,
                            accel_profile: AccelProfile::Flat,
                        });
                        self.dirty = true;
                    }
                });
            });

            ui.add_space(8.0);

            let hw_enabled = matches!(
                self.draft_config.mode,
                ControlMode::Combined | ControlMode::HardwareDpi
            );
            let kwin_enabled = matches!(
                self.draft_config.mode,
                ControlMode::Combined | ControlMode::KwinOnly
            );
            let dpi_min = snap.dpi_range.min;
            let dpi_max = snap.dpi_range.max;
            let dpi_step = snap.dpi_range.step.max(50);

            let mut remove_idx: Option<usize> = None;
            let mut activate_idx: Option<usize> = None;
            let mut preview_led: Option<[u8; 3]> = None;
            let preset_count = self.draft_config.presets.len();

            for (idx, preset) in self.draft_config.presets.iter_mut().enumerate() {
                let is_active = idx == snap.active_preset;
                let preset_col = Color32::from_rgb(preset.color[0], preset.color[1], preset.color[2]);
                let active_bg = blend_card_tint(BG_WINDOW, preset_col, 0.16);
                let frame = Frame::new()
                    .fill(if is_active { active_bg } else { BG_WINDOW })
                    .stroke(Stroke::new(
                        if is_active { 2.0_f32 } else { 1.0_f32 },
                        if is_active { preset_col } else { BORDER_SUBTLE },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10));

                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // Color picker badge synced directly to G304 physical RGB LED (0x8070)!
                        let mut srgb = preset_col;
                        if ui
                            .color_edit_button_srgba(&mut srgb)
                            .on_hover_text("Chọn màu đèn LED G304 cho mức DPI này")
                            .changed()
                        {
                            preset.color = [srgb.r(), srgb.g(), srgb.b()];
                            self.dirty = true;
                            if is_active && self.draft_config.sync_led_with_preset {
                                preview_led = Some(preset.color);
                            }
                        }

                        ui.label(
                            RichText::new(format!("#{}", idx + 1))
                                .strong()
                                .color(if is_active { preset_col } else { TEXT_MUTED }),
                        );

                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut preset.name).desired_width(170.0),
                            )
                            .changed()
                        {
                            self.dirty = true;
                        }

                        if is_active {
                            Frame::new()
                                .fill(preset_col)
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("ĐANG DÙNG")
                                            .size(11.0)
                                            .strong()
                                            .color(contrasting_text(preset_col)),
                                    );
                                });
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if preset_count > 1
                                && ui.button("Xóa").on_hover_text("Xóa mức này").clicked()
                            {
                                remove_idx = Some(idx);
                            }
                            let act_btn = if is_active {
                                egui::Button::new(
                                    RichText::new("Áp dụng lại")
                                        .color(contrasting_text(preset_col))
                                        .strong(),
                                )
                                .fill(preset_col)
                            } else {
                                egui::Button::new("Kích hoạt")
                            };
                            if ui.add(act_btn).clicked() {
                                activate_idx = Some(idx);
                            }
                        });
                    });

                    ui.add_space(6.0);

                    ui.columns(2, |cols| {
                        cols[0].add_enabled_ui(hw_enabled, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("DPI G304:");
                                let slider = egui::Slider::new(
                                    &mut preset.hardware_dpi,
                                    dpi_min..=dpi_max,
                                )
                                .step_by(dpi_step as f64)
                                .suffix(" DPI");
                                if ui.add(slider).changed() {
                                    self.dirty = true;
                                }
                            });
                        });

                        cols[1].add_enabled_ui(kwin_enabled, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("KWin:");
                                let slider = egui::Slider::new(&mut preset.kwin_accel, -1.0..=1.0)
                                    .step_by(0.05)
                                    .fixed_decimals(2);
                                if ui.add(slider).changed() {
                                    self.dirty = true;
                                }

                                egui::ComboBox::from_id_salt(format!("accel_profile_{idx}"))
                                    .width(120.0)
                                    .selected_text(match preset.accel_profile {
                                        AccelProfile::Flat => "Flat",
                                        AccelProfile::Adaptive => "Adaptive",
                                    })
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_value(
                                                &mut preset.accel_profile,
                                                AccelProfile::Flat,
                                                AccelProfile::Flat.label_vi(),
                                            )
                                            .changed()
                                        {
                                            self.dirty = true;
                                        }
                                        if ui
                                            .selectable_value(
                                                &mut preset.accel_profile,
                                                AccelProfile::Adaptive,
                                                AccelProfile::Adaptive.label_vi(),
                                            )
                                            .changed()
                                        {
                                            self.dirty = true;
                                        }
                                    });
                            });
                        });
                    });
                });

                ui.add_space(6.0);
            }

            if let Some(color) = preview_led {
                self.engine.send(EngineCommand::SetLed {
                    color,
                    mode: self.draft_config.led_mode,
                });
            }

            if let Some(idx) = remove_idx {
                self.draft_config.presets.remove(idx);
                self.draft_config.sanitize();
                self.dirty = true;
            }

            if let Some(idx) = activate_idx {
                self.draft_config.active_preset = idx;
                self.commit_config();
                self.engine.send(EngineCommand::ActivatePreset(idx));
            }
        });
    }

    fn render_footer(&mut self, ui: &mut egui::Ui, snap: &LiveState) {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    if let Some(kdev) = &snap.kwin_device {
                        ui.label(
                            RichText::new(format!(
                                "KWin Plasma 6.3.6: {} ({}) • accel {:+.2} • {}",
                                kdev.name,
                                kdev.sys_name,
                                kdev.pointer_acceleration,
                                kdev.profile.label_vi()
                            ))
                            .size(12.0)
                            .color(COLOR_OK),
                        );
                    } else if let Some(err) = &snap.kwin_error {
                        ui.label(
                            RichText::new(format!("KWin D-Bus: {err}"))
                                .size(12.0)
                                .color(COLOR_WARN),
                        );
                    } else {
                        ui.label(
                            RichText::new("KWin Plasma 6.3.6: Đang kiểm tra...")
                                .size(12.0)
                                .color(TEXT_MUTED),
                        );
                    }
                    ui.label(
                        RichText::new(format!("Sự kiện gần nhất: {}", snap.last_event))
                            .size(11.5)
                            .color(TEXT_MUTED),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let save_btn = egui::Button::new(
                        RichText::new(if self.dirty {
                            "Lưu & đồng bộ *"
                        } else {
                            "Đã đồng bộ"
                        })
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(if self.dirty {
                        COLOR_OK
                    } else {
                        Color32::from_rgb(54, 62, 69)
                    });
                    if ui.add(save_btn).clicked() {
                        self.commit_config();
                    }

                    if ui.button("Mặc định").clicked() {
                        self.draft_config = AppConfig::default();
                        self.commit_config();
                    }
                });
            });
        });
    }
}

impl eframe::App for G304App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Repaint periodically so physical DPI button presses, LED color & battery stay live
        ctx.request_repaint_after(Duration::from_millis(120));

        let snap = self.engine.snapshot();
        if snap.active_preset != self.last_synced_preset {
            self.last_synced_preset = snap.active_preset;
            self.draft_config.active_preset = snap.active_preset;
        }
        if !self.dirty && self.draft_config != snap.config {
            self.draft_config = snap.config.clone();
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_WINDOW).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.render_header(ui, &snap);
                    ui.add_space(10.0);
                    self.render_mode_and_polling(ui, &snap);
                    ui.add_space(10.0);
                    self.render_presets(ui, &snap);
                    ui.add_space(10.0);
                    self.render_footer(ui, &snap);
                });
            });
    }
}

fn card_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

fn draw_status_dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}
