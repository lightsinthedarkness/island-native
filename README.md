# IslandNative v3 (Pure Rust)

Ultra-lightweight **Windows 11 Dynamic Island, Dock, Diegetic Desktop Widgets, Live Micro-Animations & Studio Lock Screen** built in **Pure Rust** (`Win32` + `Direct2D` + `DirectWrite` + `WinRT`) — zero Electron, zero WebView2, zero Tokio overhead.

## Features
- **Dynamic Island & Multi-Chat Unread Queue**: Bounded unread notification queue (`20` max) with same-sender merge, `< 1/N >` header navigation, story-style countdown bar, persistent **Inbox Chat** (`25` max) with 1-click reply focus, compact/expanded activity pills, WASAPI 12-band FFT audio visualizer, and SMTC media controls.
- **macOS-Style Glass Dock**: Gaussian hover magnification, DWM live window thumbnail previews, Ultra-Bottom Edge auto-wake/click-through, and taskbar replacement toggle.
- **Diegetic Lo-Fi Studio Desktop (`retro-vintage` / `lofi4` Lossless 1080p)**:
  - **Wall Tear-Off Calendar**: Transparent D2D overlay (`-1.4°` tilt) rendering live Year, Day, Weekday, and Month on Desktop & Lock Screen.
  - **Split-Pane Studio Monitor (`PROGRAM | DOKUMEN`)**: Sunlit *warm studio parchment* split-pane app organizer fitted flush edge-to-edge (`25.21..48.07%, 24.07..45.56%`) inside the center green monitor bezel with real Windows shell icons, wheel glide, and right-click Explorer actions.
  - **Laptop Display (`Atelier Canvas`)**: Angled `+2.5°` dark-ink live clock, weather/tiling pill, CPU/RAM micro-bars, Now Playing strip, and 4px drag-threshold click handling.
  - **`FOLDER & ARSIP` Organizer**: Upper-left desktop folder card with `"Ikon Sembunyi / Tampil"` desktop icon clean mode.
  - **Windows 11 Desktop & Lock Screen Sync**: Zero-blur 4× Lanczos/CAS lossless `1920×1080` PNG applied natively to Desktop (`SPI_SETDESKWALLPAPER`) and Lock Screen (`LockScreen::SetImageFileAsync`).
- **5 Living Pure Rust Micro-Animations**: Two sleeping black cats (`lofi3-cat-center.png`, `lofi3-cat-right.png`) with independent chest breathing & floating `z z Z`, sunset blinds dust motes + live quartz-ticking alarm clock, warm green desk lamp glow + blinking Soot Sprite, and audio-reactive mechanical keyboard backlight (auto-pauses to `0% CPU` on maximized/fullscreen windows).
- **Studio Lock Screen & CRT Boot/Login Intro**: 30 FPS Direct2D overlay (`0 KB` RAM when closed) with live `CPU · RAM`, unread `CHAT` badge, phosphor oscilloscope, wallpaper live calendar & laptop clock, auto-lock idle option, and automatic Windows login/unlock intro.
- **Atelier Lens & Power Utilities**: Fuzzy app/math/shell launcher (`Alt+Space`), window tiling (`Alt+Shift+T/L/F/Left/Right`), Always On Top (`Alt+Shift+P`), Keep Awake (`Alt+Shift+A`), Screen Color Picker (`Alt+Shift+C`), and `--cli` control.

## Shortcuts
- `Ctrl+Alt+L`: Open Pure Rust Studio Lock Screen
- `Ctrl+Alt+T` / `Ctrl+Alt+Q` / `Ctrl+Alt+Space`: Toggle Notch / Quick Expand / Command Focus
- `Alt+Space`: Open Atelier Lens Launcher
- `Alt+Shift+T` / `L` / `F`: Toggle Tiling / Cycle Layout / Toggle Float
- `Alt+Shift+P` / `A` / `C`: Pin Window On Top / Keep Awake / Color Picker

## Architecture (`v3/`)
- `crates/island-core`: Pure Rust logic — state machine, springs, geometry, themes, tiling, command palette, parsers, settings/migration (`22` tests).
- `crates/island-win`: Win32/Direct2D/WinRT platform layer — layered D2D renderer, widget/lock/anim drawing, SMTC, WASAPI FFT, SQLite/UIA notifications, wallpaper/LockScreen sync (`2` unit tests).
- `crates/island-app`: Main `IslandNativeV3.exe` binary orchestrating Notch, Dock, Desktop Widgets/Notes/Animations, Studio Lock Screen, Atelier Lens, and Settings UI.
- `crates/island-tg`: Isolated `IslandNativeTg.exe` TDLib JSON-line helper process.

## Build, Test & Deploy (Windows GNU Toolchain)
```powershell
cd v3
cargo test --workspace
cargo build --workspace --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\deploy.ps1 -SkipBuild
```

## Security & Secret Protection
- Protected by `.gitignore` (excludes `.env`, keys, tokens, `td/` sessions, `v3-settings.json`, binaries, and build targets), local `gitleaks` pre-commit hook (`.pre-commit-config.yaml`), GitHub Actions [secret-scan.yml](file:///.github/workflows/secret-scan.yml), and GitHub Secret Scanning Push Protection.
