#!/usr/bin/env bash
set -euo pipefail

PROJECT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$PROJECT_DIR/target/release/g304-kde"
BIN_DST="$HOME/.local/bin/g304-kde"
DESKTOP_DST="$HOME/.local/share/applications/g304-kde.desktop"
ICONS_DST="$HOME/.local/share/icons/hicolor"
SYSTEMD_DST="$HOME/.config/systemd/user/g304-kde-daemon.service"
UDEV_DST="/etc/udev/rules.d/70-logitech-g304.rules"
UDEV_LEGACY="/etc/udev/rules.d/99-logitech-g304.rules"

if ! command -v cargo >/dev/null 2>&1 && [[ -x "$HOME/.cargo/bin/cargo" ]]; then
    export PATH="$HOME/.cargo/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
    echo "Lỗi: Không tìm thấy cargo trong PATH. Hãy chạy: source \"\$HOME/.cargo/env\"" >&2
    exit 1
fi

echo "==> 1. Build bản release..."
(cd "$PROJECT_DIR" && cargo build --release)

echo "==> 2. Cài binary vào $BIN_DST..."
mkdir -p "$(dirname "$BIN_DST")"
install -m 755 "$BIN_SRC" "$BIN_DST"

echo "==> 3. Cài biểu tượng & shortcut ứng dụng GUI vào KDE Application Launcher..."
mkdir -p "$ICONS_DST/scalable/apps"
install -m 644 "$PROJECT_DIR/assets/icons/g304-kde.svg" "$ICONS_DST/scalable/apps/g304-kde.svg"
for size in 48 64 128 256 512; do
    if [[ -f "$PROJECT_DIR/assets/icons/g304-kde-${size}.png" ]]; then
        mkdir -p "$ICONS_DST/${size}x${size}/apps"
        install -m 644 "$PROJECT_DIR/assets/icons/g304-kde-${size}.png" "$ICONS_DST/${size}x${size}/apps/g304-kde.png"
    fi
done
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$ICONS_DST" >/dev/null 2>&1 || true
fi
mkdir -p "$(dirname "$DESKTOP_DST")"
sed "s|%h|$HOME|g" "$PROJECT_DIR/assets/g304-kde.desktop" > "$DESKTOP_DST"
if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 >/dev/null 2>&1 || true
fi

echo "==> 4. Cài udev rule vào $UDEV_DST (cần sudo để truy cập hidraw không cần root)..."
if [[ -f "$UDEV_LEGACY" ]]; then
    sudo rm -f "$UDEV_LEGACY"
fi
sudo cp "$PROJECT_DIR/assets/70-logitech-g304.rules" "$UDEV_DST"
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hidraw

echo "==> 5. Cài systemd --user service & XDG autostart chạy nền cùng KDE Plasma 6..."
mkdir -p "$(dirname "$SYSTEMD_DST")"
cp "$PROJECT_DIR/assets/g304-kde-daemon.service" "$SYSTEMD_DST"
mkdir -p "$HOME/.config/autostart"
sed "s|%h|$HOME|g" "$PROJECT_DIR/assets/g304-kde-daemon.desktop" > "$HOME/.config/autostart/g304-kde-daemon.desktop"
systemctl --user daemon-reload
systemctl --user enable g304-kde-daemon.service
systemctl --user restart g304-kde-daemon.service

echo ""
echo "✔ Hoàn tất! Bạn có thể:"
echo "  - Mở GUI từ menu KDE ('Logitech G304 Controller') hoặc chạy: g304-kde"
echo "  - Kiểm tra trạng thái chuột: g304-kde status"
echo "  - Xem log daemon nền: journalctl --user -u g304-kde-daemon -f"
echo "  (Nếu vẫn báo thiếu quyền hidraw, hãy rút và cắm lại đầu thu USB Lightspeed 1 lần.)"
