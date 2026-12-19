//! Lazy native Mica Dark Ops Manager Window Host (0 KB RAM when closed).
//! Mirrors `SettingsWindowHost` (`LayeredSurface` + dark titlebar + `WM_PAINT` BitBlt).

use island_core::ops_opt::{
    FileLockItem, OpsRuntimeStatus, PortConnItem, RollbackEntry, ServiceItem, StartupItem,
};
use island_core::settings::AppSettings;
use island_core::HardwareSnapshot;
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::ops_draw::{draw_ops_frame, OpsAction, OpsHitMap, OpsViewState, OPS_H_DIP, OPS_W_DIP};
use island_win::system::{
    get_primary_screen_info, get_window_dpi_scale, now_unix_ms, read_clipboard_text, to_wide,
};
use island_win::text_input::TextInputState;
use std::ffi::c_void;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{BeginPaint, BitBlt, EndPaint, InvalidateRect, PAINTSTRUCT, SRCCOPY};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN,
    VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, IsIconic, LoadCursorW,
    RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    GWLP_USERDATA, IDC_ARROW, SW_RESTORE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WNDCLASSEXW, WS_CAPTION,
    WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_SYSMENU,
};

#[derive(Debug, Clone)]
pub enum OpsWindowEvent {
    SettingsChanged,
    RefreshAll,
    TrimRamNow,
    InstallService,
    UninstallService,
    ToggleStartup(String),
    ToggleServiceRun(String),
    CycleServiceStart(String),
    RestoreRollback(String),
    QueryFileLocks(String),
    RefreshPorts(String),
    CloseTcpPort {
        local_ip: String,
        local_port: u16,
        remote_ip: String,
        remote_port: u16,
    },
    KillProcessGroup(String),
}

pub struct OpsDataBundle<'a> {
    pub hardware: &'a HardwareSnapshot,
    pub ops: &'a OpsRuntimeStatus,
    pub startup_items: &'a [StartupItem],
    pub service_items: &'a [ServiceItem],
    pub file_locks: &'a [FileLockItem],
    pub lock_error: &'a str,
    pub ports: &'a [PortConnItem],
    pub rollback_entries: &'a [RollbackEntry],
}

struct OpsShared {
    pending_click: Option<(f32, f32)>,
    pending_wheel: i32,
    pending_keys: Vec<u16>,
    pending_chars: Vec<char>,
    want_close: bool,
    dpi_scale: f32,
    blit_dc: isize,
    blit_w: i32,
    blit_h: i32,
}

pub struct OpsManagerWindowHost {
    hwnd: HWND,
    shared: Box<OpsShared>,
    surface: LayeredSurface,
    active_tab: usize,
    scroll_offset: usize,
    confirm_key: Option<String>,
    hits: OpsHitMap,
    filter_input: TextInputState,
    lock_input: TextInputState,
    dpi_scale: f32,
    last_render_sig: u64,
    pending_lock_pick: Option<std::sync::mpsc::Receiver<Option<String>>>,
}

impl OpsManagerWindowHost {
    pub fn open(
        d2d: &D2dContext,
        settings: &AppSettings,
        data: &OpsDataBundle<'_>,
    ) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let dpi_u32 = (96.0 * scale).round().max(96.0) as u32;
        let surface = LayeredSurface::new(d2d, OPS_W_DIP, OPS_H_DIP, scale).ok()?;
        let mut shared = Box::new(OpsShared {
            pending_click: None,
            pending_wheel: 0,
            pending_keys: Vec::new(),
            pending_chars: Vec::new(),
            want_close: false,
            dpi_scale: scale,
            blit_dc: 0,
            blit_w: 0,
            blit_h: 0,
        });

        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let ex = WS_EX_APPWINDOW;
        let cw = (OPS_W_DIP as f32 * scale).round() as i32;
        let ch = (OPS_H_DIP as f32 * scale).round() as i32;
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: cw,
            bottom: ch,
        };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut rc, style, false, ex, dpi_u32);
        }
        let ww = rc.right - rc.left;
        let wh = rc.bottom - rc.top;
        let wx = screen.left_px + (screen.width_px - ww) / 2;
        let wy = screen.top_px + (screen.height_px - wh) / 2;

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeOpsManagerClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(ops_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut OpsShared = &mut *shared;
            let title = to_wide(settings.language.tr(
                "Manajer Optimasi & Diagnostik — IslandNative Ops",
                "Optimization & Diagnostics — IslandNative Ops",
            ));
            let hwnd = CreateWindowExW(
                ex,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                style,
                wx,
                wy,
                ww,
                wh,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?;
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let round: i32 = DWMWCP_ROUND.0;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &round as *const _ as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            hwnd
        };

        let mut host = Self {
            hwnd,
            shared,
            surface,
            active_tab: 0,
            scroll_offset: 0,
            confirm_key: None,
            hits: OpsHitMap::default(),
            filter_input: TextInputState::default(),
            lock_input: TextInputState::default(),
            dpi_scale: scale,
            last_render_sig: 0,
            pending_lock_pick: None,
        };
        host.repaint(d2d, settings, data);
        unsafe {
            let _ = ShowWindow(host.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(host.hwnd);
        }
        Some(host)
    }

    pub fn focus(&self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn sync_data(&mut self, d2d: &D2dContext, settings: &AppSettings, data: &OpsDataBundle<'_>) {
        let sig = compute_data_sig(settings, data);
        if sig != self.last_render_sig {
            self.last_render_sig = sig;
            self.repaint(d2d, settings, data);
        }
    }

    pub fn poll(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        data: &OpsDataBundle<'_>,
    ) -> (Vec<OpsWindowEvent>, bool) {
        let mut events = Vec::new();
        let mut closed = false;
        let mut need_repaint = false;

        // Drain non-blocking background file picker result (never runs modal loop inside WM_TIMER!)
        let now_ms = now_unix_ms();
        if let Some(rx) = self.pending_lock_pick.take() {
            match rx.try_recv() {
                Ok(Some(p)) => {
                    self.lock_input.set_text(&p, now_ms);
                    events.push(OpsWindowEvent::QueryFileLocks(p));
                    need_repaint = true;
                }
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.pending_lock_pick = Some(rx);
                }
            }
        }

        // Scroll wheel support
        let wheel = std::mem::take(&mut self.shared.pending_wheel);
        if wheel != 0 {
            if wheel > 0 {
                self.scroll_offset = self.scroll_offset.saturating_sub(2);
            } else {
                self.scroll_offset = self.scroll_offset.saturating_add(2).min(500);
            }
            need_repaint = true;
        }

        // Keyboard handling for filter/path box
        let filter_before = self.filter_input.text.clone();
        let ctrl_down = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        for vk in self.shared.pending_keys.drain(..) {
            let active_in = if self.active_tab == 3 {
                &mut self.lock_input
            } else {
                &mut self.filter_input
            };
            match vk {
                x if x == VK_BACK.0 => {
                    active_in.backspace(now_ms);
                    need_repaint = true;
                }
                x if x == VK_DELETE.0 => {
                    active_in.delete(now_ms);
                    need_repaint = true;
                }
                x if x == VK_LEFT.0 => {
                    active_in.move_left(now_ms);
                    need_repaint = true;
                }
                x if x == VK_RIGHT.0 => {
                    active_in.move_right(now_ms);
                    need_repaint = true;
                }
                x if x == VK_HOME.0 => {
                    active_in.move_home(now_ms);
                    need_repaint = true;
                }
                x if x == VK_END.0 => {
                    active_in.move_end(now_ms);
                    need_repaint = true;
                }
                x if x == VK_ESCAPE.0 => {
                    self.confirm_key = None;
                    need_repaint = true;
                }
                x if x == VK_RETURN.0 => {
                    if self.active_tab == 3 {
                        events.push(OpsWindowEvent::QueryFileLocks(self.lock_input.text.clone()));
                    } else if self.active_tab == 4 {
                        events.push(OpsWindowEvent::RefreshPorts(self.filter_input.text.clone()));
                    }
                    need_repaint = true;
                }
                x if ctrl_down && (x == b'V' as u16) => {
                    if let Some(clip) = read_clipboard_text() {
                        active_in.insert_str(&clip.replace(['\r', '\n'], ""), now_ms);
                        need_repaint = true;
                    }
                }
                _ => {}
            }
        }
        if self.active_tab == 4 && self.filter_input.text != filter_before {
            self.scroll_offset = 0;
            events.push(OpsWindowEvent::RefreshPorts(self.filter_input.text.clone()));
        }
        for ch in self.shared.pending_chars.drain(..) {
            if !ch.is_control() {
                if self.active_tab == 3 {
                    self.lock_input.insert_char(ch, now_ms);
                } else {
                    self.filter_input.insert_char(ch, now_ms);
                    self.scroll_offset = 0;
                    if self.active_tab == 4 {
                        events.push(OpsWindowEvent::RefreshPorts(self.filter_input.text.clone()));
                    }
                }
                need_repaint = true;
            }
        }

        // Left clicks
        if let Some((x, y)) = self.shared.pending_click.take() {
            let mut hit_act = None;
            for (r, act) in &self.hits.items {
                if r.contains(x, y) {
                    hit_act = Some(act.clone());
                    break;
                }
            }
            if let Some(act) = hit_act {
                match act {
                    OpsAction::SelectTab(t) => {
                        self.active_tab = t;
                        self.scroll_offset = 0;
                        self.confirm_key = None;
                        if t == 4 {
                            events.push(OpsWindowEvent::RefreshPorts(self.filter_input.text.clone()));
                        }
                    }
                    OpsAction::Refresh => {
                        self.confirm_key = None;
                        events.push(OpsWindowEvent::RefreshAll);
                        if self.active_tab == 4 {
                            events.push(OpsWindowEvent::RefreshPorts(self.filter_input.text.clone()));
                        }
                    }
                    OpsAction::TrimRamNow => events.push(OpsWindowEvent::TrimRamNow),
                    OpsAction::ToggleAutoTrim => {
                        settings.ops_auto_trim_enabled = !settings.ops_auto_trim_enabled;
                        settings.normalize();
                        events.push(OpsWindowEvent::SettingsChanged);
                    }
                    OpsAction::ThresholdStep(d) => {
                        let next = (settings.ops_ram_trim_threshold_pct as i16 + d as i16).clamp(70, 95);
                        settings.ops_ram_trim_threshold_pct = next as u8;
                        events.push(OpsWindowEvent::SettingsChanged);
                    }
                    OpsAction::CooldownStep(d) => {
                        let next = (settings.ops_ram_trim_cooldown_sec as i32 + d).clamp(60, 3600);
                        settings.ops_ram_trim_cooldown_sec = next as u32;
                        events.push(OpsWindowEvent::SettingsChanged);
                    }
                    OpsAction::InstallService => events.push(OpsWindowEvent::InstallService),
                    OpsAction::UninstallService => events.push(OpsWindowEvent::UninstallService),
                    OpsAction::RestoreEntry(id) => events.push(OpsWindowEvent::RestoreRollback(id)),
                    OpsAction::ToggleStartup(id) => {
                        let ck = format!("startup:{id}");
                        if self.confirm_key.as_deref() == Some(ck.as_str()) {
                            self.confirm_key = None;
                            events.push(OpsWindowEvent::ToggleStartup(id));
                        } else {
                            self.confirm_key = Some(ck);
                        }
                    }
                    OpsAction::ToggleServiceRun(name) => {
                        let ck = format!("svc:{name}");
                        if self.confirm_key.as_deref() == Some(ck.as_str()) {
                            self.confirm_key = None;
                            events.push(OpsWindowEvent::ToggleServiceRun(name));
                        } else {
                            self.confirm_key = Some(ck);
                        }
                    }
                    OpsAction::CycleServiceStart(name) => {
                        events.push(OpsWindowEvent::CycleServiceStart(name));
                    }
                    OpsAction::BrowseLockFile => {
                        if self.pending_lock_pick.is_none() {
                            let (tx, rx) = std::sync::mpsc::channel();
                            self.pending_lock_pick = Some(rx);
                            let _ = std::thread::Builder::new()
                                .name("island-ops-picker".into())
                                .spawn(move || {
                                    let _ = tx.send(open_file_dialog(HWND::default()));
                                });
                        }
                    }
                    OpsAction::QueryFileLocks => {
                        events.push(OpsWindowEvent::QueryFileLocks(self.lock_input.text.clone()));
                    }
                    OpsAction::KillLockPid(proc_name) => {
                        let ck = format!("lock:{proc_name}");
                        if self.confirm_key.as_deref() == Some(ck.as_str()) {
                            self.confirm_key = None;
                            events.push(OpsWindowEvent::KillProcessGroup(proc_name));
                        } else {
                            self.confirm_key = Some(ck);
                        }
                    }
                    OpsAction::CloseTcpPort {
                        local_ip,
                        local_port,
                        remote_ip,
                        remote_port,
                    } => {
                        events.push(OpsWindowEvent::CloseTcpPort {
                            local_ip,
                            local_port,
                            remote_ip,
                            remote_port,
                        });
                    }
                    OpsAction::KillPortProc(proc_name) => {
                        let ck = format!("port:{proc_name}");
                        if self.confirm_key.as_deref() == Some(ck.as_str()) {
                            self.confirm_key = None;
                            events.push(OpsWindowEvent::KillProcessGroup(proc_name));
                        } else {
                            self.confirm_key = Some(ck);
                        }
                    }
                    OpsAction::FocusInput | OpsAction::ClearConfirm => {
                        self.confirm_key = None;
                    }
                }
                need_repaint = true;
            } else if self.confirm_key.is_some() {
                self.confirm_key = None;
                need_repaint = true;
            }
        }

        if self.shared.want_close {
            closed = true;
        }
        if need_repaint && !closed {
            self.repaint(d2d, settings, data);
        }
        (events, closed)
    }

    pub fn repaint(&mut self, d2d: &D2dContext, settings: &AppSettings, data: &OpsDataBundle<'_>) {
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { self.dpi_scale };
        self.shared.dpi_scale = self.dpi_scale;
        if self
            .surface
            .ensure_size(OPS_W_DIP, OPS_H_DIP, self.dpi_scale)
            .is_err()
        {
            self.shared.blit_dc = 0;
            return;
        }

        let view = OpsViewState {
            active_tab: self.active_tab,
            scroll_offset: self.scroll_offset,
            confirm_key: self.confirm_key.as_deref(),
            hardware: data.hardware,
            ops: data.ops,
            startup_items: data.startup_items,
            service_items: data.service_items,
            file_locks: data.file_locks,
            lock_error: data.lock_error,
            ports: data.ports,
            rollback_entries: data.rollback_entries,
            input: &self.lock_input,
            filter_text: &self.filter_input.text,
        };
        let mut new_hits = OpsHitMap::default();
        if self
            .surface
            .render_to_buffer(d2d, |rt, ctx| {
                new_hits = draw_ops_frame(rt, ctx, OPS_W_DIP as f32, OPS_H_DIP as f32, settings, &view);
            })
            .is_ok()
        {
            self.hits = new_hits;
            self.shared.blit_dc = self.surface.mem_dc_raw();
            self.shared.blit_w = self.surface.width_px();
            self.shared.blit_h = self.surface.height_px();
            unsafe {
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        } else {
            self.shared.blit_dc = 0;
        }
    }
}

impl Drop for OpsManagerWindowHost {
    fn drop(&mut self) {
        self.shared.blit_dc = 0;
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn compute_data_sig(settings: &AppSettings, d: &OpsDataBundle<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    settings.language.code().hash(&mut h);
    settings.ops_auto_trim_enabled.hash(&mut h);
    settings.ops_ram_trim_threshold_pct.hash(&mut h);
    settings.ops_ram_trim_cooldown_sec.hash(&mut h);
    d.hardware.cpu_load.round().to_bits().hash(&mut h);
    d.hardware.ram_used_gb.round().to_bits().hash(&mut h);
    d.ops.svc_installed.hash(&mut h);
    d.ops.svc_running.hash(&mut h);
    d.ops.last_message.hash(&mut h);
    d.ops.last_trim.as_ref().map(|t| t.timestamp_ms).hash(&mut h);
    d.startup_items.len().hash(&mut h);
    d.service_items.len().hash(&mut h);
    d.file_locks.len().hash(&mut h);
    d.lock_error.hash(&mut h);
    d.ports.len().hash(&mut h);
    d.rollback_entries.len().hash(&mut h);
    d.rollback_entries.iter().filter(|e| !e.restored).count().hash(&mut h);
    h.finish()
}

fn open_file_dialog(owner: HWND) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let filter = to_wide("All Files (*.*)\0*.*\0");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
        ..Default::default()
    };
    let ok = unsafe { GetOpenFileNameW(&mut ofn).as_bool() };
    if ok {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]);
        if s.is_empty() { None } else { Some(s) }
    } else {
        None
    }
}

unsafe extern "system" fn ops_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OpsShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if sh.blit_dc != 0 && sh.blit_w > 0 && sh.blit_h > 0 {
                    let src = windows::Win32::Graphics::Gdi::HDC(sh.blit_dc as *mut c_void);
                    let _ = BitBlt(hdc, 0, 0, sh.blit_w, sh.blit_h, src, 0, 0, SRCCOPY);
                }
                let _ = EndPaint(hwnd, &mut ps);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sc = sh.dpi_scale.max(0.5);
                sh.pending_click = Some((px / sc, py / sc));
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                sh.pending_wheel += delta;
                return LRESULT(0);
            }
            WM_KEYDOWN => {
                sh.pending_keys.push(wparam.0 as u16);
                return LRESULT(0);
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(wparam.0 as u32) {
                    sh.pending_chars.push(ch);
                }
                return LRESULT(0);
            }
            WM_CLOSE => {
                sh.want_close = true;
                return LRESULT(0);
            }
            windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
