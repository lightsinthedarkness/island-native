# IslandNative Integration & Automation API

IslandNative exposes three lightweight, zero-dependency local interfaces so AI coding agents, shell scripts, and companion Windows utilities can integrate directly with the Notch, Launcher, and Desktop Shell.

---

## 1. Live Activity & AI Agent Approval Named Pipe

IslandNative runs a per-user Windows Named Pipe server:

```text
\\.\pipe\IslandNative-<USER_SID>
```

Find your current user SID in PowerShell:

```powershell
([System.Security.Principal.WindowsIdentity]::GetCurrent()).User.Value
```

### Protocol (Line-Delimited JSON)

Connect to the duplex byte pipe, write a single JSON line terminated by `\n`, and read back the JSON decision line (for approval requests).

#### Tool Permission Request (`PermissionRequest`)

Triggers an interactive Dynamic Island approval card (`Allow Once` / `Always (Session)` / `Deny`) with a 60-second safety timeout.

**Request:**
```json
{
  "hook_event_name": "PermissionRequest",
  "session_id": "claude-session-1",
  "agent_name": "Claude Code",
  "tool_name": "Bash",
  "tool_input": { "command": "cargo test --workspace" },
  "cwd": "C:\\Projects\\my-app"
}
```

**Response:**
```json
{"decision":"allow","always":false}
```
- `decision`: `"allow"` or `"deny"`
- `always`: `true` if the user clicked **Always** for the current session (subsequent identical `(session_id, tool_name)` requests auto-allow without prompting).

#### Session Activity Updates

Send `PreToolUse`, `PostToolUse`, `Notification`, or `Stop` events with `session_id` and `agent_name` to light up the Notch Live Activity pill and Multi-Session AI Agent Hub (`Control Center → Agents`).

#### PowerShell Example

```powershell
$sid = ([System.Security.Principal.WindowsIdentity]::GetCurrent()).User.Value
$pipe = New-Object System.IO.Pipes.NamedPipeClientStream(".", "IslandNative-$sid", [System.IO.Pipes.PipeDirection]::InOut)
$pipe.Connect(2000)
$writer = New-Object System.IO.StreamWriter($pipe)
$reader = New-Object System.IO.StreamReader($pipe)
$writer.AutoFlush = $true
$writer.WriteLine('{"hook_event_name":"PermissionRequest","agent_name":"MyAgent","tool_name":"Bash","tool_input":{"command":"git status"},"cwd":"."}')
$reader.ReadLine()
$pipe.Dispose()
```

---

## 2. Zero-RAM CLI Automation (`--cli`)

Trigger actions in a running `IslandNativeV3.exe` instance via Win32 `WM_CLI_COMMAND` (`0 ms` spawn overhead, exits `0` on success, `1` if IslandNative is not running, `2` on invalid argument):

| Command | Action |
|---|---|
| `IslandNativeV3.exe --cli launcher` | Toggle **Atelier Lens** (`Alt+Space`) |
| `IslandNativeV3.exe --cli lang-en` | Switch UI language to **English** live |
| `IslandNativeV3.exe --cli lang-id` | Switch UI language to **Bahasa Indonesia** live |
| `IslandNativeV3.exe --cli lang <en\|id>` | Set UI language by code |
| `IslandNativeV3.exe --cli tile-toggle` | Toggle opt-in Tiling Window Manager |
| `IslandNativeV3.exe --cli layout <bsp\|tall\|grid\|monocle>` | Switch Tiling layout |
| `IslandNativeV3.exe --cli widgets-toggle` | Toggle desktop widgets visibility |
| `IslandNativeV3.exe --cli sync-accent` | Re-extract vibrant accent color from current wallpaper |
| `IslandNativeV3.exe --cli theme-next` | Cycle custom JSON themes |
| `IslandNativeV3.exe --cli lock-screen` | Open pure-Rust Animated Studio Lock Screen |
| `IslandNativeV3.exe --cli login-intro` | Replay pure-Rust Retro CRT Login Intro (~2s) |
| `IslandNativeV3.exe --cli pin-top` | Toggle Always-On-Top on the foreground window |
| `IslandNativeV3.exe --cli awake` | Toggle Keep Awake (Caffeine mode) |
| `IslandNativeV3.exe --cli color-pick` | Pick `#RRGGBB` pixel color under cursor |
| `IslandNativeV3.exe --cli quit` | Exit cleanly and restore Windows Taskbar/work area |

---

## 3. Arke File Explorer IPC Bridge (`WM_COPYDATA`)

IslandNative ships with a built-in, clean-room, non-admin whole-drive Compact SoA File Index (`16 bytes/node`). When [Arke](https://github.com/Koimsurai/Arke) is also running on your machine (`ArkeWindow` window class detected), Atelier Lens automatically bridges compatible file queries to Arke on a background thread using Arke's public `WM_COPYDATA` JSON v1 interface:

- **Message ID (`dwData`):** `0x454B5241` (`"ARKE"` little-endian)
- **Timeout:** `260 ms` off the UI thread (zero UI stutter)
- **Fallback:** Automatically uses IslandNative's local Compact SoA index whenever Arke is not running, returns empty, or the user specifies advanced filters (`ext:`, `size:`, `dm:`, `type:`, `in:`).
- **Safe File Reveal (`Ctrl+Enter`):** Uses native Win32 `ILCreateFromPathW` + `SHOpenFolderAndSelectItems` / `ShellExecuteW` without spawning raw command-line arguments.
