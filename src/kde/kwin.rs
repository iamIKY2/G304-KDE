use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const KWIN_DEST: &str = "org.kde.KWin";
const KWIN_MANAGER_PATH: &str = "/org/kde/KWin/InputDevice";
const KWIN_MANAGER_IFACE: &str = "org.kde.KWin.InputDeviceManager";
const KWIN_DEVICE_IFACE: &str = "org.kde.KWin.InputDevice";

const LOGITECH_VENDOR_ID: u32 = 0x046D;

/// Pointer acceleration profile supported by libinput & KDE Plasma 6.3.6 KWin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccelProfile {
    /// Flat (1:1 raw-like linear pointer movement — recommended for gaming).
    Flat,
    /// Adaptive (standard dynamic acceleration curve).
    Adaptive,
}

impl AccelProfile {
    pub fn label_vi(self) -> &'static str {
        match self {
            AccelProfile::Flat => "Phẳng (Flat / Gaming)",
            AccelProfile::Adaptive => "Thích ứng (Adaptive)",
        }
    }
}

/// Information about the Logitech G304 input device managed by KWin on KDE Plasma 6.3.6.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KwinMouseDevice {
    pub sys_name: String,
    pub dbus_path: String,
    pub name: String,
    pub vendor: u32,
    pub product: u32,
    pub pointer_acceleration: f64,
    pub profile: AccelProfile,
}

/// Controller for KDE Plasma 6.3.6 KWin pointer sensitivity over session D-Bus.
pub struct KwinController {
    conn: Connection,
}

impl KwinController {
    /// Connect to the current user's KDE Plasma 6.3.6 session D-Bus.
    pub fn connect() -> Result<Self> {
        let conn = Connection::session()
            .context("Không thể kết nối session D-Bus của KDE Plasma 6.3.6")?;
        Ok(Self { conn })
    }

    /// List all `eventX` sysNames known to KWin (`org.kde.KWin.InputDeviceManager.devicesSysNames`),
    /// with fallback to `/dev/input/by-id`.
    pub fn list_device_sys_names(&self) -> Vec<String> {
        if let Ok(proxy) = Proxy::new(
            &self.conn,
            KWIN_DEST,
            KWIN_MANAGER_PATH,
            KWIN_MANAGER_IFACE,
        ) {
            if let Ok(names) = proxy.get_property::<Vec<String>>("devicesSysNames") {
                if !names.is_empty() {
                    return names;
                }
            }
        }

        // Fallback: scan /dev/input/by-id for Logitech mouse event nodes
        let mut fallback = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/dev/input/by-id") {
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.to_lowercase().contains("logitech") && fname.contains("event-mouse") {
                    if let Ok(target) = std::fs::read_link(entry.path()) {
                        if let Some(sys_name) = target.file_name().and_then(|s| s.to_str()) {
                            fallback.push(sys_name.to_string());
                        }
                    }
                }
            }
        }
        fallback
    }

    /// Inspect a single KWin InputDevice object by `sys_name` (e.g. `"event13"`).
    pub fn inspect_device(&self, sys_name: &str) -> Result<KwinMouseDevice> {
        let dbus_path = format!("{KWIN_MANAGER_PATH}/{sys_name}");
        let proxy = Proxy::new(&self.conn, KWIN_DEST, dbus_path.as_str(), KWIN_DEVICE_IFACE)
            .with_context(|| format!("Không thể tạo KWin proxy cho {dbus_path}"))?;

        let is_pointer: bool = proxy.get_property("pointer").unwrap_or(false);
        if !is_pointer {
            bail!("{sys_name} không phải là thiết bị chuột (pointer=false)");
        }

        let name: String = proxy.get_property("name").unwrap_or_default();
        let vendor: u32 = proxy.get_property("vendor").unwrap_or(0);
        let product: u32 = proxy.get_property("product").unwrap_or(0);
        let pointer_acceleration: f64 = proxy.get_property("pointerAcceleration").unwrap_or(0.0);
        let flat: bool = proxy
            .get_property("pointerAccelerationProfileFlat")
            .unwrap_or(false);
        drop(proxy);

        let profile = if flat {
            AccelProfile::Flat
        } else {
            AccelProfile::Adaptive
        };

        Ok(KwinMouseDevice {
            sys_name: sys_name.to_string(),
            dbus_path,
            name,
            vendor,
            product,
            pointer_acceleration,
            profile,
        })
    }

    /// Find the Logitech G304 mouse device in KWin (matching G304/G305 name or Logitech VID `0x046D`).
    pub fn find_g304_mouse(&self) -> Result<KwinMouseDevice> {
        let sys_names = self.list_device_sys_names();
        let mut logitech_fallback: Option<KwinMouseDevice> = None;

        for sys_name in &sys_names {
            let Ok(dev) = self.inspect_device(sys_name) else {
                continue;
            };
            debug!(
                "KWin pointer device: {} name='{}' vid=0x{:04X} pid=0x{:04X} accel={:.2}",
                dev.sys_name, dev.name, dev.vendor, dev.product, dev.pointer_acceleration
            );

            let upper = dev.name.to_uppercase();
            if upper.contains("G304") || upper.contains("G305") || dev.product == 0x4074 {
                return Ok(dev);
            }
            if dev.vendor == LOGITECH_VENDOR_ID && logitech_fallback.is_none() {
                logitech_fallback = Some(dev);
            }
        }

        if let Some(dev) = logitech_fallback {
            return Ok(dev);
        }

        // Last resort: check /dev/input/by-id directly for Logitech mouse symlink
        if let Some(sys_name) = find_logitech_event_from_dev_by_id() {
            if let Ok(dev) = self.inspect_device(&sys_name) {
                return Ok(dev);
            }
        }

        bail!("Không tìm thấy chuột Logitech G304 trong KWin (org.kde.KWin/InputDevice)")
    }

    /// Apply pointer sensitivity (`-1.0..=1.0`) and acceleration profile to the G304 in KDE Plasma 6.3.6 KWin.
    pub fn apply_sensitivity(
        &self,
        accel: f64,
        profile: AccelProfile,
        persist_kcminputrc: bool,
    ) -> Result<KwinMouseDevice> {
        let mut dev = self.find_g304_mouse()?;
        let clamped = accel.clamp(-1.0, 1.0);

        let proxy = Proxy::new(
            &self.conn,
            KWIN_DEST,
            dev.dbus_path.as_str(),
            "org.freedesktop.DBus.Properties",
        )?;

        // Set pointerAcceleration (-1.0 ..= 1.0)
        proxy
            .call_method(
                "Set",
                &(KWIN_DEVICE_IFACE, "pointerAcceleration", Value::F64(clamped)),
            )
            .with_context(|| {
                format!(
                    "Không thể đặt pointerAcceleration={clamped:.2} trên {}",
                    dev.dbus_path
                )
            })?;

        // Set acceleration profile (Flat vs Adaptive)
        let is_flat = matches!(profile, AccelProfile::Flat);
        let _ = proxy.call_method(
            "Set",
            &(
                KWIN_DEVICE_IFACE,
                "pointerAccelerationProfileFlat",
                Value::Bool(is_flat),
            ),
        );
        let _ = proxy.call_method(
            "Set",
            &(
                KWIN_DEVICE_IFACE,
                "pointerAccelerationProfileAdaptive",
                Value::Bool(!is_flat),
            ),
        );
        drop(proxy);

        dev.pointer_acceleration = clamped;
        dev.profile = profile;

        info!(
            "KWin ({}) pointerAcceleration={:+.2}, profile={:?}",
            dev.sys_name, clamped, profile
        );

        if persist_kcminputrc {
            if let Err(e) = persist_to_kcminputrc(&dev) {
                warn!("Không thể lưu vào kcminputrc: {e}");
            }
        }

        Ok(dev)
    }
}

/// Persist pointer acceleration into KDE Plasma 6's `~/.config/kcminputrc` using `kwriteconfig6`.
fn persist_to_kcminputrc(dev: &KwinMouseDevice) -> Result<()> {
    if dev.name.is_empty() || dev.vendor == 0 {
        return Ok(());
    }
    let vendor_str = dev.vendor.to_string();
    let product_str = dev.product.to_string();
    let accel_str = format!("{:.3}", dev.pointer_acceleration);
    let profile_code = match dev.profile {
        AccelProfile::Flat => "1",
        AccelProfile::Adaptive => "2",
    };

    let status1 = Command::new("kwriteconfig6")
        .args([
            "--file",
            "kcminputrc",
            "--group",
            "Libinput",
            "--group",
            &vendor_str,
            "--group",
            &product_str,
            "--group",
            &dev.name,
            "--key",
            "PointerAcceleration",
            &accel_str,
        ])
        .status()
        .context("Không thể chạy kwriteconfig6")?;

    let status2 = Command::new("kwriteconfig6")
        .args([
            "--file",
            "kcminputrc",
            "--group",
            "Libinput",
            "--group",
            &vendor_str,
            "--group",
            &product_str,
            "--group",
            &dev.name,
            "--key",
            "PointerAccelerationProfile",
            profile_code,
        ])
        .status()
        .context("Không thể chạy kwriteconfig6 (profile)")?;

    if !status1.success() || !status2.success() {
        bail!("kwriteconfig6 trả về mã lỗi khác 0");
    }
    Ok(())
}

fn find_logitech_event_from_dev_by_id() -> Option<String> {
    let dir = Path::new("/dev/input/by-id");
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.contains("logitech") && name.contains("event-mouse") {
            if let Ok(target) = std::fs::read_link(entry.path()) {
                if let Some(ev) = target.file_name().and_then(|s| s.to_str()) {
                    return Some(ev.to_string());
                }
            }
        }
    }
    None
}
