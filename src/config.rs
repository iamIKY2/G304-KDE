use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::hidpp::features::{LedMode, PollingRate};
use crate::kde::kwin::AccelProfile;

fn default_led_mode() -> LedMode {
    LedMode::Static
}

fn default_true() -> bool {
    true
}

/// How pressing the G304 DPI button adjusts mouse sensitivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlMode {
    /// Adjust BOTH Logitech G304 hardware DPI (HID++ 2.0) and KDE Plasma 6.3.6 KWin pointerAcceleration.
    Combined,
    /// Adjust ONLY Logitech G304 hardware DPI (200..=12000 via HID++ 2.0).
    HardwareDpi,
    /// Adjust ONLY KDE Plasma 6.3.6 KWin pointerAcceleration (-1.0..=+1.0 via D-Bus).
    KwinOnly,
}

impl ControlMode {
    pub fn label_vi(self) -> &'static str {
        match self {
            ControlMode::Combined => "Kết hợp (DPI phần cứng + KWin Plasma)",
            ControlMode::HardwareDpi => "Chỉ DPI phần cứng (HID++ 2.0)",
            ControlMode::KwinOnly => "Chỉ độ nhạy KWin Plasma 6.3.6",
        }
    }

    pub fn description_vi(self) -> &'static str {
        match self {
            ControlMode::Combined => {
                "Đặt cả DPI cảm biến HERO trên chuột G304 lẫn tốc độ con trỏ KWin (D-Bus)."
            }
            ControlMode::HardwareDpi => {
                "Chỉ đổi DPI cảm biến HERO (200–12000) trên chuột G304, giữ nguyên cài đặt KWin."
            }
            ControlMode::KwinOnly => {
                "Giữ nguyên DPI phần cứng, chỉ điều chỉnh pointerAcceleration trong KWin Plasma 6.3.6."
            }
        }
    }
}

/// A single DPI / sensitivity stage cycled by the G304 DPI button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SensitivityPreset {
    pub name: String,
    /// RGB color badge shown in GUI (mirrors G304 DPI LED colors: Yellow, White, Orange, Magenta, Cyan).
    pub color: [u8; 3],
    /// Hardware DPI on G304 HERO sensor (200..=12000, step 50).
    pub hardware_dpi: u16,
    /// KDE Plasma 6.3.6 KWin `pointerAcceleration` (-1.0..=1.0).
    pub kwin_accel: f64,
    /// KWin acceleration profile (Flat / Adaptive).
    pub accel_profile: AccelProfile,
}

/// Persistent user configuration saved at `~/.config/g304-kde/config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    pub mode: ControlMode,
    pub active_preset: usize,
    pub polling_rate: PollingRate,
    #[serde(default = "default_led_mode")]
    pub led_mode: LedMode,
    #[serde(default = "default_true")]
    pub sync_led_with_preset: bool,
    pub show_kde_osd: bool,
    pub persist_kcminputrc: bool,
    /// Capture G304 DPI button via HID++ 2.0 Host Mode + `0x8110` Button Spy / `0x1B04` divert.
    pub capture_dpi_button: bool,
    pub presets: Vec<SensitivityPreset>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mode: ControlMode::Combined,
            active_preset: 1,
            polling_rate: PollingRate::Hz1000,
            led_mode: LedMode::Static,
            sync_led_with_preset: true,
            show_kde_osd: true,
            persist_kcminputrc: false,
            capture_dpi_button: true,
            presets: vec![
                SensitivityPreset {
                    name: "Chính xác (Sniper)".to_string(),
                    color: [245, 208, 66], // Yellow (G304 LED 1)
                    hardware_dpi: 400,
                    kwin_accel: -0.35,
                    accel_profile: AccelProfile::Flat,
                },
                SensitivityPreset {
                    name: "Làm việc".to_string(),
                    color: [235, 240, 248], // White (G304 LED 2)
                    hardware_dpi: 800,
                    kwin_accel: 0.0,
                    accel_profile: AccelProfile::Flat,
                },
                SensitivityPreset {
                    name: "Gaming".to_string(),
                    color: [245, 140, 48], // Orange (G304 LED 3)
                    hardware_dpi: 1600,
                    kwin_accel: 0.15,
                    accel_profile: AccelProfile::Flat,
                },
                SensitivityPreset {
                    name: "Siêu nhanh".to_string(),
                    color: [218, 92, 232], // Magenta (G304 LED 4)
                    hardware_dpi: 3200,
                    kwin_accel: 0.40,
                    accel_profile: AccelProfile::Adaptive,
                },
            ],
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("g304-kde").join("config.toml")
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path();
        if !path.exists() {
            let cfg = Self::default();
            let _ = cfg.save();
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("Không thể đọc file cấu hình {}", path.display()))?;
        let mut cfg: Self = toml::from_str(&text)
            .with_context(|| format!("File cấu hình {} không hợp lệ", path.display()))?;
        cfg.sanitize();
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("Không thể tạo thư mục {}", parent.display()))?;
        }
        let serialized = toml::to_string_pretty(self)?;
        std::fs::write(&path, serialized)
            .with_context(|| format!("Không thể ghi file cấu hình {}", path.display()))?;
        Ok(())
    }

    pub fn sanitize(&mut self) {
        if self.presets.is_empty() {
            self.presets = Self::default().presets;
        }
        if self.active_preset >= self.presets.len() {
            self.active_preset = 0;
        }
        for preset in &mut self.presets {
            preset.hardware_dpi = preset.hardware_dpi.clamp(200, 12000);
            preset.kwin_accel = preset.kwin_accel.clamp(-1.0, 1.0);
        }
    }

    pub fn current_preset(&self) -> &SensitivityPreset {
        let idx = self.active_preset.min(self.presets.len().saturating_sub(1));
        &self.presets[idx]
    }

    pub fn next_preset_index(&self) -> usize {
        if self.presets.is_empty() {
            return 0;
        }
        (self.active_preset + 1) % self.presets.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip_toml() {
        let cfg = AppConfig::default();
        let text = toml::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = toml::from_str(&text).expect("deserialize");
        assert_eq!(parsed, cfg);
    }

    #[test]
    fn cycle_wraps_around() {
        let mut cfg = AppConfig::default();
        cfg.active_preset = cfg.presets.len() - 1;
        assert_eq!(cfg.next_preset_index(), 0);
    }
}
