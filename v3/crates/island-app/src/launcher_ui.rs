use island_core::file_index::{is_file_search_syntax, FrecencyStore};
use island_core::i18n::AppLanguage;
use island_core::launcher_index::{
    search_launcher_v5, IndexedApp, IndexedRemote, IndexedWindow, LauncherCategory, LauncherEntry,
    RemoteKind,
};
use island_core::theme::CustomTheme;
use island_core::tiling::TileLayout;
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::launcher_draw::{
    draw_launcher_frame, LauncherHitMap, LauncherViewState, LAUNCHER_H_DIP, LAUNCHER_W_DIP,
};
use island_win::services::file_index_svc::{
    build_file_quick_preview, FileIndexHandle, FileQuickPreview,
};
use island_win::system::{
    get_primary_screen_info, get_window_dpi_scale, now_unix_ms, read_clipboard_text, to_wide,
    write_clipboard_text,
};
use std::sync::mpsc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, CREATESTRUCTW,
    GWLP_USERDATA, IDC_ARROW, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_NCCREATE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

#[derive(Debug, Clone)]
pub enum LauncherAction {
    OpenFile { path: String, is_dir: bool },
    RevealFile { path: String, is_dir: bool },
    ShareFileQr(String),
    FocusWindow(isize),
    LaunchRemote { kind: RemoteKind, target: String },
    LaunchPath(String),
    CopyText(String),
    RunShell(String),
    WebSearch(String),
    Power(String),
    TilingToggle,
    TilingCycle,
    TilingSet(TileLayout),
    ToggleWidgets,
    SyncWallpaperAccent,
    OpenSettings,
    PinTopWindow,
    ToggleKeepAwake,
    PickColorHex,
    CleanTemp,
    StartScreenOcr,
    StripClipboardPlainText,
    SaveObsidianNote(String),
}

struct LauncherShared {
    pending_click: Option<(f32, f32)>,
    pending_keys: Vec<u16>,
    pending_chars: Vec<char>,
    lost_focus: bool,
    dpi_scale: f32,
}

/// Lazy-allocated **Atelier Lens** centered modal window (`0 KB RAM` when closed!).
pub struct LauncherWindowHost {
    hwnd: HWND,
    shared: Box<LauncherShared>,
    surface: LayeredSurface,
    apps: Vec<IndexedApp>,
    remotes: Vec<IndexedRemote>,
    windows: Vec<IndexedWindow>,
    file_index: FileIndexHandle,
    frecency: FrecencyStore,
    last_indexed_count: usize,
    last_build_gen: u64,
    preview_gen: u64,
    preview_requested_path: String,
    pending_preview: Option<(u64, mpsc::Receiver<FileQuickPreview>)>,
    view: LauncherViewState,
    hits: LauncherHitMap,
    win_x_px: i32,
    win_y_px: i32,
    dpi_scale: f32,
    last_caret_flip: i64,
}

impl LauncherWindowHost {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        d2d: &D2dContext,
        apps: Vec<IndexedApp>,
        remotes: Vec<IndexedRemote>,
        windows: Vec<IndexedWindow>,
        file_index: FileIndexHandle,
        frecency: FrecencyStore,
        initial_filter: usize,
        tiling_enabled: bool,
        tiling_layout: TileLayout,
        theme: CustomTheme,
        accent_hex: String,
        language: AppLanguage,
    ) -> Option<Self> {
        let screen = get_primary_screen_info();
        let scale = screen.dpi_scale.max(0.5);
        let surface = LayeredSurface::new(d2d, LAUNCHER_W_DIP, LAUNCHER_H_DIP, scale).ok()?;
        let mut shared = Box::new(LauncherShared {
            pending_click: None,
            pending_keys: Vec::new(),
            pending_chars: Vec::new(),
            lost_focus: false,
            dpi_scale: scale,
        });

        let w_px = (LAUNCHER_W_DIP as f32 * scale).round() as i32;
        let h_px = (LAUNCHER_H_DIP as f32 * scale).round() as i32;
        let win_x_px = screen.left_px + (screen.width_px - w_px) / 2;
        let win_y_px = screen.top_px + ((screen.height_px - h_px) as f32 * 0.36).round() as i32;

        let hwnd = unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let cls = to_wide("IslandNativeV3LauncherClass");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(launcher_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassExW(&wc);

            let ptr: *mut LauncherShared = &mut *shared;
            let title = to_wide("Atelier Lens — IslandNative");
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                win_x_px,
                win_y_px,
                w_px,
                h_px,
                None,
                None,
                hinst,
                Some(ptr as *const _),
            )
            .ok()?
        };

        let now = now_unix_ms();
        let filter_idx = initial_filter.min(5);
        let view = LauncherViewState {
            filter_idx,
            now_ms: now,
            tiling_enabled,
            tiling_layout,
            theme,
            accent_hex,
            language,
            ..Default::default()
        };
        let last_indexed_count = file_index.indexed_count();
        let last_build_gen = file_index.build_gen();

        let mut host = Self {
            hwnd,
            shared,
            surface,
            apps,
            remotes,
            windows,
            file_index,
            frecency,
            last_indexed_count,
            last_build_gen,
            preview_gen: 0,
            preview_requested_path: String::new(),
            pending_preview: None,
            view,
            hits: LauncherHitMap::default(),
            win_x_px,
            win_y_px,
            dpi_scale: scale,
            last_caret_flip: now,
        };
        host.view.input.focus(now);
        host.refresh_results();
        host.repaint(d2d);
        unsafe {
            let _ = ShowWindow(host.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(host.hwnd);
        }
        Some(host)
    }

    /// Poll input & clicks. Returns `(Option<LauncherAction>, should_close)`.
    pub fn poll(&mut self, d2d: &D2dContext) -> (Option<LauncherAction>, bool) {
        if self.shared.lost_focus {
            return (None, true);
        }
        let now = now_unix_ms();
        let mut dirty = false;
        let mut action: Option<LauncherAction> = None;
        let mut close = false;

        if now - self.last_caret_flip >= 480 {
            self.last_caret_flip = now;
            dirty = true;
        }
        // Poll async background file quick preview without stalling UI thread
        if let Some((gen, rx)) = self.pending_preview.as_ref() {
            match rx.try_recv() {
                Ok(prev) => {
                    if *gen == self.preview_gen {
                        self.view.file_preview = Some(prev);
                        dirty = true;
                    }
                    self.pending_preview = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending_preview = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // Auto-refresh results once a background whole-drive index finishes while Lens is open
        let cur_indexed = self.file_index.indexed_count();
        let cur_gen = self.file_index.build_gen();
        if cur_indexed != self.last_indexed_count || cur_gen != self.last_build_gen {
            self.last_indexed_count = cur_indexed;
            self.last_build_gen = cur_gen;
            self.refresh_results();
            dirty = true;
        }

        if let Some((x, y)) = self.shared.pending_click.take() {
            if !self.hits.panel_rect.contains(x, y) {
                return (None, true);
            }
            let mut handled = false;
            if !self.hits.refresh_index_btn.is_empty() && self.hits.refresh_index_btn.contains(x, y)
            {
                self.file_index.trigger_rebuild();
                self.view.file_status_badge = self
                    .view
                    .language
                    .tr("Mengindeks drive…", "Indexing drives…")
                    .into();
                dirty = true;
                handled = true;
            }
            if !handled {
                for &(tab, r) in &self.hits.filter_tabs {
                    if r.contains(x, y) {
                        self.view.filter_idx = tab;
                        self.refresh_results();
                        dirty = true;
                        handled = true;
                        break;
                    }
                }
            }
            if !handled {
                for (act_key, r) in &self.hits.quick_chips {
                    if r.contains(x, y) {
                        if act_key == "tab:files" {
                            self.view.filter_idx = 1;
                            self.refresh_results();
                            dirty = true;
                        } else if act_key == "tab:remote" {
                            self.view.filter_idx = 3;
                            self.refresh_results();
                            dirty = true;
                        } else if act_key == "tab:windows" {
                            self.view.filter_idx = 2;
                            self.refresh_results();
                            dirty = true;
                        } else if act_key == "file:open" {
                            action = self.selected_file_action(FileChipOp::Open);
                            close = action.is_some();
                        } else if act_key == "file:reveal" {
                            action = self.selected_file_action(FileChipOp::Reveal);
                            close = action.is_some();
                        } else if act_key == "file:qr" {
                            action = self.selected_file_action(FileChipOp::Qr);
                            close = action.is_some();
                        } else if act_key == "file:in_dir" {
                            if let Some(entry) = self.view.results.get(self.view.selected) {
                                let scope = entry.title.trim();
                                let q_str = if scope.contains(' ') {
                                    format!("in:\"{}\" ", scope)
                                } else if !scope.is_empty() {
                                    format!("in:{} ", scope)
                                } else {
                                    String::new()
                                };
                                if !q_str.is_empty() {
                                    self.view.input.set_text(&q_str, now);
                                    self.view.filter_idx = 1;
                                    self.refresh_results();
                                    dirty = true;
                                }
                            }
                        } else if act_key == "file:copy_path" {
                            action = self.selected_file_action(FileChipOp::CopyPath);
                            close = action.is_some();
                        } else {
                            action = map_builtin_payload(act_key);
                            close = true;
                        }
                        handled = true;
                        break;
                    }
                }
            }
            if !handled {
                for &(idx, r) in &self.hits.result_rows {
                    if r.contains(x, y) {
                        action = self.view.results.get(idx).and_then(entry_to_action);
                        close = true;
                        break;
                    }
                }
            }
        }

        let keys: Vec<u16> = self.shared.pending_keys.drain(..).collect();
        let ctrl = unsafe { (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
        let mut query_changed = false;
        for vk in keys {
            if vk == VK_ESCAPE.0 {
                return (None, true);
            }
            if vk == VK_TAB.0 {
                self.view.filter_idx = (self.view.filter_idx + 1) % 6;
                query_changed = true;
                dirty = true;
                continue;
            }
            if vk == VK_UP.0 {
                if self.view.selected > 0 {
                    self.view.selected -= 1;
                    self.sync_selected_preview();
                    dirty = true;
                }
                continue;
            }
            if vk == VK_DOWN.0 {
                if self.view.selected + 1 < self.view.results.len() {
                    self.view.selected += 1;
                    self.sync_selected_preview();
                    dirty = true;
                }
                continue;
            }
            if vk == VK_RETURN.0 {
                if ctrl {
                    if let Some(act) = self.selected_file_action(FileChipOp::Reveal) {
                        return (Some(act), true);
                    }
                }
                action = self
                    .view
                    .results
                    .get(self.view.selected)
                    .and_then(entry_to_action);
                return (action, true);
            }
            if ctrl && vk == 0x51 {
                // Ctrl+Q: send selected file straight to Notch Shelf + AirDrop QR
                if let Some(act) = self.selected_file_action(FileChipOp::Qr) {
                    return (Some(act), true);
                }
            }
            if ctrl && vk == 0x43 {
                if self.view.input.select_all {
                    let _ = write_clipboard_text(&self.view.input.text);
                    continue;
                }
                // Ctrl+C (when query isn't selected): copy selected file/folder full path
                if let Some(act) = self.selected_file_action(FileChipOp::CopyPath) {
                    return (Some(act), true);
                }
            }
            if ctrl && vk == 0x52 {
                // Ctrl+R: rebuild whole-drive file index
                self.file_index.trigger_rebuild();
                self.view.file_status_badge = self
                    .view
                    .language
                    .tr("Mengindeks drive…", "Indexing drives…")
                    .into();
                dirty = true;
                continue;
            }
            match vk {
                x if x == VK_BACK.0 => {
                    self.view.input.backspace(now);
                    query_changed = true;
                }
                x if x == VK_DELETE.0 => {
                    self.view.input.delete(now);
                    query_changed = true;
                }
                x if x == VK_LEFT.0 => self.view.input.move_left(now),
                x if x == VK_RIGHT.0 => self.view.input.move_right(now),
                x if x == VK_HOME.0 => self.view.input.move_home(now),
                x if x == VK_END.0 => self.view.input.move_end(now),
                0x41 if ctrl => self.view.input.select_all(now),
                0x56 if ctrl => {
                    if let Some(s) = read_clipboard_text() {
                        self.view.input.insert_str(&s, now);
                        query_changed = true;
                    }
                }
                _ => continue,
            }
            dirty = true;
        }

        let chars: Vec<char> = self.shared.pending_chars.drain(..).collect();
        for ch in chars {
            if ch.is_control() {
                continue;
            }
            self.view.input.insert_char(ch, now);
            query_changed = true;
            dirty = true;
        }

        if query_changed {
            self.refresh_results();
        }

        if dirty && !close {
            self.repaint(d2d);
        }
        (action, close)
    }

    fn selected_file_action(&self, op: FileChipOp) -> Option<LauncherAction> {
        let entry = self.view.results.get(self.view.selected)?;
        let is_dir = match entry.category {
            LauncherCategory::File => false,
            LauncherCategory::Folder => true,
            _ => return None,
        };
        match op {
            FileChipOp::Open => Some(LauncherAction::OpenFile {
                path: entry.payload.clone(),
                is_dir,
            }),
            FileChipOp::Reveal => Some(LauncherAction::RevealFile {
                path: entry.payload.clone(),
                is_dir,
            }),
            FileChipOp::Qr => {
                if is_dir {
                    None
                } else {
                    Some(LauncherAction::ShareFileQr(entry.payload.clone()))
                }
            }
            FileChipOp::CopyPath => Some(LauncherAction::CopyText(entry.payload.clone())),
        }
    }

    fn sync_selected_preview(&mut self) {
        let Some(entry) = self.view.results.get(self.view.selected) else {
            self.view.file_preview = None;
            self.preview_requested_path.clear();
            self.pending_preview = None;
            self.preview_gen = self.preview_gen.wrapping_add(1);
            return;
        };
        let is_dir = match entry.category {
            LauncherCategory::File => false,
            LauncherCategory::Folder => true,
            _ => {
                self.view.file_preview = None;
                self.preview_requested_path.clear();
                self.pending_preview = None;
                self.preview_gen = self.preview_gen.wrapping_add(1);
                return;
            }
        };
        if self
            .preview_requested_path
            .eq_ignore_ascii_case(&entry.payload)
        {
            return;
        }
        self.preview_gen = self.preview_gen.wrapping_add(1);
        let gen = self.preview_gen;
        let path = entry.payload.clone();
        self.preview_requested_path = path.clone();

        let parent_dir = std::path::Path::new(&path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.view.file_preview = Some(FileQuickPreview {
            path: path.clone(),
            is_dir,
            meta_line: if is_dir {
                "Folder".into()
            } else {
                "File".into()
            },
            parent_dir,
            lines: vec![self
                .view
                .language
                .tr("Memuat pratinjau…", "Loading preview…")
                .into()],
            image_bytes: None,
            image_dims: None,
        });

        let (tx, rx) = mpsc::sync_channel(1);
        self.pending_preview = Some((gen, rx));
        let _ = std::thread::Builder::new()
            .name("island-file-preview".into())
            .spawn(move || {
                let prev = build_file_quick_preview(&path, is_dir);
                let _ = tx.send(prev);
            });
    }

    fn refresh_results(&mut self) {
        let q = self.view.input.text.clone();
        let q_trim = q.trim();
        let now_sec = (now_unix_ms().max(0) / 1000) as u64;
        let non_file_prefix =
            q_trim.starts_with('+') || q_trim.starts_with('>') || q_trim.starts_with('@');
        let explicit_file =
            self.view.filter_idx == 1 || (!non_file_prefix && is_file_search_syntax(&q));
        let should_search_files = explicit_file
            || (self.view.filter_idx == 0 && !non_file_prefix && q_trim.chars().count() >= 2);

        let (file_hits, engine, lat_ms) = if should_search_files && !q_trim.is_empty() {
            let limit = if explicit_file { 12 } else { 5 };
            self.file_index
                .search(&q, now_sec, Some(&self.frecency), limit)
        } else {
            (Vec::new(), "Indeks Lokal", 0.0)
        };

        let count = self.file_index.indexed_count();
        let lang = self.view.language;
        self.view.file_status_badge = if self.file_index.is_building() && count == 0 {
            lang.tr("Mengindeks drive…", "Indexing drives…").into()
        } else if self.file_index.is_building() {
            lang.tr("Mengindeks ulang…", "Re-indexing…").into()
        } else if engine == "Arke IPC" && !file_hits.is_empty() {
            format!("Arke IPC · {:.1} ms", lat_ms)
        } else if should_search_files && !q_trim.is_empty() && count > 0 {
            format!(
                "{} {} · {:.1} ms",
                format_compact_count(count),
                lang.tr("file", "files"),
                lat_ms
            )
        } else if count > 0 {
            format!(
                "{} {}",
                format_compact_count(count),
                lang.tr("file siap", "files ready")
            )
        } else {
            String::new()
        };

        self.view.results = search_launcher_v5(
            &q,
            &self.apps,
            &self.remotes,
            &self.windows,
            &file_hits,
            Some(&self.frecency),
            now_sec,
            self.view.filter_idx,
        );
        self.view.selected = self
            .view
            .selected
            .min(self.view.results.len().saturating_sub(1));
        self.sync_selected_preview();
    }

    fn repaint(&mut self, d2d: &D2dContext) {
        let dpi = get_window_dpi_scale(self.hwnd);
        self.dpi_scale = if dpi > 0.1 { dpi } else { self.dpi_scale };
        self.shared.dpi_scale = self.dpi_scale;
        let _ = self
            .surface
            .ensure_size(LAUNCHER_W_DIP, LAUNCHER_H_DIP, self.dpi_scale);
        self.view.now_ms = now_unix_ms();
        let view = &self.view;
        let mut new_hits = LauncherHitMap::default();
        let _ = self.surface.render_and_present(
            self.hwnd,
            self.win_x_px,
            self.win_y_px,
            255,
            d2d,
            |rt, ctx| {
                new_hits = draw_launcher_frame(
                    rt,
                    ctx,
                    LAUNCHER_W_DIP as f32,
                    LAUNCHER_H_DIP as f32,
                    view,
                );
            },
        );
        self.hits = new_hits;
    }
}

impl Drop for LauncherWindowHost {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum FileChipOp {
    Open,
    Reveal,
    Qr,
    CopyPath,
}

fn format_compact_count(n: usize) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn entry_to_action(entry: &LauncherEntry) -> Option<LauncherAction> {
    match entry.category {
        LauncherCategory::File => Some(LauncherAction::OpenFile {
            path: entry.payload.clone(),
            is_dir: false,
        }),
        LauncherCategory::Folder => Some(LauncherAction::OpenFile {
            path: entry.payload.clone(),
            is_dir: true,
        }),
        LauncherCategory::Window => entry
            .payload
            .parse::<isize>()
            .ok()
            .filter(|&h| h != 0)
            .map(LauncherAction::FocusWindow),
        LauncherCategory::Remote => {
            if let Some(p) = entry.payload.strip_prefix("rdp:") {
                Some(LauncherAction::LaunchRemote {
                    kind: RemoteKind::Rdp,
                    target: p.to_string(),
                })
            } else if let Some(h) = entry.payload.strip_prefix("ssh:") {
                Some(LauncherAction::LaunchRemote {
                    kind: RemoteKind::Ssh,
                    target: h.to_string(),
                })
            } else {
                None
            }
        }
        LauncherCategory::Note => {
            let trimmed = entry.payload.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(LauncherAction::SaveObsidianNote(trimmed.to_string()))
            }
        }
        LauncherCategory::App => Some(LauncherAction::LaunchPath(entry.payload.clone())),
        LauncherCategory::Math => Some(LauncherAction::CopyText(entry.payload.clone())),
        LauncherCategory::Shell => Some(LauncherAction::RunShell(entry.payload.clone())),
        LauncherCategory::Web => Some(LauncherAction::WebSearch(entry.payload.clone())),
        LauncherCategory::Tiling | LauncherCategory::System => map_builtin_payload(&entry.payload),
    }
}

fn map_builtin_payload(p: &str) -> Option<LauncherAction> {
    match p {
        "tile:toggle" => Some(LauncherAction::TilingToggle),
        "tile:cycle" => Some(LauncherAction::TilingCycle),
        "tile:bsp" => Some(LauncherAction::TilingSet(TileLayout::Bsp)),
        "tile:tall" => Some(LauncherAction::TilingSet(TileLayout::Tall)),
        "tile:grid" => Some(LauncherAction::TilingSet(TileLayout::Grid)),
        "tile:monocle" => Some(LauncherAction::TilingSet(TileLayout::Monocle)),
        "sys:widgets" => Some(LauncherAction::ToggleWidgets),
        "sys:sync_accent" => Some(LauncherAction::SyncWallpaperAccent),
        "sys:settings" => Some(LauncherAction::OpenSettings),
        "sys:pin_top" => Some(LauncherAction::PinTopWindow),
        "sys:awake" => Some(LauncherAction::ToggleKeepAwake),
        "sys:color_pick" => Some(LauncherAction::PickColorHex),
        "sys:clean_temp" => Some(LauncherAction::CleanTemp),
        "sys:screen_ocr" => Some(LauncherAction::StartScreenOcr),
        "sys:paste_plain" => Some(LauncherAction::StripClipboardPlainText),
        s if s.starts_with("power:") => Some(LauncherAction::Power(s["power:".len()..].into())),
        _ => None,
    }
}

unsafe extern "system" fn launcher_wnd_proc(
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
    if !matches!(msg, WM_ACTIVATE | WM_LBUTTONDOWN | WM_KEYDOWN | WM_CHAR) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut LauncherShared;
    if !ptr.is_null() {
        let sh = &mut *ptr;
        match msg {
            WM_ACTIVATE => {
                if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                    sh.lost_focus = true;
                }
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let px = (lparam.0 & 0xFFFF) as i16 as f32;
                let py = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let sc = sh.dpi_scale.max(0.5);
                sh.pending_click = Some((px / sc, py / sc));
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
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
