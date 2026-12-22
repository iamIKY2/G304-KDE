use std::collections::HashMap;

use anyhow::{Context, Result};
use tracing::{debug, warn};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const PLASMA_OSD_DEST: &str = "org.kde.plasmashell";
const PLASMA_OSD_PATH: &str = "/org/kde/osdService";
const PLASMA_OSD_IFACE: &str = "org.kde.osdService";

/// Return the custom `g304-kde` icon name when installed in the user/system icon theme,
/// falling back cleanly to `input-mouse` when running straight from `cargo run`.
pub fn app_icon_name() -> &'static str {
    let user_has_icon = dirs::data_local_dir().is_some_and(|dir| {
        dir.join("icons/hicolor/scalable/apps/g304-kde.svg").exists()
            || dir.join("icons/hicolor/256x256/apps/g304-kde.png").exists()
    });
    let system_has_icon =
        std::path::Path::new("/usr/share/icons/hicolor/scalable/apps/g304-kde.svg").exists();

    if user_has_icon || system_has_icon {
        "g304-kde"
    } else {
        "input-mouse"
    }
}

/// Show a native KDE Plasma 6.3.6 On-Screen Display (OSD) popup via `org.kde.osdService.showText`.
///
/// Falls back to a transient `org.freedesktop.Notifications` notification if Plasma OSD is unavailable.
pub fn show_kde_osd(icon: &str, text: &str) -> Result<()> {
    let conn = Connection::session()
        .context("Không thể kết nối session D-Bus để hiển thị KDE OSD")?;

    let osd_result = (|| -> Result<()> {
        let proxy = Proxy::new(&conn, PLASMA_OSD_DEST, PLASMA_OSD_PATH, PLASMA_OSD_IFACE)?;
        proxy.call_method("showText", &(icon, text))?;
        Ok(())
    })();

    match osd_result {
        Ok(()) => {
            debug!("KDE Plasma 6 OSD: [{icon}] {text}");
            Ok(())
        }
        Err(e) => {
            warn!("org.kde.osdService.showText thất bại ({e}), thử fallback Desktop Notification");
            show_desktop_notification(&conn, icon, "Logitech G304", text)
        }
    }
}

fn show_desktop_notification(
    conn: &Connection,
    icon: &str,
    summary: &str,
    body: &str,
) -> Result<()> {
    let proxy = Proxy::new(
        conn,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )?;
    let actions: Vec<&str> = Vec::new();
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    // replace_id = 30401 so repeated DPI presses update the same notification cleanly
    let _: u32 = proxy.call(
        "Notify",
        &("g304-kde", 30401u32, icon, summary, body, actions, hints, 2000i32),
    )?;
    Ok(())
}
