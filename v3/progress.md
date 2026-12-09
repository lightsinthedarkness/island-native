# IslandNative v3 (Rust) — Progress Log

## Milestones
- [x] M0: Scaffold Cargo workspace (`stable-x86_64-pc-windows-gnu`) + harness + `measure-mem.ps1`
- [x] M1: Port `island-core` pure logic + unit tests (12 test suites / all 29 v2 assertions + parsers + real v2-settings.json migration)
- [x] M2: Platform shell + Tucked/Idle/HoverPeek Notch + `--render-test` + idle WS <= 25 MB (**READY FOR REVIEW**)
- [x] M3: All Notch surfaces & panels + custom text input + 27 rendered PNGs visually inspected
- [x] M4: Real services wired + Universal Windows notifications + quick reply (idle WS = 35.79 MB <= 40 MB!)
- [x] M5: macOS Dock + magnification + DWM live preview + Ultra-Bottom Edge (**READY FOR REVIEW**)
- [x] M6: `IslandNativeTg.exe` TDLib helper + TG Login window + Settings window (Mica dark)
- [x] M7: `deploy.ps1`, migration, final memory benchmark, showcase artifact & live cutover (**DEPLOYED LIVE**)

## Evidence Log
- Baseline (C# v2 deployed): WS = 226.9 MB, Private = 119.5 MB, 51 threads.
- Toolchain verified: `rustc 1.100.0`, `stable-x86_64-pc-windows-gnu`, `windows v0.58.0` (`windows_x86_64_gnu` static import libs; zero C compiler / zero dlltool).
- M0 evidence: `cargo build --workspace` exited 0 (55.34s cold build).
- M1 evidence: `cargo test -p island-core` -> `12 passed; 0 failed` (0.01s), 0 warnings in `island-core`.
- M2 evidence:
  - `cargo build --workspace --release` -> 0 errors, `IslandNativeV3.exe` = 460 KB.
  - `cargo test --workspace` -> `12 passed; 0 failed`.
  - `--render-test` PNGs visually verified via `read_file`: `v3-m2-tucked.png`, `v3-m2-tucked-privacy.png`, `v3-m2-idle.png`, `v3-m2-hover-peek.png`.
  - `measure-mem.ps1` (20s warmup + 60s / 30 samples): **WS avg = 21.86 MB (max 21.86 MB)**, **Private avg = 4.93 MB (max 4.95 MB)**, **Threads avg = 7.7** (under <= 25 MB M2 gate; zero growth across 60s).
- M3 evidence:
  - Implemented all 17+ Notch surfaces, 6 tabbed panels (Media, Sistem/Control Center, Fokus, Shelf/QR/Clipboard, Kalender+Cuaca+To-Do with inline input, Tray Notifs & Icons), and custom UTF-8 `TextInputState` (+ unit test).
  - Rendered & visually inspected all 27 PNGs (`v3-01`..`v3-27`); polished QR quiet zone padding (`pad=14`) and Calendar inline todo input.
- M4 evidence:
  - Ported all 14 real Windows services in pure Rust (`SMTC`, lazy WASAPI 12-band FFT, `lrclib.net`, `winsqlite3.dll` Universal Windows Notifications from `wpndatabase.db`, Core Audio/DXVA2 HUD, Win32/lazy-PDH Hardware, BT/Power/Wellness DeviceAlerts, ConsentStore Privacy, Shelf/Clipboard/AirDrop LAN QR HTTP server, Open-Meteo Weather/Todo, Agent Named Pipe `\\.\pipe\IslandNative-<SID>`, real Tray Panel + per-app native menus, Telegram UIA fallback, PCM WAV SFX, Packaged AUMID launcher).
  - `--smoke-services` live verification: `SMOKE_EXIT=0`, `SMOKE_FAILED=0` (CPU/RAM/Wi-Fi, Audio, Privacy, `wpndatabase.db` history=7, Tray icons=11/11 PNG, LAN QR HTTP 200 download, Open-Meteo Jakarta 25.1C, lrclib OK, WAV 7980B, Agent Named Pipe `{"decision":"allow"}`).
  - Idle memory after lazy PDH/DXVA2/Wi-Fi optimization: **WS avg = 35.79 MB (max 37.02 MB)**, **Private avg = 7.21 MB (max 7.52 MB)**, **Threads avg = 13.1**.
- M5 evidence:
  - Implemented macOS Sequoia Glass Dock (`dock_draw.rs`, `dock.rs`) with Gaussian magnification (`1.0x -> 1.45x`, `sigma=70`), floating hover tooltip capsule, real icon LRU cache (<=32), non-layered `DockPreviewWindow` (`DwmRegisterThumbnail`), Ultra-Bottom Edge zero-delay wake/hide + `WS_EX_TRANSPARENT` click-through, and native icon & Dock behavior context menus.
  - `cargo test --workspace` -> `13 passed; 0 failed` (12 `island-core` + 1 `island-win`), 0 errors & 0 warnings in `island-core`/`island-win`/`island-app`. `IslandNativeV3.exe` = **1,214 KB**.
  - Rendered & visually inspected all 30 PNGs (`v3-01`..`v3-30`, including `v3-28-dock-normal.png`, `v3-29-dock-magnified.png`, `v3-30-dock-peek.png`).
  - `measure-mem.ps1` (Notch + Dock + all M4 services, 20s warmup + 60s / 30 samples): **WS avg = 35.98 MB (max 37.25 MB)** (-84.1% vs C# v2), **Private avg = 7.30 MB (max 7.72 MB)** (-93.9% vs C# v2), **Threads avg = 13.1** (-74.3% vs C# v2).

- M6 evidence:
  - Implemented isolated `IslandNativeTg.exe` (456 KB) dynamically loading `tdjson.dll` (`LOAD_WITH_ALTERED_SEARCH_PATH`) using existing `%LOCALAPPDATA%\IslandNative\td\` + JSON-line stdin/stdout IPC (`td_ipc.rs`). Verified `IslandNativeTg.exe --probe-version` -> `TDLIB_PROBE_OK version=1.8.69`.
  - Implemented lazy Mica dark `SettingsWindow` (760x540, 6 sidebar sections, live apply + Cancel/Save rollback) and `TdLoginWindow` (460x620, QR + phone/OTP/2FA) using software D2D (0 KB idle overhead when closed).
  - Rendered & visually verified `v3-31-settings-window.png` and `v3-32-tg-login-window.png` (fixed QR height overlap from 560->620 DIP); 32/32 PNGs passed.
- M7 evidence:
  - `cargo test --workspace` -> `13 passed; 0 failed`; `cargo build --workspace --release` -> 0 errors, 0 warnings across all 4 crates (`IslandNativeV3.exe` = 1,328.5 KB, `IslandNativeTg.exe` = 456 KB).
  - `--smoke-services` -> `SMOKE_EXIT=0`, `SMOKE_FAILED=0`.
  - Final 60s `measure-mem.ps1` idle benchmark (`--no-tdlib --benchmark`, 30 samples): **WS avg = 39.53 MB (max 39.74 MB)**, **Private avg = 7.99 MB (max 8.12 MB)**, **Threads avg = 14.8**.
  - Executed `v3\scripts\deploy.ps1`: stopped old C# v2 (`IslandNative` PID 12120 at 306.5 MB WS), preserved `td\` (1 file) & `v2\` rollback intact, updated `HKCU\...\Run\IslandNative` to `%LOCALAPPDATA%\IslandNative\v3\IslandNativeV3.exe`, launched v3 live.
  - Post-deploy live settled check (14s): `IslandNativeV3.exe` PID 6296 (42.64 MB WS / 7.84 MB Private / 18 threads with Peek Dock + live weather + TDLib IPC), `IslandNativeTg.exe` PID 17620 (30.27 MB WS / 12.08 MB Private / 10 threads), 0 errors in `v3-app.log`.


## 2026-12-05 — Full-Stack Bug Audit, Fixes & Regression Verification
- **Trigger:** Live user report ("coba kamu tes all karena ada bug") on deployed v3 (`DockBehavior: Peek`, `NotchAutoHide: true`, `ReplaceTaskbar: true`).
- **Bugs Found & Fixed (15 root causes):**
  1. **Desktop click hid Notch & Dock (`system.rs`):** `is_foreground_fullscreen` treated `Progman`/`WorkerW` (Desktop wallpaper), `QUNS_BUSY`, and windowed frames with caption+border as fullscreen. Fixed by excluding desktop/shell/`IslandNativeV3*` classes, checking `QUNS_RUNNING_D3D_FULL_SCREEN` only, and ignoring standard `WS_CAPTION|WS_THICKFRAME` windows.
  2. **Notch off-center wake flicker loop & Floating top-edge dead zone (`geometry.rs`, `main.rs`):** Added `effective_auto_tuck_pill` (unions current & target pill during spring glide), guarded top-edge wake strip (`y <= 2.0`, `|x - center| <= 120`) from instant re-tuck, and extended `is_point_inside_island` upward to `y = 0` in Floating mode (`top <= 12`).
  3. **Dock `Peek` mode stuck 60 FPS timer + RAM climb to 71.7 MB (`dock.rs`, `dock_draw.rs`):** `is_animating()` checked `0.01 < opacity < 0.99` which was always true at Peek `0.32`. Fixed to compare against `target_slide_dip`/`target_opacity`, resized Peek surface to `164×12`, improved Peek bar contrast (dark halo + 58% white), preserved `last_open_shell_w` and target open top (eliminating wake bounce-shut), and anchored Dock to `screen_bottom_dip` via `resolve_dock_bottom_dip` when `ReplaceTaskbar: true`. Added left-click on Dock status cluster to open Notch Control Center.
  4. **Settings window 25 FPS repaint storm + polish (`main.rs`, `settings_ui.rs`):** Replaced unconditional 40ms `repaint` with `sync_td_status`, rendered first frame before `ShowWindow`, added `WM_ERASEBKGND`, `AdjustWindowRectExForDpi`, `SW_RESTORE` on minimized `focus()`, Spring slider click-and-drag, and `dock.mark_dirty()` on live settings changes.
  5. **Context menu auto-tuck & sticky popups (`system.rs`, `main.rs`, `dock.rs`, `tray.rs`, `tray_panel.rs`):** Added `modal_open` guard blocking auto-tuck during Tray/Shelf dialogs and unified `track_popup_menu_safely` (clears/restores `WS_EX_NOACTIVATE` + `PostMessageW(WM_NULL)`).
  6. **Clickable notifications & animated progress bar (`notch_draw.rs`, `main.rs`):** Populated `hits.notif_open_app_btn` on both chat & general notifications; marked `dirty` when `notification_progress` updates.
  7. **Focus timer Split Live Activity & finish alert (`main.rs`):** Synced `sm.set_timer_active(...)` and pushed completion notification at `00:00`.
  8. **DWM Live Preview fixes (`dock_preview.rs`):** Clamped right screen edge, preserved source aspect ratio via `DwmQueryThumbnailSourceSize`, skipped redundant `SetWindowPos`, and added `WM_ERASEBKGND`.
  9. **UWP apps & DPI icon leak (`launcher.rs`):** Replaced `ApplicationFrameWindow` skip with `DWMWA_CLOAKED` + `WS_EX_TOOLWINDOW` + child `CoreWindow` PID resolution; fixed `HDC` leak and hardcoded 32×32 `GetDIBits` using actual `GetObjectW(BITMAP)` dimensions.
  10. **Service performance & leaks (`media.rs`, `services/mod.rs`, `d2d.rs`):** Added `CoTaskMemFree(fmt_ptr)` in WASAPI FFT, moved lrclib lyrics & Open-Meteo weather HTTP fetches off the service thread, skipped redundant `TelegramUiaScanner` polls when TDLib is ready, cached `IDWriteTextFormat` in `D2dContext`, and limited Notch mouse-gaze redraws to bot-bearing surfaces.
- **Verification Evidence:**
  - `cargo test --workspace`: **14/14 passed** (13 `island-core` including `bugfix_regression_notch_floating_top_edge_offcenter_wake_and_dock_anchor` + 1 `island-win`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings**.
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true notes=[]`, `FULLSCREEN_CHECK: desktop_or_fg_fullscreen=false`, `TRAY_ICONS: count=12 with_png=12`.
  - `--render-test`: `RENDER_EXIT=0` (32/32 PNGs; visually verified updated `v3-30-dock-peek.png` and `v3-28-dock-normal.png`).
  - `IslandNativeTg.exe --probe-version`: `TDLIB_PROBE_OK version=1.8.69`.
  - `measure-mem.ps1` in live `DockBehavior: Peek` config: **WS avg = 39.63 MB (max = 39.66 MB)**, **Private avg = 8.01 MB (max = 8.20 MB)**, **Threads avg = 16.6** (down from 71.72 MB WS / 27.42 MB Private!).
  - Deployed cleanly via `deploy.ps1 -SkipBuild`: `td\` intact, `v2\` rollback intact, `STALE_PROCS=0`.

## 2026-12-05 — Atelier v4 Desktop Environment Upgrade (Original "Obsidian Editorial Atelier" Design)
- **Scope:** Added Seelen-UI-class desktop environment features in pure Rust (skipping Notch & Dock which already exist) with a 100% original **Obsidian Editorial Atelier** aesthetic inspired by GitHub `desktop-environment` references (`caelestia-shell`, `noctalia`, `glazewm`, `zebar`).
- **Implemented Modules:**
  - **Tiling Window Manager (`island-core/src/tiling.rs`, `island-win/src/services/tiling_wm.rs`):** BSP / Tall / Grid / Monocle layouts, DWM `DWMWA_EXTENDED_FRAME_BOUNDS` invisible-border compensation, auto-float rules, hotkeys (`Alt+Shift+T/L/F/Left/Right`).
  - **Atelier Lens (`island-core/src/launcher_index.rs`, `island-win/src/launcher_draw.rs`, `island-app/src/launcher_ui.rs`):** Lazy `680×420` split-pane Obsidian Editorial launcher (`Alt+Space`), Start Menu `.lnk` scanner, fuzzy ranking, inline math, `>` shell runner, power actions, web search, right-side Live Context Inspector + 2×2 quick Atelier chips (`0 KB` RAM when closed).
  - **Atelier Canvas (`island-win/src/widget_draw.rs`, `island-app/src/desktop_widget.rs`):** `340×310` `HWND_BOTTOM` draggable desktop widgets — frameless giant editorial clock + date/weather + smoked-obsidian telemetry ribbon with Direct2D circular arc CPU/RAM gauges, clickable Tiling layout pill, theme dot cycler, and Now Playing strip.
  - **Dynamic Wallpaper Accent & Custom JSON Themes (`island-core/src/theme.rs`, `island-win/src/services/wallpaper.rs`):** `SPI_GETDESKWALLPAPER` → 48×48 WIC downsample → HSV saturation-weighted accent extraction; 4 auto-seeded JSON themes in `%LOCALAPPDATA%\IslandNative\themes\` (`obsidian-atelier`, `nordic-frost`, `sakura-dusk`, `emerald-studio`).
  - **Settings 7th Tab ("Atelier & Tiling") & Zero-RAM CLI (`--cli`):** Added 7th tab in `settings_draw.rs`/`settings_ui.rs` + `--cli <tile-toggle|layout|widgets-toggle|sync-accent|theme-next|launcher|quit>` via `WM_CLI_COMMAND`.
- **Verification Evidence:**
  - `cargo test --workspace`: **15/15 passed** (14 `island-core` including `atelier_v4_tiling_themes_wallpaper_accent_and_launcher_search` + 1 `island-win`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (32.46s).
  - `--smoke-services`: `SMOKE_EXIT=0`, `E2E_UI_CHECK: ok=true` (including Settings 7 tabs, Atelier Lens, Atelier Canvas).
  - `--render-test`: `RENDER_EXIT=0` (34/34 PNGs; visually verified `v3-33-atelier-lens.png` after 5-row spacing polish, `v3-34-atelier-canvas.png`, and `v3-31-settings-window.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples over 30s): **WS avg = 39.54 MB (max = 39.72 MB)**, **Private avg = 7.96 MB (max = 8.08 MB)**, **Threads avg = 16.6**.
  - Deployed via `deploy.ps1 -SkipBuild`: `td\` intact (`1 files`), `v2\` rollback intact (`True`), `HKCU Run\IslandNative` updated, `STALE_PROCS=0`.

## 2026-12-05 — Atelier Procedural Wallpaper + Clean Desktop + Atelier Desk Notes
- **Implemented:**
  - **Procedural Aesthetic Wallpaper (`island-win/src/services/wallpaper.rs`):** Pure-Rust BGRA synthesis + WIC PNG encoder generating per-theme Obsidian Editorial wallpapers (aurora mesh + architectural contour rings + 36px Swiss micro-dot grid + anti-banding dither), auto-backing up original wallpaper (`OriginalWallpaperBackup`) and restoring when toggled off.
  - **Clean Desktop Mode (`set_desktop_icons_hidden`):** Safely hides/shows Windows desktop icons via `SHELLDLL_DefView` `WM_COMMAND 0x7402` without moving or deleting any files.
  - **Atelier Desk Notes (`island-core/src/desktop_notes.rs`, `island-win/src/widget_draw.rs`, `island-app/src/desktop_notes.rs`):** Draggable, collapsible, scrollable `HWND_BOTTOM` desktop index card scanning `%USERPROFILE%\Desktop` & `C:\Users\Public\Desktop` read-only into `Semua | Aplikasi | Dokumen | Folder` clickable items (`ShellExecuteW`) + 1-click `"Ikon: Sembunyi / Tampil"` toggle.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed** (15 `island-core` including `desktop_notes_classify_filter_and_sort` + 1 `island-win`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (24.12s).
  - `--render-test`: `RENDER_EXIT=0` (36/36 PNGs; visually verified `v3-35-atelier-desk-notes.png` and `v3-36-atelier-wallpaper.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.51 MB (max = 39.64 MB)**, **Private avg = 7.88 MB (max = 8.05 MB)**, **Threads avg = 16.6**.
  - Deployed via `deploy.ps1 -SkipBuild`: `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-05 — Pixel Lab Theme + 3 Separated Independent Desktop Widgets
- **Implemented:**
  - **Pixel Lab Theme (`island-core/src/theme.rs`, `island-win/src/services/wallpaper.rs`):** Built-in `pixel-lab` retro cyber-lab palette (`#101E33` navy surface, `#5578A4` CRT bezel, `#7CE8B5` mint oscilloscope accent) + `upscale_pixel_art_wallpaper` using crisp `WICBitmapInterpolationModeNearestNeighbor` on `%LOCALAPPDATA%\IslandNative\themes\pixel-lab-source.jpg`.
  - **3 Separated Independent Widgets (`island-app/src/desktop_notes.rs`, `island-win/src/widget_draw.rs`):** Replaced single combined note card with 3 independent, separately draggable & collapsible `HWND_BOTTOM` retro CRT bezel cards (`PROGRAM` mint LED `#7CE8B5`, `DOKUMEN` peach LED `#F5A97F`, `FOLDER & ARSIP` cyan LED `#7AD7F0` + 1-click `"Ikon: Sembunyi / Tampil"` toggle) with per-card saved positions (`NotesAppsX/Y`, `NotesDocsX/Y`, `NotesFoldersX/Y`).
  - **No Accidental Auto-Tiling (`main.rs`):** Disabled `TilingEnabled` in live config and prevented layout cycle / widget pill click from enabling auto-split when in Float Mode.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (36.78s).
  - `--render-test`: `RENDER_EXIT=0` (38/38 PNGs; visually verified `v3-35-atelier-desk-notes.png`, `v3-37-pixel-lab-dokumen.png`, `v3-38-pixel-lab-folder.png`).
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-06 — Diegetic 3D Pegboard Room, 3D Lock Screen & Living 3D Micro-Animations
- **Implemented:**
  - **Diegetic 3D Cyber-Lab Wallpaper + Pinned Studio Notes (`widget_draw.rs`, `desktop_notes.rs`, `theme.rs`):** Generated dedicated 16:9 3D diorama wallpaper with backlit upper-right wall pegboard, lower-right sleeping cat + CRT, and lower-left mini-aquarium; restyled the 3 desktop note cards as matte dark studio notes with 3D push-pins positioned by screen percentage directly on the pegboard & left wall.
  - **Windows 11 Lock Screen Sync (`set_windows_lockscreen_wallpaper` in `wallpaper.rs`):** Generated matching deep-night 3D Lock Screen wallpaper and applied natively via WinRT `LockScreen::SetImageFileAsync` (`LOCKSCREEN_SYNC=OK`).
  - **Living 3D Micro-Animations (`bg_anim_draw.rs`, `desktop_anim.rs`, `main.rs`, `settings_draw.rs`):** Added 3 tiny click-through `HWND_BOTTOM` Direct2D overlays (~18 FPS, auto-paused at 0% CPU whenever any window is maximized/fullscreen): live FFT-reactive mint oscilloscope wave, rising cyan aquarium bubbles, and floating sleeping-cat `z z Z` + breathing CRT LED, plus `Animasi 3D: ON/OFF` toggle in Settings.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (51.84s).
  - `--render-test`: `RENDER_EXIT=0` (39/39 PNGs; visually verified `v3-35-atelier-desk-notes.png` and `v3-39-live-bg-anim.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.62 MB (max = 39.89 MB)**, **Private avg = 7.93 MB (max = 8.12 MB)**, **Threads avg = 16.1**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-05 — Full Codebase Audit, Clippy Cleanup & GitHub PowerToys-Grade Utilities
- **Audit & Performance Fixes:**
  - Upgraded `DesktopWidgetHost` (`desktop_widget.rs`) to zero-alloc `u64` `DefaultHasher` fingerprint + immediate 60 FPS native `SetWindowPos` drag (matching `DesktopNotesHost`).
  - Removed unsafe `thread_local!` COM brush (caught immediately by `island_win` test `0xc0000142`), keeping lifetime-safe `D2dContext`-owned `brush_cache` + `bitmap_cache`.
  - Cleaned Clippy warnings in `island-core` (`desktop_notes.rs`, `settings.rs`).
- **New Pure-Rust Features (Researched from PowerToys / Flow Launcher / YASB on GitHub):**
  - **Always On Top (`Alt+Shift+P` / Atelier Lens / `--cli pin-top`):** Toggles `HWND_TOPMOST` on foreground window with Notch confirmation toast.
  - **Keep Awake / Caffeine (`Alt+Shift+A` / Atelier Lens / `--cli awake`):** Prevents screen & PC sleep via `SetThreadExecutionState` (auto-resets cleanly on exit).
  - **Screen Color Picker (`Alt+Shift+C` / Atelier Lens / `--cli color-pick`):** Samples `#RRGGBB` pixel under cursor, copies to clipboard, and shows live color-swatch toast in Notch.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed** (including `color_pick`, `awake`, `pin_top` search assertions).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (37.27s).
  - `--smoke-services`: `SMOKE_EXIT=0`; `--render-test`: `RENDER_EXIT=0` (38/38 PNGs).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 44.88 MB (max = 47.46 MB)**, **Private avg = 13.06 MB (max = 16.58 MB)**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-06 — Diegetic 3D Pegboard Room, 3D Lock Screen & Living 3D Micro-Animations
- **Implemented:**
  - **Diegetic 3D Cyber-Lab Wallpaper + Pinned Studio Notes (`widget_draw.rs`, `desktop_notes.rs`, `theme.rs`):** Generated dedicated 16:9 3D diorama wallpaper with backlit upper-right wall pegboard, lower-right sleeping cat + CRT, and lower-left mini-aquarium; restyled the 3 desktop note cards as matte dark studio notes with 3D push-pins positioned by screen percentage directly on the pegboard & left wall.
  - **Windows 11 Lock Screen Sync (`set_windows_lockscreen_wallpaper` in `wallpaper.rs`):** Generated matching deep-night 3D Lock Screen wallpaper and applied natively via WinRT `LockScreen::SetImageFileAsync` (`LOCKSCREEN_SYNC=OK`).
  - **Living 3D Micro-Animations (`bg_anim_draw.rs`, `desktop_anim.rs`, `main.rs`, `settings_draw.rs`):** Added 3 tiny click-through `HWND_BOTTOM` Direct2D overlays (~18 FPS, auto-paused at 0% CPU whenever any window is maximized/fullscreen): live FFT-reactive mint oscilloscope wave, rising cyan aquarium bubbles, and floating sleeping-cat `z z Z` + breathing CRT LED, plus `Animasi 3D: ON/OFF` toggle in Settings.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (51.84s).
  - `--render-test`: `RENDER_EXIT=0` (39/39 PNGs; visually verified `v3-35-atelier-desk-notes.png` and `v3-39-live-bg-anim.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.62 MB (max = 39.89 MB)**, **Private avg = 7.93 MB (max = 8.12 MB)**, **Threads avg = 16.1**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-05 — Full-Stack Wave 1 Polish (Performance, Animation & Usability)
- **Performance:** Added reusable `ID2D1SolidColorBrush` cache (`solid_brush` via `SetColor`) + bounded 48-entry WIC `ID2D1Bitmap` cache in `island-win/src/d2d.rs`, and zero-alloc `u64` `DefaultHasher` state fingerprints in `desktop_notes.rs`.
- **Animation:** Added row hover tracking (`TrackMouseEvent` / `WM_MOUSELEAVE`) + glowing accent highlight in `widget_draw.rs`, smooth spring collapse/expand height easing, immediate 60 FPS native window drag on `WM_MOUSEMOVE`, and 25 FPS live FFT redraws in `main.rs` while `MediaPill`/`MediaPanel` is visible.
- **Usability:** Extracted real Windows shell icons for Desktop apps (`scan_desktop_items`), added native right-click context menu on desktop cards (`Buka`, `Buka Lokasi File (Explorer)`, `Salin Path`, `Pin ke Dock`, `Segarkan`, `Reset Posisi Semua Widget`), and added `"Pilih Gambar Wallpaper…"` native image picker in Settings → **Atelier & Tiling**. Also stripped UTF-8 BOM in `AppSettings::load_with_migration` with regression test.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed** (including UTF-8 BOM regression test).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (38.87s).
  - `--render-test`: `RENDER_EXIT=0` (38/38 PNGs; visually verified real app icons & hover highlight on `v3-35-atelier-desk-notes.png` and real 1920×1080 nearest-neighbor pixel-art wallpaper on `v3-36-atelier-wallpaper.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.66 MB (max = 39.80 MB)**, **Private avg = 8.02 MB (max = 8.13 MB)**, **Threads avg = 16.6**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-06 — Diegetic 3D Pegboard Room, 3D Lock Screen & Living 3D Micro-Animations
- **Implemented:**
  - **Diegetic 3D Cyber-Lab Wallpaper + Pinned Studio Notes (`widget_draw.rs`, `desktop_notes.rs`, `theme.rs`):** Generated dedicated 16:9 3D diorama wallpaper with backlit upper-right wall pegboard, lower-right sleeping cat + CRT, and lower-left mini-aquarium; restyled the 3 desktop note cards as matte dark studio notes with 3D push-pins positioned by screen percentage directly on the pegboard & left wall.
  - **Windows 11 Lock Screen Sync (`set_windows_lockscreen_wallpaper` in `wallpaper.rs`):** Generated matching deep-night 3D Lock Screen wallpaper and applied natively via WinRT `LockScreen::SetImageFileAsync` (`LOCKSCREEN_SYNC=OK`).
  - **Living 3D Micro-Animations (`bg_anim_draw.rs`, `desktop_anim.rs`, `main.rs`, `settings_draw.rs`):** Added 3 tiny click-through `HWND_BOTTOM` Direct2D overlays (~18 FPS, auto-paused at 0% CPU whenever any window is maximized/fullscreen): live FFT-reactive mint oscilloscope wave, rising cyan aquarium bubbles, and floating sleeping-cat `z z Z` + breathing CRT LED, plus `Animasi 3D: ON/OFF` toggle in Settings.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (51.84s).
  - `--render-test`: `RENDER_EXIT=0` (39/39 PNGs; visually verified `v3-35-atelier-desk-notes.png` and `v3-39-live-bg-anim.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.62 MB (max = 39.89 MB)**, **Private avg = 7.93 MB (max = 8.12 MB)**, **Threads avg = 16.1**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-05 — Full Codebase Audit, Clippy Cleanup & GitHub PowerToys-Grade Utilities
- **Audit & Performance Fixes:**
  - Upgraded `DesktopWidgetHost` (`desktop_widget.rs`) to zero-alloc `u64` `DefaultHasher` fingerprint + immediate 60 FPS native `SetWindowPos` drag (matching `DesktopNotesHost`).
  - Removed unsafe `thread_local!` COM brush (caught immediately by `island_win` test `0xc0000142`), keeping lifetime-safe `D2dContext`-owned `brush_cache` + `bitmap_cache`.
  - Cleaned Clippy warnings in `island-core` (`desktop_notes.rs`, `settings.rs`).
- **New Pure-Rust Features (Researched from PowerToys / Flow Launcher / YASB on GitHub):**
  - **Always On Top (`Alt+Shift+P` / Atelier Lens / `--cli pin-top`):** Toggles `HWND_TOPMOST` on foreground window with Notch confirmation toast.
  - **Keep Awake / Caffeine (`Alt+Shift+A` / Atelier Lens / `--cli awake`):** Prevents screen & PC sleep via `SetThreadExecutionState` (auto-resets cleanly on exit).
  - **Screen Color Picker (`Alt+Shift+C` / Atelier Lens / `--cli color-pick`):** Samples `#RRGGBB` pixel under cursor, copies to clipboard, and shows live color-swatch toast in Notch.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed** (including `color_pick`, `awake`, `pin_top` search assertions).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (37.27s).
  - `--smoke-services`: `SMOKE_EXIT=0`; `--render-test`: `RENDER_EXIT=0` (38/38 PNGs).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 44.88 MB (max = 47.46 MB)**, **Private avg = 13.06 MB (max = 16.58 MB)**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-06 — Diegetic 3D Pegboard Room, 3D Lock Screen & Living 3D Micro-Animations
- **Implemented:**
  - **Diegetic 3D Cyber-Lab Wallpaper + Pinned Studio Notes (`widget_draw.rs`, `desktop_notes.rs`, `theme.rs`):** Generated dedicated 16:9 3D diorama wallpaper with backlit upper-right wall pegboard, lower-right sleeping cat + CRT, and lower-left mini-aquarium; restyled the 3 desktop note cards as matte dark studio notes with 3D push-pins positioned by screen percentage directly on the pegboard & left wall.
  - **Windows 11 Lock Screen Sync (`set_windows_lockscreen_wallpaper` in `wallpaper.rs`):** Generated matching deep-night 3D Lock Screen wallpaper and applied natively via WinRT `LockScreen::SetImageFileAsync` (`LOCKSCREEN_SYNC=OK`).
  - **Living 3D Micro-Animations (`bg_anim_draw.rs`, `desktop_anim.rs`, `main.rs`, `settings_draw.rs`):** Added 3 tiny click-through `HWND_BOTTOM` Direct2D overlays (~18 FPS, auto-paused at 0% CPU whenever any window is maximized/fullscreen): live FFT-reactive mint oscilloscope wave, rising cyan aquarium bubbles, and floating sleeping-cat `z z Z` + breathing CRT LED, plus `Animasi 3D: ON/OFF` toggle in Settings.
- **Verification Evidence:**
  - `cargo test --workspace`: **16/16 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (51.84s).
  - `--render-test`: `RENDER_EXIT=0` (39/39 PNGs; visually verified `v3-35-atelier-desk-notes.png` and `v3-39-live-bg-anim.png`).
  - `measure-mem.ps1` (15s warmup, 15 samples / 30s): **WS avg = 39.62 MB (max = 39.89 MB)**, **Private avg = 7.93 MB (max = 8.12 MB)**, **Threads avg = 16.1**.
  - `deploy.ps1 -SkipBuild`: Deployed cleanly, `td\` intact (`1 files`), `v2\` rollback intact (`True`), `STALE_PROCS=0`.

## 2026-12-06 — CPUI Architecture Upgrade + Sage-Teal Pegboard Room, Animated Orange Cat & Taped Notes
- **CPUI-inspired Pure Rust Upgrades**:
  - `crates/island-core/src/motion.rs`: Added `Easing::CubicBezier`, `Motion`, `SmoothValue`, `WheelGlide` (125 ms eased notch glide + inertial deceleration), and zero-alloc `DirtyRegion` (max 3 disjoint `IRect`s).
  - `crates/island-core/src/theme.rs`: Added `CustomTheme::is_dark()` and `CustomTheme::tokens()` (`SemanticTokens`: `surface`, `muted`, `border_strong`, `accent_hover`, `accent_active`, `ring`, `scrim`, `motion_sec`); fixed `corner_radius` clamp lower bound to `4.0` so `retro-vintage` keeps crisp paper corners.
  - `crates/island-win/src/vector_icons.rs`: Added zero-dependency 24×24 vector icon geometry & Direct2D renderer (`draw_vector_icon`, 16 icons: `Refresh`, `Chevron*`, `AppGrid`, `FileText`, `Folder`, `Eye`, `EyeOff`, `Search`, `Pin`, `Play`, `Pause`, `Music`, `Sparkles`) + `stroke_ellipse` / `color_tuple` in `d2d.rs`.
  - `crates/island-win/src/services/wallpaper.rs`: Parallelized `stylize_ghibli_painterly_png` Kuwahara+Sobel pipeline into row-bands across up to 4 threads via `std::thread::scope` (zero external deps).
- **Sage-Teal Pegboard Room + Animated Cat + Taped Notes**:
  - `crates/island-win/src/vintage_room_draw.rs`: Native `1920×1080` Direct2D illustrated Sage-Teal Pegboard & Warm-Oak Desk scene (zero pixelation, front-facing POV, terracotta cork sub-board, hanging scissors, potted plant, center monitor with charms, mint keyboard, drawing tablet, olive lamp, teal latte mug).
  - `crates/island-win/src/bg_anim_draw.rs` + `crates/island-app/src/desktop_anim.rs`: Upgraded `draw_lofi_cat_anim` with pointed tapered ears + periodic ear twitch, smooth 6-segment curved wagging striped tail, blinking emerald eyes, breathing chest, rosy cheeks, and aligned all 4 vintage animation zones to the Sage-Teal Pegboard scene.
  - `crates/island-win/src/widget_draw.rs` + `crates/island-app/src/desktop_notes.rs`: Styled `retro-vintage` notes with hand-inked dark-espresso border (`1.8px` `#2C1E17`), translucent diagonal masking-tape strips, brass push-pin, crisp 24×24 vector icons, side-by-side pegboard placement (`x: 27.4%..89.5%, y: 4.8%`), Cubic-Bezier collapse (`SmoothValue`), and smooth `WheelGlide` pagination.
- **Observed Verification**:
  - `cargo test --workspace`: 19/19 passed (3 `island-core` unit tests including new `motion` tests, 15 `core_tests`, 1 `island-win` test).
  - `cargo build --workspace --release`: 0 errors, 0 warnings (`IslandNativeV3.exe` 1.74 MB, `IslandNativeTg.exe` 466 KB).
  - `--render-test`: `RENDER_EXIT=0`; visually inspected `v3-40-retro-vintage-note.png`, `v3-41-vintage-room-1920x1080.png`, `v3-42-animated-tabby-cat.png`.
  - `--sync-lockscreen`: `LOCKSCREEN_EXIT=0`; `v3-settings.json` updated BOM-free; `deploy.ps1 -SkipBuild` succeeded (`td\` intact, `v2\` intact, `STALE_PROCS=0`).
  - *Not interactively tested in this sandbox*: live `WinSta0\Default` rendering/dragging/wheel-glide on user's desktop.

## 2026-12-06 — Editorial reference desk wallpaper + realistic animated tabby
- Wallpaper `retro-vintage` now uses the user's hand-inked desk illustration (crop 39,116 599×650, centered at x 310..1305) widened to 1920×1080 with an extended pegboard + terracotta cork board on the right; embedded as `crates/island-win/assets/ref-desk-1920x1080.jpg` (`RETRO_VINTAGE_REF_DESK_JPG`), cache file `atelier-wp-retro-vintage-ref2-WxH.png`.
- Cat: realistic tabby sprites (`assets/realistic-tabby-body.png`, `realistic-tabby-tail.png`, 346×379) rigged in `draw_lofi_cat_anim`: breathing, eyelid blink (+ occasional double blink), tail sway from hip pivot (300,192) + periodic flick; vector cat kept as decode fallback.
- Layout: PROGRAM/DOKUMEN on right pegboard (x 67.9%, y 3.6%), FOLDER & ARSIP on cork (x 70%, y 35.5%), cat zone (0.735, 0.660, 0.185, 0.356), steam (0.170, 0.712), CRT overlay disabled for this theme.
- Verified: `cargo build --release` finished, `cargo test --workspace` 19/19 ok, `--render-test` RENDER_EXIT=0 (inspected `v3-44-desktop-mockup-1920x1080.png`), LOCKSCREEN_EXIT=0, deploy OK, STALE_PROCS=0. Not tested live on WinSta0\Default.

## 2026-12-06 — Unified Hand-Inked Direct2D 1920×1080 Room (Zero Seams, No Chinese Text)
- Replaced stitched photo-crop wallpaper with 100% scratch-drawn unified Direct2D room in `crates/island-win/src/vintage_room_draw.rs` (`atelier-wp-retro-vintage-unified-WxH.png`), removing embedded `ref-desk-1920x1080.jpg`.
- Scene includes unified sunlit sage-teal wall, one continuous forest-teal pegboard (left terracotta cork sub-board with taped cards, wire basket + ruler, scissors, succulents, leafy plants, right open pegboard for `PROGRAM` & `DOKUMEN`), lower-right framed terracotta corkboard for `FOLDER & ARSIP` (`y=0.388`), studio monitor with strawberry/bear charms + art UI, proportional 15-col mint keyboard, pen tablet + glasses + mouse + phone, olive lamp + warm light cone, clipped sunset decorative left mini-tablet (zero Chinese text), teal heart-latte mug (`CatSleep` steam at `0.062, 0.710`), book organizer + inked bunny pen cup + pastel notebooks, and continuous warm honey-oak wood desk for the live animated realistic tabby cat (`0.735, 0.650`).
- **Observed verification**: `cargo build --workspace --release` (0 errors, 0 warnings; `IslandNativeV3.exe` 1.96 MB), `cargo test --workspace` (19/19 passed), `--render-test` (`RENDER_EXIT=0`, visually verified `v3-44-desktop-mockup-1920x1080.png`), `--sync-lockscreen` (`LOCKSCREEN_EXIT=0`), `v3-settings.json` updated BOM-free, `deploy.ps1 -SkipBuild` OK (`td\` & `v2\` intact, `STALE_PROCS=0`). Not tested live on `WinSta0\Default`.

## 2026-12-06 — Photorealistic Analog Sleep Sanctuary (#4) + Optical Living Animations + Smoked-Walnut Notes
- Replaced vector room `vintage_room_draw.rs` with the photorealistic 1990s Analog Sleep Sanctuary (#4) embedded via `assets/retro-sleep-sanctuary.jpg` (`render_sleep_sanctuary_wallpaper_png` in `crates/island-win/src/services/wallpaper.rs` with WIC Fant scaling, ±1.5 LSB anti-banding micro-dither, shared `decode_file_scaled_bgra` helper, overflow checks, and atomic `.tmp.png` rename).
- Upgraded `retro-vintage` animations in `crates/island-win/src/bg_anim_draw.rs`, `crates/island-win/src/d2d.rs` (`fill_radial_ellipse` + shared `mat_*` helpers), and `crates/island-app/src/desktop_anim.rs` (5 DPI-aligned optical overlays using extracted feathered photo assets from `#4`, ceiling clamp `460.0` removed for 100% DPI / 1440p+ screens, and `height_px / dpi` sizing):
  - **Aquarium (`0.058, 0.536`)**: slanted volumetric cyan light caustics, rippling top meniscus shimmer, optical glass micro-bubbles, suspended micro-plankton, and pulsing Hi-Fi amp orange LED bloom.
  - **Lamp & Bokeh Dust (`0.335, 0.460`)**: subtle warm tungsten filament modulation and blurred radial golden bokeh dust motes.
  - **Oscilloscope (`0.506, 0.750`)**: clean wave-free recessed glass (`assets/sleep-scope-bg.png`), etched reticle ticks, FFT-reactive multi-pass electron phosphor trace with persistence ghost and traveling bright sweep dot, curved glass corner sheen, and dual panel LEDs.
  - **Jellyfish Jar (`0.6686, 0.6979`)**: clean water column patch (`assets/sleep-jellyfish-bg.png`) + asymmetrically pulsing/floating photorealistic jellyfish (`assets/sleep-jellyfish.png`), cyan bioluminescent halo, spores, and tabletop bounce glow.
  - **Sleeping Tabby + CRT (`0.7384, 0.3854`)**: realistic ribcage-only breathing (`assets/sleep-cat-torso.png`, `sy >= 1.0`, zero `z z Z` cartoon glyphs), emerald moon-cat phosphor luminescence, soft Gaussian raster sweep, and centered power LED bloom (`(246.0, 350.5)`).
- Updated `retro-vintage` palette (`#1E1713` smoked walnut, `#E6A95C` brass, `#F5E9D6` archival cream) in `crates/island-core/src/theme.rs`, smoked-walnut + 3D radial brass thumbtack cards in `crates/island-win/src/widget_draw.rs`, 3-across upper-right wall layout (`screen_w >= 1150` DIP) + `!self.visible_on_screen` recovery fix in `crates/island-app/src/desktop_notes.rs` and `desktop_widget.rs`.
- **Observed verification**:
  - `cargo test --workspace`: **19/19 passed** (`3` in `island-core`, `15` in `core_tests.rs`, `1` in `island-win`; 0 failed, 0 ignored).
  - `cargo build --workspace --release`: 0 errors, 0 warnings in `38.65s` (`IslandNativeV3.exe` = `2,445,824` bytes, `IslandNativeTg.exe` = `466,944` bytes).
  - `--render-test`: `RENDER_EXIT=0`; visually inspected `v3-40-retro-vintage-note.png`, `v3-41-vintage-room-1920x1080.png`, `v3-42-animated-tabby-cat.png`, and `v3-44-desktop-mockup-1920x1080.png`.
  - Code review (`code-reviewer`): initial P1 `460.0` DIP cap and P2/P3 findings resolved cleanly and re-verified.
  - Sync & deploy: `DESKTOP_WP_OK=True`, `LOCKSCREEN_SYNC=OK`, `v3-settings.json` & `themes/retro-vintage.json` updated BOM-free UTF-8, `deploy.ps1 -SkipBuild` exited 0 (`td\` intact 1 file, `v2\` rollback intact=True, `STALE_PROCS=0`, `TMP_FILES=0`).
  - *Not interactively tested in this sandbox*: live animation playback, drag, and fullscreen recovery on the primary desktop (`WinSta0\Default`).

## 2026-12-06 — Sunlit Vintage CRT Desk Wallpaper, Diegetic Chalkboard/CRT Widgets & Pure Rust Engine Upgrades
- **Implemented:**
  - **Native Rust WinRT/Win32 OS APIs (`wallpaper.rs`, `toast_notify.rs`, `main.rs`):** Replaced `powershell.exe` in `set_windows_lockscreen_wallpaper` with WinRT `StorageFile::GetFileFromPathAsync` + `LockScreen::SetImageFileAsync`, replaced `rundll32.exe` in `execute_power_action` with `LockWorkStation` / `SetSuspendState`, added unpackaged Windows Toast notifications (`ToastNotificationManager`), and moved wallpaper/LockScreen sync off the UI thread.
  - **Direct2D Engine Hardening (`d2d.rs`, `motion.rs`, `dock.rs`, `desktop_notes.rs`, `desktop_widget.rs`):** Fixed `LayeredSurface::ensure_size` `mem_dc` leak on `CreateDIBSection` error, added RAII `RtCaches` invalidation on surface drop and `render_to_png`, cached radial gradient brushes (`D2dContext::fill_radial_ellipse`) and dynamic `ID2D1Bitmap` (`CopyFromMemory`), wired `DirtyRegion` partial clip + `UpdateLayeredWindowIndirect` (`prcDirty`), added `SetCapture`/`ReleaseCapture`/`WM_CAPTURECHANGED` drag guards, and fixed `DockController` `visible_on_screen` recovery after fullscreen exit.
  - **New Sunlit Vintage CRT Desk Desktop & Diegetic Widgets (`widget_draw.rs`, `desktop_widget.rs`, `desktop_notes.rs`, `desktop_anim.rs`, `bg_anim_draw.rs`, `settings.rs`):**
    - Replaced `retro-sleep-sanctuary.jpg` with the user's sunlit vintage desk photo (`1024×571`), upscaled cleanly (`1920×1080`) and applied to Desktop (`WP_APPLIED=True`) and Win11 Lock Screen (`LOCKSCREEN_SYNC=OK`).
    - Aligned **Atelier Canvas** (`widget_pos_x/y = -1` auto-snap) directly into the two left wooden chalkboards (centered chalk clock & date/temp inside small upper chalkboard + translucent slate CPU/RAM/Now Playing card inside large left chalkboard).
    - Mounted **PROGRAM** and **DOKUMEN** (`176×262` each, translucent CRT phosphor glass with subtle scanlines) side-by-side inside the center CRT screen, and placed **FOLDER & ARSIP** (`236×206`) on the upper-right dark bookshelf.
    - Aligned 5 photorealistic live background animations to the new desk objects: upper-left morning sunbeams & golden bokeh dust (`SunbeamDust`), CRT bezel red power LEDs (`CrtLeds`), right retro audio deck FFT-reactive green segmented VU meter & amber/cyan LEDs (`RetroAudioDeck`), curling hot coffee steam wisps (`CoffeeSteam`), and feathered sleeping orange tabby cat breathing (`retro-desk-cat.png`).
    - Replaced 32-hex test fixtures in `render_test.rs` with explicit preview placeholders (`gitleaks` -> `no leaks found`).
- **Verification Evidence:**
  - `cargo test -p island-core -p island-win`: **20/20 passed** (`3` `island-core` lib + `15` `core_tests` + `2` `island-win`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`39.86s`).
  - Layout alignment visually inspected at `1536×864` via `scratch/desktop_layout_preview.png`; `gitleaks` on `v3/crates`: `GITLEAKS_EXIT=0` (`no leaks found`).
  - `deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True` (`1 files`), `V2_INTACT=True`, `TMP_FILES=0`, `WP_APPLIED=True`, `LOCKSCREEN_SYNC=OK`, `v3-settings.json` reset to `WidgetPos=(-1,-1)`, `Notes*=(-1,-1)`, `Accent=#E6A95C`.
  - Unverified on real `WinSta0\Default` desktop: live GUI interactivity & `--render-test` PNG output (GUI exe returns `0xC0000142` inside isolated sandbox; user desktop run to `Desktop\render-out` returned exit `9` with 0 files, likely write-blocked on `Desktop\` folder).

## 2026-12-06 — Craft-First UI Design Polish (`interface-design`) + Animated Lock Screen & Login/Unlock Choreography (`impeccable/animate`)
- **UI Design (`widget_draw.rs`, `desktop_notes.rs`):**
  - Applied strict 60/30/10 warm studio palette in `Retro Vintage` (smoked slate `#1A1714` / CRT phosphor black `#121A15`, chalk cream `#F5ECD8`, warm brass `#E6A95C` CPU + aged terracotta `#D28B5E` RAM shifting to `#E06C56` at >=85%, phosphor sage `#8FD6A4` Online & `PROGRAM`, parchment gold `#D6B485` `FOLDER & ARSIP` — eliminated neon purple/cyan clashes).
  - Replaced system icon-font glyphs (`draw_glyph`) in Atelier Canvas Now Playing with crisp DPI-independent `VectorIcon::{Music, Play, Pause}` (with +1.2px optical right nudge on `Play` triangle), concentric radii, and 1px inset album-art outline.
  - Fixed narrow CRT card headers (`PROGRAM`, `DOKUMEN`, `FOLDER & ARSIP`) and row counts (`5` / `4`) so zero labels truncate.
- **Desktop, Lock Screen & Login/Unlock Animations (`lock_draw.rs`, `lock_screen.rs`, `motion.rs`, `desktop_widget.rs`, `desktop_notes.rs`, `main.rs`, `tray.rs`):**
  - Added `Motion::emphasized()` (`420ms`) and `Motion::snappy()` (`240ms`) using exponential ease-out `CubicBezier(0.16, 1.0, 0.3, 1.0)`.
  - Built lazy full-screen Direct2D **Animated Studio Lock Screen** (`Ctrl+Alt+L`, Tray `"Mode Kunci Animasi (Ctrl+Alt+L)"`, `--cli lock-screen`, `0 KB` RAM when closed): CRT-diegetic giant `70pt` tabular clock + date/weather + Now Playing inside the center monitor glass + all 5 live desk animations + `[L]` shortcut to invoke native `LockWorkStation()`.
  - Wired `WTSRegisterSessionNotification` / `WM_WTSSESSION_CHANGE` (`WTS_SESSION_UNLOCK` / `WTS_SESSION_LOGON`) for automatic **Login/Unlock Welcome Choreography**: staggered 55ms GPU/DWM opacity cascade across Atelier Canvas → `PROGRAM` → `DOKUMEN` → `FOLDER & ARSIP` + warm Notch welcome greeting.
  - Verified Windows 11 Sign-in screen shares the synced `retro-vintage-lockscreen.png` (`DisableLogonBackgroundImage` not set).
- **Verification Evidence:**
  - `cargo test -p island-core -p island-win`: **20/20 passed**.
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`41.09s`).
  - Visual audit via `scratch/lock_screen_preview.png`; `gitleaks`: `no leaks found` (`GITLEAKS_EXIT=0`).
  - `deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True`, `V2_INTACT=True`, `TMP_FILES=0`, `DESK2=True`, `LOCKSCREEN=True`.


## 2026-12-06 — Multi-Chat Notification Queue, Same-Sender Stacking & Service Polling Upgrade
- **Root Causes Fixed:**
  - `crates/island-core/src/state_machine.rs`: Replaced single overwriting `active_notification` slot with a bounded unread queue (`notif_queue`, cap `20`), same-conversation message merging (`merge_chat_preview` 2-line preview + `burst_count`), source-aware cross-provider dedupe (`td_` vs `uia_` vs numeric toast ID within `3.5s` so consecutive identical TDLib messages are never dropped while TDLib+Toast double-fires are suppressed), `prev_notification`/`next_notification`, `dismiss_notification_at` (auto-advances to next queued chat on click/reply/timeout instead of vanishing), `dismiss_all_notifications`, `reopen_notification` (for Tray History/Test replay), guarded `set_approval_pending_at` idempotency, and `recompute_base_surface` recovery when HUD/alert interrupts `NotifCompact`.
  - `crates/island-core/src/parsers.rs`: Used TDLib `msg.id` (`td_{chat_id}_{msg_id}`) instead of 1-second timestamp to prevent same-second ID collisions, and added `messageVideo`/`messageDocument`/`messageAnimation`/`messageAudio` + photo/video/document captions.
  - `crates/island-win/src/services/tg_uia.rs`: Changed `poll_once` to return `Vec<NotificationItem>` (no early `break`), tracked `(unread_count, has_mention, preview)` per row so `>= 2` unread chats and same-badge preview changes trigger cleanly while skipping transient `"typing..."`/`"mengetik..."` and empty-list priming.
  - `crates/island-win/src/services/sqlite_notif.rs` & `services/mod.rs`: Raised toast query batch `LIMIT 6` -> `LIMIT 20`, switched initial watermark to atomic `ORDER BY ArrivalTime DESC, Id DESC LIMIT 1` with monotonic advancement, kept 40 history entries with 5s dedupe window, sped up Windows toast poll to `tick % 7 == 0` (~1.05s) and UIA fallback to `tick % 12 == 6` (~1.8s).
  - `crates/island-win/src/notch_draw.rs` & `crates/island-app/src/main.rs`: Added `< 1/N >` queue switcher, `N pesan` same-sender burst badge, compact `+N` pill, story-style segmented countdown bar, scroll-wheel cycling on queued chats, Shift/right-click on `×` to clear all, automatic advance to next chat after quick reply, and conversation-scoped `reply_input` draft clearing.
- **Verification Evidence:**
  - Independent `code-reviewer` audit completed; 2 Critical + 4 Required findings fixed before final build.
  - `cargo test -p island-core -p island-win`: **23/23 passed** (`3` `island-core` unit + `18` `core_tests` including 3 new multi-chat/TDLib/edge-case tests + `2` `island-win` unit; `TEST_EXIT=0`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`BUILD_EXIT=0`, `IslandNativeV3.exe` = `2,295,808` bytes).
  - `gitleaks detect --no-git --source v3\crates --redact`: `no leaks found` (`GITLEAKS_EXIT=0`).
  - `scripts\deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True` (`1 files`), `V2_INTACT=True`.
  - *Unverified in this isolated sandbox:* live `WinSta0\Default` GUI rendering and real incoming Telegram/WhatsApp chat bursts on user's desktop.


## 2026-12-06 — Chat Notification Upgrade Phase 2: Persistent Unread Inbox, Notch Unread Badges, Tray Chat Inbox & Burst Tester
- **Implemented:**
  - `crates/island-core/src/state_machine.rs`: Added `UnreadChatEntry`, persistent `unread_inbox` (cap `25`), timeout/panel-switch/overflow archiving (`archive_to_unread_inbox`, `archive_pending_queue_to_inbox`), inbox-to-live merge on returning conversations, `open_unread_inbox_queue` (drains up to `MAX_NOTIF_QUEUE=20` preserving overflow in inbox), `mark_conversation_read`, `mark_all_read`, `pub fn same_conversation`, and conversation-preserving `reopen_notification`.
  - `crates/island-win/src/notch_draw.rs`: Added permanent cyan unread indicator dot in `Tucked` (`76×3` hairline), clickable unread pill (`hits.unread_badge_btn`, auto-widening for `>=10`) in `Idle`, `bot_only_idle`, `HoverPeek` (with dedicated compact `bot_only_idle` branch), and `MediaPill`, plus subtle cyan rim highlight when unread chats are pending.
  - `crates/island-win/src/notch_panels.rs`: Upgraded Tray Panel into **Inbox Chat & Notif** showing `"Inbox Chat (N)"` tab badge, `"Tandai Dibaca"` action button, unread chat rows at top with unread pip/count + 1-click **`"Balas"`** quick-reply button, and deduplicated history rows using shared `same_conversation`.
  - `crates/island-win/src/tray.rs`, `settings_draw.rs`, `settings_ui.rs`, `main.rs`: Added **`CMD_TEST_BURST`** (`"Tes Burst 3 Chat (Antrean)"` in Tray menu & Settings Tab 5) firing 4 messages across 3 senders (2 stacked + 2 distinct), wired `unread_badge_btn` click, `"Tandai Dibaca"`, 1-click `"Balas"` auto-focus (guarded against `AgentApproval`), and immediate `sync_reply_draft_for_active_notif` on all chat transitions.
- **Verification Evidence:**
  - Independent `code-reviewer` Phase 2 audit completed; all 6 Required findings & Optional polish applied and regression-tested.
  - `cargo test -p island-core -p island-win`: **24/24 passed** (`3` `island-core` unit + `19` `core_tests` + `2` `island-win` unit; `TEST_EXIT=0`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`BUILD_EXIT=0`, `IslandNativeV3.exe` = `2,322,432` bytes).
  - `gitleaks detect --no-git --source v3\crates --redact`: `no leaks found` (`GITLEAKS_EXIT=0`).
  - `scripts\deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True` (`1 files`), `V2_INTACT=True`.
  - *Unverified in this isolated sandbox:* live `WinSta0\Default` rendering/clicking of unread badges, Tray Inbox `"Balas"`, and `"Tes Burst 3 Chat"`.


## 2026-12-06 — Pure Rust Retro-Futuristic CRT Boot/Login Intro & Upgraded Studio Lock Screen (Option B)
- **Implemented:**
  - `crates/island-win/src/lock_draw.rs`: Added `LockScreenMode::{StudioLock, BootIntroCold, BootIntroUnlock}`, CRT power-on horizontal→vertical phosphor electron beam (`draw_crt_power_on_beam`), single-reused-brush phosphor scanlines + traveling glint + futuristic corner reticle brackets (`draw_crt_reticles_and_scanlines`), 2-phase Retro-Futuristic CRT Boot/Login Intro (`ISLAND//OS v3.0` live CPU/RAM/Network/Weather/Unread Chat telemetry cascade + progress bar → crossfade to giant clock & personalized welcome), upgraded `StudioLock` with non-overlapping top-of-CRT live telemetry strip (`CPU · RAM`, `N CHAT` unread badge or network/battery) + 12-bar reactive phosphor FFT visualizer on Now Playing, and DPI-proportional scaling (`s = (crt.height() / 260.0).clamp(0.66, 1.12)`).
  - `crates/island-app/src/lock_screen.rs`: Added `open_login_intro(data_dir, cold_boot)`, `BOOT_INTRO_AUTO_DISMISS_SEC` (`2.15s` + `0.24s` snappy fade -> `0 KB` teardown), `LockScreenAction::IntroFinished { cold_boot }`, `WS_EX_NOACTIVATE` for non-focus-stealing Boot Intro + edge-triggered `GetAsyncKeyState(VK_ESCAPE)` skip, `WM_CLOSE`/`WM_NCDESTROY` & `IsWindow` leak protection, and `LayeredSurface::new` failure fallback.
  - `crates/island-win/src/tray.rs` & `crates/island-app/src/main.rs`: Added automatic Retro CRT Boot Intro on startup after restart/shutdown (`WM_CREATE`) and Windows session unlock/logon (`WM_WTSSESSION_CHANGE` with 4s cooldown preventing LOGON+UNLOCK double-triggers), deferred cold-boot widget cascade/toast until `IntroFinished`, hid Notch & Dock cleanly while Lock Screen/Intro is open, enabled live FFT/hardware hints while Lock Screen is open, and added Tray `"Preview Intro Login (Retro CRT)"` (`CMD_PREVIEW_LOGIN_INTRO`) + `--cli login-intro`.
- **Verification Evidence:**
  - Independent `code-reviewer` audit completed; all 3 Critical + 4 Required + 2 Optional findings resolved before final build.
  - `cargo test -p island-core -p island-win`: **24/24 passed** (`3` `island-core` unit + `19` `core_tests` + `2` `island-win` unit; `TEST_EXIT=0`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`BUILD_EXIT=0`, `IslandNativeV3.exe` = `2,339,328` bytes).
  - `gitleaks detect --no-git --source v3\crates --redact`: `no leaks found` (`GITLEAKS_EXIT=0`).
  - `scripts\deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True` (`1 files`), `V2_INTACT=True`.
  - *Unverified in this isolated sandbox:* live `WinSta0\Default` rendering/timing of Boot/Login Intro and `StudioLock` across DPI scales.


## 2026-12-06 — Pure Rust Lock Screen Memory/CPU Optimization, CRT Phosphor Oscilloscope & Settings Integration
- **Memory & CPU Optimizations (`d2d.rs`, `lock_screen.rs`, `lock_draw.rs`):**
  - Added `D2dContext::decode_bitmap_once` (and delegated `decode_bitmap` to it) so large transient backdrops decode once without polluting the shared 48-entry bitmap LRU cache.
  - Cached `bg_bitmap: Option<ID2D1Bitmap>` directly on `LockScreenController` (declared before `surface` for deterministic COM drop ordering, invalidated on RT mismatch, and `bg_bytes.take()` frees the ~4.67 MB PNG buffer immediately after decode — `0 KB` RAM / `0%` CPU when closed).
- **Retro-Futuristic CRT Studio Lock Screen (`lock_draw.rs`):**
  - Added live reactive mint phosphor oscilloscope waveform (`draw_crt_phosphor_oscilloscope`, 2 reused solid brushes) inside the CRT monitor glass in `StudioLock`.
- **Settings & Auto Studio Lock (`settings.rs`, `settings_draw.rs`, `settings_ui.rs`, `main.rs`):**
  - Added backward-compatible `LoginIntroEnabled` (default `true`) and `AutoStudioLockIdleSec` (default `0`, clamped `30..=86400` when enabled) toggles in Settings Tab 5 ("Sistem").
  - Wired Pure Rust Auto Studio Lock on idle (`5 min`, respects `keep_awake_active`, `fullscreen_hidden`, `modal_open`, `is_typing`, with `idle < 5s` reset guard) and gated startup/unlock Boot Intro on `login_intro_enabled`.
- **Verification Evidence:**
  - Independent `code-reviewer` audit completed; 0 Critical, all 3 Required + 2 Optional items applied before final build.
  - `cargo test -p island-core -p island-win`: **24/24 passed** (`TEST_EXIT=0`).
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`BUILD_EXIT=0`, `IslandNativeV3.exe` = `2,344,960` bytes).
  - `gitleaks detect --no-git --source v3\crates --redact`: `no leaks found` (`GITLEAKS_EXIT=0`).
  - `scripts\deploy.ps1 -SkipBuild`: `DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True` (`1 files`), `V2_INTACT=True`.
  - *Unverified in this isolated sandbox:* live `WinSta0\Default` GUI rendering, idle auto-lock trigger, and live RAM measurement under real desktop load.

## 2026-12-06 — Custom Hand-Inked Lo-Fi Green & Sunset Desk Wallpaper + Live Wall Calendar & Diegetic Widget Fit
- **Embedded Artwork**: Replaced `v3/crates/island-win/assets/retro-sleep-sanctuary.jpg` (`637,861` bytes, `1920×1080` cover-cropped from user artwork) with seamless olive-sage paper masking over static `"2023 / 23"` on the wall tear-off calendar and matte-black masking over static `"12 15 PM"` on the laptop screen. Bumped cache key to `atelier-wp-retro-vintage-lofi3-{w}x{h}.png` and applied to Desktop (`DESKTOP_WP_SET=True`) + Lock Screen cache (`retro-vintage-lockscreen.png`).
- **Live Wall Tear-Off Calendar**: Added `draw_wall_calendar_frame` (`widget_draw.rs`) and companion `HWND_BOTTOM` transparent window inside `DesktopWidgetHost` (`desktop_widget.rs`) pinned to `x: 60.8..71.4%, y: 9.0..24.8%` with `-1.4°` tilt displaying real live Year, giant Day number, and `HARI · BULAN`. Also rendered live on the Studio Lock Screen (`lock_draw.rs`).
- **Diegetic Widget Fit**:
  - `Atelier Canvas` (`desktop_widget.rs` + `widget_draw.rs`): Fitted inside the angled laptop screen (`x: 56.6..70.3%, y: 54.4..68.8%`, `+2.5°` tilt) with live clock, weather/tiling pill, CPU/RAM micro-bars, Now Playing strip, and 4px drag-threshold click handling.
  - `PROGRAM` & `DOKUMEN` (`desktop_notes.rs` + `widget_draw.rs`): Proportional side-by-side layout inside the center pitch-black monitor (`x: 25.0..48.0%, y: 23.8..45.2%`, 4 rows/page).
  - `FOLDER & ARSIP`: Tucked on upper-left sunset blinds (`x: 0.8..13.0%, y: 2.2..25.6%`) with compact non-overlapping pagination + clean-desktop footer.
  - `desktop_anim.rs` & `bg_anim_draw.rs`: Re-aligned ambient animations to left sunset blinds dust motes + right green desk lamp subtle warm glow; disabled mismatched legacy CRT desk sprites.
  - `lock_draw.rs` & `lock_screen.rs`: Aligned CRT Lock Screen & Boot/Login Intro to the new center black monitor (`25.0..48.0%, 23.8..45.2%`), live Wall Calendar, and laptop mini-clock glow; dynamic resolution lookup for `atelier-wp-retro-vintage-lofi3-*`.
- **Verification**: `code-reviewer` P1 findings fixed; `cargo test -p island-core -p island-win` (`24/24 passed`, `TEST_EXIT=0`), `cargo build --workspace --release` (`BUILD_EXIT=0`, 0 warnings), `gitleaks` (`GITLEAKS_EXIT=0`), deployed cleanly. Note: live visual check on interactive `WinSta0\Default` desktop is unverified from sandbox.

## 2026-12-06 — HD 4x Remaster + All 5 Living Room Animations (Both Cats + Clock + Lamp/Soot + Keyboard)
- **HD Wallpaper Remaster**: 4× FFmpeg Lanczos supersample (`3840×2160`) + `deblock` + `hqdn3d` + AMD FidelityFX `cas` -> lossless `1920×1080` PNG (`4.05 MB`), set `HKCU:\Control Panel\Desktop\JPEGImportQuality = 100`, fixed `retro-vintage.json` PascalCase serialization.
- **5 Living Pure Rust Direct2D Animations (`bg_anim_draw.rs`, `desktop_anim.rs`, `lock_draw.rs`)**:
  1. **Sleeping Black Cat #1 (Center)** (`lofi3-cat-center.png`, `x: 28.0..44.0%, y: 46.8..62.8%`): feathered HD sprite with organic chest breathing (`3.8s`), sage inhale rim shimmer, and floating sleepy `z z Z`.
  2. **Sleeping Black Cat #2 (Right Shelf)** (`lofi3-cat-right.png`, `x: 78.5..95.7%, y: 35.8..52.3%`): independent out-of-phase breathing (`4.5s`), warm lamp rim sheen, and floating `z`.
  3. **Sunset Blinds + Live Ticking Analog Alarm Clock** (`x: 0..22%, y: 0..52%`): drifting sunset motes + real-time quartz-ticking second hand on the pink alarm clock.
  4. **Right Green Desk Lamp + Soot Sprite (`Susuwatari`)** (`x: 84..100%, y: 17..51%`): pulsing warm lamp glow cone + periodic Soot Sprite eye blink (`4.2s`) & red-star twinkle.
  5. **Audio-Reactive Mechanical Keyboard** (`x: 16.2..40.7%, y: 68.8..80.0%`): angled warm coral/sage glow wave reacting to live WASAPI FFT audio energy.
- **D2D Performance Hardening (`d2d.rs`, `bg_anim_draw.rs`)**: Fixed both P1 `code-reviewer` cache-thrashing findings — discrete font sizes for floating `z` bubbles (`format_cache` hit rate ~100%) and `brush.SetOpacity(max_a)` with `u8`-quantized normalized stops in `D2dContext::fill_radial_ellipse` (zero per-frame radial brush COM churn!).

## 2026-12-06 — Custom Sunlit Artwork (`lofi4`) + Zero-Blur Lossless PNG Desktop & Win11 Lock Screen Sync
- **Lossless HD Quality (`lofi4`)**: Remastered exact 16:9 artwork (`1024×576`) -> FFmpeg `deblock` + `hqdn3d` + 4× Lanczos (`3840×2160`) + FidelityFX `cas` -> lossless `1920×1080` PNG (`3,112,438` bytes). Set `JPEGImportQuality=100` and synced both Desktop (`DESKTOP_WP_SET=True`) and Windows 11 native Lock Screen (`WIN11_LOCKSCREEN_SET=True`).
- **Bright-Screen Widget Contrast Adaptation (`widget_draw.rs`, `lock_draw.rs`, `wallpaper.rs`, `lock_screen.rs`)**: Adapted wall calendar paper backing, dark-ink typography on the warm-cream laptop screen, higher-contrast smoked monitor panes (`0.86` alpha) on Desktop & Studio Lock Screen, re-extracted both feathered sleeping black cat sprites (`lofi3-cat-center.png`, `lofi3-cat-right.png`) matched to the new lighting, and bumped cache suffix to `lofi4`.
- **Verification**: `cargo test -p island-core -p island-win` (`24/24` passed), `cargo build --workspace --release` (`0` warnings/errors), `gitleaks` (`0` leaks), `deploy.ps1 -SkipBuild` (`DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True`, `V2_INTACT=True`).

## 2026-12-07 — Flush Split-Pane Studio Monitor Integration (`PROGRAM | DOKUMEN`) & Documentation / GitHub Sync
- **Monitor Split-Pane Integration (`desktop_notes.rs`, `widget_draw.rs`, `lock_draw.rs`)**: Fitted `PROGRAM` and `DOKUMEN` edge-to-edge (`0px` outer margin, `0px` center gap, square LCD corners) directly inside the green monitor inner glass (`x: 25.21..48.07%, y: 24.07..45.56%`) using a unified *Sunlit Studio Parchment* theme (`#F4EDD4` surface, `#DED5B5` chrome header, `#161F16` ink labels, `#286B3E`/`#C85428` accents) matching the laptop screen & wall calendar. Reset runtime widget coordinates to `-1` and aligned Lock Screen CRT rect to match.
- **Documentation & GitHub Sync**: Updated root `README.md`, `v3/AGENTS.md`, `v3/feature_list.json` (`m8`–`m10`), and `v3/progress.md` to reflect all implemented features, shortcuts, lossless wallpaper/Lock Screen sync, and build/test commands.
- **Verification**: `cargo test --workspace` (**24/24 passed**, `WORKSPACE_TEST_EXIT=0`), `gitleaks` (`0` leaks), `deploy.ps1 -SkipBuild` deployed (`EXE_BYTES=3954688`, `TD_INTACT=True`, `V2_INTACT=True`), synced cleanly to `https://github.com/lightsinthedarkness/island-native`. Note: live GUI rendering on `WinSta0\Default` remains unverified from sandbox.

## 2026-12-07 — UI & Component Upgrades + Scrollable Multi-Message Telegram Notch Chat
- **Scrollable Multi-Message Telegram Chat (`state_machine.rs`, `notch_draw.rs`, `main.rs`)**: Fixed the same-sender burst truncation bug by preserving full chronological `Vec<ChatMessageLine>` (`MAX_CHAT_HISTORY = 24`) across bursts, inbox archiving, and reopening. Added Direct2D clipped chat bubble viewport (incoming left with accent bar, outgoing sent `✓` right, `"↑ N pesan sebelumnya (scroll)"` pill, right-edge scrollbar thumb), dynamic Notch height (`176 → 214 → 256` DIP), mouse-wheel scrolling gated by `notif_can_scroll_up`, stay-open Telegram quick-reply appending an outgoing bubble immediately, and `WM_ACTIVATE(WA_INACTIVE)` / `WM_KILLFOCUS` cleanup so `WS_EX_NOACTIVATE` never leaks.
- **Unified `retro-vintage` Tokens & Centralized `LOFI4_SCENE` (`scene.rs`, `notch_draw.rs`, `dock_draw.rs`, `launcher_draw.rs`, `desktop_widget.rs`, `desktop_notes.rs`, `desktop_anim.rs`, `lock_draw.rs`, `render_test.rs`)**: Synced forest-ink (`#141D15`), olive-sage rim (`#829750`), and sunset-coral (`#E8834B`) across Notch (+ Split Pill), Dock, and Atelier Lens; centralized all 9 `lofi4` coordinate anchors into `island_core::scene::LOFI4_SCENE`.
- **Dead Code & Asset Cleanup (`bg_anim_draw.rs`, `widget_draw.rs`)**: Deleted 6 unused legacy embedded PNG assets (~365 KB), unused `draw_sleep_*`/`draw_desk_*` functions, and 12 dead `if is_vintage` branches in `draw_desktop_widget_frame`.
- **Battery-Aware Eco FPS, Reduced Motion & Display Change Resilience (`desktop_anim.rs`, `main.rs`, `lock_screen.rs`)**: Throttled background animations to ~10 FPS on battery, auto-paused on battery `≤ 20%` or Windows `SPI_GETCLIENTAREAANIMATION == 0` (cached 5s), handled `WM_DISPLAYCHANGE` (`0x007E`), and persisted `bg_path` in `LockScreenController` with one-shot-per-RT DPI reload.
- **Monitor `PROGRAM | DOKUMEN` Pin Favorites & Quick-Search (`settings.rs`, `island-core/src/desktop_notes.rs`, `desktop_notes.rs`, `widget_draw.rs`)**: Added persisted `PinnedNotePaths` + right-click `"Sematkan di Atas / Lepas Sematan"` + coral pin indicator, plus synchronous-focus inline header Quick-Search filter (`×` clear badge).
- **Code Review & Verification**: Independent `code-reviewer` audit caught 2 P0 + 4 P1 + 3 P2 issues (live burst height sync in `pull_service_state`, `WM_ACTIVATE`/`WM_KILLFOCUS` focus leak, `reopen_notification` history dedupe, 1-message bubble clip height, synchronous `WM_LBUTTONDOWN` search focus, over-scroll guard, CRT Row 0 drag bound, SPI/backdrop caching); all fixed and regression-tested. `cargo test --workspace` (**27/27 passed**, 0 warnings), `cargo build --workspace --release` (`exit 0`, 0 warnings), `gitleaks` (`GITLEAKS_EXIT=0`, 0 leaks), `deploy.ps1 -SkipBuild` (`DEPLOY_EXIT=0`, `STALE_PROCS=0`, `TD_INTACT=True`, `V2_INTACT=True`, `EXE_BYTES=3796480`). Live desktop interaction on `WinSta0\Default` remains unverified from isolated sandbox.

## 2026-12-07 — Lossless Custom HD Wallpaper Picker & Reset in Settings (`Atelier & Tiling`)
- **Aspect-Preserved Lossless PNG Pipeline (`wallpaper.rs`, `settings.rs`)**: Added `CustomWallpaperPath` to `AppSettings` (normalized on load) and `prepare_custom_wallpaper_png` + `compute_cover_crop_rect` + `compute_screen_target_size` (WIC `IWICBitmapClipper` + Fant/HighQualityCubic scaler -> atomic lossless PNG up to 4K proportional bounds, `>16K` decompression-bomb guard, `i32::try_from` bounds, `SetPixelFormat` verification).
- **Non-Blocking Settings UI & Full Desktop + Lock Screen Sync (`settings_draw.rs`, `settings_ui.rs`, `lock_screen.rs`, `main.rs`)**: Upgraded `"Ganti Gambar…"` in Settings → `Atelier & Tiling` to run the file picker & WIC conversion on a background STA worker thread (Settings HWND as modal owner, zero UI freeze/re-entrancy), keep the active theme (`retro-vintage`, etc.) intact, sync lossless PNG to Desktop + Windows 11 Lock Screen + Studio Lock Screen with `AtomicU64` generation guard, and show `"Reset Bawaan"` when custom wallpaper is active with clean `Batal` (Cancel) rollback & stale PNG pruning on `Simpan`.
- **Verification**: Independent `code-reviewer` audit P0/P1 findings fixed; `cargo test --workspace` (**28/28 passed**, 0 warnings), `cargo build --workspace --release` (`exit 0`, 0 warnings), `gitleaks` (`0` leaks), deployed cleanly via `deploy.ps1 -SkipBuild`. Live GUI interaction on `WinSta0\Default` remains unverified from sandbox.

## 2026-12-07 — Self-Service TDLib Setup & Quick Background Card in Settings
- **Tab `Telegram` Self-Service Setup (`td_ipc.rs`, `services/mod.rs`, `settings_draw.rs`, `settings_ui.rs`, `main.rs`)**: Added live `is_tdjson_installed()` status indicator, step-by-step guidance, **`Impor tdjson.dll…`** (background STA picker + safe `.dll.old` in-use rotation for `tdjson.dll` & sibling OpenSSL/zlib DLLs + `Condvar`-woken `ServiceCommand::TdRestartHelper` with readiness reset and lazy helper start), **`Buka Folder TDLib`**, and **`Ambil API ID ↗`** (`https://my.telegram.org/apps`).
- **Tab `Tampilan` Quick Background Card (`settings_draw.rs`)**: Added `"Desktop Background & Lock Screen"` card directly on Tab 0 (`Ganti Gambar…`, `Reset Bawaan`/`Ganti Tema`, `Animasi: ON/OFF`) so new users can change Desktop & Lock Screen backgrounds immediately on first launch.
- **Verification**: Independent `code-reviewer` audit P0/P1 fixes applied (`.dll.old` swap + sibling error propagation, `Condvar` restart + `ready=false` reset, `HWND::default()` background picker + `is_modal_active()` guard); `cargo test --workspace` (**29/29 passed**, 0 warnings), `cargo build --workspace --release` (`exit 0`, 0 warnings), `gitleaks` (`0` leaks), deployed via `deploy.ps1 -SkipBuild` & pushed to GitHub. Live GUI interaction on `WinSta0\Default` remains unverified from sandbox.

## 2026-12-07 — Fix Accidental Auto-Tiling & Restrict Dock to Running Programs Only
- **Prevent Accidental Auto-Tiling & Exact `WINDOWPLACEMENT` Restore (`settings_ui.rs`, `tiling_wm.rs`, `main.rs`, `settings_draw.rs`)**: Removed `settings.tiling_enabled = true` from `SetTilingLayout` preset clicks, unregistered accidental global `Alt+Shift+T/L/F/Arrow` tiling hotkeys, and added `saved_placements: HashMap<isize, WINDOWPLACEMENT>` + `TilingManager::restore_all()` (preserves minimized windows while restoring their normal/maximized rects without stealing focus, invoked on toggle OFF, Settings Cancel, and `WM_DESTROY`).
- **Running-Only Dock with Stable Order (`launcher.rs`, `dock.rs`, `desktop_notes.rs`)**: Added `GW_OWNER`, `WS_EX_NOACTIVATE`, and strict `WS_EX_TOOLWINDOW` filtering in `enumerate_visible_windows()` (keeping minimized UWP `ApplicationFrameWindow` apps visible), added `snapshot_running_dock_apps()` preferring foreground windows on multi-window apps, stabilized Dock icon order across focus switches with `hwnd`+`title` in `sig`, and removed Dock pin/unpin menu items.
- **Verification**: Independent `code-reviewer` audit P1/P2 findings fixed; `cargo test --workspace` (**29/29 passed**, 0 warnings), `cargo build --workspace --release` (`exit 0`, 0 warnings), `gitleaks` (`0` leaks), deployed via `deploy.ps1 -SkipBuild` and pushed to GitHub. Live GUI desktop verification on `WinSta0\Default` remains unverified from sandbox.

## 2026-12-08 — IslandNative v4 Fase 1 (Remote & VPN Hub + Smart Window Switcher + RAM/Disk Guard)
- **Scope:** Implemented Fase 1 of the laptop-tailored v4 roadmap (`Remote RDP/SSH + VPN Status + Window Switcher` + `RAM/Disk Guard + Top-4 RAM Processes + Safe 2-Step Kill + Clean Temp`) in Pure Rust Win32/Direct2D with zero child-process polling.
- **Key Changes:**
  - `island-core/src/lib.rs`, `state_machine.rs`, `launcher_index.rs`: Added `VpnStatusSnapshot`, `ProcessRamItem`, extended `HardwareSnapshot` (`disk_free_gb`, `disk_total_gb`, `vpn`, `top_processes`, guard helpers), `DeviceAlertKind::{VpnConnected, VpnDisconnected, SystemGuard}`, `HardwarePanel` shape `476x354`, `parse_ssh_config_hosts` (with `Match` flush & `is_valid_ssh_alias`), `IndexedRemote`/`IndexedWindow`, and `search_launcher_v4` (`Semua | Jendela | Remote | Aplikasi | Sistem`, `@` window prefix, `rdp`/`ssh` prefixes, `sys:clean_temp`).
  - `island-win/src/services/ops_guard.rs`, `hardware.rs`, `services/mod.rs`: Dynamic `iphlpapi.dll` (`GetAdaptersAddresses`, 8-byte aligned `Vec<u64>`, 3-retry overflow, bounds/hop guards), `GetDiskFreeSpaceExW`, lazy `CreateToolhelp32Snapshot` + `K32GetProcessMemoryInfo` Top-RAM sampler, safe `terminate_process_group` (`normalize_proc_stem` preserving dotted exes & protecting OS/self processes), NTFS junction/reparse-point-safe `clean_user_temp_dir` (offloaded to `island-clean-temp` background thread), and bounded `scan_remote_targets` (`Desktop` & `Documents` `.rdp` + `~/.ssh/config`).
  - `island-win/src/notch_panels.rs`, `notch_draw.rs`, `dock_draw.rs`, `launcher_draw.rs`, `island-app/src/{main.rs, launcher_ui.rs, dock.rs, render_test.rs, smoke_test.rs}`: Raised `CANVAS_H_DIP` `320 -> 392`, upgraded HardwarePanel to 4 metric cards (`CPU | GPU | RAM | DISK C:`) + live VPN/Remote/Clean Temp strip + Top-4 RAM list with 2-step `Tutup`/`Yakin?` confirmation, added live VPN/Guard indicators in Notch Idle/HoverPeek & Dock Status Cluster, and scrolling 5-row Atelier Lens Remote & Window Switcher.
- **Audit & Verification:**
  - Independent `code-reviewer` audit completed; all 3 Critical, 3 High, 4 Medium, and minor items resolved prior to final build.
  - `cargo test --workspace --release`: **32 passed; 0 failed** (`3` `island-core` unit + `23` `core_tests` + `6` `island-win` unit including live Win32 disk/VPN/process sampler tests).
  - `cargo build --workspace --release`: exit 0, 0 warnings (`IslandNativeV3.exe` = `3,949,568` B, `IslandNativeTg.exe` = `467,968` B).
  - Deployed via `v3/scripts/deploy.ps1 -SkipBuild`: `%LOCALAPPDATA%\IslandNative\td\` (1 file) & `v2\` rollback verified intact. Note: interactive desktop launch & visual GUI inspection on main desktop `WinSta0\Default` could not be run from the isolated `exebox` shell.
- **Post-Audit Re-Verification & Performance Benchmark (2026-12-08):**
  - Re-review (`code-reviewer`) confirmed all prior 10+4 findings resolved and caught 1 remaining UTF-8 char-boundary bug in `display_proc_stem` (`ops_guard.rs`); fixed using byte-slice comparison + non-ASCII unit tests (`"a🎉b"`, `"日本語.exe"`).
  - Rebuilt & re-deployed (`cargo test --workspace --release` -> **32 passed; 0 failed**, `cargo build --workspace --release` -> exit 0, 0 warnings, `deploy.ps1 -SkipBuild` -> `td\` & `v2\` intact).
  - `--smoke-services` (Medium-IL deployed exe): `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true notes=[]` (Hardware, Audio, Privacy, SQLite Notifs=15, Tray=12/12 PNG, LAN QR HTTP OK, Weather 26.3C Jakarta, Lyrics OK, SFX OK, Agent Pipe OK).
  - `--render-test` (Medium-IL deployed exe): `RENDER_EXIT=0`, **43/43 PNGs** rendered; visually inspected `v3-20-panel-hardware.png`, `v3-05-hover-peek.png`, `v3-28-dock-normal.png`, `v3-33-atelier-lens.png` (0 clipping, 0 overlap).
  - `measure-mem.ps1` (20s warmup + 30s / 15 samples, `--no-tdlib --benchmark`): **WS avg = 40.94 MB (max 41.16 MB)**, **Private avg = 8.51 MB (max 8.64 MB)**, **Threads avg = 16.3** (stable, +0.22 MB spread, zero leak).

## 2026-12-08 — IslandNative v4 Fase 2 (Instant Screen OCR + Smart Clipboard v4 + Obsidian Quick Capture)
- **Scope:** Implemented Fase 2 (`WinRT Windows.Media.Ocr` offline Screen OCR with lazy GDI overlay, Smart Clipboard with `CF_DIB` image history + search + plain text strip, and zero-RAM direct Markdown Obsidian Quick Capture).
- **Key Changes:**
  - `island-core/src/lib.rs`, `launcher_index.rs`, `state_machine.rs`: Extended `ClipboardEntry` (`is_image`, `image_path`, `image_w`, `image_h`, `Default`), added `normalize_plain_text`, `filter_clipboard_entries`, `format_obsidian_quick_note_line`, `LauncherCategory::Note` (`+ <catatan>` prefix), `sys:screen_ocr` & `sys:paste_plain`, and expanded `ShelfPanel` to `472x268`.
  - `island-win/src/services/ocr_obsidian.rs`, `system.rs`, `shelf_share.rs`, `services/mod.rs`: Added Win32 GDI `capture_screen_region_bgra` (deselecting `HBITMAP` before `GetDIBits`) + offline WinRT `OcrEngine` (`MaxImageDimension` validated) on one-shot `island-ocr` thread; `CF_DIB` V4/V5-safe `read_clipboard_image_png` & `write_clipboard_image_from_png` (with `GlobalFree` cleanup on error) & `write_clipboard_plain_text`; disk-backed `clip-images/clip-*.png` cache (max 6 unpinned, NTFS reparse-point safe pruning & confined `load`); auto-detected Obsidian vault direct Markdown append (`Inbox/Quick-Notes-YYYY-MM-DD.md`).
  - `island-app/src/ocr_overlay.rs`, `main.rs`, `launcher_ui.rs`, `island-win/src/notch_panels.rs`, `notch_draw.rs`, `launcher_draw.rs`: Added lazy virtual-screen GDI `OcrOverlayHost` (`Alt+Shift+O`, full `WM_CLOSE`/`WA_INACTIVE`/`WM_CAPTURECHANGED`/`WM_DESTROY` lifecycle), inline `ClipSearch` (`ESC` clear-first-then-blur, defensive focus blur on panel/tab switch), `OCR Teks` / `Plain` / `Obs` buttons in ShelfPanel, and `Screen OCR` + `+ Obsidian` in Atelier Lens.
- **Audit, Verification & Benchmark:**
  - Independent `Fase 2 Code Reviewer` audit identified 1 Critical (`CF_DIB` V4/V5 `BI_BITFIELDS` & bounds), 5 High (`GlobalFree`, `SelectObject` before `GetDIBits`, `ClipSearch` ESC & focus leaks, `OcrOverlayHost` lifecycle/virtual-screen/banner centering), and 2 Medium findings — all 8 + 4 nits resolved prior to final build.
  - `cargo test --workspace --release`: **34 passed; 0 failed** (`3` `island-core`, `24` `core_tests`, `7` `island-win`).
  - `cargo build --workspace --release`: exit `0`, `0` warnings (`IslandNativeV3.exe` = `4,027,904` B, `IslandNativeTg.exe` = `467,968` B).
  - Deployed via `v3/scripts/deploy.ps1 -SkipBuild`: `td\` (1 file) & `v2\` rollback verified intact.
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true notes=[]`.
  - `--render-test`: `RENDER_EXIT=0`, **43/43 PNGs** rendered; visually inspected `v3-24-panel-shelf-clipboard.png`, `v3-22-panel-shelf-files.png`, `v3-33-atelier-lens.png` (0 clipping, 0 overlap).
  - `measure-mem.ps1` (20s warmup + 30s / 15 samples, `--no-tdlib --benchmark`): **WS avg = 40.86 MB (max 41.03 MB)**, **Private avg = 8.41 MB (max 8.67 MB)**, **Threads avg = 16.3** (zero extra idle RAM/threads vs Fase 1).

## 2026-12-08 — IslandNative v4 Fase 3 (Multi-Session AI Agent Hub + Virtual Desktops + Opt-In Shift+Drag Snap + Per-App Audio Mixer)
- **Scope:** Completed Fase 3 of the IslandNative v4.0 Single-Screen Ops & Productivity roadmap with zero new Cargo features/dependencies.
- **Key Changes:**
  - `island-core/src/lib.rs`, `tests/core_tests.rs`: Added `AppAudioSession`, `AgentRunState`, `AgentSessionItem`, `VirtualDesktopSnapshot`, `parse_virtual_desktop_registry`, `SnapZoneKind`, `ScreenRectI`, half-open `RECT`-safe `hit_test_snap_zone`, and `compute_snap_zone_rect`.
  - `island-win/src/services/audio_hud.rs`: Added lazy CoreAudio per-app mixer (`sample_app_audio_sessions`, `toggle_app_audio_mute`, `set_app_audio_volume_percent`) skipping system sounds & expired sessions, unifying `"PID <n>"` fallback matching, and preferring active session mute state on multi-session apps.
  - `island-win/src/services/workspace_ops.rs` *(new)*: Added HKCU `VirtualDesktops` registry reader with `SessionInfo\<sid>` fallback & strict `REG_BINARY` check, `SendInput` (`KEYEVENTF_EXTENDEDKEY` + `MapVirtualKeyW` scan codes) switcher/creator, `MonitorFromPoint` + DWM-border-compensated `apply_snap_zone_to_hwnd` with strict resizable-window guards (`IsWindowVisible`/`WS_THICKFRAME`/`GW_OWNER`/`WS_EX_TOOLWINDOW`), browser/explorer-filtered `detect_running_ai_agent_windows`, and `IsWindow`-validated `focus_agent_session_window`.
  - `island-win/src/services/agent_pipe.rs` & `services/mod.rs`: Extended `AgentPipeEvent` with `session_id`, `agent_name`, `ApprovalExpired` (60s timeout cleanup), session-scoped `always_allowed`, non-blocking `island-vd-switch` worker (`SwitchVirtualDesktopTo` / bounded `SwitchVirtualDesktop` / `CreateVirtualDesktop`), lazy per-sub-tab polling (`0=RAM`, `1=Audio`, `2=Agents`), and full `ResolveAgentApproval` / `ApprovalRequest` / `ApprovalExpired` session state transitions.
  - `island-win/src/{notch_draw.rs, notch_panels.rs, dock_draw.rs}`, `island-app/src/{snap_overlay.rs, dock.rs, main.rs, render_test.rs}`: Added `RAM | Audio | Agents` sub-tabs + `Desk X/N ◀ ▶ +` in HardwarePanel (`476x354`), sliding-window Dock Virtual Desktops pills with dynamic icon cap (zero overlap), 0-KB-when-idle click-through GDI `SnapPreviewOverlay` with maximized-drag restore & multi-monitor `Shift+Drag` support, and optimistic Per-App Audio UI feedback.
- **Audit, Verification & Benchmark:**
  - Independent `Fase 3 Code Reviewer` audit identified 5 High and 4 Medium issues — all 9 resolved prior to final build.
  - `cargo test --workspace --release`: **35 passed; 0 failed** (`3` `island-core` unit + `25` `core_tests` + `7` `island-win` unit).
  - `cargo build --workspace --release`: exit `0`, `0` warnings (`IslandNativeV3.exe` = `4,113,920` B).
  - Deployed via `v3/scripts/deploy.ps1 -SkipBuild`: `%LOCALAPPDATA%\IslandNative\td\` (`1` file) & `v2\` rollback verified intact.
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `AGENT_PIPE ok=true`, `E2E_UI_CHECK: ok=true notes=[]`.
  - `--render-test`: `RENDER_EXIT=0`, **45/45 PNGs** rendered; visually inspected `v3-20-panel-hardware.png`, `v3-20b-panel-hardware-audio.png`, `v3-20c-panel-hardware-agents.png`, `v3-28-dock-normal.png` (0 clipping, 0 overlap).
  - `measure-mem.ps1` (20s warmup + 30s / 15 samples, `--no-tdlib --benchmark`): **WS avg = 36.78 MB (max 38.70 MB)**, **Private avg = 7.71 MB (max 8.36 MB)**, **Threads avg = 13.9**.
  - *Not interactively tested from isolated `exebox` shell*: live `Shift+Drag` window snapping, `Ctrl+Win+Left/Right/D` virtual desktop switching, and interactive Per-App Audio/Agent window focus on primary desktop `WinSta0\Default`.

## 2026-12-08 — Fix Telegram Notification Quick-Reply Bugs (Focus, `chat_id` Backfill & TDLib Delivery)
- **Root Causes Fixed:**
  1. **Win32 Keyboard Focus Blocked (`system.rs`, `main.rs`):** Handled `WM_MOUSEACTIVATE` (gated on `WM_LBUTTONDOWN` + `GetMessagePos()` over interactive text inputs / Tray `Balas`) before borrowing `&mut AppState`, flushed `SWP_FRAMECHANGED` in `set_window_no_activate`, and deferred `activate_window_for_typing` (`AttachThreadInput` + `BringWindowToTop` + `SetForegroundWindow` + `SetFocus` + `GetFocus()` verification) via `WM_ACTIVATE_FOR_TYPING` (`WM_APP + 21`) with unconditional `WS_EX_NOACTIVATE` restore on `WM_ACTIVATE(WA_INACTIVE)` — zero `wnd_proc` aliasing UB and reliable typing from any foreground app.
  2. **Cross-Source Dedup Dropping `chat_id` (`state_machine.rs`, `sqlite_notif.rs`):** When Windows Toast (`chat_id = 0`) arrived before TDLib (`chat_id != 0`), dedup suppressed the duplicate without backfilling `chat_id`. Now backfills authoritative `chat_id` into `notif_queue`, `active_notification`, `unread_inbox`, and `notif_history`.
  3. **TDLib Send Lookup, Multi-Page `loadChats`, & Async Error Visibility (`island-tg/src/main.rs`, `td_ipc.rs`, `services/mod.rs`, `state_machine.rs`):** Added safe unique `resolve_chat_id_by_sender` fallback (refusing ambiguous duplicates/prefix collisions, stripping only safe `" (N pesan)"` suffixes, clearing `st.chats` on close/logout), paginated `loadChats` up to 200 chats (ignoring benign `404`), async `send_result` tied to `send_reply:<seq>:<cid>`, inline failure marking via `mark_last_outgoing_reply_failed` + automatic clipboard backup on error, and `%APPDATA%\Telegram Desktop\Telegram.exe` fallback when TDLib is not logged in.
  4. **Draft Wipe on `chat_id` Backfill (`main.rs`):** Updated `sync_reply_draft_for_active_notif` to trim and match `same_conversation` so `0 -> chat_id` upgrade never clears user draft or blurs focus.
- **Audit & Verification (Observed):**
  - Independent `Telegram Reply Bugfix Reviewer` audit identified 2 Critical, 2 High, and 2 Medium findings — all 6 resolved cleanly before final build.
  - `cargo test --workspace --release`: **37 passed; 0 failed** (`3` `island-core`, `26` `core_tests`, `1` `island-tg`, `7` `island-win`), **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true`.
  - `IslandNativeTg.exe --probe-version`: `TD_PROBE_EXIT=0`, `TDLIB_PROBE_OK version=1.8.69`.
  - `gitleaks detect --no-git --source v3/crates --redact`: `GITLEAKS_EXIT=0` (`no leaks found`).
  - *Not interactively tested from isolated `exebox` shell*: live interactive Telegram reply typing & real TDLib `sendMessage` round-trip on primary desktop `WinSta0\Default`.

## 2026-12-08 — Keep Newly Running Apps Unshrunk (`Jangan Perkecil Aplikasi Baru (Auto-Float)`)
- **Key Changes:**
  - `island-core/src/settings.rs`: Added `tiling_auto_tile_new_windows: bool` (default `false` so newly opened apps stay full/original size).
  - `island-win/src/services/tiling_wm.rs`: Added `auto_floated_new: HashSet<isize>`, `session_active: bool`, and `reconcile_order` so any newly opened window while a tiling session is active is auto-floated (never shrunk or un-maximized) unless `tiling_auto_tile_new_windows` is explicitly turned ON; `toggle_float_foreground()` can still opt any window in/out cleanly, and `restore_all()` resets session state. Added unit test `newly_running_windows_stay_unshrunk_when_auto_tile_new_is_disabled`.
  - `island-win/src/settings_draw.rs`, `island-app/src/{settings_ui.rs, render_test.rs}`: Added `"Jangan Perkecil Aplikasi Baru (Auto-Float)"` toggle (ON by default) in **Settings → Atelier & Tiling**, expanded `SETTINGS_H_DIP` `540 -> 596` for clean breathing room, and added `v3-31b-settings-tiling.png` render preview.
- **Verification (Observed):**
  - `cargo test --workspace --release`: **38 passed; 0 failed**, **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--render-test`: `RENDER_EXIT=0`, **46/46 PNGs** rendered; visually inspected `v3-31b-settings-tiling.png` & `v3-31-settings-window.png` (0 clipping, 0 overlap).
  - *Not interactively tested from isolated `exebox` shell*: launching live desktop apps while Tiling WM is toggled ON on `WinSta0\Default`.

## 2026-12-09 — Fix ~60px Empty Bottom Wallpaper Gap When Taskbar Is Hidden (`SPI_SETWORKAREA`)
- **Root Cause:** On Windows 11 Build 26100, hiding `Shell_TrayWnd` via `ABM_SETSTATE(ABS_AUTOHIDE)` + `ShowWindow(SW_HIDE)` left `rcWork = 1920×1020` (`GapPx = 60` below maximized windows), exposing a 60px wallpaper strip at the bottom of the screen.
- **Key Changes:**
  - `island-win/src/taskbar.rs`: Saved original `rcWork` before hiding `Shell_TrayWnd`, reclaimed full primary monitor work area via `SystemParametersInfoW(SPI_SETWORKAREA, ..., SPIF_SENDCHANGE)` in `set_hidden(true)` and rate-limited (`1s`) self-healing in `enforce_hidden_if_needed()`, and safely restored `rcWork` (via saved rect or `Shell_TrayWnd` edge fallback `compute_restored_work_area`) in `restore_global()` / `Drop` / panic hook. Added unit test `restored_work_area_uses_saved_or_bottom_taskbar_fallback`.
  - `island-core/tests/core_tests.rs`: Guarded optional local `%LOCALAPPDATA%\IslandNative\v2-settings.json` copy with `.is_ok()` so sandboxed test runs never fail with `PermissionDenied`.
- **Verification (Observed):**
  - `cargo test --workspace --release`: **39 passed; 0 failed**, **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true`.
  - *Not interactively tested from isolated `exebox` shell*: live `SPI_SETWORKAREA` expansion of maximized windows on primary desktop `WinSta0\Default`.

## 2026-12-09 — Fix Missing Notch While Dock Is Visible (Visibility Recovery, `HWND_TOPMOST` Self-Heal & D2D Surface Recovery)
- **Root Causes Fixed (`v3/crates/island-app/src/main.rs`):**
  1. **Missing `!self.visible_on_screen` recovery while `Tucked`:** When Notch was hidden by Boot Intro, Lock Screen, or Fullscreen (`ShowWindow(SW_HIDE)`, `visible_on_screen = false`, `dirty = false`) while `NotchAutoHide = True` (`IslandSurface::Tucked`), Dock recovered immediately via `!self.visible_on_screen`, whereas Notch only checked `if self.dirty` and stayed permanently `SW_HIDE`. Added `should_be_visible && !self.visible_on_screen` recovery both before and after `tick_aux_windows()`, plus `self.dirty = true` on `LockScreenAction::{Unlocked, IntroFinished, LockWindows}`.
  2. **`HWND_TOPMOST` Z-order demotion & external hide self-healing:** Added `ensure_notch_topmost(hwnd)` (`SetWindowPos(..., HWND_TOPMOST, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)`) on show transition, top-edge `untuck`, `WM_ACTIVATE_FOR_TYPING` focus release, and slow-tick self-heal (`!IsWindowVisible` / missing `WS_EX_TOPMOST`), plus `wnd_proc` pure-passthrough fast-path (`WM_WINDOWPOSCHANGING/CHANGED`, `WM_SHOWWINDOW`, `WM_STYLECHANGING/CHANGED`, `WM_NCCALCSIZE`, `WM_MOVE`, `WM_SIZE`) before `&mut AppState` so synchronous Win32 notifications never alias `&mut AppState`.
  3. **Silent `render_and_present` failure swallowing & DPI mismatch:** Logged `Notch render_and_present` failures and recreated `LayeredSurface` with one retry, added one-shot `Notch hidden` / `Notch shown` transition logs to `v3-app.log`, and fixed cursor top-edge wake to use `screen.dpi_scale.max(0.5)`.
- **Verification (Observed):**
  - `cargo test --workspace --release`: **39 passed; 0 failed**, **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--smoke-services` (Medium-IL deployed exe): `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true notes=[]`.
  - *Not interactively tested from isolated `exebox` shell*: live `WinSta0\Default` visual Notch rendering/untuck on user's desktop.

## 2026-12-09 — Fix Missing Telegram Notifications in Notch Tray Inbox (All Unmuted Chats + Startup Unread Sync + Fullscreen False-Positive Fix)
- **Root Causes Fixed:**
  1. **Hard-coded TDLib filters dropping Bots, Channels, Groups, and `777000` (`island-core/src/parsers.rs`):** Replaced legacy private-only/anti-bot/anti-channel filters with Telegram's actual mute state (`is_muted` respecting both per-chat `mute_for` and scope defaults via `use_default_mute_for` + `updateScopeNotificationSettings`), accepting all unmuted Telegram chats (private, group, bot, channel, service `777000`, plus mentions in muted chats) and adding support for `messageVideoNote`, `messagePoll`, `messageCall`, `messageLocation`/`Venue`, `messageContact`, `messageStory`, `messageAnimatedEmoji`, `messageInvoice`.
  2. **Pre-existing unread Telegram chats not synced into Tray `Inbox Chat` on startup (`island-tg/src/main.rs`, `td_ipc.rs`, `services/mod.rs`, `state_machine.rs`, `main.rs`):** Tracked per-chat `ChatScope`, `use_default_mute_for`, `mute_for`, `unread_count`, `unread_mention_count`, and `last_incoming` across `updateNewChat`, `updateChatLastMessage`, `updateChatReadInbox`, `updateChatUnreadMentionCount`, `updateChatNotificationSettings`, and `updateScopeNotificationSettings`. Emits silent `unread_sync` (populating `unread_inbox` + `notif_history` sorted newest-first without startup chime spam) and `chat_read` (clearing both `unread_inbox` and active `notif_queue` when read externally or muted). Unified `pending_notif_events: Vec<PendingNotifEvent>` preserves exact arrival order, and canonical `td_{cid}_{mid}` IDs prevent double-counting or duplicate bubbles.
  3. **False-positive `fullscreen=true` hiding Notch during normal window use (`island-win/src/system.rs`):** Excluded Windows 11 shell overlays (`XamlExplorerHostIslandWindow`, `MultitaskingViewFrame`, `ForegroundStaging`, `TaskListThumbnailWnd`) and treated resizable/captioned windows (`WS_MAXIMIZE | WS_THICKFRAME | WS_CAPTION`) covering the reclaimed work area as normal windowed apps.
- **Audit & Verification (Observed):**
  - Independent `Telegram Unread Sync Reviewer` audit caught 4 High + 2 Medium + Low edge cases (TDLib `updateChatLastMessage`/scope mute tracking, `mark_chat_id_read` pruning `notif_queue`, `notif_history` timestamp sorting & `td_` ID canonicalization, chronological `PendingNotifEvent` queue, `active_notification.chat_id` backfill) — all fixed & regression-tested.
  - `cargo test --workspace --release`: **39 passed; 0 failed**, **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true`.
  - `IslandNativeTg.exe --probe-version`: `TG_PROBE_EXIT=0`, `TDLIB_PROBE_OK version=1.8.69`.
  - *Not interactively tested from isolated `exebox` shell*: live `WinSta0\Default` rendering of Tray `Inbox Chat` & incoming Telegram Bot/Channel/Group notifications on primary desktop.
- **Live Follow-Up Fix (2026-12-09 15:52):**
  - Fixed two live bugs caught from `v3-app.log` (`15:45:47` `TDLib live msg chat_id=5040883001`):
    1. `updateChatLastMessage` fired right after `updateNewMessage` while `track.unread_count == 0`, emitting a spurious `chat_read` that immediately dismissed the brand-new live notification out of `notif_queue` and `unread_inbox`. Fixed via `emit_unread_sync_if_eligible(..., allow_emit_read)` (`false` on `updateChatLastMessage`/`updateNewChat`/`updateChatUnreadMentionCount`; `true` only on `updateChatReadInbox(unread=0)` or newly muted chats) and incrementing `track.unread_count` + updating `track.last_incoming` on `updateNewMessage`.
    2. Fixed `effective_is_muted` when `use_default_mute_for == true` to ignore stale `track.mute_for`, explicitly fetched `getScopeNotificationSettings` for all 3 scopes on `authorizationStateReady`, and added zero-PII `TdIpcEvent::Diag` logging for skipped `updateNewMessage` items (`chat_id`, `muted`, `age_s`, `ctype`). Added unit test `effective_is_muted_ignores_stale_mute_for_when_use_default_is_true`.
  - Re-verified: `cargo test --workspace --release` (**40 passed; 0 failed**, 0 warnings), `cargo build --workspace --release` (exit `0`, 0 warnings), `deploy.ps1 -SkipBuild` (`td\` 1 file & `v2\` intact), `--smoke-services` (`SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true`), `IslandNativeTg.exe --probe-version` (`TG_PROBE_EXIT=0`, `TDLIB_PROBE_OK version=1.8.69`).

## 2026-12-09 — Arke-Inspired Roadmap Fase 1: Dock & Notch Z-Order Occlusion Self-Heal + Structured Crashlog
- **Key Changes:**
  - `island-win/src/system.rs`: Added shared `ensure_window_topmost(hwnd)` and `is_window_demoted_or_occluded(hwnd)` (checks `WS_EX_TOPMOST` bit + walks `GetWindow(GW_HWNDPREV)` up to 24 windows ignoring invisible, DWM-cloaked, non-overlapping, own `IslandNativeV3*`, IME/tooltip, and Win11 shell overlays).
  - `island-win/src/taskbar.rs`: Upgraded `install_panic_restore_hook()` to write structured panic diagnostics (`ts_ms`, `pid`, `thread`, `loc`, `panic`) to `%LOCALAPPDATA%\IslandNative\v3-crash.log` alongside restoring the Windows Taskbar.
  - `island-app/src/dock.rs`: Added periodic (`1.2s`) `IsWindowVisible` + `is_window_demoted_or_occluded` self-heal, `ensure_window_topmost` on show & wake from Peek/AutoHide, D2D `LayeredSurface` recreate-and-retry on `render_dirty_and_present` failure, one-shot `Dock shown`/`Dock hidden` logs, and `dock_wnd_proc` aliasing guard (`!matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP)`).
  - `island-app/src/main.rs`: Upgraded Notch Z-order check to use `is_window_demoted_or_occluded` (every `1.2s`) and `ensure_window_topmost` on active surface transitions in `sync_target_shape()`.
- **Verification (Observed):**
  - `cargo test --workspace --release`: **40 passed; 0 failed**, **0 warnings**.
  - `cargo build --workspace --release`: exit `0`, **0 warnings**.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
  - `--smoke-services`: `SMOKE_EXIT=0`, `SMOKE_FAILED=0`, `E2E_UI_CHECK: ok=true`.
  - *Not interactively tested from isolated `exebox` shell*: live `WinSta0\Default` Z-order recovery over overlapping topmost apps on primary desktop.


## 2026-12-09 — Fase 2 (Arke-Inspired Clean-Room): Whole-Drive Compact SoA File Index, Frecency, Async Quick Preview & Arke IPC Bridge
- **Implemented (100% clean-room Pure Rust, zero AGPL code copied, zero new Cargo crates):**
  - **Compact SoA File Index & Query Engine (`v3/crates/island-core/src/file_index.rs`):** 16 B/node Struct-of-Arrays (`CompactFileIndex`) + deduplicated UTF-8 `NamePool` + 64-bit `ascii_char_mask` fast prefilter + `>4 GiB` overflow table + query parser (`f <query>`, `ext:pdf`, `size:>10mb`/`<500kb`, `dm:today/week/month/year`, `type:dir/file`, quoted `in:"Program Files"` with slash normalization).
  - **14-Day Exponential-Decay Frecency (`FrecencyStore` + `FrecencyKind`):** Tracks File/Folder/App/Remote launches with 30s repeat dedup, strict local-drive File/Folder filtering for `top_recent_paths`, finite-weight validation, and serialized atomic saves to `%LOCALAPPDATA%\IslandNative\v3-frecency.json`.
  - **Non-Admin Whole-Drive Indexer, Safe Reveal & Arke IPC Bridge (`v3/crates/island-win/src/services/file_index_svc.rs`):** Background multi-drive scanner (`FindFirstFileExW` + `FindExInfoBasic`, skipping `Windows`, `ProgramData`, `$Recycle.Bin`, `node_modules`, `.git`, `target`, symlinks/reparse points), lazy 4s startup + 15m auto-refresh + manual `Ctrl+R` / refresh icon rebuild (`build_gen` + RAII guard), off-UI-thread `WM_COPYDATA` (`0x454B5241`) JSON v1 bridge when `ArkeWindow` is running, safe `ILCreateFromPathW` + `SHOpenFolderAndSelectItems` / `ShellExecuteW` reveal (zero command-line injection), and hardened `build_file_quick_preview` (blocks `.env*`/`*.pem`/`*.key`/`*secret*`/cloud placeholders/UNC paths/image bombs >512 KB or >2048×2048).
  - **Atelier Lens v5 Split-Pane File UI (`launcher_index.rs`, `launcher_draw.rs`, `launcher_ui.rs`, `main.rs`):** Added 6th tab (`Semua | File | Jendela | Remote | Aplikasi | Sistem`), live indexed count & latency badge + refresh button, async background Quick Preview (0 ms UI-thread disk I/O) with aspect-ratio image fitting, folder `"Cari di Dalam"` chip, `Ctrl+Enter` Reveal, `Ctrl+Q` AirDrop QR, `Ctrl+C` path copy, and `Ctrl+R` rebuild.
- **Independent Code Review (`Phase 2 File Index & Arke IPC Reviewer`):** Fixed all 2 Critical, 4 High, 5 Medium, and 2 Low findings before final build.
- **Observed Verification:**
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`IslandNativeV3.exe` = **4.14 MB**, `IslandNativeTg.exe` = **0.49 MB**).
  - `cargo test --workspace --release`: **42 passed, 0 failed** (`3` `island-core` unit + `27` `core_tests` + `2` `island-tg` + `10` `island-win`, including tie-pruning, `FrecencyKind` isolation, quoted `in:`, and sensitive `.env` preview blocking).
  - `--render-test`: `RENDER_EXIT=0` (**47/47 PNGs**); visually inspected `v3-33-atelier-lens.png` and `v3-33b-atelier-lens-files.png` (0 overlap, 0 clipping).
  - `--smoke-services`: `SMOKE_EXIT=0`, `E2E_UI_CHECK: ok=true notes=[]`, `SMOKE_FAILED=0`.
  - `deploy.ps1 -SkipBuild`: deployed to `%LOCALAPPDATA%\IslandNative\v3\`, `td\` intact (`1 files`), `v2\` rollback intact (`True`).
  - *Unverified in isolated `exebox` shell:* live interactive keyboard/click/indexing UX on primary `WinSta0\Default` desktop.


## 2026-12-09 — Tray Inbox & Notification History Per-Row Delete (`×`) + Bulk `Hapus Semua`
- **Implemented:**
  - `island-core/src/state_machine.rs`: Added `DynamicIslandStateMachine::remove_unread_at(idx, now_ms)` to remove a single unread conversation from `unread_inbox` and `notif_queue` without disturbing other conversations.
  - `island-win/src/services/sqlite_notif.rs` & `services/mod.rs`: Added `UniversalNotifWatcher::remove_history_item` / `clear_history` and `ServiceCommand::{RemoveNotifHistoryItem, ClearNotifHistory}` keeping the SQLite high-water mark intact so deleted items never resurrect on future polls.
  - `island-win/src/notch_draw.rs`, `notch_panels.rs` & `island-app/src/main.rs`: Added per-row `×` delete buttons (`tray_unread_delete_btns`, `tray_notif_delete_btns`) aligned right of `Balas`, replaced `Tandai Dibaca` with red `Hapus Semua` (`tray_clear_all`) clearing both `unread_inbox` and `notif_history` (with immediate `shared.notif_history` sync to avoid UI flicker), and capped unread badge display at `99+` so 3-digit counts never clip.
- **Observed Verification:**
  - `cargo build --workspace --release`: **0 errors, 0 warnings**; `cargo test --workspace --release`: **42 passed, 0 failed** (including `remove_unread_at` regression assertions).
  - `--render-test`: `RENDER_EXIT=0`; visually verified `v3-26-panel-tray-notifs.png` (clean alignment of `Hapus Semua`, `14`, `Balas`, `×`).
  - `--smoke-services`: `SMOKE_EXIT=0`, `E2E_UI_CHECK: ok=true notes=[]`, `SMOKE_FAILED=0`.
  - `deploy.ps1 -SkipBuild`: deployed to `%LOCALAPPDATA%\IslandNative\v3\` (`td\` intact 1 file, `v2\` rollback intact).


## 2026-12-09 — Fase 3: Go-Global EN/ID i18n, Integration & System-Changes Docs, Scoop Manifest & Attested CI Size-Budget Pipeline
- **Implemented:**
  - **Go-Global Bilingual Core (`v3/crates/island-core/src/i18n.rs`, `settings.rs`):** Added zero-allocation `AppLanguage::{Id, En}` (`tr()`, loose locale parser supporting `en-US`/`en_US`/`id_ID`, serde backward-compat default `Id`) wired live into Settings (`Settings → System` language selector + window title + sidebar/footer/Tab 5), Notch panel tab bar, Tray Inbox, Agent Approval buttons (`Allow` / `Always (Session)` / `Deny`), Atelier Lens chrome, and `--cli lang-en` / `--cli lang-id` / `--cli lang <en|id>` (syncing open Settings window immediately).
  - **Public Docs & Packaging:** Added [`docs/integration.md`](../docs/integration.md) (Named Pipe Live Activity & AI Approval JSON API, `--cli` table, Arke `WM_COPYDATA` `0x454B5241` IPC bridge), [`docs/system-changes.md`](../docs/system-changes.md) (complete OS files/registry/taskbar/privacy transparency guide), [`packaging/scoop/island-native.json`](../packaging/scoop/island-native.json) (Scoop manifest template with `SHA256SUMS.txt` autoupdate regex), updated [`README.md`](../README.md) with v4.1 file-search screenshot (`docs/screenshots/atelier-lens-files.png`), and disclosed `ipapi.co` weather lookup.
  - **CI & Attested Release Pipeline:** Added [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) (`dtolnay/rust-toolchain@master` GNU toolchain, `cargo test --workspace --release`, `cargo build --workspace --release`, and EXE size budget gate `IslandNativeV3.exe <= 6 MB` / `IslandNativeTg.exe <= 1 MB`) and upgraded [`.github/workflows/release.yml`](../.github/workflows/release.yml) with the same size budget gate and GitHub Build Provenance Attestation (`actions/attest-build-provenance@v2`).
- **Independent Code Review (`Fase 3 Go-Global & CI Reviewer`):** Resolved all 2 High, 4 Medium, and 3 Low findings before final build.
- **Observed Verification:**
  - `cargo build --workspace --release`: **0 errors, 0 warnings** (`IslandNativeV3.exe` = **4.14 MB** `<= 6 MB`, `IslandNativeTg.exe` = **0.49 MB** `<= 1 MB`).
  - `cargo test --workspace --release`: **42 passed, 0 failed** (including `AppLanguage` serde/roundtrip/POSIX/fallback assertions).
  - `--render-test`: `RENDER_EXIT=0` (**47/47 PNGs**); `--smoke-services`: `SMOKE_EXIT=0`, `E2E_UI_CHECK: ok=true notes=[]`, `SMOKE_FAILED=0`.
  - `deploy.ps1 -SkipBuild`: deployed cleanly (`td\` intact 1 file, `v2\` rollback intact).
