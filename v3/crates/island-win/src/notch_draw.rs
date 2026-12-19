use crate::bot_draw::draw_pastel_bot;
use crate::d2d::{
    color_hex, color_rgba, draw_line, draw_soft_shadow, fill_circle, fill_rounded_rect,
    stroke_rounded_rect, D2dContext, ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use crate::notch_panels;
use crate::text_input::TextInputState;
use island_core::bot::{resolve_character, BotRenderState};
use island_core::command_palette::CommandResult;
use island_core::geometry::{compute_notch_top_y, RectF};
use island_core::settings::AppSettings;
use island_core::state_machine::{
    ChatMessageLine, DeviceAlertEvent, DeviceAlertKind, HudEvent, HudKind, IslandSurface,
    NotificationItem, UnreadChatEntry,
};
use island_core::{
    AgentSessionItem, AppAudioSession, ClipboardEntry, HardwareSnapshot, MediaSnapshot,
    ShelfFileItem, TodoItem, VirtualDesktopSnapshot, WeatherSnapshot,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE};

#[derive(Debug, Clone)]
pub struct AgentApprovalView {
    pub agent_name: String,
    pub tool_name: String,
    pub command_preview: String,
    pub cwd: String,
    pub progress: f32,
}

#[derive(Debug, Clone)]
pub struct LocalQrView {
    pub file_name: String,
    pub url: String,
    pub size: usize,
    pub modules: Vec<bool>,
}

#[derive(Debug, Clone)]
pub struct TrayIconView {
    pub name: String,
    pub tooltip: String,
    pub exe_path: String,
    pub hwnd: isize,
    pub icon_png: Option<Vec<u8>>,
}

/// Clickable hit-test targets recorded during a Notch render pass (in canvas DIP coords).
#[derive(Debug, Clone, Default)]
pub struct NotchHitMap {
    pub main_pill: RectF,
    pub split_pill: RectF,
    pub panel_tabs: Vec<(i32, RectF)>,
    pub close_btn: RectF,
    // Media
    pub media_prev: RectF,
    pub media_play: RectF,
    pub media_next: RectF,
    pub media_seek_bar: RectF,
    // Hardware / Control Center
    pub vol_bar: RectF,
    pub bright_bar: RectF,
    pub ctrl_mic_btn: RectF,
    pub ctrl_mute_btn: RectF,
    pub ctrl_snip_btn: RectF,
    pub ctrl_settings_btn: RectF,
    pub ctrl_remote_btn: RectF,
    pub ctrl_clean_temp_btn: RectF,
    pub ctrl_trim_ram_btn: RectF,
    pub ctrl_open_ops_btn: RectF,
    pub hw_sub_tabs: Vec<(u8, RectF)>,
    pub vd_prev_btn: RectF,
    pub vd_next_btn: RectF,
    pub vd_new_btn: RectF,
    pub hw_kill_btns: Vec<(String, RectF)>,
    pub app_audio_mute_btns: Vec<(String, RectF)>,
    pub app_audio_vol_bars: Vec<(String, RectF)>,
    pub agent_focus_btns: Vec<(isize, String, RectF)>,
    // Focus
    pub focus_toggle: RectF,
    pub focus_reset: RectF,
    pub focus_presets: Vec<(i32, RectF)>,
    // Shelf
    pub shelf_tab_files: RectF,
    pub shelf_tab_clip: RectF,
    pub shelf_pick_qr: RectF,
    pub shelf_clear: RectF,
    pub shelf_file_rows: Vec<(usize, RectF)>,
    pub shelf_qr_btns: Vec<(usize, RectF)>,
    pub shelf_qr_copy: RectF,
    pub shelf_qr_close: RectF,
    pub clip_search_box: RectF,
    pub clip_ocr_btn: RectF,
    pub clip_plain_btn: RectF,
    pub clip_rows: Vec<(usize, RectF)>,
    pub clip_pin_btns: Vec<(usize, RectF)>,
    pub clip_obs_btns: Vec<(usize, RectF)>,
    // Calendar & Todo
    pub cal_prev: RectF,
    pub cal_next: RectF,
    pub todo_rows: Vec<(String, RectF)>,
    pub todo_clear_done: RectF,
    pub todo_input_box: RectF,
    pub todo_add_btn: RectF,
    // Tray & Unread Chat Inbox
    pub unread_badge_btn: RectF,
    pub tray_tab_notifs: RectF,
    pub tray_tab_icons: RectF,
    pub tray_refresh: RectF,
    pub tray_clear_all: RectF,
    pub tray_tile_rects: Vec<(usize, RectF)>,
    pub tray_unread_rows: Vec<(usize, RectF)>,
    pub tray_unread_reply_btns: Vec<(usize, RectF)>,
    pub tray_unread_delete_btns: Vec<(usize, RectF)>,
    pub tray_notif_rects: Vec<(usize, RectF)>,
    pub tray_notif_reply_btns: Vec<(usize, RectF)>,
    pub tray_notif_delete_btns: Vec<(usize, RectF)>,
    // Notifications
    pub notif_reply_box: RectF,
    pub notif_send_btn: RectF,
    pub notif_open_app_btn: RectF,
    pub notif_prev_btn: RectF,
    pub notif_next_btn: RectF,
    pub notif_chat_viewport: RectF,
    pub notif_can_scroll_up: bool,
    // Device Alert (Wellness)
    pub wellness_done: RectF,
    pub wellness_snooze: RectF,
    // Command Bar
    pub cmd_input_box: RectF,
    pub cmd_rows: Vec<(usize, RectF)>,
    // Agent Approval
    pub approval_allow: RectF,
    pub approval_always: RectF,
    pub approval_deny: RectF,
}

/// Complete view snapshot rendered by `draw_notch_frame`.
#[derive(Debug, Clone)]
pub struct NotchViewState {
    pub surface: IslandSurface,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    pub show_split_pill: bool,
    pub content_alpha: f32,
    pub time_sec: f32,
    pub now_ms: i64,
    pub look_x: f32,
    pub look_y: f32,
    pub audio_energy: f32,
    pub fft_bands: [f32; 12],
    pub is_happy: bool,
    pub is_waving: bool,
    pub is_sleeping: bool,
    pub is_celebrating: bool,
    pub is_music_playing: bool,
    pub is_agent_active: bool,
    pub agent_summary: String,
    pub is_focus_running: bool,
    pub focus_remain_sec: i32,
    pub focus_total_sec: i32,
    pub is_cam_active: bool,
    pub is_mic_active: bool,
    pub is_mic_muted: bool,
    pub volume_percent: i32,
    pub volume_muted: bool,
    pub brightness_percent: i32,
    pub clock_text: String,
    pub battery_percent: i32,
    pub is_charging: bool,
    pub has_battery: bool,
    pub weather_temp_text: String,
    pub weather: WeatherSnapshot,
    pub hardware: HardwareSnapshot,
    pub hw_sub_tab: u8,
    pub ops_svc_running: bool,
    pub app_audio_sessions: Vec<AppAudioSession>,
    pub agent_sessions: Vec<AgentSessionItem>,
    pub virtual_desktops: VirtualDesktopSnapshot,
    pub confirm_kill_proc: Option<String>,
    pub media: MediaSnapshot,
    pub media_accent_hex: String,
    pub current_lyric: String,
    pub active_notification: Option<NotificationItem>,
    pub notif_chat_history: Vec<ChatMessageLine>,
    pub notif_chat_scroll: usize,
    pub notif_progress: f32,
    pub notif_queue_pos: usize,
    pub notif_queue_total: usize,
    pub notif_burst_count: u32,
    pub active_hud: Option<HudEvent>,
    pub active_device_alert: Option<DeviceAlertEvent>,
    pub active_approval: Option<AgentApprovalView>,
    pub reply_input: TextInputState,
    pub cmd_input: TextInputState,
    pub todo_input: TextInputState,
    pub clip_search_input: TextInputState,
    pub cmd_results: Vec<CommandResult>,
    pub cmd_selected: usize,
    pub shelf_show_clipboard: bool,
    pub shelf_files: Vec<ShelfFileItem>,
    pub clipboard_items: Vec<ClipboardEntry>,
    pub active_qr: Option<LocalQrView>,
    pub cal_year: i32,
    pub cal_month: u32,
    pub today_year: i32,
    pub today_month: u32,
    pub today_day: u32,
    pub todos: Vec<TodoItem>,
    pub tray_show_icons: bool,
    pub tray_status: String,
    pub tray_icons: Vec<TrayIconView>,
    pub notif_history: Vec<NotificationItem>,
    pub unread_inbox: Vec<UnreadChatEntry>,
    pub unread_chat_count: u32,
}

impl Default for NotchViewState {
    fn default() -> Self {
        Self {
            surface: IslandSurface::Idle,
            width: 196.0,
            height: 34.0,
            radius: 17.0,
            show_split_pill: false,
            content_alpha: 1.0,
            time_sec: 0.0,
            now_ms: 0,
            look_x: 0.0,
            look_y: 0.0,
            audio_energy: 0.0,
            fft_bands: [0.22, 0.45, 0.72, 0.56, 0.84, 0.64, 0.52, 0.76, 0.48, 0.34, 0.28, 0.18],
            is_happy: false,
            is_waving: false,
            is_sleeping: false,
            is_celebrating: false,
            is_music_playing: false,
            is_agent_active: false,
            agent_summary: String::new(),
            is_focus_running: false,
            focus_remain_sec: 1500,
            focus_total_sec: 1500,
            is_cam_active: false,
            is_mic_active: false,
            is_mic_muted: false,
            volume_percent: 68,
            volume_muted: false,
            brightness_percent: 80,
            clock_text: "00:00".into(),
            battery_percent: 100,
            is_charging: false,
            has_battery: true,
            weather_temp_text: "29°".into(),
            weather: WeatherSnapshot::default(),
            hardware: HardwareSnapshot::default(),
            hw_sub_tab: 0,
            ops_svc_running: false,
            app_audio_sessions: Vec::new(),
            agent_sessions: Vec::new(),
            virtual_desktops: VirtualDesktopSnapshot::default(),
            confirm_kill_proc: None,
            media: MediaSnapshot::default(),
            media_accent_hex: "#0A84FF".into(),
            current_lyric: String::new(),
            active_notification: None,
            notif_chat_history: Vec::new(),
            notif_chat_scroll: 0,
            notif_progress: 1.0,
            notif_queue_pos: 0,
            notif_queue_total: 0,
            notif_burst_count: 0,
            active_hud: None,
            active_device_alert: None,
            active_approval: None,
            reply_input: TextInputState::default(),
            cmd_input: TextInputState::default(),
            todo_input: TextInputState::default(),
            clip_search_input: TextInputState::default(),
            cmd_results: Vec::new(),
            cmd_selected: 0,
            shelf_show_clipboard: false,
            shelf_files: Vec::new(),
            clipboard_items: Vec::new(),
            active_qr: None,
            cal_year: 2026,
            cal_month: 12,
            today_year: 2026,
            today_month: 12,
            today_day: 5,
            todos: Vec::new(),
            tray_show_icons: false,
            tray_status: "Siap memindai ikon tray".into(),
            tray_icons: Vec::new(),
            notif_history: Vec::new(),
            unread_inbox: Vec::new(),
            unread_chat_count: 0,
        }
    }
}

/// Draw the macOS Sequoia / Dynamic Island frame onto `rt` and return the complete `NotchHitMap`.
pub fn draw_notch_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    canvas_w: f32,
    settings: &AppSettings,
    v: &NotchViewState,
) -> NotchHitMap {
    let mut hits = NotchHitMap::default();
    let pal = settings.palette();
    let cx = canvas_w * 0.5;
    let top_y = compute_notch_top_y(v.height, settings.notch_style);
    let split_shift = if v.show_split_pill && v.height > 10.0 {
        22.0
    } else {
        0.0
    };
    let main_rect = RectF::new(
        cx - v.width * 0.5 - split_shift,
        top_y,
        cx + v.width * 0.5 - split_shift,
        top_y + v.height,
    );
    hits.main_pill = main_rect;

    let is_ultra_tucked = v.height <= 5.5;
    let opacity = settings.notch_opacity.clamp(0.65, 1.0) as f32;

    if is_ultra_tucked {
        fill_rounded_rect(rt, main_rect, v.radius, color_rgba(0, 0, 0, 0.72));
        draw_tucked_hairline(rt, main_rect, &pal.accent_hex, v);
        return hits;
    }

    // Soft 10-layer concentric shadow
    draw_soft_shadow(rt, main_rect, v.radius, opacity);
    let is_vintage = settings.active_theme_id.eq_ignore_ascii_case("retro-vintage");
    // Dynamic Island body (warm forest-charcoal on Retro Vintage, pure obsidian otherwise)
    let shell_bg = if is_vintage {
        color_rgba(16, 23, 17, opacity)
    } else {
        color_rgba(0, 0, 0, opacity)
    };
    fill_rounded_rect(rt, main_rect, v.radius, shell_bg);

    // Subtle 1px inner edge highlight
    let border_col = if v.is_cam_active {
        color_rgba(48, 209, 88, 0.38)
    } else if v.is_mic_active && !v.is_mic_muted {
        color_rgba(255, 159, 10, 0.38)
    } else if v.unread_chat_count > 0
        && matches!(
            v.surface,
            IslandSurface::Idle | IslandSurface::HoverPeek | IslandSurface::MediaPill
        )
    {
        color_rgba(56, 189, 248, 0.34)
    } else if is_vintage {
        color_rgba(130, 151, 80, 0.34)
    } else {
        color_rgba(255, 255, 255, 0.08)
    };
    stroke_rounded_rect(
        rt,
        main_rect.inflate(-0.5, -0.5),
        (v.radius - 0.5).max(1.0),
        1.0,
        border_col,
    );

    // Optional 34px Split Live Activity circular pill on the right
    if v.show_split_pill {
        let d = v.height.min(34.0);
        let sr = RectF::new(
            main_rect.right + 8.0,
            main_rect.mid_y() - d * 0.5,
            main_rect.right + 8.0 + d,
            main_rect.mid_y() + d * 0.5,
        );
        hits.split_pill = sr;
        draw_soft_shadow(rt, sr, d * 0.5, opacity);
        fill_rounded_rect(rt, sr, d * 0.5, shell_bg);
        stroke_rounded_rect(
            rt,
            sr.inflate(-0.5, -0.5),
            (d * 0.5 - 0.5).max(1.0),
            1.0,
            border_col,
        );
        draw_split_mini_bars(rt, sr, &v.media_accent_hex, v);
    }

    let ca = v.content_alpha.clamp(0.0, 1.0);
    if ca <= 0.02 {
        return hits;
    }

    if v.surface.is_manual_panel() {
        draw_panel_tab_bar(rt, ctx, main_rect, settings, v.surface, ca, &mut hits);
        let body = RectF::new(
            main_rect.left,
            main_rect.top + 38.0,
            main_rect.right,
            main_rect.bottom,
        );
        match v.surface {
            IslandSurface::MediaPanel => {
                notch_panels::draw_media_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            IslandSurface::HardwarePanel => {
                notch_panels::draw_hardware_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            IslandSurface::FocusTimerPanel => {
                notch_panels::draw_focus_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            IslandSurface::ShelfPanel => {
                notch_panels::draw_shelf_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            IslandSurface::CalendarPanel => {
                notch_panels::draw_calendar_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            IslandSurface::TrayPanel => {
                notch_panels::draw_tray_panel(rt, ctx, body, settings, v, ca, &mut hits)
            }
            _ => {}
        }
        return hits;
    }

    match v.surface {
        IslandSurface::Tucked => draw_tucked_hairline(rt, main_rect, &pal.accent_hex, v),
        IslandSurface::Idle => draw_idle_pill(rt, ctx, main_rect, settings, v, ca, &mut hits),
        IslandSurface::HoverPeek => draw_hover_peek(rt, ctx, main_rect, settings, v, ca, &mut hits),
        IslandSurface::MediaPill => draw_media_pill(rt, ctx, main_rect, settings, v, ca, &mut hits),
        IslandSurface::AgentPill => draw_agent_pill(rt, ctx, main_rect, settings, v, ca),
        IslandSurface::NotifCompact => draw_notif_compact(rt, ctx, main_rect, v, ca),
        IslandSurface::NotifExpanded => {
            draw_notif_expanded(rt, ctx, main_rect, settings, v, ca, &mut hits)
        }
        IslandSurface::SystemHud => draw_system_hud(rt, ctx, main_rect, settings, v, ca),
        IslandSurface::DeviceAlert => {
            draw_device_alert(rt, ctx, main_rect, settings, v, ca, &mut hits)
        }
        IslandSurface::CommandBar => {
            draw_command_bar(rt, ctx, main_rect, settings, v, ca, &mut hits)
        }
        IslandSurface::AgentApproval => {
            draw_agent_approval(rt, ctx, main_rect, settings, v, ca, &mut hits)
        }
        _ => draw_idle_pill(rt, ctx, main_rect, settings, v, ca, &mut hits),
    }

    hits
}

pub fn make_bot_state(settings: &AppSettings, v: &NotchViewState, force_happy: bool) -> BotRenderState {
    let resolved = resolve_character(
        settings.bot_mascot,
        v.is_music_playing,
        v.is_agent_active,
        v.is_focus_running,
        v.time_sec,
    );
    BotRenderState {
        resolved_character: resolved,
        time_sec: v.time_sec,
        look_x: v.look_x,
        look_y: v.look_y,
        audio_energy: v.audio_energy,
        is_happy: force_happy || v.is_happy,
        is_waving: force_happy || v.is_waving,
        is_music_playing: v.is_music_playing,
        is_sleeping: v.is_sleeping,
        is_celebrating: v.is_celebrating,
    }
}

fn draw_tucked_hairline(
    rt: &ID2D1RenderTarget,
    rect: RectF,
    accent_hex: &str,
    v: &NotchViewState,
) {
    let mic_live = v.is_mic_active && !v.is_mic_muted;
    let media_live = v.is_music_playing || v.is_focus_running;
    let chat_unread = v.unread_chat_count > 0;
    let dot_count = (v.is_cam_active as usize)
        + (mic_live as usize)
        + (media_live as usize)
        + (chat_unread as usize);
    let bar_half = (rect.height() * 0.36).min(1.1);
    let dot_r = (rect.height() * 0.44).min(1.35);

    if dot_count == 0 {
        let bar = RectF::new(
            rect.left + 10.0,
            rect.mid_y() - bar_half,
            rect.right - 10.0,
            rect.mid_y() + bar_half,
        );
        fill_rounded_rect(rt, bar, bar_half, color_rgba(255, 255, 255, 0.55));
        return;
    }

    let bar_right = (rect.right - 10.0 - (dot_count as f32) * 6.0).max(rect.left + 20.0);
    let bar = RectF::new(
        rect.left + 8.0,
        rect.mid_y() - bar_half,
        bar_right,
        rect.mid_y() + bar_half,
    );
    fill_rounded_rect(rt, bar, bar_half, color_rgba(255, 255, 255, 0.45));

    let mut dx = rect.right - 7.0;
    if chat_unread {
        fill_circle(rt, dx, rect.mid_y(), dot_r, color_rgba(56, 189, 248, 1.0));
        dx -= 5.8;
    }
    if v.is_cam_active {
        fill_circle(rt, dx, rect.mid_y(), dot_r, color_rgba(48, 209, 88, 1.0));
        dx -= 5.8;
    }
    if mic_live {
        fill_circle(rt, dx, rect.mid_y(), dot_r, color_rgba(255, 159, 10, 1.0));
        dx -= 5.8;
    }
    if media_live {
        fill_circle(rt, dx, rect.mid_y(), dot_r, color_hex(accent_hex, 1.0));
    }
}

fn draw_split_mini_bars(rt: &ID2D1RenderTarget, rect: RectF, accent_hex: &str, v: &NotchViewState) {
    let col = color_hex(accent_hex, 0.95);
    let mid_x = rect.mid_x();
    let mid_y = rect.mid_y();
    for i in 0..4 {
        let e = v.fft_bands[i * 2].max(0.22 + 0.16 * (v.time_sec * 3.8 + i as f32).sin().abs());
        let h = 4.0 + e * 11.0;
        let x = mid_x - 8.5 + i as f32 * 4.8;
        fill_rounded_rect(
            rt,
            RectF::new(x, mid_y - h * 0.5, x + 2.6, mid_y + h * 0.5),
            1.3,
            col,
        );
    }
}

fn draw_unread_chat_pill(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pill: RectF,
    count: u32,
    ca: f32,
) {
    let sky = color_rgba(56, 189, 248, ca);
    fill_rounded_rect(rt, pill, pill.height() * 0.5, color_rgba(56, 189, 248, 0.22 * ca));
    stroke_rounded_rect(rt, pill, pill.height() * 0.5, 0.9, color_rgba(56, 189, 248, 0.58 * ca));
    let dot_x = pill.left + 8.5;
    fill_circle(rt, dot_x, pill.mid_y(), 2.6, sky);
    let label = if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    };
    ctx.draw_text(
        rt,
        &label,
        RectF::new(dot_x + 4.5, pill.top, pill.right - 4.0, pill.bottom),
        10.5,
        true,
        color_rgba(224, 242, 254, ca),
        ALIGN_CENTER,
        true,
    );
}

fn draw_idle_pill(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let bot_state = make_bot_state(settings, v, false);
    if settings.bot_only_idle {
        draw_pastel_bot(rt, ctx, rect.mid_x(), rect.mid_y() + 1.0, 0.92, bot_state);
        if v.unread_chat_count > 0 {
            let b = RectF::new(rect.right - 20.0, rect.top + 3.0, rect.right - 4.0, rect.top + 19.0);
            hits.unread_badge_btn = b;
            fill_rounded_rect(rt, b, 8.0, color_rgba(56, 189, 248, 0.92 * ca));
            let txt = if v.unread_chat_count > 9 {
                "9+".to_string()
            } else {
                v.unread_chat_count.to_string()
            };
            ctx.draw_text(rt, &txt, b, 9.0, true, color_rgba(8, 16, 28, ca), ALIGN_CENTER, true);
        }
        return;
    }
    if settings.living_bot_enabled {
        draw_pastel_bot(rt, ctx, rect.left + 21.0, rect.mid_y() + 1.0, 0.78, bot_state);
    } else {
        fill_circle(rt, rect.left + 20.0, rect.mid_y(), 6.0, color_rgba(28, 28, 30, ca));
        fill_circle(rt, rect.left + 20.0, rect.mid_y(), 2.8, color_rgba(18, 36, 62, ca));
    }

    let clock_right = if v.unread_chat_count > 0 {
        let pill_w = if v.unread_chat_count >= 10 { 44.0 } else { 38.0 };
        let pill = RectF::new(
            rect.right - 8.0 - pill_w,
            rect.mid_y() - 9.5,
            rect.right - 8.0,
            rect.mid_y() + 9.5,
        );
        hits.unread_badge_btn = pill;
        draw_unread_chat_pill(rt, ctx, pill, v.unread_chat_count, ca);
        pill.left - 6.0
    } else {
        let mic_live = v.is_mic_active && !v.is_mic_muted;
        let dot_x = rect.right - 18.0;
        if v.is_cam_active {
            fill_circle(rt, dot_x, rect.mid_y(), 3.6, color_rgba(48, 209, 88, 0.28 * ca));
            fill_circle(rt, dot_x, rect.mid_y(), 2.4, color_rgba(48, 209, 88, ca));
        } else if mic_live {
            fill_circle(rt, dot_x, rect.mid_y(), 3.6, color_rgba(255, 159, 10, 0.28 * ca));
            fill_circle(rt, dot_x, rect.mid_y(), 2.4, color_rgba(255, 159, 10, ca));
        } else if v.hardware.has_guard_warning() {
            fill_circle(rt, dot_x, rect.mid_y(), 3.8, color_rgba(255, 69, 58, 0.28 * ca));
            fill_circle(rt, dot_x, rect.mid_y(), 2.4, color_rgba(255, 159, 10, ca));
        } else if v.hardware.vpn.any_active() {
            fill_circle(rt, dot_x, rect.mid_y(), 3.4, color_rgba(56, 189, 248, 0.24 * ca));
            fill_circle(rt, dot_x, rect.mid_y(), 2.3, color_rgba(56, 189, 248, 0.96 * ca));
        } else {
            fill_circle(rt, dot_x, rect.mid_y(), 2.2, color_rgba(48, 209, 88, 0.85 * ca));
        }
        rect.right - 44.0
    };

    ctx.draw_text(
        rt,
        &v.clock_text,
        RectF::new(rect.left + 42.0, rect.top, clock_right, rect.bottom),
        13.0,
        true,
        color_rgba(255, 255, 255, 0.92 * ca),
        ALIGN_CENTER,
        true,
    );
}

fn draw_hover_peek(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let bot_state = make_bot_state(settings, v, true);
    draw_pastel_bot(rt, ctx, rect.left + 24.0, rect.mid_y() + 1.0, 0.88, bot_state);

    // Compact 126x38 HoverPeek layout when bot_only_idle is enabled (avoids overlapping clock/battery)
    if settings.bot_only_idle || rect.width() < 180.0 {
        if v.unread_chat_count > 0 {
            let unread_pill = RectF::new(
                rect.right - 56.0,
                rect.mid_y() - 10.5,
                rect.right - 10.0,
                rect.mid_y() + 10.5,
            );
            hits.unread_badge_btn = unread_pill;
            draw_unread_chat_pill(rt, ctx, unread_pill, v.unread_chat_count, ca);
        } else {
            ctx.draw_text(
                rt,
                &v.clock_text,
                RectF::new(rect.left + 44.0, rect.top, rect.right - 10.0, rect.bottom),
                13.5,
                true,
                color_rgba(255, 255, 255, ca),
                ALIGN_CENTER,
                true,
            );
        }
        return;
    }

    let weather_str = if v.weather_temp_text.is_empty() {
        "—°"
    } else {
        &v.weather_temp_text
    };

    if v.unread_chat_count > 0 {
        ctx.draw_text(
            rt,
            &v.clock_text,
            RectF::new(rect.left + 45.0, rect.top, rect.left + 92.0, rect.bottom),
            13.5,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            true,
        );
        fill_circle(rt, rect.left + 96.0, rect.mid_y(), 1.4, color_rgba(152, 152, 157, 0.65 * ca));
        ctx.draw_text(
            rt,
            weather_str,
            RectF::new(rect.left + 102.0, rect.top, rect.left + 136.0, rect.bottom),
            12.5,
            false,
            color_rgba(152, 152, 157, ca),
            ALIGN_LEFT,
            true,
        );
        let unread_pill = RectF::new(
            rect.right - 116.0,
            rect.mid_y() - 10.5,
            rect.right - 72.0,
            rect.mid_y() + 10.5,
        );
        hits.unread_badge_btn = unread_pill;
        draw_unread_chat_pill(rt, ctx, unread_pill, v.unread_chat_count, ca);
    } else {
        ctx.draw_text(
            rt,
            &v.clock_text,
            RectF::new(rect.left + 48.0, rect.top, rect.left + 98.0, rect.bottom),
            14.0,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            true,
        );
        fill_circle(rt, rect.left + 104.0, rect.mid_y(), 1.5, color_rgba(152, 152, 157, 0.65 * ca));
        ctx.draw_text(
            rt,
            weather_str,
            RectF::new(rect.left + 111.0, rect.top, rect.left + 144.0, rect.bottom),
            12.5,
            false,
            color_rgba(152, 152, 157, ca),
            ALIGN_LEFT,
            true,
        );
        let vpn_badge = v.hardware.vpn.short_badge();
        if !vpn_badge.is_empty() {
            let vp = RectF::new(
                rect.right - 116.0,
                rect.mid_y() - 9.5,
                rect.right - 71.0,
                rect.mid_y() + 9.5,
            );
            fill_rounded_rect(rt, vp, 9.5, color_rgba(56, 189, 248, 0.18 * ca));
            stroke_rounded_rect(rt, vp, 9.5, 0.8, color_rgba(56, 189, 248, 0.55 * ca));
            ctx.draw_text(
                rt,
                &vpn_badge,
                vp,
                9.5,
                true,
                color_rgba(186, 230, 253, ca),
                ALIGN_CENTER,
                true,
            );
        } else if v.hardware.is_disk_low() {
            let dp = RectF::new(
                rect.right - 116.0,
                rect.mid_y() - 9.5,
                rect.right - 71.0,
                rect.mid_y() + 9.5,
            );
            fill_rounded_rect(rt, dp, 9.5, color_rgba(255, 159, 10, 0.20 * ca));
            stroke_rounded_rect(rt, dp, 9.5, 0.8, color_rgba(255, 159, 10, 0.55 * ca));
            ctx.draw_text(
                rt,
                &format!("C:{:.0}G", v.hardware.disk_free_gb),
                dp,
                9.5,
                true,
                color_rgba(255, 214, 10, ca),
                ALIGN_CENTER,
                true,
            );
        }
    }

    let bat_pill = RectF::new(
        rect.right - 66.0,
        rect.mid_y() - 11.0,
        rect.right - 10.0,
        rect.mid_y() + 11.0,
    );
    fill_rounded_rect(rt, bat_pill, 11.0, color_rgba(28, 28, 30, 0.96 * ca));
    let bat_col = if v.is_charging {
        color_rgba(48, 209, 88, ca)
    } else if v.battery_percent <= 20 {
        color_rgba(255, 69, 58, ca)
    } else {
        color_rgba(255, 255, 255, 0.92 * ca)
    };
    let bat_label = if v.is_charging {
        format!("⚡{}%", v.battery_percent)
    } else {
        format!("{}%", v.battery_percent)
    };
    ctx.draw_text(rt, &bat_label, bat_pill, 11.5, true, bat_col, ALIGN_CENTER, true);
}

fn draw_media_pill(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    // Album art 22x22 r6 on left
    let art_rect = RectF::new(
        rect.left + 9.0,
        rect.mid_y() - 11.0,
        rect.left + 31.0,
        rect.mid_y() + 11.0,
    );
    let mut drew_art = false;
    if let Some(bytes) = &v.media.thumbnail_bytes {
        if let Some(bmp) = ctx.decode_bitmap(rt, bytes) {
            ctx.draw_rounded_bitmap(rt, &bmp, art_rect, 6.0, ca);
            drew_art = true;
        }
    }
    if !drew_art {
        fill_rounded_rect(rt, art_rect, 6.0, color_hex(&v.media_accent_hex, 0.28 * ca));
        ctx.draw_glyph(rt, "\u{E8D6}", art_rect, 11.5, color_hex(&v.media_accent_hex, ca));
    }

    let title_right = if v.unread_chat_count > 0 {
        let pill_w = if v.unread_chat_count >= 10 { 44.0 } else { 38.0 };
        let pill = RectF::new(
            rect.right - 46.0 - pill_w,
            rect.mid_y() - 9.5,
            rect.right - 46.0,
            rect.mid_y() + 9.5,
        );
        hits.unread_badge_btn = pill;
        draw_unread_chat_pill(rt, ctx, pill, v.unread_chat_count, ca);
        pill.left - 8.0
    } else {
        rect.right - 56.0
    };

    // Track title center-left
    let title = if v.media.title.is_empty() {
        "Sedang Diputar"
    } else {
        &v.media.title
    };
    ctx.draw_text(
        rt,
        title,
        RectF::new(art_rect.right + 9.0, rect.top, title_right, rect.bottom),
        12.5,
        true,
        color_rgba(255, 255, 255, 0.96 * ca),
        ALIGN_LEFT,
        false,
    );

    // Animated 6-bar FFT waveform on right tinted with album art accent
    let bar_col = color_hex(&v.media_accent_hex, ca);
    let start_x = rect.right - 44.0;
    for i in 0..6 {
        let raw = if v.media.is_playing && settings.audio_fft_enabled {
            v.fft_bands[i * 2].max(0.18 + 0.14 * (v.time_sec * 4.5 + i as f32 * 0.8).sin().abs())
        } else {
            0.16
        };
        let bh = 4.0 + raw * 13.0;
        let x = start_x + i as f32 * 5.2;
        fill_rounded_rect(
            rt,
            RectF::new(x, rect.mid_y() - bh * 0.5, x + 2.8, rect.mid_y() + bh * 0.5),
            1.4,
            bar_col,
        );
    }
}

fn draw_agent_pill(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
) {
    let bot_state = make_bot_state(settings, v, false);
    draw_pastel_bot(rt, ctx, rect.left + 21.0, rect.mid_y() + 1.0, 0.78, bot_state);

    let summary = if v.agent_summary.is_empty() {
        "Claude Code · bekerja…"
    } else {
        &v.agent_summary
    };
    ctx.draw_text(
        rt,
        summary,
        RectF::new(rect.left + 42.0, rect.top, rect.right - 28.0, rect.bottom),
        12.5,
        true,
        color_rgba(255, 255, 255, 0.95 * ca),
        ALIGN_LEFT,
        false,
    );

    let pulse = 0.55 + 0.45 * (v.time_sec * 4.0).sin().abs();
    fill_circle(rt, rect.right - 16.0, rect.mid_y(), 4.2, color_rgba(191, 90, 242, 0.25 * pulse * ca));
    fill_circle(rt, rect.right - 16.0, rect.mid_y(), 2.5, color_rgba(191, 90, 242, ca));
}

fn draw_notif_compact(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    v: &NotchViewState,
    ca: f32,
) {
    let Some(n) = &v.active_notification else {
        return;
    };
    let badge = RectF::new(
        rect.left + 9.0,
        rect.mid_y() - 11.0,
        rect.left + 31.0,
        rect.mid_y() + 11.0,
    );
    fill_rounded_rect(rt, badge, 6.0, color_hex(&n.accent_hex, 0.25 * ca));
    let initial = n
        .app_name
        .chars()
        .next()
        .unwrap_or('N')
        .to_uppercase()
        .to_string();
    ctx.draw_text(rt, &initial, badge, 11.5, true, color_hex(&n.accent_hex, ca), ALIGN_CENTER, false);

    let sender_right = if v.notif_queue_total > 1 {
        let more_label = format!("+{}", v.notif_queue_total - 1);
        let q_r = RectF::new(
            rect.right - 78.0,
            rect.mid_y() - 9.0,
            rect.right - 48.0,
            rect.mid_y() + 9.0,
        );
        fill_rounded_rect(rt, q_r, 9.0, color_hex(&n.accent_hex, 0.26 * ca));
        stroke_rounded_rect(rt, q_r, 9.0, 0.9, color_hex(&n.accent_hex, 0.55 * ca));
        ctx.draw_text(rt, &more_label, q_r, 10.0, true, color_hex(&n.accent_hex, ca), ALIGN_CENTER, true);
        q_r.left - 6.0
    } else if v.notif_burst_count > 1 {
        let cnt_label = v.notif_burst_count.to_string();
        let b_r = RectF::new(
            rect.right - 70.0,
            rect.mid_y() - 9.0,
            rect.right - 48.0,
            rect.mid_y() + 9.0,
        );
        fill_rounded_rect(rt, b_r, 9.0, color_hex(&n.accent_hex, 0.24 * ca));
        ctx.draw_text(rt, &cnt_label, b_r, 10.0, true, color_hex(&n.accent_hex, ca), ALIGN_CENTER, true);
        b_r.left - 6.0
    } else {
        rect.right - 52.0
    };

    ctx.draw_text(
        rt,
        &n.sender,
        RectF::new(badge.right + 9.0, rect.top, sender_right, rect.bottom),
        12.5,
        true,
        color_rgba(255, 255, 255, 0.96 * ca),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        &v.clock_text,
        RectF::new(rect.right - 46.0, rect.top, rect.right - 12.0, rect.bottom),
        11.0,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_RIGHT,
        true,
    );
}

fn draw_notif_expanded(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let Some(n) = &v.active_notification else {
        return;
    };
    let accent = color_hex(&n.accent_hex, ca);

    // App icon 38x38 r10 left
    let icon_rect = RectF::new(rect.left + 16.0, rect.top + 18.0, rect.left + 54.0, rect.top + 56.0);
    fill_rounded_rect(rt, icon_rect, 10.0, color_hex(&n.accent_hex, 0.22 * ca));
    stroke_rounded_rect(rt, icon_rect, 10.0, 1.0, color_hex(&n.accent_hex, 0.45 * ca));
    let glyph = match n.app_name.as_str() {
        "Telegram" | "WhatsApp" | "Discord" | "Slack" | "Teams" => "\u{E8BD}",
        "Mail" => "\u{E715}",
        "Windows Security" | "ESET Security" => "\u{E83D}",
        _ => "\u{EA8F}",
    };
    ctx.draw_glyph(rt, glyph, icon_rect, 18.0, accent);

    // Header right: close button + optional multi-chat `< 1/N >` switcher + clock
    let close_r = RectF::new(rect.right - 34.0, rect.top + 13.0, rect.right - 14.0, rect.top + 33.0);
    hits.close_btn = close_r;
    fill_rounded_rect(rt, close_r, 10.0, color_rgba(44, 44, 46, 0.85 * ca));
    ctx.draw_text(rt, "×", close_r, 13.0, true, color_rgba(152, 152, 157, ca), ALIGN_CENTER, false);

    let (clock_left, clock_right, open_app_right) = if v.notif_queue_total > 1 {
        let q_pill = RectF::new(
            close_r.left - 82.0,
            rect.top + 13.0,
            close_r.left - 6.0,
            rect.top + 33.0,
        );
        fill_rounded_rect(rt, q_pill, 10.0, color_rgba(44, 44, 46, 0.92 * ca));
        stroke_rounded_rect(rt, q_pill, 10.0, 0.9, color_rgba(255, 255, 255, 0.12 * ca));

        let prev_r = RectF::new(q_pill.left, q_pill.top, q_pill.left + 21.0, q_pill.bottom);
        let next_r = RectF::new(q_pill.right - 21.0, q_pill.top, q_pill.right, q_pill.bottom);
        let mid_r = RectF::new(prev_r.right, q_pill.top, next_r.left, q_pill.bottom);
        hits.notif_prev_btn = prev_r;
        hits.notif_next_btn = next_r;

        ctx.draw_text(rt, "‹", prev_r, 13.5, true, color_rgba(229, 229, 234, 0.92 * ca), ALIGN_CENTER, false);
        ctx.draw_text(rt, "›", next_r, 13.5, true, color_rgba(229, 229, 234, 0.92 * ca), ALIGN_CENTER, false);
        let pos = v.notif_queue_pos.clamp(1, v.notif_queue_total);
        let q_txt = format!("{}/{}", pos, v.notif_queue_total);
        ctx.draw_text(rt, &q_txt, mid_r, 10.2, true, accent, ALIGN_CENTER, true);

        let cr = q_pill.left - 7.0;
        (cr - 38.0, cr, q_pill.left - 4.0)
    } else {
        (rect.right - 84.0, close_r.left - 8.0, close_r.left - 4.0)
    };

    let header_right = clock_left - 6.0;
    let app_caps = n.app_name.to_ascii_uppercase();
    let app_x = icon_rect.right + 12.0;
    let approx_app_w = (app_caps.chars().count() as f32 * 6.8 + 6.0).clamp(40.0, 108.0);
    let app_end = if v.notif_burst_count > 1 {
        (app_x + approx_app_w).min(header_right)
    } else {
        header_right
    };
    ctx.draw_text(
        rt,
        &app_caps,
        RectF::new(app_x, rect.top + 14.0, app_end, rect.top + 28.0),
        10.5,
        true,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        false,
    );

    if v.notif_burst_count > 1 {
        let burst_txt = format!("{} pesan", v.notif_burst_count);
        let pill_l = app_end + 4.0;
        let pill_r = (pill_l + 54.0).min(header_right);
        if pill_r - pill_l >= 38.0 {
            let burst_r = RectF::new(pill_l, rect.top + 13.5, pill_r, rect.top + 28.5);
            fill_rounded_rect(rt, burst_r, 7.5, color_hex(&n.accent_hex, 0.22 * ca));
            stroke_rounded_rect(rt, burst_r, 7.5, 0.8, color_hex(&n.accent_hex, 0.48 * ca));
            ctx.draw_text(rt, &burst_txt, burst_r, 9.2, true, accent, ALIGN_CENTER, true);
        }
    }

    ctx.draw_text(
        rt,
        &v.clock_text,
        RectF::new(clock_left, rect.top + 14.0, clock_right, rect.top + 28.0),
        10.5,
        false,
        color_rgba(99, 99, 102, ca),
        ALIGN_RIGHT,
        true,
    );

    // Sender Semibold 14
    ctx.draw_text(
        rt,
        &n.sender,
        RectF::new(icon_rect.right + 12.0, rect.top + 29.0, open_app_right, rect.top + 48.0),
        14.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        false,
    );

    // Chat / Universal Quick Reply row + Scrollable Multi-Message Thread
    if n.is_chat {
        let reply_y = rect.bottom - 48.0;
        let send_r = RectF::new(rect.right - 46.0, reply_y, rect.right - 14.0, reply_y + 32.0);
        let box_r = RectF::new(rect.left + 16.0, reply_y, send_r.left - 8.0, reply_y + 32.0);
        hits.notif_reply_box = box_r;
        hits.notif_send_btn = send_r;
        // Only clicking the header opens Telegram; clicking/scrolling inside chat thread never hijacks focus!
        hits.notif_open_app_btn = RectF::new(rect.left + 8.0, rect.top + 8.0, open_app_right, rect.top + 52.0);

        let chat_area = RectF::new(rect.left + 14.0, rect.top + 54.0, rect.right - 14.0, reply_y - 8.0);
        hits.notif_chat_viewport = chat_area;
        let is_vintage = settings.active_theme_id.eq_ignore_ascii_case("retro-vintage");
        fill_rounded_rect(
            rt,
            chat_area,
            10.0,
            if is_vintage {
                color_rgba(130, 151, 80, 0.08 * ca)
            } else {
                color_rgba(255, 255, 255, 0.04 * ca)
            },
        );
        stroke_rounded_rect(
            rt,
            chat_area.inflate(-0.5, -0.5),
            10.0,
            0.8,
            if is_vintage {
                color_rgba(130, 151, 80, 0.22 * ca)
            } else {
                color_rgba(255, 255, 255, 0.07 * ca)
            },
        );

        let fallback_line = [ChatMessageLine {
            text: n.message.clone(),
            timestamp_unix_ms: n.timestamp_unix_ms,
            is_outgoing: false,
        }];
        let msgs: &[ChatMessageLine] = if v.notif_chat_history.is_empty() {
            &fallback_line
        } else {
            &v.notif_chat_history
        };
        let total = msgs.len();
        let scroll = v.notif_chat_scroll.min(total.saturating_sub(1));
        let end_idx = total.saturating_sub(scroll);
        let max_bubble_w = (chat_area.width() - 34.0).max(120.0);

        // Guard against transient inverted/tiny viewport rects mid-spring animation
        if chat_area.height() > 20.0 {
            let clip_rect = D2D_RECT_F {
                left: chat_area.left + 2.0,
                top: chat_area.top + 2.0,
                right: chat_area.right - 2.0,
                bottom: chat_area.bottom - 2.0,
            };
            unsafe {
                rt.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }

            let mut cursor_y = chat_area.bottom - 6.0;
            let mut first_drawn_idx = end_idx;
            let mut drawn_count = 0usize;
            for idx in (0..end_idx).rev() {
                let m = &msgs[idx];
                let display_txt = if m.is_outgoing {
                    format!("{}  ✓", m.text)
                } else {
                    m.text.clone()
                };
                let char_len = display_txt.chars().count();
                let est_lines = ((char_len as f32 / 36.0).ceil() as usize).clamp(1, 3);
                let bubble_h = 12.0 + est_lines as f32 * 16.0;
                let bubble_top = cursor_y - bubble_h;
                if drawn_count > 0 && bubble_top < chat_area.top + 4.0 {
                    break;
                }
                let est_w = ((char_len.min(38) as f32 * 6.8) + 22.0).clamp(58.0, max_bubble_w);
                let bubble_r = if m.is_outgoing {
                    let r = chat_area.right - 13.0;
                    RectF::new((r - est_w).max(chat_area.left + 38.0), bubble_top, r, cursor_y)
                } else {
                    let l = chat_area.left + 8.0;
                    RectF::new(l, bubble_top, (l + est_w).min(chat_area.right - 22.0), cursor_y)
                };

                if m.is_outgoing {
                    fill_rounded_rect(rt, bubble_r, 9.0, color_hex(&n.accent_hex, 0.28 * ca));
                    stroke_rounded_rect(rt, bubble_r.inflate(-0.5, -0.5), 9.0, 0.85, color_hex(&n.accent_hex, 0.56 * ca));
                } else {
                    fill_rounded_rect(
                        rt,
                        bubble_r,
                        9.0,
                        if is_vintage {
                            color_rgba(32, 43, 34, 0.94 * ca)
                        } else {
                            color_rgba(36, 36, 40, 0.94 * ca)
                        },
                    );
                    // Crisp subtle accent edge on incoming bubbles
                    fill_rounded_rect(
                        rt,
                        RectF::new(bubble_r.left + 1.5, bubble_r.top + 5.0, bubble_r.left + 3.5, bubble_r.bottom - 5.0),
                        1.0,
                        color_hex(&n.accent_hex, 0.72 * ca),
                    );
                }
                let text_r = RectF::new(
                    bubble_r.left + if m.is_outgoing { 9.0 } else { 10.0 },
                    bubble_r.top + 4.0,
                    bubble_r.right - 8.0,
                    bubble_r.bottom - 3.0,
                );
                ctx.draw_text_wrapped(
                    rt,
                    &display_txt,
                    text_r,
                    12.0,
                    false,
                    color_rgba(244, 246, 242, 0.96 * ca),
                );

                cursor_y = bubble_top - 5.0;
                first_drawn_idx = idx;
                drawn_count += 1;
                if cursor_y <= chat_area.top + 12.0 {
                    break;
                }
            }

            hits.notif_can_scroll_up = first_drawn_idx > 0;

            // Scrollable hint pill when older messages exist above the visible window
            if first_drawn_idx > 0 {
                let hint_txt = format!("↑ {} pesan sebelumnya (scroll)", first_drawn_idx);
                let hint_r = RectF::new(
                    chat_area.mid_x() - 96.0,
                    chat_area.top + 3.0,
                    chat_area.mid_x() + 96.0,
                    chat_area.top + 18.0,
                );
                fill_rounded_rect(rt, hint_r, 7.5, color_rgba(12, 16, 14, 0.84 * ca));
                ctx.draw_text(rt, &hint_txt, hint_r, 8.8, true, accent, ALIGN_CENTER, false);
            }

            // Vertical scroll thumb on right edge whenever conversation overflows viewport
            if total > drawn_count && drawn_count > 0 {
                let track_top = chat_area.top + 8.0;
                let track_bot = chat_area.bottom - 8.0;
                let track_h = (track_bot - track_top).max(16.0);
                let thumb_h = ((drawn_count as f32 / total as f32) * track_h).clamp(14.0, track_h);
                let max_s = (total - drawn_count).max(1) as f32;
                // scroll=0 -> bottom of track; scroll=max -> top of track
                let frac_from_top = 1.0 - (scroll as f32 / max_s).clamp(0.0, 1.0);
                let thumb_y = track_top + frac_from_top * (track_h - thumb_h);
                let sx = chat_area.right - 5.5;
                fill_rounded_rect(
                    rt,
                    RectF::new(sx, track_top, sx + 2.6, track_bot),
                    1.3,
                    color_rgba(255, 255, 255, 0.08 * ca),
                );
                fill_rounded_rect(
                    rt,
                    RectF::new(sx, thumb_y, sx + 2.6, thumb_y + thumb_h),
                    1.3,
                    color_hex(&n.accent_hex, 0.72 * ca),
                );
            }

            unsafe {
                rt.PopAxisAlignedClip();
            }
        }

        let placeholder = if n.app_name == "Telegram" {
            format!("Balas langsung ke {}… (Enter kirim)", n.sender)
        } else {
            format!("Ketik balasan (salin & buka {})…", n.app_name)
        };
        draw_text_input_pill(
            rt,
            ctx,
            box_r,
            &v.reply_input,
            &placeholder,
            &settings.palette().accent_hex,
            v.now_ms,
            ca,
        );

        let send_col = color_hex(&settings.palette().accent_hex, ca);
        fill_rounded_rect(rt, send_r, 16.0, send_col);
        ctx.draw_glyph(rt, "\u{E724}", send_r, 13.5, color_rgba(255, 255, 255, ca));
    } else {
        // Non-chat notification: 2-line wrapped body
        ctx.draw_text_wrapped(
            rt,
            &n.message,
            RectF::new(icon_rect.right + 12.0, rect.top + 49.0, rect.right - 18.0, rect.top + 86.0),
            12.5,
            false,
            color_rgba(229, 229, 234, 0.92 * ca),
        );
        // Clicking anywhere on a non-chat notification card (outside queue switcher & close_btn) opens/focuses the source app
        hits.notif_open_app_btn = RectF::new(rect.left + 8.0, rect.top + 8.0, open_app_right, rect.bottom - 8.0);
    }

    // Bottom countdown bar — story-style segmented indicator when multiple notifications are queued
    let track_l = rect.left + 24.0;
    let track_w = (rect.width() - 48.0).max(20.0);
    let bar_top = rect.bottom - 6.0;
    let bar_bot = rect.bottom - 3.5;
    if v.notif_queue_total > 1 {
        let seg_count = v.notif_queue_total.min(8);
        let active_seg = v
            .notif_queue_pos
            .saturating_sub(1)
            .min(seg_count.saturating_sub(1));
        let gap = 4.0;
        let seg_w = ((track_w - gap * (seg_count - 1) as f32) / seg_count as f32).max(6.0);
        for i in 0..seg_count {
            let sl = track_l + i as f32 * (seg_w + gap);
            let seg_r = RectF::new(sl, bar_top, sl + seg_w, bar_bot);
            if i == active_seg {
                fill_rounded_rect(rt, seg_r, 1.25, color_rgba(255, 255, 255, 0.16 * ca));
                let fill_w = seg_w * v.notif_progress.clamp(0.0, 1.0);
                if fill_w > 1.0 {
                    fill_rounded_rect(
                        rt,
                        RectF::new(sl, bar_top, sl + fill_w, bar_bot),
                        1.25,
                        color_hex(&n.accent_hex, 0.82 * ca),
                    );
                }
            } else {
                fill_rounded_rect(rt, seg_r, 1.25, color_rgba(255, 255, 255, 0.24 * ca));
            }
        }
    } else {
        let bar_w = track_w * v.notif_progress.clamp(0.0, 1.0);
        let bar_r = RectF::new(track_l, bar_top, track_l + bar_w, bar_bot);
        fill_rounded_rect(rt, bar_r, 1.25, color_hex(&n.accent_hex, 0.65 * ca));
    }
}

fn draw_system_hud(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
) {
    let Some(hud) = &v.active_hud else {
        return;
    };
    let (glyph, tint) = match hud.kind {
        HudKind::Volume => {
            if hud.is_muted || hud.value == 0 {
                ("\u{E74F}", color_rgba(255, 69, 58, ca))
            } else {
                ("\u{E767}", color_rgba(255, 255, 255, ca))
            }
        }
        HudKind::Brightness => ("\u{E706}", color_rgba(255, 214, 10, ca)),
        HudKind::Microphone => {
            if hud.is_muted {
                ("\u{F781}", color_rgba(255, 69, 58, ca))
            } else {
                ("\u{E720}", color_rgba(48, 209, 88, ca))
            }
        }
    };

    let icon_r = RectF::new(rect.left + 14.0, rect.mid_y() - 10.0, rect.left + 34.0, rect.mid_y() + 10.0);
    ctx.draw_glyph(rt, glyph, icon_r, 15.0, tint);

    let bar_r = RectF::new(icon_r.right + 10.0, rect.mid_y() - 2.5, rect.right - 46.0, rect.mid_y() + 2.5);
    fill_rounded_rect(rt, bar_r, 2.5, color_rgba(44, 44, 46, ca));
    let pct = (hud.value.clamp(0, 100) as f32) / 100.0;
    let fill_col = if hud.is_muted {
        color_rgba(255, 69, 58, ca)
    } else if hud.kind == HudKind::Brightness {
        color_rgba(255, 214, 10, ca)
    } else {
        color_hex(&settings.palette().accent_hex, ca)
    };
    if pct > 0.01 {
        fill_rounded_rect(
            rt,
            RectF::new(bar_r.left, bar_r.top, bar_r.left + bar_r.width() * pct, bar_r.bottom),
            2.5,
            fill_col,
        );
    }

    let pct_str = if hud.is_muted {
        "Off".into()
    } else {
        format!("{}%", hud.value)
    };
    ctx.draw_text(
        rt,
        &pct_str,
        RectF::new(rect.right - 42.0, rect.top, rect.right - 12.0, rect.bottom),
        12.0,
        true,
        color_rgba(255, 255, 255, 0.92 * ca),
        ALIGN_RIGHT,
        true,
    );
}

fn draw_device_alert(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let Some(alert) = &v.active_device_alert else {
        return;
    };
    if alert.kind == DeviceAlertKind::WellnessReminder {
        let bot_state = make_bot_state(settings, v, true);
        draw_pastel_bot(rt, ctx, rect.left + 32.0, rect.mid_y() + 2.0, 1.15, bot_state);

        ctx.draw_text(
            rt,
            &alert.title,
            RectF::new(rect.left + 64.0, rect.top + 12.0, rect.right - 16.0, rect.top + 32.0),
            13.5,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(
            rt,
            &alert.subtitle,
            RectF::new(rect.left + 64.0, rect.top + 30.0, rect.right - 16.0, rect.top + 47.0),
            11.5,
            false,
            color_rgba(152, 152, 157, ca),
            ALIGN_LEFT,
            false,
        );

        let done_r = RectF::new(rect.left + 64.0, rect.bottom - 30.0, rect.left + 150.0, rect.bottom - 8.0);
        let snooze_r = RectF::new(done_r.right + 8.0, rect.bottom - 30.0, done_r.right + 96.0, rect.bottom - 8.0);
        hits.wellness_done = done_r;
        hits.wellness_snooze = snooze_r;

        fill_rounded_rect(rt, done_r, 11.0, color_rgba(48, 209, 88, 0.22 * ca));
        ctx.draw_text(rt, "Selesai", done_r, 11.5, true, color_rgba(48, 209, 88, ca), ALIGN_CENTER, false);

        fill_rounded_rect(rt, snooze_r, 11.0, color_rgba(44, 44, 46, ca));
        ctx.draw_text(rt, "Tunda 15m", snooze_r, 11.5, false, color_rgba(229, 229, 234, ca), ALIGN_CENTER, false);
        return;
    }

    // Standard compact 320x48 device alert (Bluetooth / Charger / Battery)
    let badge = RectF::new(rect.left + 10.0, rect.mid_y() - 14.0, rect.left + 38.0, rect.mid_y() + 14.0);
    fill_rounded_rect(rt, badge, 14.0, color_hex(&alert.accent_hex, 0.22 * ca));
    let glyph = match alert.kind {
        DeviceAlertKind::BluetoothConnected | DeviceAlertKind::BluetoothDisconnected => "\u{E702}",
        DeviceAlertKind::ChargerConnected | DeviceAlertKind::BatteryFull => "\u{E83E}",
        DeviceAlertKind::BatteryLow => "\u{E850}",
        DeviceAlertKind::VpnConnected => "\u{E72E}",
        DeviceAlertKind::VpnDisconnected => "\u{E785}",
        DeviceAlertKind::SystemGuard => "\u{E9D9}",
        _ => "\u{E83F}",
    };
    ctx.draw_glyph(rt, glyph, badge, 14.5, color_hex(&alert.accent_hex, ca));

    ctx.draw_text(
        rt,
        &alert.title,
        RectF::new(badge.right + 10.0, rect.top + 6.0, rect.right - 64.0, rect.top + 25.0),
        13.0,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        &alert.subtitle,
        RectF::new(badge.right + 10.0, rect.top + 24.0, rect.right - 64.0, rect.top + 41.0),
        11.0,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        false,
    );

    if let Some(pct) = alert.battery_percent {
        let p_rect = RectF::new(rect.right - 56.0, rect.mid_y() - 11.0, rect.right - 12.0, rect.mid_y() + 11.0);
        fill_rounded_rect(rt, p_rect, 11.0, color_rgba(28, 28, 30, ca));
        ctx.draw_text(
            rt,
            &format!("{}%", pct),
            p_rect,
            11.5,
            true,
            color_hex(&alert.accent_hex, ca),
            ALIGN_CENTER,
            true,
        );
    }
}

fn draw_command_bar(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let accent_hex = &settings.palette().accent_hex;
    let search_r = RectF::new(rect.left + 16.0, rect.top + 16.0, rect.right - 16.0, rect.top + 52.0);
    hits.cmd_input_box = search_r;
    draw_text_input_pill(
        rt,
        ctx,
        search_r,
        &v.cmd_input,
        "Cari aplikasi, hitung (2+3*4), 'todo …', 'vol 70'…",
        accent_hex,
        v.now_ms,
        ca,
    );

    let mut y = search_r.bottom + 10.0;
    for (idx, item) in v.cmd_results.iter().take(4).enumerate() {
        let row_r = RectF::new(rect.left + 14.0, y, rect.right - 14.0, y + 38.0);
        hits.cmd_rows.push((idx, row_r));
        let selected = idx == v.cmd_selected;
        if selected {
            fill_rounded_rect(rt, row_r, 12.0, color_rgba(44, 44, 46, 0.95 * ca));
        }

        let badge_r = RectF::new(row_r.right - 64.0, row_r.mid_y() - 9.5, row_r.right - 10.0, row_r.mid_y() + 9.5);
        fill_rounded_rect(
            rt,
            badge_r,
            9.5,
            if selected {
                color_hex(accent_hex, 0.28 * ca)
            } else {
                color_rgba(28, 28, 30, ca)
            },
        );
        ctx.draw_text(
            rt,
            &item.badge,
            badge_r,
            9.5,
            true,
            if selected {
                color_hex(accent_hex, ca)
            } else {
                color_rgba(152, 152, 157, ca)
            },
            ALIGN_CENTER,
            false,
        );

        ctx.draw_text(
            rt,
            &item.title,
            RectF::new(row_r.left + 12.0, row_r.top + 3.0, badge_r.left - 8.0, row_r.top + 20.0),
            12.5,
            true,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            false,
        );
        ctx.draw_text(
            rt,
            &item.subtitle,
            RectF::new(row_r.left + 12.0, row_r.top + 20.0, badge_r.left - 8.0, row_r.bottom - 2.0),
            10.5,
            false,
            color_rgba(152, 152, 157, ca),
            ALIGN_LEFT,
            false,
        );
        y += 40.0;
    }
}

fn draw_agent_approval(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    v: &NotchViewState,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let Some(req) = &v.active_approval else {
        return;
    };
    let badge = RectF::new(rect.left + 16.0, rect.top + 16.0, rect.left + 44.0, rect.top + 44.0);
    fill_rounded_rect(rt, badge, 14.0, color_rgba(191, 90, 242, 0.25 * ca));
    ctx.draw_glyph(rt, "\u{E756}", badge, 14.5, color_rgba(191, 90, 242, ca));

    ctx.draw_text(
        rt,
        &format!("{} · Izin {}", req.agent_name, req.tool_name),
        RectF::new(badge.right + 10.0, rect.top + 14.0, rect.right - 16.0, rect.top + 32.0),
        13.5,
        true,
        color_rgba(255, 255, 255, ca),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        &req.cwd,
        RectF::new(badge.right + 10.0, rect.top + 31.0, rect.right - 16.0, rect.top + 45.0),
        10.5,
        false,
        color_rgba(152, 152, 157, ca),
        ALIGN_LEFT,
        false,
    );

    // Command preview card (#1C1C1E)
    let cmd_box = RectF::new(rect.left + 16.0, rect.top + 54.0, rect.right - 16.0, rect.top + 114.0);
    fill_rounded_rect(rt, cmd_box, 12.0, color_rgba(28, 28, 30, ca));
    stroke_rounded_rect(rt, cmd_box, 12.0, 1.0, color_rgba(255, 255, 255, 0.06 * ca));
    ctx.draw_text_wrapped(
        rt,
        &req.command_preview,
        cmd_box.inflate(-10.0, -8.0),
        12.0,
        false,
        color_rgba(242, 242, 247, ca),
    );

    // Action buttons row
    let btn_y = rect.top + 126.0;
    let btn_w = (rect.width() - 48.0) / 3.0;
    let r_allow = RectF::new(rect.left + 16.0, btn_y, rect.left + 16.0 + btn_w, btn_y + 34.0);
    let r_always = RectF::new(r_allow.right + 8.0, btn_y, r_allow.right + 8.0 + btn_w, btn_y + 34.0);
    let r_deny = RectF::new(r_always.right + 8.0, btn_y, rect.right - 16.0, btn_y + 34.0);
    hits.approval_allow = r_allow;
    hits.approval_always = r_always;
    hits.approval_deny = r_deny;

    let lang = settings.language;
    fill_rounded_rect(rt, r_allow, 12.0, color_rgba(48, 209, 88, 0.24 * ca));
    ctx.draw_text(rt, lang.tr("Izinkan", "Allow"), r_allow, 12.5, true, color_rgba(48, 209, 88, ca), ALIGN_CENTER, false);

    fill_rounded_rect(rt, r_always, 12.0, color_rgba(10, 132, 255, 0.24 * ca));
    ctx.draw_text(rt, lang.tr("Selalu Sesi Ini", "Always (Session)"), r_always, 11.8, true, color_rgba(10, 132, 255, ca), ALIGN_CENTER, false);

    fill_rounded_rect(rt, r_deny, 12.0, color_rgba(255, 69, 58, 0.22 * ca));
    ctx.draw_text(rt, lang.tr("Tolak", "Deny"), r_deny, 12.5, true, color_rgba(255, 69, 58, ca), ALIGN_CENTER, false);

    // Timeout bar
    let bar_w = (rect.width() - 32.0) * req.progress.clamp(0.0, 1.0);
    fill_rounded_rect(
        rt,
        RectF::new(rect.left + 16.0, rect.bottom - 12.0, rect.left + 16.0 + bar_w, rect.bottom - 8.5),
        1.75,
        color_rgba(191, 90, 242, 0.85 * ca),
    );
}

fn draw_panel_tab_bar(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    settings: &AppSettings,
    current: IslandSurface,
    ca: f32,
    hits: &mut NotchHitMap,
) {
    let active_mode = match current {
        IslandSurface::MediaPanel => 1,
        IslandSurface::HardwarePanel => 2,
        IslandSurface::FocusTimerPanel => 3,
        IslandSurface::ShelfPanel => 4,
        IslandSurface::CalendarPanel => 5,
        IslandSurface::TrayPanel => 6,
        _ => 0,
    };
    let lang = settings.language;
    let tabs: &[(i32, &str, f32)] = &[
        (1, "Media", 52.0),
        (2, lang.tr("Sistem", "System"), 54.0),
        (3, lang.tr("Fokus", "Focus"), 50.0),
        (4, "Shelf", 48.0),
        (5, lang.tr("Kalender", "Calendar"), 66.0),
        (6, "Tray", 46.0),
    ];

    let mut x = rect.left + 16.0;
    let y = rect.top + 10.0;
    for &(mode, label, w) in tabs {
        let tr = RectF::new(x, y, x + w, y + 22.0);
        hits.panel_tabs.push((mode, tr));
        if mode == active_mode {
            fill_rounded_rect(rt, tr, 11.0, color_rgba(44, 44, 46, ca));
            ctx.draw_text(rt, label, tr, 11.5, true, color_rgba(255, 255, 255, ca), ALIGN_CENTER, false);
        } else {
            ctx.draw_text(rt, label, tr, 11.5, false, color_rgba(152, 152, 157, ca), ALIGN_CENTER, false);
        }
        x += w + 4.0;
    }

    let close_r = RectF::new(rect.right - 34.0, y, rect.right - 12.0, y + 22.0);
    hits.close_btn = close_r;
    fill_rounded_rect(rt, close_r, 11.0, color_rgba(28, 28, 30, ca));
    ctx.draw_text(rt, "×", close_r, 13.0, true, color_rgba(152, 152, 157, ca), ALIGN_CENTER, false);

    draw_line(
        rt,
        rect.left + 16.0,
        rect.top + 37.0,
        rect.right - 16.0,
        rect.top + 37.0,
        1.0,
        color_rgba(255, 255, 255, 0.08 * ca),
        None,
    );
}

/// Shared custom text input pill with focus ring, select-all highlight, and blinking caret.
pub fn draw_text_input_pill(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    input: &TextInputState,
    placeholder: &str,
    accent_hex: &str,
    now_ms: i64,
    ca: f32,
) {
    let r = rect.height() * 0.5;
    fill_rounded_rect(rt, rect, r, color_rgba(44, 44, 46, 0.96 * ca));
    if input.focused {
        stroke_rounded_rect(rt, rect, r, 1.25, color_hex(accent_hex, 0.85 * ca));
    }
    let text_rect = RectF::new(rect.left + 14.0, rect.top, rect.right - 14.0, rect.bottom);

    if input.text.is_empty() {
        ctx.draw_text(
            rt,
            placeholder,
            text_rect,
            12.0,
            false,
            color_rgba(142, 142, 147, ca),
            ALIGN_LEFT,
            false,
        );
    } else {
        if input.select_all {
            let sel_w = ctx.measure_text_width(&input.text, 12.5, false).min(text_rect.width());
            fill_rounded_rect(
                rt,
                RectF::new(text_rect.left - 1.0, rect.mid_y() - 9.0, text_rect.left + sel_w + 2.0, rect.mid_y() + 9.0),
                4.0,
                color_hex(accent_hex, 0.42 * ca),
            );
        }
        ctx.draw_text(
            rt,
            &input.text,
            text_rect,
            12.5,
            false,
            color_rgba(255, 255, 255, ca),
            ALIGN_LEFT,
            false,
        );
    }

    if input.caret_visible(now_ms) {
        let cx = (text_rect.left + ctx.measure_text_width(input.text_before_cursor(), 12.5, false))
            .min(text_rect.right);
        draw_line(
            rt,
            cx,
            rect.mid_y() - 8.0,
            cx,
            rect.mid_y() + 8.0,
            1.5,
            color_hex(accent_hex, ca),
            None,
        );
    }
}
