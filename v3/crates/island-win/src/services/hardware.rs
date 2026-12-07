use crate::services::ops_guard::{poll_system_disk_gb, poll_vpn_status, sample_top_ram_processes};
use crate::services::shelf_share::get_best_lan_ipv4;
use crate::system::{get_local_time_hhmm, get_power_snapshot, now_unix_ms, to_wide};
use island_core::parsers::PowerMonitorState;
use island_core::state_machine::{DeviceAlertEvent, DeviceAlertKind};
use island_core::{HardwareSnapshot, VpnStatusSnapshot};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, FILETIME, HANDLE, HMODULE, SYSTEMTIME};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

// =========================================================================
// PDH dynamic bindings for GPU Engine utilization (best-effort, 0 bloat)
// =========================================================================

type PdhOpenQueryW = unsafe extern "system" fn(PCWSTR, usize, *mut isize) -> u32;
type PdhAddEnglishCounterW = unsafe extern "system" fn(isize, PCWSTR, usize, *mut isize) -> u32;
type PdhCollectQueryData = unsafe extern "system" fn(isize) -> u32;
type PdhGetFormattedCounterValue =
    unsafe extern "system" fn(isize, u32, *mut u32, *mut PdhFmtCounterValue) -> u32;
type PdhCloseQuery = unsafe extern "system" fn(isize) -> u32;

const PDH_FMT_DOUBLE: u32 = 0x0000_0200;

#[repr(C)]
struct PdhFmtCounterValue {
    c_status: u32,
    _pad: u32,
    double_value: f64,
}

struct PdhGpuTracker {
    _hmod: HMODULE,
    query: isize,
    counter: isize,
    collect: PdhCollectQueryData,
    get_val: PdhGetFormattedCounterValue,
    close: PdhCloseQuery,
}

impl PdhGpuTracker {
    fn try_new() -> Option<Self> {
        unsafe {
            let name = to_wide("pdh.dll");
            let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
            macro_rules! sym {
                ($s:literal, $ty:ty) => {{
                    let p = GetProcAddress(hmod, PCSTR(concat!($s, "\0").as_ptr()))?;
                    std::mem::transmute::<_, $ty>(p)
                }};
            }
            let open: PdhOpenQueryW = sym!("PdhOpenQueryW", PdhOpenQueryW);
            let add: PdhAddEnglishCounterW = sym!("PdhAddEnglishCounterW", PdhAddEnglishCounterW);
            let collect: PdhCollectQueryData = sym!("PdhCollectQueryData", PdhCollectQueryData);
            let get_val: PdhGetFormattedCounterValue =
                sym!("PdhGetFormattedCounterValue", PdhGetFormattedCounterValue);
            let close: PdhCloseQuery = sym!("PdhCloseQuery", PdhCloseQuery);

            let mut query = 0isize;
            if open(PCWSTR::null(), 0, &mut query) != 0 || query == 0 {
                return None;
            }
            let path = to_wide(r"\GPU Engine(*engtype_3D)\Utilization Percentage");
            let mut counter = 0isize;
            if add(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                close(query);
                return None;
            }
            let _ = collect(query);
            Some(Self {
                _hmod: hmod,
                query,
                counter,
                collect,
                get_val,
                close,
            })
        }
    }

    fn sample_percent(&self) -> f32 {
        unsafe {
            if (self.collect)(self.query) != 0 {
                return 0.0;
            }
            let mut v = PdhFmtCounterValue {
                c_status: 0,
                _pad: 0,
                double_value: 0.0,
            };
            if (self.get_val)(self.counter, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut v) == 0
                && v.c_status == 0
            {
                (v.double_value as f32).clamp(0.0, 100.0)
            } else {
                0.0
            }
        }
    }
}

impl Drop for PdhGpuTracker {
    fn drop(&mut self) {
        unsafe {
            (self.close)(self.query);
        }
    }
}

// =========================================================================
// BluetoothAPIs.dll lightweight Classic BT connected-device diff watcher
// =========================================================================

#[repr(C)]
struct BluetoothDeviceSearchParams {
    dw_size: u32,
    f_return_authenticated: BOOL,
    f_return_remembered: BOOL,
    f_return_unknown: BOOL,
    f_return_connected: BOOL,
    f_issue_inquiry: BOOL,
    c_timeout_multiplier: u8,
    h_radio: HANDLE,
}

#[repr(C)]
struct BluetoothDeviceInfo {
    dw_size: u32,
    address: u64,
    ul_class_of_device: u32,
    f_connected: BOOL,
    f_remembered: BOOL,
    f_authenticated: BOOL,
    st_last_seen: SYSTEMTIME,
    st_last_used: SYSTEMTIME,
    sz_name: [u16; 248],
}

type BtFindFirstFn = unsafe extern "system" fn(
    *const BluetoothDeviceSearchParams,
    *mut BluetoothDeviceInfo,
) -> *mut c_void;
type BtFindNextFn = unsafe extern "system" fn(*mut c_void, *mut BluetoothDeviceInfo) -> BOOL;
type BtFindCloseFn = unsafe extern "system" fn(*mut c_void) -> BOOL;

struct BluetoothWatcher {
    _hmod: HMODULE,
    find_first: BtFindFirstFn,
    find_next: BtFindNextFn,
    find_close: BtFindCloseFn,
    primed: bool,
    connected: HashMap<u64, String>,
}

impl BluetoothWatcher {
    fn try_new() -> Option<Self> {
        unsafe {
            let name = to_wide("BluetoothAPIs.dll");
            let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
            macro_rules! sym {
                ($s:literal, $ty:ty) => {{
                    let p = GetProcAddress(hmod, PCSTR(concat!($s, "\0").as_ptr()))?;
                    std::mem::transmute::<_, $ty>(p)
                }};
            }
            Some(Self {
                _hmod: hmod,
                find_first: sym!("BluetoothFindFirstDevice", BtFindFirstFn),
                find_next: sym!("BluetoothFindNextDevice", BtFindNextFn),
                find_close: sym!("BluetoothFindDeviceClose", BtFindCloseFn),
                primed: false,
                connected: HashMap::new(),
            })
        }
    }

    fn poll_changes(&mut self) -> Vec<DeviceAlertEvent> {
        let mut now_conn = HashMap::new();
        unsafe {
            let params = BluetoothDeviceSearchParams {
                dw_size: std::mem::size_of::<BluetoothDeviceSearchParams>() as u32,
                f_return_authenticated: BOOL(0),
                f_return_remembered: BOOL(0),
                f_return_unknown: BOOL(0),
                f_return_connected: BOOL(1),
                f_issue_inquiry: BOOL(0),
                c_timeout_multiplier: 0,
                h_radio: HANDLE::default(),
            };
            let mut info: BluetoothDeviceInfo = std::mem::zeroed();
            info.dw_size = std::mem::size_of::<BluetoothDeviceInfo>() as u32;
            let hfind = (self.find_first)(&params, &mut info);
            if !hfind.is_null() {
                loop {
                    if info.f_connected.as_bool() && info.address != 0 {
                        let end = info
                            .sz_name
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(info.sz_name.len());
                        let name = String::from_utf16_lossy(&info.sz_name[..end])
                            .trim()
                            .to_string();
                        if !name.is_empty() {
                            now_conn.insert(info.address, name);
                        }
                    }
                    info.sz_name = [0u16; 248];
                    if !(self.find_next)(hfind, &mut info).as_bool() {
                        break;
                    }
                }
                let _ = (self.find_close)(hfind);
            }
        }

        let mut events = Vec::new();
        if self.primed {
            let ts = now_unix_ms();
            for (addr, name) in &now_conn {
                if !self.connected.contains_key(addr) {
                    events.push(DeviceAlertEvent {
                        kind: DeviceAlertKind::BluetoothConnected,
                        title: name.clone(),
                        subtitle: "Bluetooth tersambung".into(),
                        battery_percent: None,
                        accent_hex: "#0A84FF".into(),
                        duration_seconds: 3.4,
                        timestamp_ms: ts,
                    });
                }
            }
            for (addr, name) in &self.connected {
                if !now_conn.contains_key(addr) {
                    events.push(DeviceAlertEvent {
                        kind: DeviceAlertKind::BluetoothDisconnected,
                        title: name.clone(),
                        subtitle: "Bluetooth terputus".into(),
                        battery_percent: None,
                        accent_hex: "#8E8E93".into(),
                        duration_seconds: 3.0,
                        timestamp_ms: ts,
                    });
                }
            }
        } else {
            self.primed = true;
        }
        self.connected = now_conn;
        events
    }
}

// =========================================================================
// Combined Hardware + Power + Bluetooth Monitor
// =========================================================================

pub struct HardwareMonitor {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    pdh_gpu: Option<PdhGpuTracker>,
    power_monitor: PowerMonitorState,
    bt_watcher: Option<BluetoothWatcher>,
    vpn_primed: bool,
    last_vpn: VpnStatusSnapshot,
    pub snapshot: HardwareSnapshot,
    pub wifi_online: bool,
}

impl HardwareMonitor {
    pub fn new() -> Self {
        let (idle, kernel, user) = read_system_times();
        Self {
            prev_idle: idle,
            prev_kernel: kernel,
            prev_user: user,
            pdh_gpu: None, // Lazy-loaded ONLY while Hardware panel is open (saves ~10 MB idle WS!)
            power_monitor: PowerMonitorState::default(),
            bt_watcher: BluetoothWatcher::try_new(),
            vpn_primed: false,
            last_vpn: VpnStatusSnapshot::default(),
            snapshot: HardwareSnapshot::default(),
            wifi_online: true,
        }
    }

    /// Enable or release the PDH GPU query depending on whether Hardware panel is visible.
    pub fn set_gpu_sampling_active(&mut self, active: bool) {
        if active && self.pdh_gpu.is_none() {
            self.pdh_gpu = PdhGpuTracker::try_new();
        } else if !active {
            self.pdh_gpu = None;
        }
    }

    pub fn poll_hardware(&mut self, include_top_procs: bool) -> HardwareSnapshot {
        // CPU via GetSystemTimes delta
        let (idle, kernel, user) = read_system_times();
        let d_idle = idle.saturating_sub(self.prev_idle);
        let d_kernel = kernel.saturating_sub(self.prev_kernel);
        let d_user = user.saturating_sub(self.prev_user);
        let d_total = d_kernel.saturating_add(d_user);
        let cpu_load = if d_total > 0 {
            (((d_total.saturating_sub(d_idle)) as f64 / d_total as f64) * 100.0)
                .clamp(0.0, 100.0) as f32
        } else {
            self.snapshot.cpu_load
        };
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;

        // RAM via GlobalMemoryStatusEx
        let mut ram_used_gb = self.snapshot.ram_used_gb;
        let mut ram_total_gb = self.snapshot.ram_total_gb;
        unsafe {
            let mut mem = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut mem).is_ok() && mem.ullTotalPhys > 0 {
                let gb = 1024.0 * 1024.0 * 1024.0;
                ram_total_gb = (mem.ullTotalPhys as f64 / gb) as f32;
                let used = mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys);
                ram_used_gb = (used as f64 / gb) as f32;
            }
        }

        // System Drive free/total GB (pure Win32 GetDiskFreeSpaceExW)
        let (disk_free_gb, disk_total_gb) = poll_system_disk_gb();

        // Active VPN adapters: reuse last_vpn once primed (poll_device_alerts refreshes every 2.4s)
        let vpn = if self.vpn_primed {
            self.last_vpn.clone()
        } else {
            let v = poll_vpn_status();
            self.last_vpn = v.clone();
            v
        };

        // Lazy Top-5 RAM processes ONLY while Hardware panel is open
        let top_processes = if include_top_procs {
            sample_top_ram_processes(5)
        } else {
            Vec::new()
        };

        // GPU best-effort via PDH (temps show "—" cleanly without kernel driver)
        let gpu_load = self
            .pdh_gpu
            .as_ref()
            .map(|g| g.sample_percent())
            .unwrap_or(0.0);

        // Lightweight zero-COM route check for LAN/Internet connectivity (saves ~4 MB COM/RPC WS)
        self.wifi_online = get_best_lan_ipv4() != "127.0.0.1";

        let (battery_percent, is_charging, has_battery) = get_power_snapshot();
        self.snapshot = HardwareSnapshot {
            cpu_load,
            cpu_temp: None,
            gpu_load,
            gpu_temp: None,
            ram_used_gb,
            ram_total_gb,
            disk_free_gb,
            disk_total_gb,
            battery_percent,
            is_charging,
            has_battery,
            wifi_online: self.wifi_online,
            vpn,
            top_processes,
            clock_text: get_local_time_hhmm(),
        };
        self.snapshot.clone()
    }

    pub fn poll_device_alerts(&mut self) -> Vec<DeviceAlertEvent> {
        let mut alerts = Vec::new();
        let (battery_percent, is_charging, has_battery) = get_power_snapshot();
        let ts = now_unix_ms();
        if let Some(ev) = self.power_monitor.evaluate_transition(
            is_charging,
            battery_percent,
            has_battery,
            ts,
        ) {
            alerts.push(ev);
        }
        if let Some(bt) = &mut self.bt_watcher {
            alerts.extend(bt.poll_changes());
        }

        // VPN connect/disconnect transition alerts (primed silently on boot)
        let vpn_now = poll_vpn_status();
        if self.vpn_primed {
            if vpn_now.globalprotect_up != self.last_vpn.globalprotect_up {
                let up = vpn_now.globalprotect_up;
                alerts.push(DeviceAlertEvent {
                    kind: if up {
                        DeviceAlertKind::VpnConnected
                    } else {
                        DeviceAlertKind::VpnDisconnected
                    },
                    title: "GlobalProtect VPN".into(),
                    subtitle: if up {
                        "Tunnel VPN aktif".into()
                    } else {
                        "Koneksi VPN terputus".into()
                    },
                    battery_percent: None,
                    accent_hex: if up { "#30D158".into() } else { "#FF453A".into() },
                    duration_seconds: 3.6,
                    timestamp_ms: ts,
                });
            }
            if vpn_now.tailscale_up != self.last_vpn.tailscale_up {
                let up = vpn_now.tailscale_up;
                alerts.push(DeviceAlertEvent {
                    kind: if up {
                        DeviceAlertKind::VpnConnected
                    } else {
                        DeviceAlertKind::VpnDisconnected
                    },
                    title: "Tailscale".into(),
                    subtitle: if up {
                        "Mesh tunnel tersambung".into()
                    } else {
                        "Mesh tunnel terputus".into()
                    },
                    battery_percent: None,
                    accent_hex: if up { "#38BDF8".into() } else { "#FF9F0A".into() },
                    duration_seconds: 3.4,
                    timestamp_ms: ts,
                });
            }
        } else {
            self.vpn_primed = true;
        }
        self.last_vpn = vpn_now.clone();
        self.snapshot.vpn = vpn_now;
        alerts
    }
}

fn ft_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn read_system_times() -> (u64, u64, u64) {
    unsafe {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            (ft_to_u64(idle), ft_to_u64(kernel), ft_to_u64(user))
        } else {
            (0, 0, 0)
        }
    }
}
