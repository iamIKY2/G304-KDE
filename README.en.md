<p align="center">
  <img src="assets/icons/g304-kde.svg" width="128" height="128" alt="Logitech G304 Controller Logo" />
</p>

<p align="center">
  <a href="README.md">🇻🇳 Tiếng Việt</a> &nbsp;|&nbsp; <a href="README.en.md"><b>🇺🇸 English</b></a>
</p>

<h1 align="center">Logitech G304 Controller for KDE Plasma 6 (<code>g304-kde</code>)</h1>

<p align="center">
  A pure <b>Rust</b> application to control DPI, physical DPI button, RGB LED, polling rate, and KWin pointer sensitivity for the <b>Logitech G304 / G305</b> mouse on <b>Linux KDE Plasma 6 (Wayland)</b>.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.85%2B%20(edition%202024)-orange?logo=rust" />
  <img alt="KDE Plasma" src="https://img.shields.io/badge/KDE%20Plasma-6.3.6%20(Wayland)-1D99F3?logo=kde" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-green" />
</p>

---

## Table of Contents

- [1. Overview & Key Features](#1-overview--key-features)
- [2. Supported Hardware & Requirements](#2-supported-hardware--requirements)
- [3. Installation & Required Configuration](#3-installation--required-configuration)
- [4. Configuration Reference (`config.toml`)](#4-configuration-reference-configtoml)
- [5. Usage (GUI & CLI)](#5-usage-gui--cli)
- [6. Project Structure](#6-project-structure)
- [7. Troubleshooting](#7-troubleshooting)
- [8. Contributing & License](#8-contributing--license)

---

## 1. Overview & Key Features

`g304-kde` is written 100% in **Rust** and communicates directly with the **Logitech G304 / G305** using the **HID++ 2.0** protocol — with no C `-dev` system packages required (`libudev-dev`, `libdbus-dev`, or `libhidapi-dev`).

* **Physical DPI button capture (Button 6) via HID++ 2.0**:
  * Uses Host Mode (`0x8100`) + `MOUSE_BUTTON_SPY` (`0x8110`), with fallback support for `0x1B04` divert.
  * Automatically restores default mouse behavior when the daemon exits.
* **Shared Unix IPC socket (`$XDG_RUNTIME_DIR/g304-kde.sock`)**:
  * Keeps **Background Daemon ↔ GUI ↔ CLI ↔ Mouse LED ↔ KWin ↔ KDE OSD** in sync instantaneously without `/dev/hidraw*` conflicts.
* **Physical RGB LED synchronization (`0x8070` `COLOR_LED_EFFECTS`)**:
  * Automatically matches the LED color to the active DPI preset or sets a custom RGB hex color from GUI/CLI.
  * Supports 4 modes: `static`, `flash` (brief flash on switch to save AA battery), `breathing`, and `off`.
* **3 flexible sensitivity modes**:
  1. `combined`: Updates both HERO sensor hardware DPI (`200–12000 DPI`, step `50`) **and** KWin `pointerAcceleration`.
  2. `hardware_dpi`: Changes hardware DPI only via HID++ `0x2201`.
  3. `kwin_only`: Adjusts KWin pointer speed (`-1.0` to `+1.0`) and `Flat` / `Adaptive` profile via D-Bus `org.kde.KWin`.
* **Native KDE Plasma 6 OSD notifications**: Displays an on-screen popup via `org.kde.plasmashell` (`/org/kde/osdService`, `showText`).
* **Full GUI (`egui` / `eframe` — Breeze Dark theme)**: Manage presets, change Polling Rate (`125 / 250 / 500 / 1000 Hz` via `0x8060`), and monitor AA battery level in real time (`0x1001` with Linux `sysfs` `hidpp_battery_*` fallback).
* **Automatic background startup**: Ships with a `systemd --user` service integrated with KDE Plasma 6.

---

## 2. Supported Hardware & Requirements

### Hardware
* **Mouse**: Logitech G304 / G305 (WPID `046d:4074`).
* **Receiver**: Logitech Lightspeed USB Receiver (`046d:c53f`).

### Build requirements
* **Rust toolchain (`rustc` & `cargo`)**: **≥ 1.85.0** (`Cargo.toml` uses `edition = "2024"`).
* **Basic C compiler/linker**: `gcc` / `build-essential`.
* **No C `-dev` libraries required** (`libudev-dev`, `libdbus-dev`, `libhidapi-dev`).
* Internet connection on the first `cargo build --release` to fetch crates.

### Runtime requirements
* **Linux with KDE Plasma 6** (tested on Plasma **6.3.6 Wayland**).
* **`kwriteconfig6`**: persists mouse settings to `kcminputrc` (usually pre-installed on KDE Plasma 6).
* **D-Bus session**, **`systemd --user`**, **`udev` / `udevadm`**, **`/dev/hidraw*`**.
* **Wayland/X11 & OpenGL runtime libraries** for the `eframe` GUI (`glow`, `wayland`, `x11`).

### Optional (recommended)
* **Unicode font**: `NotoSans-Regular.ttf` (automatically falls back to `DejaVuSans.ttf` or `LiberationSans-Regular.ttf`).
* **`kbuildsycoca6`**: refreshes KDE Application Launcher after installing the `.desktop` file.
* **`gtk-update-icon-cache`**: refreshes icon cache.
* **`git`**: to clone the repository.

### Quick dependency installation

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

## 3. Installation & Required Configuration

### Option 1: Install from `.deb` (Debian / Ubuntu / Parrot OS) or `.rpm` (Fedora)

Download the latest package from **GitHub Releases** (or **Actions → Artifacts** built by [build-deb.yml](.github/workflows/build-deb.yml) & [build-rpm.yml](.github/workflows/build-rpm.yml)):

**Debian / Ubuntu / Parrot OS (`.deb`):**
```bash
sudo apt install ./g304-kde_<version>_amd64.deb
```

**Fedora KDE (`.rpm`):**
```bash
sudo dnf install ./g304-kde-<version>-1.*.x86_64.rpm
```
*(Both `.deb` and `.rpm` packages automatically enable and start `g304-kde-daemon.service` with an XDG autostart fallback — closing the GUI window keeps the physical DPI button, LED sync, and KWin sensitivity active in the background. You can also build packages locally with `./scripts/build-deb.sh` or `./scripts/build-rpm.sh`.)*

### Option 2: Automated install script from source (Recommended)

```bash
git clone https://github.com/<your-username>/Mouse-G304.git
cd Mouse-G304
chmod +x scripts/install.sh
./scripts/install.sh
```

`scripts/install.sh` performs 5 steps:
1. Builds the release binary (`target/release/g304-kde`) if not already present.
2. Installs the binary to `~/.local/bin/g304-kde`.
3. Installs icons (`assets/icons/`) to `~/.local/share/icons/hicolor/` and the launcher to `~/.local/share/applications/g304-kde.desktop`.
4. Installs the udev rule to `/etc/udev/rules.d/70-logitech-g304.rules` (requires `sudo`) and reloads `udevadm`.
5. Installs and enables the `systemd --user` unit at `~/.config/systemd/user/g304-kde-daemon.service`.

> **Note:** Make sure `~/.local/bin` is in your `$PATH`. After installing the udev rule for the first time, if `/dev/hidraw*` still returns `PermissionDenied`, **unplug and replug the USB Lightspeed receiver once**.

### Option 3: Manual setup

1. **Build & install binary:**
   ```bash
   cargo build --release
   install -Dm755 target/release/g304-kde ~/.local/bin/g304-kde
   ```

2. **Configure udev rule for rootless `/dev/hidraw*` access (required):**
   ```bash
   sudo cp assets/70-logitech-g304.rules /etc/udev/rules.d/70-logitech-g304.rules
   sudo udevadm control --reload-rules
   sudo udevadm trigger --subsystem-match=hidraw
   ```

3. **Enable the background daemon:**
   ```bash
   mkdir -p ~/.config/systemd/user
   cp assets/g304-kde-daemon.service ~/.config/systemd/user/
   systemctl --user daemon-reload
   systemctl --user enable --now g304-kde-daemon.service
   ```

4. **Install the KDE Application Launcher shortcut (optional):**
   ```bash
   mkdir -p ~/.local/share/applications
   sed "s|%h|$HOME|g" assets/g304-kde.desktop > ~/.local/share/applications/g304-kde.desktop
   kbuildsycoca6 2>/dev/null || true
   ```

---

## 4. Configuration Reference (`config.toml`)

On first run, a default config file is created at:

```text
~/.config/g304-kde/config.toml
```

Default configuration:

```toml
mode = "combined"             # "combined" | "hardware_dpi" | "kwin_only"
active_preset = 1             # Zero-based index of the active preset
polling_rate = "hz1000"       # USB report rate (125 / 250 / 500 / 1000 Hz)
led_mode = "static"           # "static" | "flash_on_switch" | "breathing" | "off"
sync_led_with_preset = true   # Sync mouse LED color with the active preset
show_kde_osd = true           # Show native KDE Plasma 6 OSD on switch
persist_kcminputrc = false    # Persist KWin settings to kcminputrc
capture_dpi_button = true     # Capture physical DPI button via HID++ 2.0

[[presets]]
name = "Chính xác (Sniper)"
color = [245, 208, 66]        # RGB [R, G, B]
hardware_dpi = 400            # 200..=12000 (step 50)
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

## 5. Usage (GUI & CLI)

```bash
# Open the GUI (default; automatically connects to the running daemon)
g304-kde
# or:
g304-kde gui

# Run the background daemon (DPI button listener, LED/KWin/OSD sync & IPC server)
g304-kde daemon

# Stop the background daemon (if running)
g304-kde stop-daemon

# Check mouse status, battery, LED, IPC, and KWin input device
g304-kde status

# Set hardware DPI directly (200..=12000, step 50)
g304-kde set-dpi 1600

# Set KWin pointer acceleration (-1.0..=1.0); pass --adaptive for Adaptive profile
g304-kde set-kwin 0.15
g304-kde set-kwin 0.20 --adaptive

# Set polling rate (125, 250, 500, 1000 Hz)
g304-kde set-rate 1000

# Set mouse RGB LED color (static | flash | breathing | off)
g304-kde set-led "#3DAEE9" --mode static

# Cycle to the next sensitivity preset
g304-kde next

# Test the native KDE Plasma 6 OSD popup
g304-kde test-osd "G304 • 1600 DPI | KWin +0.00"
```

### Managing the background service
```bash
# Check daemon status
systemctl --user status g304-kde-daemon.service

# Follow live logs
journalctl --user -u g304-kde-daemon -f

# Restart daemon after manually editing config.toml
systemctl --user restart g304-kde-daemon.service
```

---

## 6. Project Structure

```text
.github/
└── workflows/
    ├── build-deb.yml            # GitHub Actions workflow to build & release .deb
    └── build-rpm.yml            # GitHub Actions workflow to build & release .rpm
assets/
├── icons/
│   ├── g304-kde.svg             # Scalable KDE Breeze Dark vector logo
│   ├── g304-kde-*.png           # PNG icons (48/64/128/256/512px)
│   └── g304-kde-64.rgba         # Embedded RGBA window icon for GUI
├── 70-logitech-g304.rules       # udev rule for /dev/hidraw* access
├── g304-kde.desktop             # KDE Plasma 6 desktop launcher
├── g304-kde-daemon.desktop      # XDG autostart fallback for non-systemd sessions
└── g304-kde-daemon.service      # systemd --user service unit
scripts/
├── install.sh                   # Automated build & install script
├── build-deb.sh                 # Debian/Ubuntu/Parrot OS .deb packaging script
└── build-rpm.sh                 # Fedora .rpm packaging script
src/
├── main.rs                      # CLI / GUI / Daemon entry point
├── lib.rs                       # Library root module
├── config.rs                    # TOML config loading, saving & validation
├── daemon.rs                    # Background daemon, DPI listener, reconnect & battery
├── ipc.rs                       # Unix socket IPC ($XDG_RUNTIME_DIR/g304-kde.sock)
├── gui/mod.rs                   # egui GUI (Breeze Dark theme)
├── hidpp/
│   ├── protocol.rs              # HID++ 2.0 frame packing & decoding
│   ├── features.rs              # DPI (0x2201), Polling (0x8060), Battery (0x1001/sysfs), LED (0x8070), CIDs (0x1B04)
│   └── mod.rs                   # /dev/hidraw* discovery & HID++ 2.0 session
└── kde/
    ├── kwin.rs                  # KWin D-Bus controller & kcminputrc persistence
    ├── osd.rs                   # KDE Plasma 6 OSD (org.kde.osdService)
    └── mod.rs                   # KWin + OSD preset coordinator
```

---

## 7. Troubleshooting

* **`PermissionDenied` when opening `/dev/hidraw*`:**
  * Verify `70-logitech-g304.rules` is installed in `/etc/udev/rules.d/` (or `/lib/udev/rules.d/` for `.deb`).
  * Run `sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw`.
  * Unplug and replug the USB Lightspeed receiver once.
* **DPI button does not respond or GUI cannot reach the daemon:**
  * Check `systemctl --user status g304-kde-daemon.service` and `journalctl --user -u g304-kde-daemon -f`.
  * Make sure `capture_dpi_button = true` in `~/.config/g304-kde/config.toml`.
* **`g304-kde: command not found`:**
  * Add `~/.local/bin` to your `PATH` in `~/.bashrc` or `~/.profile`:
    ```bash
    export PATH="$HOME/.local/bin:$PATH"
    ```
* **OSD popup does not appear:**
  * Test with `g304-kde test-osd`. Make sure you are running inside an active KDE Plasma session with `plasmashell` and D-Bus.

---

## 8. Contributing & License

Contributions (Issues, feature requests, and Pull Requests) are welcome! Before opening a PR, please run:

```bash
cargo test
cargo clippy
```

This project is licensed under the **MIT License** — see [LICENSE](LICENSE).
