<p align="center">
  <img src="assets/icons/g304-kde.svg" width="128" height="128" alt="Logitech G304 Controller Logo" />
</p>

<p align="center">
  <a href="README.md"><b>🇻🇳 Tiếng Việt</b></a> &nbsp;|&nbsp; <a href="README.en.md">🇺🇸 English</a>
</p>

<h1 align="center">Logitech G304 Controller cho KDE Plasma 6 (<code>g304-kde</code>)</h1>

<p align="center">
  Ứng dụng thuần <b>Rust</b> điều khiển DPI, nút DPI vật lý, đèn LED RGB, Polling Rate và độ nhạy KWin cho chuột <b>Logitech G304 / G305</b> trên <b>Linux KDE Plasma 6 (Wayland / X11)</b>.<br />
  Tích hợp sẵn dịch vụ chạy ngầm (<code>systemd --user</code> + XDG autostart) — đóng cửa sổ ứng dụng vẫn sử dụng bình thường.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.85%2B%20(edition%202024)-orange?logo=rust" />
  <img alt="KDE Plasma" src="https://img.shields.io/badge/KDE%20Plasma-6.x%20(Wayland)-1D99F3?logo=kde" />
  <img alt="Packaging" src="https://img.shields.io/badge/Packages-.rpm%20%7C%20.deb-blue" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-green" />
</p>

---

## Mục lục

- [1. Tính năng chính](#1-tính-năng-chính)
- [2. Những gì cần cài (Yêu cầu hệ thống & công cụ)](#2-những-gì-cần-cài-yêu-cầu-hệ-thống--công-cụ)
- [3. Cách cài đặt](#3-cách-cài-đặt)
  - [Cách 1: Cài nhanh bằng file `.rpm` hoặc `.deb` (Khuyến nghị)](#cách-1-cài-nhanh-bằng-file-rpm-hoặc-deb-khuyến-nghị)
  - [Cách 2: Cài tự động từ mã nguồn bằng `install.sh`](#cách-2-cài-tự-động-từ-mã-nguồn-bằng-installsh)
  - [Cách 3: Cài đặt thủ công](#cách-3-cài-đặt-thủ-công)
- [4. Cách build & đóng gói dự án](#4-cách-build--đóng-gói-dự-án)
- [5. Cách sử dụng (GUI, CLI & dịch vụ nền)](#5-cách-sử-dụng-gui-cli--dịch-vụ-nền)
- [6. Cấu hình (`config.toml`)](#6-cấu-hình-configtoml)
- [7. Cấu trúc dự án](#7-cấu-trúc-dự-án)
- [8. Khắc phục sự cố (Troubleshooting)](#8-khắc-phục-sự-cố-troubleshooting)
- [9. Đóng góp & Giấy phép](#9-đóng-góp--giấy-phép)

---

## 1. Tính năng chính

- **Viết 100% bằng Rust**: Giao tiếp trực tiếp với chuột **Logitech G304 / G305** qua giao thức **HID++ 2.0**, không cần cài các thư viện C `-dev` như `libudev-dev`, `libdbus-dev`, `libhidapi-dev`.
- **Chạy ngầm tự động, đóng app vẫn hoạt động**:
  - Gói `.rpm` / `.deb` tự động cài và kích hoạt dịch vụ nền `g304-kde-daemon.service` (qua `graphical-session.target.wants`) kèm XDG autostart dự phòng (`/etc/xdg/autostart/g304-kde-daemon.desktop`).
  - Khi mở giao diện GUI, ứng dụng tự liên kết (hoặc tự khởi chạy) daemon nền qua Unix socket IPC (`$XDG_RUNTIME_DIR/g304-kde.sock`), nên bạn có thể tắt cửa sổ GUI bất cứ lúc nào mà nút DPI, đèn LED và KWin vẫn hoạt động liên tục.
- **Bắt nút DPI vật lý (Button 6) qua HID++ 2.0**: Dùng Host Mode (`0x8100`) + `MOUSE_BUTTON_SPY` (`0x8110`), dự phòng `0x1B04`, tự khôi phục trạng thái mặc định của chuột khi daemon dừng.
- **Đồng bộ đèn LED RGB (`0x8070` `COLOR_LED_EFFECTS`)**: Đổi màu theo từng mức DPI hoặc đặt màu thủ công, hỗ trợ 4 chế độ (`static`, `flash`, `breathing`, `off`).
- **3 chế độ điều chỉnh độ nhạy**:
  1. `combined`: Đổi đồng thời DPI phần cứng cảm biến HERO (`200–12000 DPI`, bước `50`) và tốc độ con trỏ KWin.
  2. `hardware_dpi`: Chỉ đổi DPI phần cứng (`0x2201`).
  3. `kwin_only`: Chỉ chỉnh `pointerAcceleration` (`-1.0` đến `+1.0`) và profile `Flat` / `Adaptive` qua D-Bus `org.kde.KWin`.
- **Tích hợp KDE Plasma 6**: Thông báo OSD nguyên bản (`org.kde.osdService`), đổi Polling Rate (`125 / 250 / 500 / 1000 Hz`), theo dõi pin AA thời gian thực (`0x1001` / `sysfs`), giao diện Breeze Dark (`egui` / `eframe`).

---

## 2. Những gì cần cài (Yêu cầu hệ thống & công cụ)

### Phần cứng hỗ trợ
- **Chuột**: Logitech G304 / G305 (`046d:4074`).
- **Đầu thu USB**: Logitech Lightspeed Receiver (`046d:c53f`).

### A. Nếu chỉ cài file `.rpm` / `.deb` sẵn có (Người dùng cuối)
Hầu hết các thành phần runtime đã có sẵn trên Linux KDE Plasma 6:
- **Linux KDE Plasma 6** (khuyến nghị Wayland; có hỗ trợ X11).
- **`systemd --user`**, **D-Bus session**, **`udev`** (`/dev/hidraw*`), **`kwriteconfig6`**.
- **Font tiếng Việt (khuyến nghị)**: `google-noto-sans-fonts` (Fedora) hoặc `fonts-noto-core` (Debian/Ubuntu/Parrot).

### B. Nếu build từ mã nguồn hoặc tự đóng gói `.rpm` / `.deb`

| Mục đích | Gói / Công cụ cần cài | Ghi chú |
| --- | --- | --- |
| **Biên dịch Rust** | `rustup` (`rustc` & `cargo` **≥ 1.85.0**) | Bắt buộc vì `Cargo.toml` dùng `edition = "2024"` |
| **Linker C cơ bản** | `gcc`, `make` (hoặc `build-essential` / `base-devel`) | Không cần `libudev-dev`, `libdbus-dev`, `libhidapi-dev` |
| **Tải mã nguồn** | `git`, `curl` | Cần Internet ở lần build đầu tiên để tải crate |
| **Đóng gói `.rpm` (Fedora)** | `rpm-build`, `systemd-rpm-macros` | Dùng cho `./scripts/build-rpm.sh` |
| **Đóng gói `.deb` (Debian/Ubuntu/Parrot)** | `dpkg-dev` (có sẵn `dpkg-deb`) | Dùng cho `./scripts/build-deb.sh` |

### Lệnh cài nhanh công cụ theo từng hệ điều hành

**Fedora KDE:**
```bash
sudo dnf install -y gcc make git curl google-noto-sans-fonts rpm-build systemd-rpm-macros
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

**Ubuntu / Kubuntu / Debian / Parrot OS:**
```bash
sudo apt update
sudo apt install -y build-essential git curl fonts-noto-core dpkg-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

**Arch Linux / Manjaro / EndeavourOS:**
```bash
sudo pacman -S --needed base-devel git curl noto-fonts rustup
rustup default stable
```

> **Kiểm tra phiên bản Rust sau khi cài:**
> ```bash
> rustc --version   # Yêu cầu >= 1.85.0
> cargo --version
> ```

---

## 3. Cách cài đặt

### Cách 1: Cài nhanh bằng file `.rpm` hoặc `.deb` (Khuyến nghị)

Tải gói mới nhất tại trang **[GitHub Releases](https://github.com/iamIKY2/G304-KDE/releases)** (hoặc tab **Actions → Artifacts**).

**Trên Fedora KDE (`.rpm`):**
```bash
sudo dnf install ./g304-kde-0.1.0-1.*.x86_64.rpm
```
*(Nếu cài đè lại cùng phiên bản, dùng: `sudo dnf reinstall ./g304-kde-0.1.0-1.*.x86_64.rpm`)*

**Trên Debian / Ubuntu / Kubuntu / Parrot OS (`.deb`):**
```bash
sudo apt install ./g304-kde_0.1.0_amd64.deb
```
*(Nếu cài đè lại cùng phiên bản, dùng: `sudo apt install --reinstall ./g304-kde_0.1.0_amd64.deb`)*

**Gói `.rpm` / `.deb` sẽ tự động làm toàn bộ mọi thứ:**
- Cài binary `/usr/bin/g304-kde`, biểu tượng và shortcut **Logitech G304 Controller** trong menu KDE.
- Cài quy tắc `udev` (`70-logitech-g304.rules`) để truy cập `/dev/hidraw*` không cần `sudo`.
- Bật sẵn dịch vụ nền `g304-kde-daemon.service` (tự khởi chạy khi đăng nhập) và khởi động ngay lập tức cho phiên hiện tại.
- Khi bạn mở app để chỉnh DPI/LED rồi đóng cửa sổ, **daemon vẫn chạy ngầm bình thường**.

> **Lưu ý lần đầu cài đặt:** Nếu chạy `g304-kde status` vẫn thấy báo `PermissionDenied` với `/dev/hidraw*`, hãy **rút và cắm lại đầu thu USB Lightspeed 1 lần** để quy tắc `udev` mới có hiệu lực.

---

### Cách 2: Cài tự động từ mã nguồn bằng `install.sh`

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE
chmod +x scripts/install.sh
./scripts/install.sh
```

Script `scripts/install.sh` tự động thực hiện 5 bước:
1. Build bản release (`target/release/g304-kde`).
2. Cài binary vào `~/.local/bin/g304-kde`.
3. Cài bộ icon vào `~/.local/share/icons/hicolor/` và shortcut vào `~/.local/share/applications/g304-kde.desktop`.
4. Cài udev rule vào `/etc/udev/rules.d/70-logitech-g304.rules` (cần `sudo`) và nạp lại `udevadm`.
5. Cài, kích hoạt và khởi chạy `systemd --user` service (`~/.config/systemd/user/g304-kde-daemon.service`) kèm XDG autostart (`~/.config/autostart/g304-kde-daemon.desktop`).

> Đảm bảo `~/.local/bin` nằm trong `$PATH` nếu muốn gõ trực tiếp `g304-kde` trong terminal:
> ```bash
> echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc && source ~/.bashrc
> ```

---

### Cách 3: Cài đặt thủ công

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE

# 1. Build và cài binary
cargo build --release --locked
install -Dm755 target/release/g304-kde ~/.local/bin/g304-kde

# 2. Cấp quyền /dev/hidraw* không cần sudo
sudo cp assets/70-logitech-g304.rules /etc/udev/rules.d/70-logitech-g304.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hidraw

# 3. Kích hoạt daemon chạy nền
mkdir -p ~/.config/systemd/user ~/.config/autostart
cp assets/g304-kde-daemon.service ~/.config/systemd/user/
sed "s|%h|$HOME|g" assets/g304-kde-daemon.desktop > ~/.config/autostart/g304-kde-daemon.desktop
systemctl --user daemon-reload
systemctl --user enable --now g304-kde-daemon.service

# 4. Cài shortcut GUI vào menu KDE (tuỳ chọn)
mkdir -p ~/.local/share/applications
sed "s|%h|$HOME|g" assets/g304-kde.desktop > ~/.local/share/applications/g304-kde.desktop
kbuildsycoca6 2>/dev/null || true
```

---

## 4. Cách build & đóng gói dự án

Sau khi clone repo và cài đủ công cụ ở [Mục 2](#2-những-gì-cần-cài-yêu-cầu-hệ-thống--công-cụ):

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE
```

### Build binary & chạy kiểm thử
```bash
# Chạy unit tests
cargo test --locked

# Kiểm tra lint
cargo clippy --all-targets --locked

# Build bản release tối ưu (tạo ra target/release/g304-kde)
cargo build --release --locked
```

### Tự đóng gói file `.rpm` (trên Fedora)
```bash
./scripts/build-rpm.sh
# Kết quả: ./g304-kde-<version>-1.<dist>.<arch>.rpm
# Có thể truyền thư mục xuất riêng: ./scripts/build-rpm.sh ./dist
```
*(Cần gói `rpm-build`; script tự động nhận `$HOME/.cargo/bin/cargo` ngay cả khi chưa `source ~/.cargo/env`.)*

### Tự đóng gói file `.deb` (trên Debian / Ubuntu / Parrot OS)
```bash
./scripts/build-deb.sh
# Kết quả: ./g304-kde_<version>_<arch>.deb
# Có thể truyền thư mục xuất riêng: ./scripts/build-deb.sh ./dist
```
*(Cần gói `dpkg-dev`; hỗ trợ `FORCE_CARGO_BUILD=0` nếu đã build sẵn `target/release/g304-kde`.)*

### Build tự động bằng GitHub Actions
Mỗi khi push lên nhánh `main`, tạo tag `v*`, hoặc bấm **Run workflow** trên GitHub:
- [.github/workflows/build-rpm.yml](.github/workflows/build-rpm.yml) tự chạy test, build và gọi `./scripts/build-rpm.sh` để xuất `.rpm` lên Artifacts & Releases.
- [.github/workflows/build-deb.yml](.github/workflows/build-deb.yml) tự chạy test, build và gọi `./scripts/build-deb.sh` để xuất `.deb` lên Artifacts & Releases.

---

## 5. Cách sử dụng (GUI, CLI & dịch vụ nền)

### Mở giao diện đồ hoạ
Tìm **Logitech G304 Controller** trong KDE Application Launcher hoặc chạy:
```bash
g304-kde
```
Khi thanh tiêu đề hiển thị **Daemon nền đang chạy (tắt app vẫn hoạt động)**, bạn có thể chỉnh cấu hình xong và đóng cửa sổ hoàn toàn.

### Các lệnh CLI
```bash
g304-kde gui                           # Mở giao diện GUI (mặc định)
g304-kde status                        # Xem trạng thái chuột, pin, LED, IPC và KWin
g304-kde next                          # Chuyển sang mức độ nhạy kế tiếp
g304-kde set-dpi 1600                  # Đặt DPI phần cứng (200..=12000, bước 50)
g304-kde set-kwin 0.15                 # Đặt độ nhạy KWin (-1.0..=1.0, thêm --adaptive nếu muốn)
g304-kde set-rate 1000                 # Đặt Polling Rate (125 / 250 / 500 / 1000 Hz)
g304-kde set-led "#3DAEE9" --mode static  # Đổi màu LED (static | flash | breathing | off)
g304-kde test-osd "G304 • 1600 DPI"    # Kiểm tra thông báo OSD của KDE Plasma 6
g304-kde daemon                        # Chạy daemon nền trực tiếp
g304-kde stop-daemon                   # Dừng daemon nền đang chạy
```

### Quản lý dịch vụ nền `systemd --user`
```bash
systemctl --user status g304-kde-daemon.service    # Kiểm tra trạng thái chạy ngầm
journalctl --user -u g304-kde-daemon -f            # Xem log thời gian thực
systemctl --user restart g304-kde-daemon.service   # Khởi động lại sau khi sửa config thủ công
```

### Gỡ cài đặt
```bash
# Nếu cài bằng .rpm (Fedora)
sudo dnf remove g304-kde

# Nếu cài bằng .deb (Debian / Ubuntu / Parrot OS)
sudo apt remove g304-kde
```
*(Trình gỡ cài đặt sẽ tự dừng daemon nền và khôi phục nút DPI mặc định của chuột.)*

---

## 6. Cấu hình (`config.toml`)

Ở lần chạy đầu tiên, ứng dụng tự tạo file cấu hình tại `~/.config/g304-kde/config.toml`:

```toml
mode = "combined"             # "combined" | "hardware_dpi" | "kwin_only"
active_preset = 1             # Chỉ số preset đang chọn (tính từ 0)
polling_rate = "hz1000"       # 125 / 250 / 500 / 1000 Hz ("hz125".."hz1000")
led_mode = "static"           # "static" | "flash_on_switch" | "breathing" | "off"
sync_led_with_preset = true   # Đồng bộ màu đèn LED theo preset
show_kde_osd = true           # Hiện popup OSD KDE Plasma 6 khi đổi mức
persist_kcminputrc = false    # Ghi bền vững cài đặt KWin vào kcminputrc
capture_dpi_button = true     # Bắt nút DPI vật lý qua HID++ 2.0

[[presets]]
name = "Chính xác (Sniper)"
color = [245, 208, 66]
hardware_dpi = 400
kwin_accel = -0.35
accel_profile = "flat"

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

## 7. Cấu trúc dự án

```text
.github/workflows/
├── build-deb.yml                # CI đóng gói & phát hành .deb
└── build-rpm.yml                # CI đóng gói & phát hành .rpm
assets/
├── icons/
│   ├── g304-kde.svg             # Logo vector KDE Breeze Dark
│   ├── g304-kde-*.png           # Icon PNG (48 / 64 / 128 / 256 / 512px)
│   └── g304-kde-64.rgba         # Icon RGBA nhúng trong cửa sổ GUI
├── 70-logitech-g304.rules       # Quy tắc udev cấp quyền /dev/hidraw*
├── g304-kde.desktop             # Launcher ứng dụng GUI trên KDE
├── g304-kde-daemon.desktop      # XDG Autostart dự phòng cho phiên không dùng systemd
└── g304-kde-daemon.service      # Dịch vụ nền systemd --user
scripts/
├── install.sh                   # Build & cài đặt tự động từ mã nguồn
├── build-rpm.sh                 # Đóng gói .rpm cho Fedora
└── build-deb.sh                 # Đóng gói .deb cho Debian / Ubuntu / Parrot OS
src/
├── main.rs                      # Điểm vào CLI / GUI / Daemon / StopDaemon
├── lib.rs                       # Module gốc
├── config.rs                    # Đọc, ghi & kiểm tra config.toml
├── daemon.rs                    # Engine nền, tự khởi chạy daemon, bắt nút DPI & pin
├── ipc.rs                       # Giao thức Unix socket IPC ($XDG_RUNTIME_DIR/g304-kde.sock)
├── gui/mod.rs                   # Giao diện GUI egui (Breeze Dark, font tiếng Việt)
├── hidpp/
│   ├── protocol.rs              # Đóng gói & giải mã khung HID++ 2.0
│   ├── features.rs              # DPI (0x2201), Polling (0x8060), Pin (0x1001/sysfs), LED (0x8070), CID (0x1B04)
│   └── mod.rs                   # Dò /dev/hidraw* & quản lý kết nối HID++ 2.0
└── kde/
    ├── kwin.rs                  # Điều khiển KWin qua D-Bus & lưu kcminputrc
    ├── osd.rs                   # Hiển thị KDE Plasma 6 OSD (org.kde.osdService)
    └── mod.rs                   # Điều phối KWin + OSD theo preset
```

---

## 8. Khắc phục sự cố (Troubleshooting)

- **Báo `PermissionDenied` khi mở `/dev/hidraw*`:**
  - Chạy lại:
    ```bash
    sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
    ```
  - **Rút và cắm lại đầu thu USB Lightspeed 1 lần** (rất cần ở lần đầu sau khi cài udev rule).
- **Báo `cargo: command not found` khi tự build:**
  - Nạp môi trường Rust vào shell hiện tại:
    ```bash
    source "$HOME/.cargo/env"
    ```
  - Các script trong `scripts/` cũng đã tự động tìm `$HOME/.cargo/bin/cargo`.
- **Nút DPI không phản hồi sau khi đóng GUI:**
  - Kiểm tra daemon có đang chạy không:
    ```bash
    g304-kde status
    systemctl --user status g304-kde-daemon.service
    ```
  - Đảm bảo `capture_dpi_button = true` trong `~/.config/g304-kde/config.toml`.
- **OSD không hiển thị trên KDE Plasma 6:**
  - Thử `g304-kde test-osd` và kiểm tra chắc chắn đang ở trong phiên KDE Plasma có `plasmashell` + D-Bus session.

---

## 9. Đóng góp & Giấy phép

Mọi báo lỗi (**Issues**) và đóng góp (**Pull Requests**) đều được hoan nghênh. Trước khi gửi PR, vui lòng chạy:

```bash
cargo test --locked
cargo clippy --all-targets --locked
```

Dự án được phát hành theo giấy phép **MIT** — xem chi tiết tại [LICENSE](LICENSE).
