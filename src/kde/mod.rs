pub mod kwin;
pub mod osd;

use anyhow::Result;
use crate::config::{ControlMode, SensitivityPreset};
use self::kwin::{KwinController, KwinMouseDevice};
use self::osd::{app_icon_name, show_kde_osd};

/// Format a crisp KDE Plasma 6 OSD label for a sensitivity stage change.
pub fn format_osd_text(preset: &SensitivityPreset, mode: ControlMode, actual_dpi: Option<u16>) -> String {
    let dpi_val = actual_dpi.unwrap_or(preset.hardware_dpi);
    match mode {
        ControlMode::Combined => format!(
            "G304 • {} — {} DPI | KWin {:+.2}",
            preset.name, dpi_val, preset.kwin_accel
        ),
        ControlMode::HardwareDpi => format!("G304 • {} — {} DPI", preset.name, dpi_val),
        ControlMode::KwinOnly => format!(
            "G304 • {} — KWin {:+.2} ({})",
            preset.name,
            preset.kwin_accel,
            preset.accel_profile.label_vi()
        ),
    }
}

/// Apply KWin sensitivity if the selected mode uses KWin, and optionally show KDE Plasma 6 OSD.
pub fn apply_kde_for_preset(
    preset: &SensitivityPreset,
    mode: ControlMode,
    actual_dpi: Option<u16>,
    show_osd: bool,
    persist_kcminputrc: bool,
) -> Result<Option<KwinMouseDevice>> {
    let kwin_dev = match mode {
        ControlMode::Combined | ControlMode::KwinOnly => {
            let ctrl = KwinController::connect()?;
            let dev = ctrl.apply_sensitivity(
                preset.kwin_accel,
                preset.accel_profile,
                persist_kcminputrc,
            )?;
            Some(dev)
        }
        ControlMode::HardwareDpi => None,
    };

    if show_osd {
        let text = format_osd_text(preset, mode, actual_dpi);
        let _ = show_kde_osd(app_icon_name(), &text);
    }

    Ok(kwin_dev)
}
