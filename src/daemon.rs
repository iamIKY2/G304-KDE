use std::io::ErrorKind;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info, warn};

use crate::config::{AppConfig, ControlMode};
use crate::hidpp::G304Device;
use crate::hidpp::features::{
    BatteryInfo, DpiRange, LedMode, MouseEvent, PollingRate, read_sysfs_g304_battery,
};
use crate::hidpp::protocol::{HidppError, feature_id};
use crate::ipc::{self, IpcRequest, IpcResponse};
use crate::kde::apply_kde_for_preset;
use crate::kde::kwin::{AccelProfile, KwinController, KwinMouseDevice};
use crate::kde::osd::show_kde_osd;

/// Connection state shared between the background G304 engine, IPC clients, and the GUI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConnectionState {
    Connecting,
    Connected {
        hidraw_path: String,
        device_name: String,
        serial: String,
        protocol: String,
        dpi_cid: u16,
        #[serde(default)]
        has_led_control: bool,
        #[serde(default)]
        has_button_spy: bool,
    },
    PermissionDenied {
        hidraw_path: String,
    },
    Disconnected {
        reason: String,
    },
}

/// Snapshot of live G304 & KDE Plasma 6.3.6 telemetry for the GUI / CLI / IPC views.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveState {
    pub connection: ConnectionState,
    pub active_preset: usize,
    pub current_hardware_dpi: Option<u16>,
    pub dpi_range: DpiRange,
    pub polling_rate: Option<PollingRate>,
    pub current_led_color: [u8; 3],
    pub led_mode: LedMode,
    pub battery: Option<BatteryInfo>,
    pub kwin_device: Option<KwinMouseDevice>,
    pub kwin_error: Option<String>,
    pub last_event: String,
    pub shared_daemon_connected: bool,
    pub config: AppConfig,
}

impl LiveState {
    pub fn new(config: AppConfig) -> Self {
        let led_color = config.current_preset().color;
        let led_mode = config.led_mode;
        Self {
            connection: ConnectionState::Connecting,
            active_preset: config.active_preset,
            current_hardware_dpi: None,
            dpi_range: DpiRange::default(),
            polling_rate: Some(config.polling_rate),
            current_led_color: led_color,
            led_mode,
            battery: read_sysfs_g304_battery(),
            kwin_device: None,
            kwin_error: None,
            last_event: "Đang khởi động dịch vụ G304...".to_string(),
            shared_daemon_connected: false,
            config,
        }
    }
}

/// Commands sent from the GUI or IPC server to the G304 engine loop.
#[derive(Debug)]
pub enum EngineCommand {
    /// Update configuration, save to disk, and immediately sync LED color/mode if changed.
    UpdateConfig(AppConfig),
    /// Immediately activate a specific preset index (DPI + LED + KWin + KDE OSD).
    ActivatePreset(usize),
    /// Cycle to the next preset stage (same action as pressing the physical DPI button).
    CycleNextPreset,
    /// Set mouse polling rate (125/250/500/1000 Hz).
    SetPollingRate(PollingRate),
    /// Immediately preview/set physical G304 LED color & mode (`0x8070`).
    SetLed { color: [u8; 3], mode: LedMode },
    /// Directly set G304 hardware DPI (`0x2201`).
    SetHardwareDpi { dpi: u16 },
    /// Directly set KDE Plasma 6.3.6 KWin pointer acceleration & profile.
    SetKwin { accel: f64, profile: AccelProfile },
    /// Force re-reading battery, DPI, and KWin device info.
    RefreshTelemetry,
    /// Trigger a test KDE Plasma 6.3.6 OSD popup.
    TestOsd,
    /// Stop the engine cleanly.
    Shutdown,
}

struct Envelope {
    cmd: EngineCommand,
    reply: Option<mpsc::Sender<IpcResponse>>,
}

/// Backend handle used by the GUI: either linked to the shared background daemon via Unix IPC,
/// or running an embedded engine locally (which also exposes the shared IPC socket).
pub struct EngineHandle(EngineBackend);

enum EngineBackend {
    RemoteIpc {
        state: Arc<Mutex<LiveState>>,
        tx: mpsc::Sender<IpcRequest>,
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    },
    Local {
        state: Arc<Mutex<LiveState>>,
        tx: mpsc::Sender<Envelope>,
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
        ipc_join: Option<JoinHandle<()>>,
    },
}

impl EngineHandle {
    /// Connect to an already-running `g304-kde daemon` over Unix IPC for shared live sync,
    /// automatically starting the background daemon if it is not yet running so closing the GUI
    /// window never disables DPI button capture, LED sync, or KWin sensitivity control.
    pub fn connect_or_spawn(initial_config: AppConfig) -> Self {
        if let Some(state) = ensure_background_daemon() {
            info!(
                "Đã liên kết chung với daemon nền g304-kde qua {}",
                ipc::socket_path().display()
            );
            return Self(Self::spawn_remote_client(state));
        }

        warn!("Không thể khởi chạy daemon nền độc lập — chuyển sang chế độ cục bộ trong GUI");
        Self(Self::spawn_local(initial_config))
    }

    fn spawn_remote_client(initial_state: LiveState) -> EngineBackend {
        let state = Arc::new(Mutex::new(initial_state));
        let (tx, rx) = mpsc::channel::<IpcRequest>();
        let stop = Arc::new(AtomicBool::new(false));

        let state_bg = Arc::clone(&state);
        let stop_bg = Arc::clone(&stop);

        let join = thread::Builder::new()
            .name("g304-ipc-client".to_string())
            .spawn(move || {
                while !stop_bg.load(Ordering::SeqCst) {
                    // Drain any commands from GUI first
                    let mut had_cmd = false;
                    while let Ok(req) = rx.try_recv() {
                        had_cmd = true;
                        match ipc::send_request(&req) {
                            Ok(IpcResponse::State { state: mut s })
                            | Ok(IpcResponse::Ok { state: mut s, .. }) => {
                                s.shared_daemon_connected = true;
                                if let Ok(mut guard) = state_bg.lock() {
                                    *guard = s;
                                }
                            }
                            Ok(IpcResponse::Error { message }) => {
                                if let Ok(mut guard) = state_bg.lock() {
                                    guard.last_event = format!("Lỗi daemon: {message}");
                                }
                            }
                            Err(e) => {
                                if let Ok(mut guard) = state_bg.lock() {
                                    guard.shared_daemon_connected = false;
                                    guard.last_event =
                                        format!("Mất liên kết với daemon nền: {e}");
                                }
                            }
                        }
                    }

                    // Periodic live state sync from shared daemon
                    if !had_cmd {
                        match ipc::send_request(&IpcRequest::GetState) {
                            Ok(IpcResponse::State { state: mut s }) => {
                                s.shared_daemon_connected = true;
                                if let Ok(mut guard) = state_bg.lock() {
                                    *guard = s;
                                }
                            }
                            Err(_) => {
                                if let Ok(mut guard) = state_bg.lock() {
                                    guard.shared_daemon_connected = false;
                                }
                            }
                            _ => {}
                        }
                    }

                    thread::sleep(Duration::from_millis(120));
                }
            })
            .expect("spawn g304 ipc client thread");

        EngineBackend::RemoteIpc {
            state,
            tx,
            stop,
            join: Some(join),
        }
    }

    fn spawn_local(initial_config: AppConfig) -> EngineBackend {
        let state = Arc::new(Mutex::new(LiveState::new(initial_config.clone())));
        let (tx, rx) = mpsc::channel::<Envelope>();
        let stop = Arc::new(AtomicBool::new(false));

        let ipc_join = match ipc::bind_server() {
            Ok(listener) => Some(spawn_ipc_server_thread(
                listener,
                tx.clone(),
                Arc::clone(&state),
                Arc::clone(&stop),
            )),
            Err(e) => {
                debug!("Không mở được IPC socket nội bộ (bỏ qua): {e}");
                None
            }
        };

        let state_bg = Arc::clone(&state);
        let stop_bg = Arc::clone(&stop);

        let join = thread::Builder::new()
            .name("g304-hidpp-engine".to_string())
            .spawn(move || {
                run_engine_loop(initial_config, state_bg, rx, stop_bg);
            })
            .expect("spawn g304 engine thread");

        EngineBackend::Local {
            state,
            tx,
            stop,
            join: Some(join),
            ipc_join,
        }
    }

    pub fn send(&self, cmd: EngineCommand) {
        match &self.0 {
            EngineBackend::RemoteIpc { tx, .. } => {
                if let Some(req) = engine_cmd_to_ipc(cmd) {
                    let _ = tx.send(req);
                }
            }
            EngineBackend::Local { tx, .. } => {
                let _ = tx.send(Envelope { cmd, reply: None });
            }
        }
    }

    pub fn snapshot(&self) -> LiveState {
        let lock = match &self.0 {
            EngineBackend::RemoteIpc { state, .. } | EngineBackend::Local { state, .. } => state,
        };
        lock.lock()
            .map(|s| s.clone())
            .unwrap_or_else(|e| e.into_inner().clone())
    }

    pub fn stop(&mut self) {
        match &mut self.0 {
            EngineBackend::RemoteIpc { stop, join, .. } => {
                stop.store(true, Ordering::SeqCst);
                if let Some(h) = join.take() {
                    let _ = h.join();
                }
            }
            EngineBackend::Local {
                tx,
                stop,
                join,
                ipc_join,
                ..
            } => {
                stop.store(true, Ordering::SeqCst);
                let _ = tx.send(Envelope {
                    cmd: EngineCommand::Shutdown,
                    reply: None,
                });
                if let Some(h) = join.take() {
                    let _ = h.join();
                }
                if let Some(h) = ipc_join.take() {
                    let _ = h.join();
                }
                ipc::cleanup_socket();
            }
        }
    }
}

impl Drop for EngineHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

fn engine_cmd_to_ipc(cmd: EngineCommand) -> Option<IpcRequest> {
    match cmd {
        EngineCommand::UpdateConfig(config) => Some(IpcRequest::UpdateConfig { config }),
        EngineCommand::ActivatePreset(index) => Some(IpcRequest::ActivatePreset { index }),
        EngineCommand::CycleNextPreset => Some(IpcRequest::CycleNextPreset),
        EngineCommand::SetPollingRate(rate) => Some(IpcRequest::SetPollingRate { rate }),
        EngineCommand::SetLed { color, mode } => Some(IpcRequest::SetLed { color, mode }),
        EngineCommand::SetHardwareDpi { dpi } => Some(IpcRequest::SetHardwareDpi { dpi }),
        EngineCommand::SetKwin { accel, profile } => Some(IpcRequest::SetKwin { accel, profile }),
        EngineCommand::RefreshTelemetry => Some(IpcRequest::RefreshTelemetry),
        EngineCommand::TestOsd => Some(IpcRequest::TestOsd),
        EngineCommand::Shutdown => None,
    }
}

fn wait_for_daemon_ipc(timeout: Duration) -> Option<LiveState> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Ok(IpcResponse::State { mut state }) = ipc::send_request(&IpcRequest::GetState) {
            state.shared_daemon_connected = true;
            return Some(state);
        }
        thread::sleep(Duration::from_millis(50));
    }
    None
}

fn try_start_systemd_user_daemon() -> bool {
    let status = std::process::Command::new("systemctl")
        .args(["--user", "start", "g304-kde-daemon.service"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    matches!(status, Ok(s) if s.success())
}

fn spawn_detached_daemon_process() -> bool {
    use std::os::unix::process::CommandExt;

    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("daemon")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // Detach into its own session so closing the GUI window or terminal never stops the daemon.
    // SAFETY: `setsid()` is async-signal-safe and requires no Rust allocations.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    match cmd.spawn() {
        Ok(_) => true,
        Err(e) => {
            warn!("Không thể khởi chạy tiến trình daemon nền độc lập: {e}");
            false
        }
    }
}

/// Ensure a background `g304-kde daemon` is running (preferring systemd --user, falling back to
/// a detached background process) and return its live state once IPC is reachable.
pub fn ensure_background_daemon() -> Option<LiveState> {
    if let Ok(IpcResponse::State { mut state }) = ipc::send_request(&IpcRequest::GetState) {
        state.shared_daemon_connected = true;
        return Some(state);
    }

    if try_start_systemd_user_daemon()
        && let Some(state) = wait_for_daemon_ipc(Duration::from_millis(1500))
    {
        info!("Đã tự động khởi chạy dịch vụ systemd g304-kde-daemon.service");
        return Some(state);
    }

    if spawn_detached_daemon_process()
        && let Some(state) = wait_for_daemon_ipc(Duration::from_millis(1500))
    {
        info!("Đã tự động khởi chạy tiến trình daemon nền g304-kde độc lập");
        return Some(state);
    }

    None
}

/// Run the standalone headless background daemon with shared Unix socket IPC (blocks until SIGINT/SIGTERM).
pub fn run_headless_daemon(config: AppConfig) -> Result<()> {
    if ipc::is_daemon_running() {
        info!(
            "Daemon g304-kde đã đang chạy tại {} — không cần khởi chạy trùng lặp.",
            ipc::socket_path().display()
        );
        return Ok(());
    }

    info!("Khởi động daemon g304-kde (HID++ 2.0 + LED 0x8070 + IPC) cho KDE Plasma 6.3.6...");
    let listener = ipc::bind_server()?;
    info!(
        "Shared IPC socket sẵn sàng tại {}",
        ipc::socket_path().display()
    );

    let state = Arc::new(Mutex::new(LiveState::new(config.clone())));
    let (tx, rx) = mpsc::channel::<Envelope>();
    let stop = Arc::new(AtomicBool::new(false));

    let stop_sig = Arc::clone(&stop);
    ctrlc::set_handler(move || {
        info!("Nhận tín hiệu dừng — đang khôi phục nút DPI & LED G304 rồi thoát...");
        stop_sig.store(true, Ordering::SeqCst);
    })?;

    let ipc_thread =
        spawn_ipc_server_thread(listener, tx, Arc::clone(&state), Arc::clone(&stop));

    run_engine_loop(config, state, rx, stop);

    let _ = ipc_thread.join();
    ipc::cleanup_socket();
    info!("Daemon g304-kde đã dừng sạch sẽ.");
    Ok(())
}

fn spawn_ipc_server_thread(
    listener: UnixListener,
    tx: mpsc::Sender<Envelope>,
    state: Arc<Mutex<LiveState>>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::Builder::new()
        .name("g304-ipc-server".to_string())
        .spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
                        match ipc::read_frame::<IpcRequest>(&mut stream) {
                            Ok(IpcRequest::GetState) => {
                                let snap = state
                                    .lock()
                                    .map(|s| s.clone())
                                    .unwrap_or_else(|e| e.into_inner().clone());
                                let _ = ipc::write_frame(
                                    &mut stream,
                                    &IpcResponse::State { state: snap },
                                );
                            }
                            Ok(req) => {
                                let (rtx, rrx) = mpsc::channel();
                                let cmd = match req {
                                    IpcRequest::UpdateConfig { config } => {
                                        EngineCommand::UpdateConfig(config)
                                    }
                                    IpcRequest::ActivatePreset { index } => {
                                        EngineCommand::ActivatePreset(index)
                                    }
                                    IpcRequest::CycleNextPreset => EngineCommand::CycleNextPreset,
                                    IpcRequest::SetPollingRate { rate } => {
                                        EngineCommand::SetPollingRate(rate)
                                    }
                                    IpcRequest::SetLed { color, mode } => {
                                        EngineCommand::SetLed { color, mode }
                                    }
                                    IpcRequest::SetHardwareDpi { dpi } => {
                                        EngineCommand::SetHardwareDpi { dpi }
                                    }
                                    IpcRequest::SetKwin { accel, profile } => {
                                        EngineCommand::SetKwin { accel, profile }
                                    }
                                    IpcRequest::RefreshTelemetry => EngineCommand::RefreshTelemetry,
                                    IpcRequest::TestOsd => EngineCommand::TestOsd,
                                    IpcRequest::Shutdown => EngineCommand::Shutdown,
                                    IpcRequest::GetState => unreachable!(),
                                };
                                if tx.send(Envelope { cmd, reply: Some(rtx) }).is_ok() {
                                    let resp = rrx
                                        .recv_timeout(Duration::from_millis(1200))
                                        .unwrap_or_else(|_| IpcResponse::Error {
                                            message: "Hết thời gian chờ engine xử lý".into(),
                                        });
                                    let _ = ipc::write_frame(&mut stream, &resp);
                                }
                            }
                            Err(e) => {
                                debug!("Lỗi đọc gói IPC: {e}");
                            }
                        }
                    }
                    Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(25));
                    }
                    Err(e) => {
                        warn!("Lỗi accept Unix socket IPC: {e}");
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        })
        .expect("spawn g304 ipc server thread")
}

fn run_engine_loop(
    mut cfg: AppConfig,
    state: Arc<Mutex<LiveState>>,
    rx: mpsc::Receiver<Envelope>,
    stop: Arc<AtomicBool>,
) {
    let mut device: Option<G304Device> = None;
    let mut last_reconnect_try = Instant::now() - Duration::from_secs(10);
    let mut last_battery_poll = Instant::now() - Duration::from_secs(60);
    let mut last_dpi_button_event = Instant::now() - Duration::from_secs(10);
    let mut led_flash_deadline: Option<Instant> = None;

    refresh_kwin_state(&state);

    while !stop.load(Ordering::SeqCst) {
        // 1. Drain any pending commands from GUI or IPC clients
        while let Ok(env) = rx.try_recv() {
            let reply_msg = match env.cmd {
                EngineCommand::Shutdown => {
                    stop.store(true, Ordering::SeqCst);
                    Some("Đang dừng daemon g304-kde...".to_string())
                }
                EngineCommand::UpdateConfig(mut new_cfg) => {
                    new_cfg.sanitize();
                    let capture_changed = new_cfg.capture_dpi_button != cfg.capture_dpi_button;
                    let active_led_changed = new_cfg.led_mode != cfg.led_mode
                        || new_cfg.sync_led_with_preset != cfg.sync_led_with_preset
                        || new_cfg.current_preset().color != cfg.current_preset().color;
                    cfg = new_cfg;
                    let _ = cfg.save();

                    if capture_changed {
                        if let Some(dev) = device.as_mut() {
                            if cfg.capture_dpi_button {
                                let _ = dev.enable_host_dpi_capture();
                            } else {
                                dev.restore_default_dpi_button();
                            }
                        }
                    }

                    if active_led_changed {
                        apply_preset_led(
                            &cfg,
                            device.as_mut(),
                            &state,
                            &mut led_flash_deadline,
                        );
                    }

                    if let Ok(mut st) = state.lock() {
                        st.config = cfg.clone();
                        st.active_preset = cfg.active_preset;
                        st.led_mode = cfg.led_mode;
                        st.current_led_color = cfg.current_preset().color;
                        st.last_event = "Đã lưu cấu hình & đồng bộ đèn LED".to_string();
                    }
                    Some("Đã lưu cấu hình".to_string())
                }
                EngineCommand::ActivatePreset(idx) => {
                    if idx < cfg.presets.len() {
                        cfg.active_preset = idx;
                        let _ = cfg.save();
                        apply_active_preset(
                            &cfg,
                            device.as_mut(),
                            &state,
                            &mut led_flash_deadline,
                            "Chọn mức",
                        );
                    }
                    Some(format!("Đã kích hoạt mức #{}", cfg.active_preset + 1))
                }
                EngineCommand::CycleNextPreset => {
                    cfg.active_preset = cfg.next_preset_index();
                    let _ = cfg.save();
                    apply_active_preset(
                        &cfg,
                        device.as_mut(),
                        &state,
                        &mut led_flash_deadline,
                        "Chuyển mức độ nhạy",
                    );
                    Some(format!(
                        "Đã chuyển sang mức #{}: {}",
                        cfg.active_preset + 1,
                        cfg.current_preset().name
                    ))
                }
                EngineCommand::SetPollingRate(rate) => {
                    cfg.polling_rate = rate;
                    let _ = cfg.save();
                    let msg = if let Some(dev) = device.as_mut() {
                        match dev.set_polling_rate(rate) {
                            Ok(()) => {
                                if let Ok(mut st) = state.lock() {
                                    st.polling_rate = Some(rate);
                                    st.config.polling_rate = rate;
                                    st.last_event =
                                        format!("Đã đặt Polling Rate: {} Hz", rate.hz());
                                }
                                format!("Polling Rate = {} Hz", rate.hz())
                            }
                            Err(e) => {
                                warn!("Đặt polling rate thất bại: {e}");
                                if let Ok(mut st) = state.lock() {
                                    st.last_event = format!("Lỗi đặt Polling Rate: {e}");
                                }
                                format!("Lỗi đặt Polling Rate: {e}")
                            }
                        }
                    } else {
                        if let Ok(mut st) = state.lock() {
                            st.config.polling_rate = rate;
                            st.last_event =
                                "Đã lưu Polling Rate (sẽ áp dụng khi chuột kết nối)".into();
                        }
                        "Đã lưu Polling Rate".to_string()
                    };
                    Some(msg)
                }
                EngineCommand::SetLed { color, mode } => {
                    cfg.led_mode = mode;
                    if let Some(active) = cfg.presets.get_mut(cfg.active_preset) {
                        active.color = color;
                    }
                    let _ = cfg.save();
                    let msg = apply_led_explicit(
                        color,
                        mode,
                        device.as_mut(),
                        &state,
                        &mut led_flash_deadline,
                    );
                    if let Ok(mut st) = state.lock() {
                        st.config = cfg.clone();
                        st.last_event = msg.clone();
                    }
                    Some(msg)
                }
                EngineCommand::SetHardwareDpi { dpi } => {
                    let msg = if let Some(dev) = device.as_mut() {
                        match dev.set_dpi(dpi) {
                            Ok(applied) => {
                                if let Ok(mut st) = state.lock() {
                                    st.current_hardware_dpi = Some(applied);
                                    st.last_event = format!("Đã đặt DPI phần cứng: {applied} DPI");
                                }
                                if cfg.show_kde_osd {
                                    let _ = show_kde_osd(
                                        crate::kde::osd::app_icon_name(),
                                        &format!("G304 • {applied} DPI"),
                                    );
                                }
                                format!("Đã đặt DPI phần cứng G304 = {applied} DPI")
                            }
                            Err(e) => format!("Lỗi đặt DPI: {e}"),
                        }
                    } else {
                        "Chưa kết nối được G304".to_string()
                    };
                    Some(msg)
                }
                EngineCommand::SetKwin { accel, profile } => {
                    let msg = match KwinController::connect()
                        .and_then(|c| c.apply_sensitivity(accel, profile, cfg.persist_kcminputrc))
                    {
                        Ok(kdev) => {
                            let m = format!(
                                "KWin ({}) accel={:+.2} ({})",
                                kdev.sys_name,
                                kdev.pointer_acceleration,
                                kdev.profile.label_vi()
                            );
                            if let Ok(mut st) = state.lock() {
                                st.kwin_device = Some(kdev);
                                st.kwin_error = None;
                                st.last_event = m.clone();
                            }
                            if cfg.show_kde_osd {
                                let _ = show_kde_osd(
                                    crate::kde::osd::app_icon_name(),
                                    &format!("G304 • KWin {:+.2}", accel.clamp(-1.0, 1.0)),
                                );
                            }
                            m
                        }
                        Err(e) => format!("Lỗi KWin: {e}"),
                    };
                    Some(msg)
                }
                EngineCommand::RefreshTelemetry => {
                    refresh_kwin_state(&state);
                    if let Some(dev) = device.as_mut() {
                        refresh_device_telemetry(dev, &state);
                    } else {
                        if let Ok(mut st) = state.lock() {
                            st.battery = read_sysfs_g304_battery();
                        }
                        last_reconnect_try = Instant::now() - Duration::from_secs(10);
                    }
                    Some("Đã làm mới trạng thái".to_string())
                }
                EngineCommand::TestOsd => {
                    let preset = cfg.current_preset();
                    let text = crate::kde::format_osd_text(preset, cfg.mode, None);
                    let msg = match show_kde_osd(crate::kde::osd::app_icon_name(), &text) {
                        Ok(()) => format!("Đã gửi KDE OSD: {text}"),
                        Err(e) => format!("Lỗi gửi KDE OSD: {e}"),
                    };
                    if let Ok(mut st) = state.lock() {
                        st.last_event = msg.clone();
                    }
                    Some(msg)
                }
            };

            if let (Some(reply_tx), Some(message)) = (env.reply, reply_msg) {
                let snap = state
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_else(|e| e.into_inner().clone());
                let _ = reply_tx.send(IpcResponse::Ok {
                    message,
                    state: snap,
                });
            }
        }

        if stop.load(Ordering::SeqCst) {
            break;
        }

        // 2. Check FlashOnSwitch LED auto-off timer (saves AA battery!)
        if let Some(deadline) = led_flash_deadline {
            if Instant::now() >= deadline {
                led_flash_deadline = None;
                if let Some(dev) = device.as_mut() {
                    let _ = dev.turn_led_off();
                }
            }
        }

        // 3. Ensure G304 HID++ connection
        if device.is_none() {
            if last_reconnect_try.elapsed() >= Duration::from_secs(2) {
                last_reconnect_try = Instant::now();
                match G304Device::open() {
                    Ok(mut dev) => {
                        if cfg.capture_dpi_button {
                            if let Err(e) = dev.enable_host_dpi_capture() {
                                warn!("Không thể bật capture nút DPI (0x8110/0x1B04): {e}");
                            }
                        }
                        let _ = dev.set_polling_rate(cfg.polling_rate);

                        if let Ok(mut st) = state.lock() {
                            st.connection = ConnectionState::Connected {
                                hidraw_path: dev.hidraw_path().display().to_string(),
                                device_name: dev.info.name.clone(),
                                serial: dev.info.serial.clone(),
                                protocol: format!(
                                    "HID++ {}.{}",
                                    dev.protocol_version.0, dev.protocol_version.1
                                ),
                                dpi_cid: dev.dpi_button_cid,
                                has_led_control: dev.has_feature(feature_id::COLOR_LED_EFFECTS),
                                has_button_spy: dev.has_feature(feature_id::MOUSE_BUTTON_SPY),
                            };
                            st.dpi_range = dev.dpi_range;
                            st.last_event =
                                "Đã kết nối Logitech G304 (đồng bộ DPI + đèn LED + KWin)!".into();
                        }

                        refresh_device_telemetry(&mut dev, &state);
                        sync_initial_preset(&cfg, &mut dev, &state, &mut led_flash_deadline);
                        last_battery_poll = Instant::now();
                        device = Some(dev);
                    }
                    Err(HidppError::PermissionDenied { path }) => {
                        if let Ok(mut st) = state.lock() {
                            st.connection = ConnectionState::PermissionDenied {
                                hidraw_path: path.clone(),
                            };
                            st.battery = read_sysfs_g304_battery();
                            st.last_event = format!(
                                "Thiếu quyền mở {path} — chạy ./scripts/install.sh để cài udev rule"
                            );
                        }
                    }
                    Err(e) => {
                        debug!("Chưa kết nối được G304: {e}");
                        if let Ok(mut st) = state.lock() {
                            st.connection = ConnectionState::Disconnected {
                                reason: e.to_string(),
                            };
                            st.battery = read_sysfs_g304_battery();
                        }
                    }
                }
            }
            thread::sleep(Duration::from_millis(80));
            continue;
        }

        // 4. Periodic battery poll every 45 seconds
        if last_battery_poll.elapsed() >= Duration::from_secs(45) {
            last_battery_poll = Instant::now();
            if let Some(dev) = device.as_mut() {
                if let Some(bat) = dev.get_battery() {
                    if let Ok(mut st) = state.lock() {
                        st.battery = Some(bat);
                    }
                }
            }
        }

        // 5. Listen for G304 HID++ events (physical DPI button via 0x8110 / 0x1B04, onboard 0x8100, battery)
        let poll_res = if let Some(dev) = device.as_mut() {
            dev.poll_event(Duration::from_millis(100))
        } else {
            Ok(None)
        };

        match poll_res {
            Ok(Some(MouseEvent::DpiButtonPressed { cid })) => {
                info!("Phát hiện nhấn nút DPI vật lý trên G304 (CID 0x{cid:04X})!");
                last_dpi_button_event = Instant::now();
                cfg.active_preset = cfg.next_preset_index();
                let _ = cfg.save();
                apply_active_preset(
                    &cfg,
                    device.as_mut(),
                    &state,
                    &mut led_flash_deadline,
                    "Nhấn nút DPI trên chuột G304",
                );
            }
            Ok(Some(MouseEvent::OnboardDpiIndexChanged { index })) => {
                // If 0x8110 Button Spy just handled this press, snap to the mouse's exact index
                // without cycling twice so app color always matches mouse hardware color!
                let just_pressed = last_dpi_button_event.elapsed() < Duration::from_millis(250);
                info!("Chuột G304 đổi mức DPI Onboard -> index {index} (just_pressed={just_pressed})");
                if !cfg.presets.is_empty() {
                    cfg.active_preset = (index as usize) % cfg.presets.len();
                    let _ = cfg.save();
                }
                let actual_dpi = device.as_mut().and_then(|d| d.get_dpi().ok()).map(|(c, _)| c);
                apply_preset_led(&cfg, device.as_mut(), &state, &mut led_flash_deadline);

                let preset = cfg.current_preset();
                let kwin_res = apply_kde_for_preset(
                    preset,
                    cfg.mode,
                    actual_dpi,
                    cfg.show_kde_osd,
                    cfg.persist_kcminputrc,
                );
                if let Ok(mut st) = state.lock() {
                    st.active_preset = cfg.active_preset;
                    st.config.active_preset = cfg.active_preset;
                    st.current_led_color = preset.color;
                    if let Some(d) = actual_dpi {
                        st.current_hardware_dpi = Some(d);
                    }
                    match kwin_res {
                        Ok(Some(dev_info)) => {
                            st.kwin_device = Some(dev_info);
                            st.kwin_error = None;
                        }
                        Ok(None) => {}
                        Err(e) => st.kwin_error = Some(e.to_string()),
                    }
                    st.last_event = format!(
                        "Nút DPI (Onboard #{}) -> {} | LED #{:02X}{:02X}{:02X}",
                        index + 1,
                        preset.name,
                        preset.color[0],
                        preset.color[1],
                        preset.color[2]
                    );
                }
            }
            Ok(Some(MouseEvent::DeviceReconnected)) => {
                info!("Chuột G304 vừa tỉnh giấc (0x1D4B) — đang khôi phục Host Mode, Button Spy & màu đèn LED...");
                if let Some(dev) = device.as_mut() {
                    if cfg.capture_dpi_button {
                        let _ = dev.enable_host_dpi_capture();
                    }
                    let _ = dev.set_polling_rate(cfg.polling_rate);
                    sync_initial_preset(&cfg, dev, &state, &mut led_flash_deadline);
                    refresh_device_telemetry(dev, &state);
                }
                if let Ok(mut st) = state.lock() {
                    st.last_event = "Chuột G304 vừa tỉnh giấc — đã đồng bộ lại DPI & đèn LED".into();
                }
            }
            Ok(Some(MouseEvent::BatteryUpdated(bat))) => {
                if let Ok(mut st) = state.lock() {
                    st.battery = Some(bat);
                }
            }
            Ok(None) => {}
            Err(e) => {
                error!("Mất kết nối G304 ({e}), sẽ tự động kết nối lại...");
                device = None;
                led_flash_deadline = None;
                if let Ok(mut st) = state.lock() {
                    st.connection = ConnectionState::Disconnected {
                        reason: e.to_string(),
                    };
                    st.last_event = "Mất kết nối G304 — đang chờ kết nối lại...".to_string();
                }
            }
        }
    }

    drop(device);
}

fn sync_initial_preset(
    cfg: &AppConfig,
    dev: &mut G304Device,
    state: &Arc<Mutex<LiveState>>,
    led_flash_deadline: &mut Option<Instant>,
) {
    let preset = cfg.current_preset();
    let mut actual_dpi = None;
    if matches!(cfg.mode, ControlMode::Combined | ControlMode::HardwareDpi) {
        if let Ok(applied) = dev.set_dpi(preset.hardware_dpi) {
            actual_dpi = Some(applied);
        }
    }
    apply_preset_led(cfg, Some(dev), state, led_flash_deadline);

    let kwin_res = apply_kde_for_preset(
        preset,
        cfg.mode,
        actual_dpi,
        false,
        cfg.persist_kcminputrc,
    );
    if let Ok(mut st) = state.lock() {
        if let Some(d) = actual_dpi {
            st.current_hardware_dpi = Some(d);
        }
        if let Ok(Some(kdev)) = kwin_res {
            st.kwin_device = Some(kdev);
            st.kwin_error = None;
        }
    }
}

fn apply_preset_led(
    cfg: &AppConfig,
    device: Option<&mut G304Device>,
    state: &Arc<Mutex<LiveState>>,
    led_flash_deadline: &mut Option<Instant>,
) {
    if !cfg.sync_led_with_preset {
        *led_flash_deadline = None;
        if let Some(dev) = device {
            let _ = dev.set_led_sw_control(false);
        }
        return;
    }
    let color = cfg.current_preset().color;
    let _ = apply_led_explicit(color, cfg.led_mode, device, state, led_flash_deadline);
}

fn apply_led_explicit(
    color: [u8; 3],
    mode: LedMode,
    device: Option<&mut G304Device>,
    state: &Arc<Mutex<LiveState>>,
    led_flash_deadline: &mut Option<Instant>,
) -> String {
    *led_flash_deadline = if matches!(mode, LedMode::FlashOnSwitch) {
        Some(Instant::now() + Duration::from_secs(3))
    } else {
        None
    };

    if let Ok(mut st) = state.lock() {
        st.current_led_color = color;
        st.led_mode = mode;
    }

    if let Some(dev) = device {
        match dev.set_led_color(color, mode) {
            Ok(()) => format!(
                "Đèn LED G304 -> RGB({}, {}, {}) [{}]",
                color[0],
                color[1],
                color[2],
                mode.label_vi()
            ),
            Err(e) => {
                warn!("Không thể đặt màu đèn LED G304: {e}");
                format!("Lỗi đặt đèn LED G304: {e}")
            }
        }
    } else {
        "Đã lưu màu đèn LED (sẽ áp dụng khi chuột kết nối)".to_string()
    }
}

fn apply_active_preset(
    cfg: &AppConfig,
    mut device: Option<&mut G304Device>,
    state: &Arc<Mutex<LiveState>>,
    led_flash_deadline: &mut Option<Instant>,
    trigger_label: &str,
) {
    let preset = cfg.current_preset();
    let mut actual_dpi: Option<u16> = None;
    let mut hw_err: Option<String> = None;

    if matches!(cfg.mode, ControlMode::Combined | ControlMode::HardwareDpi) {
        if let Some(dev) = device.as_deref_mut() {
            match dev.set_dpi(preset.hardware_dpi) {
                Ok(applied) => actual_dpi = Some(applied),
                Err(e) => {
                    warn!("Không thể đặt DPI phần cứng {}: {e}", preset.hardware_dpi);
                    hw_err = Some(e.to_string());
                }
            }
        }
    }

    // Sync physical G304 LED color to this preset!
    apply_preset_led(cfg, device.as_deref_mut(), state, led_flash_deadline);

    let kwin_res = apply_kde_for_preset(
        preset,
        cfg.mode,
        actual_dpi,
        cfg.show_kde_osd,
        cfg.persist_kcminputrc,
    );

    if let Ok(mut st) = state.lock() {
        st.active_preset = cfg.active_preset;
        st.config.active_preset = cfg.active_preset;
        st.current_led_color = preset.color;
        st.led_mode = cfg.led_mode;
        if let Some(d) = actual_dpi {
            st.current_hardware_dpi = Some(d);
        }
        match kwin_res {
            Ok(Some(kdev)) => {
                st.kwin_device = Some(kdev);
                st.kwin_error = None;
            }
            Ok(None) => {}
            Err(e) => {
                warn!("Lỗi cập nhật KWin Plasma 6: {e}");
                st.kwin_error = Some(e.to_string());
            }
        }
        st.last_event = match hw_err {
            Some(err) => format!("{trigger_label} -> {} (lỗi HW DPI: {err})", preset.name),
            None => format!(
                "{trigger_label} -> {} ({} DPI | KWin {:+.2} | LED #{:02X}{:02X}{:02X})",
                preset.name,
                actual_dpi.unwrap_or(preset.hardware_dpi),
                preset.kwin_accel,
                preset.color[0],
                preset.color[1],
                preset.color[2]
            ),
        };
    }
}

fn refresh_device_telemetry(dev: &mut G304Device, state: &Arc<Mutex<LiveState>>) {
    let dpi = dev.get_dpi().ok().map(|(cur, _)| cur);
    let rate = dev.get_polling_rate().ok();
    let bat = dev.get_battery();
    if let Ok(mut st) = state.lock() {
        if dpi.is_some() {
            st.current_hardware_dpi = dpi;
        }
        if rate.is_some() {
            st.polling_rate = rate;
        }
        if bat.is_some() {
            st.battery = bat;
        }
    }
}

fn refresh_kwin_state(state: &Arc<Mutex<LiveState>>) {
    match KwinController::connect().and_then(|c| c.find_g304_mouse()) {
        Ok(kdev) => {
            if let Ok(mut st) = state.lock() {
                st.kwin_device = Some(kdev);
                st.kwin_error = None;
            }
        }
        Err(e) => {
            if let Ok(mut st) = state.lock() {
                st.kwin_error = Some(e.to_string());
            }
        }
    }
}
