use crate::services::launcher::enumerate_visible_windows;
use crate::system::get_primary_screen_info;
use island_core::geometry::RectF;
use island_core::settings::AppSettings;
use island_core::tiling::{compute_tile_rects, should_auto_float};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::Path;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongW, GetWindowPlacement, GetWindowRect, IsIconic, IsWindow,
    IsZoomed, SetForegroundWindow, SetWindowPlacement, SetWindowPos, ShowWindow, GWL_STYLE,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED,
    SW_SHOWNOACTIVATE, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED, WS_THICKFRAME,
};

/// Native Win32 Tiling Window Manager (BSP / Tall / Grid / Monocle) with DWM border compensation
/// and exact `WINDOWPLACEMENT` restoration (including minimized & maximized windows) when disabled.
pub struct TilingManager {
    /// Ordered list of currently managed tiled HWNDs (preserves user swap order!).
    order: Vec<isize>,
    /// HWNDs explicitly toggled to floating by the user.
    user_floated: HashSet<isize>,
    /// Newly opened HWNDs auto-floated when `tiling_auto_tile_new_windows == false` so new apps keep full/original size.
    auto_floated_new: HashSet<isize>,
    /// Whether the current tiling session has completed its initial capture of open windows.
    session_active: bool,
    /// Original pre-tiling `WINDOWPLACEMENT` per HWND so disabling tiling restores exact bounds cleanly.
    saved_placements: HashMap<isize, WINDOWPLACEMENT>,
    last_signature: String,
}

impl Default for TilingManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TilingManager {
    pub fn new() -> Self {
        Self {
            order: Vec::new(),
            user_floated: HashSet::new(),
            auto_floated_new: HashSet::new(),
            session_active: false,
            saved_placements: HashMap::new(),
            last_signature: String::new(),
        }
    }

    /// Restore all windows previously resized by tiling back to their original pre-tiling placements
    /// without stealing focus or losing minimized windows' saved normal rects.
    pub fn restore_all(&mut self) {
        for (raw_hwnd, orig_wp) in self.saved_placements.drain() {
            let hwnd = HWND(raw_hwnd as *mut c_void);
            unsafe {
                if !IsWindow(hwnd).as_bool() {
                    continue;
                }
                let was_maximized = orig_wp.showCmd == SW_SHOWMAXIMIZED.0 as u32;
                if IsIconic(hwnd).as_bool() {
                    // Keep minimized windows minimized, while restoring their normal/maximized un-minimize rect!
                    let mut cur_wp = WINDOWPLACEMENT {
                        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                        ..Default::default()
                    };
                    if GetWindowPlacement(hwnd, &mut cur_wp).is_ok() {
                        cur_wp.rcNormalPosition = orig_wp.rcNormalPosition;
                        cur_wp.showCmd = SW_SHOWMINIMIZED.0 as u32;
                        if was_maximized {
                            cur_wp.flags |= WPF_RESTORETOMAXIMIZED;
                        } else {
                            cur_wp.flags &= !WPF_RESTORETOMAXIMIZED;
                        }
                        let _ = SetWindowPlacement(hwnd, &cur_wp);
                    }
                } else {
                    let mut wp = orig_wp;
                    wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
                    wp.showCmd = if was_maximized {
                        SW_SHOWMAXIMIZED.0 as u32
                    } else {
                        SW_SHOWNOACTIVATE.0 as u32
                    };
                    let _ = SetWindowPlacement(hwnd, &wp);
                }
            }
        }
        self.order.clear();
        self.auto_floated_new.clear();
        self.session_active = false;
        self.last_signature.clear();
    }

    pub fn managed_count(&self) -> usize {
        self.order.len()
    }

    pub fn invalidate(&mut self) {
        self.last_signature.clear();
    }

    /// Toggle floating state of the current foreground window. Returns `true` if now floating.
    pub fn toggle_float_foreground(&mut self) -> bool {
        let fg = unsafe { GetForegroundWindow().0 as isize };
        if fg == 0 {
            return false;
        }
        let now_floating = if self.user_floated.contains(&fg) || self.auto_floated_new.contains(&fg) {
            self.user_floated.remove(&fg);
            self.auto_floated_new.remove(&fg);
            false
        } else {
            self.user_floated.insert(fg);
            self.order.retain(|&h| h != fg);
            true
        };
        self.invalidate();
        now_floating
    }

    /// Swap the focused tiled window with its neighbor (`delta = -1` left/up, `+1` right/down).
    pub fn swap_focused(&mut self, delta: isize) -> bool {
        if self.order.len() < 2 {
            return false;
        }
        let fg = unsafe { GetForegroundWindow().0 as isize };
        let Some(pos) = self.order.iter().position(|&h| h == fg) else {
            return false;
        };
        let n = self.order.len() as isize;
        let next = (pos as isize + delta).rem_euclid(n) as usize;
        if next != pos {
            self.order.swap(pos, next);
            self.invalidate();
            true
        } else {
            false
        }
    }

    /// Focus next/previous tiled window in order.
    pub fn focus_cycle(&self, delta: isize) {
        if self.order.is_empty() {
            return;
        }
        let fg = unsafe { GetForegroundWindow().0 as isize };
        let n = self.order.len() as isize;
        let cur = self.order.iter().position(|&h| h == fg).unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(n) as usize;
        let target = HWND(self.order[next] as *mut c_void);
        unsafe {
            let _ = SetForegroundWindow(target);
        }
    }

    fn reconcile_order(&mut self, eligible: Vec<isize>, auto_tile_new: bool) {
        if auto_tile_new {
            self.auto_floated_new.clear();
        }
        let eligible_set: HashSet<isize> = eligible.iter().copied().collect();
        self.order.retain(|h| eligible_set.contains(h));

        if !self.session_active {
            self.session_active = true;
            for h in eligible {
                if !self.order.contains(&h) && !self.auto_floated_new.contains(&h) {
                    self.order.push(h);
                }
            }
        } else {
            for h in eligible {
                if self.order.contains(&h) || self.auto_floated_new.contains(&h) {
                    continue;
                }
                if auto_tile_new {
                    self.order.push(h);
                } else {
                    // Never shrink/tile newly launched apps — keep them at their original/full size!
                    self.auto_floated_new.insert(h);
                }
            }
        }
    }

    /// Reconcile open windows and apply tiling layout if enabled and window list/layout changed (or forced).
    pub fn tick_and_apply(&mut self, settings: &AppSettings, force: bool) -> bool {
        if !settings.tiling_enabled {
            if !self.saved_placements.is_empty() || self.session_active {
                self.restore_all();
            }
            return false;
        }
        if settings.tiling_auto_tile_new_windows {
            self.auto_floated_new.clear();
        }
        // Prune dead HWNDs from float sets before collecting eligible windows
        self.user_floated
            .retain(|&h| unsafe { IsWindow(HWND(h as *mut c_void)).as_bool() });
        self.auto_floated_new
            .retain(|&h| unsafe { IsWindow(HWND(h as *mut c_void)).as_bool() });

        let eligible = self.collect_eligible_windows(settings);
        self.reconcile_order(eligible, settings.tiling_auto_tile_new_windows);

        let sig = format!(
            "{:?}|{:?}|{}|{}|{:.2}|{:?}|{}",
            settings.tiling_layout,
            self.order,
            settings.tiling_outer_gap,
            settings.tiling_inner_gap,
            settings.tiling_master_ratio,
            settings.replace_taskbar,
            settings.tiling_auto_tile_new_windows
        );
        if !force && sig == self.last_signature {
            return false;
        }
        self.last_signature = sig;

        if self.order.is_empty() {
            return false;
        }

        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        // Reserve thin top breathing room for Notch & bottom room if taskbar visible
        let top_reserve = if settings.notch_visible && !settings.notch_auto_hide {
            (46.0 * scale).round()
        } else {
            (6.0 * scale).round()
        };
        let bottom_px = if settings.replace_taskbar {
            (screen.top_px + screen.height_px) as f32
        } else {
            screen.work_bottom_px as f32
        };
        let work_area = RectF::new(
            screen.left_px as f32,
            screen.top_px as f32 + top_reserve,
            (screen.left_px + screen.width_px) as f32,
            bottom_px,
        );

        let rects = compute_tile_rects(
            settings.tiling_layout,
            work_area,
            self.order.len(),
            settings.tiling_outer_gap as f32 * scale,
            settings.tiling_inner_gap as f32 * scale,
            settings.tiling_master_ratio as f32,
        );

        for (&raw_hwnd, target) in self.order.iter().zip(rects.iter()) {
            let hwnd = HWND(raw_hwnd as *mut c_void);
            if !self.saved_placements.contains_key(&raw_hwnd) {
                let mut wp = WINDOWPLACEMENT {
                    length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                if unsafe { GetWindowPlacement(hwnd, &mut wp).is_ok() } {
                    self.saved_placements.insert(raw_hwnd, wp);
                }
            }
            apply_window_rect_dwm_compensated(hwnd, *target);
        }
        // Drop saved_placements for windows that have been closed
        self.saved_placements
            .retain(|&h, _| unsafe { IsWindow(HWND(h as *mut c_void)).as_bool() });
        true
    }

    fn collect_eligible_windows(&self, settings: &AppSettings) -> Vec<isize> {
        let screen = get_primary_screen_info();
        let mut out = Vec::new();
        for (raw_hwnd, _title, exe) in enumerate_visible_windows() {
            if self.user_floated.contains(&raw_hwnd) || self.auto_floated_new.contains(&raw_hwnd) {
                continue;
            }
            let stem = Path::new(&exe)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if should_auto_float(stem, &settings.tiling_float_exes) {
                continue;
            }
            let hwnd = HWND(raw_hwnd as *mut c_void);
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    continue;
                }
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                // Only tile resizable windows (skip fixed dialogs/popups)
                if (style & WS_THICKFRAME.0) == 0 {
                    continue;
                }
                // Only tile windows whose center is on the primary monitor
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_ok() {
                    let cx = (rc.left + rc.right) / 2;
                    let cy = (rc.top + rc.bottom) / 2;
                    if cx < screen.left_px
                        || cx > screen.left_px + screen.width_px
                        || cy < screen.top_px
                        || cy > screen.top_px + screen.height_px
                    {
                        continue;
                    }
                }
            }
            out.push(raw_hwnd);
        }
        out
    }
}

/// Position `hwnd` so its *visible* DWM frame matches `target` exactly (compensating for Windows 11's 7px invisible resize shadow).
fn apply_window_rect_dwm_compensated(hwnd: HWND, target: RectF) {
    unsafe {
        if IsZoomed(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let mut win_rc = RECT::default();
        let mut ext_rc = RECT::default();
        let (pad_l, pad_t, pad_r, pad_b) = if GetWindowRect(hwnd, &mut win_rc).is_ok()
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut ext_rc as *mut RECT as *mut c_void,
                std::mem::size_of::<RECT>() as u32,
            )
            .is_ok()
        {
            (
                (ext_rc.left - win_rc.left).clamp(0, 16),
                (ext_rc.top - win_rc.top).clamp(0, 16),
                (win_rc.right - ext_rc.right).clamp(0, 16),
                (win_rc.bottom - ext_rc.bottom).clamp(0, 16),
            )
        } else {
            (0, 0, 0, 0)
        };

        let x = target.left.round() as i32 - pad_l;
        let y = target.top.round() as i32 - pad_t;
        let w = (target.width().round() as i32 + pad_l + pad_r).max(160);
        let h = (target.height().round() as i32 + pad_t + pad_b).max(120);

        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newly_running_windows_stay_unshrunk_when_auto_tile_new_is_disabled() {
        let mut tm = TilingManager::new();
        // Initial tiling session captures already-open windows [100, 200]
        tm.reconcile_order(vec![100, 200], false);
        assert_eq!(tm.order, vec![100, 200]);
        assert!(tm.auto_floated_new.is_empty());

        // Newly running app 300 appears -> auto-floated (NOT shrunk/tiled into order!)
        tm.reconcile_order(vec![100, 200, 300], false);
        assert_eq!(tm.order, vec![100, 200]);
        assert!(tm.auto_floated_new.contains(&300));

        // If user turns auto_tile_new ON, 300 joins tiling cleanly
        tm.reconcile_order(vec![100, 200, 300], true);
        assert_eq!(tm.order, vec![100, 200, 300]);
        assert!(tm.auto_floated_new.is_empty());
    }
}
