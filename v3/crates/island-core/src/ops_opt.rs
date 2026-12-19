//! Pure-Rust contracts, safety validators, IPC whitelist protocol, rollback store,
//! auto-trim gate, and dynamic sampling cadence for Argus-inspired Windows Optimization v1.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const SVC_PIPE_NAME: &str = r"\\.\pipe\IslandNativeSvc-v1";
pub const SVC_SERVICE_NAME: &str = "IslandNativeSvc";
pub const SVC_PROTOCOL_VERSION: u32 = 1;
pub const MAX_IPC_FRAME_BYTES: usize = 16_384;
pub const MAX_ROLLBACK_ENTRIES: usize = 200;
pub const DEFAULT_RAM_TRIM_THRESHOLD_PCT: u8 = 85;
pub const DEFAULT_RAM_TRIM_COOLDOWN_SEC: u32 = 300;
pub const ROLLBACK_SCHEMA_VERSION: u32 = 1;

/// Single source of truth for critical OS and self processes that must never be
/// terminated or aggressively trimmed.
pub const PROTECTED_PROCS: &[&str] = &[
    "system",
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "explorer",
    "fontdrvhost",
    "audiodg",
    "sihost",
    "taskhostw",
    "ctfmon",
    "ekrn",
    "msmpeng",
    "mpdefendercoreservice",
    "nissrv",
    "logonui",
    "wudfhost",
    "securityhealthservice",
    "islandnative",
    "islandnativev3",
    "islandnativetg",
    "islandnativesvc",
];

/// Windows services that must NEVER be stopped or disabled by IslandNative.
pub const BLOCKED_SERVICES: &[&str] = &[
    "rpcss",
    "dcomlaunch",
    "rpceptmapper",
    "lsm",
    "samss",
    "lsass",
    "netlogon",
    "wscsvc",
    "wininit",
    "winmgmt",
    "eventlog",
    "eventsystem",
    "bfe",
    "mpssvc",
    "windefend",
    "wdnissvc",
    "securityhealthservice",
    "sense",
    "plugplay",
    "power",
    "profsvc",
    "nsi",
    "dhcp",
    "dnscache",
    "netman",
    "netprofm",
    "nlasvc",
    "audiosrv",
    "audioendpointbuilder",
    "schedule",
    "cryptsvc",
    "trustedinstaller",
    "wuauserv",
    "keyiso",
    "vaultsvc",
    "staterepository",
    "brokerinfrastructure",
    "coremessagingregistrar",
    "gpsvc",
    "lanmanworkstation",
    "timebrokersvc",
    "usermanager",
    "appinfo",
    "camsvc",
    "hidserv",
    "termservice",
    "tokenbroker",
    "systemeventsbroker",
    "textinputmanagementservice",
    "disk",
    "volmgr",
    "tcpip",
    "afd",
    "ndis",
    "partmgr",
    "mountmgr",
    "fltmgr",
    "ntfs",
    "pci",
    "acpi",
    "storport",
    "wdfilter",
    "wdboot",
    "mdcoresvc",
    "ngcsvc",
    "ngcctnrsvc",
    "appxsvc",
    "clipsvc",
    "sens",
    "winhttpautoproxysvc",
    "usosvc",
    "waasmedicsvc",
    "pangps",
    "tailscale",
    "ekrn",
    "ekrnepfw",
    "efwd",
    "epfw",
    "avp",
    "mbamservice",
    "csagent",
    "islandnativesvc",
];

/// Known optional telemetry/legacy services commonly safe to set to Manual/Disabled.
const SAFE_OPTIONAL_SERVICES: &[&str] = &[
    "diagtrack",
    "dmwappushservice",
    "fax",
    "mapsbroker",
    "wersvc",
    "remoteregistry",
    "retaildemo",
    "xblauthmanager",
    "xblgamesave",
    "xboxnetapisvc",
    "xboxgipsvc",
];

/// Non-blocked system services where disabling can impact printing, search, Wi-Fi, Bluetooth, or updates.
const CAUTION_SERVICES: &[&str] = &[
    "spooler",
    "bits",
    "dosvc",
    "fontcache",
    "tabletinputservice",
    "wsearch",
    "sysmain",
    "dps",
    "bthserv",
    "wlansvc",
    "wwansvc",
    "themes",
    "diagsvc",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Safe,
    Caution,
    Blocked,
}

impl RiskLevel {
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Safe => "Aman",
            Self::Caution => "Hati-hati",
            Self::Blocked => "Sistem",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::Caution => "Caution",
            Self::Blocked => "System",
        }
    }

    pub const fn color_hex(self) -> &'static str {
        match self {
            Self::Safe => "#30D158",
            Self::Caution => "#FF9F0A",
            Self::Blocked => "#FF453A",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStartType {
    Auto,
    Manual,
    Disabled,
    Other,
}

impl ServiceStartType {
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Auto => "Otomatis",
            Self::Manual => "Manual",
            Self::Disabled => "Nonaktif",
            Self::Other => "Lainnya",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Manual => "Manual",
            Self::Disabled => "Disabled",
            Self::Other => "Other",
        }
    }

    pub fn next_safe_cycle(self) -> Self {
        match self {
            Self::Auto => Self::Manual,
            Self::Manual => Self::Disabled,
            Self::Disabled => Self::Auto,
            Self::Other => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceRunState {
    Running,
    Stopped,
    Pending,
    Unknown,
}

impl ServiceRunState {
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Running => "Berjalan",
            Self::Stopped => "Berhenti",
            Self::Pending => "Transisi",
            Self::Unknown => "Lainnya",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Stopped => "Stopped",
            Self::Pending => "Pending",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub name: String,
    pub display_name: String,
    pub state: ServiceRunState,
    pub start_type: ServiceStartType,
    pub pid: u32,
    pub risk: RiskLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupSource {
    HkcuRun,
    HklmRun,
    HklmWow64Run,
    UserFolder,
    CommonFolder,
    ScheduledTask,
}

impl StartupSource {
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::HkcuRun => "HKCU",
            Self::HklmRun => "HKLM",
            Self::HklmWow64Run => "HKLM32",
            Self::UserFolder => "Folder",
            Self::CommonFolder => "AllUsers",
            Self::ScheduledTask => "Task",
        }
    }

    pub const fn needs_elevation(self) -> bool {
        matches!(
            self,
            Self::HklmRun | Self::HklmWow64Run | Self::CommonFolder | Self::ScheduledTask
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub target: String,
    pub source: StartupSource,
    pub enabled: bool,
    pub risk: RiskLevel,
    /// Original registry value name or task path for safe toggle/rollback.
    pub key_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLockItem {
    pub pid: u32,
    pub process_name: String,
    pub app_name: String,
    pub protected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortProtocol {
    Tcp,
    Udp,
}

impl PortProtocol {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortConnItem {
    pub protocol: PortProtocol,
    pub local_ip: String,
    pub local_port: u16,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: String,
    pub pid: u32,
    pub process_name: String,
    pub protected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrimReport {
    pub timestamp_ms: i64,
    pub processes_trimmed: u32,
    pub processes_skipped: u32,
    pub freed_mb: u32,
    pub used_elevated: bool,
    pub automatic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RollbackKind {
    StartupHkcu,
    StartupHklm,
    StartupFolder,
    ScheduledTask,
    ServiceStartType,
    ServiceState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RollbackEntry {
    pub id: String,
    pub timestamp_ms: i64,
    pub kind: RollbackKind,
    pub target: String,
    pub display_name: String,
    pub previous_value: String,
    pub new_value: String,
    #[serde(default)]
    pub restored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RollbackStore {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub entries: Vec<RollbackEntry>,
}

fn default_schema_version() -> u32 {
    ROLLBACK_SCHEMA_VERSION
}

impl Default for RollbackStore {
    fn default() -> Self {
        Self {
            schema_version: ROLLBACK_SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

impl RollbackStore {
    /// Load rollback store. Returns `Ok(default)` only when the file does not exist;
    /// fails closed (`Err`) on read or JSON parse errors so callers never wipe history.
    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(raw) => {
                let clean = raw.trim_start_matches('\u{FEFF}');
                serde_json::from_str::<Self>(clean)
                    .map_err(|e| format!("rollback_parse_error: {e}"))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("rollback_read_error: {e}")),
        }
    }

    pub fn save_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mut tmp_os = path.as_os_str().to_os_string();
        tmp_os.push(format!(".{}-{nanos}.tmp", std::process::id()));
        let tmp = std::path::PathBuf::from(tmp_os);
        let body = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let write_res = (|| -> std::io::Result<()> {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            use std::io::Write;
            f.write_all(body.as_bytes())?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }

    /// Record a new rollback entry. Checks capacity before mutating; prunes the oldest
    /// already-restored entry (by `timestamp_ms`) when at cap. Rejects empty/duplicate IDs.
    pub fn record_entry(&mut self, entry: RollbackEntry) -> Result<(), &'static str> {
        if entry.id.trim().is_empty() {
            return Err("invalid_rollback_id");
        }
        if self.entries.iter().any(|e| e.id == entry.id) {
            return Err("duplicate_rollback_id");
        }
        if self.unrestored_count() >= MAX_ROLLBACK_ENTRIES {
            return Err("rollback_store_full");
        }
        while self.entries.len() >= MAX_ROLLBACK_ENTRIES {
            if let Some((pos, _)) = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.restored)
                .min_by_key(|(_, e)| e.timestamp_ms)
            {
                self.entries.remove(pos);
            } else {
                return Err("rollback_store_full");
            }
        }
        self.entries.push(entry);
        Ok(())
    }

    pub fn mark_restored(&mut self, id: &str) -> bool {
        if let Some(e) = self.entries.iter_mut().find(|e| e.id == id) {
            e.restored = true;
            true
        } else {
            false
        }
    }

    pub fn unrestored_count(&self) -> usize {
        self.entries.iter().filter(|e| !e.restored).count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OpsRuntimeStatus {
    pub svc_installed: bool,
    pub svc_running: bool,
    pub svc_version: Option<u32>,
    pub nt_sampler_active: bool,
    pub last_trim: Option<TrimReport>,
    pub last_message: String,
    pub last_error: bool,
    pub poll_interval_ms: u64,
}

// =========================================================================
// Versioned Privileged Named Pipe Whitelist Protocol
// =========================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SvcRequest {
    Ping {
        version: u32,
    },
    ListServices {
        version: u32,
    },
    SetServiceState {
        version: u32,
        name: String,
        action: ServiceAction,
    },
    SetServiceStartType {
        version: u32,
        name: String,
        start_type: ServiceStartType,
    },
    SetHklmRunEnabled {
        version: u32,
        value_name: String,
        hive_64: bool,
        enabled: bool,
    },
    SetScheduledTaskEnabled {
        version: u32,
        task_path: String,
        enabled: bool,
    },
    TrimWorkingSetsElevated {
        version: u32,
        exclude_pids: Vec<u32>,
    },
    CloseTcpConn {
        version: u32,
        local_ip: String,
        local_port: u16,
        remote_ip: String,
        remote_port: u16,
    },
}

impl SvcRequest {
    pub fn version(&self) -> u32 {
        match self {
            Self::Ping { version }
            | Self::ListServices { version }
            | Self::SetServiceState { version, .. }
            | Self::SetServiceStartType { version, .. }
            | Self::SetHklmRunEnabled { version, .. }
            | Self::SetScheduledTaskEnabled { version, .. }
            | Self::TrimWorkingSetsElevated { version, .. }
            | Self::CloseTcpConn { version, .. } => *version,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SvcResponse {
    Pong {
        version: u32,
        elevated: bool,
    },
    Services {
        items: Vec<ServiceItem>,
    },
    Ok {
        detail: String,
    },
    TrimDone {
        report: TrimReport,
    },
    Err {
        code: String,
        message: String,
    },
}

// =========================================================================
// Pure-Rust Safety Classifiers & Input Validators
// =========================================================================

/// Strip trailing `.exe` (case-insensitive) safely for UTF-8 and dotted names.
pub fn display_proc_stem(image_name: &str) -> String {
    let fname = Path::new(image_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(image_name)
        .trim();
    if fname.len() > 4 && fname.as_bytes()[fname.len() - 4..].eq_ignore_ascii_case(b".exe") {
        fname[..fname.len() - 4].to_string()
    } else {
        fname.to_string()
    }
}

pub fn normalize_proc_stem(image_name: &str) -> String {
    display_proc_stem(image_name).to_ascii_lowercase()
}

pub fn is_protected_process_name(image_name: &str) -> bool {
    let stem = normalize_proc_stem(image_name);
    PROTECTED_PROCS.iter().any(|&p| p == stem)
}

pub fn is_blocked_service_name(name: &str) -> bool {
    let low = name.trim().to_ascii_lowercase();
    BLOCKED_SERVICES.iter().any(|&s| s.eq_ignore_ascii_case(&low))
}

/// Extract only the executable path portion from a Windows `lpBinaryPathName` string
/// (excluding CLI arguments) so vendor checks cannot false-positive on argument text.
pub fn extract_service_executable_path(binary_path: &str) -> &str {
    let trimmed = binary_path.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end_q) = rest.find('"') {
            return &rest[..end_q];
        }
        return rest;
    }
    let low = trimmed.to_ascii_lowercase();
    for ext in [".exe", ".sys", ".dll"] {
        let mut search_from = 0;
        while let Some(rel) = low[search_from..].find(ext) {
            let end = search_from + rel + ext.len();
            if end == trimmed.len() || trimmed.as_bytes()[end].is_ascii_whitespace() {
                return &trimmed[..end];
            }
            search_from = end;
        }
    }
    trimmed.split_whitespace().next().unwrap_or(trimmed)
}

fn normalize_windows_service_path(binary_path: &str) -> String {
    let mut p = extract_service_executable_path(binary_path)
        .trim()
        .replace('/', "\\")
        .to_ascii_lowercase();
    if let Some(rest) = p.strip_prefix(r"\\?\") {
        p = rest.to_string();
    } else if let Some(rest) = p.strip_prefix(r"\??\") {
        p = rest.to_string();
    }
    let mut collapsed = String::with_capacity(p.len());
    let mut prev_bs = false;
    for ch in p.chars() {
        if ch == '\\' {
            if !prev_bs {
                collapsed.push(ch);
            }
            prev_bs = true;
        } else {
            collapsed.push(ch);
            prev_bs = false;
        }
    }
    p = collapsed;
    if let Some(rest) = p.strip_prefix(r"%systemroot%\") {
        p = format!(r"c:\windows\{rest}");
    } else if let Some(rest) = p.strip_prefix(r"\systemroot\") {
        p = format!(r"c:\windows\{rest}");
    } else if let Some(rest) = p.strip_prefix(r"system32\") {
        p = format!(r"c:\windows\system32\{rest}");
    }
    p
}

fn is_blocked_vendor_dir(dir: &str) -> bool {
    const VENDORS: &[&str] = &[
        "eset",
        "bitdefender",
        "kaspersky",
        "malwarebytes",
        "crowdstrike",
        "palo alto networks",
        "tailscale",
    ];
    VENDORS.iter().any(|&v| {
        dir == v
            || (dir.len() > v.len()
                && dir.starts_with(v)
                && matches!(dir.as_bytes()[v.len()], b' ' | b'-' | b'_'))
    })
}

fn is_blocked_task_path(task_path_low: &str) -> bool {
    const PREFIXES: &[&str] = &[
        r"\microsoft\windows",
        r"\microsoft\defender",
        r"\microsoft\windows defender",
    ];
    PREFIXES
        .iter()
        .any(|p| task_path_low == *p || task_path_low.starts_with(&format!("{p}\\")))
}

pub fn classify_service_risk(name: &str, binary_path: &str) -> RiskLevel {
    let low = name.trim().to_ascii_lowercase();
    if BLOCKED_SERVICES.iter().any(|&s| s.eq_ignore_ascii_case(&low)) {
        return RiskLevel::Blocked;
    }
    let path_low = normalize_windows_service_path(binary_path);
    let has_blocked_vendor_dir = {
        let mut parts: Vec<&str> = path_low.split('\\').filter(|s| !s.is_empty()).collect();
        if !parts.is_empty() {
            parts.pop(); // exclude executable filename itself
        }
        parts.into_iter().any(is_blocked_vendor_dir)
    };
    if path_low.contains(r"\windows\system32\drivers\")
        || path_low.contains(r"\windows\system32\lsass.exe")
        || path_low.contains(r"\windows defender\")
        || has_blocked_vendor_dir
    {
        return RiskLevel::Blocked;
    }
    if SAFE_OPTIONAL_SERVICES
        .iter()
        .any(|&s| s.eq_ignore_ascii_case(&low))
    {
        return RiskLevel::Safe;
    }
    if CAUTION_SERVICES.iter().any(|&s| s.eq_ignore_ascii_case(&low)) {
        return RiskLevel::Caution;
    }
    // Fail-safe: unknown third-party or hardware/driver/app services default to Caution, never Safe.
    RiskLevel::Caution
}

pub fn classify_startup_risk(source: StartupSource, name: &str, target: &str) -> RiskLevel {
    let n = name.to_ascii_lowercase();
    let t = target.to_ascii_lowercase();
    if n.contains("securityhealth")
        || t.contains("securityhealthsystray")
        || n.contains("defender")
        || t.contains("msmpeng")
        || n.contains("islandnative")
    {
        return RiskLevel::Blocked;
    }
    if matches!(source, StartupSource::HklmRun | StartupSource::HklmWow64Run | StartupSource::CommonFolder)
        || n.contains("realtek")
        || n.contains("nvidia")
        || n.contains("intel")
        || n.contains("amd")
        || n.contains("synaptics")
        || n.contains("globalprotect")
        || n.contains("tailscale")
        || t.contains(r"\windows\system32\")
    {
        return RiskLevel::Caution;
    }
    RiskLevel::Safe
}

pub fn classify_task_risk(task_path: &str) -> RiskLevel {
    let low = task_path.trim().to_ascii_lowercase();
    if is_blocked_task_path(&low) {
        RiskLevel::Blocked
    } else if low == r"\microsoft" || low.starts_with(r"\microsoft\") {
        RiskLevel::Caution
    } else {
        RiskLevel::Safe
    }
}

pub fn validate_service_name(name: &str) -> Result<(), &'static str> {
    let t = name.trim();
    if t.is_empty() || t.len() > 256 || t != name {
        return Err("invalid_service_name");
    }
    if !t
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b' '))
    {
        return Err("invalid_service_name_chars");
    }
    if is_blocked_service_name(t) {
        return Err("service_blocked");
    }
    Ok(())
}

pub fn validate_run_value_name(name: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() || name.len() > 256 || name != name.trim() {
        return Err("invalid_value_name");
    }
    if name.chars().any(|c| c.is_control() || c == '\0') {
        return Err("invalid_value_name_chars");
    }
    let low = name.to_ascii_lowercase();
    if low.contains("islandnative")
        || low.contains("securityhealth")
        || low.contains("defender")
        || low.contains("msmpeng")
    {
        return Err("startup_blocked");
    }
    Ok(())
}

pub fn validate_task_path(task_path: &str) -> Result<(), &'static str> {
    if task_path.trim() != task_path
        || !task_path.starts_with('\\')
        || task_path.ends_with('\\')
        || task_path.len() < 2
        || task_path.len() > 256
    {
        return Err("invalid_task_path");
    }
    if task_path.contains("..")
        || task_path.contains(r"\\")
        || task_path.contains(r"\.\")
        || task_path.ends_with(r"\.")
        || task_path.contains('/')
        || task_path.contains('"')
        || task_path.contains('%')
        || task_path.contains('!')
        || task_path.chars().any(|c| c.is_control() || c == '\0')
    {
        return Err("invalid_task_path_chars");
    }
    let low = task_path.to_ascii_lowercase();
    if is_blocked_task_path(&low) {
        return Err("system_task_blocked");
    }
    Ok(())
}

pub fn parse_ipv4_octets(ip: &str) -> Option<[u8; 4]> {
    ip.parse::<std::net::Ipv4Addr>().ok().map(|a| a.octets())
}

pub fn validate_tcp_close(
    local_ip: &str,
    local_port: u16,
    remote_ip: &str,
    remote_port: u16,
) -> Result<([u8; 4], u16, [u8; 4], u16), &'static str> {
    let lip = parse_ipv4_octets(local_ip).ok_or("invalid_local_ip")?;
    let rip = parse_ipv4_octets(remote_ip).ok_or("invalid_remote_ip")?;
    if local_port == 0 || remote_port == 0 {
        return Err("invalid_port");
    }
    Ok((lip, local_port, rip, remote_port))
}

pub fn validate_ipc_request(req: &SvcRequest) -> Result<(), &'static str> {
    if req.version() != SVC_PROTOCOL_VERSION {
        return Err("unsupported_version");
    }
    match req {
        SvcRequest::Ping { .. } | SvcRequest::ListServices { .. } => Ok(()),
        SvcRequest::SetServiceState { name, .. } => validate_service_name(name),
        SvcRequest::SetServiceStartType {
            name, start_type, ..
        } => {
            if *start_type == ServiceStartType::Other {
                return Err("invalid_start_type");
            }
            validate_service_name(name)
        }
        SvcRequest::SetHklmRunEnabled { value_name, .. } => validate_run_value_name(value_name),
        SvcRequest::SetScheduledTaskEnabled { task_path, .. } => validate_task_path(task_path),
        SvcRequest::TrimWorkingSetsElevated { exclude_pids, .. } => {
            if exclude_pids.len() > 256 {
                return Err("too_many_excludes");
            }
            Ok(())
        }
        SvcRequest::CloseTcpConn {
            local_ip,
            local_port,
            remote_ip,
            remote_port,
            ..
        } => validate_tcp_close(local_ip, *local_port, remote_ip, *remote_port).map(|_| ()),
    }
}

// =========================================================================
// Threshold-Gated RAM Trim & Dynamic Sampling Cadence
// =========================================================================

pub fn clamp_trim_threshold_pct(pct: u8) -> u8 {
    pct.clamp(70, 95)
}

pub fn clamp_trim_cooldown_sec(sec: u32) -> u32 {
    sec.clamp(60, 3600)
}

/// Gate for automatic RAM Working-Set Trim.
/// Never trims unless explicitly enabled, `ram_pct` is finite and >= clamped threshold,
/// and cooldown elapsed. (Note: callers passing wall-clock `now_ms` should treat backward
/// clock jumps conservatively by skipping trim until elapsed >= cooldown.)
pub fn should_auto_trim(
    ram_pct: f32,
    threshold_pct: u8,
    enabled: bool,
    now_ms: i64,
    last_trim_ms: i64,
    cooldown_sec: u32,
) -> bool {
    if !enabled || !ram_pct.is_finite() {
        return false;
    }
    let cooldown_ms = (clamp_trim_cooldown_sec(cooldown_sec) as i64) * 1000;
    if last_trim_ms > 0 && now_ms.saturating_sub(last_trim_ms) < cooldown_ms {
        return false;
    }
    ram_pct >= (clamp_trim_threshold_pct(threshold_pct) as f32)
}

/// Dynamic hardware poll interval in `150ms` worker ticks.
pub fn compute_hw_poll_ticks(
    hw_panel_open: bool,
    ops_win_open: bool,
    auto_trim_enabled: bool,
    ram_pct: f32,
    trim_threshold_pct: u8,
    hidden_low_power: bool,
) -> u64 {
    if hw_panel_open || ops_win_open {
        10 // 1.5s active UI
    } else if hidden_low_power {
        80 // 12.0s fullscreen / hidden low-power
    } else if auto_trim_enabled && ram_pct >= (clamp_trim_threshold_pct(trim_threshold_pct) as f32 - 5.0) {
        20 // 3.0s approaching RAM threshold
    } else {
        40 // 6.0s normal idle
    }
}
