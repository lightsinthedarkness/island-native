//! Fail-closed orchestration helpers for Ops Manager commands inside `services_worker_loop`.
//! Keeps `services/mod.rs` concise while enforcing rollback snapshots before every mutation.

use crate::services::ops_diag::{close_tcp_ipv4_conn, list_active_ports, query_file_locks, trim_working_sets};
use crate::services::services_mgr::{list_services_readonly, query_island_svc_status};
use crate::services::startup_tasks::{
    list_startup_and_tasks, set_hkcu_run_enabled, set_user_startup_folder_enabled,
};
use crate::services::svc_ipc::{call_island_svc, launch_svc_script, ping_island_svc};
use crate::services::nt_sampler::is_nt_sampler_available;
use crate::system::now_unix_ms;
use island_core::ops_opt::{
    OpsRuntimeStatus, RiskLevel, RollbackEntry, RollbackKind, RollbackStore, ServiceAction,
    ServiceItem, ServiceRunState, ServiceStartType, StartupItem, StartupSource, SvcRequest,
    SvcResponse, TrimReport, SVC_PROTOCOL_VERSION,
};
use std::path::PathBuf;

pub struct OpsController {
    rollback_path: PathBuf,
    rollback: Result<RollbackStore, String>,
    pub status: OpsRuntimeStatus,
    pub startup_items: Vec<StartupItem>,
    pub service_items: Vec<ServiceItem>,
    pub auto_trim_enabled: bool,
    pub trim_threshold_pct: u8,
    pub trim_cooldown_sec: u32,
    pub last_auto_trim_ms: i64,
    pub ops_win_open: bool,
    pub hidden_low_power: bool,
}

impl OpsController {
    pub fn load(data_dir: &PathBuf) -> Self {
        let rollback_path = data_dir.join("v3-ops-rollback.json");
        let rollback = RollbackStore::load(&rollback_path);
        let (svc_installed, svc_running) = query_island_svc_status();
        let svc_version = if svc_running {
            ping_island_svc().map(|(v, _)| v)
        } else {
            None
        };
        let (last_message, last_error) = match &rollback {
            Ok(_) => (String::new(), false),
            Err(e) => (
                format!("Peringatan: rollback snapshot rusak ({e}); mutasi dinonaktifkan"),
                true,
            ),
        };
        Self {
            rollback_path,
            rollback,
            status: OpsRuntimeStatus {
                svc_installed,
                svc_running,
                svc_version,
                nt_sampler_active: is_nt_sampler_available(),
                last_trim: None,
                last_message,
                last_error,
                poll_interval_ms: 6000,
            },
            startup_items: Vec::new(),
            service_items: Vec::new(),
            auto_trim_enabled: false,
            trim_threshold_pct: island_core::ops_opt::DEFAULT_RAM_TRIM_THRESHOLD_PCT,
            trim_cooldown_sec: island_core::ops_opt::DEFAULT_RAM_TRIM_COOLDOWN_SEC,
            last_auto_trim_ms: 0,
            ops_win_open: false,
            hidden_low_power: false,
        }
    }

    pub fn rollback_entries(&self) -> Vec<RollbackEntry> {
        self.rollback
            .as_ref()
            .map(|s| s.entries.clone())
            .unwrap_or_default()
    }

    pub fn refresh_svc_status(&mut self) {
        let (inst, run) = query_island_svc_status();
        self.status.svc_installed = inst;
        self.status.svc_running = run;
        self.status.svc_version = if run {
            ping_island_svc().map(|(v, _)| v)
        } else {
            None
        };
        self.status.nt_sampler_active = is_nt_sampler_available();
    }

    pub fn refresh_lists(&mut self) {
        self.refresh_svc_status();
        self.startup_items = list_startup_and_tasks();
        if let Ok(items) = list_services_readonly() {
            self.service_items = items;
        }
    }

    fn set_msg(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status.last_message = msg.into();
        self.status.last_error = is_err;
    }

    fn record_and_save(&mut self, entry: RollbackEntry) -> Result<String, String> {
        let store = self
            .rollback
            .as_mut()
            .map_err(|e| format!("Rollback snapshot rusak ({e}); mutasi dibatalkan"))?;
        let id = entry.id.clone();
        store.record_entry(entry).map_err(|e| format!("Rollback penuh/gagal ({e})"))?;
        store
            .save_atomic(&self.rollback_path)
            .map_err(|e| format!("Gagal menyimpan rollback: {e}"))?;
        Ok(id)
    }

    fn revert_unsaved_or_failed_entry(&mut self, id: &str) {
        if let Ok(store) = self.rollback.as_mut() {
            store.entries.retain(|e| e.id != id);
            let _ = store.save_atomic(&self.rollback_path);
        }
    }

    pub fn run_trim(&mut self, automatic: bool) -> TrimReport {
        self.refresh_svc_status();
        let report = if self.status.svc_running {
            match call_island_svc(&SvcRequest::TrimWorkingSetsElevated {
                version: SVC_PROTOCOL_VERSION,
                exclude_pids: vec![std::process::id()],
            }) {
                Ok(SvcResponse::TrimDone { report }) => {
                    let mut r = report;
                    r.automatic = automatic;
                    r
                }
                _ => trim_working_sets(&[], automatic, false),
            }
        } else {
            trim_working_sets(&[], automatic, false)
        };
        if automatic {
            self.last_auto_trim_ms = report.timestamp_ms;
        }
        self.set_msg(
            format!(
                "RAM Trim: {} MB dilegakan ({} proses, skip {})",
                report.freed_mb, report.processes_trimmed, report.processes_skipped
            ),
            false,
        );
        self.status.last_trim = Some(report.clone());
        report
    }

    pub fn toggle_startup(&mut self, id: &str) {
        let Some(item) = self.startup_items.iter().find(|x| x.id == id).cloned() else {
            self.set_msg("Item startup tidak ditemukan; klik Muat Ulang", true);
            return;
        };
        if item.risk == RiskLevel::Blocked {
            self.set_msg("Item startup sistem dilindungi", true);
            return;
        }
        let target_enabled = !item.enabled;
        let kind = match item.source {
            StartupSource::HkcuRun => RollbackKind::StartupHkcu,
            StartupSource::HklmRun | StartupSource::HklmWow64Run => RollbackKind::StartupHklm,
            StartupSource::UserFolder => RollbackKind::StartupFolder,
            StartupSource::CommonFolder => {
                self.set_msg("Folder AllUsers startup bersifat baca-saja di v1", true);
                return;
            }
            StartupSource::ScheduledTask => RollbackKind::ScheduledTask,
        };
        let ts = now_unix_ms();
        let rb_target = match item.source {
            StartupSource::HklmWow64Run => format!("wow64:{}", item.key_ref),
            StartupSource::UserFolder => item
                .key_ref
                .strip_suffix(".island-disabled")
                .unwrap_or(&item.key_ref)
                .to_string(),
            _ => item.key_ref.clone(),
        };
        if matches!(
            item.source,
            StartupSource::HklmRun | StartupSource::HklmWow64Run | StartupSource::ScheduledTask
        ) {
            self.refresh_svc_status();
            if !self.status.svc_running {
                self.set_msg("Install & jalankan IslandNativeSvc untuk mengubah item HKLM/Task", true);
                return;
            }
        }
        let entry_id = format!("rb:{}:{ts}", item.id);
        if let Err(e) = self.record_and_save(RollbackEntry {
            id: entry_id.clone(),
            timestamp_ms: ts,
            kind,
            target: rb_target,
            display_name: item.name.clone(),
            previous_value: if item.enabled { "enabled" } else { "disabled" }.into(),
            new_value: if target_enabled { "enabled" } else { "disabled" }.into(),
            restored: false,
        }) {
            self.set_msg(e, true);
            return;
        }

        let res = match item.source {
            StartupSource::HkcuRun => set_hkcu_run_enabled(&item.key_ref, target_enabled).map(|_| ()),
            StartupSource::UserFolder => {
                set_user_startup_folder_enabled(&item.key_ref, target_enabled).map(|_| ())
            }
            StartupSource::HklmRun | StartupSource::HklmWow64Run => {
                match call_island_svc(&SvcRequest::SetHklmRunEnabled {
                    version: SVC_PROTOCOL_VERSION,
                    value_name: item.key_ref.clone(),
                    hive_64: item.source == StartupSource::HklmRun,
                    enabled: target_enabled,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Ok(_) => Err("Respons tidak terduga".into()),
                    Err(e) => Err(e),
                }
            }
            StartupSource::ScheduledTask => {
                match call_island_svc(&SvcRequest::SetScheduledTaskEnabled {
                    version: SVC_PROTOCOL_VERSION,
                    task_path: item.key_ref.clone(),
                    enabled: target_enabled,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Ok(_) => Err("Respons tidak terduga".into()),
                    Err(e) => Err(e),
                }
            }
            StartupSource::CommonFolder => Err("Baca-saja".into()),
        };

        match res {
            Ok(()) => {
                self.startup_items = list_startup_and_tasks();
                self.set_msg(
                    format!(
                        "{} → {}",
                        item.name,
                        if target_enabled { "Aktif" } else { "Nonaktif" }
                    ),
                    false,
                );
            }
            Err(e) => {
                // Keep rollback entry on ambiguous errors so user never loses recovery history
                if e.contains("dilindungi") || e.contains("tidak ditemukan") || e.contains("diblokir") {
                    self.revert_unsaved_or_failed_entry(&entry_id);
                }
                self.set_msg(e, true);
            }
        }
    }

    pub fn toggle_service_run(&mut self, name: &str) {
        let Some(svc) = self.service_items.iter().find(|s| s.name == name).cloned() else {
            self.set_msg("Service tidak ditemukan", true);
            return;
        };
        if svc.risk == RiskLevel::Blocked {
            self.set_msg("Service sistem dilindungi", true);
            return;
        }
        self.refresh_svc_status();
        if !self.status.svc_running {
            self.set_msg("Install & jalankan IslandNativeSvc untuk mengubah service", true);
            return;
        }
        let running = svc.state == ServiceRunState::Running;
        let action = if running {
            ServiceAction::Stop
        } else {
            ServiceAction::Start
        };
        let ts = now_unix_ms();
        let entry_id = format!("rb:svc-run:{name}:{ts}");
        if let Err(e) = self.record_and_save(RollbackEntry {
            id: entry_id.clone(),
            timestamp_ms: ts,
            kind: RollbackKind::ServiceState,
            target: name.to_string(),
            display_name: svc.display_name.clone(),
            previous_value: if running { "running" } else { "stopped" }.into(),
            new_value: if running { "stopped" } else { "running" }.into(),
            restored: false,
        }) {
            self.set_msg(e, true);
            return;
        }
        match call_island_svc(&SvcRequest::SetServiceState {
            version: SVC_PROTOCOL_VERSION,
            name: name.to_string(),
            action,
        }) {
            Ok(SvcResponse::Ok { detail }) => {
                if let Ok(items) = list_services_readonly() {
                    self.service_items = items;
                }
                self.set_msg(detail, false);
            }
            Ok(SvcResponse::Err { message, .. }) => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg(message, true);
            }
            Err(e) => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg(e, true);
            }
            _ => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg("Respons service tidak valid", true);
            }
        }
    }

    pub fn cycle_service_start(&mut self, name: &str) {
        let Some(svc) = self.service_items.iter().find(|s| s.name == name).cloned() else {
            self.set_msg("Service tidak ditemukan", true);
            return;
        };
        if svc.risk == RiskLevel::Blocked {
            self.set_msg("Service sistem dilindungi", true);
            return;
        }
        self.refresh_svc_status();
        if !self.status.svc_running {
            self.set_msg("Install & jalankan IslandNativeSvc untuk mengubah service", true);
            return;
        }
        let next = svc.start_type.next_safe_cycle();
        let ts = now_unix_ms();
        let entry_id = format!("rb:svc-ty:{name}:{ts}");
        if let Err(e) = self.record_and_save(RollbackEntry {
            id: entry_id.clone(),
            timestamp_ms: ts,
            kind: RollbackKind::ServiceStartType,
            target: name.to_string(),
            display_name: svc.display_name.clone(),
            previous_value: format!("{:?}", svc.start_type),
            new_value: format!("{next:?}"),
            restored: false,
        }) {
            self.set_msg(e, true);
            return;
        }
        match call_island_svc(&SvcRequest::SetServiceStartType {
            version: SVC_PROTOCOL_VERSION,
            name: name.to_string(),
            start_type: next,
        }) {
            Ok(SvcResponse::Ok { detail }) => {
                if let Ok(items) = list_services_readonly() {
                    self.service_items = items;
                }
                self.set_msg(detail, false);
            }
            Ok(SvcResponse::Err { message, .. }) => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg(message, true);
            }
            Err(e) => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg(e, true);
            }
            _ => {
                self.revert_unsaved_or_failed_entry(&entry_id);
                self.set_msg("Respons service tidak valid", true);
            }
        }
    }

    pub fn restore_entry(&mut self, entry_id: &str) {
        let Some(entry) = self
            .rollback
            .as_ref()
            .ok()
            .and_then(|s| s.entries.iter().find(|e| e.id == entry_id).cloned())
        else {
            self.set_msg("Snapshot rollback tidak ditemukan", true);
            return;
        };
        if entry.restored {
            return;
        }
        let prev_enabled = match entry.previous_value.to_ascii_lowercase().as_str() {
            "enabled" => Some(true),
            "disabled" => Some(false),
            _ => None,
        };
        let res = match entry.kind {
            RollbackKind::StartupHkcu => {
                let Some(en) = prev_enabled else {
                    self.set_msg("Nilai rollback startup tidak dikenali (fail-closed)", true);
                    return;
                };
                set_hkcu_run_enabled(&entry.target, en).map(|_| ())
            }
            RollbackKind::StartupFolder => {
                let Some(en) = prev_enabled else {
                    self.set_msg("Nilai rollback folder startup tidak dikenali (fail-closed)", true);
                    return;
                };
                let base = entry
                    .target
                    .strip_suffix(".island-disabled")
                    .unwrap_or(&entry.target);
                let cur_name = if en {
                    format!("{base}.island-disabled")
                } else {
                    base.to_string()
                };
                set_user_startup_folder_enabled(&cur_name, en).map(|_| ())
            }
            RollbackKind::StartupHklm => {
                let Some(en) = prev_enabled else {
                    self.set_msg("Nilai rollback HKLM tidak dikenali (fail-closed)", true);
                    return;
                };
                let (hive_64, vname) = if let Some(rest) = entry.target.strip_prefix("wow64:") {
                    (false, rest.to_string())
                } else {
                    (true, entry.target.clone())
                };
                match call_island_svc(&SvcRequest::SetHklmRunEnabled {
                    version: SVC_PROTOCOL_VERSION,
                    value_name: vname,
                    hive_64,
                    enabled: en,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons tidak valid".into()),
                }
            }
            RollbackKind::ScheduledTask => {
                let Some(en) = prev_enabled else {
                    self.set_msg("Nilai rollback task tidak dikenali (fail-closed)", true);
                    return;
                };
                match call_island_svc(&SvcRequest::SetScheduledTaskEnabled {
                    version: SVC_PROTOCOL_VERSION,
                    task_path: entry.target.clone(),
                    enabled: en,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons tidak valid".into()),
                }
            }
            RollbackKind::ServiceState => {
                let action = match entry.previous_value.to_ascii_lowercase().as_str() {
                    "running" => ServiceAction::Start,
                    "stopped" => ServiceAction::Stop,
                    _ => {
                        self.set_msg("Status service sebelumnya tidak dikenali (fail-closed)", true);
                        return;
                    }
                };
                match call_island_svc(&SvcRequest::SetServiceState {
                    version: SVC_PROTOCOL_VERSION,
                    name: entry.target.clone(),
                    action,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons tidak valid".into()),
                }
            }
            RollbackKind::ServiceStartType => {
                let st = match entry.previous_value.as_str() {
                    "Auto" => ServiceStartType::Auto,
                    "Manual" => ServiceStartType::Manual,
                    "Disabled" => ServiceStartType::Disabled,
                    _ => {
                        self.set_msg("Tipe startup sebelumnya tidak bisa dipulihkan otomatis", true);
                        return;
                    }
                };
                match call_island_svc(&SvcRequest::SetServiceStartType {
                    version: SVC_PROTOCOL_VERSION,
                    name: entry.target.clone(),
                    start_type: st,
                }) {
                    Ok(SvcResponse::Ok { .. }) => Ok(()),
                    Ok(SvcResponse::Err { message, .. }) => Err(message),
                    Err(e) => Err(e),
                    _ => Err("Respons tidak valid".into()),
                }
            }
        };

        match res {
            Ok(()) => {
                if let Ok(store) = self.rollback.as_mut() {
                    let _ = store.mark_restored(entry_id);
                    let _ = store.save_atomic(&self.rollback_path);
                }
                self.refresh_lists();
                self.set_msg(format!("Dipulihkan: {}", entry.display_name), false);
            }
            Err(e) => self.set_msg(format!("Restore gagal: {e}"), true),
        }
    }

    pub fn close_tcp(&mut self, local_ip: String, local_port: u16, remote_ip: String, remote_port: u16) {
        let res = if self.status.svc_running {
            match call_island_svc(&SvcRequest::CloseTcpConn {
                version: SVC_PROTOCOL_VERSION,
                local_ip: local_ip.clone(),
                local_port,
                remote_ip: remote_ip.clone(),
                remote_port,
            }) {
                Ok(SvcResponse::Ok { detail }) => Ok(detail),
                Ok(SvcResponse::Err { message, .. }) => Err(message),
                Err(e) => Err(e),
                _ => Err("Respons tidak valid".into()),
            }
        } else {
            close_tcp_ipv4_conn(&local_ip, local_port, &remote_ip, remote_port)
                .map(|_| format!("{local_ip}:{local_port} ditutup"))
        };
        match res {
            Ok(m) => self.set_msg(m, false),
            Err(e) => self.set_msg(e, true),
        }
    }

    pub fn query_locks(&mut self, path: &str) -> (Vec<island_core::ops_opt::FileLockItem>, String) {
        match query_file_locks(path) {
            Ok(items) => {
                self.set_msg(format!("Ditemukan {} pengunci file", items.len()), false);
                (items, String::new())
            }
            Err(e) => {
                self.set_msg(e.clone(), true);
                (Vec::new(), e)
            }
        }
    }

    pub fn query_ports(&self, filter: &str) -> Vec<island_core::ops_opt::PortConnItem> {
        list_active_ports(filter, 200)
    }

    pub fn trigger_svc_install(&mut self, install: bool) {
        match launch_svc_script(install) {
            Ok(()) => self.set_msg(
                if install {
                    "Installer IslandNativeSvc diluncurkan (UAC)"
                } else {
                    "Uninstaller IslandNativeSvc diluncurkan (UAC)"
                },
                false,
            ),
            Err(e) => self.set_msg(e, true),
        }
    }
}
