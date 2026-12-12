<p align="center">
  <img src="docs/axon_logo.png" alt="Axon Macrodeck Logo" width="160" />
</p>

# Axon Macrodeck (RP2040 Macropad)

A custom RP2040-based macropad combining MicroPython embedded firmware with a native Rust/Tauri v2 desktop host application. Rather than acting as a static USB keyboard, the device communicates bidirectionally over USB Serial (JSON) so keymaps can be remapped at runtime through a GUI backed by SQLite while the host streams live system telemetry (time, date, CPU usage, and RAM usage) to an onboard 128×64 OLED display.

## Architecture

```text
RP2040 (MicroPython)  ⇄  USB Serial JSON (115200 bps)  ⇄  Tauri / Rust Host  ⇄  SQLite
```

- `firmware/` — MicroPython firmware for the RP2040: 3×3 switch matrix scanning, interrupt-driven dual rotary encoder reading, SH1106 OLED rendering, and non-blocking JSON serial I/O.
- `src-tauri/` — Native Rust/Tauri v2 host backend: USB serial auto-reconnect, event debouncing, Win32 input execution (`keybd_event` / `VkKeyScanA`), system telemetry (`sysinfo` + `chrono`), embedded SQLite persistence (`rusqlite`), and system tray integration.
- `app/renderer/` — Single-file desktop GUI (`index.html`) for assigning button/encoder actions, viewing live serial connection status, and remotely resetting the RP2040.

## Hardware

| Component | Type / Interface | Pin Mapping (RP2040 GPIO) |
|---|---|---|
| OLED Display | SH1106 128×64, I2C0 (`1 MHz`, addr `0x3C`, `rotate=180`) | `SDA`: GPIO 0, `SCL`: GPIO 1 |
| Rotary Encoder 1 | Quadrature A/B + push switch (`PULL_UP`) | `A`: GPIO 2 (IRQ), `B`: GPIO 3, `SW`: GPIO 4 |
| Rotary Encoder 2 | Quadrature A/B + push switch (`PULL_UP`) | `A`: GPIO 5 (IRQ), `B`: GPIO 6, `SW`: GPIO 7 |
| 3×3 Switch Matrix | 9 buttons (active-low rows, `PULL_UP` cols) | `Rows`: GPIO 9, 10, 11 · `Cols`: GPIO 12, 13, 14 |

## Features

| Feature | Status | Notes |
|---|---|---|
| 3×3 Switch Matrix (9 buttons) | Done | Press/release detection sent as JSON over USB Serial |
| Dual Rotary Encoders (CW, CCW, Click) | Done | Pin A IRQ for rotation, main-loop polling for switch click |
| OLED Display (3 views: Boot, Standby, Active) | Partial | Standby clock/CPU/RAM and auto-standby work; boot animation requires `animation.bin` on board flash; host `action` feedback packet is not yet sent by the Rust backend |
| Dynamic Keymap Remapping (GUI + SQLite) | Done | Stored in `%APPDATA%\AxonMacrodeck\macrodeck.db` without recompiling firmware |
| Live PC Telemetry (Time, CPU%, RAM%) | Done | Streamed from Rust host to RP2040 OLED every 3 seconds |
| Remote Device Reset | Done | Triggered from GUI via `{"type":"reset"}` → `machine.reset()` |
| Layers / Multi-Profile Support | Planned | Sidebar tab exists in UI; not yet backed by SQLite schema |
| Native USB HID | Planned | Currently executes host actions via USB Serial + Win32 API |

## How to Run

### 1. Flash Firmware (RP2040)

1. Flash MicroPython onto the RP2040 board.
2. Using **Thonny** (or `ampy` / `mpremote`), upload `firmware/main.py` to the root of the board.
3. **Important — SH1106 Driver:** `firmware/sh1106.py` in this repository is a minimal stub version. Upload a full MicroPython `sh1106.py` driver (supporting `framebuf` and `rotate=180`) to the board via Thonny so `main.py` can render text, rectangles, and rotated output.
4. *(Optional)* Upload `animation.bin` (1056 bytes/frame) to the board root for the boot animation. If omitted, `main.py` safely skips the boot animation and enters Standby mode.

### 2. Run Desktop Host App (Windows)

Prerequisites: Rust toolchain (`rust-version = 1.77.2` or newer) and Tauri v2 CLI (`cargo install tauri-cli`).

```bash
cd src-tauri
cargo tauri dev
```

To verify compilation without launching the window:

```bash
cd src-tauri
cargo check
```

## Configured Parameters

The values below are configured constants in the firmware and host source code (not lab-bench measurements):

| Parameter | Configured Value | Source |
|---|---|---|
| USB Serial Baud Rate | `115200 bps` | `src-tauri/src/lib.rs` |
| I2C Bus Frequency (OLED) | `1 MHz` (`1,000,000 Hz`) | `firmware/main.py` |
| Matrix Row Settling Delay | `10 µs` | `firmware/main.py` |
| Firmware Main Loop Delay | `1 ms` | `firmware/main.py` |
| Host Button Debounce | `250 ms` | `src-tauri/src/lib.rs` |
| Host Encoder Debounce | `30 ms` | `src-tauri/src/lib.rs` |
| PC Telemetry Interval | `3 s` | `src-tauri/src/lib.rs` |
| OLED Active → Standby Timeout | `5000 ms` | `firmware/main.py` |
| OLED Action Redraw Throttle | `100 ms` | `firmware/main.py` |
| Boot Animation Frame Delay | `83 ms/frame` (`1056 bytes/frame`) | `firmware/main.py` |

## Limitations & Roadmap

- **Host-side debouncing only:** Switch and encoder debouncing are currently handled in the Rust host (`250 ms` / `30 ms`) rather than on the RP2040 firmware.
- **Windows-only action execution:** Keystroke and media key injection rely on Win32 `keybd_event` / `VkKeyScanA` (`src-tauri/src/lib.rs`).
- **Quadrature decoding on Pin A only:** Encoder rotation triggers IRQ on Pin A (`RISING | FALLING`) rather than a full 4-state transition table across both A and B pins, and calls `print()` inside the ISR.
- **No layer/profile switching yet:** Single active mapping table in SQLite; `Profil`, `Plugin`, and `Settings` sidebar tabs are placeholders.
- **Known host edge cases:** Serial auto-detection does not yet filter by RP2040 USB VID (`0x2E8A`); `type_text` uses `KEYEVENTF_UNICODE` with `keybd_event` (requires migration to `SendInput`); `open_app` paths containing spaces need quoting.

## Repository Structure

```text
.
├── .vscode/
│   └── settings.json         # MicroPython VS Code toolbar shortcuts
├── app/
│   └── renderer/
│       └── index.html        # Tauri desktop frontend UI
├── docs/
│   ├── .gitkeep
│   └── axon_logo.png         # Project logo
├── firmware/
│   ├── main.py               # RP2040 MicroPython firmware
│   └── sh1106.py             # Minimal SH1106 driver stub (replace with full driver on board)
├── src-tauri/
│   ├── capabilities/         # Tauri v2 window permissions
│   ├── icons/                # Application & tray icons
│   ├── src/
│   │   ├── lib.rs            # Serial manager, SQLite, Win32 actions, tray, IPC
│   │   └── main.rs           # Binary entry point
│   ├── Cargo.toml
│   └── tauri.conf.json
├── .gitignore
├── LICENSE
└── README.md
```

## License

This project is licensed under the MIT License — see [LICENSE](LICENSE) for details.
