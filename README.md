# IslandNative v3 (Pure Rust)

Ultra-lightweight **Windows 11 Dynamic Island, Dock, Diegetic Desktop Widgets, Live Micro-Animations & Studio Lock Screen** built in **Pure Rust** (`Win32` + `Direct2D` + `DirectWrite` + `WinRT`) — zero Electron, zero WebView2, zero Tokio overhead.

## Features
- **Dynamic Island & Scrollable Telegram Chat**: Bounded unread notification queue (`20` max) with full chronological per-sender history (`24` messages max), mouse-wheel scrollable incoming/outgoing (`✓`) chat bubbles, dynamic Notch height (`176 → 214 → 256` DIP), stay-open Telegram Quick Reply without opening the Telegram app, `< 1/N >` sender switcher, persistent **Inbox Chat** (`25` max), WASAPI 12-band FFT visualizer, and SMTC media controls.
- **macOS-Style Glass Dock & Unified Theme Tokens**: Gaussian hover magnification, DWM live window thumbnail previews, Ultra-Bottom Edge auto-wake/click-through, taskbar replacement toggle, and unified `retro-vintage` forest-ink / olive-sage / sunset-coral tokens across Notch, Dock, and Atelier Lens.
- **Diegetic Lo-Fi Studio Desktop (`retro-vintage` / `lofi4` Lossless 1080p, Centralized `LOFI4_SCENE` Anchors)**:
  - **Wall Tear-Off Calendar**: Transparent D2D overlay (`-1.4°` tilt) rendering live Year, Day, Weekday, and Month on Desktop & Lock Screen.
  - **Split-Pane Studio Monitor (`PROGRAM | DOKUMEN`)**: Sunlit *warm studio parchment* split-pane app organizer fitted flush edge-to-edge (`25.21..48.07%, 24.07..45.56%`) inside the center green monitor bezel with real Windows shell icons, wheel glide, **Pin Favorites** (right-click `"Sematkan di Atas"`), inline **Quick-Search Filter**, and right-click Explorer actions.
  - **Laptop Display (`Atelier Canvas`)**: Angled `+2.5°` dark-ink live clock, weather/tiling pill, CPU/RAM micro-bars, Now Playing strip, and 4px drag-threshold click handling.
  - **`FOLDER & ARSIP` Organizer**: Upper-left desktop folder card with `"Ikon Sembunyi / Tampil"` desktop icon clean mode.
  - **Windows 11 Desktop & Lock Screen Sync**: Zero-blur 4× Lanczos/CAS lossless `1920×1080` PNG applied natively to Desktop (`SPI_SETDESKWALLPAPER`) and Lock Screen (`LockScreen::SetImageFileAsync`).
- **5 Living Pure Rust Micro-Animations (Battery-Aware Eco FPS & Reduced Motion)**: Two sleeping black cats (`lofi3-cat-center.png`, `lofi3-cat-right.png`) with independent chest breathing & floating `z z Z`, sunset blinds dust motes + live quartz-ticking alarm clock, warm green desk lamp glow + blinking Soot Sprite, and audio-reactive mechanical keyboard backlight (auto-throttles to ~10 FPS on battery, auto-pauses to `0% CPU` on battery `≤ 20%`, Windows Reduced Motion, or maximized/fullscreen windows).
- **Studio Lock Screen & CRT Boot/Login Intro**: 30 FPS Direct2D overlay (`0 KB` RAM when closed) with live `CPU · RAM`, unread `CHAT` badge, phosphor oscilloscope, wallpaper live calendar & laptop clock, live DPI backdrop reload, `WM_DISPLAYCHANGE` awareness, auto-lock idle option, and automatic Windows login/unlock intro.
- **Atelier Lens & Power Utilities**: Fuzzy app/math/shell launcher (`Alt+Space`), window tiling (`Alt+Shift+T/L/F/Left/Right`), Always On Top (`Alt+Shift+P`), Keep Awake (`Alt+Shift+A`), Screen Color Picker (`Alt+Shift+C`), and `--cli` control.

## Shortcuts
- `Ctrl+Alt+L`: Open Pure Rust Studio Lock Screen
- `Ctrl+Alt+T` / `Ctrl+Alt+Q` / `Ctrl+Alt+Space`: Toggle Notch / Quick Expand / Command Focus
- `Alt+Space`: Open Atelier Lens Launcher
- `Alt+Shift+T` / `L` / `F`: Toggle Tiling / Cycle Layout / Toggle Float
- `Alt+Shift+P` / `A` / `C`: Pin Window On Top / Keep Awake / Color Picker

## Architecture (`v3/`)
- `crates/island-core`: Pure Rust logic — state machine, `LOFI4_SCENE` anchors, springs, geometry, themes, tiling, desktop notes pin/filter, command palette, parsers, settings/migration (`25` tests).
- `crates/island-win`: Win32/Direct2D/WinRT platform layer — layered D2D renderer, widget/lock/anim drawing, SMTC, WASAPI FFT, SQLite/UIA notifications, wallpaper/LockScreen sync, TDLib IPC & DLL importer (`4` unit tests).
- `crates/island-app`: Main `IslandNativeV3.exe` binary orchestrating Notch, Dock, Desktop Widgets/Notes/Animations, Studio Lock Screen, Atelier Lens, and Settings UI.
- `crates/island-tg`: Isolated `IslandNativeTg.exe` TDLib JSON-line helper process.

## Build, Test & Deploy (Windows GNU Toolchain)
```powershell
cd v3
cargo test --workspace
cargo build --workspace --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\deploy.ps1 -SkipBuild
```

## Quick Setup (Telegram TDLib & Custom Background)
- **Desktop Background & Lock Screen (HD Lossless):** Open **Settings → `Tampilan`** (or **`Atelier & Tiling`**) → click **`Ganti Gambar…`** to pick any `PNG/JPG/WEBP/BMP` (auto cover-cropped to lossless PNG up to 4K for Desktop, Windows 11 Lock Screen & Studio Lock Screen), toggle **`Animasi: ON/OFF`**, or click **`Reset Bawaan`**.
- **Telegram Direct Reply (TDLib):** Open **Settings → `Telegram`** → click **`Impor tdjson.dll…`** (auto-copies `tdjson.dll` + sibling runtime DLLs and reloads `IslandNativeTg.exe`), click **`Ambil API ID ↗`** (`my.telegram.org/apps`), then click **`Pengaturan Login Telegram (QR / OTP)…`**. Without TDLib, Windows Toast/UIA notifications still work automatically.

## Security & Secret Protection
- Protected by `.gitignore` (excludes `.env`, keys, tokens, `td/` sessions, `v3-settings.json`, binaries, and build targets), local `gitleaks` pre-commit hook (`.pre-commit-config.yaml`), GitHub Actions [secret-scan.yml](file:///.github/workflows/secret-scan.yml), and GitHub Secret Scanning Push Protection.
