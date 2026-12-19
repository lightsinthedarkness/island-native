//! Strict versioned JSON-line whitelist dispatcher for `IslandNativeSvc`.
//! Zero shell execution; every request is validated before reaching OS handlers.

use crate::handlers;
use island_core::ops_opt::{
    validate_ipc_request, SvcRequest, SvcResponse, MAX_IPC_FRAME_BYTES, SVC_PROTOCOL_VERSION,
};

pub fn dispatch_raw_frame(raw: &[u8], client_pid: u32) -> SvcResponse {
    if raw.is_empty() {
        return err_resp("empty_request", "Request kosong");
    }
    if raw.len() > MAX_IPC_FRAME_BYTES {
        return err_resp("frame_too_large", "Ukuran request melewati batas 16 KiB");
    }
    let line = match std::str::from_utf8(raw) {
        Ok(s) => s.trim(),
        Err(_) => return err_resp("invalid_utf8", "Encoding UTF-8 tidak valid"),
    };
    let req: SvcRequest = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(_) => return err_resp("invalid_request", "Perintah tidak dikenal atau format JSON salah"),
    };
    if let Err(code) = validate_ipc_request(&req) {
        return err_resp(code, "Request ditolak oleh kebijakan whitelist");
    }
    dispatch_validated(req, client_pid)
}

fn dispatch_validated(req: SvcRequest, client_pid: u32) -> SvcResponse {
    match req {
        SvcRequest::Ping { .. } => SvcResponse::Pong {
            version: SVC_PROTOCOL_VERSION,
            elevated: handlers::is_current_process_elevated(),
        },
        SvcRequest::ListServices { .. } => match handlers::list_services() {
            Ok(items) => SvcResponse::Services { items },
            Err(m) => err_resp("list_services_failed", &m),
        },
        SvcRequest::SetServiceState { name, action, .. } => {
            match handlers::set_service_state(&name, action) {
                Ok(detail) => SvcResponse::Ok { detail },
                Err(m) => err_resp("service_state_failed", &m),
            }
        }
        SvcRequest::SetServiceStartType {
            name, start_type, ..
        } => match handlers::set_service_start_type(&name, start_type) {
            Ok(detail) => SvcResponse::Ok { detail },
            Err(m) => err_resp("service_start_type_failed", &m),
        },
        SvcRequest::SetHklmRunEnabled {
            value_name,
            hive_64,
            enabled,
            ..
        } => match handlers::set_hklm_run_enabled(&value_name, hive_64, enabled) {
            Ok(detail) => SvcResponse::Ok { detail },
            Err(m) => err_resp("hklm_run_failed", &m),
        },
        SvcRequest::SetScheduledTaskEnabled {
            task_path, enabled, ..
        } => match handlers::set_scheduled_task_enabled(&task_path, enabled) {
            Ok(detail) => SvcResponse::Ok { detail },
            Err(m) => err_resp("scheduled_task_failed", &m),
        },
        SvcRequest::TrimWorkingSetsElevated { exclude_pids, .. } => {
            let mut excludes = exclude_pids;
            excludes.push(client_pid);
            let report = handlers::trim_working_sets_elevated(&excludes);
            SvcResponse::TrimDone { report }
        }
        SvcRequest::CloseTcpConn {
            local_ip,
            local_port,
            remote_ip,
            remote_port,
            ..
        } => match handlers::close_tcp_conn(&local_ip, local_port, &remote_ip, remote_port) {
            Ok(detail) => SvcResponse::Ok { detail },
            Err(m) => err_resp("close_tcp_failed", &m),
        },
    }
}

fn err_resp(code: &str, message: &str) -> SvcResponse {
    SvcResponse::Err {
        code: code.to_string(),
        message: message.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatcher_rejects_oversized_unknown_bad_version_and_blocked_targets() {
        let huge = vec![b'a'; MAX_IPC_FRAME_BYTES + 1];
        assert!(matches!(dispatch_raw_frame(&huge, 100), SvcResponse::Err { code, .. } if code == "frame_too_large"));
        assert!(matches!(dispatch_raw_frame(br#"{"op":"exec_shell","cmd":"whoami"}"#, 100), SvcResponse::Err { code, .. } if code == "invalid_request"));
        assert!(matches!(dispatch_raw_frame(br#"{"op":"ping","version":99}"#, 100), SvcResponse::Err { code, .. } if code == "unsupported_version"));
        assert!(matches!(dispatch_raw_frame(br#"{"op":"set_service_state","version":1,"name":"RpcSs","action":"stop"}"#, 100), SvcResponse::Err { code, .. } if code == "service_blocked"));
        assert!(matches!(dispatch_raw_frame(br#"{"op":"set_scheduled_task_enabled","version":1,"task_path":"\\Microsoft\\Windows\\Update","enabled":false}"#, 100), SvcResponse::Err { code, .. } if code == "system_task_blocked"));
        assert!(matches!(dispatch_raw_frame(br#"{"op":"ping","version":1}"#, 100), SvcResponse::Pong { version: 1, .. }));
    }
}
