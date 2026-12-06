# IslandNative v3 (Rust) — Agent Map

## Workspace Layout (`v3/`)
- `crates/island-core`: Pure Rust (no Win32). State machine, inbox queue, springs, themes, tiling, launcher index, parsers/evaluators, settings + v2 migration.
- `crates/island-win`: Win32/WinRT platform layer (`windows` crate v0.58.0). D2D/DirectWrite caches, notch/dock/widget/lock/anim renderers, DPI, tray, hotkeys, crash-safe TaskbarManager, services.
- `crates/island-app`: Binary `IslandNativeV3.exe` (`#![windows_subsystem = "windows"]`). Notch, Dock, Desktop Widgets/Notes/Animations, Studio Lock Screen & Boot Intro, Atelier Lens, Settings UI, and orchestration.
- `crates/island-tg`: Binary `IslandNativeTg.exe`. Isolated TDLib JSON-line helper process loading `tdjson.dll`.
- `scripts/measure-mem.ps1`: WorkingSet/Private memory benchmark.
- `scripts/deploy.ps1`: Deploy to `%LOCALAPPDATA%\IslandNative\v3\` while keeping `td\` and `v2\` intact.

## Reference Spec
- Behavioral baseline: `..\v2\IslandNative.App\` (decompiled C# v2).

## Build & Verify Commands (GNU toolchain — `stable-x86_64-pc-windows-gnu`)
- Test: `cargo test --workspace` (runs `island-core` + `island-win`, `24` tests total)
- Build: `cargo build --workspace --release`
- Render preview PNGs: `.\target\release\IslandNativeV3.exe --render-test <outDir>` *(requires interactive `WinSta0\Default` desktop)*
- Measure memory: `powershell -ExecutionPolicy Bypass -File .\scripts\measure-mem.ps1`

## Runtime Data Paths (NEVER DELETE `td\`)
- Live Telegram TDLib session: `%LOCALAPPDATA%\IslandNative\td\` (**NEVER delete, move, or overwrite!**)
- Themes & wallpaper cache: `%LOCALAPPDATA%\IslandNative\themes\` (`retro-vintage.json`, `atelier-wp-retro-vintage-lofi4-*.png`, `retro-vintage-lockscreen.png`)
- Settings / state: `%LOCALAPPDATA%\IslandNative\v3-settings.json`, `v3-todos.json`, `v3-clipboard.json`, `v3-app.log`
- Deploy directory: `%LOCALAPPDATA%\IslandNative\v3\` (`v2\` stays intact for rollback)
