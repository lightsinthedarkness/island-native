# System Changes & Transparency Guide

IslandNative runs **100% per-user without Administrator privileges (zero UAC prompts)** and makes no permanent modifications to Windows system files. Every OS touchpoint is documented below along with how it is restored on exit, toggle-off, or uninstall.

---

## 1. Local Files Written (`%LOCALAPPDATA%\IslandNative\`)

All binaries, settings, caches, and logs stay strictly inside a single user-owned directory:

| Path | Purpose |
|---|---|
| `v3\IslandNativeV3.exe` | Main Pure Rust desktop shell binary |
| `v3\IslandNativeTg.exe` | Optional isolated TDLib helper process |
| `v3-settings.json` | User settings (UTF-8 JSON, atomic save) |
| `v3-frecency.json` | 14-day exponential-decay launch/file frecency scores |
| `v3-todos.json` | Local Calendar & To-Do items |
| `v3-clipboard.json` | Local Smart Clipboard text/pin history |
| `v3-app.log` | Runtime error diagnostics (zero private message bodies logged) |
| `v3-crash.log` | Structured panic diagnostics if an unexpected crash occurs |
| `themes\` | Custom JSON theme palettes and optional user wallpaper cache |
| `clip-images\clip-*.png` | Bounded local clipboard image history cache |
| `td\` | Optional Telegram TDLib encrypted local session (created only if you sign in) |

No files are written to `C:\Windows`, `C:\Program Files`, or `HKLM`.

---

## 2. Registry Entries (`HKCU` Only)

| Registry Key | When Written | Cleaned on Uninstall? |
|---|---|---|
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\IslandNative` | Only when **Start with Windows** is enabled or installed via `install.ps1` | Yes |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\IslandNativeV3` | Written by `install.ps1` so Windows *Installed Apps* can uninstall cleanly | Yes |

Virtual Desktop status (`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops`) is **read-only**.

---

## 3. Windows Taskbar & Desktop Safety Guarantees

- **Optional Taskbar Replacement (`ReplaceTaskbar`):** Disabled by default. When enabled, IslandNative hides `Shell_TrayWnd` and expands the desktop work area (`SPI_SETWORKAREA`).
  - **Clean Exit Restore:** Closing IslandNative (`Ctrl+Alt+Q`, Tray → Quit, or `--cli quit`) immediately restores the Windows Taskbar and original work area.
  - **Panic Restore Hook:** `TaskbarManager::install_panic_restore_hook()` guarantees the Windows Taskbar and work area are restored automatically even on an unexpected panic, while writing diagnostics to `v3-crash.log`.
- **Clean Desktop Icons:** Uses Windows' standard `SHELLDLL_DefView` visibility toggle (`WM_COMMAND 0x7402`) — **never moves, hides attributes, or deletes any file on your Desktop**. Toggle icons back on anytime via **Settings → Appearance / Atelier** or the desktop note card toggle (`Ikon: Tampil`).
- **Wallpaper & Lock Screen Sync:** Backs up your original desktop wallpaper path in `OriginalWallpaperBackup` and restores the desktop wallpaper automatically when toggled off or uninstalled. If you synced a custom Windows 11 Lock Screen image, you can change it back anytime via **Windows Settings → Personalization → Lock screen**.

---

## 4. Read-Only OS & Drive Access

- **Universal Windows Notifications:** Reads `%LOCALAPPDATA%\Microsoft\Windows\Notifications\wpndatabase.db` in **SQLite read-only URI mode (`?mode=ro`)** via Windows' built-in `winsqlite3.dll`, closing the handle immediately after each poll.
- **Whole-Drive File Indexer:** Walks local fixed drives with Win32 `FindFirstFileExW` (`FindExInfoBasic`) without Admin elevation, skipping system/build directories (`Windows`, `ProgramData`, `$Recycle.Bin`, `node_modules`, `.git`, `target`) and never traversing symlinks/junctions.
- **Quick Preview Security Guard:** Automatically refuses to read sensitive files (`.env*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.kdbx`, `id_rsa*`, `id_ed25519*`, `*secret*`, `*credential*`, `*password*`, `*token*`), UNC network shares (`\\server\...`), offline/cloud-only placeholders (OneDrive/iCloud), and oversized images (`> 512 KB` or `> 2048×2048`).

---

## 5. Clean Uninstall

Uninstall from **Windows Settings → Apps → Installed Apps → IslandNative v3**, or run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File "$env:LOCALAPPDATA\IslandNative\v3\uninstall.ps1"
```

Pass `-PurgeData` to also remove `%LOCALAPPDATA%\IslandNative` completely.

---

## 6. Optional Privileged Ops Service (`IslandNativeSvc`) & Rollback Snapshots

Starting with the Argus-inspired optimization module (`docs/specs/SPEC-argus-optimization-v1.md`):

- **Default:** `IslandNativeV3.exe` remains **100% unprivileged**. Non-admin features (`HKCU` Startup/Folder toggles, user-level threshold-gated RAM trim, NT API dynamic sampling, Restart Manager file locks, TCP/UDP port listing) work without installing any service.
- **Rollback file:** `%LOCALAPPDATA%\IslandNative\v3-ops-rollback.json` records the previous state of every Startup/Task/Service mutation before applying it (fail-closed if unreadable/corrupt) so changes can be restored with 1 click.
- **Opt-in Service (`v3\scripts\install-svc.ps1`):** Copies `IslandNativeSvc.exe` into `%ProgramFiles%\IslandNativeSvc\` (ACL: `SYSTEM:F`, `Administrators:F`, `Users:RX`), stores the authorized user SID at `HKLM\SOFTWARE\IslandNative\Service\AuthorizedSid`, and registers `IslandNativeSvc` (`start= demand`). It accepts **only** a strict versioned whitelist JSON-line protocol over `\\.\pipe\IslandNativeSvc-v1` (explicit SDDL DACL denying Network/Anonymous, `PIPE_REJECT_REMOTE_CLIENTS`, caller SID + integrity check, zero arbitrary shell execution).
- **Clean Removal:** Run `powershell -NoProfile -ExecutionPolicy Bypass -File v3\scripts\uninstall-svc.ps1` (UAC) to stop/delete the service, remove `%ProgramFiles%\IslandNativeSvc\`, and clean `HKLM\SOFTWARE\IslandNative\Service`.

