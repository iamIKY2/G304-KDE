<p align="center">
  <img src="assets/icons/g304-kde.svg" width="128" height="128" alt="Logitech G304 Controller Logo" />
</p>

<p align="center">
  <a href="README.md"><b>🇻🇳 Tiếng Việt</b></a> &nbsp;|&nbsp; <a href="README.en.md">🇺🇸 English</a>
</p>

<h1 align="center">Logitech G304 Controller cho KDE Plasma 6 (<code>g304-kde</code>)</h1>

<p align="center">
  Ứng dụng thuần <b>Rust</b> điều khiển DPI, nút DPI vật lý, đèn LED, Polling Rate và độ nhạy KWin cho chuột <b>Logitech G304 / G305</b> trên <b>Linux KDE Plasma 6 (Wayland)</b>.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.85%2B%20(edition%202024)-orange?logo=rust" />
  <img alt="KDE Plasma" src="https://img.shields.io/badge/KDE%20Plasma-6.3.6%20(Wayland)-1D99F3?logo=kde" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-green" />
</p>

---

## Mục lục

- [1. Giới thiệu & Tính năng chính](#1-giới-thiệu--tính-năng-chính)
- [2. Phần cứng & Phần mềm yêu cầu](#2-phần-cứng--phần-mềm-yêu-cầu)
- [3. Cài đặt & Cấu hình bắt buộc](#3-cài-đặt--cấu-hình-bắt-buộc)
- [4. Cấu hình chi tiết (`config.toml`)](#4-cấu-hình-chi-tiết-configtoml)
- [5. Cách sử dụng (GUI & CLI)](#5-cách-sử-dụng-gui--cli)
- [6. Cấu trúc dự án](#6-cấu-trúc-dự-án)
- [7. Khắc phục sự cố (Troubleshooting)](#7-khắc-phục-sự-cố-troubleshooting)
- [8. Hướng dẫn đưa dự án lên GitHub (Open Source)](#8-hướng-dẫn-đưa-dự-án-lên-github-open-source)
- [9. Đóng góp & Giấy phép](#9-đóng-góp--giấy-phép)

---

## 1. Giới thiệu & Tính năng chính

`g304-kde` được viết 100% bằng **Rust**, giao tiếp trực tiếp với chuột **Logitech G304 / G305** qua giao thức **HID++ 2.0** mà không cần cài thêm thư viện `-dev` C phức tạp (`libudev-dev`, `libdbus-dev`, `libhidapi-dev`).

* **Bắt nút DPI vật lý (Button 6) qua HID++ 2.0**:
  * Sử dụng Host Mode (`0x8100`) + `MOUSE_BUTTON_SPY` (`0x8110`), kèm hỗ trợ `0x1B04` divert.
  * Tự động khôi phục hành vi mặc định của chuột khi daemon thoát.
* **Liên kết chung qua Unix IPC (`$XDG_RUNTIME_DIR/g304-kde.sock`)**:
  * Đồng bộ tức thì giữa **Daemon nền ↔ GUI ↔ CLI ↔ đèn LED chuột ↔ KWin ↔ KDE OSD** mà không gây xung đột truy cập `/dev/hidraw*`.
* **Đồng bộ màu đèn LED vật lý (`0x8070` `COLOR_LED_EFFECTS`)**:
  * Tự động đổi màu RGB theo từng mức DPI hoặc đặt màu thủ công từ GUI/CLI.
  * 4 chế độ đèn: `static` (luôn sáng), `flash` (sáng nhanh khi đổi mức, tiết kiệm pin AA), `breathing` (nhịp thở), `off` (tắt đèn).
* **3 chế độ điều chỉnh độ nhạy linh hoạt**:
  1. `combined`: Đổi đồng thời DPI phần cứng cảm biến HERO (`200–12000 DPI`, bước `50`) **và** `pointerAcceleration` của KWin.
  2. `hardware_dpi`: Chỉ đổi DPI phần cứng qua HID++ `0x2201`.
  3. `kwin_only`: Chỉ điều chỉnh tốc độ con trỏ KWin (`-1.0` đến `+1.0`) và profile `Flat` / `Adaptive` qua D-Bus `org.kde.KWin`.
* **Thông báo KDE Plasma 6 OSD nguyên bản**: Hiển thị popup góc màn hình qua `org.kde.plasmashell` (`/org/kde/osdService`, `showText`).
* **Giao diện GUI (`egui` / `eframe` — phong cách Breeze Dark)**: Quản lý tối đa nhiều mức preset, đổi Polling Rate (`125 / 250 / 500 / 1000 Hz` qua `0x8060`), theo dõi pin AA theo thời gian thực (`0x1001`, dự phòng Linux `sysfs` `hidpp_battery_*`).
* **Chạy nền tự động**: Tích hợp `systemd --user` service khởi chạy cùng phiên đăng nhập KDE Plasma 6.

---

## 2. Phần cứng & Phần mềm yêu cầu

### Phần cứng hỗ trợ
* **Chuột**: Logitech G304 / G305 (WPID `046d:4074`).
* **Đầu thu**: Logitech Lightspeed USB Receiver (`046d:c53f`).

### Khi build từ mã nguồn
* **Rust toolchain (`rustc` & `cargo`)**: phiên bản **≥ 1.85.0** (vì `Cargo.toml` dùng `edition = "2024"`).
* **Trình biên dịch C cơ bản**: `gcc` / `build-essential` (dùng làm linker cho Rust).
* **Không cần** gói `-dev` hệ thống như `libudev-dev`, `libdbus-dev`, `libhidapi-dev`.
* Kết nối Internet ở lần `cargo build --release` đầu tiên để tải các crate trong `Cargo.toml`.

### Môi trường chạy (Runtime)
* **Linux chạy KDE Plasma 6** (kiểm thử tốt trên Plasma **6.3.6 Wayland**).
* **`kwriteconfig6`**: lưu cấu hình chuột vào `kcminputrc` (thường đã có sẵn trên KDE Plasma 6).
* **D-Bus session**, **`systemd --user`**, **`udev` / `udevadm`**, **`/dev/hidraw*`**.
* **Thư viện đồ hoạ Wayland/X11 & OpenGL** để chạy GUI `eframe` (`glow`, `wayland`, `x11`).

### Tuỳ chọn (khuyến nghị)
* **Font tiếng Việt**: `NotoSans-Regular.ttf` (dự phòng tự động sang `DejaVuSans.ttf` hoặc `LiberationSans-Regular.ttf`).
* **`kbuildsycoca6`**: cập nhật lại menu ứng dụng KDE sau khi cài file `.desktop`.
* **`gtk-update-icon-cache`**: cập nhật cache icon.
* **`git`**: nếu tải mã nguồn qua Git.

### Lệnh cài đặt phụ thuộc nhanh

**Ubuntu / Kubuntu / Debian:**
```bash
sudo apt update
sudo apt install -y build-essential curl git fonts-noto-core
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

**Arch Linux / Manjaro / EndeavourOS:**
```bash
sudo pacman -S --needed base-devel curl git noto-fonts rustup
rustup default stable
```

**Fedora KDE Spin:**
```bash
sudo dnf install -y gcc make curl git google-noto-sans-fonts rustup
rustup-init
```

---

## 3. Cài đặt & Cấu hình bắt buộc

### Cách 1: Cài đặt nhanh bằng gói `.deb` (Parrot OS / Debian / Ubuntu) hoặc `.rpm` (Fedora)

Tải gói mới nhất từ **GitHub Releases** (hoặc **Actions → Artifacts** được build tự động bởi [build-deb.yml](.github/workflows/build-deb.yml) & [build-rpm.yml](.github/workflows/build-rpm.yml)):

**Parrot OS / Debian / Ubuntu (`.deb`):**
```bash
sudo apt install ./g304-kde_<version>_amd64.deb
```

**Fedora KDE (`.rpm`):**
```bash
sudo dnf install ./g304-kde-<version>-1.*.x86_64.rpm
```
*(Gói `.deb` và `.rpm` tự động bật và khởi chạy daemon chạy nền `g304-kde-daemon.service` cùng XDG autostart — khi bạn đóng cửa sổ GUI, nút DPI vật lý, đèn LED và KWin vẫn tiếp tục hoạt động ngầm. Có thể tự đóng gói cục bộ bằng `./scripts/build-deb.sh` hoặc `./scripts/build-rpm.sh`.)*

### Cách 2: Cài đặt tự động bằng script từ mã nguồn

```bash
git clone https://github.com/<ten-cua-ban>/Mouse-G304.git
cd Mouse-G304
chmod +x scripts/install.sh
./scripts/install.sh
```

Script `scripts/install.sh` sẽ tự động thực hiện đủ 5 bước:
1. Build bản release (`target/release/g304-kde`).
2. Cài binary vào `~/.local/bin/g304-kde`.
3. Cài bộ icon (`assets/icons/`) vào `~/.local/share/icons/hicolor/` và launcher `~/.local/share/applications/g304-kde.desktop`.
4. Cài udev rule vào `/etc/udev/rules.d/70-logitech-g304.rules` (cần `sudo`) và reload `udevadm`.
5. Cài và kích hoạt `systemd --user` service tại `~/.config/systemd/user/g304-kde-daemon.service`.

> **Quan trọng:** Đảm bảo `~/.local/bin` nằm trong `$PATH` để gọi trực tiếp lệnh `g304-kde` từ terminal. Sau lần đầu cài udev rule, nếu vẫn báo `PermissionDenied` khi truy cập `/dev/hidraw*`, hãy **rút và cắm lại đầu thu USB Lightspeed 1 lần**.

### Cách 3: Cấu hình thủ công (nếu không dùng `install.sh`)

1. **Build dự án:**
   ```bash
   cargo build --release
   install -Dm755 target/release/g304-kde ~/.local/bin/g304-kde
   ```

2. **Cấp quyền truy cập `/dev/hidraw*` không cần `sudo` (bắt buộc):**
   ```bash
   sudo cp assets/70-logitech-g304.rules /etc/udev/rules.d/70-logitech-g304.rules
   sudo udevadm control --reload-rules
   sudo udevadm trigger --subsystem-match=hidraw
   ```
   Nội dung rule sử dụng `MODE="0660", TAG+="uaccess"` cho cả node `0003:046D:4074.*` lẫn receiver `046d:c53f`.

3. **Kích hoạt daemon chạy nền cùng KDE Plasma 6:**
   ```bash
   mkdir -p ~/.config/systemd/user
   cp assets/g304-kde-daemon.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   systemctl --user enable --now g304-kde-daemon.service
   ```

4. **Thêm shortcut GUI vào KDE Application Launcher (tuỳ chọn):**
   ```bash
   mkdir -p ~/.local/share/applications
   sed "s|%h|$HOME|g" assets/g304-kde.desktop > ~/.local/share/applications/g304-kde.desktop
   kbuildsycoca6 2>/dev/null || true
   ```

---

## 4. Cấu hình chi tiết (`config.toml`)

Ở lần chạy đầu tiên, ứng dụng tự động tạo file cấu hình tại:

```text
~/.config/g304-kde/config.toml
```

Cấu hình mặc định:

```toml
mode = "combined"             # "combined" | "hardware_dpi" | "kwin_only"
active_preset = 1             # Chỉ số preset đang chọn (tính từ 0)
polling_rate = "hz1000"       # Tần số phản hồi USB (125 / 250 / 500 / 1000 Hz)
led_mode = "static"           # "static" | "flash_on_switch" | "breathing" | "off"
sync_led_with_preset = true   # Đồng bộ màu đèn LED theo preset đang chọn
show_kde_osd = true           # Hiện popup OSD của KDE Plasma 6 khi đổi mức
persist_kcminputrc = false    # Ghi bền vững cài đặt KWin vào kcminputrc
capture_dpi_button = true     # Bắt nút DPI vật lý trên chuột qua HID++ 2.0

[[presets]]
name = "Chính xác (Sniper)"
color = [245, 208, 66]        # RGB [R, G, B]
hardware_dpi = 400            # 200..=12000 (bước 50)
kwin_accel = -0.35            # -1.0..=1.0
accel_profile = "flat"        # "flat" | "adaptive"

[[presets]]
name = "Làm việc"
color = [235, 240, 248]
hardware_dpi = 800
kwin_accel = 0.0
accel_profile = "flat"

[[presets]]
name = "Gaming"
color = [245, 140, 48]
hardware_dpi = 1600
kwin_accel = 0.15
accel_profile = "flat"

[[presets]]
name = "Siêu nhanh"
color = [218, 92, 232]
hardware_dpi = 3200
kwin_accel = 0.4
accel_profile = "adaptive"
```

---

## 5. Cách sử dụng (GUI & CLI)

```bash
# Mở giao diện GUI (mặc định; tự liên kết với daemon nền nếu đang chạy)
g304-kde
# hoặc:
g304-kde gui

# Chạy daemon nền (lắng nghe nút DPI, đồng bộ LED, KWin, OSD & mở IPC)
g304-kde daemon

# Dừng daemon nền (nếu đang chạy)
g304-kde stop-daemon

# Kiểm tra trạng thái chuột, mức pin, đèn LED, IPC và thiết bị KWin
g304-kde status

# Đặt DPI phần cứng trực tiếp (200..=12000, bước 50)
g304-kde set-dpi 1600

# Đặt độ nhạy KWin (-1.0..=1.0), thêm --adaptive nếu muốn bật gia tốc Adaptive
g304-kde set-kwin 0.15
g304-kde set-kwin 0.20 --adaptive

# Đặt Polling Rate (125, 250, 500, 1000 Hz)
g304-kde set-rate 1000

# Đặt màu đèn LED RGB trên chuột (static | flash | breathing | off)
g304-kde set-led "#3DAEE9" --mode static

# Chuyển sang mức độ nhạy kế tiếp
g304-kde next

# Thử hiển thị thông báo OSD của KDE Plasma 6
g304-kde test-osd "G304 • 1600 DPI | KWin +0.00"
```

### Theo dõi dịch vụ nền
```bash
# Xem trạng thái daemon
systemctl --user status g304-kde-daemon.service

# Xem log theo thời gian thực
journalctl --user -u g304-kde-daemon -f

# Khởi động lại daemon sau khi chỉnh config thủ công
systemctl --user restart g304-kde-daemon.service
```

---

## 6. Cấu trúc dự án

```text
assets/
├── icons/
│   ├── g304-kde.svg             # Logo vector KDE Breeze Dark (scalable)
│   ├── g304-kde-*.png           # Icon PNG (48/64/128/256/512px)
│   └── g304-kde-64.rgba         # Icon RGBA nhúng trong GUI
├── 70-logitech-g304.rules       # udev rule cấp quyền /dev/hidraw*
├── g304-kde.desktop             # Launcher KDE Plasma 6
├── g304-kde-daemon.desktop      # XDG Autostart dự phòng cho phiên không dùng systemd
└── g304-kde-daemon.service      # Dịch vụ systemd --user
scripts/
├── install.sh                   # Script build & cài đặt tự động
├── build-deb.sh                 # Script đóng gói .deb cho Debian/Ubuntu/Parrot OS
└── build-rpm.sh                 # Script đóng gói .rpm cho Fedora
src/
├── main.rs                      # Điểm vào CLI / GUI / Daemon
├── lib.rs                       # Module root của thư viện
├── config.rs                    # Đọc/ghi & kiểm tra cấu hình TOML
├── daemon.rs                    # Engine nền bắt nút DPI, tự kết nối lại & pin
├── ipc.rs                       # Giao thức Unix socket IPC ($XDG_RUNTIME_DIR/g304-kde.sock)
├── gui/mod.rs                   # Giao diện GUI egui (Breeze Dark, font tiếng Việt)
├── hidpp/
│   ├── protocol.rs              # Đóng gói & giải mã khung tin HID++ 2.0
│   ├── features.rs              # DPI (0x2201), Polling (0x8060), Battery (0x1001/sysfs), LED (0x8070), CIDs (0x1B04)
│   └── mod.rs                   # Dò tìm /dev/hidraw* & quản lý phiên HID++ 2.0
└── kde/
    ├── kwin.rs                  # Điều khiển KWin qua D-Bus & lưu kcminputrc
    ├── osd.rs                   # Gọi KDE Plasma 6 OSD (org.kde.osdService)
    └── mod.rs                   # Điều phối KWin + OSD theo preset
```

---

## 7. Khắc phục sự cố (Troubleshooting)

* **Báo `PermissionDenied` khi mở `/dev/hidraw*`:**
  * Kiểm tra rule đã có tại `/etc/udev/rules.d/70-logitech-g304.rules`.
  * Chạy lại `sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw`.
  * Rút và cắm lại đầu thu USB Lightspeed 1 lần.
* **Nút DPI không phản hồi hoặc GUI báo chưa kết nối daemon:**
  * Kiểm tra `systemctl --user status g304-kde-daemon.service` và log qua `journalctl --user -u g304-kde-daemon -f`.
  * Đảm bảo `capture_dpi_button = true` trong `~/.config/g304-kde/config.toml`.
* **Chạy `g304-kde` không tìm thấy lệnh:**
  * Thêm `~/.local/bin` vào biến môi trường `PATH` trong `~/.bashrc` hoặc `~/.profile`:
    ```bash
    export PATH="$HOME/.local/bin:$PATH"
    ```
* **OSD không hiện trên KDE Plasma 6:**
  * Thử `g304-kde test-osd`. Đảm bảo đang chạy trong phiên đồ hoạ KDE Plasma (có `plasmashell` và D-Bus session).

---

## 8. Hướng dẫn đưa dự án lên GitHub (Open Source)

### Bước 1: Chuẩn bị các file chuẩn mã nguồn mở
Trước khi khởi tạo Git, nên bổ sung hai file sau ở thư mục gốc của dự án:

1. **`.gitignore`** (tránh đẩy thư mục build nặng `target/` lên GitHub):
   ```gitignore
   /target
   *.log
   .DS_Store
   ```

2. **`LICENSE`** (khớp với `license = "MIT"` trong `Cargo.toml`):
   Sao chép nội dung giấy phép **MIT License** vào file `LICENSE` với năm và tên tác giả của bạn (ví dụ: `2026 iamiky`).

### Bước 2: Khởi tạo Git và tạo commit đầu tiên
```bash
cd /home/iamiky/Documents/Mouse-G304
git init -b main
git status                  # Kiểm tra chắc chắn không có target/ hay thông tin cá nhân nhạy cảm
git add .
git commit -m "feat: initial open-source release of g304-kde"
```

### Bước 3: Tạo repository trống trên GitHub và đẩy code lên
1. Đăng nhập GitHub → nhấn **New repository**.
2. Đặt tên (ví dụ: `g304-kde` hoặc `Mouse-G304`), chọn **Public**.
3. **Không** tích chọn *Add a README*, *.gitignore*, hay *License* (vì dự án cục bộ đã có).
4. Sao chép URL HTTPS hoặc SSH và chạy:
   ```bash
   git remote add origin https://github.com/<ten-cua-ban>/<ten-repo>.git
   git push -u origin main
   ```

### Bước 4: Hoàn thiện trang dự án trên GitHub
* **About / Topics**: Thêm mô tả ngắn và các tag như `rust`, `logitech-g304`, `g305`, `hidpp`, `kde-plasma-6`, `wayland`, `linux`.
* **Screenshot / Demo**: Chụp ảnh giao diện GUI (`g304-kde`) hoặc OSD, lưu vào `assets/screenshots/` và nhúng vào phần đầu `README.md`.
* **Phát hành Release (tuỳ chọn)**:
  ```bash
  git tag -a v0.1.0 -m "Initial release v0.1.0"
  git push origin v0.1.0
  ```
  Sau đó vào tab **Releases → Draft a new release** trên GitHub để ghi chú thay đổi và đính kèm file binary `target/release/g304-kde` (nếu muốn người dùng tải về dùng ngay không cần tự build).

---

## 9. Đóng góp & Giấy phép

Mọi đóng góp (báo lỗi qua **Issues**, đề xuất tính năng, gửi **Pull Request**) đều được hoan nghênh! Trước khi mở PR, vui lòng chạy kiểm tra:

```bash
cargo test
cargo clippy
```

Dự án được phát hành theo giấy phép **MIT** — xem chi tiết trong `Cargo.toml` (và file `LICENSE` khi xuất bản).
