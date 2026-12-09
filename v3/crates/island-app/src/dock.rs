use island_core::geometry::{
    compute_dock_auto_hide_target, compute_dock_top, resolve_dock_bottom_dip,
    should_wake_from_bottom_edge,
};
use island_core::motion::{DirtyRegion, IRect};
use island_core::settings::{AppSettings, DockBehaviorMode};
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::dock_draw::{
    draw_dock_frame, DockHitMap, DockIconEntry, DockViewState, DOCK_CANVAS_H_DIP, DOCK_CANVAS_W_DIP,
};
use island_win::dock_preview::DockPreviewWindow;
use island_win::services::launcher::{
    extract_exe_icon_png, focus_or_launch_dock_app, snapshot_running_dock_apps, DockAppItem,
};
use island_win::services::sfx::play_click;
use island_win::system::{
    ensure_window_topmost, get_cursor_pos_px, get_local_time_hhmm, get_power_snapshot,
    get_primary_screen_info, get_window_dpi_scale, is_left_mouse_button_down,
    is_window_demoted_or_occluded, now_unix_ms, set_window_click_through, to_wide,
    track_popup_menu_safely,
};
use std::ffi::c_void;
use std::path::Path;
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    FindWindowW, GetCursorPos, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, LoadCursorW,
    PostMessageW, RegisterClassExW, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW, GWLP_USERDATA,
    IDC_ARROW, MF_CHECKED, MF_SEPARATOR, MF_STRING, SW_HIDE, SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, WM_CLOSE, WM_LBUTTONUP, WM_NCCREATE, WM_RBUTTONUP, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const MAX_ICON_CACHE: usize = 32;

#[derive(Debug, Clone)]
pub enum DockAction {
    None,
    SaveSettings,
    OpenSettings,
    OpenControlCenter,
    SwitchDesktop(usize),
}

struct DockWndEvent {
    pending_lclick: Option<(f32, f32)>,
    pending_rclick: Option<(f32, f32)>,
    dpi_scale: f32,
}

pub struct DockController {
    hwnd: HWND,
    wnd_ev: Box<DockWndEvent>,
    surface: Option<LayeredSurface>,
    preview: Option<DockPreviewWindow>,
    view: DockViewState,
    hits: DockHitMap,
    icon_cache: Vec<(String, Option<Vec<u8>>)>,
    last_app_refresh_ms: i64,
    last_signature: String,
    last_hover_ms: i64,
    win_left_dip: f64,
    win_top_dip: f64,
    base_top_dip: f64,
    dpi_scale: f32,
    current_slide_dip: f64,
    current_opacity: f64,
    target_slide_dip: f64,
    target_opacity: f64,
    last_open_shell_w: f64,
    last_cursor_move_ms: i64,
    last_zorder_check_ms: i64,
    click_through_active: bool,
    context_menu_open: bool,
    visible_on_screen: bool,
    dirty_region: DirtyRegion,
    full_dirty: bool,
    dirty: bool,
}

impl DockController {
    pub fn create(_d2d: &D2dContext, settings: &AppSettings) -> Option<Self> {
        let screen = get_primary_screen_info();
        let mut wnd_ev = Box::new(DockWndEvent {
            pending_lclick: None,
            pending_rclick: None,
            dpi_scale: screen.dpi_scale,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3DockClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(dock_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut DockWndEvent = &mut *wnd_ev;
            let title = to_wide("IslandNative v3 Dock");
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                0,
                0,
                (DOCK_CANVAS_W_DIP as f32 * screen.dpi_scale).round() as i32,
                (DOCK_CANVAS_H_DIP as f32 * screen.dpi_scale).round() as i32,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?
        };

        let start_hidden = settings.dock_behavior != DockBehaviorMode::Fixed;
        if start_hidden {
            set_window_click_through(hwnd, true);
        }

        let init_target = compute_dock_auto_hide_target(
            settings.dock_behavior,
            false,
            0.0,
            70.0,
            0,
        );
        let (bat, chg, has_bat) = get_power_snapshot();
        let mut ctrl = Self {
            hwnd,
            wnd_ev,
            surface: None, // Lazy-allocated on first visible frame so hidden Dock uses ~0 MB!
            preview: None, // Lazy-created on first running-app hover to keep idle memory minimal!
            view: DockViewState {
                clock_text: get_local_time_hhmm(),
                battery_percent: bat,
                is_charging: chg,
                has_battery: has_bat,
                wifi_online: true,
                opacity: init_target.target_opacity as f32,
                slide_dip: init_target.target_slide_dip as f32,
                is_peek_hidden: settings.dock_behavior == DockBehaviorMode::Peek,
                ..DockViewState::default()
            },
            hits: DockHitMap::default(),
            icon_cache: Vec::new(),
            last_app_refresh_ms: 0,
            last_signature: String::new(),
            last_hover_ms: 0,
            win_left_dip: 0.0,
            win_top_dip: 0.0,
            base_top_dip: 0.0,
            dpi_scale: screen.dpi_scale,
            current_slide_dip: init_target.target_slide_dip,
            current_opacity: init_target.target_opacity,
            target_slide_dip: init_target.target_slide_dip,
            target_opacity: init_target.target_opacity,
            last_open_shell_w: 440.0,
            last_cursor_move_ms: 0,
            last_zorder_check_ms: 0,
            click_through_active: start_hidden,
            context_menu_open: false,
            visible_on_screen: false,
            dirty_region: DirtyRegion::EMPTY,
            full_dirty: true,
            dirty: true,
        };
        if !start_hidden {
            ctrl.refresh_apps(settings, now_unix_ms(), true);
        }
        Some(ctrl)
    }

    pub fn mark_dirty(&mut self) {
        self.full_dirty = true;
        self.dirty = true;
    }

    /// True ONLY while sliding/fading toward a new target or actively moving cursor across magnified icons.
    /// Settled `Peek` (0.32 opacity) and settled `AutoHide` (0.0) both return `false` -> 0% idle CPU!
    pub fn is_animating(&self) -> bool {
        let moving_to_target = (self.current_slide_dip - self.target_slide_dip).abs() > 0.4
            || (self.current_opacity - self.target_opacity).abs() > 0.015;
        let recent_hover_mag =
            self.view.cursor_x_dip.is_some() && (now_unix_ms() - self.last_cursor_move_ms) < 220;
        moving_to_target || recent_hover_mag
    }

    fn get_cached_icon(&mut self, exe_path: &str) -> Option<Vec<u8>> {
        if exe_path.is_empty() {
            return None;
        }
        if let Some(pos) = self
            .icon_cache
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case(exe_path))
        {
            let item = self.icon_cache.remove(pos);
            let res = item.1.clone();
            self.icon_cache.push(item);
            return res;
        }
        let png = extract_exe_icon_png(exe_path);
        if self.icon_cache.len() >= MAX_ICON_CACHE {
            self.icon_cache.remove(0);
        }
        self.icon_cache.push((exe_path.to_string(), png.clone()));
        png
    }

    fn refresh_apps(&mut self, _settings: &AppSettings, now_ms: i64, force: bool) {
        if !force && now_ms - self.last_app_refresh_ms < 1200 {
            return;
        }
        self.last_app_refresh_ms = now_ms;
        // Show ONLY currently running visible programs on the Dock (no unlaunched pins or background apps),
        // preserving existing icon order so clicking between apps never shuffles the Dock!
        let mut fresh = snapshot_running_dock_apps();
        let mut ordered: Vec<DockAppItem> = Vec::with_capacity(fresh.len());
        let app_key = |exe: &str, title: &str| -> String {
            let low = exe.to_ascii_lowercase();
            if low.ends_with("applicationframehost.exe") {
                format!("{}::{}", low, title.to_ascii_lowercase())
            } else {
                low
            }
        };
        for prev in &self.view.apps {
            let pk = app_key(&prev.exe_path, &prev.title);
            if let Some(pos) = fresh
                .iter()
                .position(|f| app_key(&f.exe_path, &f.title) == pk)
            {
                ordered.push(fresh.remove(pos));
            }
        }
        ordered.extend(fresh);

        let mut sig = String::with_capacity(ordered.len() * 48);
        for a in &ordered {
            sig.push_str(&a.exe_path);
            sig.push(':');
            sig.push_str(&a.hwnd.to_string());
            sig.push(':');
            sig.push_str(&a.title);
            sig.push(if a.is_running { '1' } else { '0' });
            sig.push(if a.is_foreground { '1' } else { '0' });
            sig.push('|');
        }
        if !force && sig == self.last_signature {
            return;
        }
        self.last_signature = sig;
        let mut entries = Vec::with_capacity(ordered.len());
        for a in ordered {
            let icon_png = self.get_cached_icon(&a.exe_path);
            entries.push(DockIconEntry {
                title: a.title,
                exe_path: a.exe_path,
                hwnd: a.hwnd,
                is_running: a.is_running,
                is_pinned: false,
                is_foreground: a.is_foreground,
                icon_png,
            });
        }
        self.view.apps = entries;
        self.mark_dirty();
    }

    /// 40ms logic tick driving Ultra-Bottom Edge wake, zero-delay hide, magnification, DWM preview, and clicks.
    pub fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        fullscreen_hidden: bool,
        wifi_online: bool,
        vpn_badge: &str,
        desktop_idx: usize,
        desktop_count: usize,
        clock_text: &str,
        battery_percent: i32,
        is_charging: bool,
        has_battery: bool,
    ) -> DockAction {
        let now_ms = now_unix_ms();
        let mut action = DockAction::None;

        if !settings.dock_visible || fullscreen_hidden {
            self.hide_preview();
            if self.visible_on_screen {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible_on_screen = false;
                island_win::log_info(&format!(
                    "Dock hidden (dock_visible={} fullscreen={})",
                    settings.dock_visible, fullscreen_hidden
                ));
            }
            return action;
        }

        // Self-heal Dock visibility & HWND_TOPMOST Z-order if externally hidden or occluded by another topmost window
        if self.visible_on_screen
            && !self.context_menu_open
            && now_ms - self.last_zorder_check_ms >= 1_200
        {
            self.last_zorder_check_ms = now_ms;
            unsafe {
                if !IsWindowVisible(self.hwnd).as_bool() {
                    self.visible_on_screen = false;
                    self.full_dirty = true;
                    self.dirty = true;
                } else if is_window_demoted_or_occluded(self.hwnd) {
                    ensure_window_topmost(self.hwnd);
                }
            }
        }

        // Handle pending mouse clicks from dock_wnd_proc
        if let Some((x, y)) = self.wnd_ev.pending_lclick.take() {
            action = self.on_left_click(x, y, settings);
        }
        if let Some((x, y)) = self.wnd_ev.pending_rclick.take() {
            action = self.on_right_click(x, y, settings);
        }

        // Sync status fields
        if self.view.wifi_online != wifi_online
            || self.view.vpn_badge != vpn_badge
            || self.view.desktop_idx != desktop_idx
            || self.view.desktop_count != desktop_count
            || self.view.clock_text != clock_text
            || self.view.battery_percent != battery_percent
            || self.view.is_charging != is_charging
        {
            self.view.wifi_online = wifi_online;
            self.view.vpn_badge = vpn_badge.to_string();
            self.view.desktop_idx = desktop_idx;
            self.view.desktop_count = desktop_count;
            self.view.clock_text = clock_text.to_string();
            self.view.battery_percent = battery_percent;
            self.view.is_charging = is_charging;
            self.view.has_battery = has_battery;
            if !self.click_through_active {
                self.mark_dirty();
            }
        }

        if !self.click_through_active {
            self.refresh_apps(settings, now_ms, false);
        }

        // Compute bottom-center position respecting visible Windows taskbar
        let screen = get_primary_screen_info();
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { screen.dpi_scale };
        self.wnd_ev.dpi_scale = self.dpi_scale;

        let scale = self.dpi_scale.max(0.5) as f64;
        let screen_bottom_dip = (screen.top_px + screen.height_px) as f64 / scale;
        let work_bottom_dip = screen.work_bottom_px as f64 / scale;
        let visible_tb_top = visible_taskbar_top_dip(screen.top_px, screen.height_px, scale);
        let anchor_bottom_dip = resolve_dock_bottom_dip(
            screen_bottom_dip,
            work_bottom_dip,
            visible_tb_top,
            settings.replace_taskbar,
        );

        self.win_left_dip =
            screen.left_dip() + (screen.width_dip() - DOCK_CANVAS_W_DIP as f64) * 0.5;
        let dock_bar_top = compute_dock_top(anchor_bottom_dip, visible_tb_top, 70.0, 2.0);
        self.base_top_dip = (dock_bar_top + 70.0 - DOCK_CANVAS_H_DIP as f64).max(0.0);
        self.win_top_dip = self.base_top_dip;

        // Ultra-Bottom Edge wake & instant zero-delay auto-hide
        // Preserve the full open Dock width (not the 148px Peek bar) & target settled top so waking never bounces shut!
        if !self.view.is_peek_hidden && self.hits.shell_rect.width() > 160.0 {
            self.last_open_shell_w = self.hits.shell_rect.width() as f64;
        }
        let shell_w = self.last_open_shell_w.max(360.0);
        let dock_left_dip = if !self.view.is_peek_hidden && self.hits.shell_rect.width() > 160.0 {
            self.win_left_dip + self.hits.shell_rect.left as f64
        } else {
            screen.left_dip() + (screen.width_dip() - shell_w) * 0.5
        };
        let target_open_shell_top_dip = self.win_top_dip + (DOCK_CANVAS_H_DIP as f64 - 8.0 - 62.0);
        let dock_shell_top_dip = if !self.view.is_peek_hidden && self.hits.shell_rect.width() > 160.0
        {
            (self.win_top_dip + self.hits.shell_rect.top as f64).min(target_open_shell_top_dip)
        } else {
            target_open_shell_top_dip
        };

        let mut cursor_active = self.context_menu_open;
        let mut next_cursor_x: Option<f32> = None;
        let mut next_hover_idx: Option<usize> = None;

        if !self.context_menu_open {
            if let Some((px, py)) = get_cursor_pos_px() {
                let cx = px as f64 / scale;
                let cy = py as f64 / scale;
                let ldown = is_left_mouse_button_down();
                let at_bottom_edge = should_wake_from_bottom_edge(
                    cx,
                    cy,
                    screen_bottom_dip,
                    dock_left_dip,
                    shell_w,
                    ldown,
                );
                let inside_open = !self.click_through_active
                    && cx >= dock_left_dip - 12.0
                    && cx <= dock_left_dip + shell_w + 12.0
                    && cy >= dock_shell_top_dip - 20.0
                    && cy <= screen_bottom_dip;
                cursor_active = at_bottom_edge || inside_open;

                if inside_open || (at_bottom_edge && !self.click_through_active) {
                    let lx = (cx - self.win_left_dip) as f32;
                    let ly = (cy - self.win_top_dip) as f32;
                    next_cursor_x = Some(lx);
                    for &(idx, r) in &self.hits.icon_rects {
                        if r.inflate(3.0, 14.0).contains(lx, ly) {
                            next_hover_idx = Some(idx);
                            break;
                        }
                    }
                }
            }
        }

        if cursor_active {
            self.last_hover_ms = now_ms;
        }
        let ms_since_hover = (now_ms - self.last_hover_ms).max(0) as f64;
        let target = compute_dock_auto_hide_target(
            settings.dock_behavior,
            cursor_active,
            ms_since_hover,
            70.0,
            0, // Zero-delay auto-hide per user requirement!
        );
        self.target_slide_dip = target.target_slide_dip;
        self.target_opacity = target.target_opacity;

        // Toggle WS_EX_TRANSPARENT click-through immediately when hidden/shown
        if target.is_hidden != self.click_through_active {
            self.click_through_active = target.is_hidden;
            set_window_click_through(self.hwnd, target.is_hidden);
            if !target.is_hidden {
                ensure_window_topmost(self.hwnd);
                self.refresh_apps(settings, now_ms, true);
            }
        }

        // Smooth glide interpolation
        let prev_slide = self.current_slide_dip;
        let prev_op = self.current_opacity;
        self.current_slide_dip += (target.target_slide_dip - self.current_slide_dip) * 0.45;
        if (target.target_slide_dip - self.current_slide_dip).abs() < 0.4 {
            self.current_slide_dip = target.target_slide_dip;
        }
        self.current_opacity += (target.target_opacity - self.current_opacity) * 0.45;
        if (target.target_opacity - self.current_opacity).abs() < 0.02 {
            self.current_opacity = target.target_opacity;
        }

        let is_peek_hidden =
            target.is_hidden && settings.dock_behavior == DockBehaviorMode::Peek && self.current_opacity <= 0.36;

        if target.is_hidden {
            next_cursor_x = None;
            next_hover_idx = None;
            self.hide_preview();
        } else if let Some(idx) = next_hover_idx {
            if settings.dock_window_preview {
                if let Some(app) = self.view.apps.get(idx) {
                    if app.is_running && app.hwnd != 0 {
                        if let Some((_, ir)) = self.hits.icon_rects.iter().find(|(i, _)| *i == idx) {
                            let anchor_x = self.win_left_dip + ir.mid_x() as f64;
                            let top_y = self.win_top_dip + ir.top as f64 - 24.0;
                            if self.preview.is_none() {
                                self.preview = DockPreviewWindow::create();
                            }
                            if let Some(prev) = &mut self.preview {
                                prev.show_for_window(
                                    app.hwnd,
                                    &app.title,
                                    anchor_x,
                                    top_y,
                                    self.dpi_scale,
                                );
                            }
                        }
                    } else {
                        self.hide_preview();
                    }
                }
            } else {
                self.hide_preview();
            }
        } else {
            self.hide_preview();
        }

        let cursor_moved = match (self.view.cursor_x_dip, next_cursor_x) {
            (Some(a), Some(b)) => (a - b).abs() > 0.75,
            (None, None) => false,
            _ => true,
        };
        if cursor_moved {
            self.last_cursor_move_ms = now_ms;
        }
        if cursor_moved
            || self.view.hovered_idx != next_hover_idx
            || (self.current_slide_dip - prev_slide).abs() > 0.1
            || (self.current_opacity - prev_op).abs() > 0.005
            || self.view.is_peek_hidden != is_peek_hidden
        {
            let anim_or_mode_changed = (self.current_slide_dip - prev_slide).abs() > 0.1
                || (self.current_opacity - prev_op).abs() > 0.005
                || self.view.is_peek_hidden != is_peek_hidden
                || is_peek_hidden
                || !self.visible_on_screen;
            if anim_or_mode_changed || self.hits.icon_rects.is_empty() {
                self.full_dirty = true;
            } else {
                // Cursor magnification bends neighboring icons, so include ±2 icon band when hovering.
                let mut recorded = false;
                for &(idx, r) in &self.hits.icon_rects {
                    let near_cur = next_hover_idx.is_some_and(|h| h.abs_diff(idx) <= 2);
                    let near_prev = self.view.hovered_idx.is_some_and(|h| h.abs_diff(idx) <= 2);
                    if near_cur || near_prev {
                        self.dirty_region.add(IRect::new(
                            r.left.floor() as i32 - 28,
                            0,
                            r.right.ceil() as i32 + 28,
                            DOCK_CANVAS_H_DIP as i32,
                        ));
                        recorded = true;
                    }
                }
                if !recorded {
                    self.full_dirty = true;
                }
            }
            self.view.cursor_x_dip = next_cursor_x;
            self.view.hovered_idx = next_hover_idx;
            self.view.slide_dip = self.current_slide_dip as f32;
            self.view.opacity = self.current_opacity as f32;
            self.view.is_peek_hidden = is_peek_hidden;
            self.dirty = true;
        }

        if self.current_opacity <= 0.01 && !is_peek_hidden {
            if self.visible_on_screen {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible_on_screen = false;
            }
            self.dirty_region.clear();
            self.full_dirty = true;
            self.dirty = false;
            return action;
        }

        if self.dirty || !self.visible_on_screen {
            self.render_now(d2d, settings);
        }
        action
    }

    fn render_now(&mut self, d2d: &D2dContext, settings: &AppSettings) {
        let (cw, ch, draw_left_dip, draw_top_dip) = if self.view.is_peek_hidden {
            let pw = 164u32;
            let ph = 12u32;
            let pl = self.win_left_dip + (DOCK_CANVAS_W_DIP as f64 - pw as f64) * 0.5;
            let pt = self.win_top_dip + (DOCK_CANVAS_H_DIP as f64 - ph as f64);
            (pw, ph, pl, pt)
        } else {
            (
                DOCK_CANVAS_W_DIP,
                DOCK_CANVAS_H_DIP,
                self.win_left_dip,
                self.win_top_dip,
            )
        };
        if self.surface.is_none() {
            self.surface = LayeredSurface::new(d2d, cw, ch, self.dpi_scale).ok();
        }
        let Some(surface) = &mut self.surface else {
            return;
        };
        let _ = surface.ensure_size(cw, ch, self.dpi_scale);
        let win_x_px = (draw_left_dip * self.dpi_scale as f64).round() as i32;
        let win_y_px = (draw_top_dip * self.dpi_scale as f64).round() as i32;

        let view = &self.view;
        let dirty_arg = if self.full_dirty || !self.visible_on_screen || self.dirty_region.is_empty() {
            None
        } else {
            Some(&self.dirty_region)
        };
        let mut new_hits = DockHitMap::default();
        let present_res = surface.render_dirty_and_present(
            self.hwnd,
            win_x_px,
            win_y_px,
            255,
            dirty_arg,
            d2d,
            |rt, ctx| {
                new_hits = draw_dock_frame(rt, ctx, cw as f32, ch as f32, settings, view);
            },
        );
        if let Err(err) = present_res {
            island_win::log_err(&format!(
                "Dock render_dirty_and_present failed: {err:?}; recreating surface"
            ));
            if let Ok(rebuilt) = LayeredSurface::new(d2d, cw, ch, self.dpi_scale) {
                *surface = rebuilt;
                let _ = surface.render_dirty_and_present(
                    self.hwnd,
                    win_x_px,
                    win_y_px,
                    255,
                    None,
                    d2d,
                    |rt, ctx| {
                        new_hits = draw_dock_frame(rt, ctx, cw as f32, ch as f32, settings, view);
                    },
                );
            }
        }
        self.hits = new_hits;
        self.dirty_region.clear();
        self.full_dirty = false;
        if !self.visible_on_screen {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            ensure_window_topmost(self.hwnd);
            self.visible_on_screen = true;
            island_win::log_info(&format!(
                "Dock shown (peek={} x={} y={} dpi={:.2})",
                self.view.is_peek_hidden, win_x_px, win_y_px, self.dpi_scale
            ));
        }
        self.dirty = false;
    }

    fn on_left_click(&mut self, x: f32, y: f32, settings: &AppSettings) -> DockAction {
        self.hide_preview();
        for &(d_idx, r) in &self.hits.desktop_pills {
            if r.inflate(2.0, 4.0).contains(x, y) {
                play_click(settings.sfx_enabled);
                return DockAction::SwitchDesktop(d_idx);
            }
        }
        for &(idx, r) in &self.hits.icon_rects {
            if r.inflate(3.0, 8.0).contains(x, y) {
                if let Some(app) = self.view.apps.get(idx) {
                    play_click(settings.sfx_enabled);
                    focus_or_launch_dock_app(&DockAppItem {
                        title: app.title.clone(),
                        exe_path: app.exe_path.clone(),
                        hwnd: app.hwnd,
                        is_running: app.is_running,
                        is_pinned: app.is_pinned,
                        is_foreground: app.is_foreground,
                    });
                }
                return DockAction::None;
            }
        }
        if !self.hits.status_rect.is_empty() && self.hits.status_rect.inflate(4.0, 4.0).contains(x, y)
        {
            play_click(settings.sfx_enabled);
            return DockAction::OpenControlCenter;
        }
        DockAction::None
    }

    fn on_right_click(&mut self, x: f32, y: f32, settings: &mut AppSettings) -> DockAction {
        self.hide_preview();
        self.context_menu_open = true;

        // Check if user right-clicked an app icon
        for &(idx, r) in &self.hits.icon_rects {
            if r.inflate(3.0, 6.0).contains(x, y) {
                if let Some(app) = self.view.apps.get(idx).cloned() {
                    let act = self.show_icon_context_menu(&app, settings);
                    self.context_menu_open = false;
                    self.last_hover_ms = now_unix_ms();
                    return act;
                }
            }
        }

        // Otherwise show Dock behavior context menu
        let act = self.show_dock_context_menu(settings);
        self.context_menu_open = false;
        self.last_hover_ms = now_unix_ms();
        act
    }

    fn show_icon_context_menu(
        &mut self,
        app: &DockIconEntry,
        _settings: &mut AppSettings,
    ) -> DockAction {
        const ID_FOCUS: usize = 1;
        const ID_CLOSE: usize = 3;
        const ID_LOC: usize = 4;

        let cmd = unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return DockAction::None;
            };
            let lbl1 = to_wide("Fokus Jendela");
            let _ = AppendMenuW(hmenu, MF_STRING, ID_FOCUS, PCWSTR(lbl1.as_ptr()));
            if app.is_running && app.hwnd != 0 {
                let lbl3 = to_wide("Tutup Jendela");
                let _ = AppendMenuW(hmenu, MF_STRING, ID_CLOSE, PCWSTR(lbl3.as_ptr()));
            }
            if !app.exe_path.is_empty() && Path::new(&app.exe_path).is_file() {
                let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                let lbl4 = to_wide("Buka Lokasi Berkas");
                let _ = AppendMenuW(hmenu, MF_STRING, ID_LOC, PCWSTR(lbl4.as_ptr()));
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let picked = track_popup_menu_safely(
                self.hwnd,
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
            );
            let _ = DestroyMenu(hmenu);
            picked
        };

        match cmd {
            ID_FOCUS => {
                focus_or_launch_dock_app(&DockAppItem {
                    title: app.title.clone(),
                    exe_path: app.exe_path.clone(),
                    hwnd: app.hwnd,
                    is_running: app.is_running,
                    is_pinned: false,
                    is_foreground: app.is_foreground,
                });
                DockAction::None
            }
            ID_CLOSE => {
                if app.hwnd != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(app.hwnd as *mut c_void),
                            WM_CLOSE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                DockAction::None
            }
            ID_LOC => {
                let _ = Command::new("explorer.exe")
                    .arg(format!("/select,\"{}\"", app.exe_path))
                    .spawn();
                DockAction::None
            }
            _ => DockAction::None,
        }
    }

    fn show_dock_context_menu(&mut self, settings: &mut AppSettings) -> DockAction {
        const ID_FIXED: usize = 10;
        const ID_AUTOHIDE: usize = 11;
        const ID_PEEK: usize = 12;
        const ID_SETTINGS: usize = 13;

        let cmd = unsafe {
            let Ok(hmenu) = CreatePopupMenu() else {
                return DockAction::None;
            };
            let f_fixed = if settings.dock_behavior == DockBehaviorMode::Fixed {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let f_auto = if settings.dock_behavior == DockBehaviorMode::AutoHide {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let f_peek = if settings.dock_behavior == DockBehaviorMode::Peek {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let l1 = to_wide("Mode Dock: Selalu Tampil (Fixed)");
            let l2 = to_wide("Mode Dock: Auto-Hide (Sembunyi Otomatis)");
            let l3 = to_wide("Mode Dock: Peek (Tab Kecil di Bawah)");
            let l4 = to_wide("Pengaturan IslandNative v3…");
            let _ = AppendMenuW(hmenu, f_fixed, ID_FIXED, PCWSTR(l1.as_ptr()));
            let _ = AppendMenuW(hmenu, f_auto, ID_AUTOHIDE, PCWSTR(l2.as_ptr()));
            let _ = AppendMenuW(hmenu, f_peek, ID_PEEK, PCWSTR(l3.as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(hmenu, MF_STRING, ID_SETTINGS, PCWSTR(l4.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let picked = track_popup_menu_safely(
                self.hwnd,
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
                pt.x,
                pt.y,
            );
            let _ = DestroyMenu(hmenu);
            picked
        };

        match cmd {
            ID_FIXED => {
                settings.dock_behavior = DockBehaviorMode::Fixed;
                self.mark_dirty();
                DockAction::SaveSettings
            }
            ID_AUTOHIDE => {
                settings.dock_behavior = DockBehaviorMode::AutoHide;
                self.mark_dirty();
                DockAction::SaveSettings
            }
            ID_PEEK => {
                settings.dock_behavior = DockBehaviorMode::Peek;
                self.mark_dirty();
                DockAction::SaveSettings
            }
            ID_SETTINGS => DockAction::OpenSettings,
            _ => DockAction::None,
        }
    }

    pub fn hide_preview(&mut self) {
        if let Some(p) = &mut self.preview {
            p.hide();
        }
    }
}

impl Drop for DockController {
    fn drop(&mut self) {
        self.preview = None;
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

fn visible_taskbar_top_dip(screen_top_px: i32, screen_h_px: i32, scale: f64) -> Option<f64> {
    unsafe {
        let cls = to_wide("Shell_TrayWnd");
        let Ok(tb) = FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) else {
            return None;
        };
        if tb.0.is_null() || !IsWindowVisible(tb).as_bool() {
            return None;
        }
        let mut rc = RECT::default();
        if GetWindowRect(tb, &mut rc).is_ok() {
            let h = rc.bottom - rc.top;
            if h > 16 && rc.top > screen_top_px + screen_h_px / 2 && rc.top < screen_top_px + screen_h_px {
                return Some(rc.top as f64 / scale);
            }
        }
        None
    }
}

unsafe extern "system" fn dock_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam.0 as *const CREATESTRUCTW;
        if !cs.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    // Only borrow `&mut DockWndEvent` for mouse clicks so synchronous Win32 calls (ShowWindow / SetWindowPos)
    // inside DockController never alias `self.wnd_ev`.
    if !matches!(msg, WM_LBUTTONUP | WM_RBUTTONUP) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DockWndEvent;
    if !ptr.is_null() {
        let ev = &mut *ptr;
        let scale = ev.dpi_scale.max(0.5);
        match msg {
            WM_LBUTTONUP => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                ev.pending_lclick = Some((px / scale, py / scale));
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                ev.pending_rclick = Some((px / scale, py / scale));
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
