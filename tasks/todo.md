# Tasks: Argus-Inspired Windows Optimization v1

- [x] **Slice 0: Intent, Spec & Plan**
  - Files: `docs/intent/argus-optimization-v1.md`, `docs/specs/SPEC-argus-optimization-v1.md`, `tasks/plan.md`, `tasks/todo.md`
  - Acceptance: Spec covers objective, tech stack, commands, structure, security/IPC protocol, rollback schema, testing, boundaries, success criteria.

- [x] **Slice 1: Core contracts & pure-Rust safety logic (`island-core`)**
  - Files: `v3/crates/island-core/src/ops_opt.rs`, `v3/crates/island-core/src/lib.rs`, `v3/crates/island-core/src/settings.rs`, `v3/crates/island-core/tests/ops_opt_tests.rs`
  - Acceptance: Types (`SvcRequest`, `SvcResponse`, `ServiceItem`, `StartupItem`, `FileLockItem`, `PortConnItem`, `RollbackEntry`, `RollbackStore`, `OpsSnapshot`), risk classifiers, strict whitelist validators, `should_auto_trim`, `compute_poll_interval_ticks`, `AppSettings` backward-compatible fields.
  - Verify: `cargo +stable-x86_64-pc-windows-gnu test --manifest-path v3\Cargo.toml -p island-core` — **36 passed; 0 failed** (3 lib + 27 `core_tests` + 6 `ops_opt_tests`), exit 0.

- [x] **Slice 2: NT API sampler, RAM trim & File Lock / Port diagnostics (`island-win`)**
  - Files: `v3/crates/island-win/src/services/nt_sampler.rs`, `v3/crates/island-win/src/services/ops_diag.rs`, `v3/crates/island-win/src/services/ops_guard.rs`
  - Acceptance: `NtQuerySystemInformation(SystemProcessInformation)` with reusable buffer & Toolhelp32 fallback; safe `trim_working_sets`; `query_file_locks` via `rstrtmgr.dll`; `list_active_ports` via `iphlpapi.dll`; `close_tcp_ipv4_conn` via `SetTcpEntry` (ESTABLISHED + owning-PID guard); `LOAD_LIBRARY_SEARCH_SYSTEM32`.
  - Verify: `cargo +stable-x86_64-pc-windows-gnu test --manifest-path v3\Cargo.toml --workspace` — exit 0.

- [x] **Slice 3: Startup Apps & non-system Scheduled Tasks (`island-win`)**
  - Files: `v3/crates/island-win/src/services/startup_tasks.rs`, `v3/crates/island-win/src/services/services_mgr.rs`
  - Acceptance: Enumerate `HKCU`/`HKLM` Run + Startup folders + non-system scheduled tasks; safe `HKCU` Run (with compensating rollback) & User Startup folder toggles; read-only service list + `query_island_svc_status_and_pid()` with aligned `Vec<u64>` buffers.
  - Verify: Included in workspace tests (exit 0; note `OpenSCManagerW` returned `0x80070005` and `RmStartSession` returned error `29` in restricted sandbox token, handled gracefully).

- [x] **Slice 4: Privileged Windows Service (`island-svc`) & install/uninstall scripts**
  - Files: `v3/Cargo.toml`, `v3/crates/island-svc/Cargo.toml`, `v3/crates/island-svc/src/main.rs`, `v3/crates/island-svc/src/acl.rs`, `v3/crates/island-svc/src/protocol.rs`, `v3/crates/island-svc/src/handlers.rs`, `v3/scripts/install-svc.ps1`, `v3/scripts/uninstall-svc.ps1`
  - Acceptance: Canonical SDDL (`D:P(D;;GA;;;NU)(D;;GA;;;AN)(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x0012019b;;;{sid})S:(ML;;NW;;;ME)`), single persistent `FILE_FLAG_OVERLAPPED` pipe (`nMaxInstances = 1`), stop event, 2.5s I/O deadline, auth after 1st byte, single-handle service validation (no TOCTOU), `QueryFullProcessImageNameW` handle check in trim/TCP close, `New-Service` quoted `PathName` assertion, SID-based `icacls`, SHA-256 hash verification.
  - Verify: `island-svc` unit tests (2/2 pass), `install-svc.ps1`/`uninstall-svc.ps1` AST parse (0 errors), `IslandNativeSvc.exe --console-selftest` → `selftest ok: sddl_valid=true pong=true blocked_rejected=true` (exit 0).

- [x] **Slice 5: Named Pipe client & `ServiceRuntime` integration (`island-win`)**
  - Files: `v3/crates/island-win/src/services/svc_ipc.rs`, `v3/crates/island-win/src/services/ops_worker.rs`, `v3/crates/island-win/src/services/mod.rs`
  - Acceptance: Overlapped pipe client with `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION` & `GetNamedPipeServerProcessId` check; script lookup strictly relative to `current_exe()`; fail-closed rollback snapshots + `StartupFolder` base-name normalization; dynamic cadence; auto-trim gate with cooldown.
  - Verify: Included in workspace tests (exit 0).

- [x] **Slice 6: Lazy D2D/Mica Ops Manager Window & Notch controls (`island-win` + `island-app`)**
  - Files: `v3/crates/island-win/src/ops_draw.rs`, `v3/crates/island-win/src/notch_draw.rs`, `v3/crates/island-win/src/notch_panels.rs`, `v3/crates/island-win/src/lib.rs`, `v3/crates/island-app/src/ops_ui.rs`, `v3/crates/island-app/src/main.rs`, `docs/system-changes.md`
  - Acceptance: 5-tab `OpsManagerWindowHost` (860×600 DIP, `0 KB` RAM closed, async background file picker eliminating `WM_TIMER` modal re-entrancy, `WM_NCDESTROY` cleanup, EN/ID bilingual, 2-step confirms, 1-click Restore); Notch Control Center `Trim` pill + `Ops ↗` button + service dot.
  - Verify: `cargo +stable-x86_64-pc-windows-gnu build --manifest-path v3\Cargo.toml --workspace --release` — exit 0 (`IslandNativeV3.exe` 4.43 MB, `IslandNativeSvc.exe` 0.52 MB, `IslandNativeTg.exe` 0.50 MB).

- [x] **Slice 7: Full Verification, Independent Review & Handoff** *(live interactive UAC/SCM & `WinSta0\Default` checks noted below as unverified in sandbox)*
  - Security reviews: `77754455-9a65-4ae1-9d7f-f9b43fa3bcf1` & `94a2c536-c269-4112-aa29-7266758c0f47` — all P0/P1 and key P2 findings fixed.
  - Tests & release build: **58 passed; 0 failed** (exit 0) and `--release` build (exit 0, 0 warnings).
  - Unverified (requires host interactive desktop / UAC): live `install-svc.ps1` / `uninstall-svc.ps1` SCM lifecycle, live elevated pipe round-trip, `RmStartSession` & `OpenSCManagerW` under standard user token, `measure-mem.ps1` idle WorkingSet, and visual screenshot inspection of `OpsManagerWindowHost`.
