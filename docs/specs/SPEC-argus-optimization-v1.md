# Spec: Argus-Inspired Windows Optimization v1 (`argus-optimization-v1`)

> Clean-room design grounded in confirmed intent [`docs/intent/argus-optimization-v1.md`](../intent/argus-optimization-v1.md).
> Zero code copied from `Ray-lea/Argus` (AGPL-3.0-or-later). MIT-licensed, pure Rust `edition = "2021"`.

## 1. Objective
Extend `IslandNative` (`v3/`) with four safe, reversible Windows optimization and diagnostics capabilities so the desktop stays responsive and light while keeping `IslandNativeV3.exe` unprivileged and minimal at idle:
1. **Startup Apps & Non-system Scheduled Tasks Manager** — enumerate, inspect risk tier, enable/disable `HKCU`/`HKLM` Run entries, Startup folders, and non-Microsoft scheduled tasks, with automatic rollback snapshots and 1-click Restore.
2. **Windows Services Manager (non-critical)** — enumerate services, classify risk (`Safe`, `Caution`, `Blocked`), start/stop/change startup type (`Automatic`/`Manual`/`Disabled`) through opt-in `IslandNativeSvc.exe`, with strict blocklist protection and 1-click Restore.
3. **Threshold-Gated RAM Working-Set Trim** — manual button + optional auto-trim triggered strictly when RAM >= threshold (default `85%`, clamped `70..=95%`) with cooldown (default `300s`, clamped `60..=3600s`), skipping `PROTECTED_PROCS`, `System`/`Registry`/self PID, and reporting exact MB released.
4. **Low-Overhead NT Sampling Engine & File Lock / Port Killer** — replace repeated `CreateToolhelp32Snapshot` + per-PID `OpenProcess` polling with direct `ntdll!NtQuerySystemInformation(SystemProcessInformation)` (with automatic fallback to Toolhelp32), dynamic polling cadence (`open` vs `idle` vs `low-power/hidden`), Restart Manager (`rstrtmgr.dll`) File Lock Finder (plus optional elevated handle scan via `island-svc`), and `iphlpapi.dll` TCP/UDP port table viewer + TCP connection closer (`SetTcpEntry`) / owning-process terminator.

## 2. Tech Stack
- **Language / Toolchain:** Rust `edition = "2021"`, `stable-x86_64-pc-windows-gnu` (active system default is MSVC, so always invoke `cargo +stable-x86_64-pc-windows-gnu ...` outside `v3/` or run inside `v3/` where `rust-toolchain.toml` selects GNU).
- **Dependencies (existing workspace versions — zero new crates.io dependencies):**
  - `serde = { version = "1", features = ["derive"] }`
  - `serde_json = "1"`
  - `windows = "0.58"` (add `Win32_System_Services` feature only if needed; keep `ntdll.dll`, `rstrtmgr.dll`, `psapi.dll`, `iphlpapi.dll` dynamically loaded matching `hardware.rs` & `ops_guard.rs` patterns).
- **Rendering:** Pure software Direct2D / DirectWrite via `island_win::d2d::LayeredSurface` + Win32 Mica dark titlebar (`DWMWA_USE_IMMERSIVE_DARK_MODE`, `DWMWCP_ROUND`), identical to `SettingsWindowHost`.

## 3. Commands
Run inside `v3/` (or add `+stable-x86_64-pc-windows-gnu --manifest-path v3\Cargo.toml`):
- **Unit & integration tests:** `cargo +stable-x86_64-pc-windows-gnu test --manifest-path v3\Cargo.toml --workspace`
- **Release build:** `cargo +stable-x86_64-pc-windows-gnu build --manifest-path v3\Cargo.toml --workspace --release`
- **Memory benchmark:** `powershell -ExecutionPolicy Bypass -File v3\scripts\measure-mem.ps1`
- **Install privileged service (manual UAC):** `powershell -ExecutionPolicy Bypass -File v3\scripts\install-svc.ps1`
- **Uninstall privileged service (manual UAC):** `powershell -ExecutionPolicy Bypass -File v3\scripts\uninstall-svc.ps1`
- **Existing app deploy (keeps `td\` and `v2\` untouched):** `powershell -ExecutionPolicy Bypass -File v3\scripts\deploy.ps1`

## 4. Project Structure
```text
docs/
  intent/argus-optimization-v1.md      # Confirmed Statement of Intent
  specs/SPEC-argus-optimization-v1.md  # This specification
tasks/
  plan.md                              # Dependency-ordered vertical slice plan
  todo.md                              # Actionable slice checklist
v3/
  Cargo.toml                           # Add member "crates/island-svc"
  crates/
    island-core/src/
      ops_opt.rs                       # Pure-Rust models, risk classifier, whitelist validation, IPC protocol types, rollback snapshot store, trim gate math, dynamic cadence calculator
      settings.rs                      # Add serde-defaulted auto-trim settings (zero breaking changes)
    island-win/src/
      ops_draw.rs                      # Pure D2D/DirectWrite renderer + OpsHitMap for Ops Manager Window (860x600 DIP)
      notch_draw.rs                    # Add NotchHitMap hitboxes for Trim RAM & Ops Manager buttons
      notch_panels.rs                  # Add compact RAM Trim + service badge + Ops Manager launch button in Control Center
      services/
        nt_sampler.rs                  # NtQuerySystemInformation(SystemProcessInformation) process/RAM/CPU sampler + Toolhelp32 fallback
        ops_diag.rs                    # File Lock Finder (rstrtmgr.dll) + TCP/UDP port table (GetExtendedTcpTable/UdpTable) + SetTcpEntry closer + RAM working-set trim (EmptyWorkingSet)
        startup_tasks.rs               # HKCU/HKLM Run + Startup folder + non-system Task Scheduler XML/dir enumeration + safe enable/disable with rollback
        svc_ipc.rs                     # Named Pipe client for IslandNativeSvc + service status check + install/uninstall script launcher
        ops_guard.rs                   # Re-export/delegate to nt_sampler & ops_diag cleanly (zero regressions)
        mod.rs                         # Add ServiceCommand variants, dynamic cadence tick, auto-trim gate check, ServiceSharedState fields
    island-svc/
      Cargo.toml                       # Binary IslandNativeSvc.exe
      src/
        main.rs                        # Windows Service entrypoint (SCM StartServiceCtrlDispatcherW) + `--console-selftest` flag for non-SCM self-check
        acl.rs                         # Strict SDDL DACL (SYSTEM + Administrators + target interactive user SID) + caller token verification
        protocol.rs                    # Strict versioned whitelist dispatcher reusing island_core::ops_opt types (zero shell execution)
        handlers.rs                    # Safe Win32 implementations: Service control (OpenSCManagerW/ChangeServiceConfigW/StartServiceW/ControlService), HKLM Run toggle, Scheduled Task toggle, elevated EmptyWorkingSet, elevated TCP close, File Lock query
    island-app/src/
      ops_ui.rs                        # Lazy OpsManagerWindowHost (0 KB RAM when closed, mirrors SettingsWindowHost)
      main.rs                          # Wire OpsManagerWindowHost, Notch Trim/Ops buttons, and tray menu entry
  scripts/
    install-svc.ps1                    # Opt-in UAC installer (verifies binary path, creates LocalSystem service with manual/auto start, records install marker)
    uninstall-svc.ps1                  # Clean UAC uninstaller (stops service, deletes service, optionally restores snapshot & removes service artifacts)
```

## 5. Core Contracts & Security Boundaries

### 5.1 Privileged Named Pipe Protocol (`\\.\pipe\IslandNativeSvc-v1`)
- **Transport:** Message-mode / newline-delimited UTF-8 JSON, max frame size **16 KiB** (`MAX_IPC_FRAME_BYTES = 16_384`), synchronous request/response per connection with `5s` timeout, max `4` concurrent instances, `FILE_FLAG_FIRST_PIPE_INSTANCE` on primary instance.
- **DACL & Caller Verification (Defense in Depth):**
  - Pipe security descriptor explicitly allows **only**:
    - `SY` (`LocalSystem`, `GA`)
    - `BA` (`BUILTIN\Administrators`, `GA`)
    - The recorded authorized interactive user SID (or `IU` / Interactive only when installed with `-AllowInteractiveUser`, narrowed on first trusted registration / install-time SID argument to `install-svc.ps1 -UserSid <S-1-5-21-...>`).
    - Explicitly denies `NU` (Network) and `AN` (Anonymous) — plus `PIPE_REJECT_REMOTE_CLIENTS` flag.
  - On each request, handler calls `ImpersonateNamedPipeClient`, reads caller token SID via `GetTokenInformation(TokenUser)`, confirms caller SID matches authorized SID (or `Administrators`/`SYSTEM`), checks integrity level is not `Untrusted`/`Low`, then `RevertToSelf`.
  - **Zero arbitrary command execution:** No `cmd`, no `powershell`, no raw paths, no arbitrary registry keys, no raw `sc.exe` arguments.
- **Versioned Whitelist Schema (`island_core::ops_opt::SvcRequest` / `SvcResponse`):**
  ```rust
  pub const SVC_PROTOCOL_VERSION: u32 = 1;

  #[derive(Debug, Clone, Serialize, Deserialize)]
  #[serde(tag = "op", rename_all = "snake_case")]
  pub enum SvcRequest {
      Ping { version: u32 },
      ListServices { version: u32 },
      SetServiceState { version: u32, name: String, action: ServiceAction }, // Start | Stop | Restart
      SetServiceStartType { version: u32, name: String, start_type: ServiceStartType }, // Auto | Manual | Disabled
      SetHklmRunEnabled { version: u32, id: String, value_name: String, hive_64: bool, enabled: bool },
      SetScheduledTaskEnabled { version: u32, task_path: String, enabled: bool },
      TrimWorkingSetsElevated { version: u32, exclude_pids: Vec<u32> },
      CloseTcpConn { version: u32, local_ip: String, local_port: u16, remote_ip: String, remote_port: u16 },
  }
  ```
- **Server-Side Input Validation (Never Trust Client Alone):**
  - `version` must equal `SVC_PROTOCOL_VERSION` (`1`), else reject `UnsupportedVersion`.
  - `name` (Windows service): `1..=256` chars matching `[A-Za-z0-9_.\- ]`, must NOT match `BLOCKED_SERVICES` (case-insensitive: `rpcss`, `dcomlaunch`, `lsm`, `samss`, `wininit`, `winmgmt`, `eventlog`, `bfe`, `mpssvc`, `windefend`, `securityhealthservice`, `plugplay`, `power`, `profsvc`, `nsi`, `dhcp`, `dnscache`, `netman`, `netprofm`, `audiosrv`, `audioendpointbuilder`, `themes`, `schedule`, `cryptsvc`, `trustedinstaller`, `wuauserv`, `keyiso`, `vaultsvc`, `stateRepository`, `brokerinfrastructure`, `coremessagingregistrar`, `islandnativesvc`, etc.).
  - `value_name` (HKLM Run): `1..=256` chars, no NUL/control chars, strictly scoped to `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run` (or `WOW6432Node`) and matching approved disabled backup subkey `HKLM\SOFTWARE\IslandNative\DisabledRun`.
  - `task_path` (Scheduled Task): must start with `\`, must NOT start with `\Microsoft\Windows\` (case-insensitive), must NOT contain `..` or control chars, `1..=256` chars.
  - `SetTcpEntry`: only valid IPv4 dotted quad + non-zero port, sets `MIB_TCP_STATE_DELETE_TCB` strictly for TCPv4.
  - `TrimWorkingSetsElevated`: always enforces server-side `PROTECTED_PROCS` + PID `<= 4` + self PID exclusion regardless of `exclude_pids`.

### 5.2 Rollback Snapshot Schema (`%LOCALAPPDATA%\IslandNative\v3-ops-rollback.json`)
Atomic write (`*.json.tmp` → `fs::rename`), bounded to latest `200` entries (oldest pruned only for already-restored entries; un-restored entries kept up to cap `200` with explicit warning if full):
```json
{
  "SchemaVersion": 1,
  "Entries": [
    {
      "Id": "svc:SysMain:1766080000000",
      "TimestampMs": 1766080000000,
      "Kind": "ServiceStartType",
      "Target": "SysMain",
      "DisplayName": "SysMain",
      "PreviousValue": "Auto",
      "NewValue": "Manual",
      "Restored": false
    }
  ]
}
```
Supported `Kind` values: `StartupHkcu`, `StartupHklm`, `ScheduledTask`, `ServiceStartType`, `ServiceState`.
Before applying any mutation, the service client records the snapshot entry first (fail-closed: if snapshot save fails, abort mutation).

### 5.3 AppSettings Additions (backward-compatible, `#[serde(default)]`)
- `ops_auto_trim_enabled: bool` (default `false`)
- `ops_ram_trim_threshold_pct: u8` (default `85`, clamped `70..=95`)
- `ops_ram_trim_cooldown_sec: u32` (default `300`, clamped `60..=3600`)

### 5.4 Dynamic Sampling Cadence (`island_core::ops_opt::compute_poll_interval_ticks`)
Tick base = `150ms` in `services_worker_loop`:
- Ops Window open (`ops_win_open`): `10` ticks (`1.5s`)
- Hardware Notch panel open (`hw_panel_open`): `10` ticks (`1.5s`)
- Idle desktop (`!open && !high_ram`): `40` ticks (`6.0s`)
- Idle + elevated RAM watch (`ops_auto_trim_enabled` && RAM >= threshold - 5%): `20` ticks (`3.0s`)
- Fullscreen/low-power hidden mode: `80` ticks (`12.0s`)

### 5.5 D2D/Mica Ops Manager Window Layout (`860 × 600` DIP, `0 KB` RAM when closed)
Mirrors `SettingsWindowHost` (`LayeredSurface` + `WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX` + dark Mica titlebar + `WS_EX_APPWINDOW`):
- **Sidebar (`196` DIP, `#101012`):**
  - Header: `IslandNative Ops` + privilege badge (`Non-Admin` orange / `Service Aktif` green)
  - 5 Tabs: **Ringkasan & RAM**, **Startup & Tasks**, **Services**, **File Lock**, **Port & Koneksi**
  - Footer: **Install / Uninstall Service** button (runs `install-svc.ps1` / `uninstall-svc.ps1` with UAC) + **Rollback (`N`)** counter badge.
- **Main Pane (`#18181B`):**
  - Top bar: Search/filter input (where applicable) + Refresh button + status toast strip.
  - **Ringkasan & RAM:** CPU/RAM/Disk cards, manual **`Trim RAM Sekarang`** button + exact freed MB readout, Auto-Trim toggle + threshold (`70–95%`) / cooldown (`1–60m`) steppers, NT sampler indicator, and **Rollback Log** list with 1-click **`Restore`** per entry.
  - **Startup & Tasks:** Scrollable table (`Name`, `Sumber: HKCU/HKLM/Task`, `Risiko`, `Status`, `Toggle` button with 2-step confirm for `HKLM`/Caution items).
  - **Services:** Scrollable table (`Nama`, `Tipe`, `Status`, `Risiko`, `Start/Stop`, `Startup Type` cycle) — shows clean banner with `Install Service` action if `IslandNativeSvc` is offline.
  - **File Lock:** Native text path input + `Browse…` dialog + `Cari Pengunci` button → lists locking PIDs/names via `rstrtmgr.dll` (and safe 2-step `Tutup` respecting `PROTECTED_PROCS`).
  - **Port & Koneksi:** Filter box (`8080`, `TCP`, `UDP`, `LISTEN`) → lists active ports with PID/Process name + `Tutup Koneksi` (TCPv4 via `SetTcpEntry` or elevated via service) & safe 2-step `Tutup Proses`.
- **Notch Control Center (compact additions only):**
  - In `RAM` sub-tab header/footer: compact **`Trim`** pill button + tiny **`Ops ↗`** button launching `OpsManagerWindowHost` + subtle service status dot.

## 6. Code Style Example
Follow existing repository conventions: pure Rust logic in `island-core` with zero Win32 imports and deterministic unit tests; dynamic DLL loaders using `OnceLock<Option<usize>>` + `LoadLibraryW`/`GetProcAddress` in `island-win`; bilingual `lang.tr("ID", "EN")` for user-facing labels.

```rust
pub fn should_auto_trim(ram_pct: f32, threshold_pct: u8, enabled: bool, now_ms: i64, last_trim_ms: i64, cooldown_sec: u32) -> bool {
    if !enabled {
        return false;
    }
    let cooldown_ms = (cooldown_sec.clamp(60, 3600) as i64) * 1000;
    if last_trim_ms > 0 && now_ms.saturating_sub(last_trim_ms) < cooldown_ms {
        return false;
    }
    ram_pct >= (threshold_pct.clamp(70, 95) as f32)
}
```

## 7. Testing Strategy
- **Unit tests (`island-core/tests/ops_opt_tests.rs` & inline module tests):**
  - Risk classification (`Safe` / `Caution` / `Blocked`) for critical Windows services, protected processes, and `\Microsoft\Windows\*` tasks.
  - `SvcRequest` validation: version mismatch, path traversal (`..`), control chars, blocked services, invalid IPv4/port, oversized frames.
  - `should_auto_trim` gate (disabled, below threshold, within cooldown, boundary exact match, elapsed cooldown).
  - Rollback snapshot JSON round-trip, atomic save, cap pruning (preserving un-restored entries).
  - Dynamic cadence tick computation.
  - `AppSettings` backward-compatible deserialization (missing new fields keep safe defaults).
- **Platform tests (`island-win`):**
  - `nt_sampler`: returns valid processes including current PID, sorted descending by RAM, falls back gracefully without panicking.
  - `ops_diag`: `query_file_locks` detects lock on a temp file opened exclusively by current test process (or skips cleanly if OS forbids self-lock); `list_active_ports` succeeds and parses valid ports; `trim_working_sets` skips `PROTECTED_PROCS` and self PID.
  - `startup_tasks`: enumerates `HKCU` Run + non-system scheduled tasks read-only without mutating live OS config.
- **Privileged service tests (`island-svc`):**
  - Protocol dispatcher unit tests (rejects unknown ops, bad version, blocked services, path traversal, `\Microsoft\Windows\` tasks).
  - `--console-selftest` smoke check verifying ACL string builder and handler guards without requiring SCM install.
- **Final Verification:**
  - `cargo +stable-x86_64-pc-windows-gnu test --manifest-path v3\Cargo.toml --workspace`
  - `cargo +stable-x86_64-pc-windows-gnu build --manifest-path v3\Cargo.toml --workspace --release`
  - `powershell -ExecutionPolicy Bypass -File v3\scripts\measure-mem.ps1` (if runnable in this environment; otherwise explicitly note any desktop/SCM checks requiring interactive host UAC).

## 8. Boundaries
- **Always:** Keep `MIT` license; validate every IPC request server-side against strict whitelists; write rollback snapshots before mutating OS config; skip `PROTECTED_PROCS` and `BLOCKED_SERVICES`; run GNU workspace tests before reporting done; update `docs/system-changes.md` for new optional service/rollback touchpoints.
- **Ask first:** Changing existing `td\` or `v2\` behavior; running `install-svc.ps1` / modifying live Windows Services or `HKLM` on the user's machine; adding external crates.io dependencies.
- **Never:** Copy/embed `Ray-lea/Argus` AGPL-3.0 code; add arbitrary shell execution to `IslandNativeSvc.exe`; silently install a `LocalSystem` service; mutate `HKLM` or system services without explicit per-item user action; touch `%LOCALAPPDATA%\IslandNative\td\`.

## 9. Success Criteria
1. `docs/intent/argus-optimization-v1.md`, `docs/specs/SPEC-argus-optimization-v1.md`, `tasks/plan.md`, and `tasks/todo.md` committed in workspace.
2. `island-core`, `island-win`, `island-svc`, and `island-app` compile cleanly in `--release` on `stable-x86_64-pc-windows-gnu` with zero new crates.io dependencies.
3. All unit/platform/protocol tests pass (`cargo test --workspace`).
4. Control Center Notch exposes `Trim` + `Ops ↗` + service status dot; `OpsManagerWindowHost` opens lazily (`0 KB` RAM closed) with all 5 tabs and bilingual EN/ID chrome.
5. `install-svc.ps1` and `uninstall-svc.ps1` enforce clean install/uninstall lifecycle without altering `deploy.ps1`'s `td\`/`v2\` safety checks.
6. Live SCM installation, interactive UAC flow, and `WinSta0\Default` visual screenshot checks clearly marked verified or unverified depending on sandbox capability.
