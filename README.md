<p align="center">
  <img src="docs/axon_logo.png" alt="Logo Axon Macropad" width="160" />
</p>

# Axon Macropad (RP2040)

Macropad kustom berbasis RP2040 yang menggabungkan firmware MicroPython dengan aplikasi host desktop native berbasis Rust/Tauri v2. Terinspirasi dari konsep Stream Deck, dengan tambahan display OLED dan remapping keymap saat runtime. Berbeda dari macropad HID konvensional, perangkat ini berkomunikasi dua arah melalui USB Serial (JSON) sehingga keymap dapat diubah saat runtime lewat GUI yang tersimpan di SQLite, sekaligus memungkinkan host mengirim telemetri sistem secara langsung (jam, tanggal, utilisasi CPU, dan RAM) ke layar OLED 128×64.

## Arsitektur

```text
RP2040 (MicroPython)  ⇄  USB Serial JSON (115200 bps)  ⇄  Host Rust/Tauri
                                                            ├─ SQLite (keymap)
                                                            └─ Win32 API (injeksi input)
```

- `firmware/` — Firmware MicroPython untuk RP2040: pemindaian switch matrix 3×3, pembacaan dua rotary encoder berbasis interrupt (`IRQ`), rendering OLED SH1106, serta komunikasi USB Serial JSON secara non-blocking.
- `src-tauri/` — Backend host native Rust/Tauri v2: manajemen USB Serial dengan auto-reconnect di background thread, debouncing event, eksekusi aksi Windows via Win32 API (`keybd_event` / `VkKeyScanA`), telemetri sistem (`sysinfo` + `chrono`), penyimpanan keymap di SQLite embedded (`rusqlite`), dan integrasi system tray.
- `app/renderer/` — Antarmuka GUI desktop satu file (`index.html`) untuk mengatur mapping tombol dan rotary encoder, memantau status koneksi serial, serta me-reset RP2040 dari jarak jauh.

## Perangkat Keras

| Komponen | Tipe / Antarmuka | Pin Mapping (RP2040 GPIO) |
|---|---|---|
| Layar OLED | SH1106 128×64, I2C0 (`1 MHz`, addr `0x3C`, `rotate=180`) | `SDA`: GPIO 0, `SCL`: GPIO 1 |
| Rotary Encoder 1 | Quadrature A/B + push switch (`PULL_UP`) | `A`: GPIO 2 (IRQ), `B`: GPIO 3, `SW`: GPIO 4 |
| Rotary Encoder 2 | Quadrature A/B + push switch (`PULL_UP`) | `A`: GPIO 5 (IRQ), `B`: GPIO 6, `SW`: GPIO 7 |
| Switch Matrix 3×3 | 9 tombol (row active-low, col `PULL_UP`) | `Rows`: GPIO 9, 10, 11 · `Cols`: GPIO 12, 13, 14 |

## Tangkapan Layar

![Alat](docs/device.jpg)  
*Prototipe macropad: 9 tombol mekanikal, 2 rotary encoder, dan OLED 128×64.*

![GUI](docs/gui.png)  
*Aplikasi host: status koneksi serial dan remapping tombol/encoder saat runtime.*

![Demo](docs/demo.gif)  
*Demo: penekanan tombol dan putaran encoder dieksekusi langsung oleh aplikasi host.*

## Fitur

| Fitur | Status | Catatan |
|---|---|---|
| Switch Matrix 3×3 (9 tombol) | Selesai | Deteksi press/release dikirim sebagai JSON melalui USB Serial |
| Dual Rotary Encoder (CW, CCW, Click) | Selesai | IRQ pada pin A untuk putaran, polling di main loop untuk klik switch |
| Layar OLED (3 tampilan: Boot, Standby, Active) | Sebagian | Animasi boot (`animation.bin`, 58 frame), layar Standby (jam/CPU/RAM), dan auto-standby berjalan; paket feedback `action` dari host belum dikirim oleh backend Rust |
| Remapping Keymap Dinamis (GUI + SQLite) | Selesai | Tersimpan di `%APPDATA%\AxonMacropad\macropad.db` tanpa perlu compile ulang firmware |
| Telemetri PC Langsung (Jam, CPU%, RAM%) | Selesai | Dikirim dari host Rust ke OLED RP2040 setiap 3 detik |
| Remote Reset Perangkat | Selesai | Dipicu dari GUI lewat `{"type":"reset"}` → `machine.reset()` |
| Layer / Multi-Profil | Rencana | Tab sidebar sudah ada di UI, belum didukung skema SQLite |
| Auto-switch keymap per aplikasi | Rencana | Deteksi foreground window di host; butuh tabel profiles di SQLite |
| USB HID Native | Rencana | Saat ini eksekusi aksi host dilakukan melalui USB Serial + Win32 API |

## Cara Menjalankan

### 1. Flash Firmware (RP2040)

Prasyarat: MicroPython sudah ter-flash di board RP2040, serta `mpremote` (atau Thonny) terpasang di PC.

Instal `mpremote`:

```bash
pip install mpremote
```

Salin seluruh file firmware (`main.py`, `sh1106.py`, dan `animation.bin`) ke root board RP2040:

```bash
mpremote fs cp firmware/main.py firmware/sh1106.py firmware/animation.bin :
```

*(Opsional)* `animation.bin` (58 frame, 61.248 byte) boleh tidak di-upload — jika tidak ditemukan, `main.py` otomatis melewati animasi boot dan langsung masuk ke layar Standby.

### 2. Menjalankan Aplikasi Host Desktop

Prasyarat: **Windows**, toolchain Rust (`rust-version = 1.77.2` atau lebih baru), dan Tauri v2 CLI (`cargo install tauri-cli`).

Jalankan dalam mode development:

```bash
cd src-tauri
cargo tauri dev
```

Untuk memverifikasi kompilasi tanpa membuka jendela aplikasi:

```bash
cd src-tauri
cargo check
```

## Parameter Konfigurasi

Nilai di bawah ini adalah konstanta yang dikonfigurasi langsung pada kode firmware dan host (bukan hasil pengukuran alat ukur/benchmark):

| Parameter | Nilai Konfigurasi | Sumber |
|---|---|---|
| Baud Rate USB Serial | `115200 bps` | `src-tauri/src/lib.rs` |
| Frekuensi Bus I2C (OLED) | `1 MHz` (`1,000,000 Hz`) | `firmware/main.py` |
| Settling Delay per Baris Matrix | `10 µs` | `firmware/main.py` |
| Delay Main Loop Firmware | `1 ms` | `firmware/main.py` |
| Debouncing Tombol di Host | `250 ms` | `src-tauri/src/lib.rs` |
| Debouncing Encoder di Host | `30 ms` | `src-tauri/src/lib.rs` |
| Interval Telemetri PC | `3 s` | `src-tauri/src/lib.rs` |
| Timeout OLED Active → Standby | `5000 ms` | `firmware/main.py` |
| Throttle Redraw OLED (`action`) | `100 ms` | `firmware/main.py` |
| Frame Delay Animasi Boot | `83 ms/frame` (`1056 bytes/frame`) | `firmware/main.py` |

## Batasan & Rencana

- **Debouncing hanya di sisi host:** Debouncing tombol dan rotary encoder saat ini ditangani di host Rust (`250 ms` / `30 ms`), belum di sisi firmware RP2040.
- **Khusus Windows:** Injeksi input keyboard dan media key bergantung pada Win32 API `keybd_event` / `VkKeyScanA` (`src-tauri/src/lib.rs`).
- **Decoding quadrature hanya pada pin A & `print()` di ISR:** Putaran encoder hanya memicu IRQ pada pin A (`RISING | FALLING`), bukan tabel transisi 4-state pada pin A dan B, serta memanggil `print()` langsung di dalam ISR.
- **Deteksi aplikasi aktif (rencana):** auto-switch keymap berdasarkan aplikasi foreground menggunakan `GetForegroundWindow` + nama proses di host, dengan tabel `profiles` pada SQLite; saat ini hanya ada satu tabel mapping aktif.
- **Multi-layer penuh (rencana):** tab Layout saat ini adalah satu-satunya layer aktif; perpindahan layer dan profil belum diimplementasikan, baik di UI maupun di skema SQLite (tab `Profil`, `Plugin`, dan `Settings` di sidebar masih berupa placeholder).
- **Edge-case di host Rust:** Auto-detect port serial belum memfilter USB VID RP2040 (`0x2E8A`); aksi `type_text` masih menggunakan `KEYEVENTF_UNICODE` pada `keybd_event` (perlu migrasi ke `SendInput`); path berspasi pada `open_app` perlu penanganan tanda kutip.

## Struktur Repo

```text
.
├── .vscode/
│   └── settings.json         # Konfigurasi toolbar MicroPython untuk VS Code
├── app/
│   └── renderer/
│       └── index.html        # Antarmuka frontend desktop Tauri
├── docs/
│   ├── axon_logo.png         # Logo proyek
│   ├── demo.gif              # Demo eksekusi tombol & rotary encoder
│   ├── device.jpg            # Foto prototipe hardware
│   └── gui.png               # Tangkapan layar aplikasi host
├── firmware/
│   ├── animation.bin         # Animasi boot (58 frame × 1056 byte)
│   ├── main.py               # Firmware MicroPython RP2040
│   └── sh1106.py             # Driver OLED SH1106 MicroPython (MIT)
├── src-tauri/
│   ├── capabilities/         # Izin window Tauri v2
│   ├── icons/                # Ikon aplikasi & system tray
│   ├── src/
│   │   ├── lib.rs            # Serial manager, SQLite, aksi Win32, system tray, IPC
│   │   └── main.rs           # Entry point binary
│   ├── Cargo.toml
│   └── tauri.conf.json
├── .gitignore
├── LICENSE
└── README.md
```

## Lisensi

Proyek ini dirilis di bawah lisensi MIT — lihat file [LICENSE](LICENSE) untuk detailnya.
