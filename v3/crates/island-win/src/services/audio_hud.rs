use crate::system::{now_unix_ms, to_wide};
use island_core::state_machine::{HudEvent, HudKind};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, HMODULE, POINT};
use windows::Win32::Graphics::Gdi::{HMONITOR, MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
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
