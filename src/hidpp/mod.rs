pub mod features;
pub mod protocol;

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};

use self::features::{
    BatteryInfo, DpiRange, LedMode, MouseEvent, OnboardMode, PollingRate, is_spy_dpi_button_down,
    parse_diverted_cids, read_sysfs_g304_battery, voltage_mv_to_percent_aa,
};
use self::protocol::{HidppError, HidppPacket, SW_ID, control_id, feature_id};

pub const LOGITECH_VID: u16 = 0x046D;
pub const G304_WPID: u16 = 0x4074;
pub const LIGHTSPEED_RECEIVER_PID: u16 = 0xC53F;

/// Metadata about a discovered G304 hidraw node.
#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub hidraw_path: PathBuf,
    pub name: String,
    pub serial: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub driver: String,
    /// Candidate HID++ device indices to try in order (e.g. `0xFF` on virtual hidpp node, `0x01` on receiver).
    pub candidate_indices: Vec<u8>,
}

/// Discover connected Logitech G304 / G305 hidraw nodes via `/sys/class/hidraw`.
///
/// Prefers the dedicated `logitech-hidpp-device` node (`046d:4074`), and falls back
/// to the Lightspeed USB Receiver (`046d:c53f`, interface 2) if needed.
pub fn discover_g304_devices() -> Vec<DiscoveredDevice> {
    let mut primary = Vec::new();
    let mut fallback = Vec::new();

    let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") else {
        return Vec::new();
    };

    for entry in entries.flatten() {
        let dev_name = entry.file_name().to_string_lossy().to_string();
        let uevent_path = entry.path().join("device/uevent");
        let Ok(content) = std::fs::read_to_string(&uevent_path) else {
            continue;
        };

        let mut driver = String::new();
        let mut hid_name = String::new();
        let mut hid_phys = String::new();
        let mut hid_uniq = String::new();
        let mut vid: u16 = 0;
        let mut pid: u16 = 0;

        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k {
                    "DRIVER" => driver = v.trim().to_string(),
                    "HID_NAME" => hid_name = v.trim().to_string(),
                    "HID_PHYS" => hid_phys = v.trim().to_string(),
                    "HID_UNIQ" => hid_uniq = v.trim().to_string(),
                    "HID_ID" => {
                        // Format: BBBB:VVVVVVVV:PPPPPPPP (hex)
                        let parts: Vec<&str> = v.split(':').collect();
                        if parts.len() == 3 {
                            vid = u32::from_str_radix(parts[1], 16).unwrap_or(0) as u16;
                            pid = u32::from_str_radix(parts[2], 16).unwrap_or(0) as u16;
                        }
                    }
                    _ => {}
                }
            }
        }

        if vid != LOGITECH_VID {
            continue;
        }

        let hidraw_path = PathBuf::from("/dev").join(&dev_name);

        // Slot number from HID_PHYS suffix like ".../input2:1" -> 1
        let phys_slot = hid_phys
            .rsplit_once(':')
            .and_then(|(_, slot)| slot.parse::<u8>().ok())
            .filter(|&s| (1..=6).contains(&s));

        if pid == G304_WPID
            || (driver == "logitech-hidpp-device"
                && (hid_name.to_uppercase().contains("G304")
                    || hid_name.to_uppercase().contains("G305")))
        {
            let mut indices = vec![0xFF];
            if let Some(slot) = phys_slot {
                indices.push(slot);
            } else {
                indices.push(0x01);
            }
            primary.push(DiscoveredDevice {
                hidraw_path,
                name: if hid_name.is_empty() {
                    "Logitech G304".to_string()
                } else {
                    hid_name
                },
                serial: hid_uniq,
                vendor_id: vid,
                product_id: pid,
                driver,
                candidate_indices: indices,
            });
        } else if pid == LIGHTSPEED_RECEIVER_PID && hid_phys.ends_with("input2") {
            fallback.push(DiscoveredDevice {
                hidraw_path,
                name: "Logitech G304 (via Lightspeed Receiver)".to_string(),
                serial: hid_uniq,
                vendor_id: vid,
                product_id: pid,
                driver,
                candidate_indices: vec![0x01, 0xFF],
            });
        }
    }

    primary.extend(fallback);
    primary
}

/// Active HID++ 2.0 session with a Logitech G304 mouse.
pub struct G304Device {
    file: File,
    pub info: DiscoveredDevice,
    pub device_index: u8,
    pub protocol_version: (u8, u8),
    pub dpi_range: DpiRange,
    pub dpi_button_cid: u16,
    features: HashMap<u16, u8>,
    event_queue: VecDeque<HidppPacket>,
    dpi_button_was_down: bool,
    spy_dpi_button_was_down: bool,
    diverted_cid: Option<u16>,
    button_spy_active: bool,
    host_mode_claimed: bool,
    led_sw_control_active: bool,
}

impl G304Device {
    /// Discover and open the first accessible Logitech G304 mouse.
    pub fn open() -> Result<Self, HidppError> {
        let candidates = discover_g304_devices();
        if candidates.is_empty() {
            return Err(HidppError::DeviceNotFound);
        }

        let mut first_perm_err: Option<HidppError> = None;
        let mut last_err: Option<HidppError> = None;

        for candidate in candidates {
            match Self::open_discovered(candidate) {
                Ok(dev) => return Ok(dev),
                Err(err @ HidppError::PermissionDenied { .. }) => {
                    warn!("Không thể mở thiết bị HID++: {err}");
                    if first_perm_err.is_none() {
                        first_perm_err = Some(err);
                    }
                }
                Err(err) => {
                    warn!("Không thể mở thiết bị HID++: {err}");
                    last_err = Some(err);
                }
            }
        }

        Err(first_perm_err
            .or(last_err)
            .unwrap_or(HidppError::DeviceNotFound))
    }

    /// Open a specific discovered hidraw device and probe HID++ 2.0 features.
    pub fn open_discovered(info: DiscoveredDevice) -> Result<Self, HidppError> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&info.hidraw_path)
            .map_err(|e| match e.kind() {
                ErrorKind::PermissionDenied => HidppError::PermissionDenied {
                    path: info.hidraw_path.display().to_string(),
                },
                _ => HidppError::Io(e),
            })?;

        let mut dev = Self {
            file,
            info: info.clone(),
            device_index: info.candidate_indices[0],
            protocol_version: (2, 0),
            dpi_range: DpiRange::default(),
            dpi_button_cid: control_id::DPI_SWITCH,
            features: HashMap::new(),
            event_queue: VecDeque::new(),
            dpi_button_was_down: false,
            spy_dpi_button_was_down: false,
            diverted_cid: None,
            button_spy_active: false,
            host_mode_claimed: false,
            led_sw_control_active: false,
        };

        // Probe device_index via Root::getProtocolVersion (0x0000 fn 0x01)
        let mut connected = false;
        let mut last_err = HidppError::Timeout;
        for &idx in &info.candidate_indices {
            dev.device_index = idx;
            match dev.probe_protocol_version() {
                Ok(ver) => {
                    dev.protocol_version = ver;
                    connected = true;
                    break;
                }
                Err(e) => {
                    debug!("Probe device_index=0x{idx:02X} failed: {e}");
                    last_err = e;
                }
            }
        }

        if !connected {
            return Err(last_err);
        }

        info!(
            "Đã kết nối {} tại {} (dev_idx=0x{:02X}, HID++ {}.{})",
            dev.info.name,
            dev.info.hidraw_path.display(),
            dev.device_index,
            dev.protocol_version.0,
            dev.protocol_version.1
        );

        // Cache key HID++ 2.0 feature indices
        for fid in [
            feature_id::ADJUSTABLE_DPI,
            feature_id::ONBOARD_PROFILES,
            feature_id::SPECIAL_KEYS_MSE_BUTTONS,
            feature_id::WIRELESS_DEVICE_STATUS,
            feature_id::MOUSE_BUTTON_SPY,
            feature_id::COLOR_LED_EFFECTS,
            feature_id::REPORT_RATE,
            feature_id::BATTERY_VOLTAGE,
            feature_id::BATTERY_STATUS,
            feature_id::UNIFIED_BATTERY,
        ] {
            if let Ok(idx) = dev.resolve_feature_index(fid) {
                if idx != 0 {
                    dev.features.insert(fid, idx);
                    debug!("Feature 0x{fid:04X} -> index 0x{idx:02X}");
                }
            }
        }

        // Query DPI range if supported
        if let Ok(range) = dev.query_dpi_range() {
            dev.dpi_range = range;
        }

        // Auto-detect DPI button CID from 0x1B04 control table
        if let Ok(Some(cid)) = dev.discover_dpi_button_cid() {
            dev.dpi_button_cid = cid;
            debug!("Phát hiện nút DPI CID=0x{cid:04X}");
        }

        Ok(dev)
    }

    pub fn hidraw_path(&self) -> &Path {
        &self.info.hidraw_path
    }

    pub fn has_feature(&self, fid: u16) -> bool {
        self.features.contains_key(&fid)
    }

    fn feature_index(&self, fid: u16) -> Result<u8, HidppError> {
        self.features
            .get(&fid)
            .copied()
            .ok_or(HidppError::FeatureNotSupported(fid))
    }

    /// Ping `0x0000` fn `0x01` (`getProtocolVersion`).
    fn probe_protocol_version(&mut self) -> Result<(u8, u8), HidppError> {
        let ping_byte = 0xAA;
        let reply = self.request(0x00, 0x01, &[0x00, 0x00, ping_byte], Duration::from_millis(600))?;
        Ok((reply.params[0], reply.params[1]))
    }

    /// Query `0x0000` fn `0x00` (`getFeature`).
    fn resolve_feature_index(&mut self, fid: u16) -> Result<u8, HidppError> {
        let [hi, lo] = fid.to_be_bytes();
        let reply = self.request(0x00, 0x00, &[hi, lo, 0x00], Duration::from_millis(600))?;
        Ok(reply.params[0])
    }

    /// Send an HID++ 2.0 request and wait for the matching reply, buffering any asynchronous events.
    pub fn request(
        &mut self,
        feature_index: u8,
        function_id: u8,
        params: &[u8],
        timeout: Duration,
    ) -> Result<HidppPacket, HidppError> {
        let pkt = HidppPacket::new_long(self.device_index, feature_index, function_id, params);
        let bytes = pkt.to_bytes();
        self.file.write_all(&bytes)?;

        let deadline = Instant::now() + timeout;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(HidppError::Timeout);
            }
            let remaining = deadline - now;
            let Some(incoming) = self.read_raw_packet(remaining)? else {
                return Err(HidppError::Timeout);
            };

            // Check HID++ 2.0 error reply matching our call
            if let Some((err_feat, err_fn, err_sw, err_code)) = incoming.as_hidpp20_error() {
                if err_feat == feature_index && err_fn == function_id && err_sw == SW_ID {
                    return Err(HidppError::from_hidpp20_code(err_code));
                }
            }

            // Check HID++ 1.0 receiver error (e.g. 0x09 resource error when mouse is asleep)
            if let Some(err_code) = incoming.as_hidpp10_error() {
                return Err(HidppError::ProtocolError {
                    code: err_code,
                    message: "Receiver/HID++ 1.0 error (chuột có thể đang ngủ)",
                });
            }

            // Check normal reply matching our request
            if incoming.feature_index == feature_index
                && incoming.function_id == function_id
                && incoming.sw_id == SW_ID
            {
                return Ok(incoming);
            }

            // Otherwise this is an asynchronous mouse event (like DPI button press) — preserve it!
            self.event_queue.push_back(incoming);
        }
    }

    /// Poll hidraw fd with `libc::poll` and read one HID++ packet if available.
    fn read_raw_packet(&mut self, timeout: Duration) -> Result<Option<HidppPacket>, HidppError> {
        let deadline = Instant::now() + timeout;
        let mut buf = [0u8; 64];

        loop {
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let rem_ms = (deadline - now).as_millis().min(i32::MAX as u128) as i32;

            let mut pfd = libc::pollfd {
                fd: self.file.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };

            // SAFETY: Valid pollfd pointing to our open hidraw file descriptor.
            let rc = unsafe { libc::poll(&mut pfd, 1, rem_ms.max(1)) };
            if rc < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() == ErrorKind::Interrupted {
                    continue;
                }
                return Err(HidppError::Io(err));
            }
            if rc == 0 {
                return Ok(None);
            }
            if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                return Err(HidppError::Io(std::io::Error::new(
                    ErrorKind::BrokenPipe,
                    "Thiết bị G304 đã ngắt kết nối",
                )));
            }

            let n = self.file.read(&mut buf)?;
            if n == 0 {
                return Err(HidppError::Io(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "EOF trên hidraw",
                )));
            }

            if let Some(pkt) = HidppPacket::from_bytes(&buf[..n]) {
                return Ok(Some(pkt));
            }
            // Ignore standard HID mouse movement/click reports and keep waiting until deadline.
        }
    }

    /// Query sensor DPI range from `0x2201` fn `0x01`.
    fn query_dpi_range(&mut self) -> Result<DpiRange, HidppError> {
        let fidx = self.feature_index(feature_id::ADJUSTABLE_DPI)?;
        let reply = self.request(fidx, 0x01, &[0x00], Duration::from_millis(600))?;
        Ok(DpiRange::parse_from_hidpp(&reply.params[1..]))
    }

    /// Read current and default sensor DPI via `0x2201` fn `0x02`.
    pub fn get_dpi(&mut self) -> Result<(u16, u16), HidppError> {
        let fidx = self.feature_index(feature_id::ADJUSTABLE_DPI)?;
        let reply = self.request(fidx, 0x02, &[0x00], Duration::from_millis(600))?;
        let current = u16::from_be_bytes([reply.params[1], reply.params[2]]);
        let default_dpi = u16::from_be_bytes([reply.params[3], reply.params[4]]);
        Ok((current, default_dpi))
    }

    /// Set active hardware DPI via `0x2201` fn `0x03`.
    ///
    /// Note: On G304, setting arbitrary DPI via `0x2201` requires Host mode (`0x8100` mode = `0x02`)
    /// so onboard profile auto-override doesn't interfere.
    pub fn set_dpi(&mut self, dpi: u16) -> Result<u16, HidppError> {
        let snapped = self.dpi_range.clamp_and_snap(dpi);
        let fidx = self.feature_index(feature_id::ADJUSTABLE_DPI)?;
        let [hi, lo] = snapped.to_be_bytes();
        self.request(fidx, 0x03, &[0x00, hi, lo], Duration::from_millis(800))?;
        info!("G304 hardware DPI -> {snapped}");
        Ok(snapped)
    }

    /// Get current Onboard Profiles mode (`0x8100` fn `0x02`).
    pub fn get_onboard_mode(&mut self) -> Result<OnboardMode, HidppError> {
        let fidx = self.feature_index(feature_id::ONBOARD_PROFILES)?;
        let reply = self.request(fidx, 0x02, &[], Duration::from_millis(600))?;
        OnboardMode::from_byte(reply.params[0]).ok_or(HidppError::InvalidPacket)
    }

    /// Switch between Host mode (`0x02`) and Onboard mode (`0x01`) via `0x8100` fn `0x01`.
    pub fn set_onboard_mode(&mut self, mode: OnboardMode) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::ONBOARD_PROFILES)?;
        self.request(fidx, 0x01, &[mode as u8], Duration::from_millis(800))?;
        info!("G304 Onboard Profiles mode -> {mode:?}");
        Ok(())
    }

    /// Read active onboard DPI stage index (`0..=4`) via `0x8100` fn `0x0B`.
    pub fn get_current_dpi_index(&mut self) -> Result<u8, HidppError> {
        let fidx = self.feature_index(feature_id::ONBOARD_PROFILES)?;
        let reply = self.request(fidx, 0x0B, &[], Duration::from_millis(600))?;
        Ok(reply.params[0])
    }

    /// Set active onboard DPI stage index (`0..=4`) via `0x8100` fn `0x0C`.
    pub fn set_current_dpi_index(&mut self, index: u8) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::ONBOARD_PROFILES)?;
        self.request(fidx, 0x0C, &[index], Duration::from_millis(600))?;
        Ok(())
    }

    /// Discover the exact DPI button CID from `0x1B04` control table.
    fn discover_dpi_button_cid(&mut self) -> Result<Option<u16>, HidppError> {
        let fidx = self.feature_index(feature_id::SPECIAL_KEYS_MSE_BUTTONS)?;
        let count_reply = self.request(fidx, 0x00, &[], Duration::from_millis(600))?;
        let count = count_reply.params[0].min(24);
        for i in 0..count {
            if let Ok(info_reply) = self.request(fidx, 0x01, &[i], Duration::from_millis(400)) {
                let cid = u16::from_be_bytes([info_reply.params[0], info_reply.params[1]]);
                let tid = u16::from_be_bytes([info_reply.params[2], info_reply.params[3]]);
                debug!("Control[{i}]: CID=0x{cid:04X}, TID=0x{tid:04X}, flags=0x{:02X}", info_reply.params[4]);
                if control_id::is_dpi_cid(cid) || control_id::is_dpi_cid(tid) {
                    return Ok(Some(cid));
                }
            }
        }
        Ok(None)
    }

    /// Divert or undivert the physical DPI button via `0x1B04` fn `0x03`.
    ///
    /// When diverted in Host mode, pressing the DPI button sends an HID++ event on `0x1B04`
    /// instead of cycling the onboard profile table directly.
    pub fn set_dpi_button_divert(&mut self, divert: bool) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::SPECIAL_KEYS_MSE_BUTTONS)?;
        let cid = self.dpi_button_cid;
        let [cid_hi, cid_lo] = cid.to_be_bytes();
        // Bit 0 = divert, Bit 1 = dvalid (must be 1 to apply divert flag)
        let flags = if divert { 0x03 } else { 0x02 };
        self.request(
            fidx,
            0x03,
            &[cid_hi, cid_lo, flags, 0x00, 0x00],
            Duration::from_millis(800),
        )?;
        self.diverted_cid = if divert { Some(cid) } else { None };
        info!(
            "G304 DPI button (CID 0x{cid:04X}) divert = {}",
            if divert { "ON" } else { "OFF" }
        );
        Ok(())
    }

    /// Start or stop `0x8110` (`MOUSE_BUTTON_SPY`) to receive live physical button press events
    /// (including Button 6 = DPI button on Logitech G304).
    pub fn set_button_spy(&mut self, enabled: bool) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::MOUSE_BUTTON_SPY)?;
        let fn_id = if enabled { 0x01 } else { 0x02 };
        self.request(fidx, fn_id, &[], Duration::from_millis(800))?;
        self.button_spy_active = enabled;
        info!(
            "G304 Mouse Button Spy (0x8110) = {}",
            if enabled { "ON" } else { "OFF" }
        );
        Ok(())
    }

    /// Enable or disable software RGB LED control via `0x8070` (`COLOR_LED_EFFECTS` v6, fn `0x08`).
    pub fn set_led_sw_control(&mut self, enabled: bool) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::COLOR_LED_EFFECTS)?;
        let flag = if enabled { 0x01 } else { 0x00 };
        // Retry once if the mouse just woke up from sleep
        if let Err(e) = self.request(fidx, 0x08, &[flag], Duration::from_millis(800)) {
            debug!("Retry 0x8070 setSwControl({flag}) sau lỗi tạm: {e}");
            self.request(fidx, 0x08, &[flag], Duration::from_millis(800))?;
        }
        self.led_sw_control_active = enabled;
        debug!(
            "G304 LED SW Control (0x8070) = {}",
            if enabled { "ON" } else { "OFF" }
        );
        Ok(())
    }

    /// Apply a physical LED effect & RGB color to zone 0 (the G304 DPI indicator LED) via `0x8070` fn `0x03`.
    pub fn set_led_color(&mut self, color: [u8; 3], mode: LedMode) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::COLOR_LED_EFFECTS)?;
        if !self.led_sw_control_active {
            let _ = self.set_led_sw_control(true);
        }

        let [r, g, b] = color;
        let params: Vec<u8> = match mode {
            LedMode::Off => vec![0x00, 0x00],
            LedMode::Static | LedMode::FlashOnSwitch => vec![0x00, 0x01, r, g, b],
            LedMode::Breathing => {
                // Zone 0, effect index 3 (Breathing 0x000A), R, G, B, period=2000ms (0x07D0), waveform=0, brightness=100%
                vec![0x00, 0x03, r, g, b, 0x07, 0xD0, 0x00, 0x64]
            }
        };

        self.request(fidx, 0x03, &params, Duration::from_millis(800))?;
        info!(
            "G304 LED (0x8070) -> {:?} RGB({}, {}, {})",
            mode, r, g, b
        );
        Ok(())
    }

    /// Keep the current software LED color active after `G304Device` is dropped (useful for one-shot CLI commands).
    pub fn keep_led_on_drop(&mut self) {
        self.led_sw_control_active = false;
    }

    /// Turn the G304 physical LED off (used after FlashOnSwitch timer expires).
    pub fn turn_led_off(&mut self) -> Result<(), HidppError> {
        self.set_led_color([0, 0, 0], LedMode::Off)
    }

    /// Configure the G304 so our software captures physical DPI button presses reliably.
    ///
    /// On Logitech G304 (`046d:4074`), this switches `0x8100` to Host Mode (`0x02`) and starts
    /// `0x8110` (`MOUSE_BUTTON_SPY`) so pressing the physical DPI button (Button 6) fires live
    /// events without onboard firmware overwriting our custom DPI/LED stages.
    /// On mice with `0x1B04`, it also diverts the DPI CID.
    pub fn enable_host_dpi_capture(&mut self) -> Result<(), HidppError> {
        if self.has_feature(feature_id::ONBOARD_PROFILES) {
            if let Err(e) = self.set_onboard_mode(OnboardMode::Host) {
                warn!("Không thể chuyển sang Host mode (0x8100): {e}");
            } else {
                self.host_mode_claimed = true;
            }
        }
        if self.has_feature(feature_id::MOUSE_BUTTON_SPY) {
            self.set_button_spy(true)?;
        }
        if self.has_feature(feature_id::SPECIAL_KEYS_MSE_BUTTONS) {
            self.set_dpi_button_divert(true)?;
        }
        Ok(())
    }

    /// Restore the G304 DPI button, LED control, and onboard mode on clean shutdown
    /// (only touches features that *this* session actively claimed).
    pub fn restore_default_dpi_button(&mut self) {
        if self.button_spy_active {
            if let Err(e) = self.set_button_spy(false) {
                debug!("Không thể tắt Mouse Button Spy khi thoát: {e}");
            }
        }
        if self.diverted_cid.is_some() {
            if let Err(e) = self.set_dpi_button_divert(false) {
                debug!("Không thể tắt divert nút DPI khi thoát: {e}");
            }
        }
        if self.led_sw_control_active {
            if let Err(e) = self.set_led_sw_control(false) {
                debug!("Không thể trả LED SW control khi thoát: {e}");
            }
        }
        if self.host_mode_claimed && self.has_feature(feature_id::ONBOARD_PROFILES) {
            if let Err(e) = self.set_onboard_mode(OnboardMode::Onboard) {
                debug!("Không thể trả về Onboard mode khi thoát: {e}");
            } else {
                self.host_mode_claimed = false;
            }
        }
    }

    /// Read current polling / report rate via `0x8060` fn `0x01`.
    pub fn get_polling_rate(&mut self) -> Result<PollingRate, HidppError> {
        let fidx = self.feature_index(feature_id::REPORT_RATE)?;
        let reply = self.request(fidx, 0x01, &[], Duration::from_millis(600))?;
        PollingRate::from_interval_ms(reply.params[0]).ok_or(HidppError::InvalidPacket)
    }

    /// Set polling / report rate via `0x8060` fn `0x02`.
    pub fn set_polling_rate(&mut self, rate: PollingRate) -> Result<(), HidppError> {
        let fidx = self.feature_index(feature_id::REPORT_RATE)?;
        self.request(fidx, 0x02, &[rate.to_interval_ms()], Duration::from_millis(800))?;
        info!("G304 polling rate -> {} Hz", rate.hz());
        Ok(())
    }

    /// Query battery telemetry, trying `0x1001` (Voltage), `0x1004` (Unified), `0x1000` (Status),
    /// and falling back to Linux sysfs `hidpp_battery_*`.
    pub fn get_battery(&mut self) -> Option<BatteryInfo> {
        // 1. Battery Voltage (0x1001) — standard on Logitech G304 / G305
        if let Ok(fidx) = self.feature_index(feature_id::BATTERY_VOLTAGE) {
            if let Ok(reply) = self.request(fidx, 0x00, &[], Duration::from_millis(600)) {
                let mv = u16::from_be_bytes([reply.params[0], reply.params[1]]);
                if mv > 500 && mv < 2500 {
                    let pct = voltage_mv_to_percent_aa(mv);
                    let status = if pct >= 85 {
                        "Pin đầy"
                    } else if pct >= 30 {
                        "Bình thường"
                    } else if pct >= 15 {
                        "Pin yếu"
                    } else {
                        "Pin rất yếu!"
                    };
                    return Some(BatteryInfo {
                        percentage: pct,
                        voltage_mv: Some(mv),
                        status: status.to_string(),
                        source: "HID++ 2.0 (0x1001)".to_string(),
                    });
                }
            }
        }

        // 2. Unified Battery (0x1004)
        if let Ok(fidx) = self.feature_index(feature_id::UNIFIED_BATTERY) {
            if let Ok(reply) = self.request(fidx, 0x01, &[], Duration::from_millis(600)) {
                let pct = reply.params[0].min(100);
                return Some(BatteryInfo {
                    percentage: pct,
                    voltage_mv: None,
                    status: "Đang hoạt động".to_string(),
                    source: "HID++ 2.0 (0x1004)".to_string(),
                });
            }
        }

        // 3. Battery Status (0x1000)
        if let Ok(fidx) = self.feature_index(feature_id::BATTERY_STATUS) {
            if let Ok(reply) = self.request(fidx, 0x00, &[], Duration::from_millis(600)) {
                let pct = reply.params[0].min(100);
                return Some(BatteryInfo {
                    percentage: pct,
                    voltage_mv: None,
                    status: "Đang hoạt động".to_string(),
                    source: "HID++ 2.0 (0x1000)".to_string(),
                });
            }
        }

        // 4. Linux sysfs fallback
        read_sysfs_g304_battery()
    }

    /// Wait up to `timeout` for the next mouse event (DPI button press, onboard DPI switch, etc.).
    pub fn poll_event(&mut self, timeout: Duration) -> Result<Option<MouseEvent>, HidppError> {
        let deadline = Instant::now() + timeout;

        loop {
            if let Some(pkt) = self.event_queue.pop_front() {
                if let Some(ev) = self.decode_event_packet(&pkt) {
                    return Ok(Some(ev));
                }
                continue;
            }

            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            let Some(pkt) = self.read_raw_packet(deadline - now)? else {
                return Ok(None);
            };
            if let Some(ev) = self.decode_event_packet(&pkt) {
                return Ok(Some(ev));
            }
        }
    }

    fn decode_event_packet(&mut self, pkt: &HidppPacket) -> Option<MouseEvent> {
        // 0. Mouse Button Spy (0x8110) event 0x00: physical button bitmask (G304 Button 6 = DPI button!)
        if let Some(&fidx) = self.features.get(&feature_id::MOUSE_BUTTON_SPY) {
            if pkt.feature_index == fidx && pkt.function_id == 0x00 {
                let is_down = is_spy_dpi_button_down(&pkt.params);
                let rising_edge = is_down && !self.spy_dpi_button_was_down;
                self.spy_dpi_button_was_down = is_down;
                if rising_edge {
                    return Some(MouseEvent::DpiButtonPressed {
                        cid: control_id::DPI_SWITCH,
                    });
                }
                return None;
            }
        }

        // 1. Special Keys & Mouse Buttons (0x1B04) event 0x00: divertedButtonsEvent
        if let Some(&fidx) = self.features.get(&feature_id::SPECIAL_KEYS_MSE_BUTTONS) {
            if pkt.feature_index == fidx && pkt.function_id == 0x00 {
                let cids = parse_diverted_cids(&pkt.params);
                let dpi_pressed_cid = cids
                    .iter()
                    .copied()
                    .find(|&c| c == self.dpi_button_cid || control_id::is_dpi_cid(c));

                let is_down = dpi_pressed_cid.is_some();
                let rising_edge = is_down && !self.dpi_button_was_down;
                self.dpi_button_was_down = is_down;

                if rising_edge {
                    return Some(MouseEvent::DpiButtonPressed {
                        cid: dpi_pressed_cid.unwrap_or(self.dpi_button_cid),
                    });
                }
                return None;
            }
        }

        // 2. Onboard Profiles (0x8100) event 0x01: currentDPIIndexChanged
        if let Some(&fidx) = self.features.get(&feature_id::ONBOARD_PROFILES) {
            if pkt.feature_index == fidx && pkt.function_id == 0x01 {
                let idx = pkt.params[0];
                return Some(MouseEvent::OnboardDpiIndexChanged { index: idx });
            }
        }

        // 2.5 Wireless Device Status (0x1D4B) event 0x00: mouse woke up from sleep / reconnected
        if let Some(&fidx) = self.features.get(&feature_id::WIRELESS_DEVICE_STATUS) {
            if pkt.feature_index == fidx && pkt.function_id == 0x00 && pkt.params[0] == 0x01 {
                self.led_sw_control_active = false;
                return Some(MouseEvent::DeviceReconnected);
            }
        }

        // 3. Battery Voltage (0x1001) event 0x00
        if let Some(&fidx) = self.features.get(&feature_id::BATTERY_VOLTAGE) {
            if pkt.feature_index == fidx && pkt.function_id == 0x00 {
                let mv = u16::from_be_bytes([pkt.params[0], pkt.params[1]]);
                if mv > 500 && mv < 2500 {
                    let pct = voltage_mv_to_percent_aa(mv);
                    return Some(MouseEvent::BatteryUpdated(BatteryInfo {
                        percentage: pct,
                        voltage_mv: Some(mv),
                        status: if pct < 20 { "Pin yếu" } else { "Bình thường" }.to_string(),
                        source: "HID++ 2.0 (event)".to_string(),
                    }));
                }
            }
        }

        None
    }
}

impl Drop for G304Device {
    fn drop(&mut self) {
        self.restore_default_dpi_button();
    }
}
