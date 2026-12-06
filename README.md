# IslandNative v3 (Pure Rust)

Ultra-lightweight **Windows 11 Dynamic Island, Dock, Diegetic Desktop Widgets, Live Micro-Animations & Studio Lock Screen** built in **Pure Rust** (`Win32` + `Direct2D` + `DirectWrite` + `WinRT`) — zero Electron, zero WebView2, zero Tokio overhead.

## Highlights
- **Dynamic Island & Multi-Chat Notifications**: Bounded unread queue, persistent Inbox Chat, compact/expanded cards, WASAPI FFT audio visualizer, and live media controls.
- **Diegetic Desktop Widgets (`Atelier Canvas` & Desk Notes)**:
  - Live hand-inked **Wall Tear-Off Calendar** (automatic live Year, Day, Weekday & Month).
  - Angled **Laptop Screen** live clock, weather, tiling pill, CPU/RAM bars & Now Playing.
  - Proportional `PROGRAM`, `DOKUMEN`, and `FOLDER & ARSIP` desktop organizer cards.
- **5 Living Pure Rust Micro-Animations**: Two sleeping black cats with independent organic breathing, sunset blinds dust motes + live ticking analog alarm clock, warm green desk lamp glow + blinking Soot Sprite, and audio-reactive mechanical keyboard backlight (auto-pauses to `0% CPU` when maximized/fullscreen).
- **Pure Rust Studio Lock Screen (`Ctrl+Alt+L`) & Boot/Login Intro**: 30 FPS Direct2D CRT telemetry, phosphor oscilloscope, and instant unlock (`0 KB` RAM when closed).

## Build & Deploy (Windows)
```powershell
cd v3
cargo test -p island-core -p island-win
cargo build --workspace --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\deploy.ps1 -SkipBuild
```

## Security & Secret Protection
- Protected by `.gitignore` (excludes `.env`, keys, tokens, `td/` sessions, and build outputs), local `gitleaks` pre-commit hook, and `.github/workflows/secret-scan.yml`.
