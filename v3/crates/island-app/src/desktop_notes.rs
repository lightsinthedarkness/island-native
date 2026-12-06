use island_core::desktop_notes::{filter_desktop_notes, DesktopNoteCategory, DesktopNoteItem};
use island_core::motion::{DirtyRegion, IRect, Motion, SmoothValue, WheelGlide};
use island_core::settings::AppSettings;
use island_core::theme::CustomTheme;
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::services::wallpaper::{open_desktop_item, reveal_in_explorer, scan_desktop_items};
use island_win::system::{
    get_primary_screen_info, get_window_dpi_scale, to_wide, track_popup_menu_safely,
    write_clipboard_text,
};
use island_win::widget_draw::{
    draw_desktop_notes_frame, DesktopNotesHitMap, DesktopNotesView, NOTES_COLLAPSED_H_DIP,
    NOTES_COMPACT_H_DIP, NOTES_COMPACT_W_DIP, NOTES_H_DIP, NOTES_PAGE_SIZE, NOTES_W_DIP,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, GetWindowLongPtrW, LoadCursorW, RegisterClassExW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, CREATESTRUCTW, GWLP_USERDATA, HWND_BOTTOM, IDC_ARROW, MF_SEPARATOR,
    MF_STRING, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_RBUTTONUP, WM_WINDOWPOSCHANGING, WINDOWPOS, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

#[derive(Debug, Clone)]
pub enum DesktopNotesAction {
    None,
    ToggleCleanDesktop,
    SavePosition,
    OpenedItem(String),
    PinToDock(String),
    ResetAllWidgetPositions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardSlot {
    Apps,
    Docs,
    Folders,
}

impl CardSlot {
    fn category(self) -> DesktopNoteCategory {
        match self {
            Self::Apps => DesktopNoteCategory::Apps,
            Self::Docs => DesktopNoteCategory::Files,
            Self::Folders => DesktopNoteCategory::Folders,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Apps => "PROGRAM",
            Self::Docs => "DOKUMEN",
            Self::Folders => "FOLDER & ARSIP",
        }
    }

    fn accent_hex(self) -> &'static str {
        match self {
            Self::Apps => "#7CE8B5",
            Self::Docs => "#F5A97F",
            Self::Folders => "#7AD7F0",
        }
    }

    fn size_dip(self, screen_w: i32, screen_h: i32, is_vintage: bool) -> (u32, u32, usize) {
        if is_vintage {
            match self {
                // Sized proportionally to sit side-by-side cleanly INSIDE the center pitch-black monitor
                // (`x: 25.0..48.0%, y: 23.8..45.2%`) across both 100% and 125% DPI!
                Self::Apps | Self::Docs => {
                    let w = (screen_w as f32 * 0.111).round().clamp(158.0, 218.0) as u32;
                    let h = (screen_h as f32 * 0.208).round().clamp(174.0, 228.0) as u32;
                    (w, h, 4)
                }
                // Compact dark forest-ink card tucked cleanly on the upper-left sunset Venetian blinds
                // (`x: 0.8..13.0%, y: 2.2..25.6%`) with zero overlap on Psyduck, Mew, or the sleeping cats!
                Self::Folders => {
                    let w = (screen_w as f32 * 0.120).round().clamp(178.0, 234.0) as u32;
                    let h = (screen_h as f32 * 0.228).round().clamp(188.0, 248.0) as u32;
                    (w, h, 4)
                }
            }
        } else {
            match self {
                Self::Apps | Self::Docs => (NOTES_W_DIP, NOTES_H_DIP, NOTES_PAGE_SIZE),
                Self::Folders => (NOTES_COMPACT_W_DIP, NOTES_COMPACT_H_DIP, 5),
            }
        }
    }

    fn default_pos_dip(self, screen_w: i32, screen_h: i32, is_vintage: bool) -> (i32, i32) {
        if is_vintage {
            // Hand-inked Lo-Fi Green & Sunset Desk:
            // PROGRAM & DOKUMEN live side-by-side inside the center black monitor (`x: 25.0..48.0%, y: 23.8..45.2%`);
            // FOLDER & ARSIP sits cleanly on the upper-left sunset blinds (`x: 0.8..13.0%, y: 2.2..25.6%`).
            let (card_w, _, _) = Self::Apps.size_dip(screen_w, screen_h, true);
            let mon_x = (screen_w as f32 * 0.252).round() as i32;
            let mon_y = (screen_h as f32 * 0.241).round() as i32;
            let blind_x = (screen_w as f32 * 0.008).round().max(8.0) as i32;
            let blind_y = (screen_h as f32 * 0.024).round().max(18.0) as i32;
            match self {
                Self::Apps => (mon_x, mon_y),
                Self::Docs => (mon_x + card_w as i32 + 5, mon_y),
                Self::Folders => (blind_x, blind_y),
            }
        } else {
            // Aligned directly onto the 3D wall pegboard (upper-right) & left wall above the aquarium
            let peg_x = (screen_w as f32 * 0.635).round() as i32;
            let peg_y = (screen_h as f32 * 0.092).round() as i32;
            match self {
                Self::Apps => {
                    if screen_w >= 1060 {
                        (peg_x.min(screen_w - NOTES_W_DIP as i32 * 2 - 22).max(24), peg_y)
                    } else {
                        ((screen_w - NOTES_W_DIP as i32 - 20).max(24), peg_y)
                    }
                }
                Self::Docs => {
                    if screen_w >= 1060 {
                        let apps_x = peg_x.min(screen_w - NOTES_W_DIP as i32 * 2 - 22).max(24);
                        (apps_x + NOTES_W_DIP as i32 + 8, peg_y)
                    } else {
                        ((screen_w - NOTES_W_DIP as i32 - 20).max(24), peg_y + NOTES_H_DIP as i32 + 10)
                    }
                }
                Self::Folders => {
                    let left_x = (screen_w as f32 * 0.032).round() as i32;
                    let y = ((screen_h as f32 * 0.405).round() as i32).clamp(310, 430);
                    (left_x.max(24), y)
                }
            }
        }
    }

    fn get_pos(self, s: &AppSettings, screen_w: i32, screen_h: i32) -> (i32, i32) {
        let is_vintage = s.active_theme_id.eq_ignore_ascii_case("retro-vintage");
        let (dx, dy) = self.default_pos_dip(screen_w, screen_h, is_vintage);
        match self {
            Self::Apps => (
                if s.notes_apps_x < 0 { dx } else { s.notes_apps_x },
                if s.notes_apps_y < 0 { dy } else { s.notes_apps_y },
            ),
            Self::Docs => (
                if s.notes_docs_x < 0 { dx } else { s.notes_docs_x },
                if s.notes_docs_y < 0 { dy } else { s.notes_docs_y },
            ),
            Self::Folders => (
                if s.notes_folders_x < 0 { dx } else { s.notes_folders_x },
                if s.notes_folders_y < 0 { dy } else { s.notes_folders_y },
            ),
        }
    }

    fn set_pos(self, s: &mut AppSettings, x: i32, y: i32) {
        match self {
            Self::Apps => {
                s.notes_apps_x = x;
                s.notes_apps_y = y;
            }
            Self::Docs => {
                s.notes_docs_x = x;
                s.notes_docs_y = y;
            }
            Self::Folders => {
                s.notes_folders_x = x;
                s.notes_folders_y = y;
            }
        }
    }
}

struct NotesShared {
    pending_click: Option<(f32, f32)>,
    pending_rclick: Option<(f32, f32, i32, i32)>,
    hover_pos: Option<(f32, f32)>,
    tracking_leave: bool,
    wheel_delta: i32,
    dragging: bool,
    drag_start_cursor: (i32, i32),
    drag_start_pos: (i32, i32),
    drag_origin_px: (i32, i32),
    drag_finished: Option<(i32, i32)>,
    dpi_scale: f32,
    width_dip: f32,
}

struct SingleNoteCard {
    slot: CardSlot,
    hwnd: HWND,
    shared: Box<NotesShared>,
    surface: Option<LayeredSurface>,
    view: DesktopNotesView,
    hits: DesktopNotesHitMap,
    dpi_scale: f32,
    cached_screen_w: i32,
    cached_screen_h: i32,
    anim_h: SmoothValue,
    entrance: SmoothValue,
    entrance_delay: f32,
    wheel_glide: WheelGlide,
    wheel_accum: f32,
    last_tick: Instant,
    visible_on_screen: bool,
    last_render_hash: u64,
    last_non_hover_hash: u64,
    dirty_region: DirtyRegion,
    full_dirty: bool,
    dirty: bool,
}

impl SingleNoteCard {
    fn create(slot: CardSlot, settings: &AppSettings, items: Vec<DesktopNoteItem>) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let screen_w = screen.width_dip() as i32;
        let screen_h = screen.bottom_dip() as i32;
        let is_vintage = settings.active_theme_id.eq_ignore_ascii_case("retro-vintage");
        let (w_dip, h_dip, page_size) = slot.size_dip(screen_w, screen_h, is_vintage);
        let (init_x, init_y) = slot.get_pos(settings, screen_w, screen_h);
        let init_px_x = screen.left_px + (init_x as f32 * scale).round() as i32;
        let init_px_y = screen.top_px + (init_y as f32 * scale).round() as i32;

        let mut shared = Box::new(NotesShared {
            pending_click: None,
            pending_rclick: None,
            hover_pos: None,
            tracking_leave: false,
            wheel_delta: 0,
            dragging: false,
            drag_start_cursor: (0, 0),
            drag_start_pos: (init_x, init_y),
            drag_origin_px: (init_px_x, init_px_y),
            drag_finished: None,
            dpi_scale: scale,
            width_dip: w_dip as f32,
        });

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3DeskNotesClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(notes_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut NotesShared = &mut *shared;
            let title = to_wide(&format!("IslandNative {}", slot.title()));
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                init_px_x,
                init_px_y,
                (w_dip as f32 * scale).round() as i32,
                (h_dip as f32 * scale).round() as i32,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?
        };

        let view = DesktopNotesView {
            title: slot.title().into(),
            items,
            category: slot.category(),
            page: 0,
            page_size,
            collapsed: false,
            hovered_row: None,
            clean_desktop_icons: settings.clean_desktop_icons,
            show_clean_toggle: slot == CardSlot::Folders,
            card_accent_hex: slot.accent_hex().into(),
            theme: CustomTheme::pixel_lab(),
            accent_hex: settings.accent_hex.clone(),
        };

        Some(Self {
            slot,
            hwnd,
            shared,
            surface: None,
            view,
            hits: DesktopNotesHitMap::default(),
            dpi_scale: scale,
            cached_screen_w: screen_w,
            cached_screen_h: screen_h,
            anim_h: SmoothValue::new(h_dip as f32, Motion::standard()),
            entrance: SmoothValue::new(1.0, Motion::emphasized()),
            entrance_delay: 0.0,
            wheel_glide: WheelGlide::default(),
            wheel_accum: 0.0,
            last_tick: Instant::now(),
            visible_on_screen: false,
            last_render_hash: 0,
            last_non_hover_hash: 0,
            dirty_region: DirtyRegion::EMPTY,
            full_dirty: true,
            dirty: true,
        })
    }

    fn trigger_welcome_entrance(&mut self, delay_sec: f32) {
        self.entrance = SmoothValue::new(0.0, Motion::emphasized());
        self.entrance.set_target(1.0);
        self.entrance_delay = delay_sec.max(0.0);
        self.last_tick = Instant::now();
        self.full_dirty = true;
        self.dirty = true;
    }

    fn set_items(&mut self, items: Vec<DesktopNoteItem>) {
        self.view.items = items;
        self.full_dirty = true;
        self.dirty = true;
    }

    fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        fullscreen_hidden: bool,
        theme: &CustomTheme,
    ) -> (DesktopNotesAction, bool) {
        if !settings.desktop_notes_enabled || fullscreen_hidden {
            if self.visible_on_screen {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.visible_on_screen = false;
            }
            return (DesktopNotesAction::None, false);
        }

        let mut action = DesktopNotesAction::None;
        let mut want_refresh = false;

        if let Some((fx, fy)) = self.shared.drag_finished.take() {
            self.slot.set_pos(settings, fx.clamp(8, 2800), fy.clamp(12, 1600));
            action = DesktopNotesAction::SavePosition;
            self.dirty = true;
        }

        // Row hover detection (zero-alloc)
        let next_hover = self.shared.hover_pos.and_then(|(hx, hy)| {
            self.hits
                .rows
                .iter()
                .enumerate()
                .find(|(_, (r, _))| r.contains(hx, hy))
                .map(|(idx, _)| idx)
        });
        if next_hover != self.view.hovered_row {
            let mut hover_dirty = false;
            for idx_opt in [self.view.hovered_row, next_hover] {
                if let Some(idx) = idx_opt {
                    if let Some((r, _)) = self.hits.rows.get(idx) {
                        self.dirty_region.add(IRect::new(
                            r.left.floor() as i32 - 3,
                            r.top.floor() as i32 - 3,
                            r.right.ceil() as i32 + 3,
                            r.bottom.ceil() as i32 + 3,
                        ));
                        hover_dirty = true;
                    }
                }
            }
            if !hover_dirty {
                self.full_dirty = true;
            }
            self.view.hovered_row = next_hover;
            self.dirty = true;
        }

        // Frame-rate-independent dt for CPUI-style Cubic-Bezier collapse, welcome cascade & WheelGlide inertia
        let dt_sec = self.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = Instant::now();
        if self.entrance_delay > 0.0 {
            self.entrance_delay = (self.entrance_delay - dt_sec).max(0.0);
            self.dirty = true;
        } else if self.entrance.tick(dt_sec) {
            self.dirty = true;
        }
        let global_alpha = if self.entrance_delay > 0.0 {
            1u8
        } else {
            (self.entrance.value().clamp(0.0, 1.0) * 255.0).round().max(1.0) as u8
        };

        let is_vintage = theme.id.eq_ignore_ascii_case("retro-vintage");
        let (card_w_dip, full_h_dip, page_size) =
            self.slot.size_dip(self.cached_screen_w, self.cached_screen_h, is_vintage);
        self.shared.width_dip = card_w_dip as f32;
        if self.view.page_size != page_size {
            self.view.page_size = page_size;
            self.view.page = 0;
            self.full_dirty = true;
            self.dirty = true;
        }
        let target_h = if self.view.collapsed {
            NOTES_COLLAPSED_H_DIP as f32
        } else {
            full_h_dip as f32
        };
        self.anim_h.set_target(target_h);
        if self.anim_h.tick(dt_sec) {
            self.dirty = true;
        }

        // Smooth CPUI-style mouse-wheel notch glide pagination
        let wheel = self.shared.wheel_delta;
        if wheel != 0 {
            self.shared.wheel_delta = 0;
            // Each standard notch (120) glides smoothly by 1.0 page unit over 125ms
            let dir = if wheel < 0 { 1.0 } else { -1.0 };
            self.wheel_glide.notch(dir);
        }
        if self.wheel_glide.is_active() {
            self.wheel_accum += self.wheel_glide.tick(dt_sec);
            let filtered_len = filter_desktop_notes(&self.view.items, self.view.category).len();
            let ps = self.view.page_size.max(3);
            let total_pages = (filtered_len.max(1) + ps - 1) / ps;
            while self.wheel_accum >= 0.55 {
                self.wheel_accum -= 1.0;
                if self.view.page + 1 < total_pages {
                    self.view.page += 1;
                    self.dirty = true;
                } else {
                    self.wheel_glide.stop();
                    self.wheel_accum = 0.0;
                    break;
                }
            }
            while self.wheel_accum <= -0.55 {
                self.wheel_accum += 1.0;
                if self.view.page > 0 {
                    self.view.page -= 1;
                    self.dirty = true;
                } else {
                    self.wheel_glide.stop();
                    self.wheel_accum = 0.0;
                    break;
                }
            }
        }

        // Left-click actions
        if let Some((x, y)) = self.shared.pending_click.take() {
            if !self.hits.collapse_btn.is_empty() && self.hits.collapse_btn.contains(x, y) {
                self.view.collapsed = !self.view.collapsed;
                self.dirty = true;
            } else if !self.hits.refresh_btn.is_empty() && self.hits.refresh_btn.contains(x, y) {
                want_refresh = true;
            } else if !self.hits.clean_desk_btn.is_empty() && self.hits.clean_desk_btn.contains(x, y) {
                action = DesktopNotesAction::ToggleCleanDesktop;
            } else if !self.hits.prev_page_btn.is_empty() && self.hits.prev_page_btn.contains(x, y) {
                if self.view.page > 0 {
                    self.view.page -= 1;
                    self.dirty = true;
                }
            } else if !self.hits.next_page_btn.is_empty() && self.hits.next_page_btn.contains(x, y) {
                let filtered_len = filter_desktop_notes(&self.view.items, self.view.category).len();
                let ps = self.view.page_size.max(3);
                let total_pages = (filtered_len.max(1) + ps - 1) / ps;
                if self.view.page + 1 < total_pages {
                    self.view.page += 1;
                    self.dirty = true;
                }
            } else {
                for (r, path) in &self.hits.rows {
                    if r.contains(x, y) {
                        let _ = open_desktop_item(path);
                        let name = std::path::Path::new(path)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Item")
                            .to_string();
                        action = DesktopNotesAction::OpenedItem(name);
                        break;
                    }
                }
            }
        }

        // Right-click native context menu
        if let Some((x, y, sx, sy)) = self.shared.pending_rclick.take() {
            let hit_path = self
                .hits
                .rows
                .iter()
                .find(|(r, _)| r.contains(x, y))
                .map(|(_, p)| p.clone());
            match show_note_context_menu(self.hwnd, sx, sy, hit_path.as_deref()) {
                1 => {
                    if let Some(p) = hit_path {
                        let _ = open_desktop_item(&p);
                    }
                }
                2 => {
                    if let Some(p) = hit_path {
                        reveal_in_explorer(&p);
                    }
                }
                3 => {
                    if let Some(p) = hit_path {
                        let _ = write_clipboard_text(&p);
                    }
                }
                4 => {
                    if let Some(p) = hit_path {
                        action = DesktopNotesAction::PinToDock(p);
                    }
                }
                5 => {
                    want_refresh = true;
                }
                6 => {
                    action = DesktopNotesAction::ResetAllWidgetPositions;
                }
                _ => {}
            }
        }

        // Zero-alloc u64 state fingerprint
        let (px, py) = self.slot.get_pos(settings, self.cached_screen_w, self.cached_screen_h);
        let h_int = self.anim_h.value().round() as u32;
        let mut non_hover_hasher = DefaultHasher::new();
        self.view.items.len().hash(&mut non_hover_hasher);
        self.view.page.hash(&mut non_hover_hasher);
        self.view.collapsed.hash(&mut non_hover_hasher);
        h_int.hash(&mut non_hover_hasher);
        settings.clean_desktop_icons.hash(&mut non_hover_hasher);
        theme.id.hash(&mut non_hover_hasher);
        settings.accent_hex.hash(&mut non_hover_hasher);
        px.hash(&mut non_hover_hasher);
        py.hash(&mut non_hover_hasher);
        global_alpha.hash(&mut non_hover_hasher);
        let non_hover_sig = non_hover_hasher.finish();
        if non_hover_sig != self.last_non_hover_hash {
            self.last_non_hover_hash = non_hover_sig;
            self.full_dirty = true;
        }

        let mut hasher = non_hover_hasher;
        self.view.hovered_row.hash(&mut hasher);
        let sig = hasher.finish();

        if sig != self.last_render_hash || self.dirty || !self.visible_on_screen {
            self.last_render_hash = sig;
            self.view.clean_desktop_icons = settings.clean_desktop_icons;
            self.view.theme = theme.clone();
            self.view.accent_hex = settings.accent_hex.clone();
            self.view.card_accent_hex = if theme.id.eq_ignore_ascii_case("retro-vintage") {
                match self.slot {
                    CardSlot::Apps => "#8FD6A4".into(),
                    CardSlot::Docs => "#E8834B".into(),
                    CardSlot::Folders => "#B8CE84".into(),
                }
            } else {
                self.slot.accent_hex().into()
            };
            self.render_now(d2d, px, py, h_int.max(NOTES_COLLAPSED_H_DIP), global_alpha);
        }

        (action, want_refresh)
    }

    fn render_now(&mut self, d2d: &D2dContext, raw_x: i32, raw_y: i32, h_dip: u32, global_alpha: u8) {
        let screen = get_primary_screen_info();
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { screen.dpi_scale };
        self.cached_screen_w = (screen.width_px as f32 / self.dpi_scale.max(0.5)).round() as i32;
        self.cached_screen_h = (screen.height_px as f32 / self.dpi_scale.max(0.5)).round() as i32;
        self.shared.dpi_scale = self.dpi_scale;

        let is_vintage = self.view.theme.id.eq_ignore_ascii_case("retro-vintage");
        let (w_dip, _, _) = self.slot.size_dip(self.cached_screen_w, self.cached_screen_h, is_vintage);
        let max_x = (self.cached_screen_w - w_dip as i32 - 8).max(8);
        let max_y = (self.cached_screen_h - h_dip as i32 - 8).max(12);
        let wx_dip = raw_x.clamp(8, max_x);
        let wy_dip = raw_y.clamp(12, max_y);
        let win_x_px = screen.left_px + (wx_dip as f32 * self.dpi_scale).round() as i32;
        let win_y_px = screen.top_px + (wy_dip as f32 * self.dpi_scale).round() as i32;
        self.shared.drag_start_pos = (wx_dip, wy_dip);
        self.shared.drag_origin_px = (win_x_px, win_y_px);

        if self.surface.is_none() {
            self.surface = LayeredSurface::new(d2d, w_dip, h_dip, self.dpi_scale).ok();
        }
        let Some(surface) = &mut self.surface else {
            return;
        };
        let _ = surface.ensure_size(w_dip, h_dip, self.dpi_scale);

        let view = &self.view;
        let dirty_arg = if self.full_dirty || !self.visible_on_screen || self.dirty_region.is_empty() {
            None
        } else {
            Some(&self.dirty_region)
        };
        let mut new_hits = DesktopNotesHitMap::default();
        let _ = surface.render_dirty_and_present(
            self.hwnd,
            win_x_px,
            win_y_px,
            global_alpha,
            dirty_arg,
            d2d,
            |rt, ctx| {
                new_hits = draw_desktop_notes_frame(
                    rt,
                    ctx,
                    w_dip as f32,
                    h_dip as f32,
                    view,
                );
            },
        );
        self.hits = new_hits;
        self.dirty_region.clear();
        self.full_dirty = false;

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            if !self.visible_on_screen {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible_on_screen = true;
            }
        }
        self.dirty = false;
    }
}

impl Drop for SingleNoteCard {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn show_note_context_menu(hwnd: HWND, sx: i32, sy: i32, item_path: Option<&str>) -> u32 {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return 0;
        };
        if item_path.is_some() {
            let _ = AppendMenuW(hmenu, MF_STRING, 1, PCWSTR(to_wide("Buka").as_ptr()));
            let _ = AppendMenuW(
                hmenu,
                MF_STRING,
                2,
                PCWSTR(to_wide("Buka Lokasi File (Explorer)").as_ptr()),
            );
            let _ = AppendMenuW(hmenu, MF_STRING, 3, PCWSTR(to_wide("Salin Path").as_ptr()));
            let _ = AppendMenuW(hmenu, MF_STRING, 4, PCWSTR(to_wide("Pin ke Dock").as_ptr()));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            5,
            PCWSTR(to_wide("Segarkan Daftar Desktop").as_ptr()),
        );
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            6,
            PCWSTR(to_wide("Reset Posisi Semua Widget").as_ptr()),
        );
        let cmd = track_popup_menu_safely(hwnd, hmenu, TPM_RETURNCMD | TPM_RIGHTBUTTON, sx, sy) as u32;
        let _ = DestroyMenu(hmenu);
        cmd
    }
}

/// Manages 3 separated, independently draggable wallpaper-layer desktop cards:
/// **PROGRAM** (Apps), **DOKUMEN** (Files), and **FOLDER & ARSIP** (Folders/Archives).
pub struct DesktopNotesHost {
    cards: Vec<SingleNoteCard>,
    last_scan: Instant,
}

impl DesktopNotesHost {
    pub fn create(settings: &AppSettings) -> Option<Self> {
        let items = scan_desktop_items();
        let mut cards = Vec::with_capacity(3);
        for slot in [CardSlot::Apps, CardSlot::Docs, CardSlot::Folders] {
            if let Some(c) = SingleNoteCard::create(slot, settings, items.clone()) {
                cards.push(c);
            }
        }
        if cards.is_empty() {
            return None;
        }
        Some(Self {
            cards,
            last_scan: Instant::now(),
        })
    }

    pub fn mark_dirty(&mut self) {
        for c in &mut self.cards {
            c.dirty = true;
        }
    }

    /// Staggered 55ms Login / Unlock welcome cascade across PROGRAM -> DOKUMEN -> FOLDER & ARSIP.
    pub fn trigger_welcome_entrance(&mut self) {
        for (i, c) in self.cards.iter_mut().enumerate() {
            c.trigger_welcome_entrance(0.055 * (i as f32 + 1.0));
        }
    }

    pub fn refresh_items(&mut self) {
        let items = scan_desktop_items();
        for c in &mut self.cards {
            c.set_items(items.clone());
        }
        self.last_scan = Instant::now();
    }

    pub fn tick(
        &mut self,
        d2d: &D2dContext,
        settings: &mut AppSettings,
        fullscreen_hidden: bool,
        theme: &CustomTheme,
    ) -> DesktopNotesAction {
        if settings.desktop_notes_enabled && !fullscreen_hidden && self.last_scan.elapsed().as_secs() >= 30 {
            self.refresh_items();
        }
        let mut out_action = DesktopNotesAction::None;
        let mut want_refresh = false;
        for c in &mut self.cards {
            let (act, ref_req) = c.tick(d2d, settings, fullscreen_hidden, theme);
            if ref_req {
                want_refresh = true;
            }
            if !matches!(act, DesktopNotesAction::None) {
                out_action = act;
            }
        }
        if want_refresh {
            self.refresh_items();
        }
        out_action
    }
}

unsafe extern "system" fn notes_wnd_proc(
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
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NotesShared;
    if !ptr.is_null() {
        let st = &mut *ptr;
        match msg {
            WM_WINDOWPOSCHANGING => {
                let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                wp.hwndInsertAfter = HWND_BOTTOM;
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as u16) as i16;
                st.wheel_delta += delta as i32;
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                if y <= 44.0 && x < (st.width_dip - 68.0) {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    st.dragging = true;
                    st.drag_start_cursor = (pt.x, pt.y);
                    let _ = SetCapture(hwnd);
                } else {
                    st.pending_click = Some((x, y));
                }
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                st.pending_rclick = Some((x, y, pt.x, pt.y));
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                if st.dragging && (wparam.0 & 0x0001) != 0 {
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx_px = pt.x - st.drag_start_cursor.0;
                    let dy_px = pt.y - st.drag_start_cursor.1;
                    // Smooth 60 FPS native window drag immediately on mouse move
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_BOTTOM,
                        st.drag_origin_px.0 + dx_px,
                        st.drag_origin_px.1 + dy_px,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    return LRESULT(0);
                }
                let x = ((lparam.0 & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16) as f32 / st.dpi_scale.max(0.5);
                st.hover_pos = Some((x, y));
                if !st.tracking_leave {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                    st.tracking_leave = true;
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE_MSG => {
                st.tracking_leave = false;
                st.hover_pos = None;
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                if st.dragging {
                    st.dragging = false;
                    let _ = ReleaseCapture();
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx = ((pt.x - st.drag_start_cursor.0) as f32 / st.dpi_scale.max(0.5)).round() as i32;
                    let dy = ((pt.y - st.drag_start_cursor.1) as f32 / st.dpi_scale.max(0.5)).round() as i32;
                    if dx.abs() > 2 || dy.abs() > 2 {
                        st.drag_finished = Some((st.drag_start_pos.0 + dx, st.drag_start_pos.1 + dy));
                    }
                    return LRESULT(0);
                }
            }
            WM_CAPTURECHANGED => {
                if st.dragging {
                    st.dragging = false;
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let dx = ((pt.x - st.drag_start_cursor.0) as f32 / st.dpi_scale.max(0.5)).round() as i32;
                    let dy = ((pt.y - st.drag_start_cursor.1) as f32 / st.dpi_scale.max(0.5)).round() as i32;
                    if dx.abs() > 2 || dy.abs() > 2 {
                        st.drag_finished = Some((st.drag_start_pos.0 + dx, st.drag_start_pos.1 + dy));
                    }
                }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
