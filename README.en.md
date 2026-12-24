<p align="center">
  <img src="assets/icons/g304-kde.svg" width="128" height="128" alt="Logitech G304 Controller Logo" />
</p>

<p align="center">
  <a href="README.md">🇻🇳 Tiếng Việt</a> &nbsp;|&nbsp; <a href="README.en.md"><b>🇺🇸 English</b></a>
</p>

<h1 align="center">Logitech G304 Controller for KDE Plasma 6 (<code>g304-kde</code>)</h1>

<p align="center">
  A pure <b>Rust</b> controller for DPI, physical DPI button, RGB LED, polling rate, and KWin sensitivity on <b>Logitech G304 / G305</b> mice under <b>Linux KDE Plasma 6 (Wayland / X11)</b>.<br />
  Ships with an automatic background daemon (<code>systemd --user</code> + XDG autostart) — closing the GUI window keeps everything working seamlessly.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.85%2B%20(edition%202024)-orange?logo=rust" />
  <img alt="KDE Plasma" src="https://img.shields.io/badge/KDE%20Plasma-6.x%20(Wayland)-1D99F3?logo=kde" />
  <img alt="Packaging" src="https://img.shields.io/badge/Packages-.rpm%20%7C%20.deb-blue" />
  <img alt="License" src="https://img.shields.io/badge/License-MIT-green" />
</p>

---

## Table of Contents

- [1. Key Features](#1-key-features)
- [2. Prerequisites & What to Install](#2-prerequisites--what-to-install)
- [3. Installation](#3-installation)
  - [Option 1: Install via `.rpm` or `.deb` package (Recommended)](#option-1-install-via-rpm-or-deb-package-recommended)
  - [Option 2: Automated install from source (`install.sh`)](#option-2-automated-install-from-source-installsh)
  - [Option 3: Manual installation](#option-3-manual-installation)
- [4. Building & Packaging](#4-building--packaging)
- [5. Usage (GUI, CLI & Background Service)](#5-usage-gui-cli--background-service)
- [6. Configuration (`config.toml`)](#6-configuration-configtoml)
- [7. Project Structure](#7-project-structure)
- [8. Troubleshooting](#8-troubleshooting)
- [9. Contributing & License](#9-contributing--license)

---

## 1. Key Features

- **100% Pure Rust**: Communicates directly with **Logitech G304 / G305** via **HID++ 2.0** without needing C `-dev` libraries (`libudev-dev`, `libdbus-dev`, `libhidapi-dev`).
- **Automatic background operation (closing the GUI never stops it)**:
  - `.rpm` and `.deb` packages automatically install, enable (`graphical-session.target.wants`), and start `g304-kde-daemon.service` along with an XDG autostart fallback (`/etc/xdg/autostart/g304-kde-daemon.desktop`).
  - Opening the GUI automatically connects to (or starts) the independent background daemon over Unix socket IPC (`$XDG_RUNTIME_DIR/g304-kde.sock`).
- **Physical DPI button capture (Button 6) via HID++ 2.0**: Uses Host Mode (`0x8100`) + `MOUSE_BUTTON_SPY` (`0x8110`) with `0x1B04` fallback, and cleanly restores default mouse behavior when the daemon stops.
- **Physical RGB LED sync (`0x8070` `COLOR_LED_EFFECTS`)**: Matches the LED color to the active preset or sets a custom RGB color across 4 modes (`static`, `flash`, `breathing`, `off`).
- **3 flexible sensitivity modes**:
  1. `combined`: Updates both HERO hardware DPI (`200–12000 DPI`, step `50`) and KWin `pointerAcceleration`.
  2. `hardware_dpi`: Updates hardware DPI only (`0x2201`).
  3. `kwin_only`: Updates KWin pointer speed (`-1.0` to `+1.0`) and `Flat` / `Adaptive` profile via D-Bus `org.kde.KWin`.
- **Native KDE Plasma 6 integration**: Native OSD (`org.kde.osdService`), polling rate control (`125 / 250 / 500 / 1000 Hz`), live AA battery monitoring (`0x1001` / `sysfs`), and a Breeze Dark GUI (`egui` / `eframe`).

---

## 2. Prerequisites & What to Install

### Supported Hardware
- **Mouse**: Logitech G304 / G305 (`046d:4074`).
- **Receiver**: Logitech Lightspeed USB Receiver (`046d:c53f`).

### A. Installing a prebuilt `.rpm` or `.deb` (End Users)
Most runtime requirements are already present on KDE Plasma 6 systems:
- **Linux with KDE Plasma 6** (Wayland recommended; X11 supported).
- **`systemd --user`**, **D-Bus session**, **`udev`** (`/dev/hidraw*`), **`kwriteconfig6`**.
- **Recommended Unicode font**: `google-noto-sans-fonts` (Fedora) or `fonts-noto-core` (Debian/Ubuntu/Parrot).

### B. Building from source or packaging `.rpm` / `.deb`

| Purpose | Required Packages / Tools | Notes |
| --- | --- | --- |
| **Rust toolchain** | `rustup` (`rustc` & `cargo` **≥ 1.85.0**) | Required because `Cargo.toml` uses `edition = "2024"` |
| **C linker** | `gcc`, `make` (or `build-essential` / `base-devel`) | No `libudev-dev`, `libdbus-dev`, or `libhidapi-dev` needed |
| **Source fetch** | `git`, `curl` | Internet required on the first build to download crates |
| **Build `.rpm` (Fedora)** | `rpm-build`, `systemd-rpm-macros` | Required for `./scripts/build-rpm.sh` |
| **Build `.deb` (Debian/Ubuntu/Parrot)** | `dpkg-dev` (provides `dpkg-deb`) | Required for `./scripts/build-deb.sh` |

### Quick dependency install commands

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

> **Verify Rust version:**
> ```bash
> rustc --version   # Must be >= 1.85.0
> cargo --version
> ```

---

## 3. Installation

### Option 1: Install via `.rpm` or `.deb` package (Recommended)

Download the latest package from **[GitHub Releases](https://github.com/iamIKY2/G304-KDE/releases)** (or **Actions → Artifacts**).

**Fedora KDE (`.rpm`):**
```bash
sudo dnf install ./g304-kde-0.1.0-1.*.x86_64.rpm
```
*(When reinstalling the same version: `sudo dnf reinstall ./g304-kde-0.1.0-1.*.x86_64.rpm`)*

**Debian / Ubuntu / Kubuntu / Parrot OS (`.deb`):**
```bash
sudo apt install ./g304-kde_0.1.0_amd64.deb
```
*(When reinstalling the same version: `sudo apt install --reinstall ./g304-kde_0.1.0_amd64.deb`)*

**What the package sets up automatically:**
- Installs `/usr/bin/g304-kde`, icons, and the **Logitech G304 Controller** launcher in KDE's application menu.
- Installs the rootless `/dev/hidraw*` udev rule (`70-logitech-g304.rules`) and reloads `udevadm`.
- Automatically enables and starts `g304-kde-daemon.service` (with an XDG autostart fallback) so closing the GUI keeps everything running in the background.

> **First-time note:** If `g304-kde status` reports `PermissionDenied` on `/dev/hidraw*`, **unplug and replug the USB Lightspeed receiver once**.

---

### Option 2: Automated install from source (`install.sh`)

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE
chmod +x scripts/install.sh
./scripts/install.sh
```

`scripts/install.sh` automates all 5 steps:
1. Builds `target/release/g304-kde`.
2. Installs the binary to `~/.local/bin/g304-kde`.
3. Installs icons to `~/.local/share/icons/hicolor/` and the launcher to `~/.local/share/applications/g304-kde.desktop`.
4. Installs `/etc/udev/rules.d/70-logitech-g304.rules` (requires `sudo`) and reloads `udevadm`.
5. Installs, enables, and starts `~/.config/systemd/user/g304-kde-daemon.service` plus `~/.config/autostart/g304-kde-daemon.desktop`.

> Make sure `~/.local/bin` is in your `$PATH`:
> ```bash
> echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc && source ~/.bashrc
> ```

---

### Option 3: Manual installation

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE

# 1. Build & install binary
cargo build --release --locked
install -Dm755 target/release/g304-kde ~/.local/bin/g304-kde

# 2. Install udev rule for rootless /dev/hidraw* access
sudo cp assets/70-logitech-g304.rules /etc/udev/rules.d/70-logitech-g304.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hidraw

# 3. Enable the background daemon
mkdir -p ~/.config/systemd/user ~/.config/autostart
cp assets/g304-kde-daemon.service ~/.config/systemd/user/
sed "s|%h|$HOME|g" assets/g304-kde-daemon.desktop > ~/.config/autostart/g304-kde-daemon.desktop
systemctl --user daemon-reload
systemctl --user enable --now g304-kde-daemon.service

# 4. Install KDE Application Launcher shortcut (optional)
mkdir -p ~/.local/share/applications
sed "s|%h|$HOME|g" assets/g304-kde.desktop > ~/.local/share/applications/g304-kde.desktop
kbuildsycoca6 2>/dev/null || true
```

---

## 4. Building & Packaging

```bash
git clone https://github.com/iamIKY2/G304-KDE.git
cd G304-KDE
```

### Build binary & run checks
```bash
# Run unit tests
cargo test --locked

# Run linter
cargo clippy --all-targets --locked

# Build optimized release binary (outputs target/release/g304-kde)
cargo build --release --locked
```

### Build an `.rpm` package (Fedora)
```bash
./scripts/build-rpm.sh
# Output: ./g304-kde-<version>-1.<dist>.<arch>.rpm
# Optional output directory: ./scripts/build-rpm.sh ./dist
```
*(Requires `rpm-build`; automatically locates `$HOME/.cargo/bin/cargo` even if `~/.cargo/env` is not sourced.)*

### Build a `.deb` package (Debian / Ubuntu / Parrot OS)
```bash
./scripts/build-deb.sh
# Output: ./g304-kde_<version>_<arch>.deb
# Optional output directory: ./scripts/build-deb.sh ./dist
```
*(Requires `dpkg-dev`; supports `FORCE_CARGO_BUILD=0` to reuse an already built `target/release/g304-kde`.)*

### Automated GitHub Actions builds
Pushing to `main`, pushing a `v*` tag, or manually dispatching a workflow automatically builds and publishes both packages:
- [.github/workflows/build-rpm.yml](.github/workflows/build-rpm.yml) runs tests, builds, and executes `./scripts/build-rpm.sh`.
- [.github/workflows/build-deb.yml](.github/workflows/build-deb.yml) runs tests, builds, and executes `./scripts/build-deb.sh`.

---

## 5. Usage (GUI, CLI & Background Service)

### Launch the GUI
Open **Logitech G304 Controller** from the KDE Application Launcher or run:
```bash
g304-kde
```
When the header shows the active background daemon indicator, you can configure your presets and close the window freely — the daemon keeps running in the background.

### CLI commands
```bash
g304-kde gui                              # Open GUI (default)
g304-kde status                           # Inspect mouse, battery, LED, IPC & KWin status
g304-kde next                             # Cycle to the next sensitivity preset
g304-kde set-dpi 1600                     # Set hardware DPI (200..=12000, step 50)
g304-kde set-kwin 0.15                    # Set KWin acceleration (-1.0..=1.0; add --adaptive for Adaptive)
g304-kde set-rate 1000                    # Set polling rate (125 / 250 / 500 / 1000 Hz)
g304-kde set-led "#3DAEE9" --mode static  # Set LED RGB color (static | flash | breathing | off)
g304-kde test-osd "G304 • 1600 DPI"       # Test KDE Plasma 6 OSD notification
g304-kde daemon                           # Run the background daemon directly
g304-kde stop-daemon                      # Stop a running background daemon
```

### Managing `systemd --user`
```bash
systemctl --user status g304-kde-daemon.service
journalctl --user -u g304-kde-daemon -f
systemctl --user restart g304-kde-daemon.service
```

### Uninstall
```bash
# Fedora (.rpm)
sudo dnf remove g304-kde

# Debian / Ubuntu / Parrot OS (.deb)
sudo apt remove g304-kde
```
*(Uninstalling cleanly stops the background daemon and restores the mouse's default DPI button behavior.)*

---

## 6. Configuration (`config.toml`)

On first run, a default config file is created at `~/.config/g304-kde/config.toml`:

```toml
mode = "combined"             # "combined" | "hardware_dpi" | "kwin_only"
active_preset = 1             # Zero-based active preset index
polling_rate = "hz1000"       # "hz125" | "hz250" | "hz500" | "hz1000"
led_mode = "static"           # "static" | "flash_on_switch" | "breathing" | "off"
sync_led_with_preset = true   # Match mouse LED color with active preset
show_kde_osd = true           # Show native KDE Plasma 6 OSD on switch
persist_kcminputrc = false    # Persist KWin settings to kcminputrc
capture_dpi_button = true     # Capture physical DPI button via HID++ 2.0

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

## 7. Project Structure

```text
.github/workflows/
├── build-deb.yml                # GitHub Actions CI for .deb packages
└── build-rpm.yml                # GitHub Actions CI for .rpm packages
assets/
├── icons/
│   ├── g304-kde.svg             # Scalable KDE Breeze Dark vector logo
│   ├── g304-kde-*.png           # PNG icons (48 / 64 / 128 / 256 / 512px)
│   └── g304-kde-64.rgba         # Embedded RGBA window icon
├── 70-logitech-g304.rules       # udev rule for rootless /dev/hidraw* access
├── g304-kde.desktop             # KDE Plasma 6 GUI launcher
├── g304-kde-daemon.desktop      # XDG autostart fallback for non-systemd sessions
└── g304-kde-daemon.service      # systemd --user service unit
scripts/
├── install.sh                   # Automated source build & install script
├── build-rpm.sh                 # Fedora .rpm packaging script
└── build-deb.sh                 # Debian / Ubuntu / Parrot OS .deb packaging script
src/
├── main.rs                      # CLI / GUI / Daemon / StopDaemon entry point
├── lib.rs                       # Library root module
├── config.rs                    # TOML config loading, saving & validation
├── daemon.rs                    # Background daemon, auto-spawn, DPI listener & battery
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

## 8. Troubleshooting

- **`PermissionDenied` when opening `/dev/hidraw*`:**
  - Reload udev rules:
    ```bash
    sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw
    ```
  - **Unplug and replug the USB Lightspeed receiver once**.
- **`cargo: command not found` when building locally:**
  - Load the Rust environment into your current shell:
    ```bash
    source "$HOME/.cargo/env"
    ```
  - All scripts under `scripts/` also automatically detect `$HOME/.cargo/bin/cargo`.
- **DPI button stops working or GUI cannot reach the daemon:**
  - Check status with `g304-kde status` and `systemctl --user status g304-kde-daemon.service`.
  - Ensure `capture_dpi_button = true` in `~/.config/g304-kde/config.toml`.
- **OSD does not appear on KDE Plasma 6:**
  - Run `g304-kde test-osd` inside an active KDE Plasma session with `plasmashell` and a working D-Bus session.

---

## 9. Contributing & License

Issues, feature requests, and Pull Requests are welcome! Before opening a PR, please run:

```bash
cargo test --locked
cargo clippy --all-targets --locked
```

Licensed under the **MIT License** — see [LICENSE](LICENSE).
