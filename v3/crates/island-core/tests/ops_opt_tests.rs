use island_core::ops_opt::{
    classify_service_risk, classify_startup_risk, classify_task_risk, compute_hw_poll_ticks,
    is_protected_process_name, should_auto_trim, validate_ipc_request, validate_run_value_name,
    validate_service_name, validate_task_path, validate_tcp_close, RiskLevel, RollbackEntry,
    RollbackKind, RollbackStore, ServiceAction, ServiceStartType, StartupSource, SvcRequest,
    MAX_ROLLBACK_ENTRIES, SVC_PROTOCOL_VERSION,
};
use island_core::settings::AppSettings;

#[test]
fn service_risk_and_whitelist_guards_block_critical_services() {
    assert_eq!(
        classify_service_risk("RpcSs", r"C:\Windows\system32\svchost.exe -k rpcss"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("WinDefend", r"C:\ProgramData\Microsoft\Windows Defender\MsMpEng.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("IslandNativeSvc", r"C:\Users\u\IslandNativeSvc.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("DiagTrack", r"C:\Windows\System32\svchost.exe -k utcsvc"),
        RiskLevel::Safe
    );
    assert_eq!(
        classify_service_risk("Spooler", r"C:\Windows\System32\spoolsv.exe"),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_service_risk("CustomDriver", r"%SystemRoot%\System32\drivers\custom.sys"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("CustomSys", r"\SystemRoot\System32\lsass.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("CustomSvcHost", r"system32\svchost.exe -k netsvcs"),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_service_risk("ekrnEpfw", r"C:\Program Files\ESET\ESET Security\ekrn.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("efwd", r"C:\Program Files\ESET\ESET Security\efwd.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_service_risk("epfw", r"C:\Program Files\Other\helper.exe"),
        RiskLevel::Blocked
    );
    // Isolated path-based blocks with unblocked service name, vendor folder variants, and double slashes
    for blocked_path in [
        r"C:\Program Files\ESET\ESET Security\helper.exe",
        r"C:\Program Files\\Bitdefender Antivirus Free\vsserv.exe",
        r"C:\Program Files (x86)\Kaspersky Lab\Kaspersky 21.3\avp21.exe",
        r"C:\Program Files\Malwarebytes\Anti-Malware\helper.exe",
        r"C:\Program Files\CrowdStrike\helper.exe",
        r"C:\Program Files\Palo Alto Networks\GlobalProtect\helper.exe",
        r"C:\Program Files\Tailscale\helper.exe",
    ] {
        assert_eq!(
            classify_service_risk("CustomVendorHelper", blocked_path),
            RiskLevel::Blocked,
            "expected Blocked for {blocked_path}"
        );
    }
    // Vendor token in CLI arguments must not cause a false-positive Blocked classification
    assert_eq!(
        classify_service_risk(
            "CustomSyncTool",
            r#""C:\Program Files\MyApp\sync.exe" --state C:\data\tailscale\app.conf"#
        ),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_service_risk("RtkBtManServ", r"C:\Windows\RtkBtManServ.exe"),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_service_risk("AMD Crash Defender Service", r"C:\Windows\System32\DriverStore\amdfendrsr.exe"),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_service_risk("CustomUpdater", r"C:\Program Files\App\updater.exe"),
        RiskLevel::Caution
    );

    assert!(validate_service_name("DiagTrack").is_ok());
    assert!(validate_service_name("ekrnEpfw").is_err());
    assert!(validate_service_name("efwd").is_err());
    assert!(validate_service_name("epfw").is_err());
    assert!(validate_service_name("wuauserv").is_err());
    assert!(validate_service_name("RpcSs").is_err());
    assert!(validate_service_name("tcpip").is_err());
    assert!(validate_service_name("fltmgr").is_err());
    assert!(validate_service_name("bad;cmd").is_err());
    assert!(validate_service_name("  lead").is_err());
    assert!(validate_service_name("").is_err());
}

#[test]
fn task_and_run_validators_prevent_traversal_and_system_targets() {
    assert!(validate_task_path(r"\MyApp\Updater").is_ok());
    assert!(validate_task_path(r"\Microsoft\Windows\UpdateOrchestrator\Schedule Scan").is_err());
    assert!(validate_task_path(r"\Microsoft\Windows").is_err());
    assert!(validate_task_path(r"\Microsoft\Defender\Scan").is_err());
    assert!(validate_task_path(r"\Microsoft\Defender").is_err());
    assert!(validate_task_path(r"\Microsoft\Windows Defender\Scheduled Scan").is_err());
    assert!(validate_task_path(r"\\Microsoft\Windows\Foo").is_err());
    assert!(validate_task_path(r"\Microsoft\\Windows\Foo").is_err());
    assert!(validate_task_path(r"\Microsoft\.\Windows\Foo").is_err());
    assert!(validate_task_path(r"\Foo\..\Microsoft\Windows\Bar").is_err());
    assert!(validate_task_path(r#"\MyApp\"Bad""#).is_err());
    assert!(validate_task_path(r"\MyApp\Bad%Var").is_err());
    assert!(validate_task_path(r"\MyApp\Trail\").is_err());
    assert!(validate_task_path("Relative\\Task").is_err());
    assert!(validate_task_path(r"\Bad/Slash").is_err());
    assert_eq!(classify_task_risk(r"\Microsoft\Windows\NetTrace\Gather"), RiskLevel::Blocked);
    assert_eq!(classify_task_risk(r"\Microsoft\Windows Defender\Scan"), RiskLevel::Blocked);
    assert_eq!(classify_task_risk(r"\Microsoft\EdgeUpdateTask"), RiskLevel::Caution);
    assert_eq!(classify_task_risk(r"\GoogleUpdateTask"), RiskLevel::Safe);

    assert!(validate_run_value_name("Discord").is_ok());
    assert!(validate_run_value_name("IslandNative").is_err());
    assert!(validate_run_value_name("SecurityHealth").is_err());
    assert!(validate_run_value_name("WindowsDefender").is_err());
    assert!(validate_run_value_name("   ").is_err());
    assert!(validate_run_value_name("bad\nname").is_err());
    assert_eq!(
        classify_startup_risk(StartupSource::HkcuRun, "SecurityHealth", "systray.exe"),
        RiskLevel::Blocked
    );
    assert_eq!(
        classify_startup_risk(StartupSource::HklmRun, "FooApp", r"C:\Program Files\Foo.exe"),
        RiskLevel::Caution
    );
    assert_eq!(
        classify_startup_risk(StartupSource::HkcuRun, "FooApp", r"C:\Users\u\Foo.exe"),
        RiskLevel::Safe
    );
}

#[test]
fn ipc_request_validation_rejects_bad_version_and_invalid_tcp() {
    assert!(validate_ipc_request(&SvcRequest::Ping {
        version: SVC_PROTOCOL_VERSION,
    })
    .is_ok());
    assert!(validate_ipc_request(&SvcRequest::Ping { version: 99 }).is_err());
    assert!(validate_ipc_request(&SvcRequest::SetServiceState {
        version: SVC_PROTOCOL_VERSION,
        name: "lsass".into(),
        action: ServiceAction::Stop,
    })
    .is_err());
    assert!(validate_ipc_request(&SvcRequest::SetServiceStartType {
        version: SVC_PROTOCOL_VERSION,
        name: "DiagTrack".into(),
        start_type: ServiceStartType::Other,
    })
    .is_err());
    assert!(validate_ipc_request(&SvcRequest::CloseTcpConn {
        version: SVC_PROTOCOL_VERSION,
        local_ip: "127.0.0.1".into(),
        local_port: 8080,
        remote_ip: "127.0.0.1".into(),
        remote_port: 51234,
    })
    .is_ok());
    assert!(validate_tcp_close("999.0.0.1", 80, "1.1.1.1", 443).is_err());
    assert!(validate_tcp_close("+1.2.3.4", 80, "1.1.1.1", 443).is_err());
    assert!(validate_tcp_close("01.2.3.4", 80, "1.1.1.1", 443).is_err());
    assert!(validate_tcp_close(" 1.2.3.4 ", 80, "1.1.1.1", 443).is_err());
    assert!(validate_tcp_close("127.0.0.1", 0, "1.1.1.1", 443).is_err());
    assert!(validate_ipc_request(&SvcRequest::SetHklmRunEnabled {
        version: SVC_PROTOCOL_VERSION,
        value_name: "WindowsDefender".into(),
        hive_64: true,
        enabled: false,
    })
    .is_err());
    assert!(validate_ipc_request(&SvcRequest::SetScheduledTaskEnabled {
        version: SVC_PROTOCOL_VERSION,
        task_path: r"\Microsoft\Windows".into(),
        enabled: false,
    })
    .is_err());
    assert!(validate_ipc_request(&SvcRequest::TrimWorkingSetsElevated {
        version: SVC_PROTOCOL_VERSION,
        exclude_pids: vec![10; 257],
    })
    .is_err());
    assert!(is_protected_process_name("IslandNativeSvc.exe"));
    assert!(is_protected_process_name("mpdefendercoreservice.exe"));
    assert!(is_protected_process_name("explorer.exe"));
    assert!(!is_protected_process_name("notepad.exe"));
}

#[test]
fn auto_trim_gate_and_dynamic_cadence_behave_safely() {
    assert!(!should_auto_trim(95.0, 85, false, 1_000_000, 0, 300));
    assert!(!should_auto_trim(f32::NAN, 85, true, 1_000_000, 0, 300));
    assert!(!should_auto_trim(f32::INFINITY, 85, true, 1_000_000, 0, 300));
    assert!(!should_auto_trim(84.9, 85, true, 1_000_000, 0, 300));
    assert!(should_auto_trim(85.0, 85, true, 1_000_000, 0, 300));
    // Blocked during cooldown (and on backward wall-clock jump)
    assert!(!should_auto_trim(92.0, 85, true, 1_100_000, 1_000_000, 300));
    assert!(!should_auto_trim(92.0, 85, true, 900_000, 1_000_000, 300));
    // Allowed after cooldown elapsed (clamped to 60..=3600s)
    assert!(should_auto_trim(92.0, 85, true, 1_060_000, 1_000_000, 0));
    assert!(!should_auto_trim(92.0, 85, true, 1_059_999, 1_000_000, 0));
    assert!(should_auto_trim(92.0, 85, true, 4_600_000, 1_000_000, 99_999));
    assert!(!should_auto_trim(92.0, 85, true, 4_599_999, 1_000_000, 99_999));
    // Threshold clamped to 70..=95
    assert!(!should_auto_trim(69.0, 10, true, 1_000_000, 0, 300));
    assert!(should_auto_trim(70.0, 10, true, 1_000_000, 0, 300));

    assert_eq!(compute_hw_poll_ticks(true, false, false, 40.0, 85, false), 10);
    assert_eq!(compute_hw_poll_ticks(false, true, false, 40.0, 85, false), 10);
    assert_eq!(compute_hw_poll_ticks(false, false, false, 40.0, 85, true), 80);
    assert_eq!(compute_hw_poll_ticks(false, false, true, 81.0, 85, false), 20);
    assert_eq!(compute_hw_poll_ticks(false, false, false, 81.0, 85, false), 40);
}

#[test]
fn rollback_store_roundtrips_and_prunes_restored_first() {
    let mut store = RollbackStore::default();
    for i in 0..MAX_ROLLBACK_ENTRIES {
        store
            .record_entry(RollbackEntry {
                id: format!("id-{i}"),
                timestamp_ms: i as i64,
                kind: RollbackKind::StartupHkcu,
                target: format!("App{i}"),
                display_name: format!("App {i}"),
                previous_value: "enabled".into(),
                new_value: "disabled".into(),
                restored: i == 0,
            })
            .unwrap();
    }
    assert_eq!(store.unrestored_count(), MAX_ROLLBACK_ENTRIES - 1);
    // Prunes restored id-0 to fit new entry
    store
        .record_entry(RollbackEntry {
            id: "id-new".into(),
            timestamp_ms: 999,
            kind: RollbackKind::ServiceStartType,
            target: "DiagTrack".into(),
            display_name: "DiagTrack".into(),
            previous_value: "Auto".into(),
            new_value: "Manual".into(),
            restored: false,
        })
        .unwrap();
    assert_eq!(store.entries.len(), MAX_ROLLBACK_ENTRIES);
    assert!(store.entries.iter().all(|e| e.id != "id-0"));
    // Fail closed when all entries remain un-restored (and reject empty/duplicate IDs)
    assert!(store
        .record_entry(RollbackEntry {
            id: "   ".into(),
            timestamp_ms: 1000,
            kind: RollbackKind::StartupHkcu,
            target: "Blank".into(),
            display_name: "Blank".into(),
            previous_value: "enabled".into(),
            new_value: "disabled".into(),
            restored: false,
        })
        .is_err());
    assert!(store
        .record_entry(RollbackEntry {
            id: "id-new".into(),
            timestamp_ms: 1000,
            kind: RollbackKind::StartupHkcu,
            target: "Dup".into(),
            display_name: "Dup".into(),
            previous_value: "enabled".into(),
            new_value: "disabled".into(),
            restored: false,
        })
        .is_err());
    assert!(store
        .record_entry(RollbackEntry {
            id: "overflow".into(),
            timestamp_ms: 1000,
            kind: RollbackKind::StartupHkcu,
            target: "Overflow".into(),
            display_name: "Overflow".into(),
            previous_value: "enabled".into(),
            new_value: "disabled".into(),
            restored: false,
        })
        .is_err());

    assert!(store.mark_restored("id-new"));
    let json = serde_json::to_string(&store).unwrap();
    let parsed: RollbackStore = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.entries.len(), MAX_ROLLBACK_ENTRIES);
    assert!(parsed.entries.iter().find(|e| e.id == "id-new").unwrap().restored);

    // RollbackStore::load must fail closed on corrupt JSON instead of wiping history
    let corrupt_path =
        std::env::temp_dir().join(format!("island-corrupt-rb-{}.json", std::process::id()));
    std::fs::write(&corrupt_path, "{corrupt json").unwrap();
    assert!(RollbackStore::load(&corrupt_path).is_err());
    let _ = std::fs::remove_file(&corrupt_path);
    let missing_path =
        std::env::temp_dir().join(format!("island-missing-rb-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&missing_path);
    assert!(RollbackStore::load(&missing_path).unwrap().entries.is_empty());

    // Pre-loaded store > MAX_ROLLBACK_ENTRIES must NOT mutate before returning Err
    let mut oversized = RollbackStore::default();
    for i in 0..(MAX_ROLLBACK_ENTRIES + 2) {
        oversized.entries.push(RollbackEntry {
            id: format!("o-{i}"),
            timestamp_ms: i as i64,
            kind: RollbackKind::StartupHkcu,
            target: "T".into(),
            display_name: "T".into(),
            previous_value: "a".into(),
            new_value: "b".into(),
            restored: i == 0,
        });
    }
    let len_before = oversized.entries.len();
    assert!(oversized
        .record_entry(RollbackEntry {
            id: "o-new".into(),
            timestamp_ms: 9999,
            kind: RollbackKind::StartupHkcu,
            target: "T".into(),
            display_name: "T".into(),
            previous_value: "a".into(),
            new_value: "b".into(),
            restored: false,
        })
        .is_err());
    assert_eq!(oversized.entries.len(), len_before);
}

#[test]
fn app_settings_defaults_backward_compatible_without_ops_fields() {
    let legacy = r##"{"AccentHex":"#30D158","Language":"en"}"##;
    let mut s: AppSettings = serde_json::from_str(legacy).unwrap();
    s.normalize();
    assert!(!s.ops_auto_trim_enabled);
    assert_eq!(s.ops_ram_trim_threshold_pct, 85);
    assert_eq!(s.ops_ram_trim_cooldown_sec, 300);

    s.ops_ram_trim_threshold_pct = 99;
    s.ops_ram_trim_cooldown_sec = 5;
    s.normalize();
    assert_eq!(s.ops_ram_trim_threshold_pct, 95);
    assert_eq!(s.ops_ram_trim_cooldown_sec, 60);
}
