#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PKG_NAME="g304-kde"
VERSION="$(awk -F'"' '/^version =/{print $2; exit}' "$PROJECT_DIR/Cargo.toml")"
ARCH="$(uname -m)"
RPM_TOPDIR="$PROJECT_DIR/target/rpmbuild"
OUT_DIR="${1:-$PROJECT_DIR}"

if ! command -v rpmbuild >/dev/null 2>&1; then
    echo "Lỗi: Chưa cài rpmbuild. Trên Fedora hãy chạy: sudo dnf install -y rpm-build" >&2
    exit 1
fi

if ! command -v cargo >/dev/null 2>&1 && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi

echo "==> 1. Build bản release ($PKG_NAME v$VERSION cho $ARCH)..."
if [[ ! -x "$PROJECT_DIR/target/release/$PKG_NAME" ]] || [[ "${FORCE_CARGO_BUILD:-1}" == "1" ]]; then
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Lỗi: Không tìm thấy cargo trong PATH. Hãy chạy: source \"\$HOME/.cargo/env\"" >&2
        exit 1
    fi
    (cd "$PROJECT_DIR" && cargo build --release --locked)
fi

echo "==> 2. Chuẩn bị cây rpmbuild tại $RPM_TOPDIR..."
rm -rf "$RPM_TOPDIR"
mkdir -p "$RPM_TOPDIR"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}

cat > "$RPM_TOPDIR/SPECS/${PKG_NAME}.spec" <<EOF
%global debug_package %{nil}
%global source_date_epoch_from_changelog 0
%{!?_userunitdir:%global _userunitdir /usr/lib/systemd/user}
%{!?_udevrulesdir:%global _udevrulesdir /usr/lib/udev/rules.d}

Name:           ${PKG_NAME}
Version:        ${VERSION}
Release:        1%{?dist}
Summary:        Logitech G304/G305 DPI & LED controller for KDE Plasma 6

License:        MIT
URL:            https://github.com/iamIKY2/G304-KDE
Recommends:     google-noto-sans-fonts
Recommends:     systemd-udev

%description
Pure Rust controller for Logitech G304/G305 (046d:4074) using HID++ 2.0.
Syncs physical DPI button, RGB LED, hardware DPI, polling rate, KWin
pointer acceleration, and native KDE Plasma 6 OSD notifications.

%install
mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/scalable/apps
mkdir -p %{buildroot}%{_userunitdir}/graphical-session.target.wants
mkdir -p %{buildroot}%{_sysconfdir}/xdg/autostart
mkdir -p %{buildroot}%{_udevrulesdir}

install -m 755 "${PROJECT_DIR}/target/release/${PKG_NAME}" "%{buildroot}%{_bindir}/${PKG_NAME}"

sed 's|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g' \
  "${PROJECT_DIR}/assets/g304-kde.desktop" > "%{buildroot}%{_datadir}/applications/g304-kde.desktop"
chmod 644 "%{buildroot}%{_datadir}/applications/g304-kde.desktop"

sed 's|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g' \
  "${PROJECT_DIR}/assets/g304-kde-daemon.service" > "%{buildroot}%{_userunitdir}/g304-kde-daemon.service"
chmod 644 "%{buildroot}%{_userunitdir}/g304-kde-daemon.service"

# Auto-enable background daemon for all users on graphical session login
ln -sf "../g304-kde-daemon.service" \
  "%{buildroot}%{_userunitdir}/graphical-session.target.wants/g304-kde-daemon.service"

# XDG autostart fallback for non-systemd desktop sessions (skipped by systemd via X-systemd-skip=true)
sed 's|%h/.local/bin/g304-kde|/usr/bin/g304-kde|g' \
  "${PROJECT_DIR}/assets/g304-kde-daemon.desktop" > "%{buildroot}%{_sysconfdir}/xdg/autostart/g304-kde-daemon.desktop"
chmod 644 "%{buildroot}%{_sysconfdir}/xdg/autostart/g304-kde-daemon.desktop"

install -m 644 "${PROJECT_DIR}/assets/70-logitech-g304.rules" \
  "%{buildroot}%{_udevrulesdir}/70-logitech-g304.rules"

install -m 644 "${PROJECT_DIR}/assets/icons/g304-kde.svg" \
  "%{buildroot}%{_datadir}/icons/hicolor/scalable/apps/g304-kde.svg"
for size in 48 64 128 256 512; do
  if [ -f "${PROJECT_DIR}/assets/icons/g304-kde-\${size}.png" ]; then
    mkdir -p "%{buildroot}%{_datadir}/icons/hicolor/\${size}x\${size}/apps"
    install -m 644 "${PROJECT_DIR}/assets/icons/g304-kde-\${size}.png" \
      "%{buildroot}%{_datadir}/icons/hicolor/\${size}x\${size}/apps/g304-kde.png"
  fi
done

install -Dm644 "${PROJECT_DIR}/README.md" "%{buildroot}%{_docdir}/%{name}/README.md"
install -Dm644 "${PROJECT_DIR}/README.en.md" "%{buildroot}%{_docdir}/%{name}/README.en.md"
if [ -f "${PROJECT_DIR}/LICENSE" ]; then
  install -Dm644 "${PROJECT_DIR}/LICENSE" "%{buildroot}%{_licensedir}/%{name}/LICENSE"
fi
EOF

cat >> "$RPM_TOPDIR/SPECS/${PKG_NAME}.spec" <<'EOF'

%post
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules >/dev/null 2>&1 || true
  udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || true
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
        %{_bindir}/%{name} stop-daemon >/dev/null 2>&1 || true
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

%preun
if [ "$1" -eq 0 ]; then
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
        %{_bindir}/%{name} stop-daemon >/dev/null 2>&1 || true
    done
  fi
fi

%postun
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules >/dev/null 2>&1 || true
  udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || true
fi
if [ "$1" -eq 0 ]; then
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

%files
%{_bindir}/%{name}
%{_datadir}/applications/g304-kde.desktop
%{_userunitdir}/g304-kde-daemon.service
%{_userunitdir}/graphical-session.target.wants/g304-kde-daemon.service
%config(noreplace) %{_sysconfdir}/xdg/autostart/g304-kde-daemon.desktop
%{_udevrulesdir}/70-logitech-g304.rules
%{_datadir}/icons/hicolor/*/apps/g304-kde.*
%{_docdir}/%{name}/README.md
%{_docdir}/%{name}/README.en.md
%{_licensedir}/%{name}/LICENSE
EOF

echo "==> 3. Đóng gói .rpm..."
rpmbuild --define "_topdir $RPM_TOPDIR" --define "_tmppath ${TMPDIR:-/tmp}" -bb "$RPM_TOPDIR/SPECS/${PKG_NAME}.spec"

RPM_FILE="$(find "$RPM_TOPDIR/RPMS" -name "${PKG_NAME}-*.rpm" | head -n 1)"
if [[ -z "$RPM_FILE" ]]; then
    echo "Lỗi: Không tìm thấy file .rpm sau khi build!" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
cp -f "$RPM_FILE" "$OUT_DIR/"
FINAL_RPM="$OUT_DIR/$(basename "$RPM_FILE")"
echo ""
echo "✔ Đã tạo gói RPM: $FINAL_RPM"
echo "  Cài đặt: sudo dnf install $FINAL_RPM"
