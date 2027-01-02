<div align="center">

# PC Monitor

**System monitor, fan & RGB control and game optimizer for Windows 10/11, all in one lightweight app.**

[![Latest release](https://img.shields.io/github/v/release/BarisNisanci7/pc_monitor?label=download&color=2ea043)](https://github.com/BarisNisanci7/pc_monitor/releases/latest)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078d4)
![Tauri v2](https://img.shields.io/badge/Tauri-v2-24c8db)
![Languages](https://img.shields.io/badge/UI-English%20%7C%20T%C3%BCrk%C3%A7e-8957e5)

English · [Türkçe](README.tr.md)

![Overview](docs/screenshots/overview.jpg)

</div>

PC Monitor replaces the stack of vendor tools most PCs end up with (a sensor viewer, a fan utility, an RGB app, a game booster) with one small app. It is built with Tauri v2 (Rust) and React. The work that needs administrator rights (sensors, fans, FPS, RGB) runs in a small helper process, so the app itself starts as a normal user.

## Features

### Monitoring
- **Overview** — one sentence that says whether anything is wrong, live CPU, GPU, RAM and VRAM gauges, CPU, GPU and RAM load over the last 90 seconds to 24 hours, per-core load, fans, the running game with its FPS and the busiest processes.
- **Sensors** — every sensor LibreHardwareMonitor reads, with its lowest and highest value.
- **CPU power limits (read-only)** — AMD Ryzen PPT / TDC / EDC / thermal limits; Intel PL1 / PL2 from MSR, MMIO and the laptop EC, with the reason the CPU is being held back right now.
- **Telemetry** — a live dashboard you can rearrange, drag to a second monitor and run full screen; throttle history, continuous CSV logging and a "save the last 5 minutes" button.
- **Load history** — CPU, GPU and RAM load, temperatures and power of the last 30 days as graphs, with the games you played; click a moment to see which programs used the most. On by default, can be turned off, and never leaves your PC.
- **Excel export** — the load history, the running programs and the play history as `.xlsx` files.
- **Hardware** — CPU topology (P/E cores, dual CCD / V-Cache), GPUs, monitors by their own name, drive health, BIOS and driver versions. A section with a warning is marked in the list.
- **System health (read-only)** — memory speed (is EXPO / XMP on), Resizable BAR, the PCIe link of the graphics card and SSDs, Secure Boot, TPM; a notification when Windows records a hardware error (WHEA).
- **Battery (laptops)** — charge, wear, capacity, cycle count, live charge/discharge power and time left. Switches power plan and refresh rate when you plug in or unplug.

### Cooling
- **Fan control** — presets (Silent, Balanced, Performance, Maximum), or a manual speed or temperature curve per fan. A curve can follow the hotter of CPU and GPU, and a separate preset can run during games.
- **Night fan limit** — presets and curves stay under a speed you choose between the hours you choose; the cooling guard still goes over it.
- **Cooling guard** — warns when a fan or pump stops, runs every fan at 100% at a critical temperature, and can shut the PC down if it does not cool down (off by default).
- **Turbo cooling** — every fan at full speed for two minutes, then back to where it was.
- **Fan tools** — find out which fan a header drives, name it, and measure the speed it starts at and its top speed (never on a pump or a laptop fan; ends by itself when something gets warm).
- **Cooling health** — compares CPU and GPU temperatures at the same power draw over weeks and tells you when they have risen, which can mean dust or worn thermal paste.

### Lighting and monitors
- Gigabyte / AORUS RGB Fusion 2, MSI Mystic Light, Uniwill and Clevo laptop keyboards.
- Static, breathing, rainbow and **temperature** mode (your own colour stops, smooth transitions), with adjustable effect speed.
- Lights off on lock, when idle or on a schedule.
- **Monitor brightness** — a slider for each monitor that supports DDC/CI. Monitors that do not are left out; some have to have DDC/CI switched on in their own menu.
- Screen colour modes: reading, warm and night.

### Gaming
- **Library** — scans Steam, Epic, GOG and Xbox; add any other exe by hand. Each game can have its own fan preset and lighting.
- **Game mode** — when a game starts: power plan, process priority, core affinity and muted Windows notifications, all restored when it closes.
- **In-game overlay (OSD)** — FPS, 1% low, frame time, temperatures and more, on the monitor and corner you choose.
- **Play history** — play time, average FPS, 1% low, peak temperatures and CPU throttling of every session, FPS, load and temperatures minute by minute, what held the FPS back, and a comparison with earlier ones of the same game.
- **Benchmark** — recording with FPS / 1% low statistics and comparison (JSON / CSV).
- **Mod profiles** — instant switching (junction / hardlink), config backups and mod log analysis.
- Keyboard macros, key remapping and a Windows-key lock while gaming.
- Notification when the CPU throttles during a game.

### Network
- Download and upload **per app**, live connections with domain names.
- Per-app upload limit and one-click "cut internet" for an app (Windows QoS / filtering; both are temporary and undone on exit).
- Adapter speeds, ping, the running game's server and its ping, Wi-Fi signal / band / channel.
- Notification when a program goes online for the first time.

### Everyday
- **Quick profiles** — Silent, Balanced and Performance change the fan preset, power plan, lighting and monitor brightness with one click. While a game runs its own settings are used; otherwise the last change counts, be it a profile, a change by hand or the charger.
- **Tray menu and global shortcuts** — quick profile, turbo cooling and lights off; monitor brightness is in the tray menu too. The shortcuts are empty until you set them in Settings.
- Starts with Windows and gives temperature alerts from the tray. There its interface leaves memory; the app itself (about 40 MB) and the sensor helper stay.
- **Updates** — a notification when a new release is out; download, verify and install it with one click.
- **Settings backup** — fan curves, lighting, macros and rules in one file, restored part by part.
- Tells you when another program (Gigabyte Control Center, iCUE, Armoury Crate…) can control the same lights or fans.
- English and Turkish interface, switched at the top left of every page.

## Screenshots

| | |
|---|---|
| ![Sensors and fans](docs/screenshots/sensors.jpg) | ![Telemetry](docs/screenshots/telemetry.jpg) |
| **Sensors & Fans** | **Telemetry** |
| ![Load history](docs/screenshots/recordings.jpg) | ![Processes](docs/screenshots/processes.jpg) |
| **Load history** | **Processes** |
| ![Games](docs/screenshots/games.jpg) | ![Play History](docs/screenshots/history.jpg) |
| **Games** | **Play History** |
| ![In-Game Overlay](docs/screenshots/overlay.jpg) | ![Lighting](docs/screenshots/lighting.jpg) |
| **In-Game Overlay** | **Lighting** |
| ![Network](docs/screenshots/network.jpg) | ![Hardware](docs/screenshots/hardware.jpg) |
| **Network** | **Hardware** |

<sub>Version 0.7.0, shown with sample data.</sub>

## Install

Download `PC Monitor_x.y.z_x64-setup.exe` from [Releases](https://github.com/BarisNisanci7/pc_monitor/releases) and run it. No administrator rights are needed; it installs to your user folder.

- **WebView2** ships with Windows 11; the installer downloads it if it is missing.
- **.NET Framework 4.8** (sensor bridge: temperatures, fans, FPS, RGB) ships with Windows 10 1903 and later; the installer warns if it is missing.
- **PawnIO** driver (CPU core temperatures, motherboard fans): if it is not installed, the installer offers to fetch the official release from [namazso/PawnIO.Setup](https://github.com/namazso/PawnIO.Setup), checks its SHA-256 and installs it (asks for UAC). PawnIO is not bundled with PC Monitor; you can also get it from [pawnio.eu](https://pawnio.eu).

The installer is not code-signed, so SmartScreen may warn: **More info → Run anyway**.

### Supported hardware

| Area | Supported |
|---|---|
| Sensors | Anything LibreHardwareMonitor 0.9.6 reads (Intel, AMD, NVIDIA, motherboards via SuperIO) |
| Laptop fans & EC | Uniwill / Tongfang (Monster, XMG, TUXEDO…), Clevo (Monster Abra, XMG, Sager, System76…) |
| RGB | Gigabyte RGB Fusion 2 (USB), MSI Mystic Light (USB), Uniwill and Clevo keyboards |
| GPU telemetry | NVIDIA (NVML), AMD / Intel (Windows performance counters) |

> **Note:** Laptop EC fan *control* is experimental and must be turned on separately in Settings. It writes straight to the embedded controller and is not supported by the manufacturer; a wrong fan speed can overheat the machine. A reboot puts the EC back to factory behaviour.

## Administrator features

Clicking **Start** next to **Sensor bridge**, at the bottom left of every page, starts the helper process with administrator rights (Windows asks for permission). Only then do you get:

- FPS / 1% low (ETW: DXGI and D3D9 present events),
- motherboard fan control and CPU core temperatures (needs the PawnIO driver),
- EC temperatures, fan speeds and keyboard lighting on Uniwill and Clevo laptops (Clevo uses `InsydeDCHU.dll` from the vendor's Control Center driver, not shipped with PC Monitor),
- per-app network traffic, upload limits and blocking.

Without the helper the app still shows basic telemetry (usage, memory, GPU).

Windows asks each time the helper starts. If your own account is an administrator, **Settings > General > Ask for Windows permission only once** changes that: the helper is copied to `Program Files`, where only administrators can change it, and a scheduled task without a trigger starts that copy. The price is that other programs on the PC can start the helper without asking too, and could change fan speeds, lights and which programs may use the internet. It is off by default; switching it off or uninstalling PC Monitor removes both.

## Building

Requirements: Windows 10/11 x64, [Node.js](https://nodejs.org) + [pnpm](https://pnpm.io), [Rust](https://rustup.rs) with the Visual Studio C++ Build Tools, and the .NET SDK (the helper targets .NET Framework 4.8).

```powershell
pnpm install
pnpm bridge        # builds the C# helper into src-tauri/resources/bridge
pnpm tauri dev     # development
pnpm tauri build   # installer: src-tauri/target/release/bundle/nsis
```

The helper's build output is not kept in the repository: run `pnpm bridge` once in a fresh clone before `pnpm tauri dev` or `pnpm tauri build`.

Tests (on real hardware and a temporary folder): `cargo test --lib -- --test-threads=1` in `src-tauri`.

## Project layout

| Path | Contents |
|---|---|
| `src-tauri/src/telemetry.rs` | 1 Hz sampling loop, fan curves, FPS, tray tooltip, CSV logging |
| `src-tauri/src/guard.rs` | Cooling guard: stopped fans, critical temperature, shutdown |
| `src-tauri/src/nightfan.rs` | Night fan limit |
| `src-tauri/src/fantest.rs` | Finding, naming and measuring a fan |
| `src-tauri/src/cooling.rs` | Cooling health: temperatures at the same power draw over weeks |
| `src-tauri/src/automation.rs`, `fade.rs` | Fan presets, lighting modes and transitions, temperature and throttle alerts |
| `src-tauri/src/hardware.rs`, `gpu.rs`, `disks.rs`, `drivers.rs` | CPU topology, GPU (NVML / PDH), monitors, NVMe health, driver versions |
| `src-tauri/src/battery.rs`, `powersource.rs` | Battery details, plug-in / unplug automation |
| `src-tauri/src/quickprofile.rs` | One-click profiles: fans, power plan, lighting and monitor brightness |
| `src-tauri/src/window.rs` | The main window: really closed in the tray, made again in the same place when asked for |
| `src-tauri/src/shortcuts.rs`, `turbo.rs` | What the tray menu and global shortcuts do, turbo cooling |
| `src-tauri/src/health.rs`, `whea.rs` | System health (memory speed, ReBAR, PCIe, Secure Boot, TPM); the hardware errors Windows recorded |
| `src-tauri/src/brightness.rs`, `ddc.rs` | Monitor brightness; talking to the monitors over DDC/CI |
| `src-tauri/src/lightsched.rs`, `colorramp.rs`, `rivals.rs` | Lights-off schedule, screen colour modes, other programs that drive the same lights |
| `src-tauri/src/net.rs`, `netrules.rs`, `newapps.rs` | Network adapters, ping, per-app traffic, upload limits and blocking, programs online for the first time |
| `src-tauri/src/games.rs`, `optimizer.rs` | Library scanning, game mode and restore |
| `src-tauri/src/keyhook.rs` | Macros, key remapping, Windows-key lock |
| `src-tauri/src/profiles.rs`, `logs.rs`, `benchmark.rs` | Mod profiles, log analysis, benchmark |
| `src-tauri/src/sessions.rs`, `playfps.rs` | Play history |
| `src-tauri/src/loadlog.rs`, `excel.rs` | Load history; Excel files |
| `src-tauri/src/overlay.rs` | In-game overlay window |
| `src-tauri/src/bridge.rs` | Starting the helper and talking to it |
| `src-tauri/src/approval.rs` | Starting the helper without a prompt, once the user has approved that |
| `src-tauri/src/update.rs`, `backup.rs`, `errlog.rs` | Updates, settings backup, error log |
| `bridge/` | .NET helper: LibreHardwareMonitor, fans, ETW frame times, RGB, laptop EC, network tracking |
| `bridge/PawnIo/` | `IntelMCHBAR.bin` PawnIO module from [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) 0.2.12, unmodified; LGPL-2.1 (`bridge/PawnIo/COPYING`) |
| `src/pages/`, `src/components/` | Interface pages and shared components |
| `src/lib/i18n/` | English translations (Turkish is the source language) |
| `diag/` | Diagnostic scripts for the Uniwill EC and the helper |

Settings, profiles, backups, benchmark results, the load history and sensor logs live in `%APPDATA%\com.pcmonitor.app`.

## License

PC Monitor is free software under the [GNU General Public License v3.0](LICENSE). You may use, study, change and share it. If you pass on a copy or a changed version, it has to come with its source code under the same license. There is no warranty.

Copyright (C) 2026 Barış Nişancı and contributors.

Contributors: Birkan Cemil Abacı (Clevo laptops, MSI lighting). By sending a pull request you agree that your code is published under the same license.

- The packages it is built with keep their own licenses, listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). After changing packages, run `pnpm bridge` and `pnpm notices` to renew the list.
- The lighting code for Gigabyte and MSI boards follows [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB). The laptop fan and keyboard code follows [tuxedo-drivers](https://gitlab.com/tuxedocomputers/development/packages/tuxedo-drivers) and the Linux `uniwill-laptop` driver. Thanks to everyone who worked those protocols out.
