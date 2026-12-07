use crate::notch_draw::AgentApprovalView;
use crate::system::{now_unix_ms, to_wide};
use island_core::parsers::parse_agent_hook_payload;
use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentDecision {
    AllowOnce,
    AllowAlwaysSession,
    Deny,
}

#[derive(Debug, Clone)]
pub enum AgentPipeEvent {
    Activity {
        session_id: String,
        agent_name: String,
        is_active: bool,
        summary: String,
    },
    ApprovalRequest {
        session_id: String,
        view: AgentApprovalView,
        started_ms: i64,
        responder: Arc<Mutex<Option<Sender<AgentDecision>>>>,
    },
    ApprovalExpired {
        session_id: String,
        started_ms: i64,
    },
}

pub struct AgentPipeServer {
    pub pipe_name: String,
    stop: Arc<AtomicBool>,
}

impl AgentPipeServer {
    pub fn start(event_tx: Sender<AgentPipeEvent>) -> Self {
        let pipe_name = format!(r"\\.\pipe\IslandNative-{}", current_user_sid_or_name());
        Self::start_with_name(pipe_name, event_tx)
    }

    pub fn start_with_name(pipe_name: String, event_tx: Sender<AgentPipeEvent>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let pname = pipe_name.clone();
        let always_allowed = Arc::new(Mutex::new(HashSet::<String>::new()));

        let _ = std::thread::Builder::new()
            .name("island-agent-pipe".into())
            .spawn(move || {
                pipe_listen_loop(&pname, stop_bg, event_tx, always_allowed);
            });

        Self { pipe_name, stop }
    }
}

impl Drop for AgentPipeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn current_user_sid_or_name() -> String {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() {
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            if len > 0 {
                let mut buf = vec![0u8; len as usize];
                if GetTokenInformation(
                    token,
                    TokenUser,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    len,
                    &mut len,
                )
                .is_ok()
                {
                    let user = &*(buf.as_ptr() as *const TOKEN_USER);
                    let mut sid_str = PWSTR::null();
                    if ConvertSidToStringSidW(user.User.Sid, &mut sid_str).is_ok()
                        && !sid_str.is_null()
                    {
                        let s = sid_str.to_string().unwrap_or_default();
                        let _ = LocalFree(HLOCAL(sid_str.0 as *mut c_void));
                        let _ = CloseHandle(token);
                        if !s.is_empty() {
                            return s;
                        }
                    }
                }
            }
            let _ = CloseHandle(token);
        }
    }
    std::env::var("USERNAME").unwrap_or_else(|_| "user".into())
}

fn pipe_listen_loop(
    pipe_name: &str,
    stop: Arc<AtomicBool>,
    event_tx: Sender<AgentPipeEvent>,
    always_allowed: Arc<Mutex<HashSet<String>>>,
) {
    let wname = to_wide(pipe_name);
    let mut first = true;
    while !stop.load(Ordering::Relaxed) {
        let pipe = unsafe {
            let open_mode = if first {
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE
            } else {
                PIPE_ACCESS_DUPLEX
            };
            CreateNamedPipeW(
                PCWSTR(wname.as_ptr()),
                open_mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                8,
                65536,
                65536,
                0,
                None,
            )
        };
        first = false;
        if pipe.is_invalid() {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }

        let connected = unsafe {
            ConnectNamedPipe(pipe, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED
        };
        if !connected || stop.load(Ordering::Relaxed) {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            continue;
        }

        let tx = event_tx.clone();
        let aa = always_allowed.clone();
        let raw_handle = pipe.0 as isize;
        let _ = std::thread::spawn(move || {
            handle_pipe_client(HANDLE(raw_handle as *mut c_void), tx, aa);
        });
    }
}

fn handle_pipe_client(
    pipe: HANDLE,
    event_tx: Sender<AgentPipeEvent>,
    always_allowed: Arc<Mutex<HashSet<String>>>,
) {
    let mut buf = vec![0u8; 8192];
    let mut total = Vec::new();
    loop {
        let mut read = 0u32;
        let ok = unsafe { ReadFile(pipe, Some(&mut buf), Some(&mut read), None).is_ok() };
        if !ok || read == 0 {
            break;
        }
        total.extend_from_slice(&buf[..read as usize]);
        if total.contains(&b'\n') || total.len() >= 32768 {
            break;
        }
    }

    let line = String::from_utf8_lossy(&total)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();

    if !line.is_empty() {
        let parsed = parse_agent_hook_payload(&line);
        let (agent_name, session_id) = extract_agent_identity(&line);
        if parsed.event_name.eq_ignore_ascii_case("PermissionRequest") {
            let tool_key = format!(
                "{}\x1f{}",
                session_id.to_ascii_lowercase(),
                parsed.tool_name.to_ascii_lowercase()
            );
            let already_allowed = always_allowed
                .lock()
                .map(|g| g.contains(&tool_key))
                .unwrap_or(false);
            let decision = if already_allowed {
                AgentDecision::AllowAlwaysSession
            } else {
                let (d_tx, d_rx): (Sender<AgentDecision>, Receiver<AgentDecision>) = mpsc::channel();
                let started_ms = now_unix_ms();
                let view = AgentApprovalView {
                    agent_name: agent_name.clone(),
                    tool_name: parsed.tool_name.clone(),
                    command_preview: parsed.command_preview.clone(),
                    cwd: parsed.cwd.clone(),
                    progress: 1.0,
                };
                let _ = event_tx.send(AgentPipeEvent::ApprovalRequest {
                    session_id: session_id.clone(),
                    view,
                    started_ms,
                    responder: Arc::new(Mutex::new(Some(d_tx))),
                });
                let dec = match d_rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(d) => d,
                    Err(_) => {
                        let _ = event_tx.send(AgentPipeEvent::ApprovalExpired {
                            session_id: session_id.clone(),
                            started_ms,
                        });
                        AgentDecision::Deny
                    }
                };
                if dec == AgentDecision::AllowAlwaysSession {
                    if let Ok(mut g) = always_allowed.lock() {
                        g.insert(tool_key);
                    }
                }
                dec
            };
            let resp = format!(
                "{{\"decision\":\"{}\",\"always\":{}}}\n",
                if decision == AgentDecision::Deny {
                    "deny"
                } else {
                    "allow"
                },
                decision == AgentDecision::AllowAlwaysSession
            );
            unsafe {
                let mut written = 0u32;
                let _ = WriteFile(pipe, Some(resp.as_bytes()), Some(&mut written), None);
                let _ = FlushFileBuffers(pipe);
            }
        } else if parsed.event_name.eq_ignore_ascii_case("Stop")
            || parsed.event_name.eq_ignore_ascii_case("SessionEnd")
        {
            let _ = event_tx.send(AgentPipeEvent::Activity {
                session_id,
                agent_name,
                is_active: false,
                summary: String::new(),
            });
        } else if !parsed.event_name.is_empty() {
            let summary = if parsed.tool_name.is_empty() {
                parsed.event_name
            } else {
                parsed.tool_name
            };
            let _ = event_tx.send(AgentPipeEvent::Activity {
                session_id,
                agent_name,
                is_active: true,
                summary,
            });
        }
    }

    unsafe {
        let _ = DisconnectNamedPipe(pipe);
        let _ = CloseHandle(pipe);
    }
}

fn extract_agent_identity(raw_json: &str) -> (String, String) {
    let val = serde_json::from_str::<serde_json::Value>(raw_json).ok();
    let agent = val
        .as_ref()
        .and_then(|v| {
            v.get("agent")
                .or_else(|| v.get("agent_name"))
                .or_else(|| v.get("client"))
                .and_then(|s| s.as_str())
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Claude Code")
        .to_string();
    let session_id = val
        .as_ref()
        .and_then(|v| {
            v.get("session_id")
                .or_else(|| v.get("sessionId"))
                .and_then(|s| s.as_str())
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("pipe:{}", s))
        .unwrap_or_else(|| format!("pipe:{}", agent.to_ascii_lowercase()));
    (agent, session_id)
}
