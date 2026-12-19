# Implementation Plan: Argus-Inspired Windows Optimization v1

Reference spec: [`docs/specs/SPEC-argus-optimization-v1.md`](../docs/specs/SPEC-argus-optimization-v1.md)

## Architecture & Dependency Order

```text
Slice 1 (island-core)          Pure-Rust models, risk classifier, IPC whitelist validator, rollback store, trim gate, settings defaults
       │
       ├──► Slice 2 (island-win)   NT sampler (NtQuerySystemInformation + fallback), RAM trim, File Lock (rstrtmgr), Port table/closer
       ├──► Slice 3 (island-win)   Startup Apps (HKCU/HKLM read + HKCU write) & Non-system Scheduled Tasks enumerator
       └──► Slice 4 (island-svc)   Privileged Windows Service crate (IslandNativeSvc.exe), SDDL DACL/SID guard, strict whitelist dispatcher, install/uninstall scripts
                  │
                  ▼
            Slice 5 (island-win)   Named Pipe client (svc_ipc.rs) + ServiceRuntime wiring (dynamic cadence, auto-trim gate, ServiceCommand)
                  │
                  ▼
            Slice 6 (island-win + island-app)  OpsManagerWindowHost (D2D/Mica 5-tab lazy UI) + Notch compact Trim/Ops controls + docs/system-changes.md update
                  │
                  ▼
            Slice 7 (Verify & Review)  cargo test, release build, diff review, optional independent code-reviewer audit, Obsidian handoff
```

## Key Risks & Mitigations
1. **Privilege escalation on Named Pipe** → Explicit SDDL DACL (`SY`, `BA`, authorized user SID only), `PIPE_REJECT_REMOTE_CLIENTS`, caller token SID & integrity check via `ImpersonateNamedPipeClient`, strict enum whitelist, max 16 KiB frame, zero shell execution.
2. **Breaking Windows via disabled service/task** → Hardcoded `BLOCKED_SERVICES` + `\Microsoft\Windows\*` blocklist, risk badges (`Safe`/`Caution`/`Blocked`), fail-closed rollback snapshot written *before* mutation, 1-click Restore.
3. **Stutter from RAM trimming** → Default auto-trim `false`, threshold clamped `70..=95%` (default `85%`), cooldown clamped `60..=3600s` (default `300s`), `PROTECTED_PROCS`/PID<=4/self always skipped.
4. **Regressing `IslandNativeV3.exe` idle RAM** → Ops Manager Window created lazily and destroyed on close (`0 KB` idle), NT sampling uses reusable buffer + dynamic cadence (`6s` idle / `1.5s` open / `12s` hidden), zero new crates.io dependencies.
5. **GNU toolchain mismatch** → Always target `stable-x86_64-pc-windows-gnu` (matching `v3/rust-toolchain.toml`).
6. **Sandbox vs Interactive Desktop / UAC limits** → Keep unit/protocol/read-only live Win32 tests runnable in sandbox; explicitly document any live SCM install / interactive UI checks that require host UAC or `WinSta0\Default`.
