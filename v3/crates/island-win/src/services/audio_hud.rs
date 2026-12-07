use crate::services::launcher::query_process_exe_path;
use crate::services::ops_guard::{display_proc_stem, normalize_proc_stem};
use crate::system::{now_unix_ms, to_wide};
use island_core::state_machine::{HudEvent, HudKind};
use island_core::AppAudioSession;
use std::collections::HashMap;
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, HMODULE, POINT, S_OK};
use windows::Win32::Graphics::Gdi::{HMONITOR, MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[repr(C)]
#[derive(Clone, Copy)]
struct PhysicalMonitorW {
    h_physical_monitor: HANDLE,
    sz_desc: [u16; 128],
}

type GetNumPhysMonsFn = unsafe extern "system" fn(HMONITOR, *mut u32) -> BOOL;
type GetPhysMonsFn = unsafe extern "system" fn(HMONITOR, u32, *mut PhysicalMonitorW) -> BOOL;
type DestroyPhysMonsFn = unsafe extern "system" fn(u32, *const PhysicalMonitorW) -> BOOL;
type GetMonBrightFn = unsafe extern "system" fn(HANDLE, *mut u32, *mut u32, *mut u32) -> BOOL;
type SetMonBrightFn = unsafe extern "system" fn(HANDLE, u32) -> BOOL;

struct Dxva2Api {
    _hmod: HMODULE,
    get_num: GetNumPhysMonsFn,
    get_mons: GetPhysMonsFn,
    destroy_mons: DestroyPhysMonsFn,
    get_bright: GetMonBrightFn,
    set_bright: SetMonBrightFn,
}

impl Dxva2Api {
    fn load() -> Option<Self> {
        unsafe {
            let name = to_wide("dxva2.dll");
            let hmod = LoadLibraryW(PCWSTR(name.as_ptr())).ok()?;
            macro_rules! sym {
                ($s:literal, $ty:ty) => {{
                    let p = GetProcAddress(hmod, PCSTR(concat!($s, "\0").as_ptr()))?;
                    std::mem::transmute::<_, $ty>(p)
                }};
            }
            Some(Self {
                _hmod: hmod,
                get_num: sym!("GetNumberOfPhysicalMonitorsFromHMONITOR", GetNumPhysMonsFn),
                get_mons: sym!("GetPhysicalMonitorsFromHMONITOR", GetPhysMonsFn),
                destroy_mons: sym!("DestroyPhysicalMonitors", DestroyPhysMonsFn),
                get_bright: sym!("GetMonitorBrightness", GetMonBrightFn),
                set_bright: sym!("SetMonitorBrightness", SetMonBrightFn),
            })
        }
    }
}

pub struct AudioHudController {
    render_vol: Option<IAudioEndpointVolume>,
    capture_vol: Option<IAudioEndpointVolume>,
    dxva2: Option<Dxva2Api>,
    pub volume_percent: i32,
    pub volume_muted: bool,
    pub mic_muted: bool,
    pub brightness_percent: i32,
    pub brightness_supported: bool,
}

impl AudioHudController {
    pub fn new() -> Self {
        let mut s = Self {
            render_vol: None,
            capture_vol: None,
            dxva2: None, // Lazy-loaded only when brightness is read/changed
            volume_percent: 50,
            volume_muted: false,
            mic_muted: false,
            brightness_percent: 80,
            brightness_supported: false,
        };
        s.init_endpoints();
        s
    }

    fn init_endpoints(&mut self) {
        unsafe {
            let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return;
            };
            if let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    if let Ok(scalar) = vol.GetMasterVolumeLevelScalar() {
                        self.volume_percent = (scalar * 100.0).round().clamp(0.0, 100.0) as i32;
                    }
                    if let Ok(m) = vol.GetMute() {
                        self.volume_muted = m.as_bool();
                    }
                    self.render_vol = Some(vol);
                }
            }
            if let Ok(cap) = enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications) {
                if let Ok(vol) = cap.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    if let Ok(m) = vol.GetMute() {
                        self.mic_muted = m.as_bool();
                    }
                    self.capture_vol = Some(vol);
                }
            }
        }
    }

    /// Poll external hardware volume key changes; returns `Some(HudEvent)` when volume/mute changed.
    pub fn poll_audio(&mut self) -> Option<HudEvent> {
        unsafe {
            if let Some(cap) = &self.capture_vol {
                if let Ok(m) = cap.GetMute() {
                    self.mic_muted = m.as_bool();
                }
            }
            let vol = self.render_vol.as_ref()?;
            let scalar = vol.GetMasterVolumeLevelScalar().ok()?;
            let pct = (scalar * 100.0).round().clamp(0.0, 100.0) as i32;
            let muted = vol.GetMute().ok().map(|b| b.as_bool()).unwrap_or(self.volume_muted);
            if pct != self.volume_percent || muted != self.volume_muted {
                self.volume_percent = pct;
                self.volume_muted = muted;
                return Some(HudEvent {
                    kind: HudKind::Volume,
                    value: pct,
                    is_muted: muted,
                    label: if muted {
                        "Mute".into()
                    } else {
                        format!("Volume {}%", pct)
                    },
                    timestamp_ms: now_unix_ms(),
                });
            }
            None
        }
    }

    pub fn set_volume_percent(&mut self, pct: i32) -> HudEvent {
        let clamped = pct.clamp(0, 100);
        self.volume_percent = clamped;
        unsafe {
            if let Some(vol) = &self.render_vol {
                if self.volume_muted && clamped > 0 {
                    let _ = vol.SetMute(false, std::ptr::null());
                    self.volume_muted = false;
                }
                let _ = vol.SetMasterVolumeLevelScalar(clamped as f32 / 100.0, std::ptr::null());
            }
        }
        HudEvent {
            kind: HudKind::Volume,
            value: clamped,
            is_muted: self.volume_muted,
            label: if self.volume_muted {
                "Mute".into()
            } else {
                format!("Volume {}%", clamped)
            },
            timestamp_ms: now_unix_ms(),
        }
    }

    pub fn toggle_mute(&mut self) -> HudEvent {
        self.volume_muted = !self.volume_muted;
        unsafe {
            if let Some(vol) = &self.render_vol {
                let _ = vol.SetMute(self.volume_muted, std::ptr::null());
            }
        }
        HudEvent {
            kind: HudKind::Volume,
            value: self.volume_percent,
            is_muted: self.volume_muted,
            label: if self.volume_muted {
                "Mute".into()
            } else {
                format!("Volume {}%", self.volume_percent)
            },
            timestamp_ms: now_unix_ms(),
        }
    }

    pub fn toggle_mic_mute(&mut self) -> bool {
        self.mic_muted = !self.mic_muted;
        unsafe {
            if let Some(cap) = &self.capture_vol {
                let _ = cap.SetMute(self.mic_muted, std::ptr::null());
            }
        }
        self.mic_muted
    }

    pub fn read_brightness(&mut self) {
        if self.dxva2.is_none() {
            self.dxva2 = Dxva2Api::load();
        }
        let Some(api) = &self.dxva2 else {
            return;
        };
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 1, y: 1 }, MONITOR_DEFAULTTOPRIMARY);
            if hmon.is_invalid() {
                return;
            }
            let mut count = 0u32;
            if !(api.get_num)(hmon, &mut count).as_bool() || count == 0 {
                return;
            }
            let mut mons = vec![
                PhysicalMonitorW {
                    h_physical_monitor: HANDLE::default(),
                    sz_desc: [0u16; 128],
                };
                count as usize
            ];
            if !(api.get_mons)(hmon, count, mons.as_mut_ptr()).as_bool() {
                return;
            }
            let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
            if (api.get_bright)(mons[0].h_physical_monitor, &mut min_b, &mut cur_b, &mut max_b)
                .as_bool()
                && max_b > min_b
            {
                let pct = ((cur_b - min_b) as f64 * 100.0 / (max_b - min_b) as f64).round() as i32;
                self.brightness_percent = pct.clamp(0, 100);
                self.brightness_supported = true;
            }
            let _ = (api.destroy_mons)(count, mons.as_ptr());
        }
    }

    pub fn set_brightness_percent(&mut self, pct: i32) -> HudEvent {
        let clamped = pct.clamp(0, 100);
        self.brightness_percent = clamped;
        if self.dxva2.is_none() {
            self.dxva2 = Dxva2Api::load();
        }
        if let Some(api) = &self.dxva2 {
            unsafe {
                let hmon = MonitorFromPoint(POINT { x: 1, y: 1 }, MONITOR_DEFAULTTOPRIMARY);
                let mut count = 0u32;
                if !hmon.is_invalid() && (api.get_num)(hmon, &mut count).as_bool() && count > 0 {
                    let mut mons = vec![
                        PhysicalMonitorW {
                            h_physical_monitor: HANDLE::default(),
                            sz_desc: [0u16; 128],
                        };
                        count as usize
                    ];
                    if (api.get_mons)(hmon, count, mons.as_mut_ptr()).as_bool() {
                        let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
                        if (api.get_bright)(
                            mons[0].h_physical_monitor,
                            &mut min_b,
                            &mut cur_b,
                            &mut max_b,
                        )
                        .as_bool()
                            && max_b > min_b
                        {
                            let new_b = min_b
                                + ((max_b - min_b) as f64 * (clamped as f64 / 100.0)).round() as u32;
                            if (api.set_bright)(mons[0].h_physical_monitor, new_b).as_bool() {
                                self.brightness_supported = true;
                            }
                        }
                        let _ = (api.destroy_mons)(count, mons.as_ptr());
                    }
                }
            }
        }
        HudEvent {
            kind: HudKind::Brightness,
            value: clamped,
            is_muted: false,
            label: format!("Kecerahan {}%", clamped),
            timestamp_ms: now_unix_ms(),
        }
    }
}

fn resolve_session_app_name(pid: u32) -> String {
    let exe = query_process_exe_path(pid);
    if !exe.is_empty() {
        display_proc_stem(&exe)
    } else {
        format!("PID {}", pid)
    }
}

/// Enumerate per-application audio sessions on the default render endpoint (`IAudioSessionManager2`).
/// Lazy helper intended to be called ONLY while the Control Center `Audio App` view is visible.
pub fn sample_app_audio_sessions(limit: usize) -> Vec<AppAudioSession> {
    if limit == 0 {
        return Vec::new();
    }
    let mut grouped: HashMap<String, AppAudioSession> = HashMap::new();
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return Vec::new();
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return Vec::new();
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return Vec::new();
        };
        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
            return Vec::new();
        };
        let count = session_enum.GetCount().unwrap_or(0).clamp(0, 64);
        for i in 0..count {
            let Ok(ctrl) = session_enum.GetSession(i) else {
                continue;
            };
            let state = ctrl.GetState().ok();
            if state == Some(AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            if ctrl2.IsSystemSoundsSession() == S_OK {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            let name = resolve_session_app_name(pid);
            if name.is_empty() {
                continue;
            }
            let Ok(svol) = ctrl.cast::<ISimpleAudioVolume>() else {
                continue;
            };
            let vol_pct = (svol.GetMasterVolume().unwrap_or(1.0) * 100.0)
                .round()
                .clamp(0.0, 100.0) as i32;
            let muted = svol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let is_active = state == Some(AudioSessionStateActive);

            let key = normalize_proc_stem(&name);
            grouped
                .entry(key)
                .and_modify(|e| {
                    e.is_active |= is_active;
                    if is_active {
                        e.volume_percent = vol_pct;
                        e.is_muted = muted;
                    }
                })
                .or_insert(AppAudioSession {
                    pid,
                    name,
                    volume_percent: vol_pct,
                    is_muted: muted,
                    is_active,
                });
        }
    }
    let mut out: Vec<AppAudioSession> = grouped.into_values().collect();
    out.sort_by(|a, b| {
        b.is_active
            .cmp(&a.is_active)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    out.truncate(limit);
    out
}

/// Toggle mute on all live audio sessions matching `app_name` (case-insensitive normalized stem).
/// Prefers active session state when deciding the flip direction to stay in sync with the UI row.
pub fn toggle_app_audio_mute(app_name: &str) -> bool {
    let target = normalize_proc_stem(app_name);
    if target.is_empty() {
        return false;
    }
    let mut changed = false;
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return false;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = session_enum.GetCount().unwrap_or(0).clamp(0, 64);
        let mut matched: Vec<(ISimpleAudioVolume, bool, bool)> = Vec::new();
        for i in 0..count {
            let Ok(ctrl) = session_enum.GetSession(i) else { continue };
            let state = ctrl.GetState().ok();
            if state == Some(AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            if ctrl2.IsSystemSoundsSession() == S_OK {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            if normalize_proc_stem(&resolve_session_app_name(pid)) != target {
                continue;
            }
            if let Ok(svol) = ctrl.cast::<ISimpleAudioVolume>() {
                let muted = svol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                let is_active = state == Some(AudioSessionStateActive);
                matched.push((svol, is_active, muted));
            }
        }
        if matched.is_empty() {
            return false;
        }
        let current_muted = matched
            .iter()
            .find(|(_, active, _)| *active)
            .or_else(|| matched.first())
            .map(|(_, _, m)| *m)
            .unwrap_or(false);
        let next_mute = !current_muted;
        for (svol, _, _) in matched {
            if svol.SetMute(next_mute, std::ptr::null()).is_ok() {
                changed = true;
            }
        }
    }
    changed
}

/// Set scalar volume (0..=100) on all live audio sessions matching `app_name` (unmutes if pct > 0).
pub fn set_app_audio_volume_percent(app_name: &str, pct: i32) -> bool {
    let target = normalize_proc_stem(app_name);
    if target.is_empty() {
        return false;
    }
    let scalar = (pct.clamp(0, 100) as f32) / 100.0;
    let mut changed = false;
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return false;
        };
        let Ok(dev) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return false;
        };
        let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return false;
        };
        let Ok(session_enum) = mgr.GetSessionEnumerator() else {
            return false;
        };
        let count = session_enum.GetCount().unwrap_or(0).clamp(0, 64);
        for i in 0..count {
            let Ok(ctrl) = session_enum.GetSession(i) else { continue };
            if ctrl.GetState().ok() == Some(AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
            if ctrl2.IsSystemSoundsSession() == S_OK {
                continue;
            }
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            if pid == 0 {
                continue;
            }
            if normalize_proc_stem(&resolve_session_app_name(pid)) != target {
                continue;
            }
            if let Ok(svol) = ctrl.cast::<ISimpleAudioVolume>() {
                if pct > 0 {
                    let _ = svol.SetMute(false, std::ptr::null());
                }
                if svol.SetMasterVolume(scalar, std::ptr::null()).is_ok() {
                    changed = true;
                }
            }
        }
    }
    changed
}
