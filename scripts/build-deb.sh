#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PKG_NAME="g304-kde"
VERSION="$(awk -F'"' '/^version =/{print $2; exit}' "$PROJECT_DIR/Cargo.toml")"
OUT_DIR="${1:-$PROJECT_DIR}"

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "Lỗi: Chưa cài dpkg-deb. Trên Debian/Ubuntu/Parrot hãy chạy: sudo apt install -y dpkg-dev" >&2
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1 && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

if command -v dpkg >/dev/null 2>&1; then
    ARCH="$(dpkg --print-architecture)"
else
    case "$(uname -m)" in
        x86_64) ARCH="amd64" ;;
        aarch64) ARCH="arm64" ;;
        *) ARCH="$(uname -m)" ;;
    esac
fi

DEB_ROOT="$PROJECT_DIR/target/debbuild"
DEB_DIR="$DEB_ROOT/${PKG_NAME}_${VERSION}_${ARCH}"
DEB_FILENAME="${PKG_NAME}_${VERSION}_${ARCH}.deb"

echo "==> 1. Build bản release ($PKG_NAME v$VERSION cho $ARCH)..."
if [[ ! -x "$PROJECT_DIR/target/release/$PKG_NAME" ]] || [[ "${FORCE_CARGO_BUILD:-1}" == "1" ]]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Lỗi: Không tìm thấy cargo trong PATH. Hãy chạy: source \"\$HOME/.cargo/env\"" >&2
        exit 1
    fi
    (cd "$PROJECT_DIR" && cargo build --release --locked)
fi

echo "==> 2. Chuẩn bị cây gói .deb tại $DEB_DIR..."
rm -rf "$DEB_ROOT"
mkdir -p \
    "${DEB_DIR}/DEBIAN" \
    "${DEB_DIR}/usr/bin" \
    "${DEB_DIR}/usr/share/applications" \
    "${DEB_DIR}/usr/share/icons/hicolor/scalable/apps" \
    "${DEB_DIR}/usr/lib/systemd/user/graphical-session.target.wants" \
    "${DEB_DIR}/etc/xdg/autostart" \
    "${DEB_DIR}/lib/udev/rules.d" \
    "${DEB_DIR}/usr/share/doc/${PKG_NAME}"

# Binary
install -m 755 "${PROJECT_DIR}/target/release/${PKG_NAME}" "${DEB_DIR}/usr/bin/${PKG_NAME}"

# Desktop launcher (point Exec to /usr/bin/g304-kde)
sed "s|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g" \
    "${PROJECT_DIR}/assets/g304-kde.desktop" > "${DEB_DIR}/usr/share/applications/g304-kde.desktop"
chmod 644 "${DEB_DIR}/usr/share/applications/g304-kde.desktop"

# systemd user unit (point ExecStart to /usr/bin/g304-kde)
sed "s|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g" \
    "${PROJECT_DIR}/assets/g304-kde-daemon.service" > "${DEB_DIR}/usr/lib/systemd/user/g304-kde-daemon.service"
chmod 644 "${DEB_DIR}/usr/lib/systemd/user/g304-kde-daemon.service"

# Auto-enable background daemon for all users on graphical session login
ln -sf "../g304-kde-daemon.service" \
    "${DEB_DIR}/usr/lib/systemd/user/graphical-session.target.wants/g304-kde-daemon.service"

# XDG autostart fallback for non-systemd desktop sessions (skipped by systemd via X-systemd-skip=true)
sed "s|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g" \
    "${PROJECT_DIR}/assets/g304-kde-daemon.desktop" > "${DEB_DIR}/etc/xdg/autostart/g304-kde-daemon.desktop"
chmod 644 "${DEB_DIR}/etc/xdg/autostart/g304-kde-daemon.desktop"

# udev rule (priority < 73 so systemd 73-seat-late.rules applies TAG+="uaccess")
install -m 644 "${PROJECT_DIR}/assets/70-logitech-g304.rules" \
    "${DEB_DIR}/lib/udev/rules.d/70-logitech-g304.rules"

# Icons
install -m 644 "${PROJECT_DIR}/assets/icons/g304-kde.svg" \
    "${DEB_DIR}/usr/share/icons/hicolor/scalable/apps/g304-kde.svg"
for size in 48 64 128 256 512; do
    if [ -f "${PROJECT_DIR}/assets/icons/g304-kde-${size}.png" ]; then
        mkdir -p "${DEB_DIR}/usr/share/icons/hicolor/${size}x${size}/apps"
        install -m 644 "${PROJECT_DIR}/assets/icons/g304-kde-${size}.png" \
            "${DEB_DIR}/usr/share/icons/hicolor/${size}x${size}/apps/g304-kde.png"
    fi
done

# Docs / License
install -m 644 "${PROJECT_DIR}/README.md" "${DEB_DIR}/usr/share/doc/${PKG_NAME}/README.md"
install -m 644 "${PROJECT_DIR}/README.en.md" "${DEB_DIR}/usr/share/doc/${PKG_NAME}/README.en.md"
if [ -f "${PROJECT_DIR}/LICENSE" ]; then
    install -m 644 "${PROJECT_DIR}/LICENSE" "${DEB_DIR}/usr/share/doc/${PKG_NAME}/copyright"
fi

# Conffiles
cat > "${DEB_DIR}/DEBIAN/conffiles" <<'EOF'
/etc/xdg/autostart/g304-kde-daemon.desktop
EOF

# Control file
INSTALLED_SIZE="$(du -sk "${DEB_DIR}" | cut -f1)"
cat > "${DEB_DIR}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_SIZE}
Maintainer: iamiky <iamiky@users.noreply.github.com>
Depends: libc6, libgcc-s1
Recommends: fonts-noto-core, udev, systemd
Description: Logitech G304/G305 DPI & LED controller for KDE Plasma 6
 Pure Rust controller for Logitech G304/G305 (046d:4074) using HID++ 2.0.
 Syncs physical DPI button, RGB LED, hardware DPI, polling rate, KWin
 pointer acceleration, and native KDE Plasma 6 OSD notifications.
EOF

# Post-install script
cat > "${DEB_DIR}/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "configure" ]; then
  if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  fi

  # Automatically reload and start/restart the background daemon for active desktop user sessions
  if [ -d /run/user ] && command -v systemctl >/dev/null 2>&1 && command -v runuser >/dev/null 2>&1; then
    for runtime_dir in /run/user/*; do
      [ -S "$runtime_dir/bus" ] || continue
      uid="${runtime_dir##*/}"
      case "$uid" in
        ''|*[!0-9]*) continue ;;
      esac
      [ "$uid" -ge 1000 ] || continue
      user="$(getent passwd "$uid" 2>/dev/null | cut -d: -f1 || true)"
      [ -n "$user" ] || continue
      runuser -u "$user" -- env \
        XDG_RUNTIME_DIR="$runtime_dir" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
        systemctl --user daemon-reload >/dev/null 2>&1 || true
      if ! runuser -u "$user" -- env \
        XDG_RUNTIME_DIR="$runtime_dir" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
        systemctl --user is-active --quiet g304-kde-daemon.service >/dev/null 2>&1; then
        runuser -u "$user" -- env \
          XDG_RUNTIME_DIR="$runtime_dir" \
          DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
          /usr/bin/g304-kde stop-daemon >/dev/null 2>&1 || true
      fi
      runuser -u "$user" -- env \
        XDG_RUNTIME_DIR="$runtime_dir" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
        systemctl --user restart g304-kde-daemon.service >/dev/null 2>&1 || true
    done
  fi

  echo "g304-kde installed successfully!"
  echo "Background daemon (g304-kde-daemon.service) is enabled automatically on login and stays active after closing the GUI."
  echo "(If /dev/hidraw* reports PermissionDenied, unplug and replug the USB Lightspeed receiver once.)"
fi
exit 0
EOF
chmod 755 "${DEB_DIR}/DEBIAN/postinst"

# Pre-remove script (cleanly stop daemon on uninstall)
cat > "${DEB_DIR}/DEBIAN/prerm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  if [ -d /run/user ] && command -v runuser >/dev/null 2>&1; then
    for runtime_dir in /run/user/*; do
      [ -S "$runtime_dir/bus" ] || continue
      uid="${runtime_dir##*/}"
      case "$uid" in
        ''|*[!0-9]*) continue ;;
      esac
      [ "$uid" -ge 1000 ] || continue
      user="$(getent passwd "$uid" 2>/dev/null | cut -d: -f1 || true)"
      [ -n "$user" ] || continue
      if command -v systemctl >/dev/null 2>&1; then
        runuser -u "$user" -- env \
          XDG_RUNTIME_DIR="$runtime_dir" \
          DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
          systemctl --user stop g304-kde-daemon.service >/dev/null 2>&1 || true
      fi
      runuser -u "$user" -- env \
        XDG_RUNTIME_DIR="$runtime_dir" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
        /usr/bin/g304-kde stop-daemon >/dev/null 2>&1 || true
    done
  fi
fi
exit 0
EOF
chmod 755 "${DEB_DIR}/DEBIAN/prerm"

# Post-remove script
cat > "${DEB_DIR}/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if [ "$1" = "remove" ] || [ "$1" = "purge" ]; then
  if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules >/dev/null 2>&1 || true
    udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  fi
  if [ -d /run/user ] && command -v systemctl >/dev/null 2>&1 && command -v runuser >/dev/null 2>&1; then
    for runtime_dir in /run/user/*; do
      [ -S "$runtime_dir/bus" ] || continue
      uid="${runtime_dir##*/}"
      case "$uid" in
        ''|*[!0-9]*) continue ;;
      esac
      [ "$uid" -ge 1000 ] || continue
      user="$(getent passwd "$uid" 2>/dev/null | cut -d: -f1 || true)"
      [ -n "$user" ] || continue
      runuser -u "$user" -- env \
        XDG_RUNTIME_DIR="$runtime_dir" \
        DBUS_SESSION_BUS_ADDRESS="unix:path=$runtime_dir/bus" \
        systemctl --user daemon-reload >/dev/null 2>&1 || true
    done
  fi
fi
exit 0
EOF
chmod 755 "${DEB_DIR}/DEBIAN/postrm"

echo "==> 3. Đóng gói .deb..."
dpkg-deb --build --root-owner-group "${DEB_DIR}"

mkdir -p "$OUT_DIR"
cp -f "${DEB_DIR}.deb" "${OUT_DIR}/${DEB_FILENAME}"
FINAL_DEB="${OUT_DIR}/${DEB_FILENAME}"
echo ""
echo "✔ Đã tạo gói DEB: $FINAL_DEB"
echo "  Cài đặt: sudo apt install $FINAL_DEB"
