# Intent: Argus-Inspired Windows Optimization v1

- **Date:** 2026-12-19
- **Status:** Confirmed by user
- **Repository:** IslandNative (`v3/`, MIT License, local worktree `optimize_islandnotif_argus`)
- **Inspiration (clean-room only):** Public architecture documentation and issues of [`Ray-lea/Argus`](https://github.com/Ray-lea/Argus) (AGPL-3.0-or-later — **no source code copied, linked, or forked**). Note: `git clone` was blocked by sandbox HTTP 403 policy; design is informed by public docs/README/issues only.

## Confirmed Statement of Intent

- **Outcome:** Add a clean-room native Rust Windows optimization and diagnostics suite to `IslandNative` that safely trims Windows overhead when running — covering:
  1. Startup Apps & non-system Scheduled Tasks Manager (`HKCU`/`HKLM` + non-system tasks)
  2. Windows Services Manager (non-critical services via opt-in privileged service)
  3. Threshold-gated RAM Working-Set Trim (manual or automatic only at RAM >= 85% with cooldown; default 5 minutes, configurable)
  4. Low-overhead NT API dynamic-cadence sampling engine + File Lock Finder & TCP/UDP Port Killer
- **User:** Single owner running Windows 11, using `IslandNative` as a lightweight desktop shell & ops hub.
- **Why now:** [`v3/crates/island-win/src/services/ops_guard.rs`](../../v3/crates/island-win/src/services/ops_guard.rs) currently provides basic disk/RAM/VPN monitoring, Top-4 RAM process group termination (2-step safe kill), and junction-safe `Clean Temp`. It lacks startup/task/service trimming, threshold-gated RAM trim, dynamic NT sampling, and file-lock/port diagnostics.
- **Success (acceptance targets):**
  - All 4 v1 capabilities live inside a lazy **native D2D/Mica Ops Manager Window** (`0 KB` RAM when closed) plus compact controls in the Notch Control Center (RAM Trim button, auto-trim threshold toggle, privileged service status/open button).
  - Every Startup/Task/Service mutation requires explicit per-item confirmation and writes an automatic rollback snapshot JSON supporting **1-click Restore**.
  - RAM Working-Set Trim runs only manually or automatically when RAM usage >= configured threshold (default 85%) with cooldown (default 300s) and skips protected/self processes.
  - `IslandNativeSvc.exe` (`crates/island-svc`) is **opt-in** via UI Install/Uninstall buttons and standalone `install-svc.ps1` / `uninstall-svc.ps1` scripts; when not installed, all non-admin features (`HKCU` startup, user-owned RAM trim, Restart Manager file locks, TCP/UDP port list, NT sampling) work cleanly.
  - Verification passes `cargo +stable-x86_64-pc-windows-gnu test --workspace`, release build, and `measure-mem.ps1` without regressing `IslandNativeV3.exe` idle footprint or touching `%LOCALAPPDATA%\IslandNative\td\`.
- **Constraints:**
  - Keep **MIT License**, Rust `edition = "2021"`, `windows = "0.58"`, GNU toolchain (`stable-x86_64-pc-windows-gnu`), zero GPUI, zero external runtime/bloat.
  - `IslandNativeV3.exe` stays **unprivileged**.
  - `IslandNativeSvc.exe` accepts **only** a strict versioned JSON-line whitelist over a Named Pipe secured by explicit DACL + caller token/SID validation (zero arbitrary shell/command execution).
  - Bilingual EN/ID chrome following `island_core::i18n::AppLanguage`.
- **Out of scope (v1):**
  - Persistent Process Rules (EcoQoS / CPU / I/O / Memory Priority / CPU Affinity)
  - Process Suspend / Resume
  - 30-day column-compressed historical database & kernel hardware sensor drivers (e.g., PawnIO)
  - Auto-disabling startup items or services without per-item user confirmation
  - Aggressive/continuous RAM or standby-list clearing without threshold + cooldown
  - MCP server integration
  - Forking, linking, or copying code from `Ray-lea/Argus`

## Minor Assumptions Locked
- New workspace crate name: `v3/crates/island-svc` producing binary `IslandNativeSvc.exe`.
- Default auto-trim settings: disabled by default (manual opt-in toggle), threshold `85%`, cooldown `300` seconds (configurable in Ops Manager / Settings).
