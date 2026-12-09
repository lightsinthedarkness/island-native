# IslandNative v4.1

A lightweight **Windows 11 Dynamic Island, Running-Apps Glass Dock, Instant Whole-Drive File Launcher (`Atelier Lens`), Single-Screen Ops Hub, Diegetic Desktop Workspace, and Animated Studio Lock Screen** written in **Pure Rust** (`Win32` + `Direct2D` + `DirectWrite` + `WinRT` + `CoreAudio`).

No Electron, no WebView2, no .NET runtime, no Admin/UAC prompts, and no background telemetry. Supports **English & Bahasa Indonesia** (`Settings → System` or `--cli lang-en` / `--cli lang-id`).

---

## Screenshots

### Running-Only Glass Dock (Virtual Desktops & Live VPN Badge)
<p align="center">
  <img src="docs/screenshots/dock.png" alt="macOS Glass Dock with Virtual Desktops Pills and VPN Status" width="760" /><br />
  <sub><b>Glass Dock</b> — Gaussian hover magnification (<code>1.0× → 1.45×</code>), live DWM previews, clickable Virtual Desktops pills (<code>1 · 2 · 3</code>), and live VPN/battery cluster</sub>
</p>

### Dynamic Island v4.0 Ops & Control Center
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-control-center.png" alt="Notch Control Center with RAM/Disk Guard and VPN Status" /><br />
      <sub><b>RAM/Disk Guard &amp; VPN Hub</b> — Live CPU/GPU/RAM/Disk C: alerts, GlobalProtect/Tailscale status, Top-4 RAM processes with 2-step safe kill, Clean Temp &amp; Virtual Desktops (<code>Desk 1/N ◀ ▶ +</code>)</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-audio-mixer.png" alt="Per-App Volume and Mute Mixer" /><br />
      <sub><b>Per-App Audio Mixer</b> — Lazy CoreAudio (<code>IAudioSessionManager2</code>) per-app volume sliders &amp; instant mute toggles directly inside the Notch</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-ai-agents.png" alt="Multi-Session AI Agent Hub" /><br />
      <sub><b>Multi-Session AI Agent Hub</b> — Tracks active AI coding agents via Named Pipe + local window detection with 1-click <code>Fokus</code> &amp; tool approval cards</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-clipboard-ocr.png" alt="Smart Clipboard v4 with Offline Screen OCR and Obsidian Capture" /><br />
      <sub><b>Smart Clipboard v4, Screen OCR &amp; Obsidian</b> — Image/text history, inline search, offline WinRT OCR (<code>Alt+Shift+O</code>), Plain Text strip &amp; 1-click Obsidian append</sub>
    </td>
  </tr>
</table>

### Dynamic Island Chat, Calendar & Local AirDrop QR
<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-telegram.png" alt="Dynamic Island Telegram Chat & Quick Reply" /><br />
      <sub><b>Telegram Chat &amp; Quick Reply</b> — Scrollable multi-message thread &amp; reply directly without opening Telegram</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-shelf-qr.png" alt="Notch Local AirDrop QR File Share" /><br />
      <sub><b>Shelf &amp; Local AirDrop QR</b> — Drop files &amp; share instantly to phones over LAN via pure-Rust HTTP + QR</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/screenshots/notch-calendar-todo.png" alt="Notch Calendar, Weather & To-Do" /><br />
      <sub><b>Calendar, Weather &amp; To-Do</b> — Interactive monthly calendar, Open-Meteo weather &amp; inline task input</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/screenshots/atelier-lens-files.png" alt="Atelier Lens Whole-Drive Instant File Search and Async Quick Preview" /><br />
      <sub><b>Atelier Lens v5 (<code>Alt+Space</code>)</b> — Non-admin whole-drive Compact SoA File Search (<code>ext:</code>, <code>size:</code>, <code>dm:</code>, <code>in:</code>), 14-day Frecency, async Quick Preview, <code>Ctrl+Q</code> AirDrop QR &amp; optional Arke IPC Bridge</sub>
    </td>
  </tr>
</table>

### Diegetic Desktop Workspace, Studio Lock Screen & Native Mica Settings
<table>
  <tr>
    <td width="33%" align="center">
      <img src="docs/screenshots/desktop-workspace.jpg" alt="Diegetic Desktop Workspace" /><br />
      <sub><b>Desktop Workspace</b> — Wall Calendar, split-pane <code>PROGRAM | DOKUMEN</code>, Laptop Canvas &amp; ambient animations</sub>
    </td>
    <td width="33%" align="center">
      <img src="docs/screenshots/studio-lockscreen.jpg" alt="Studio Lock Screen" /><br />
      <sub><b>Studio Lock Screen</b> — 30 FPS Direct2D overlay (0 KB RAM when closed) with live telemetry &amp; calendar</sub>
    </td>
    <td width="33%" align="center">
      <img src="docs/screenshots/settings.png" alt="Native Mica Dark Settings Window" /><br />
      <sub><b>Native Settings</b> — Mica dark UI with HD custom wallpaper picker &amp; 1-click TDLib setup</sub>
    </td>
  </tr>
</table>

---

## 1. Purpose & Core Features

Most desktop shells and Dynamic Island clones on Windows rely on Electron, WebView2, or managed runtimes that consume 200–400 MB of RAM at idle. **IslandNative v4.1** is built from scratch in native Rust to deliver fluid 60 FPS animations, whole-drive instant file search, single-screen ops tools, and a cohesive desktop workspace in a **~4.14 MB** standalone footprint.

### New in v4.1 (Arke-Inspired Clean-Room File Engine & Go-Global)
- **Whole-Drive Compact SoA File Index & Frecency (`Alt+Space` → `Files` tab or `f <query>`)**
  - Scans all local fixed drives without Admin/UAC using a **16 byte/node** Struct-of-Arrays index + deduplicated UTF-8 string pool + 64-bit ASCII mask.
  - Supports instant query filters (`ext:pdf`, `size:>10mb`, `dm:today/week/month/year`, `type:dir/file`, quoted `in:"Program Files"`), **14-day exponential-decay Frecency**, async background Quick Preview (blocks `.env`/keys/UNC/cloud placeholders), native Win32 reveal (`Ctrl+Enter`), and 1-keystroke **AirDrop LAN QR** (`Ctrl+Q`).
  - Automatically bridges queries over `WM_COPYDATA` (`0x454B5241`) when [Arke](https://github.com/Koimsurai/Arke) is running, with seamless fallback to the local index.
- **Per-Row Delete (`×`) & `Clear All` in Tray Inbox + Full TDLib Unread Sync**
  - Syncs all unmuted Telegram conversations into the Notch Tray Inbox on startup and real-time, with per-row `×` dismissal and 1-click `Clear All` so notifications never pile up.
- **Go-Global Bilingual Core Chrome (`EN / ID`) & Developer APIs**
  - Live toggle between **English** and **Bahasa Indonesia** for Notch panel tabs, Tray Inbox, Agent Approval actions, Atelier Lens, and Settings (`Settings → System` or `--cli lang-en` / `--cli lang-id`).
  - Documented Named Pipe Live Activity / AI Approval API & CLI automation in [`docs/integration.md`](docs/integration.md) and OS touchpoints in [`docs/system-changes.md`](docs/system-changes.md).

### Single-Screen Ops & Productivity (v4.0)
- **Remote & VPN Hub + Smart Window Switcher (`Alt+Space`)**
  - Auto-indexes saved `.rdp` files (`Desktop` / `Documents`) and `~/.ssh/config` hosts (`rdp` / `ssh` / `Remote` tab) alongside open application windows (`@` prefix) for instant focus or connection launch.
  - Native `iphlpapi.dll` VPN adapter monitor (zero child-process spawning) showing live **GlobalProtect** & **Tailscale** badges in the Notch, Control Center, and Dock, with connect/disconnect alert pills.
- **RAM & Disk C: Guard + Safe 2-Step Process Kill**
  - Live `DISK C:` free-space card + RAM pressure alerts, lazy Top-4 RAM process sampler (`RAM` sub-tab), OS/self-protected 2-step kill (`Tutup` → `Yakin?`), and off-thread junction-safe **`Clean Temp`** cleanup.
- **Offline Instant Screen OCR (`Alt+Shift+O`)**
  - Lazy pure-GDI virtual-screen region selector (`0 KB` RAM when idle) feeding Windows' built-in offline WinRT `Windows.Media.Ocr` engine — copies extracted text straight to clipboard with a Notch confirmation toast.
- **Smart Clipboard v4 & Obsidian Quick Capture**
  - Captures both text and `CF_DIB` clipboard images (stored as bounded `clip-*.png` cache), adds inline search (`ClipSearch`), 1-click **Plain Text** strip, and direct zero-RAM Markdown append (`+ <note>` in Atelier Lens or `Obs` button in Clipboard) to your local Obsidian vault (`Inbox/Quick-Notes-YYYY-MM-DD.md`).
- **Per-App Volume & Mute Mixer**
  - Lazy CoreAudio (`IAudioSessionManager2` + `ISimpleAudioVolume`) mixer under Control Center → **`Audio`** to adjust volume or mute individual running apps with instant visual feedback.
- **Multi-Session AI Agent Hub**
  - Named Pipe hub (`\\.\pipe\IslandNative-<SID>`) tracking concurrent AI coding agent sessions (`Running`, `WaitingApproval`, `Done`, `Idle`) with session-scoped approval rules, 60s timeout cleanup, local AI window detection (`Antigravity`, `DeepSeek Harness`, `Claude Code`, `Codex`, `ZCode`, `Cursor`, `Windsurf`), and 1-click **`Fokus`**.
- **Virtual Desktops Switcher & Opt-In `Shift+Drag` Glass Snap Zones**
  - Zero-COM HKCU `VirtualDesktops` switcher (`Desk 1/N ◀ ▶ +` in Notch + numbered sliding-window pills in Dock when `desktop_count > 1`).
  - Opt-in **`Shift+Drag`** glass preview overlay (`Left 50%`, `Right 50%`, `Left 60%`, `Right 40%`, `Maximize`) with Windows 11 DWM border compensation and multi-monitor cursor targeting — zero forced auto-tiling and `0 KB` RAM when idle.

### Core Platform Capabilities
- **Dynamic Island Notch & Scrollable Telegram Chat:** Bounded unread queue (`20` chats), scrollable per-sender history (`24` messages), instant direct reply via isolated TDLib (`IslandNativeTg.exe`), universal Windows notification capture (WhatsApp, Discord, Slack, Mail, Browser), plus 6 tabbed panels (Media/FFT/Lyrics, System Control Center, Focus Timer, File Shelf + LAN AirDrop QR, Calendar/Weather/To-Do, Real System Tray + Unread Inbox).
- **Running-Only macOS-Style Glass Dock:** Shows only currently running visible apps with stable ordering, Gaussian magnification (`1.0× → 1.45×`), live DWM thumbnails, `0ms` auto-wake/click-through, and optional Taskbar replacement.
- **Diegetic Desktop Workspace & Studio Lock Screen:** Wall Tear-Off Calendar, `PROGRAM | DOKUMEN` & `FOLDER & ARSIP` cards with Pin Favorites & Quick-Search, lossless custom HD wallpaper & Win11 Lock Screen sync, 5 eco-aware living micro-animations (`0% CPU` in fullscreen or battery `≤ 20%`), and lazy 30 FPS Studio Lock Screen (`Ctrl+Alt+L`).

---

## 2. Performance Benchmarks

Measured on Windows 11 x64 (`AMD Ryzen 5 5500U`, 15.4 GB RAM) using [`v3/scripts/measure-mem.ps1`](v3/scripts/measure-mem.ps1) (20s warmup + 30s steady-state / 15 samples, `--no-tdlib --benchmark`) comparing the previous C# WPF implementation (`v2`) against Pure Rust **v4.0**:

| Metric | Previous C# WPF (`v2`) | Pure Rust (`v4.0`) | Improvement |
|---|---:|---:|---:|
| **Working Set (Idle Avg)** | 226.9 MB | **36.78 MB** (max 38.70 MB) | **−83.8%** |
| **Private Bytes (Idle Avg)** | 119.5 MB | **7.71 MB** (max 8.36 MB) | **−93.5%** |
| **Thread Count (Idle Avg)** | 51 threads | **13.9 threads** | **−72.7%** |
| **Main Executable Size** | ~85+ MB (.NET runtime) | **4.14 MB** (`IslandNativeV3.exe`) | Standalone native (CI budget ≤ 6 MB) |
| **TDLib Helper Binary** | In-process | **0.49 MB** (`IslandNativeTg.exe`) | Isolated process (CI budget ≤ 1 MB) |
| **OCR / Snap Overlay / Lock Screen / Settings (Idle)** | Persistent views | **0 KB** (lazy create & destroy) | Zero idle footprint |
| **Background Animation CPU (Fullscreen / Battery ≤ 20%)** | Always ticking | **0% CPU** (auto-paused) | Eco-aware |

> **Methodology note:** Idle memory figures reflect `IslandNativeV3.exe` with Notch, Dock (`Peek` / `AutoHide`), VPN/Disk/Virtual Desktops/Clipboard/Notification services active. When TDLib is enabled and signed in, `IslandNativeTg.exe` runs as a separate isolated helper (~24–30 MB WS) so crashes or memory spikes in Telegram's native library never affect the desktop shell.

---

## 3. Installation

### System Requirements
- **OS:** Windows 11 (x64, build 22000+)
- **Admin Rights:** Not required (installs per-user to `%LOCALAPPDATA%\IslandNative\v3`)
- **Runtime Dependencies:** None (standalone Rust binaries)

### Option A — Quick Install via PowerShell (Recommended)
Downloads the latest verified release ZIP from GitHub Releases, verifies its `SHA256` checksum, creates a Start Menu shortcut, registers an entry in Windows *Installed Apps*, and launches IslandNative:

```powershell
irm https://raw.githubusercontent.com/lightsinthedarkness/island-native/main/v3/scripts/install.ps1 | iex
```

### Option B — Portable ZIP Download
1. Download `IslandNative-v4.1.0-win64.zip` from the [GitHub Releases](https://github.com/lightsinthedarkness/island-native/releases) page.
2. Extract the archive to any folder.
3. Run **`Install.cmd`** (registers Start Menu shortcut + auto-start + clean uninstaller), **or** double-click **`IslandNativeV3.exe`** directly for portable mode.

### Option C — Scoop Manifest Template (Portable Package Manager)
A Scoop manifest template with GitHub Releases `autoupdate` and `SHA256SUMS.txt` regex verification is included at [`packaging/scoop/island-native.json`](packaging/scoop/island-native.json) (its `hash` field is populated from `SHA256SUMS.txt` when cutting a release tag).

### Option D — Build from Source
Requires Rust (`stable-x86_64-pc-windows-gnu` toolchain):

```powershell
git clone https://github.com/lightsinthedarkness/island-native.git
cd island-native\v3
cargo test --workspace --release
cargo build --workspace --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\deploy.ps1 -SkipBuild
```

### First-Run Setup (Inside Settings — No Code Editing)
- **Custom Desktop & Lock Screen Background:** Open **Settings → `Tampilan`** (or `Atelier & Tiling`) → click **`Ganti Gambar…`** to pick any `PNG / JPG / WEBP / BMP` image. Click **`Animasi: ON / OFF`** to toggle room overlay animations, or **`Reset Bawaan`** to restore the default studio artwork.
- **Telegram Direct Reply (Optional TDLib):** Windows Toast/UIA notifications work out of the box without TDLib. To enable instant direct replies without opening Telegram:
  1. Open **Settings → `Telegram`**.
  2. Click **`Impor tdjson.dll…`** and select your Windows x64 `tdjson.dll` (sibling runtime DLLs such as `libcrypto-3-x64.dll`, `libssl-3-x64.dll`, and `z.dll` in the same folder are imported automatically).
  3. Click **`Ambil API ID ↗`** (`https://my.telegram.org/apps`) to obtain your personal `API ID` and `API Hash`.
  4. Click **`Pengaturan Login Telegram (QR / OTP)…`** and sign in with QR code or Phone + OTP/2FA.

### Clean Uninstall
Uninstall normally from **Windows Settings → Apps → Installed Apps → IslandNative v3**, or run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\IslandNative\v3\uninstall.ps1"
```

Pass `-PurgeData` to also delete local settings and TDLib session files under `%LOCALAPPDATA%\IslandNative`.

---

## 4. Keyboard Shortcuts & Gestures

| Shortcut / Gesture | Action |
|---|---|
| `Alt + Space` | Open **Atelier Lens v5** (Whole-drive file search `f`/`ext:`/`size:`/`dm:`/`in:`, `@` windows, `rdp`/`ssh` remotes, `+ <note>` Obsidian, apps & commands) |
| `Alt + Shift + O` | **Instant Screen OCR** (drag region → offline WinRT text extraction → clipboard) |
| `Shift + Drag` (window titlebar) | **Opt-In Glass Snap Zones** (`Left 50%`, `Right 50%`, `Left 60%`, `Right 40%`, `Maximize`) |
| `Ctrl + Alt + L` | Open Pure Rust Studio Lock Screen |
| `Ctrl + Alt + Space` | Open Notch Command Palette |
| `Ctrl + Alt + T` | Toggle Windows Taskbar visibility |
| `Ctrl + Alt + Q` | Quit IslandNative cleanly (restores Taskbar & windows) |
| `Alt + Shift + P` | Toggle Always On Top on foreground window |
| `Alt + Shift + A` | Toggle Keep Awake (Caffeine mode) |
| `Alt + Shift + C` | Screen Color Picker (copies `#RRGGBB` to clipboard) |

---

## 5. Architecture (`v3/`)

```text
v3/
├── crates/
│   ├── island-core/   # Pure Rust state machine, springs, geometry, i18n (EN/ID), Compact SoA file index & frecency,
│   │                  # launcher v5 index (Files/RDP/SSH/Window/Note), VD registry parser, clipboard/OCR helpers (30 tests)
│   ├── island-win/    # Win32/Direct2D/DirectWrite/WinRT renderer, non-admin whole-drive indexer & Arke IPC bridge,
│   │                  # CoreAudio per-app mixer, SMTC/WASAPI FFT, VPN/RAM/Disk guard, offline OCR, TDLib IPC (10 tests)
│   ├── island-app/    # IslandNativeV3.exe — Notch, Dock, Desktop Widgets/Notes/Animations,
│   │                  # Studio Lock Screen, Atelier Lens, OCR & Snap Glass overlays, Settings UI
│   └── island-tg/     # IslandNativeTg.exe — isolated TDLib JSON-line helper process
└── scripts/           # install.ps1, uninstall.ps1, deploy.ps1, measure-mem.ps1
```

---

## 6. Privacy, Security & Verification

- **Local-First & Zero Telemetry:** All settings (`%LOCALAPPDATA%\IslandNative\v3-settings.json`), frecency cache, custom wallpapers, clipboard image cache, and Telegram TDLib sessions (`%LOCALAPPDATA%\IslandNative\td\`) stay strictly on your local machine. Network calls are limited to optional weather (`api.open-meteo.com` + `ipapi.co` IP city lookup), synced song lyrics (`lrclib.net`), and Telegram servers if you sign in.
- **Automated Secret Protection & Transparency:** Protected by `.gitignore`, local `gitleaks` pre-commit hooks ([`.pre-commit-config.yaml`](.pre-commit-config.yaml)), CI build/test/size-budget checks ([`ci.yml`](.github/workflows/ci.yml)), CI secret scanning ([`secret-scan.yml`](.github/workflows/secret-scan.yml)), and GitHub Secret Scanning Push Protection. See [`docs/system-changes.md`](docs/system-changes.md) for every Windows touchpoint and [`docs/integration.md`](docs/integration.md) for the Named Pipe / CLI / Arke IPC APIs.
- **Reproducible Attested Releases:** Release archives are built cleanly from source via [`.github/workflows/release.yml`](.github/workflows/release.yml) with `SHA256SUMS.txt` and GitHub Build Provenance Attestation (`actions/attest-build-provenance`).

---

## License

Licensed under the [MIT License](LICENSE).
