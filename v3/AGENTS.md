# IslandNative v3 (Rust) — Agent Map

## Workspace Layout (`v3/`)
- `crates/island-core`: Pure Rust (no Win32). State machine, springs, shapes, settings + v2 migration, parsers/evaluators, hit-test/edge-wake/dock math, bot expression logic.
- `crates/island-win`: Win32/WinRT platform layer (`windows` crate). Layered software D2D renderer, WIC PNG export, DPI, tray, hotkeys, crash-safe TaskbarManager, services.
- `crates/island-app`: Binary `IslandNativeV3.exe` (`#![windows_subsystem = "windows"]`). Notch, Dock, Settings, TG-login views & orchestration.
- `crates/island-tg`: Binary `IslandNativeTg.exe`. Isolated TDLib JSON-line helper process loading `tdjson.dll`.
- `scripts/measure-mem.ps1`: 60s WorkingSet/Private memory benchmark.
- `scripts/deploy.ps1`: Release build, stop v2/v3, deploy to `%LOCALAPPDATA%\IslandNative\v3\`.

## Reference Spec
- Behavioral source of truth: `..\v2\IslandNative.App\` (decompiled C# v2).

## Build & Verify Commands (GNU toolchain only — no MSVC / no C compiler)
- Build: `cargo build --workspace` / `cargo build --workspace --release`
- Test: `cargo test --workspace`
- Render test PNGs: `.\target\release\IslandNativeV3.exe --render-test <outDir>`
- Measure memory: `powershell -ExecutionPolicy Bypass -File .\scripts\measure-mem.ps1`

## Runtime Data Paths (NEVER DELETE `td\`)
- Live Telegram TDLib session: `%LOCALAPPDATA%\IslandNative\td\` (**NEVER delete, move, or overwrite!**)
- Settings / state: `%LOCALAPPDATA%\IslandNative\v3-settings.json`, `v3-todos.json`, `v3-clipboard.json`, `v3-app.log`
- Deploy directory: `%LOCALAPPDATA%\IslandNative\v3\` (v2 stays intact in `%LOCALAPPDATA%\IslandNative\v2\` for rollback)
