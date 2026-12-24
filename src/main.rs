use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use g304_kde::config::AppConfig;
use g304_kde::daemon::{ConnectionState, run_headless_daemon};
use g304_kde::hidpp::features::{LedMode, PollingRate, read_sysfs_g304_battery};
use g304_kde::hidpp::{G304Device, discover_g304_devices};
use g304_kde::ipc::{self, IpcRequest, IpcResponse};
use g304_kde::kde::apply_kde_for_preset;
use g304_kde::kde::kwin::{AccelProfile, KwinController};
use g304_kde::kde::osd::{app_icon_name, show_kde_osd};

#[derive(Parser, Debug)]
#[command(
    name = "g304-kde",
    version,
    about = "Điều khiển độ nhạy, nút DPI & đèn LED chuột Logitech G304 cho Linux KDE Plasma 6.3.6"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Mở giao diện GUI đầy đủ (tự liên kết chung với daemon nền nếu đang chạy)
    Gui,
    /// Chạy nền lắng nghe nút DPI vật lý G304, đồng bộ đèn LED & KDE OSD + mở IPC chung
    Daemon,
    /// Dừng daemon chạy nền g304-kde (nếu đang chạy)
    StopDaemon,
    /// Kiểm tra trạng thái chuột G304, pin, đèn LED và KWin Plasma 6.3.6
    Status,
    /// Đặt DPI phần cứng trực tiếp trên chuột G304 (200..=12000, bước 50)
    SetDpi { dpi: u16 },
    /// Đặt độ nhạy KWin Plasma 6.3.6 (-1.0..=1.0)
    SetKwin {
        accel: f64,
        #[arg(long, default_value_t = false)]
        adaptive: bool,
    },
    /// Đặt Polling Rate của G304 (125, 250, 500, 1000 Hz)
    SetRate { hz: u16 },
    /// Đặt màu đèn LED vật lý trên chuột G304 (mã màu hex, ví dụ: #3DAEE9 hoặc FF8C30)
    SetLed {
        /// Mã màu RGB dạng hex (ví dụ: #3DAEE9 hoặc FF0000)
        hex: String,
        /// Chế độ đèn: static | flash | breathing | off
        #[arg(long, default_value = "static")]
        mode: String,
    },
    /// Chuyển sang mức độ nhạy kế tiếp (đồng bộ DPI + đèn LED + KWin + KDE OSD)
    Next,
    /// Hiển thị thử thông báo OSD của KDE Plasma 6.3.6
    TestOsd {
        #[arg(default_value = "G304 • 1600 DPI | KWin +0.00")]
        message: String,
    },
}

fn parse_hex_color(input: &str) -> Result<[u8; 3]> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 {
        bail!("Mã màu hex phải có đúng 6 ký tự (ví dụ: #3DAEE9 hoặc FF8C30)");
    }
    let r = u8::from_str_radix(&s[0..2], 16)?;
    let g = u8::from_str_radix(&s[2..4], 16)?;
    let b = u8::from_str_radix(&s[4..6], 16)?;
    Ok([r, g, b])
}

fn parse_led_mode(mode: &str) -> Result<LedMode> {
    match mode.to_lowercase().as_str() {
        "static" | "on" => Ok(LedMode::Static),
        "flash" | "flash_on_switch" => Ok(LedMode::FlashOnSwitch),
        "breathing" | "breath" => Ok(LedMode::Breathing),
        "off" => Ok(LedMode::Off),
        _ => bail!("Chế độ đèn không hợp lệ (hỗ trợ: static, flash, breathing, off)"),
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let mut cfg = AppConfig::load().unwrap_or_default();

    match cli.command.unwrap_or(Command::Gui) {
        Command::Gui => g304_kde::gui::run_gui(cfg),
        Command::Daemon => run_headless_daemon(cfg),
        Command::StopDaemon => {
            match ipc::send_request(&IpcRequest::Shutdown) {
                Ok(IpcResponse::Ok { message, .. }) => {
                    println!("{message}");
                }
                Ok(_) => {
                    println!("Đã gửi yêu cầu dừng daemon g304-kde.");
                }
                Err(_) => {
                    println!("Daemon g304-kde hiện không chạy.");
                }
            }
            Ok(())
        }
        Command::Status => {
            println!("=== Logitech G304 — KDE Plasma 6.3.6 ===");
            println!("File cấu hình: {}", AppConfig::config_path().display());

            // Prefer querying the running shared daemon so we never disturb active Host Mode / Button Spy
            if let Ok(IpcResponse::State { state }) = ipc::send_request(&IpcRequest::GetState) {
                println!(
                    "Liên kết chung (IPC): ĐANG CHẠY ({})",
                    ipc::socket_path().display()
                );
                println!("Chế độ hiện tại: {}", state.config.mode.label_vi());
                let p = state.config.current_preset();
                println!(
                    "Mức đang chọn: #{} ({} — {} DPI | KWin {:+.2} | LED #{:02X}{:02X}{:02X})",
                    state.active_preset + 1,
                    p.name,
                    state.current_hardware_dpi.unwrap_or(p.hardware_dpi),
                    p.kwin_accel,
                    state.current_led_color[0],
                    state.current_led_color[1],
                    state.current_led_color[2]
                );
                println!("Chế độ đèn LED: {}", state.led_mode.label_vi());
                match &state.connection {
                    ConnectionState::Connected {
                        hidraw_path,
                        device_name,
                        protocol,
                        has_led_control,
                        has_button_spy,
                        ..
                    } => {
                        println!(
                            "Kết nối HID++: OK ({device_name} tại {hidraw_path}, {protocol}, ButtonSpy={has_button_spy}, LED={has_led_control})"
                        );
                    }
                    other => println!("Kết nối HID++: {other:?}"),
                }
                if let Some(rate) = state.polling_rate {
                    println!("Polling Rate: {} Hz", rate.hz());
                }
                if let Some(bat) = state.battery {
                    match bat.voltage_mv {
                        Some(mv) => println!(
                            "Pin G304: {}% ({mv} mV, {}, nguồn: {})",
                            bat.percentage, bat.status, bat.source
                        ),
                        None => println!(
                            "Pin G304: {}% ({}, nguồn: {})",
                            bat.percentage, bat.status, bat.source
                        ),
                    }
                }
                if let Some(kdev) = state.kwin_device {
                    println!(
                        "KWin Plasma 6.3.6: {} ({}) — accel={:+.2}, profile={}",
                        kdev.name,
                        kdev.dbus_path,
                        kdev.pointer_acceleration,
                        kdev.profile.label_vi()
                    );
                } else if let Some(err) = state.kwin_error {
                    println!("KWin Plasma 6.3.6: {err}");
                }
                println!("Sự kiện gần nhất: {}", state.last_event);
                return Ok(());
            }

            println!("Liên kết chung (IPC): Daemon nền chưa chạy (kiểm tra trực tiếp)");
            println!("Chế độ hiện tại: {}", cfg.mode.label_vi());
            let p = cfg.current_preset();
            println!(
                "Mức đang chọn: #{} ({} — {} DPI | KWin {:+.2} | LED #{:02X}{:02X}{:02X})",
                cfg.active_preset + 1,
                p.name,
                p.hardware_dpi,
                p.kwin_accel,
                p.color[0],
                p.color[1],
                p.color[2]
            );

            let discovered = discover_g304_devices();
            if discovered.is_empty() {
                println!("HID++ hidraw: Không phát hiện thiết bị G304 nào.");
            } else {
                for d in &discovered {
                    println!(
                        "HID++ hidraw: {} ({} — {:04x}:{:04x}, driver={})",
                        d.hidraw_path.display(),
                        d.name,
                        d.vendor_id,
                        d.product_id,
                        d.driver
                    );
                }
            }

            match G304Device::open() {
                Ok(mut dev) => {
                    println!(
                        "Kết nối HID++: OK (HID++ {}.{}, ButtonSpy(0x8110)={}, LED(0x8070)={})",
                        dev.protocol_version.0,
                        dev.protocol_version.1,
                        dev.has_feature(g304_kde::hidpp::protocol::feature_id::MOUSE_BUTTON_SPY),
                        dev.has_feature(g304_kde::hidpp::protocol::feature_id::COLOR_LED_EFFECTS)
                    );
                    if let Ok((cur, def)) = dev.get_dpi() {
                        println!("DPI phần cứng hiện tại: {cur} DPI (mặc định {def} DPI)");
                    }
                    if let Ok(rate) = dev.get_polling_rate() {
                        println!("Polling Rate: {} Hz", rate.hz());
                    }
                    if let Some(bat) = dev.get_battery() {
                        match bat.voltage_mv {
                            Some(mv) => println!(
                                "Pin G304: {}% ({mv} mV, {}, nguồn: {})",
                                bat.percentage, bat.status, bat.source
                            ),
                            None => println!(
                                "Pin G304: {}% ({}, nguồn: {})",
                                bat.percentage, bat.status, bat.source
                            ),
                        }
                    }
                }
                Err(e) => {
                    println!("Kết nối HID++: {e}");
                    if let Some(bat) = read_sysfs_g304_battery() {
                        println!(
                            "Pin G304 (sysfs): {}% ({}, nguồn: {})",
                            bat.percentage, bat.status, bat.source
                        );
                    }
                }
            }

            match KwinController::connect().and_then(|c| c.find_g304_mouse()) {
                Ok(kdev) => {
                    println!(
                        "KWin Plasma 6.3.6: {} ({}) — accel={:+.2}, profile={}",
                        kdev.name,
                        kdev.dbus_path,
                        kdev.pointer_acceleration,
                        kdev.profile.label_vi()
                    );
                }
                Err(e) => println!("KWin Plasma 6.3.6: {e}"),
            }
            Ok(())
        }
        Command::SetDpi { dpi } => {
            if let Ok(IpcResponse::Ok { message, .. }) =
                ipc::send_request(&IpcRequest::SetHardwareDpi { dpi })
            {
                println!("{message}");
                return Ok(());
            }
            let mut dev = G304Device::open()?;
            let applied = dev.set_dpi(dpi)?;
            println!("Đã đặt DPI phần cứng G304 = {applied} DPI");
            if cfg.show_kde_osd {
                let _ = show_kde_osd(app_icon_name(), &format!("G304 • {applied} DPI"));
            }
            Ok(())
        }
        Command::SetKwin { accel, adaptive } => {
            let profile = if adaptive {
                AccelProfile::Adaptive
            } else {
                AccelProfile::Flat
            };
            if let Ok(IpcResponse::Ok { message, .. }) =
                ipc::send_request(&IpcRequest::SetKwin { accel, profile })
            {
                println!("{message}");
                return Ok(());
            }
            let ctrl = KwinController::connect()?;
            let dev = ctrl.apply_sensitivity(accel, profile, cfg.persist_kcminputrc)?;
            println!(
                "Đã đặt KWin ({}) pointerAcceleration = {:+.2} ({})",
                dev.sys_name,
                dev.pointer_acceleration,
                dev.profile.label_vi()
            );
            if cfg.show_kde_osd {
                let _ = show_kde_osd(
                    app_icon_name(),
                    &format!("G304 • KWin {:+.2}", dev.pointer_acceleration),
                );
            }
            Ok(())
        }
        Command::SetRate { hz } => {
            let Some(rate) = PollingRate::from_hz(hz) else {
                bail!("Polling rate phải là 125, 250, 500 hoặc 1000 Hz");
            };
            if let Ok(IpcResponse::Ok { message, .. }) =
                ipc::send_request(&IpcRequest::SetPollingRate { rate })
            {
                println!("{message}");
                return Ok(());
            }
            let mut dev = G304Device::open()?;
            dev.set_polling_rate(rate)?;
            cfg.polling_rate = rate;
            let _ = cfg.save();
            println!("Đã đặt Polling Rate G304 = {} Hz", rate.hz());
            Ok(())
        }
        Command::SetLed { hex, mode } => {
            let color = parse_hex_color(&hex)?;
            let led_mode = parse_led_mode(&mode)?;
            if let Ok(IpcResponse::Ok { message, .. }) =
                ipc::send_request(&IpcRequest::SetLed { color, mode: led_mode })
            {
                println!("{message}");
                return Ok(());
            }
            let mut dev = G304Device::open()?;
            dev.set_led_color(color, led_mode)?;
            dev.keep_led_on_drop();
            println!(
                "Đã đặt màu đèn LED G304 -> #{:02X}{:02X}{:02X} ({})",
                color[0],
                color[1],
                color[2],
                led_mode.label_vi()
            );
            Ok(())
        }
        Command::Next => {
            if let Ok(IpcResponse::Ok { message, state }) =
                ipc::send_request(&IpcRequest::CycleNextPreset)
            {
                let p = state.config.current_preset();
                println!(
                    "{message} ({} DPI | KWin {:+.2} | LED #{:02X}{:02X}{:02X})",
                    state.current_hardware_dpi.unwrap_or(p.hardware_dpi),
                    p.kwin_accel,
                    p.color[0],
                    p.color[1],
                    p.color[2]
                );
                return Ok(());
            }
            cfg.active_preset = cfg.next_preset_index();
            cfg.save()?;
            let preset = cfg.current_preset();
            let mut actual_dpi = None;
            if let Ok(mut dev) = G304Device::open() {
                if let Ok(applied) = dev.set_dpi(preset.hardware_dpi) {
                    actual_dpi = Some(applied);
                }
                if cfg.sync_led_with_preset {
                    let _ = dev.set_led_color(preset.color, cfg.led_mode);
                    dev.keep_led_on_drop();
                }
            }
            let _ = apply_kde_for_preset(
                preset,
                cfg.mode,
                actual_dpi,
                cfg.show_kde_osd,
                cfg.persist_kcminputrc,
            );
            println!(
                "Đã chuyển sang mức #{}: {} ({} DPI | KWin {:+.2} | LED #{:02X}{:02X}{:02X})",
                cfg.active_preset + 1,
                preset.name,
                actual_dpi.unwrap_or(preset.hardware_dpi),
                preset.kwin_accel,
                preset.color[0],
                preset.color[1],
                preset.color[2]
            );
            Ok(())
        }
        Command::TestOsd { message } => {
            show_kde_osd(app_icon_name(), &message)?;
            println!("Đã gửi KDE Plasma 6 OSD: {message}");
            Ok(())
        }
    }
}
