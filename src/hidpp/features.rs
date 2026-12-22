use serde::{Deserialize, Serialize};

/// Operating mode of G304 Onboard Profiles (`0x8100`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OnboardMode {
    /// Mouse executes its onboard profile & cycles internal DPI stages on button press.
    Onboard = 0x01,
    /// Host software controls DPI dynamically (`0x2201`) and can divert buttons (`0x1B04`).
    Host = 0x02,
}

impl OnboardMode {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0x01 => Some(Self::Onboard),
            0x02 => Some(Self::Host),
            _ => None,
        }
    }
}

/// Supported polling / report rates for Logitech G304 (125 / 250 / 500 / 1000 Hz).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PollingRate {
    Hz125 = 125,
    Hz250 = 250,
    Hz500 = 500,
    Hz1000 = 1000,
}

impl PollingRate {
    pub const ALL: [PollingRate; 4] = [
        PollingRate::Hz125,
        PollingRate::Hz250,
        PollingRate::Hz500,
        PollingRate::Hz1000,
    ];

    pub fn to_interval_ms(self) -> u8 {
        match self {
            PollingRate::Hz1000 => 1,
            PollingRate::Hz500 => 2,
            PollingRate::Hz250 => 4,
            PollingRate::Hz125 => 8,
        }
    }

    pub fn from_interval_ms(ms: u8) -> Option<Self> {
        match ms {
            1 => Some(PollingRate::Hz1000),
            2 => Some(PollingRate::Hz500),
            4 => Some(PollingRate::Hz250),
            8 => Some(PollingRate::Hz125),
            _ => None,
        }
    }

    pub fn from_hz(hz: u16) -> Option<Self> {
        match hz {
            125 => Some(PollingRate::Hz125),
            250 => Some(PollingRate::Hz250),
            500 => Some(PollingRate::Hz500),
            1000 => Some(PollingRate::Hz1000),
            _ => None,
        }
    }

    pub fn hz(self) -> u16 {
        self as u16
    }
}

/// Battery telemetry reported by G304 via HID++ (`0x1001` / `0x1000` / `0x1004`) or Linux sysfs fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatteryInfo {
    /// Estimated battery percentage `0..=100`.
    pub percentage: u8,
    /// Raw cell voltage in millivolts when read from `0x1001` (e.g. `1480` mV).
    pub voltage_mv: Option<u16>,
    /// Human-readable status string (e.g. `"Đang dùng"`, `"Pin đầy"`, `"Pin yếu"`).
    pub status: String,
    /// Where the reading came from (`"HID++ 0x1001"`, `"HID++ 0x1000"`, `"Linux sysfs"`).
    pub source: String,
}

/// Physical LED lighting behavior on the Logitech G304 (`0x8070` COLOR_LED_EFFECTS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedMode {
    /// LED stays continuously lit in the active stage's RGB color.
    Static,
    /// LED lights up in the active stage's RGB color for 3 seconds on switch, then turns off to save AA battery.
    FlashOnSwitch,
    /// LED breathes smoothly in the active stage's RGB color.
    Breathing,
    /// LED disabled.
    Off,
}

impl LedMode {
    pub fn label_vi(self) -> &'static str {
        match self {
            LedMode::Static => "Luôn sáng màu mức hiện tại (Static)",
            LedMode::FlashOnSwitch => "Sáng 3 giây khi đổi mức (Tiết kiệm pin)",
            LedMode::Breathing => "Nhịp thở (Breathing)",
            LedMode::Off => "Tắt đèn LED",
        }
    }
}

/// DPI limits reported by the HERO sensor (`0x2201`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DpiRange {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

impl Default for DpiRange {
    fn default() -> Self {
        // Logitech G304 HERO 12K sensor specification
        Self {
            min: 200,
            max: 12000,
            step: 50,
        }
    }
}

impl DpiRange {
    /// Clamp and snap an arbitrary DPI value to the nearest valid sensor step.
    pub fn clamp_and_snap(&self, dpi: u16) -> u16 {
        let clamped = dpi.clamp(self.min, self.max);
        let step = self.step.max(1);
        let offset = clamped - self.min;
        let rounded = ((offset + step / 2) / step) * step;
        (self.min + rounded).min(self.max)
    }

    /// Parse HID++ `0x2201` `getSensorDpiList` parameter payload.
    ///
    /// Format is a sequence of big-endian `u16` values terminated by `0x0000`.
    /// A value with top 3 bits `0xE000` encodes a step (`val & 0x1FFF`) between the preceding min and following max.
    pub fn parse_from_hidpp(params: &[u8]) -> Self {
        let mut words = Vec::new();
        for chunk in params.chunks_exact(2) {
            let v = u16::from_be_bytes([chunk[0], chunk[1]]);
            if v == 0 {
                break;
            }
            words.push(v);
        }

        if words.len() >= 3 && (words[1] & 0xE000) == 0xE000 {
            let min = words[0];
            let step = (words[1] & 0x1FFF).max(1);
            let max = words[2];
            if min > 0 && max >= min {
                return Self { min, max, step };
            }
        } else if words.len() >= 2 {
            let min = *words.first().unwrap_or(&200);
            let max = *words.last().unwrap_or(&12000);
            let step = words[1].saturating_sub(words[0]).max(1);
            if min > 0 && max >= min {
                return Self { min, max, step };
            }
        }
        Self::default()
    }
}

/// Convert AA battery voltage (mV, from HID++ `0x1001` on G304) to an approximate percentage.
///
/// Matches standard alkaline/lithium discharge curve used by Solaar & Linux `hid-logitech-hidpp`
/// for single-AA Logitech mice (G304 / G305).
pub fn voltage_mv_to_percent_aa(mv: u16) -> u8 {
    // Table of (millivolts, percentage) descending
    const CURVE: &[(u16, u8)] = &[
        (1500, 100),
        (1450, 95),
        (1400, 85),
        (1350, 75),
        (1300, 60),
        (1250, 45),
        (1200, 30),
        (1150, 20),
        (1100, 12),
        (1050, 6),
        (1000, 2),
        (900, 0),
    ];

    if mv >= CURVE[0].0 {
        return 100;
    }
    if mv <= CURVE[CURVE.len() - 1].0 {
        return 0;
    }

    for win in CURVE.windows(2) {
        let (hi_v, hi_p) = win[0];
        let (lo_v, lo_p) = win[1];
        if mv <= hi_v && mv >= lo_v {
            let span_v = (hi_v - lo_v) as f32;
            let span_p = (hi_p - lo_p) as f32;
            let ratio = (mv - lo_v) as f32 / span_v;
            return (lo_p as f32 + ratio * span_p).round() as u8;
        }
    }
    50
}

/// Parse diverted button CIDs from an HID++ `0x1B04` event `0x00` payload.
pub fn parse_diverted_cids(params: &[u8]) -> Vec<u16> {
    let mut cids = Vec::new();
    // Up to 4 big-endian u16 CIDs in bytes 0..8
    let limit = params.len().min(8);
    for chunk in params[..limit].chunks_exact(2) {
        let cid = u16::from_be_bytes([chunk[0], chunk[1]]);
        if cid == 0 {
            break;
        }
        cids.push(cid);
    }
    cids
}

/// Check if the physical G304 DPI button (Button 6 = bit 5, mask `0x20`) is pressed
/// in a `0x8110` (`MOUSE_BUTTON_SPY`) `mouseButtonEvent` payload.
///
/// Logitech G304 has exactly 6 buttons (bits 0..=5), so checking `(params[0] | params[1]) & 0x20`
/// safely detects Button 6 across both little-endian and big-endian firmware layouts.
pub fn is_spy_dpi_button_down(params: &[u8]) -> bool {
    if params.len() < 2 {
        return params.first().copied().unwrap_or(0) & 0x20 != 0;
    }
    ((params[0] | params[1]) & 0x20) != 0
}

/// Asynchronous events emitted by the G304 mouse over HID++ 2.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MouseEvent {
    /// Physical DPI button pressed (detected via `0x8110` Button Spy or `0x1B04` divert).
    DpiButtonPressed { cid: u16 },
    /// Mouse changed its onboard DPI stage index (detected via `0x8100` event `0x01`).
    OnboardDpiIndexChanged { index: u8 },
    /// Mouse woke up from sleep / reconnected over Lightspeed (`0x1D4B` event `0x00`).
    DeviceReconnected,
    /// Mouse battery voltage / status notification.
    BatteryUpdated(BatteryInfo),
}

/// Read G304 battery info from Linux kernel sysfs (`/sys/class/power_supply/hidpp_battery_*`) as a fallback.
pub fn read_sysfs_g304_battery() -> Option<BatteryInfo> {
    let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("hidpp_battery_") {
            continue;
        }
        let uevent_path = entry.path().join("uevent");
        let content = std::fs::read_to_string(&uevent_path).ok()?;
        let mut model = String::new();
        let mut capacity: Option<u8> = None;
        let mut capacity_level = String::new();
        let mut status = String::new();
        let mut online = true;

        for line in content.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k {
                    "POWER_SUPPLY_MODEL_NAME" => model = v.to_string(),
                    "POWER_SUPPLY_CAPACITY" => capacity = v.parse::<u8>().ok(),
                    "POWER_SUPPLY_CAPACITY_LEVEL" => capacity_level = v.to_string(),
                    "POWER_SUPPLY_STATUS" => status = v.to_string(),
                    "POWER_SUPPLY_ONLINE" => online = v.trim() != "0",
                    _ => {}
                }
            }
        }

        if !model.to_uppercase().contains("G304") && !model.to_uppercase().contains("G305") {
            continue;
        }

        let percentage = capacity.unwrap_or_else(|| match capacity_level.as_str() {
            "Full" => 100,
            "High" => 75,
            "Normal" => 50,
            "Low" => 20,
            "Critical" => 5,
            _ => 0,
        });

        let status_vi = if !online {
            "Đang ngủ / Ngoại tuyến".to_string()
        } else {
            match capacity_level.as_str() {
                "Full" => "Pin đầy".to_string(),
                "High" => "Pin cao".to_string(),
                "Normal" => "Bình thường".to_string(),
                "Low" => "Pin yếu".to_string(),
                "Critical" => "Pin rất yếu!".to_string(),
                _ => {
                    if status.is_empty() {
                        "Đang hoạt động".to_string()
                    } else {
                        status
                    }
                }
            }
        };

        return Some(BatteryInfo {
            percentage,
            voltage_mv: None,
            status: status_vi,
            source: format!("Linux sysfs ({name})"),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_g304_dpi_range() {
        // 200 .. 12000 step 50 => 0x00C8, 0xE032, 0x2EE0
        let params = [0x00, 0xC8, 0xE0, 0x32, 0x2E, 0xE0, 0x00, 0x00];
        let range = DpiRange::parse_from_hidpp(&params);
        assert_eq!(range, DpiRange { min: 200, max: 12000, step: 50 });
        assert_eq!(range.clamp_and_snap(100), 200);
        assert_eq!(range.clamp_and_snap(824), 800);
        assert_eq!(range.clamp_and_snap(826), 850);
        assert_eq!(range.clamp_and_snap(15000), 12000);
    }

    #[test]
    fn voltage_curve_monotonic() {
        assert_eq!(voltage_mv_to_percent_aa(1550), 100);
        assert_eq!(voltage_mv_to_percent_aa(1350), 75);
        assert_eq!(voltage_mv_to_percent_aa(1250), 45);
        assert_eq!(voltage_mv_to_percent_aa(1150), 20);
        assert_eq!(voltage_mv_to_percent_aa(850), 0);
    }

    #[test]
    fn parse_diverted_dpi_button() {
        let params = [0x00, 0xFD, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert_eq!(parse_diverted_cids(&params), vec![0x00FD]);
    }

    #[test]
    fn detect_g304_spy_dpi_button() {
        // Button 6 (DPI) pressed in LE or BE layout
        assert!(is_spy_dpi_button_down(&[0x20, 0x00]));
        assert!(is_spy_dpi_button_down(&[0x00, 0x20]));
        // Left + Right + Side buttons (bits 0..4) must NOT trigger DPI
        assert!(!is_spy_dpi_button_down(&[0x1F, 0x00]));
        assert!(!is_spy_dpi_button_down(&[0x00, 0x00]));
    }
}
