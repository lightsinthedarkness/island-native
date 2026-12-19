use island_core::command_palette::{evaluate_commands, DockAppItem};
use island_core::fft::build_qr_matrix;
use island_core::parsers::create_wellness_reminder;
use island_core::settings::AppSettings;
use island_core::state_machine::{
    DeviceAlertEvent, DeviceAlertKind, DynamicIslandStateMachine, HudEvent, HudKind, IslandSurface,
    NotificationItem,
};
use island_core::{ClipboardEntry, HardwareSnapshot, MediaSnapshot, ShelfFileItem, TodoItem, WeatherSnapshot};
use island_core::scene::LOFI4_SCENE;
use island_win::bg_anim_draw::{
    draw_aquarium_anim, draw_cat_sleep_anim, draw_lofi_blinds_and_clock_anim,
    draw_lofi_cat_center_anim, draw_lofi_cat_right_anim, draw_lofi_keyboard_glow_anim,
    draw_lofi_lamp_glow_anim, draw_oscilloscope_anim,
};
use island_win::d2d::D2dContext;
use island_core::launcher_index::{search_launcher, IndexedApp};
use island_core::theme::CustomTheme;
use island_core::tiling::TileLayout;
use island_win::dock_draw::{
    draw_dock_frame, DockIconEntry, DockViewState, DOCK_CANVAS_H_DIP, DOCK_CANVAS_W_DIP,
};
use island_core::desktop_notes::{DesktopNoteCategory, DesktopNoteItem};
use island_win::launcher_draw::{draw_launcher_frame, LauncherViewState, LAUNCHER_H_DIP, LAUNCHER_W_DIP};
use island_win::services::wallpaper::{
    generate_atelier_wallpaper_png, render_sleep_sanctuary_wallpaper_png,
    upscale_pixel_art_wallpaper,
};
use island_win::widget_draw::{
    draw_desktop_notes_frame, draw_desktop_widget_frame, DesktopNotesView, DesktopWidgetView,
    NOTES_COMPACT_H_DIP, NOTES_COMPACT_W_DIP, NOTES_H_DIP, NOTES_W_DIP, WIDGET_H_DIP, WIDGET_W_DIP,
};
use island_win::notch_draw::{
    draw_notch_frame, AgentApprovalView, LocalQrView, NotchViewState, TrayIconView,
};
use island_win::services::launcher::extract_exe_icon_png;
use island_win::services::td_ipc::TdStatusSnapshot;
use island_win::settings_draw::{
    draw_settings_frame, draw_tg_login_frame, TgLoginViewState, SETTINGS_H_DIP, SETTINGS_W_DIP,
    TG_LOGIN_H_DIP, TG_LOGIN_W_DIP,
};
use island_win::system::init_ui_thread_environment;
use island_win::text_input::TextInputState;
use std::path::Path;

pub fn run_all_surface_renders(out_dir: &Path) -> i32 {
    init_ui_thread_environment();
    let Ok(d2d) = D2dContext::new() else {
        return 1;
    };
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();

    let render = |name: &str, cw: u32, ch: u32, s: &AppSettings, v: &NotchViewState| -> bool {
        d2d.render_to_png(&out_dir.join(name), cw, ch, 2.0, |rt, ctx| {
            let _ = draw_notch_frame(rt, ctx, cw as f32, s, v);
        })
        .is_ok()
    };

    let base_view = || NotchViewState {
        content_alpha: 1.0,
        clock_text: "03:12".into(),
        battery_percent: 84,
        is_charging: true,
        has_battery: true,
        weather_temp_text: "29°".into(),
        weather: WeatherSnapshot {
            available: true,
            temp_c: 29.0,
            condition: "Cerah Berawan".into(),
            city: "Jakarta".into(),
            fetched_at_ms: 1000,
        },
        hardware: HardwareSnapshot {
            cpu_load: 24.0,
            cpu_temp: Some(54.0),
            gpu_load: 18.0,
            gpu_temp: Some(48.0),
            ram_used_gb: 11.4,
            ram_total_gb: 15.4,
            disk_free_gb: 9.3,
            disk_total_gb: 237.0,
            battery_percent: 84,
            is_charging: true,
            has_battery: true,
            wifi_online: true,
            vpn: island_core::VpnStatusSnapshot {
                globalprotect_up: true,
                tailscale_up: true,
                other_vpn_name: None,
            },
            top_processes: vec![
                island_core::ProcessRamItem {
                    pid: 1001,
                    name: "brave".into(),
                    instance_count: 28,
                    ram_mb: 3076,
                    protected: false,
                },
                island_core::ProcessRamItem {
                    pid: 1002,
                    name: "DeepSeek Harness".into(),
                    instance_count: 10,
                    ram_mb: 1655,
                    protected: false,
                },
                island_core::ProcessRamItem {
                    pid: 1003,
                    name: "svchost".into(),
                    instance_count: 83,
                    ram_mb: 1475,
                    protected: true,
                },
                island_core::ProcessRamItem {
                    pid: 1004,
                    name: "Antigravity".into(),
                    instance_count: 10,
                    ram_mb: 1330,
                    protected: false,
                },
            ],
            clock_text: "03:12".into(),
        },
        media: MediaSnapshot {
            is_active: true,
            is_playing: true,
            title: "Starboy (feat. Daft Punk)".into(),
            artist: "The Weeknd".into(),
            source_app: "Brave".into(),
            position_sec: 86.0,
            duration_sec: 230.0,
            thumbnail_bytes: None,
            timeline_updated_ms: 0,
        },
        media_accent_hex: "#FF375F".into(),
        current_lyric: "I'm a motherfuckin' starboy…".into(),
        is_music_playing: true,
        ..NotchViewState::default()
    };

    let mut ok = true;

    // 1. Tucked
    sm.tuck();
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::Tucked;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.is_music_playing = false;
    ok &= render("v3-01-tucked.png", 320, 48, &settings, &v);

    // 2. Tucked Privacy
    v.is_cam_active = true;
    v.is_mic_active = true;
    v.is_music_playing = true;
    ok &= render("v3-02-tucked-privacy.png", 320, 48, &settings, &v);

    // 3. Idle
    sm.untuck(1000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::Idle;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.is_music_playing = false;
    ok &= render("v3-03-idle.png", 340, 84, &settings, &v);

    // 4. BotOnlyIdle
    let mut s_bot = settings.clone();
    s_bot.bot_only_idle = true;
    let sh = sm.compute_shape(&s_bot);
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    ok &= render("v3-04-bot-only-idle.png", 200, 84, &s_bot, &v);

    // 5. HoverPeek
    sm.set_hovered(true, 1100);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::HoverPeek;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    ok &= render("v3-05-hover-peek.png", 380, 92, &settings, &v);
    sm.set_hovered(false, 1200);

    // 6. MediaPill + Split Live Activity
    sm.set_media_active(true);
    sm.set_timer_active(true);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::MediaPill;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.show_split_pill = sh.show_split_pill;
    ok &= render("v3-06-media-pill-split.png", 440, 84, &settings, &v);
    sm.set_timer_active(false);

    // 7. AgentPill + Split
    sm.set_agent_active(true);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::AgentPill;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.show_split_pill = sh.show_split_pill;
    v.is_agent_active = true;
    v.agent_summary = "Claude Code · cargo test --workspace".into();
    ok &= render("v3-07-agent-pill.png", 450, 84, &settings, &v);
    sm.set_agent_active(false);

    // 8. NotifCompact + Split
    let chat_notif = NotificationItem {
        id: "n1".into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: "Rina".into(),
        message: "mabar ntar malam? lagi nungguin di lobby nih".into(),
        timestamp_unix_ms: 1000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id: 101,
    };
    sm.push_notification(chat_notif.clone(), 2000);
    sm.tick(6500, &settings, false);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::NotifCompact;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.show_split_pill = sh.show_split_pill;
    v.active_notification = Some(chat_notif.clone());
    ok &= render("v3-08-notif-compact.png", 440, 84, &settings, &v);

    // 9. NotifExpanded (General — Calendar/System)
    let gen_notif = NotificationItem {
        id: "n2".into(),
        app_name: "Windows Security".into(),
        primary_app_id: "Windows.SystemToast.SecurityCenter".into(),
        sender: "Pemindaian Cepat Selesai".into(),
        message: "Tidak ditemukan ancaman pada perangkat Anda. Perlindungan aktif.".into(),
        timestamp_unix_ms: 2000,
        is_chat: false,
        accent_hex: "#0A84FF".into(),
        chat_id: 0,
    };
    sm.push_notification(gen_notif.clone(), 7000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::NotifExpanded;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_notification = Some(gen_notif);
    v.notif_progress = 0.72;
    ok &= render("v3-09-notif-general.png", 520, 146, &settings, &v);

    // 10. NotifExpanded (Chat Telegram with inline reply + caret)
    sm.push_notification(chat_notif.clone(), 8000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::NotifExpanded;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_notification = Some(chat_notif);
    v.reply_input.set_text("Otw bentar lagi!", 0);
    v.reply_input.focus(0);
    v.notif_progress = 0.85;
    ok &= render("v3-10-notif-chat-telegram.png", 520, 198, &settings, &v);

    // 11. NotifExpanded (Universal Quick Reply — WhatsApp)
    let wa_notif = NotificationItem {
        id: "n3".into(),
        app_name: "WhatsApp".into(),
        primary_app_id: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into(),
        sender: "Budi".into(),
        message: "Dokumen desain v3 sudah aman, lanjut review besok pagi ya".into(),
        timestamp_unix_ms: 3000,
        is_chat: true,
        accent_hex: "#30D158".into(),
        chat_id: 0,
    };
    v.active_notification = Some(wa_notif);
    v.reply_input = TextInputState::default();
    ok &= render("v3-11-notif-universal-whatsapp.png", 520, 198, &settings, &v);
    sm.dismiss_notification();

    // 12. SystemHud Volume
    let hud_v = HudEvent {
        kind: HudKind::Volume,
        value: 74,
        is_muted: false,
        label: "Volume".into(),
        timestamp_ms: 9000,
    };
    sm.push_hud(hud_v.clone(), 9000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::SystemHud;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_hud = Some(hud_v);
    ok &= render("v3-12-hud-volume.png", 340, 88, &settings, &v);

    // 13. SystemHud Brightness
    v.active_hud = Some(HudEvent {
        kind: HudKind::Brightness,
        value: 85,
        is_muted: false,
        label: "Kecerahan".into(),
        timestamp_ms: 9100,
    });
    ok &= render("v3-13-hud-brightness.png", 340, 88, &settings, &v);
    sm.tick(12_000, &settings, false);

    // 14. DeviceAlert Bluetooth
    let bt_ev = DeviceAlertEvent {
        kind: DeviceAlertKind::BluetoothConnected,
        title: "AirPods Pro".into(),
        subtitle: "Bluetooth Terhubung".into(),
        battery_percent: Some(92),
        accent_hex: "#38BDF8".into(),
        duration_seconds: 3.4,
        timestamp_ms: 13_000,
    };
    sm.push_device_alert(bt_ev.clone(), 13_000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::DeviceAlert;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_device_alert = Some(bt_ev);
    ok &= render("v3-14-alert-bluetooth.png", 400, 96, &settings, &v);

    // 15. DeviceAlert Charger
    v.active_device_alert = Some(DeviceAlertEvent {
        kind: DeviceAlertKind::ChargerConnected,
        title: "Mengisi Daya".into(),
        subtitle: "Baterai 84% · Charger terpasang".into(),
        battery_percent: Some(84),
        accent_hex: "#30D158".into(),
        duration_seconds: 3.2,
        timestamp_ms: 13_100,
    });
    ok &= render("v3-15-alert-charger.png", 400, 96, &settings, &v);

    // 16. DeviceAlert Wellness Reminder
    let well = create_wellness_reminder(13_200);
    sm.push_device_alert(well.clone(), 13_200);
    let sh = sm.compute_shape(&settings);
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_device_alert = Some(well);
    ok &= render("v3-16-alert-wellness.png", 480, 134, &settings, &v);
    sm.dismiss_device_alert(14_000);

    // 17. CommandBar
    sm.open_command_bar(15_000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::CommandBar;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.cmd_input.set_text("250 * 4 + 12", 0);
    v.cmd_input.focus(0);
    let apps = vec![DockAppItem {
        display_name: "Brave Browser".into(),
        exe_path: r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".into(),
        hwnd: 1,
        is_running: true,
        is_pinned: true,
        is_foreground: false,
    }];
    v.cmd_results = evaluate_commands(&v.cmd_input.text, &apps);
    ok &= render("v3-17-command-bar.png", 540, 290, &settings, &v);
    sm.close_command_bar(16_000);

    // 18. AgentApproval
    sm.set_approval_pending(true);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::AgentApproval;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.active_approval = Some(AgentApprovalView {
        agent_name: "Claude Code".into(),
        tool_name: "Bash".into(),
        command_preview: "cargo build --workspace --release && cargo test --workspace".into(),
        cwd: r"C:\workspace\islandnatif\v3".into(),
        progress: 0.78,
    });
    ok &= render("v3-18-agent-approval.png", 530, 240, &settings, &v);
    sm.set_approval_pending(false);

    // 19. MediaPanel
    sm.open_panel(1, 17_000);
    let sh = sm.compute_shape(&settings);
    let mut v = base_view();
    v.surface = IslandSurface::MediaPanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    ok &= render("v3-19-panel-media.png", 520, 260, &settings, &v);

    // 20. HardwarePanel (Control Center — RAM / Audio App / AI Agents + Virtual Desktops)
    sm.open_panel(2, 18_000);
    let sh = sm.compute_shape(&settings);
    v.surface = IslandSurface::HardwarePanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.virtual_desktops = island_core::VirtualDesktopSnapshot {
        current_idx: 0,
        count: 3,
    };
    v.app_audio_sessions = vec![
        island_core::AppAudioSession {
            pid: 2001,
            name: "Brave".into(),
            volume_percent: 78,
            is_muted: false,
            is_active: true,
        },
        island_core::AppAudioSession {
            pid: 2002,
            name: "Zoom".into(),
            volume_percent: 100,
            is_muted: false,
            is_active: true,
        },
        island_core::AppAudioSession {
            pid: 2003,
            name: "MuMuPlayer".into(),
            volume_percent: 45,
            is_muted: true,
            is_active: false,
        },
    ];
    v.agent_sessions = vec![
        island_core::AgentSessionItem {
            id: "pipe:claude".into(),
            name: "Claude Code".into(),
            summary: "Running cargo test --workspace".into(),
            state: island_core::AgentRunState::Running,
            hwnd: 101,
            updated_ms: 1000,
        },
        island_core::AgentSessionItem {
            id: "win:202".into(),
            name: "Antigravity".into(),
            summary: "islandnatif — Fase 3".into(),
            state: island_core::AgentRunState::Idle,
            hwnd: 202,
            updated_ms: 900,
        },
        island_core::AgentSessionItem {
            id: "win:303".into(),
            name: "DeepSeek Harness".into(),
            summary: "Audit pipeline".into(),
            state: island_core::AgentRunState::Done,
            hwnd: 303,
            updated_ms: 800,
        },
    ];
    v.hw_sub_tab = 0;
    ok &= render("v3-20-panel-hardware.png", 530, 392, &settings, &v);
    v.hw_sub_tab = 1;
    ok &= render("v3-20b-panel-hardware-audio.png", 530, 392, &settings, &v);
    v.hw_sub_tab = 2;
    ok &= render("v3-20c-panel-hardware-agents.png", 530, 392, &settings, &v);
    v.hw_sub_tab = 0;

    // 21. FocusTimerPanel
    sm.open_panel(3, 19_000);
    let sh = sm.compute_shape(&settings);
    v.surface = IslandSurface::FocusTimerPanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.is_focus_running = true;
    v.focus_remain_sec = 1142;
    v.focus_total_sec = 1500;
    ok &= render("v3-21-panel-focus.png", 520, 250, &settings, &v);

    // 22. ShelfPanel (Files)
    sm.open_panel(4, 20_000);
    let sh = sm.compute_shape(&settings);
    v.surface = IslandSurface::ShelfPanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.shelf_files = vec![
        ShelfFileItem {
            full_path: r"C:\Docs\Laporan-Q4.pdf".into(),
            file_name: "Laporan-Q4.pdf".into(),
            extension: "PDF".into(),
            size_text: "2.4 MB".into(),
        },
        ShelfFileItem {
            full_path: r"C:\Docs\mockup-v3.png".into(),
            file_name: "mockup-v3.png".into(),
            extension: "PNG".into(),
            size_text: "480 KB".into(),
        },
    ];
    v.clipboard_items = vec![
        ClipboardEntry {
            text: "cargo build --workspace --release".into(),
            copied_at: "03:10".into(),
            is_pinned: true,
            ..Default::default()
        },
        ClipboardEntry {
            text: "Gambar 1920×1080 · 03:08".into(),
            copied_at: "03:08".into(),
            is_pinned: false,
            is_image: true,
            image_path: None,
            image_w: 1920,
            image_h: 1080,
        },
        ClipboardEntry {
            text: "https://github.com/rust-lang/rust".into(),
            copied_at: "03:05".into(),
            is_pinned: false,
            ..Default::default()
        },
    ];
    ok &= render("v3-22-panel-shelf-files.png", 520, 316, &settings, &v);

    // 23. ShelfPanel (AirDrop QR)
    if let Some((qsz, qbits)) = build_qr_matrix("http://192.168.1.12:49152/Laporan-Q4.pdf") {
        v.active_qr = Some(LocalQrView {
            file_name: "Laporan-Q4.pdf".into(),
            url: "http://192.168.1.12:49152/Laporan-Q4.pdf".into(),
            size: qsz,
            modules: qbits,
        });
        ok &= render("v3-23-panel-shelf-qr.png", 520, 316, &settings, &v);
        v.active_qr = None;
    }

    // 24. ShelfPanel (Pinned Clipboard)
    v.shelf_show_clipboard = true;
    ok &= render("v3-24-panel-shelf-clipboard.png", 520, 316, &settings, &v);
    v.shelf_show_clipboard = false;

    // 25. CalendarPanel (2-column Calendar + Weather + To-Do)
    sm.open_panel(5, 21_000);
    let sh = sm.compute_shape(&settings);
    v.surface = IslandSurface::CalendarPanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.todos = vec![
        TodoItem {
            id: "1".into(),
            text: "Migrasi IslandNative ke Rust".into(),
            done: true,
            created_at: "02:40".into(),
        },
        TodoItem {
            id: "2".into(),
            text: "Verifikasi 26 PNG Dynamic Island".into(),
            done: false,
            created_at: "03:10".into(),
        },
        TodoItem {
            id: "3".into(),
            text: "Review macOS Dock magnification".into(),
            done: false,
            created_at: "03:12".into(),
        },
    ];
    ok &= render("v3-25-panel-calendar.png", 530, 320, &settings, &v);

    // 26. TrayPanel (Notifications & Tray Icons)
    sm.open_panel(6, 22_000);
    let sh = sm.compute_shape(&settings);
    v.surface = IslandSurface::TrayPanel;
    v.width = sh.width;
    v.height = sh.height;
    v.radius = sh.radius;
    v.unread_inbox = vec![island_core::state_machine::UnreadChatEntry {
        item: NotificationItem {
            id: "u1".into(),
            app_name: "Telegram".into(),
            primary_app_id: "Telegram".into(),
            sender: "Tim Ops".into(),
            message: "Deploy selesai, semua layanan normal".into(),
            timestamp_unix_ms: 3000,
            is_chat: true,
            accent_hex: "#38BDF8".into(),
            chat_id: 202,
        },
        unread_count: 14,
        history: Vec::new(),
    }];
    v.unread_chat_count = 14;
    v.notif_history = vec![
        NotificationItem {
            id: "h1".into(),
            app_name: "Telegram".into(),
            primary_app_id: "Telegram".into(),
            sender: "Rina".into(),
            message: "mabar ntar malam? lagi nungguin di lobby nih".into(),
            timestamp_unix_ms: 1000,
            is_chat: true,
            accent_hex: "#38BDF8".into(),
            chat_id: 101,
        },
        NotificationItem {
            id: "h2".into(),
            app_name: "WhatsApp".into(),
            primary_app_id: "WhatsApp".into(),
            sender: "Budi".into(),
            message: "Dokumen desain v3 sudah aman".into(),
            timestamp_unix_ms: 2000,
            is_chat: true,
            accent_hex: "#30D158".into(),
            chat_id: 0,
        },
    ];
    v.tray_icons = vec![
        TrayIconView { name: "Tailscale".into(), tooltip: "Tailscale".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
        TrayIconView { name: "Telegram".into(), tooltip: "Telegram".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
        TrayIconView { name: "ESET".into(), tooltip: "ESET".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
        TrayIconView { name: "Security".into(), tooltip: "Windows Security".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
        TrayIconView { name: "Brave".into(), tooltip: "Brave".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
        TrayIconView { name: "AMD".into(), tooltip: "AMD Software".into(), exe_path: "".into(), hwnd: 0, icon_png: None },
    ];
    v.tray_status = "6 ikon tray aktif · klik kiri buka, klik kanan menu".into();
    ok &= render("v3-26-panel-tray-notifs.png", 530, 280, &settings, &v);
    v.tray_show_icons = true;
    ok &= render("v3-27-panel-tray-icons.png", 530, 280, &settings, &v);

    // 28-30. macOS Sequoia Glass Dock (Normal, Magnified + Tooltip, Peek Micro-Edge)
    let sample_apps = vec![
        DockIconEntry {
            title: "Explorer".into(),
            exe_path: r"C:\Windows\explorer.exe".into(),
            hwnd: 1,
            is_running: true,
            is_pinned: true,
            is_foreground: false,
            icon_png: extract_exe_icon_png(r"C:\Windows\explorer.exe"),
        },
        DockIconEntry {
            title: "Brave Browser".into(),
            exe_path: r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".into(),
            hwnd: 2,
            is_running: true,
            is_pinned: true,
            is_foreground: false,
            icon_png: extract_exe_icon_png(
                r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
            ),
        },
        DockIconEntry {
            title: "Visual Studio Code".into(),
            exe_path: "".into(),
            hwnd: 3,
            is_running: true,
            is_pinned: true,
            is_foreground: true,
            icon_png: None,
        },
        DockIconEntry {
            title: "Telegram".into(),
            exe_path: "".into(),
            hwnd: 4,
            is_running: true,
            is_pinned: true,
            is_foreground: false,
            icon_png: None,
        },
        DockIconEntry {
            title: "Windows Terminal".into(),
            exe_path: r"C:\Windows\System32\cmd.exe".into(),
            hwnd: 5,
            is_running: true,
            is_pinned: false,
            is_foreground: false,
            icon_png: extract_exe_icon_png(r"C:\Windows\System32\cmd.exe"),
        },
        DockIconEntry {
            title: "Notepad".into(),
            exe_path: r"C:\Windows\System32\notepad.exe".into(),
            hwnd: 6,
            is_running: true,
            is_pinned: false,
            is_foreground: false,
            icon_png: extract_exe_icon_png(r"C:\Windows\System32\notepad.exe"),
        },
        DockIconEntry {
            title: "Spotify".into(),
            exe_path: "".into(),
            hwnd: 7,
            is_running: true,
            is_pinned: false,
            is_foreground: false,
            icon_png: None,
        },
    ];

    let mut dv = DockViewState {
        apps: sample_apps,
        cursor_x_dip: None,
        hovered_idx: None,
        slide_dip: 0.0,
        opacity: 1.0,
        is_peek_hidden: false,
        wifi_online: true,
        vpn_badge: "GP+TS".into(),
        desktop_idx: 0,
        desktop_count: 3,
        battery_percent: 84,
        is_charging: true,
        has_battery: true,
        clock_text: "03:12".into(),
    };
    let render_dock = |name: &str, d: &DockViewState| -> bool {
        d2d.render_to_png(
            &out_dir.join(name),
            DOCK_CANVAS_W_DIP,
            DOCK_CANVAS_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_dock_frame(
                    rt,
                    ctx,
                    DOCK_CANVAS_W_DIP as f32,
                    DOCK_CANVAS_H_DIP as f32,
                    &settings,
                    d,
                );
            },
        )
        .is_ok()
    };

    ok &= render_dock("v3-28-dock-normal.png", &dv);

    // Magnified state hovering Visual Studio Code (icon #2)
    dv.cursor_x_dip = Some(330.0);
    dv.hovered_idx = Some(2);
    ok &= render_dock("v3-29-dock-magnified.png", &dv);

    // Peek micro-edge state
    dv.cursor_x_dip = None;
    dv.hovered_idx = None;
    dv.is_peek_hidden = true;
    dv.opacity = 1.0;
    ok &= render_dock("v3-30-dock-peek.png", &dv);

    // 31. Mica Dark Settings Window
    let sample_td = TdStatusSnapshot {
        state: "authorizationStateReady".into(),
        status: "siap (terhubung)".into(),
        ready: true,
        api_id: 29481022,
        api_hash: "preview-only-placeholder".into(),
        phone: "+6281234567890".into(),
        qr_link: "tg://login?demo=preview-only".into(),
    };
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-31-settings-window.png"),
            SETTINGS_W_DIP,
            SETTINGS_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_settings_frame(
                    rt,
                    ctx,
                    SETTINGS_W_DIP as f32,
                    SETTINGS_H_DIP as f32,
                    &settings,
                    0,
                    &sample_td,
                );
            },
        )
        .is_ok();

    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-31b-settings-tiling.png"),
            SETTINGS_W_DIP,
            SETTINGS_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_settings_frame(
                    rt,
                    ctx,
                    SETTINGS_W_DIP as f32,
                    SETTINGS_H_DIP as f32,
                    &settings,
                    3,
                    &sample_td,
                );
            },
        )
        .is_ok();

    // 32. Telegram TDLib Login Window (with live QR code)
    let mut tg_view = TgLoginViewState {
        status: TdStatusSnapshot {
            state: "authorizationStateWaitOtherDeviceConfirmation".into(),
            status: "Scan QR di HP: Telegram → Pengaturan → Perangkat → Tautkan".into(),
            ready: false,
            api_id: 29481022,
            api_hash: "preview-only-placeholder".into(),
            phone: "+6281234567890".into(),
            qr_link: "tg://login?demo=preview-only".into(),
        },
        now_ms: 0,
        ..Default::default()
    };
    tg_view.api_id.set_text("29481022", 0);
    tg_view.api_hash.set_text("preview-only-placeholder", 0);
    tg_view.phone.set_text("+6281234567890", 0);
    tg_view.code.focus(0);
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-32-tg-login-window.png"),
            TG_LOGIN_W_DIP,
            TG_LOGIN_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_tg_login_frame(
                    rt,
                    ctx,
                    TG_LOGIN_W_DIP as f32,
                    TG_LOGIN_H_DIP as f32,
                    &settings.palette().accent_hex,
                    &tg_view,
                );
            },
        )
        .is_ok();

    // 33. Atelier Lens — Original Split-Pane Obsidian Editorial App Launcher
    let sample_apps = vec![
        IndexedApp {
            name: "Visual Studio Code".into(),
            target_path: "code".into(),
            subtitle: "Code Editor".into(),
            icon_png: None,
        },
        IndexedApp {
            name: "Brave Browser".into(),
            target_path: "brave".into(),
            subtitle: "Web Browser".into(),
            icon_png: None,
        },
        IndexedApp {
            name: "Windows Terminal".into(),
            target_path: "wt".into(),
            subtitle: "Terminal & PowerShell".into(),
            icon_png: None,
        },
        IndexedApp {
            name: "Telegram Desktop".into(),
            target_path: "telegram".into(),
            subtitle: "Messaging".into(),
            icon_png: None,
        },
    ];
    let mut lv = LauncherViewState {
        filter_idx: 0,
        results: search_launcher("", &sample_apps, 0),
        selected: 0,
        now_ms: 0,
        tiling_enabled: true,
        tiling_layout: TileLayout::Bsp,
        theme: CustomTheme::obsidian_atelier(),
        accent_hex: "#38BDF8".into(),
        ..Default::default()
    };
    lv.input.focus(0);
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-33-atelier-lens.png"),
            LAUNCHER_W_DIP,
            LAUNCHER_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_launcher_frame(
                    rt,
                    ctx,
                    LAUNCHER_W_DIP as f32,
                    LAUNCHER_H_DIP as f32,
                    &lv,
                );
            },
        )
        .is_ok();

    // 33b. Atelier Lens — Whole-Drive Instant File Search + Quick Preview
    let sample_file_hits = vec![
        island_core::file_index::FileSearchHit {
            name: "main.rs".into(),
            full_path: r"C:\Users\Administrator\Projects\islandnatif\v3\src\main.rs".into(),
            parent_dir: r"C:\Users\Administrator\Projects\islandnatif\v3\src".into(),
            is_dir: false,
            size_bytes: 148_200,
            mtime_unix_sec: 1_700_000_000 - 300,
            score: 480,
        },
        island_core::file_index::FileSearchHit {
            name: "Laporan-Q4-2026.pdf".into(),
            full_path: r"C:\Users\Administrator\Documents\Laporan-Q4-2026.pdf".into(),
            parent_dir: r"C:\Users\Administrator\Documents".into(),
            is_dir: false,
            size_bytes: 2_450_000,
            mtime_unix_sec: 1_700_000_000 - 7_200,
            score: 420,
        },
        island_core::file_index::FileSearchHit {
            name: "islandnatif".into(),
            full_path: r"C:\Users\Administrator\Projects\islandnatif".into(),
            parent_dir: r"C:\Users\Administrator\Projects".into(),
            is_dir: true,
            size_bytes: 0,
            mtime_unix_sec: 1_700_000_000 - 600,
            score: 390,
        },
    ];
    let mut lvf = LauncherViewState {
        filter_idx: 1,
        results: island_core::launcher_index::search_launcher_v5(
            "f main",
            &sample_apps,
            &[],
            &[],
            &sample_file_hits,
            None,
            1_700_000_000,
            1,
        ),
        selected: 0,
        now_ms: 0,
        tiling_enabled: false,
        tiling_layout: TileLayout::Bsp,
        theme: CustomTheme::obsidian_atelier(),
        accent_hex: "#38BDF8".into(),
        file_status_badge: "184.2K file · 1.3 ms".into(),
        file_preview: Some(island_win::services::file_index_svc::FileQuickPreview {
            path: r"C:\Users\Administrator\Projects\islandnatif\v3\src\main.rs".into(),
            is_dir: false,
            meta_line: "RS · 145 KB · 5 mnt lalu".into(),
            parent_dir: r"C:\Users\Administrator\Projects\islandnatif\v3\src".into(),
            lines: vec![
                "fn main() {".into(),
                "    init_ui_thread_environment();".into(),
                "    let index = FileIndexHandle::default();".into(),
                "    index.trigger_rebuild();".into(),
                "    run_event_loop();".into(),
            ],
            image_bytes: None,
            image_dims: None,
        }),
        ..Default::default()
    };
    lvf.input.set_text("f main", 0);
    lvf.input.focus(0);
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-33b-atelier-lens-files.png"),
            LAUNCHER_W_DIP,
            LAUNCHER_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_launcher_frame(
                    rt,
                    ctx,
                    LAUNCHER_W_DIP as f32,
                    LAUNCHER_H_DIP as f32,
                    &lvf,
                );
            },
        )
        .is_ok();

    // 34. Atelier Canvas — Original Wallpaper-Layer Desktop Widgets (Hero Clock + Arc Gauges + Media)
    let wv = DesktopWidgetView {
        clock_text: "16:28".into(),
        date_text: "Sabtu, 5 Des".into(),
        weather: WeatherSnapshot {
            available: true,
            temp_c: 31.0,
            condition: "Cerah Berawan".into(),
            city: "Jakarta".into(),
            fetched_at_ms: 0,
        },
        hardware: HardwareSnapshot {
            cpu_load: 28.0,
            ram_used_gb: 8.6,
            ram_total_gb: 16.0,
            wifi_online: true,
            ..Default::default()
        },
        media: MediaSnapshot {
            is_active: true,
            is_playing: true,
            title: "Midnight City".into(),
            artist: "M83".into(),
            source_app: "Spotify".into(),
            ..Default::default()
        },
        tiling_enabled: true,
        tiling_layout: TileLayout::Bsp,
        managed_windows: 3,
        theme: CustomTheme::obsidian_atelier(),
        accent_hex: "#38BDF8".into(),
    };
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-34-atelier-canvas.png"),
            WIDGET_W_DIP,
            WIDGET_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_desktop_widget_frame(
                    rt,
                    ctx,
                    WIDGET_W_DIP as f32,
                    WIDGET_H_DIP as f32,
                    &wv,
                );
            },
        )
        .is_ok();

    // 35. Pixel Lab Separated Cards: PROGRAM (with real extracted icon + hover state), DOKUMEN, FOLDER & ARSIP
    let explorer_ico = extract_exe_icon_png(r"C:\Windows\explorer.exe");
    let notepad_ico = extract_exe_icon_png(r"C:\Windows\notepad.exe");
    let sample_notes = vec![
        DesktopNoteItem {
            name: "File Explorer".into(),
            full_path: r"C:\Windows\explorer.exe".into(),
            ext_label: "APP".into(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: explorer_ico,
        },
        DesktopNoteItem {
            name: "Notepad".into(),
            full_path: r"C:\Windows\notepad.exe".into(),
            ext_label: "APP".into(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: notepad_ico,
        },
        DesktopNoteItem {
            name: "Telegram Desktop".into(),
            full_path: r"C:\Users\Administrator\Desktop\Telegram.lnk".into(),
            ext_label: "APP".into(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "Discord".into(),
            full_path: r"C:\Users\Administrator\Desktop\Discord.lnk".into(),
            ext_label: "APP".into(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "Steam".into(),
            full_path: r"C:\Users\Administrator\Desktop\Steam.lnk".into(),
            ext_label: "APP".into(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "Kertas Kerja".into(),
            full_path: r"C:\Users\Administrator\Desktop\Kertas Kerja".into(),
            ext_label: "FOLDER".into(),
            category: DesktopNoteCategory::Folders,
            is_dir: true,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "Data Lawas Firefox".into(),
            full_path: r"C:\Users\Administrator\Desktop\Data Lawas Firefox".into(),
            ext_label: "FOLDER".into(),
            category: DesktopNoteCategory::Folders,
            is_dir: true,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "CV_Ritzky_Ramadhan.pdf".into(),
            full_path: r"C:\Users\Administrator\Desktop\CV_Ritzky_Ramadhan.pdf".into(),
            ext_label: "PDF".into(),
            category: DesktopNoteCategory::Files,
            is_dir: false,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "Data_NIPNAS_TIF.xlsx".into(),
            full_path: r"C:\Users\Administrator\Desktop\Data_NIPNAS_TIF.xlsx".into(),
            ext_label: "XLSX".into(),
            category: DesktopNoteCategory::Files,
            is_dir: false,
            icon_png: None,
        },
        DesktopNoteItem {
            name: "13.pem".into(),
            full_path: r"C:\Users\Administrator\Desktop\13.pem".into(),
            ext_label: "PEM".into(),
            category: DesktopNoteCategory::Files,
            is_dir: false,
            icon_png: None,
        },
    ];

    let nv_apps = DesktopNotesView {
        title: "PROGRAM".into(),
        items: sample_notes.clone(),
        category: DesktopNoteCategory::Apps,
        page: 0,
        page_size: 5,
        collapsed: false,
        hovered_row: Some(1),
        clean_desktop_icons: true,
        show_clean_toggle: false,
        card_accent_hex: "#7CE8B5".into(),
        theme: CustomTheme::pixel_lab(),
        accent_hex: "#7CE8B5".into(),
        pinned_paths: Vec::new(),
        filter_query: String::new(),
        search_active: false,
    };
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-35-atelier-desk-notes.png"),
            NOTES_W_DIP,
            NOTES_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_desktop_notes_frame(
                    rt,
                    ctx,
                    NOTES_W_DIP as f32,
                    NOTES_H_DIP as f32,
                    &nv_apps,
                );
            },
        )
        .is_ok();

    let nv_docs = DesktopNotesView {
        title: "DOKUMEN".into(),
        items: sample_notes.clone(),
        category: DesktopNoteCategory::Files,
        page: 0,
        page_size: 5,
        collapsed: false,
        hovered_row: None,
        clean_desktop_icons: true,
        show_clean_toggle: false,
        card_accent_hex: "#F5A97F".into(),
        theme: CustomTheme::pixel_lab(),
        accent_hex: "#7CE8B5".into(),
        pinned_paths: Vec::new(),
        filter_query: String::new(),
        search_active: false,
    };
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-37-pixel-lab-dokumen.png"),
            NOTES_W_DIP,
            NOTES_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_desktop_notes_frame(
                    rt,
                    ctx,
                    NOTES_W_DIP as f32,
                    NOTES_H_DIP as f32,
                    &nv_docs,
                );
            },
        )
        .is_ok();

    let nv_folders = DesktopNotesView {
        title: "FOLDER & ARSIP".into(),
        items: sample_notes,
        category: DesktopNoteCategory::Folders,
        page: 0,
        page_size: 3,
        collapsed: false,
        hovered_row: None,
        clean_desktop_icons: true,
        show_clean_toggle: true,
        card_accent_hex: "#7AD7F0".into(),
        theme: CustomTheme::pixel_lab(),
        accent_hex: "#7CE8B5".into(),
        pinned_paths: Vec::new(),
        filter_query: String::new(),
        search_active: false,
    };
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-38-pixel-lab-folder.png"),
            NOTES_COMPACT_W_DIP,
            NOTES_COMPACT_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_desktop_notes_frame(
                    rt,
                    ctx,
                    NOTES_COMPACT_W_DIP as f32,
                    NOTES_COMPACT_H_DIP as f32,
                    &nv_folders,
                );
            },
        )
        .is_ok();

    // 36. Atelier Wallpaper preview: test real nearest-neighbor pixel-art upscaler if source exists!
    let pixel_src = std::env::var("LOCALAPPDATA")
        .ok()
        .map(|d| std::path::PathBuf::from(d).join(r"IslandNative\themes\pixel-lab-source.jpg"));
    if let Some(src) = pixel_src.filter(|p| p.is_file()) {
        ok &= upscale_pixel_art_wallpaper(
            &src,
            &out_dir.join("v3-36-atelier-wallpaper.png"),
            1920,
            1080,
        );
    } else {
        ok &= generate_atelier_wallpaper_png(
            &CustomTheme::obsidian_atelier(),
            &out_dir.join("v3-36-atelier-wallpaper.png"),
            1280,
            720,
        );
    }

    // 39. Living 3D Cyber-Lab Micro-Animations composite preview (Oscilloscope + Aquarium Bubbles + Sleeping Cat Zzz)
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-39-live-bg-anim.png"),
            560,
            200,
            2.0,
            |rt, ctx| {
                let sample_fft = [0.2, 0.45, 0.8, 0.65, 0.5, 0.35, 0.6, 0.75, 0.4, 0.25, 0.3, 0.15];
                draw_oscilloscope_anim(rt, ctx, 140.0, 110.0, 2.4, 0.6, &sample_fft);
                draw_aquarium_anim(rt, 240.0, 180.0, 2.4);
                draw_cat_sleep_anim(rt, ctx, 540.0, 190.0, 2.4);
            },
        )
        .is_ok();

    // 40. Retro Vintage Smoked-Walnut & Brass Archival Card preview
    let mut nv_vintage = nv_apps.clone();
    nv_vintage.theme = CustomTheme::retro_vintage();
    nv_vintage.card_accent_hex = "#8AF2C2".into();
    nv_vintage.accent_hex = "#E6A95C".into();
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-40-retro-vintage-note.png"),
            NOTES_W_DIP,
            NOTES_H_DIP,
            2.0,
            |rt, ctx| {
                let _ = draw_desktop_notes_frame(
                    rt,
                    ctx,
                    NOTES_W_DIP as f32,
                    NOTES_H_DIP as f32,
                    &nv_vintage,
                );
            },
        )
        .is_ok();

    // 41. Photorealistic Retro Sleep Sanctuary (#4) 1920×1080 wallpaper with micro-dither
    let wp_sleep_path = out_dir.join("v3-41-vintage-room-1920x1080.png");
    ok &= render_sleep_sanctuary_wallpaper_png(&wp_sleep_path, 1920, 1080);

    // 42. Photorealistic Sleeping Tabby + CRT Moon Phosphor composite preview over #4
    let wp_bytes = std::fs::read(&wp_sleep_path).unwrap_or_default();
    ok &= d2d
        .render_to_png(
            &out_dir.join("v3-42-animated-tabby-cat.png"),
            386,
            418,
            2.0,
            |rt, ctx| {
                if let Some(wp_bmp) = ctx.decode_bitmap(rt, &wp_bytes) {
                    let src_r = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                        left: 1920.0 * 0.7384,
                        top: 1080.0 * 0.3854,
                        right: 1920.0 * (0.7384 + 0.2515),
                        bottom: 1080.0 * (0.3854 + 0.4844),
                    };
                    let dst_r = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: 386.0,
                        bottom: 418.0,
                    };
                    unsafe {
                        rt.DrawBitmap(
                            &wp_bmp,
                            Some(&dst_r),
                            1.0,
                            windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                            Some(&src_r),
                        );
                    }
                }
                draw_lofi_cat_center_anim(rt, ctx, 307.0, 173.0, 1.8);
            },
        )
        .is_ok();

    // 44. Full desktop mockup (1536×864 DIP @1.25 = 1920×1080): Sunlit Vintage CRT Desk wallpaper
    //     + all 5 object-aligned realistic animations + chalkboard Atelier Canvas + CRT Notes + bookshelf Folders.
    {
        let (sw, sh) = (1536.0f32, 864.0f32);
        let mon = LOFI4_SCENE.center_monitor;
        let bl = LOFI4_SCENE.left_blinds_card;
        let lap = LOFI4_SCENE.laptop_screen;
        let crt_x = (sw * mon.x).round();
        let crt_y = (sh * mon.y).round();
        let apps_x = crt_x;
        let docs_x = crt_x + ((sw * mon.w) * 0.5).round();
        let folders_x = (sw * bl.x).round().max(8.0);
        let folders_y = (sh * bl.y).round().max(18.0);
        let widget_x = (sw * lap.x).round();
        let widget_y = (sh * lap.y).round();

        let mut nv_apps = nv_vintage.clone();
        nv_apps.page_size = 6;
        let mut nv_docs = nv_vintage.clone();
        nv_docs.title = "DOKUMEN".into();
        nv_docs.category = DesktopNoteCategory::Files;
        nv_docs.card_accent_hex = "#E6A95C".into();
        nv_docs.page_size = 6;
        let mut nv_fold = nv_vintage.clone();
        nv_fold.title = "FOLDER & ARSIP".into();
        nv_fold.category = DesktopNoteCategory::Folders;
        nv_fold.card_accent_hex = "#7CE2F2".into();
        nv_fold.page_size = 5;
        nv_fold.show_clean_toggle = true;

        let wv_vintage = DesktopWidgetView {
            clock_text: "04:30".into(),
            date_text: "Minggu, 6 Des".into(),
            weather: WeatherSnapshot {
                available: true,
                temp_c: 26.0,
                condition: "Berawan".into(),
                city: "Jakarta".into(),
                fetched_at_ms: 0,
            },
            hardware: HardwareSnapshot {
                cpu_load: 12.0,
                ram_used_gb: 11.4,
                ram_total_gb: 15.0,
                ..Default::default()
            },
            media: MediaSnapshot {
                is_active: true,
                is_playing: true,
                title: "Midnight Lo-Fi Vinyl".into(),
                artist: "Analog Studio".into(),
                ..Default::default()
            },
            tiling_enabled: false,
            tiling_layout: TileLayout::Bsp,
            managed_windows: 0,
            theme: CustomTheme::retro_vintage(),
            accent_hex: "#E6A95C".into(),
        };

        let sample_fft = [0.22, 0.45, 0.72, 0.58, 0.44, 0.36, 0.55, 0.68, 0.42, 0.28, 0.24, 0.16];

        let with_offset = |rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget,
                           x: f32,
                           y: f32,
                           f: &mut dyn FnMut(&windows::Win32::Graphics::Direct2D::ID2D1RenderTarget)| {
            let mut prev = windows::Foundation::Numerics::Matrix3x2::default();
            unsafe {
                rt.GetTransform(&mut prev);
                let mut m = prev;
                m.M31 = prev.M31 + x * prev.M11 + y * prev.M21;
                m.M32 = prev.M32 + x * prev.M12 + y * prev.M22;
                rt.SetTransform(&m);
            }
            f(rt);
            unsafe {
                rt.SetTransform(&prev);
            }
        };

        ok &= d2d
            .render_to_png(
                &out_dir.join("v3-44-desktop-mockup-1920x1080.png"),
                sw as u32,
                sh as u32,
                1.25,
                |rt, ctx| {
                    if let Some(wp_bmp) = ctx.decode_bitmap(rt, &wp_bytes) {
                        let full = windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F {
                            left: 0.0,
                            top: 0.0,
                            right: sw,
                            bottom: sh,
                        };
                        unsafe {
                            rt.DrawBitmap(
                                &wp_bmp,
                                Some(&full),
                                1.0,
                                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                None,
                            );
                        }
                    }
                    let (bx, by, bw, bh) = LOFI4_SCENE.anim_blinds_clock.tuple();
                    with_offset(rt, sw * bx, sh * by, &mut |rt| {
                        draw_lofi_blinds_and_clock_anim(rt, ctx, sw * bw, sh * bh, 1.8);
                    });
                    let (cx, cy, cw, ch) = LOFI4_SCENE.anim_cat_center.tuple();
                    with_offset(rt, sw * cx, sh * cy, &mut |rt| {
                        draw_lofi_cat_center_anim(rt, ctx, sw * cw, sh * ch, 1.8);
                    });
                    let (rx, ry, rw, rh) = LOFI4_SCENE.anim_cat_right.tuple();
                    with_offset(rt, sw * rx, sh * ry, &mut |rt| {
                        draw_lofi_cat_right_anim(rt, ctx, sw * rw, sh * rh, 1.8);
                    });
                    let (lx, ly, lw, lh) = LOFI4_SCENE.anim_lamp_soot.tuple();
                    with_offset(rt, sw * lx, sh * ly, &mut |rt| {
                        draw_lofi_lamp_glow_anim(rt, ctx, sw * lw, sh * lh, 1.8);
                    });
                    let (kx, ky, kw, kh) = LOFI4_SCENE.anim_keyboard.tuple();
                    with_offset(rt, sw * kx, sh * ky, &mut |rt| {
                        draw_lofi_keyboard_glow_anim(rt, ctx, sw * kw, sh * kh, 1.8, 0.48, &sample_fft);
                    });
                    with_offset(rt, widget_x, widget_y, &mut |rt| {
                        let _ = draw_desktop_widget_frame(rt, ctx, WIDGET_W_DIP as f32, WIDGET_H_DIP as f32, &wv_vintage);
                    });
                    for (x, y, cw, ch, v) in [
                        (apps_x, crt_y, 176.0f32, 262.0f32, &nv_apps),
                        (docs_x, crt_y, 176.0f32, 262.0f32, &nv_docs),
                        (folders_x, folders_y, 236.0f32, 206.0f32, &nv_fold),
                    ] {
                        with_offset(rt, x, y, &mut |rt| {
                            let _ = draw_desktop_notes_frame(rt, ctx, cw, ch, v);
                        });
                    }
                },
            )
            .is_ok();
    }

    // 45..49: Ops Manager Window (5 tabs)
    {
        use island_core::ops_opt::{
            FileLockItem, OpsRuntimeStatus, PortConnItem, PortProtocol, RiskLevel, RollbackEntry,
            RollbackKind, ServiceItem, ServiceRunState, ServiceStartType, StartupItem,
            StartupSource, TrimReport,
        };
        use island_win::ops_draw::{draw_ops_frame, OpsViewState, OPS_H_DIP, OPS_W_DIP};
        let ops_hw = HardwareSnapshot {
            cpu_load: 24.0,
            ram_used_gb: 10.8,
            ram_total_gb: 16.0,
            disk_free_gb: 48.2,
            disk_total_gb: 237.4,
            ..Default::default()
        };
        let ops_status = OpsRuntimeStatus {
            svc_installed: true,
            svc_running: true,
            svc_version: Some(1),
            nt_sampler_active: true,
            last_trim: Some(TrimReport {
                timestamp_ms: 1766080000000,
                processes_trimmed: 18,
                processes_skipped: 94,
                freed_mb: 642,
                used_elevated: true,
                automatic: false,
            }),
            last_message: "RAM Trim: 642 MB dilegakan (18 proses, skip 94)".into(),
            last_error: false,
            poll_interval_ms: 1500,
        };
        let startups = vec![
            StartupItem {
                id: "HKCU:Discord".into(),
                name: "Discord".into(),
                target: r"C:\Users\u\AppData\Local\Discord\Update.exe".into(),
                source: StartupSource::HkcuRun,
                enabled: true,
                risk: RiskLevel::Safe,
                key_ref: "Discord".into(),
            },
            StartupItem {
                id: "HKLM:SecurityHealth".into(),
                name: "SecurityHealth".into(),
                target: r"C:\Windows\System32\SecurityHealthSystray.exe".into(),
                source: StartupSource::HklmRun,
                enabled: true,
                risk: RiskLevel::Blocked,
                key_ref: "SecurityHealth".into(),
            },
        ];
        let services = vec![
            ServiceItem {
                name: "DiagTrack".into(),
                display_name: "Connected User Experiences and Telemetry".into(),
                state: ServiceRunState::Running,
                start_type: ServiceStartType::Auto,
                pid: 4960,
                risk: RiskLevel::Safe,
            },
            ServiceItem {
                name: "ekrnEpfw".into(),
                display_name: "ESET Firewall Helper".into(),
                state: ServiceRunState::Running,
                start_type: ServiceStartType::Auto,
                pid: 2884,
                risk: RiskLevel::Blocked,
            },
            ServiceItem {
                name: "RtkBtManServ".into(),
                display_name: "Realtek Bluetooth Device Manager Service".into(),
                state: ServiceRunState::Running,
                start_type: ServiceStartType::Auto,
                pid: 4992,
                risk: RiskLevel::Caution,
            },
        ];
        let locks = vec![FileLockItem {
            pid: 12040,
            process_name: "EXCEL".into(),
            app_name: "Microsoft Excel".into(),
            protected: false,
        }];
        let ports = vec![
            PortConnItem {
                protocol: PortProtocol::Tcp,
                local_ip: "127.0.0.1".into(),
                local_port: 8080,
                remote_ip: "0.0.0.0".into(),
                remote_port: 0,
                state: "LISTEN".into(),
                pid: 8820,
                process_name: "node".into(),
                protected: false,
            },
            PortConnItem {
                protocol: PortProtocol::Tcp,
                local_ip: "192.168.1.5".into(),
                local_port: 54120,
                remote_ip: "142.250.4.102".into(),
                remote_port: 443,
                state: "ESTABLISHED".into(),
                pid: 9124,
                process_name: "brave".into(),
                protected: false,
            },
        ];
        let rollbacks = vec![RollbackEntry {
            id: "rb:DiagTrack".into(),
            timestamp_ms: 1766080000000,
            kind: RollbackKind::ServiceStartType,
            target: "DiagTrack".into(),
            display_name: "DiagTrack".into(),
            previous_value: "Auto".into(),
            new_value: "Manual".into(),
            restored: false,
        }];
        let lock_in = TextInputState {
            text: r"C:\data\laporan.xlsx".into(),
            ..Default::default()
        };
        for (tab, fname) in [
            (0usize, "v3-45-ops-overview.png"),
            (1usize, "v3-46-ops-startup.png"),
            (2usize, "v3-47-ops-services.png"),
            (3usize, "v3-48-ops-filelock.png"),
            (4usize, "v3-49-ops-ports.png"),
        ] {
            let v = OpsViewState {
                active_tab: tab,
                scroll_offset: 0,
                confirm_key: None,
                hardware: &ops_hw,
                ops: &ops_status,
                startup_items: &startups,
                service_items: &services,
                file_locks: &locks,
                lock_error: "",
                ports: &ports,
                rollback_entries: &rollbacks,
                input: &lock_in,
                filter_text: "",
            };
            ok &= d2d
                .render_to_png(&out_dir.join(fname), OPS_W_DIP, OPS_H_DIP, 1.5, |rt, ctx| {
                    let _ = draw_ops_frame(rt, ctx, OPS_W_DIP as f32, OPS_H_DIP as f32, &settings, &v);
                })
                .is_ok();
        }
    }

    if ok { 0 } else { 9 }
}
