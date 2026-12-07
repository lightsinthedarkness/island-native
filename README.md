# IslandNative v3

A lightweight **Windows 11 Dynamic Island, Running-Apps Dock, Diegetic Desktop Workspace, and Animated Studio Lock Screen** written in **Pure Rust** (`Win32` + `Direct2D` + `DirectWrite` + `WinRT`).

No Electron, no WebView2, no .NET runtime, and no background telemetry.

---

## Screenshots

### Diegetic Desktop Workspace & Animated Studio Lock Screen
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/desktop-workspace.jpg" alt="Diegetic Desktop Workspace" /><br />
      <sub><b>Desktop Workspace</b> — Wall Calendar, split-pane <code>PROGRAM | DOKUMEN</code>, Laptop Canvas &amp; live ambient animations</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/studio-lockscreen.jpg" alt="Studio Lock Screen" /><br />
      <sub><b>Studio Lock Screen</b> — 30 FPS Direct2D overlay (0 KB RAM when closed) with live telemetry &amp; calendar</sub>
    </td>
  </tr>
</table>

### Running-Only macOS-Style Glass Dock
<p align="center">
  <img src="docs/screenshots/dock.png" alt="macOS Glass Dock with Gaussian Magnification" width="760" /><br />
  <sub><b>Glass Dock</b> — Gaussian hover magnification (<code>1.0× → 1.45×</code>), live DWM thumbnails, and running-apps-only tray</sub>
</p>

### Dynamic Island Notch & Built-In Panels
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-telegram.png" alt="Dynamic Island Telegram Chat & Quick Reply" /><br />
      <sub><b>Telegram Chat &amp; Quick Reply</b> — Scrollable multi-message thread &amp; reply directly without opening Telegram</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-control-center.png" alt="Notch System Control Center" /><br />
      <sub><b>System Control Center</b> — Live CPU/GPU/RAM telemetry, volume/brightness sliders &amp; quick toggles</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-calendar-todo.png" alt="Notch Calendar, Weather & To-Do" /><br />
      <sub><b>Calendar, Weather &amp; To-Do</b> — Interactive monthly calendar, Open-Meteo weather &amp; inline task input</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-shelf-qr.png" alt="Notch Local AirDrop QR File Share" /><br />
      <sub><b>Shelf &amp; Local AirDrop QR</b> — Drop files &amp; share instantly to phones over LAN via pure-Rust HTTP + QR</sub>
    </td>
  </tr>
</table>

### Atelier Lens Launcher & Native Mica Settings
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/atelier-lens.png" alt="Atelier Lens Fuzzy Launcher" /><br />
      <sub><b>Atelier Lens (<code>Alt+Space</code>)</b> — Split-pane fuzzy app/math/shell launcher with live context inspector</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/settings.png" alt="Native Mica Dark Settings Window" /><br />
      <sub><b>Native Settings</b> — Mica dark UI with live preview, HD custom background picker &amp; 1-click TDLib setup</sub>
    </td>
  </tr>
</table>

---

## 1. Purpose & Core Features

Most desktop shells and Dynamic Island clones on Windows rely on Electron, WebView2, or managed runtimes that consume 200–400 MB of RAM at idle. **IslandNative v3** was built from scratch in native Rust to deliver fluid 60 FPS animations, system-wide quick actions, and a cohesive desktop environment in a **~4.1 MB** standalone footprint.

### What It Does
- **Dynamic Island Notch & Scrollable Telegram Chat**
  - Bounded unread notification queue (`20` conversations) with per-sender chronological history (`24` messages max), mouse-wheel scrollable incoming/outgoing (`✓`) chat bubbles, dynamic Notch height (`176 → 214 → 256` DIP), `< 1/N >` sender switcher, and persistent **Inbox Chat** (`25` conversations).
  - **Reply Without Opening Telegram:** Send replies straight from the Notch via isolated TDLib (`IslandNativeTg.exe`); your reply appends immediately as a sent bubble while keeping the thread open. Universal Windows notifications (WhatsApp, Discord, Slack, Mail, Browser, System) are also captured automatically without TDLib.
  - **6 Built-In Tabbed Panels:** SMTC Media + WASAPI 12-band FFT visualizer + synced lyrics, System Control Center (volume/brightness/mic/snip), Focus Timer with Split Live Activity pill, File Drop Shelf + Clipboard History + LAN AirDrop QR server, Calendar + Open-Meteo Weather + inline To-Do, and Real System Tray + Unread Inbox.
- **Running-Only macOS-Style Glass Dock**
  - Displays **only currently running visible applications** (following Windows Taskbar eligibility rules, keeping minimized UWP/Store apps accessible) with stable icon ordering, Gaussian hover magnification (`1.0× → 1.45×`), live DWM window thumbnail previews, Ultra-Bottom Edge `0ms` auto-wake/click-through, and optional Windows Taskbar replacement.
- **Diegetic Desktop Workspace & Lossless Custom Backgrounds**
  - **Wall Tear-Off Calendar:** Transparent live Date/Weekday/Month overlay.
  - **Split-Pane Desktop Organizer (`PROGRAM | DOKUMEN`) & `FOLDER & ARSIP`:** Real Windows shell icons, wheel-glide pagination, **Pin Favorites** (right-click → *Pin to Top*), inline **Quick-Search Filter**, and non-destructive Clean Desktop icon toggle.
  - **Atelier Canvas Widget:** Live clock, weather, CPU/RAM indicators, and Now Playing strip.
  - **Custom HD Wallpaper & Lock Screen Sync:** Pick any `PNG / JPG / WEBP / BMP` directly from **Settings → Tampilan** (or **Atelier & Tiling**). Automatically center cover-cropped and encoded to a lossless screen-resolution PNG (up to 4K) applied to Desktop, Windows 11 Lock Screen, and Studio Lock Screen — with one-click reset to default.
- **5 Eco-Aware Living Micro-Animations**
  - Pure Direct2D ambient desk animations with automatic power management: throttles to **~10 FPS on battery** and auto-pauses to **0% CPU** on maximized/fullscreen windows, battery `≤ 20%`, or when Windows *Animation effects* (Reduced Motion) is off.
- **Studio Lock Screen & Boot/Unlock Intro**
  - 30 FPS Direct2D overlay (`0 KB` RAM when closed) showing live CPU/RAM, unread chat badge, phosphor oscilloscope, wallpaper calendar/clock, idle auto-lock option, and live DPI backdrop reload.
- **Atelier Lens Launcher & Power Utilities**
  - `Alt+Space` fuzzy app/math/shell launcher, opt-in Tiling Window Manager (with automatic `WINDOWPLACEMENT` restoration when turned off), Always On Top (`Alt+Shift+P`), Keep Awake (`Alt+Shift+A`), Screen Color Picker (`Alt+Shift+C`), and `--cli` automation.

---

## 2. Performance Benchmarks

Measured on Windows 11 x64 using [`v3/scripts/measure-mem.ps1`](v3/scripts/measure-mem.ps1) (60-second idle steady-state, 30 samples) comparing the previous C# WPF implementation (`v2`) against Pure Rust (`v3`):

| Metric | Previous C# WPF (`v2`) | Pure Rust (`v3`) | Improvement |
|---|---:|---:|---:|
| **Working Set (Idle Avg)** | 226.9 MB | **35.98 – 39.63 MB** | **−82.5% to −84.1%** |
| **Private Bytes (Idle Avg)** | 119.5 MB | **7.30 – 8.01 MB** | **−93.3% to −93.9%** |
| **Thread Count (Idle Avg)** | 51 threads | **13.1 – 16.6 threads** | **−67.5% to −74.3%** |
| **Main Executable Size** | ~85+ MB (.NET runtime) | **3.69 MB** (`IslandNativeV3.exe`) | Standalone native |
| **TDLib Helper Binary** | In-process | **0.45 MB** (`IslandNativeTg.exe`) | Isolated process |
| **Settings / Launcher / Lock Screen RAM (Closed)** | Persistent WPF views | **0 KB** (lazy create & destroy) | Zero idle footprint |
| **Background Animation CPU (Fullscreen / Battery ≤ 20%)** | Always ticking | **0% CPU** (auto-paused) | Eco-aware |

> **Methodology note:** Idle memory figures reflect `IslandNativeV3.exe` with Notch, Dock (`Peek` / `AutoHide`), and native Windows services active. When TDLib is enabled and signed in, `IslandNativeTg.exe` runs as a separate isolated helper (~24–30 MB WS) so crashes or memory spikes in Telegram's native library never affect the desktop shell.

---

## 3. Installation

### System Requirements
- **OS:** Windows 11 (x64, build 22000+)
- **Admin Rights:** Not required (installs per-user to `%LOCALAPPDATA%\IslandNative\v3`)
- **Runtime Dependencies:** None (standalone Rust binaries)

### Option A — Quick Install via PowerShell (Recommended)
Downloads the latest verified release ZIP from GitHub Releases, verifies its `SHA256` checksum, creates a Start Menu shortcut, registers an entry in Windows *Installed Apps*, and launches IslandNative v3:

```powershell
irm https://raw.githubusercontent.com/lightsinthedarkness/island-native/main/v3/scripts/install.ps1 | iex
```

### Option B — Portable ZIP Download
1. Download `IslandNative-v3.0.0-win64.zip` from the [GitHub Releases](https://github.com/lightsinthedarkness/island-native/releases) page.
2. Extract the archive to any folder.
3. Run **`Install.cmd`** (registers Start Menu shortcut + auto-start + clean uninstaller), **or** double-click **`IslandNativeV3.exe`** directly for portable mode.

### Option C — Build from Source
Requires Rust (`stable-x86_64-pc-windows-gnu` toolchain):

```powershell
git clone https://github.com/lightsinthedarkness/island-native.git
cd island-native\v3
cargo test --workspace
cargo build --workspace --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\deploy.ps1 -SkipBuild
```

### First-Run Setup (Inside Settings — No Code Editing)
- **Custom Desktop & Lock Screen Background:** Open **Settings → `Tampilan`** (or `Atelier & Tiling`) → click **`Ganti Gambar…`** to pick any `PNG / JPG / WEBP / BMP` image. Click **`Animasi: ON / OFF`** to toggle room overlay animations, or **`Reset Bawaan`** to restore the default studio artwork.
- **Telegram Direct Reply (Optional TDLib):** Windows Toast/UIA notifications work out of the box without TDLib. To enable instant direct replies without opening Telegram:
  1. Open **Settings → `Telegram`**.
  2. Click **`Impor tdjson.dll…`** and select your Windows x64 `tdjson.dll` (sibling runtime DLLs such as `libcrypto-3-x64.dll`, `libssl-3-x64.dll`, and `z.dll` in the same folder are imported automatically, and the helper reloads without restarting the app).
  3. Click **`Ambil API ID ↗`** (`https://my.telegram.org/apps`) to obtain your personal `API ID` and `API Hash`.
  4. Click **`Pengaturan Login Telegram (QR / OTP)…`** and sign in with QR code or Phone + OTP/2FA.

### Clean Uninstall
Uninstall normally from **Windows Settings → Apps → Installed Apps → IslandNative v3**, or run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\IslandNative\v3\uninstall.ps1"
```

The uninstaller stops all processes, restores the Windows Taskbar and your original Desktop wallpaper backup, and removes startup/Start Menu entries. Pass `-PurgeData` to also delete local settings and TDLib session files under `%LOCALAPPDATA%\IslandNative`.

---

## 4. Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + Alt + L` | Open Pure Rust Studio Lock Screen |
| `Ctrl + Alt + Space` | Open Notch Command Palette |
| `Ctrl + Alt + T` | Toggle Windows Taskbar visibility |
| `Ctrl + Alt + Q` | Quit IslandNative cleanly (restores Taskbar & windows) |
| `Alt + Space` | Open Atelier Lens fuzzy launcher |
| `Alt + Shift + P` | Toggle Always On Top on foreground window |
| `Alt + Shift + A` | Toggle Keep Awake (Caffeine mode) |
| `Alt + Shift + C` | Screen Color Picker (copies `#RRGGBB` to clipboard) |

---

## 5. Architecture (`v3/`)

```text
v3/
├── crates/
│   ├── island-core/   # Pure Rust state machine, springs, geometry, LOFI4_SCENE, themes,
│   │                  # tiling math, desktop notes pin/filter, command palette, parsers (25 tests)
│   ├── island-win/    # Win32/Direct2D/DirectWrite/WinRT renderer, SMTC, WASAPI FFT,
│   │                  # SQLite/UIA notifications, lossless wallpaper/LockScreen sync, TDLib IPC (4 tests)
│   ├── island-app/    # IslandNativeV3.exe — Notch, Dock, Desktop Widgets/Notes/Animations,
│   │                  # Studio Lock Screen, Atelier Lens, Settings UI
│   └── island-tg/     # IslandNativeTg.exe — isolated TDLib JSON-line helper process
└── scripts/           # install.ps1, uninstall.ps1, deploy.ps1, measure-mem.ps1
```

---

## 6. Privacy, Security & Verification

- **Local-First & Zero Telemetry:** All settings (`%LOCALAPPDATA%\IslandNative\v3-settings.json`), custom wallpapers, and Telegram TDLib sessions (`%LOCALAPPDATA%\IslandNative\td\`) stay strictly on your local machine. Network calls are limited to optional weather (`api.open-meteo.com`), synced song lyrics (`lrclib.net`), and Telegram servers if you sign in.
- **Automated Secret Protection:** Protected by `.gitignore`, local `gitleaks` pre-commit hooks ([`.pre-commit-config.yaml`](.pre-commit-config.yaml)), CI secret scanning ([`secret-scan.yml`](.github/workflows/secret-scan.yml)), and GitHub Secret Scanning Push Protection.
- **Reproducible Releases:** Release archives are built cleanly from source via [`.github/workflows/release.yml`](.github/workflows/release.yml) and published with `SHA256SUMS.txt`.

---

## License

Licensed under the [MIT License](LICENSE).
