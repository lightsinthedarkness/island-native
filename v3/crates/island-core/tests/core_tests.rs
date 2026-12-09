use island_core::bot::*;
use island_core::command_palette::*;
use island_core::desktop_notes::*;
use island_core::fft::*;
use island_core::geometry::*;
use island_core::parsers::*;
use island_core::scene::*;
use island_core::settings::*;
use island_core::spring::*;
use island_core::state_machine::*;
use serde_json::json;
use std::collections::HashMap;
use std::f64::consts::PI;

// =========================================================================
// 1. Ported 29 v2 Core & Edge Tests (Notch Ultra-Top + Dock Ultra-Bottom)
// =========================================================================

#[test]
fn v2_parity_tucked_shape_and_click_through() {
    let settings = AppSettings {
        notch_auto_hide: true,
        notch_visible: true,
        ..AppSettings::default()
    };
    let mut sm = DynamicIslandStateMachine::default();
    sm.tuck();
    assert_eq!(sm.current_surface, IslandSurface::Tucked);
    let shape = sm.compute_shape(&settings);
    assert!((shape.width - 76.0).abs() < 0.01);
    assert!((shape.height - 3.0).abs() < 0.01);
    assert!((shape.radius - 1.5).abs() < 0.01);
    assert!(!shape.show_split_pill);

    // 100% click-through everywhere while tucked
    let tucked_rect = RectF::new(222.0, 0.0, 298.0, 3.0);
    assert!(!is_point_inside_island(260.0, 1.5, tucked_rect, RectF::EMPTY));
    assert!(!is_point_inside_island(260.0, 0.0, tucked_rect, RectF::EMPTY));
    assert!(!is_point_inside_island(260.0, 12.0, tucked_rect, RectF::EMPTY));

    // Open hit-test works normally
    let open_rect = RectF::new(137.0, 8.0, 383.0, 42.0);
    assert!(is_point_inside_island(260.0, 26.0, open_rect, RectF::EMPTY));
    assert!(!is_point_inside_island(10.0, 26.0, open_rect, RectF::EMPTY));
}

#[test]
fn v2_parity_top_edge_wake_and_instant_cursor_away_tuck() {
    assert!(should_wake_from_top_edge(960.0, 0.0, 0.0, 1920.0, false));
    assert!(should_wake_from_top_edge(1080.0, 1.0, 0.0, 1920.0, false));
    assert!(!should_wake_from_top_edge(960.0, 0.0, 0.0, 1920.0, true));
    assert!(!should_wake_from_top_edge(960.0, 2.0, 0.0, 1920.0, false));
    assert!(!should_wake_from_top_edge(960.0, 14.0, 0.0, 1920.0, false));
    assert!(!should_wake_from_top_edge(1200.0, 0.0, 0.0, 1920.0, false));

    let open_rect = RectF::new(137.0, 8.0, 383.0, 42.0);
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        960.0,
        25.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        960.0,
        0.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));
    assert!(should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        960.0,
        120.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));
    assert!(should_auto_tuck_on_cursor_away(
        IslandSurface::MediaPill,
        true,
        false,
        400.0,
        20.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::NotifExpanded,
        true,
        false,
        960.0,
        300.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        true,
        960.0,
        300.0,
        700.0,
        open_rect,
        RectF::EMPTY
    ));

    // Smooth y glide: tucked -> 0, open floating -> 8, attached -> 0
    assert!((compute_notch_top_y(3.0, NotchPlacementStyle::Floating) - 0.0).abs() < 0.01);
    assert!((compute_notch_top_y(34.0, NotchPlacementStyle::Floating) - 8.0).abs() < 0.01);
    assert!((compute_notch_top_y(34.0, NotchPlacementStyle::Attached) - 0.0).abs() < 0.01);
}

#[test]
fn v2_parity_state_machine_untuck_and_auto_tuck_cycle() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();
    sm.tuck();
    let t0 = 1_000_000;
    sm.untuck(t0);
    assert_eq!(sm.current_surface, IslandSurface::Idle);
    sm.tick(t0 + 4500, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::Tucked);
}

#[test]
fn v2_parity_dock_bottom_edge_and_zero_delay_auto_hide() {
    assert!(should_wake_from_bottom_edge(960.0, 1080.0, 1080.0, 750.0, 420.0, false));
    assert!(should_wake_from_bottom_edge(960.0, 1078.5, 1080.0, 750.0, 420.0, false));
    assert!(!should_wake_from_bottom_edge(960.0, 1080.0, 1080.0, 750.0, 420.0, true));
    assert!(!should_wake_from_bottom_edge(960.0, 1074.0, 1080.0, 750.0, 420.0, false));
    assert!(!should_wake_from_bottom_edge(200.0, 1080.0, 1080.0, 750.0, 420.0, false));

    let peek_hidden = compute_dock_auto_hide_target(DockBehaviorMode::Peek, false, 0.0, 76.0, 0);
    assert!(peek_hidden.is_hidden);
    assert!(peek_hidden.target_slide_dip >= 70.0);
    assert!((peek_hidden.target_opacity - 0.32).abs() < 0.01);

    let open = compute_dock_auto_hide_target(DockBehaviorMode::Peek, true, 0.0, 76.0, 0);
    assert!(!open.is_hidden);
    assert!(open.target_slide_dip.abs() < 0.01);
    assert!((open.target_opacity - 1.0).abs() < 0.01);

    // Magnification gaussian curve
    let mag_center = compute_dock_magnification(500.0, Some(500.0));
    let mag_near = compute_dock_magnification(570.0, Some(500.0));
    let mag_far = compute_dock_magnification(900.0, Some(500.0));
    assert!((mag_center - 1.45).abs() < 0.01);
    assert!(mag_near > 1.2 && mag_near < 1.35);
    assert!((mag_far - 1.0).abs() < 0.01);
    assert!((compute_dock_magnification(500.0, None) - 1.0).abs() < 0.001);
}

// =========================================================================
// 2. TDLib Message Filter Rules
// =========================================================================

#[test]
fn tdlib_accepts_all_unmuted_chats_and_syncs_startup_unread_respecting_mute() {
    let mut chats = HashMap::new();
    chats.insert(
        101,
        KnownChat {
            title: "Rina".into(),
            is_private: true,
            is_muted: false,
        },
    );
    chats.insert(
        -100202,
        KnownChat {
            title: "Dev Group".into(),
            is_private: false,
            is_muted: false,
        },
    );
    chats.insert(
        -100303,
        KnownChat {
            title: "Muted Group".into(),
            is_private: false,
            is_muted: true,
        },
    );
    chats.insert(
        303,
        KnownChat {
            title: "NotifierBot".into(),
            is_private: true,
            is_muted: false,
        },
    );
    chats.insert(
        -100999,
        KnownChat {
            title: "Tech Channel".into(),
            is_private: false,
            is_muted: false,
        },
    );
    let now = 1_700_000_000_i64;

    // 1. Valid private chat
    let ok = json!({
        "is_outgoing": false,
        "chat_id": 101,
        "is_channel_post": false,
        "date": now - 10,
        "content": { "@type": "messageText", "text": { "text": "halo bang" } }
    });
    let parsed = parse_tdlib_incoming_message(&ok, &chats, Some(now)).expect("private ok");
    assert_eq!(parsed.sender, "Rina");
    assert_eq!(parsed.message, "halo bang");
    assert_eq!(parsed.chat_id, 101);

    // 2. Outgoing rejected
    let outgoing = json!({
        "is_outgoing": true, "chat_id": 101, "date": now,
        "content": { "@type": "messageText", "text": { "text": "sent" } }
    });
    assert!(parse_tdlib_incoming_message(&outgoing, &chats, Some(now)).is_none());

    // 3. Stale > 120s rejected
    let stale = json!({
        "is_outgoing": false, "chat_id": 101, "date": now - 180,
        "content": { "@type": "messageText", "text": { "text": "old" } }
    });
    assert!(parse_tdlib_incoming_message(&stale, &chats, Some(now)).is_none());

    // 4. Unmuted channel, group, bot, and 777000 ALL accepted
    let chan = json!({
        "is_outgoing": false, "chat_id": -100999, "is_channel_post": true, "date": now,
        "content": { "@type": "messageText", "text": { "text": "release v4.0!" } }
    });
    let ch = parse_tdlib_incoming_message(&chan, &chats, Some(now)).expect("unmuted channel ok");
    assert_eq!(ch.sender, "Tech Channel");

    let grp = json!({
        "is_outgoing": false, "chat_id": -100202, "date": now,
        "contains_unread_mention": false,
        "content": { "@type": "messageText", "text": { "text": "deploy selesai" } }
    });
    assert!(parse_tdlib_incoming_message(&grp, &chats, Some(now)).is_some());

    let bot_msg = json!({
        "is_outgoing": false, "chat_id": 303, "date": now,
        "content": { "@type": "messageText", "text": { "text": "server alert" } }
    });
    let bm = parse_tdlib_incoming_message(&bot_msg, &chats, Some(now)).expect("bot ok");
    assert_eq!(bm.sender, "NotifierBot");

    let svc = json!({
        "is_outgoing": false, "chat_id": 777000, "date": now,
        "content": { "@type": "messageText", "text": { "text": "Login code: 12345" } }
    });
    assert!(parse_tdlib_incoming_message(&svc, &chats, Some(now)).is_some());

    // 5. Muted group rejected WITHOUT mention, accepted WITH mention
    let muted_no_mention = json!({
        "is_outgoing": false, "chat_id": -100303, "date": now,
        "contains_unread_mention": false,
        "content": { "@type": "messageText", "text": { "text": "muted noise" } }
    });
    assert!(parse_tdlib_incoming_message(&muted_no_mention, &chats, Some(now)).is_none());

    let muted_mention = json!({
        "is_outgoing": false, "chat_id": -100303, "date": now,
        "contains_unread_mention": true,
        "content": { "@type": "messagePhoto" }
    });
    let mm = parse_tdlib_incoming_message(&muted_mention, &chats, Some(now)).expect("mention ok");
    assert_eq!(mm.message, "[Foto]");

    // 6. Startup unread sync: parses unmuted unread chats, skips muted/outgoing, syncs & clears on read
    let unread_bot = json!({
        "id": 303,
        "title": "NotifierBot",
        "unread_count": 3,
        "unread_mention_count": 0,
        "notification_settings": { "mute_for": 0 },
        "last_message": {
            "id": 5001,
            "is_outgoing": false,
            "date": now - 300,
            "content": { "@type": "messageText", "text": { "text": "Build green" } }
        }
    });
    let muted_chan = json!({
        "id": -100888,
        "title": "Noisy Muted Channel",
        "unread_count": 99,
        "unread_mention_count": 0,
        "notification_settings": { "mute_for": 2147483647 },
        "last_message": {
            "id": 6001,
            "is_outgoing": false,
            "date": now - 60,
            "content": { "@type": "messageText", "text": { "text": "spam" } }
        }
    });
    assert!(parse_tdlib_unread_chat(&muted_chan).is_none());
    assert!(parse_tdlib_unread_chat_with_mute(&unread_bot, true).is_none());
    let (item, cnt) = parse_tdlib_unread_chat(&unread_bot).expect("unread bot synced");
    assert_eq!(cnt, 3);
    assert_eq!(item.sender, "NotifierBot");
    assert_eq!(item.id, "td_303_5001");

    let mut sm = DynamicIslandStateMachine::default();
    assert!(sm.sync_unread_chat(item.clone(), cnt));
    assert_eq!(sm.unread_chat_count(), 3);
    assert_eq!(sm.unread_inbox().len(), 1);

    // 7. Regression: live push for SAME TDLib msg_id after startup sync must NOT double-count or duplicate bubble!
    assert!(sm.push_notification(item.clone(), 20_000));
    assert_eq!(sm.active_notif_burst_count(), 3);
    assert_eq!(sm.active_chat_history().len(), 1);

    // 8. Regression: external read (updateChatReadInbox unread=0) while active in notif_queue
    //    must dismiss from queue so timeout NEVER resurrects it into unread_inbox!
    assert!(sm.mark_chat_id_read(303, 21_000));
    assert_eq!(sm.notif_queue_len(), 0);
    assert_eq!(sm.unread_chat_count(), 0);
    assert_eq!(sm.current_surface, IslandSurface::Idle);

    // 9. Regression: sync_unread_chat backfills active_notification.chat_id when Toast arrived first with chat_id=0
    let toast_first = NotificationItem {
        id: "9901".into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: "NotifierBot".into(),
        message: "Build green".into(),
        timestamp_unix_ms: 25_000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id: 0,
    };
    assert!(sm.push_notification(toast_first, 25_000));
    assert_eq!(sm.active_notification.as_ref().unwrap().chat_id, 0);
    assert!(sm.sync_unread_chat(item, 1));
    assert_eq!(sm.active_notification.as_ref().unwrap().chat_id, 303);
    assert!(sm.mark_chat_id_read(303, 26_000));
    assert_eq!(sm.unread_chat_count(), 0);
}

// =========================================================================
// 3. Telegram UIA Chat Row & Timestamp Protection
// =========================================================================

#[test]
fn telegram_uia_parse_chat_row_never_leaks_timestamp_minutes() {
    let row = parse_telegram_chat_row("Chat, Rina, halo mabar yuk, 10:01, 1 new message")
        .expect("row parsed");
    assert_eq!(row.chat_name, "Rina");
    assert_eq!(row.sender_name, "Rina");
    assert_eq!(row.preview, "halo mabar yuk");
    assert_eq!(row.unread_count, 1);

    // Even when preview is missing and only timestamp exists, never return "01"
    let only_ts = parse_telegram_chat_row("Chat, Budi, 22:01, 2 new messages").expect("parsed");
    assert_eq!(only_ts.preview, "Pesan baru");
    assert_ne!(only_ts.preview, "01");

    // Group with sender prefix + Mentioned
    let grp = parse_telegram_chat_row("Group, Squad, Andi: cek PR, Mentioned, 14:35, 3 new messages")
        .expect("parsed");
    assert_eq!(grp.sender_name, "Andi");
    assert_eq!(grp.preview, "cek PR");
    assert!(grp.has_mention);
    assert!(qualifies_for_chat_banner(&grp.chat_name, &grp.chat_type, &grp.sender_name, grp.has_mention, true));
    assert!(!qualifies_for_chat_banner(&grp.chat_name, &grp.chat_type, &grp.sender_name, false, true));

    // Muted & bots rejected
    let muted = parse_telegram_chat_row("Group, Promo, Muted, Halo, 09:00").expect("parsed");
    assert!(muted.is_muted);
    assert!(is_timestamp_token("10:01"));
    assert!(is_timestamp_token("9:05 PM"));
    assert!(is_timestamp_token("Yesterday"));
    assert!(is_timestamp_token("05.12.2026"));
    assert!(!is_timestamp_token("Halo: dunia"));
}

// =========================================================================
// 4. Universal Windows Toast XML & FriendlyAppName
// =========================================================================

#[test]
fn toast_xml_and_friendly_app_name() {
    let xml = r#"<toast><visual><binding template="ToastGeneric"><text>Budi</text><text>Ayo &amp; lunch &lt;now&gt;</text></binding></visual></toast>"#;
    let item = parse_toast_xml("42", "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", xml, 1234)
        .expect("toast parsed");
    assert_eq!(item.app_name, "WhatsApp");
    assert_eq!(item.sender, "Budi");
    assert_eq!(item.message, "Ayo & lunch <now>");
    assert!(item.is_chat);

    assert_eq!(friendly_app_name("Microsoft.SecHealthUI_8wekyb3d8bbwe!SecHealthUI"), "SecHealthUI");
    assert_eq!(friendly_app_name("Windows.SystemToast.SecurityCenter"), "Windows Security");
    assert_eq!(friendly_app_name("Brave.Q2QWMV4..."), "Brave");
    assert_eq!(friendly_app_name("com.squirrel.Discord.Discord"), "Discord");
    assert_eq!(friendly_app_name(""), "Windows");
}

// =========================================================================
// 5. Command Palette & Math Evaluator
// =========================================================================

#[test]
fn command_palette_math_and_commands() {
    assert_eq!(try_evaluate_math("2 + 3 * 4"), Some("14".into()));
    assert_eq!(try_evaluate_math("=(10 + 5) / 2"), Some("7.5".into()));
    assert_eq!(try_evaluate_math("-5 + 12"), Some("7".into()));
    assert_eq!(try_evaluate_math("10 / 0"), None);
    assert_eq!(try_evaluate_math("hello"), None);
    assert_eq!(try_evaluate_math("42"), None); // no operator

    let apps = vec![DockAppItem {
        display_name: "Brave Browser".into(),
        exe_path: r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe".into(),
        hwnd: 123,
        is_running: true,
        is_pinned: true,
        is_foreground: false,
    }];
    let todo = evaluate_commands("todo beli kopi", &apps);
    assert_eq!(todo[0].kind, CommandKind::AddTodo);
    assert_eq!(todo[0].payload, "beli kopi");

    let vol = evaluate_commands("vol 140%", &apps);
    assert_eq!(vol[0].kind, CommandKind::SetVolume);
    assert_eq!(vol[0].payload, "100");

    let app_res = evaluate_commands("brave", &apps);
    assert_eq!(app_res[0].kind, CommandKind::LaunchApp);
    assert!(app_res[0].title.starts_with("Fokus:"));
}

// =========================================================================
// 6. LRC Lyrics, WMO, Consent, Power, Bot, Springs, FFT, QR
// =========================================================================

#[test]
fn lrc_wmo_consent_power_bot_and_springs() {
    // LRC
    let lrc = "[00:12.50] Baris dua\n[00:05.00] Baris satu\n[00:30.00] Baris tiga";
    let lines = parse_lrc(lrc);
    assert_eq!(lines.len(), 3);
    assert_eq!(current_lyric_line(&lines, 4.0), "");
    assert_eq!(current_lyric_line(&lines, 6.0), "Baris satu");
    assert_eq!(current_lyric_line(&lines, 15.0), "Baris dua");

    // WMO
    assert_eq!(describe_wmo_code(0), "Cerah");
    assert_eq!(describe_wmo_code(65), "Hujan Lebat");
    assert_eq!(describe_wmo_code(95), "Badai Petir");

    // ConsentStore
    let entries = vec![
        ConsentUsageEntry {
            raw_key_name: "C:#Program Files#BraveSoftware#brave.exe".into(),
            last_used_stop: 1330000000,
        },
        ConsentUsageEntry {
            raw_key_name: "C:#Users#Admin#AppData#Local#Discord#Discord.exe".into(),
            last_used_stop: 0,
        },
    ];
    let (active, app) = evaluate_active_consent(&entries);
    assert!(active);
    assert_eq!(app, "Discord");

    // Power transitions + hysteresis
    let mut pm = PowerMonitorState::default();
    assert!(pm.evaluate_transition(false, 60, true, 1000).is_none()); // baseline
    let plugged = pm.evaluate_transition(true, 60, true, 2000).expect("plugged");
    assert_eq!(plugged.kind, DeviceAlertKind::ChargerConnected);
    let full = pm.evaluate_transition(true, 100, true, 3000).expect("full");
    assert_eq!(full.kind, DeviceAlertKind::BatteryFull);
    assert!(pm.evaluate_transition(true, 100, true, 4000).is_none()); // deduped
    let unplugged = pm.evaluate_transition(false, 50, true, 5000).expect("unplugged");
    assert_eq!(unplugged.kind, DeviceAlertKind::ChargerDisconnected);
    let low = pm.evaluate_transition(false, 19, true, 6000).expect("low");
    assert_eq!(low.kind, DeviceAlertKind::BatteryLow);

    // Bot companion 5m sleep & 45m wellness
    let mut bot = BotCompanionState::default();
    assert!(!bot.update_tick(10.0, 0, true, true));
    assert!(!bot.update_tick(310.0, 1000, true, true));
    assert!(bot.is_sleeping);
    assert!(!bot.update_tick(0.0, 2000, true, true));
    assert!(!bot.is_sleeping);
    assert!(bot.is_wake_waving(2500));

    // Spring convergence to tucked 76x3
    let mut geom = AnimatedNotchGeometry::default();
    geom.set_target(76.0, 3.0, 1.5, NotchSpring::Dismiss, false);
    let mut steps = 0;
    while geom.step(0.016, 1.0) && steps < 200 {
        steps += 1;
    }
    assert!(!geom.is_animating());
    assert!((geom.width - 76.0).abs() < 0.01);
    assert!((geom.height - 3.0).abs() < 0.01);
    assert!((geom.radius - 1.5).abs() < 0.01);
}

#[test]
fn fft_qr_and_settings_v2_migration_roundtrip() {
    // FFT: 440Hz sine should yield non-zero bands in [0,1]; silence -> 0
    let silence = vec![0.0_f64; 1024];
    let sb = compute_fft_bands(&silence, 12);
    assert_eq!(sb.len(), 12);
    assert!(sb.iter().all(|&v| v == 0.0));

    let sine: Vec<f64> = (0..1024)
        .map(|i| (2.0 * PI * 20.0 * (i as f64) / 1024.0).sin())
        .collect();
    let bands = compute_fft_bands(&sine, 12);
    assert!(bands.iter().any(|&v| v > 0.1));
    assert!(bands.iter().all(|&v| (0.0..=1.0).contains(&v)));

    // QR matrix
    let (sz, bits) = build_qr_matrix("http://192.168.1.5:8765/file.zip").expect("qr ok");
    assert!(sz >= 21);
    assert_eq!(bits.len(), sz * sz);

    // Settings migration from exact real v2-settings.json structure (integer enums!)
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("settings_migration");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let v2_path = tmp.join("v2-settings.json");
    let v3_path = tmp.join("v3-settings.json");
    let real_v2_json = r##"{
      "VisualStyle": 0,
      "NotchStyle": 0,
      "AccentHex": "#60A5FA",
      "NotchVisible": true,
      "NotchAutoHide": true,
      "DockVisible": true,
      "BotOnlyIdle": false,
      "BotMascot": 1,
      "AudioFftEnabled": true,
      "IphoneNotifCompactPhase": true,
      "SplitLiveActivityEnabled": true,
      "AutoHideFullscreen": true,
      "DockWindowPreview": true,
      "ReplaceTaskbar": true,
      "DockBehavior": 2,
      "StartWithWindows": true,
      "LivingBotEnabled": true,
      "WellnessReminderEnabled": true,
      "DeviceAlertsEnabled": true,
      "SfxEnabled": true,
      "LyricsEnabled": true,
      "NotifExpandSeconds": 4.2,
      "NotifCompactSeconds": 4.5,
      "SpringSpeed": 1,
      "NotchOpacity": 0.96,
      "DockPins": [
        "C:\\WINDOWS\\explorer.exe",
        "C:\\Program Files\\BraveSoftware\\Brave-Browser\\Application\\brave.exe"
      ]
    }"##;
    std::fs::write(&v2_path, real_v2_json).unwrap();

    let migrated = AppSettings::load_with_migration(&v3_path, Some(&v2_path), None);
    assert_eq!(migrated.bot_mascot, BotMascotStyle::LavenderMusic);
    assert_eq!(migrated.dock_behavior, DockBehaviorMode::Peek);
    assert!(migrated.replace_taskbar);
    assert_eq!(migrated.dock_pins.len(), 2);
    assert!(v3_path.exists());

    // Round-trip reload from v3-settings.json
    let reloaded = AppSettings::load_with_migration(&v3_path, None, None);
    assert_eq!(migrated, reloaded);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn state_machine_notif_compact_split_hud_alert_approval_and_panels() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();

    // Media active + timer active -> split pill
    sm.set_media_active(true);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);
    assert!(!sm.has_split_activity(&settings));
    sm.set_timer_active(true);
    assert!(sm.has_split_activity(&settings));

    // Notification expanded -> compact -> dismiss
    let n = NotificationItem {
        id: "n1".into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram".into(),
        sender: "Rina".into(),
        message: "Halo".into(),
        timestamp_unix_ms: 1000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id: 101,
    };
    sm.push_notification(n, 10_000);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    let chat_shape = sm.compute_shape(&settings);
    assert!((chat_shape.width - 440.0).abs() < 0.01);
    assert!((chat_shape.height - 176.0).abs() < 0.01);

    // After NotifExpandSeconds (4.2s) -> NotifCompact with split pill (since media is active)
    sm.tick(14_500, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifCompact);
    assert!(sm.has_split_activity(&settings));

    // Hovering NotifCompact re-expands it
    sm.set_hovered(true, 15_000);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    sm.set_hovered(false, 15_100);

    // Dismiss returns to MediaPill
    sm.dismiss_notification();
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);

    // HUD auto-dismisses after 1.8s
    sm.push_hud(
        HudEvent {
            kind: HudKind::Volume,
            value: 65,
            is_muted: false,
            label: "Volume".into(),
            timestamp_ms: 20_000,
        },
        20_000,
    );
    assert_eq!(sm.current_surface, IslandSurface::SystemHud);
    sm.tick(22_000, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);

    // Agent approval overrides everything and cannot be tucked
    sm.set_approval_pending(true);
    assert_eq!(sm.current_surface, IslandSurface::AgentApproval);
    sm.tuck();
    assert_eq!(sm.current_surface, IslandSurface::AgentApproval);
    sm.set_approval_pending(false);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);

    // Panel cycling across all 6 panels
    sm.open_panel(1, 30_000);
    assert_eq!(sm.current_surface, IslandSurface::MediaPanel);
    sm.cycle_panel_mode(1, 30_100);
    assert_eq!(sm.current_surface, IslandSurface::HardwarePanel);
    sm.open_panel(6, 30_200);
    assert_eq!(sm.current_surface, IslandSurface::TrayPanel);
}

#[test]
fn agent_hook_packaged_app_tray_bounds_seek_and_real_v2_file_migration() {
    let hook = parse_agent_hook_payload(
        r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"cargo test"},"cwd":"C:\\work"}"#,
    );
    assert_eq!(hook.event_name, "PermissionRequest");
    assert_eq!(hook.tool_name, "Bash");
    assert_eq!(hook.command_preview, "cargo test");
    assert_eq!(hook.cwd, r"C:\work");

    assert!(is_packaged_path(r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.21.0.0_x64__8wekyb3d8bbwe\wt.exe"));
    assert!(!is_packaged_path(r"C:\Windows\notepad.exe"));
    assert_eq!(
        parse_package_family_name("Microsoft.WindowsTerminal_1.21.0.0_x64__8wekyb3d8bbwe"),
        Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe".into())
    );
    assert!(is_valid_tray_tile_bounds(24, 24));
    assert!(!is_valid_tray_tile_bounds(4, 24));
    assert!((compute_seek_position_sec(150.0, 100.0, 200.0, 120.0) - 30.0).abs() < 0.01);

    // If real v2-settings.json exists on this machine, verify lossless migration of a copy
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let real_v2 = std::path::PathBuf::from(local_app)
            .join("IslandNative")
            .join("v2-settings.json");
        if real_v2.exists() {
            let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("real_v2_mig");
            let _ = std::fs::remove_dir_all(&tmp);
            std::fs::create_dir_all(&tmp).unwrap();
            let v2_copy = tmp.join("v2-settings.json");
            let v3_out = tmp.join("v3-settings.json");
            if std::fs::copy(&real_v2, &v2_copy).is_ok() {
                let s = AppSettings::load_with_migration(&v3_out, Some(&v2_copy), None);
                assert!(s.notch_visible);
                assert!(v3_out.exists());
            }
            let _ = std::fs::remove_dir_all(&tmp);
        }
    }
}

#[test]
fn bugfix_regression_notch_floating_top_edge_offcenter_wake_and_dock_anchor() {
    // 1. Floating Notch top-edge dead zone fix: y=0..8 right above open pill must count as inside!
    let floating_idle = RectF::new(172.0, 8.0, 368.0, 42.0);
    assert!(is_point_inside_island(270.0, 0.0, floating_idle, RectF::EMPTY));
    assert!(is_point_inside_island(270.0, 3.0, floating_idle, RectF::EMPTY));
    assert!(is_point_inside_island(270.0, 20.0, floating_idle, RectF::EMPTY));
    // Horizontally outside pill stays click-through even at y=0
    assert!(!is_point_inside_island(40.0, 0.0, floating_idle, RectF::EMPTY));

    // 2. Off-center top-edge wake (centerX + 115) & bot_only_idle (72px wide) must NEVER flicker-tuck while cursor stays at y<=2 inside ±120!
    let win_left = 690.0; // canvas_w=540 centered on 1920 -> centerX = 960
    let bot_only_pill = RectF::new(234.0, 8.0, 306.0, 42.0); // mid_x = 270 -> screen center = 960
    assert!(should_wake_from_top_edge(1075.0, 0.0, 0.0, 1920.0, false));
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        1075.0,
        0.5,
        win_left,
        bot_only_pill,
        RectF::EMPTY
    ));
    // Moving cursor downward below pill (y=60) STILL tucks at 0ms delay!
    assert!(should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        1075.0,
        60.0,
        win_left,
        bot_only_pill,
        RectF::EMPTY
    ));
    // Moving cursor horizontally outside ±120 at top edge ALSO tucks immediately!
    assert!(should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        1120.0,
        0.5,
        win_left,
        bot_only_pill,
        RectF::EMPTY
    ));

    // 3. Mid-animation effective_auto_tuck_pill prevents bounce-shut when opening 76x3 -> 196x34
    let mid_anim_pill = RectF::new(232.0, 0.0, 308.0, 3.0);
    let eff = effective_auto_tuck_pill(mid_anim_pill, 540.0, 196.0, 34.0, 8.0);
    assert!(eff.left <= 172.01 && eff.right >= 367.99 && eff.bottom >= 41.99);
    assert!(!should_auto_tuck_on_cursor_away(
        IslandSurface::Idle,
        true,
        false,
        1040.0,
        25.0,
        win_left,
        eff,
        RectF::EMPTY
    ));

    // 4. Dock ReplaceTaskbar bottom anchor: ignores stale rcWork when taskbar is hidden
    let anchor_hidden_tb = resolve_dock_bottom_dip(1080.0, 1032.0, None, true);
    assert!((anchor_hidden_tb - 1080.0).abs() < 0.01);
    let anchor_visible_tb = resolve_dock_bottom_dip(1080.0, 1032.0, Some(1032.0), false);
    assert!((anchor_visible_tb - 1032.0).abs() < 0.01);

    // 5. Focus timer + active media triggers Split Live Activity pill
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();
    sm.set_media_active(true);
    sm.set_timer_active(true);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);
    assert!(sm.has_split_activity(&settings));
}

#[test]
fn atelier_v4_tiling_themes_wallpaper_accent_and_launcher_search() {
    use island_core::launcher_index::{search_launcher, IndexedApp, LauncherCategory};
    use island_core::theme::{extract_vibrant_accent_hex, CustomTheme};
    use island_core::tiling::{compute_tile_rects, should_auto_float, TileLayout};

    // 1. Tiling WM layout geometry (BSP, Tall, Grid, Monocle)
    let work = RectF::new(0.0, 0.0, 1920.0, 1080.0);
    for layout in [
        TileLayout::Bsp,
        TileLayout::Tall,
        TileLayout::Grid,
        TileLayout::Monocle,
    ] {
        let rects = compute_tile_rects(layout, work, 4, 12.0, 10.0, 0.56);
        assert_eq!(rects.len(), 4);
        for r in &rects {
            assert!(r.width() >= 100.0 && r.height() >= 100.0);
            assert!(r.left >= 11.9 && r.top >= 11.9 && r.right <= 1908.1 && r.bottom <= 1068.1);
        }
    }
    assert!(should_auto_float("IslandNativeV3", &[]));
    assert!(should_auto_float("calc", &[]));
    assert!(!should_auto_float("brave", &[]));
    assert!(should_auto_float("obs64", &["obs64".into()]));

    // 2. Dynamic Wallpaper Accent extraction (BGRA pixels: vibrant cyan #38BDF8 -> B=248, G=189, R=56)
    let mut bgra = Vec::new();
    for _ in 0..64 {
        bgra.extend_from_slice(&[248, 189, 56, 255]);
    }
    let extracted = extract_vibrant_accent_hex(&bgra).expect("should extract cyan accent");
    assert!(extracted.starts_with('#') && extracted.len() == 7);

    // 3. JSON theme seeding & loading
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("atelier_themes_test");
    let _ = std::fs::remove_dir_all(&tmp);
    let themes = CustomTheme::load_all_from_dir(&tmp);
    assert!(themes.len() >= 4);
    assert!(themes.iter().any(|t| t.id == "obsidian-atelier"));
    let _ = std::fs::remove_dir_all(&tmp);

    // 4. Atelier Lens fuzzy search + math + shell prefix
    let apps = vec![
        IndexedApp {
            name: "Visual Studio Code".into(),
            target_path: "code.exe".into(),
            subtitle: "Editor".into(),
            icon_png: None,
        },
        IndexedApp {
            name: "Brave Browser".into(),
            target_path: "brave.exe".into(),
            subtitle: "Browser".into(),
            icon_png: None,
        },
    ];
    let r_vsc = search_launcher("vsc", &apps, 0);
    assert!(!r_vsc.is_empty() && r_vsc[0].title == "Visual Studio Code");

    let r_math = search_launcher("24*8", &apps, 0);
    assert!(!r_math.is_empty() && r_math[0].category == LauncherCategory::Math && r_math[0].payload == "192");

    let r_sh = search_launcher("> ipconfig", &apps, 0);
    assert!(!r_sh.is_empty() && r_sh[0].category == LauncherCategory::Shell && r_sh[0].payload == "ipconfig");

    let r_color = search_launcher("color", &apps, 0);
    assert!(r_color.iter().any(|e| e.payload == "sys:color_pick"));
    let r_awake = search_launcher("awake", &apps, 0);
    assert!(r_awake.iter().any(|e| e.payload == "sys:awake"));
    let r_pin = search_launcher("pin", &apps, 0);
    assert!(r_pin.iter().any(|e| e.payload == "sys:pin_top"));
}

#[test]
fn desktop_notes_classify_filter_and_sort() {
    use island_core::desktop_notes::{
        classify_desktop_entry, filter_desktop_notes, sort_desktop_notes, DesktopNoteCategory,
    };
    use std::path::Path;

    assert!(classify_desktop_entry(Path::new(r"C:\Users\Me\Desktop\desktop.ini"), false).is_none());
    assert!(classify_desktop_entry(Path::new(r"C:\Users\Me\Desktop\~$temp.xlsx"), false).is_none());

    let app = classify_desktop_entry(Path::new(r"C:\Users\Me\Desktop\Obsidian.lnk"), false).unwrap();
    assert_eq!(app.name, "Obsidian");
    assert_eq!(app.category, DesktopNoteCategory::Apps);
    assert_eq!(app.ext_label, "APP");

    let folder = classify_desktop_entry(Path::new(r"C:\Users\Me\Desktop\Kertas Kerja"), true).unwrap();
    assert_eq!(folder.category, DesktopNoteCategory::Folders);
    assert_eq!(folder.ext_label, "FOLDER");

    let doc = classify_desktop_entry(Path::new(r"C:\Users\Me\Desktop\Laporan.pdf"), false).unwrap();
    assert_eq!(doc.category, DesktopNoteCategory::Files);
    assert_eq!(doc.ext_label, "PDF");

    let mut list = vec![doc, folder, app];
    sort_desktop_notes(&mut list);
    assert_eq!(list[0].category, DesktopNoteCategory::Apps);
    assert_eq!(list[1].category, DesktopNoteCategory::Folders);
    assert_eq!(list[2].category, DesktopNoteCategory::Files);
    assert_eq!(filter_desktop_notes(&list, DesktopNoteCategory::Apps).len(), 1);
    assert_eq!(filter_desktop_notes(&list, DesktopNoteCategory::All).len(), 3);

    // Regression: UTF-8 BOM in v3-settings.json must NEVER cause fallback to defaults/v2!
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bom_settings_test");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let v3_bom = tmp.join("v3-settings.json");
    std::fs::write(&v3_bom, "\u{FEFF}{\"ActiveThemeId\":\"pixel-lab\",\"TilingEnabled\":false}").unwrap();
    let loaded = AppSettings::load_with_migration(&v3_bom, None, None);
    assert_eq!(loaded.active_theme_id, "pixel-lab");
    assert!(!loaded.tiling_enabled);
    assert!(loaded.login_intro_enabled);
    assert_eq!(loaded.auto_studio_lock_idle_sec, 0);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn multi_chat_notification_queue_merge_navigation_and_auto_advance() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();
    sm.set_media_active(true);

    let mk_chat = |id: &str, sender: &str, msg: &str, chat_id: i64| NotificationItem {
        id: id.into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: sender.into(),
        message: msg.into(),
        timestamp_unix_ms: 10_000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id,
    };

    // 1. Burst of 3 distinct chats arrives rapidly — ZERO chats overwritten or dropped
    assert!(sm.push_notification(mk_chat("td_101_1", "Rina", "Halo bang", 101), 10_000));
    assert!(sm.push_notification(mk_chat("td_102_1", "Budi", "Cek PR ya", 102), 10_100));
    assert!(sm.push_notification(mk_chat("td_103_1", "Sari", "Meeting jam 3", 103), 10_200));
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.notif_queue_len(), 3);
    assert_eq!(sm.notif_queue_pos(), 1);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Rina");

    // 2. Duplicate suppression within 3.5s window (Windows Toast numeric ID + TDLib firing together)
    assert!(!sm.push_notification(mk_chat("4201", "Rina", "Halo bang", 0), 10_500));
    assert_eq!(sm.notif_queue_len(), 3);
    assert_eq!(sm.active_notif_burst_count(), 1);

    // 3. Consecutive second message from SAME sender merges cleanly & increments burst count
    assert!(sm.push_notification(mk_chat("td_101_2", "Rina", "Jadi makan siang?", 101), 11_000));
    assert_eq!(sm.notif_queue_len(), 3);
    assert_eq!(sm.active_notif_burst_count(), 2);
    assert_eq!(
        sm.active_notification.as_ref().unwrap().message,
        "Halo bang\nJadi makan siang?"
    );

    // 4. Cycling next/prev navigates through all 3 queued chats cleanly
    assert!(sm.next_notification(11_200));
    assert_eq!(sm.notif_queue_pos(), 2);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Budi");
    assert!(sm.prev_notification(11_300));
    assert_eq!(sm.notif_queue_pos(), 1);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Rina");

    // 5. While user is typing a reply, timer pauses and does NOT drop the chat
    sm.tick(20_000, &settings, true);
    assert_eq!(sm.notif_queue_len(), 3);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Rina");

    // 6. Auto-advance on timeout: Rina -> Budi -> Sari -> NotifCompact -> MediaPill
    sm.tick(24_500, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.notif_queue_len(), 2);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Budi");

    sm.tick(29_000, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.notif_queue_len(), 1);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Sari");

    // On last item, timeout transitions to NotifCompact, then dismisses cleanly to MediaPill
    sm.tick(33_500, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifCompact);
    sm.tick(38_500, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);
    assert_eq!(sm.notif_queue_len(), 0);
}

#[test]
fn tdlib_same_second_messages_have_unique_ids_and_media_captions() {
    let mut chats = HashMap::new();
    chats.insert(
        101,
        KnownChat {
            title: "Rina".into(),
            is_private: true,
            is_muted: false,
        },
    );
    let now = 1_700_000_000_i64;
    let m1 = json!({
        "id": 9001,
        "is_outgoing": false,
        "chat_id": 101,
        "date": now,
        "content": { "@type": "messageText", "text": { "text": "Pesan 1" } }
    });
    let m2 = json!({
        "id": 9002,
        "is_outgoing": false,
        "chat_id": 101,
        "date": now,
        "content": {
            "@type": "messagePhoto",
            "caption": { "text": "Lampiran jadwal" }
        }
    });
    let n1 = parse_tdlib_incoming_message(&m1, &chats, Some(now)).expect("m1");
    let n2 = parse_tdlib_incoming_message(&m2, &chats, Some(now)).expect("m2");
    assert_ne!(n1.id, n2.id);
    assert_eq!(n2.message, "[Foto] Lampiran jadwal");
}

#[test]
fn notification_edge_cases_approval_hud_same_source_identical_and_reopen() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();
    sm.set_media_active(true);

    let mk = |id: &str, sender: &str, msg: &str, chat_id: i64| NotificationItem {
        id: id.into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: sender.into(),
        message: msg.into(),
        timestamp_unix_ms: 10_000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id,
    };

    // 1. Two identical consecutive TDLib messages with distinct IDs are BOTH accepted (burst_count == 2),
    //    while cross-source Windows Toast duplicate within 3.5s is suppressed.
    assert!(sm.push_notification(mk("td_101_1", "Rina", "[Foto]", 101), 10_000));
    assert!(sm.push_notification(mk("td_101_2", "Rina", "[Foto]", 101), 10_400));
    assert_eq!(sm.active_notif_burst_count(), 2);
    assert!(!sm.push_notification(mk("42", "Rina", "[Foto]", 0), 10_900));
    assert_eq!(sm.active_notif_burst_count(), 2);

    // 2. Repeated set_approval_pending_at(false, ...) during NotifCompact must NEVER bounce or wipe!
    //    (2nd message refreshed notif_entered_ms to 10_400, so 14_700 = 4.3s >= 4.2s)
    sm.tick(14_700, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifCompact);
    sm.set_approval_pending_at(false, 15_000);
    assert_eq!(sm.current_surface, IslandSurface::NotifCompact);
    assert_eq!(sm.notif_queue_len(), 1);

    // 3. SystemHud interrupting NotifCompact recovers cleanly back to NotifCompact (no blank HUD deadlock!)
    sm.push_hud(
        HudEvent {
            kind: HudKind::Volume,
            value: 50,
            is_muted: false,
            label: "Volume".into(),
            timestamp_ms: 15_200,
        },
        15_200,
    );
    assert_eq!(sm.current_surface, IslandSurface::SystemHud);
    sm.tick(17_200, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifCompact);
    assert!(sm.active_notification.is_some());

    // 4. Real AgentApproval true -> false restores queued chat with fresh now_ms timer
    sm.set_approval_pending_at(true, 17_500);
    assert_eq!(sm.current_surface, IslandSurface::AgentApproval);
    sm.set_approval_pending_at(false, 25_000);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    sm.tick(26_000, &settings, false);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);

    // 5. dismiss_all_notifications clears queue completely, and reopen_notification bypasses dedupe within 5s
    sm.dismiss_all_notifications();
    assert_eq!(sm.notif_queue_len(), 0);
    assert_eq!(sm.current_surface, IslandSurface::MediaPill);
    sm.reopen_notification(mk("td_101_2", "Rina", "[Foto]", 101), 26_500);
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.notif_queue_len(), 1);
}

#[test]
fn persistent_unread_inbox_archives_on_timeout_merges_and_reopens_cleanly() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();

    let mk_chat = |id: &str, app: &str, sender: &str, msg: &str, chat_id: i64| NotificationItem {
        id: id.into(),
        app_name: app.into(),
        primary_app_id: app.into(),
        sender: sender.into(),
        message: msg.into(),
        timestamp_unix_ms: 10_000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id,
    };

    // Push 2 messages from Rina + 1 from Budi + 1 non-chat alert
    assert!(sm.push_notification(mk_chat("td_1_1", "Telegram", "Rina", "Pesan 1", 1), 10_000));
    assert!(sm.push_notification(mk_chat("td_1_2", "Telegram", "Rina", "Pesan 2", 1), 10_100));
    assert!(sm.push_notification(mk_chat("wa_2_1", "WhatsApp", "Budi", "Halo", 0), 10_200));
    assert!(sm.push_notification(
        NotificationItem {
            id: "sys_1".into(),
            app_name: "Calendar".into(),
            primary_app_id: "Calendar".into(),
            sender: "Meeting".into(),
            message: "10 menit lagi".into(),
            timestamp_unix_ms: 10_300,
            is_chat: false,
            accent_hex: "#FF9F0A".into(),
            chat_id: 0,
        },
        10_300,
    ));

    // Expire all 3 items naturally without clicking X -> ONLY the 2 chat conversations archive into unread_inbox (total 3 unread msgs)
    sm.tick(15_000, &settings, false); // Rina -> Budi
    sm.tick(20_000, &settings, false); // Budi -> Calendar
    sm.tick(25_000, &settings, false); // Calendar -> Compact
    sm.tick(30_000, &settings, false); // Calendar -> Idle
    assert_eq!(sm.current_surface, IslandSurface::Idle);
    assert_eq!(sm.unread_conversation_count(), 2);
    assert_eq!(sm.unread_chat_count(), 3);

    // New message from Rina pulls her 2 unread messages out of inbox and merges to burst_count == 3
    assert!(sm.push_notification(mk_chat("td_1_3", "Telegram", "Rina", "Pesan 3", 1), 35_000));
    assert_eq!(sm.active_notif_burst_count(), 3);
    assert_eq!(sm.unread_conversation_count(), 1); // Budi still in unread_inbox
    assert_eq!(sm.unread_chat_count(), 1);

    // Explicitly dismissing Rina marks her read (does NOT re-archive into unread_inbox)
    sm.dismiss_notification_at(36_000);
    assert_eq!(sm.unread_conversation_count(), 1);
    assert_eq!(sm.unread_chat_count(), 1);

    // Clicking the permanent unread badge opens Budi straight into NotifExpanded
    assert!(sm.open_unread_inbox_queue(37_000));
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.active_notification.as_ref().unwrap().sender, "Budi");
    assert_eq!(sm.unread_chat_count(), 0);

    // Opening Tray panel while Budi is still active archives Budi back into unread_inbox instead of losing it
    sm.open_panel(6, 38_000);
    assert_eq!(sm.current_surface, IslandSurface::TrayPanel);
    assert_eq!(sm.unread_conversation_count(), 1);
    assert_eq!(sm.unread_chat_count(), 1);

    // "Tandai Dibaca" / "Hapus Semua" clears unread inbox cleanly
    sm.mark_all_read();
    assert_eq!(sm.unread_chat_count(), 0);

    // Per-row delete (`remove_unread_at`) removes only the chosen conversation and leaves the rest intact
    assert!(sm.sync_unread_chat(mk_chat("td_d1", "Telegram", "Alpha", "Pesan A", 301), 5));
    assert!(sm.sync_unread_chat(mk_chat("td_d2", "Telegram", "Beta", "Pesan B", 302), 3));
    assert_eq!(sm.unread_conversation_count(), 2);
    assert_eq!(sm.unread_chat_count(), 8);
    let removed = sm.remove_unread_at(0, 39_000).expect("remove first unread");
    assert!(removed.chat_id == 301 || removed.chat_id == 302);
    assert_eq!(sm.unread_conversation_count(), 1);
    assert!(sm.remove_unread_at(99, 39_100).is_none());
    sm.mark_all_read();

    // Regression: reopen_notification preserves unread_count & never duplicates an active conversation
    assert!(sm.push_notification(mk_chat("td_9_1", "Telegram", "Dina", "Hai 1", 9), 40_000));
    assert!(sm.push_notification(mk_chat("td_9_2", "Telegram", "Dina", "Hai 2", 9), 40_100));
    sm.tick(45_000, &settings, false); // -> Compact
    sm.tick(50_000, &settings, false); // -> archived with unread_count == 2
    assert_eq!(sm.unread_chat_count(), 2);
    let dina_item = sm.unread_inbox()[0].item.clone();
    sm.reopen_notification(dina_item.clone(), 51_000);
    assert_eq!(sm.active_notif_burst_count(), 2);
    assert_eq!(sm.notif_queue_len(), 1);
    assert_eq!(sm.unread_chat_count(), 0);
    // Reopening the SAME active conversation again must NOT create a duplicate queue entry
    sm.reopen_notification(dina_item, 51_500);
    assert_eq!(sm.notif_queue_len(), 1);
    assert_eq!(sm.active_notif_burst_count(), 2);
    sm.dismiss_all_notifications();

    // Regression: queue overflow (>20) archives evicted chats to unread_inbox, and open_unread_inbox_queue
    // drains only MAX_NOTIF_QUEUE (20) leaving remaining unread chats safely in unread_inbox.
    for i in 1..=25_i64 {
        assert!(sm.push_notification(
            mk_chat(&format!("td_bulk_{}", i), "Telegram", &format!("User{}", i), "Halo", 1000 + i),
            60_000 + i * 10
        ));
    }
    assert_eq!(sm.notif_queue_len(), 20);
    assert_eq!(sm.unread_conversation_count(), 5);
    assert!(sm.open_unread_inbox_queue(70_000));
    assert_eq!(sm.notif_queue_len(), 20);
    assert_eq!(sm.unread_conversation_count(), 5);
}

// =========================================================================
// 11. Scrollable Multi-Message Telegram Chat, Outgoing Reply & Scene/Pin Upgrades
// =========================================================================

#[test]
fn telegram_multi_message_history_scroll_and_live_outgoing_reply() {
    let settings = AppSettings::default();
    let mut sm = DynamicIslandStateMachine::default();
    let mk_tg = |id: &str, msg: &str, ts: i64| NotificationItem {
        id: id.into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.Desktop".into(),
        sender: "Rina".into(),
        message: msg.into(),
        timestamp_unix_ms: ts,
        is_chat: true,
        accent_hex: "#2AABEE".into(),
        chat_id: 4242,
    };

    // 1st message -> history len 1, expanded height 176 (fits 1..3-line single bubble cleanly)
    assert!(sm.push_notification(mk_tg("m1", "Halo bang", 10_000), 10_000));
    assert_eq!(sm.active_chat_history().len(), 1);
    let s1 = sm.compute_shape(&settings);
    assert!((s1.height - 176.0).abs() < 0.01);

    // 2nd message from SAME sender -> preserves BOTH messages (no truncation bug!), height grows to 214
    assert!(sm.push_notification(mk_tg("m2", "Jadi meeting jam 3?", 10_200), 10_200));
    assert_eq!(sm.active_chat_history().len(), 2);
    assert_eq!(sm.active_chat_history()[0].text, "Halo bang");
    assert_eq!(sm.active_chat_history()[1].text, "Jadi meeting jam 3?");
    let s2 = sm.compute_shape(&settings);
    assert!((s2.height - 214.0).abs() < 0.01);

    // 3rd, 4th, 5th messages -> full history preserved, height expands to 256, scroll starts at bottom (0)
    assert!(sm.push_notification(mk_tg("m3", "Sekalian bawa dokumen", 10_400), 10_400));
    assert!(sm.push_notification(mk_tg("m4", "Atau mau online aja?", 10_600), 10_600));
    assert!(sm.push_notification(mk_tg("m5", "Kabarin ya", 10_800), 10_800));
    assert_eq!(sm.active_chat_history().len(), 5);
    assert_eq!(sm.chat_scroll_offset(), 0);
    let s5 = sm.compute_shape(&settings);
    assert!((s5.height - 256.0).abs() < 0.01);

    // Scrolling up reveals older messages and clamps safely to history.len() - 1
    assert!(sm.scroll_active_chat(2, 11_000));
    assert_eq!(sm.chat_scroll_offset(), 2);
    assert!(sm.scroll_active_chat(100, 11_100));
    assert_eq!(sm.chat_scroll_offset(), 4);
    assert!(!sm.scroll_active_chat(1, 11_200)); // already at oldest

    // Scrolling back down to latest
    assert!(sm.scroll_active_chat(-10, 11_300));
    assert_eq!(sm.chat_scroll_offset(), 0);

    // Outgoing quick-reply appends a right-aligned sent bubble and keeps chat open & at bottom
    assert!(sm.append_outgoing_reply("Oke gas, online jam 3!".to_string(), 12_000));
    assert_eq!(sm.current_surface, IslandSurface::NotifExpanded);
    assert_eq!(sm.chat_scroll_offset(), 0);
    let hist = sm.active_chat_history();
    assert_eq!(hist.len(), 6);
    assert!(hist[5].is_outgoing);
    assert_eq!(hist[5].text, "Oke gas, online jam 3!");
    assert!(!hist[0].is_outgoing);

    // Natural expiry archives ALL 6 messages in unread_inbox, and reopening restores all 6
    sm.tick(25_000, &settings, false); // NotifExpanded -> NotifCompact
    sm.tick(35_000, &settings, false); // NotifCompact -> Idle (archived)
    assert_eq!(sm.unread_inbox().len(), 1);
    assert_eq!(sm.unread_inbox()[0].history.len(), 6);

    assert!(sm.open_unread_inbox_queue(40_000));
    assert_eq!(sm.active_chat_history().len(), 6);
    assert_eq!(sm.active_chat_history()[0].text, "Halo bang");
    assert!(sm.active_chat_history()[5].is_outgoing);

    // Regression: reopen_notification from unread_inbox with >=2 incoming + 1 outgoing must NOT duplicate lines
    sm.tick(55_000, &settings, false);
    sm.tick(65_000, &settings, false);
    assert_eq!(sm.unread_inbox().len(), 1);
    let archived_item = sm.unread_inbox()[0].item.clone();
    sm.reopen_notification(archived_item, 70_000);
    assert_eq!(sm.active_chat_history().len(), 6);
    assert!(sm.active_chat_history()[5].is_outgoing);
    assert_eq!(sm.active_chat_history()[5].text, "Oke gas, online jam 3!");

    // Regression: two identical consecutive same-source messages (e.g. "[Foto]" x2) both appear in bubbles
    assert!(sm.push_notification(mk_tg("p1", "[Foto]", 80_000), 80_000));
    assert!(sm.push_notification(mk_tg("p2", "[Foto]", 80_200), 80_200));
    assert_eq!(sm.active_chat_history().len(), 8);
    assert_eq!(sm.active_chat_history()[6].text, "[Foto]");
    assert_eq!(sm.active_chat_history()[7].text, "[Foto]");
}

#[test]
fn desktop_notes_pin_ordering_and_quick_filter() {
    let mk_item = |name: &str, path: &str, cat: DesktopNoteCategory| DesktopNoteItem {
        name: name.into(),
        full_path: path.into(),
        ext_label: "APP".into(),
        category: cat,
        is_dir: false,
        icon_png: None,
    };
    let items = vec![
        mk_item("Arc", r"C:\Desk\Arc.lnk", DesktopNoteCategory::Apps),
        mk_item("Brave", r"C:\Desk\Brave.lnk", DesktopNoteCategory::Apps),
        mk_item("Zed", r"C:\Desk\Zed.lnk", DesktopNoteCategory::Apps),
        mk_item("Notes.txt", r"C:\Desk\Notes.txt", DesktopNoteCategory::Files),
    ];
    let pinned = vec![r"c:\desk\zed.lnk".to_string()]; // case-insensitive Windows path match

    // Pinned item floats to the top while remaining items preserve alphabetical order
    let ordered = filter_and_sort_desktop_notes(&items, DesktopNoteCategory::Apps, "", &pinned);
    assert_eq!(ordered.len(), 3);
    assert_eq!(ordered[0].0.name, "Zed");
    assert!(ordered[0].1);
    assert_eq!(ordered[1].0.name, "Arc");
    assert!(!ordered[1].1);
    assert_eq!(ordered[2].0.name, "Brave");
    assert!(!ordered[2].1);

    // Case-insensitive query filters both name and ext_label
    let searched = filter_and_sort_desktop_notes(&items, DesktopNoteCategory::Apps, "rav", &pinned);
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].0.name, "Brave");
}

#[test]
fn lofi4_scene_anchors_stay_within_normalized_bounds() {
    let rects = [
        LOFI4_SCENE.wall_calendar,
        LOFI4_SCENE.center_monitor,
        LOFI4_SCENE.laptop_screen,
        LOFI4_SCENE.left_blinds_card,
        LOFI4_SCENE.anim_blinds_clock,
        LOFI4_SCENE.anim_cat_center,
        LOFI4_SCENE.anim_cat_right,
        LOFI4_SCENE.anim_lamp_soot,
        LOFI4_SCENE.anim_keyboard,
    ];
    for r in rects {
        assert!(r.x >= 0.0 && r.y >= 0.0, "negative origin: {:?}", r);
        assert!(r.w > 0.0 && r.h > 0.0, "non-positive size: {:?}", r);
        assert!(r.right() <= 1.001 && r.bottom() <= 1.001, "exceeds 1.0: {:?}", r);
    }
}

#[test]
fn v4_fase1_ssh_config_parser_and_remote_window_launcher() {
    use island_core::launcher_index::{
        is_valid_ssh_alias, parse_ssh_config_hosts, search_launcher_v4, IndexedApp, IndexedRemote,
        IndexedWindow, LauncherCategory, RemoteKind,
    };
    use island_core::{HardwareSnapshot, VpnStatusSnapshot};

    let ssh_cfg = r#"
        # Comment line
        Host *
            ServerAliveInterval 60

        Host dev-docker
            HostName 198.51.100.5
            User dev

        Host prod-vm staging-vm
            HostName 203.0.113.10
            User ubuntu

        Match host *.internal
            User ops

        Host bad;inject
            HostName 192.0.2.4
    "#;
    let ssh_hosts = parse_ssh_config_hosts(ssh_cfg);
    assert_eq!(ssh_hosts.len(), 3);
    assert_eq!(ssh_hosts[0].name, "dev-docker");
    assert_eq!(ssh_hosts[0].kind, RemoteKind::Ssh);
    assert!(ssh_hosts[0].subtitle.contains("dev@198.51.100.5"));
    assert_eq!(ssh_hosts[1].name, "prod-vm");
    assert!(ssh_hosts[1].subtitle.contains("ubuntu@203.0.113.10"));
    assert_eq!(ssh_hosts[2].name, "staging-vm");
    assert!(is_valid_ssh_alias("prod-vm"));
    assert!(!is_valid_ssh_alias("-oProxyCommand=evil"));
    assert!(!is_valid_ssh_alias("host;whoami"));

    let mut remotes = ssh_hosts;
    remotes.push(IndexedRemote {
        name: "Prod-DB-01".into(),
        kind: RemoteKind::Rdp,
        target: r"C:\Users\Me\Desktop\Prod-DB-01.rdp".into(),
        subtitle: "RDP · Desktop".into(),
    });
    let windows = vec![
        IndexedWindow {
            hwnd: 1001,
            title: "Prod-DB-01 - Remote Desktop Connection".into(),
            app_name: "mstsc".into(),
            exe_path: r"C:\Windows\System32\mstsc.exe".into(),
            is_foreground: false,
        },
        IndexedWindow {
            hwnd: 1002,
            title: "Budget_2026.xlsx - Excel".into(),
            app_name: "EXCEL".into(),
            exe_path: r"C:\Program Files\Excel.exe".into(),
            is_foreground: true,
        },
    ];
    let apps = vec![IndexedApp {
        name: "Brave Browser".into(),
        target_path: "brave.exe".into(),
        subtitle: "Browser".into(),
        icon_png: None,
    }];

    // `@` prefix restricts to Window Switcher
    let w_only = search_launcher_v4("@ budget", &apps, &remotes, &windows, 0);
    assert_eq!(w_only.len(), 1);
    assert_eq!(w_only[0].category, LauncherCategory::Window);
    assert_eq!(w_only[0].payload, "1002");

    // `ssh ` prefix filters SSH remotes
    let ssh_only = search_launcher_v4("ssh prod", &apps, &remotes, &windows, 0);
    assert!(!ssh_only.is_empty());
    assert_eq!(ssh_only[0].category, LauncherCategory::Remote);
    assert_eq!(ssh_only[0].payload, "ssh:prod-vm");

    // `rdp ` prefix filters RDP remotes
    let rdp_only = search_launcher_v4("rdp prod", &apps, &remotes, &windows, 2);
    assert_eq!(rdp_only.len(), 1);
    assert_eq!(rdp_only[0].payload, r"rdp:C:\Users\Me\Desktop\Prod-DB-01.rdp");

    // Clean Temp built-in searchable
    let clean = search_launcher_v4("temp", &apps, &remotes, &windows, 4);
    assert!(clean.iter().any(|e| e.payload == "sys:clean_temp"));

    // VPN & Hardware Guard helpers
    let vpn = VpnStatusSnapshot {
        globalprotect_up: true,
        tailscale_up: true,
        other_vpn_name: None,
    };
    assert_eq!(vpn.short_badge(), "GP+TS");
    assert!(vpn.any_active());

    let hw = HardwareSnapshot {
        ram_used_gb: 13.5,
        ram_total_gb: 15.4,
        disk_free_gb: 9.3,
        disk_total_gb: 237.0,
        vpn,
        ..Default::default()
    };
    assert!(hw.is_ram_high());
    assert!(hw.is_disk_low());
    assert!(hw.has_guard_warning());
}

#[test]
fn v4_fase2_plain_text_clipboard_filter_and_obsidian_capture() {
    use island_core::launcher_index::{search_launcher_v4, LauncherCategory};
    use island_core::{
        filter_clipboard_entries, format_obsidian_quick_note_line, normalize_plain_text,
        ClipboardEntry,
    };

    // Plain text normalizer strips BOM, zero-width chars, CRLF, and trailing spaces
    let raw = "\u{FEFF}Baris 1\u{200B}   \r\nBaris 2\t \r\n";
    assert_eq!(normalize_plain_text(raw), "Baris 1\nBaris 2");

    // Smart Clipboard filter preserves original indices and supports `img` keyword
    let items = vec![
        ClipboardEntry {
            text: "SELECT * FROM orders".into(),
            copied_at: "10:01".into(),
            is_pinned: true,
            ..Default::default()
        },
        ClipboardEntry {
            text: "Gambar 1920×1080 · 10:02".into(),
            copied_at: "10:02".into(),
            is_image: true,
            image_w: 1920,
            image_h: 1080,
            ..Default::default()
        },
        ClipboardEntry {
            text: "ssh prod-vm".into(),
            copied_at: "10:03".into(),
            ..Default::default()
        },
    ];
    let img_hits = filter_clipboard_entries(&items, "img");
    assert_eq!(img_hits.len(), 1);
    assert_eq!(img_hits[0].0, 1);

    let ssh_hits = filter_clipboard_entries(&items, "PROD");
    assert_eq!(ssh_hits.len(), 1);
    assert_eq!(ssh_hits[0].0, 2);

    // Obsidian quick note formatter
    let md = format_obsidian_quick_note_line("10:15", "Cek backup DB\r\nVerifikasi log").unwrap();
    assert_eq!(md, "- **10:15** Cek backup DB\n  Verifikasi log\n");
    assert!(format_obsidian_quick_note_line("10:15", "   \r\n  ").is_none());

    // Atelier Lens `+ ` prefix -> Note + OCR/Plain built-ins
    let note_res = search_launcher_v4("+ Review PR #42", &[], &[], &[], 0);
    assert_eq!(note_res.len(), 1);
    assert_eq!(note_res[0].category, LauncherCategory::Note);
    assert_eq!(note_res[0].payload, "Review PR #42");

    let ocr_res = search_launcher_v4("ocr", &[], &[], &[], 0);
    assert!(ocr_res.iter().any(|e| e.payload == "sys:screen_ocr"));
    let plain_res = search_launcher_v4("plain", &[], &[], &[], 0);
    assert!(plain_res.iter().any(|e| e.payload == "sys:paste_plain"));
}

#[test]
fn v4_fase3_virtual_desktop_parser_and_shift_drag_snap_zones() {
    use island_core::{
        compute_snap_zone_rect, hit_test_snap_zone, parse_virtual_desktop_registry, AgentRunState,
        ScreenRectI, SnapZoneKind,
    };

    // Empty registry defaults safely to 1 desktop (index 0)
    let empty = parse_virtual_desktop_registry(&[], &[]);
    assert_eq!(empty.count, 1);
    assert_eq!(empty.current_idx, 0);

    // 3 desktops (48 bytes), current matches 2nd GUID (index 1)
    let mut ids = vec![0u8; 48];
    ids[0..16].fill(0x11);
    ids[16..32].fill(0x22);
    ids[32..48].fill(0x33);
    let cur = vec![0x22u8; 16];
    let vd = parse_virtual_desktop_registry(&ids, &cur);
    assert_eq!(vd.count, 3);
    assert_eq!(vd.current_idx, 1);

    // Shift+Drag Snap Zone hit-testing on 1920x1040 work area
    let work = ScreenRectI {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    assert_eq!(hit_test_snap_zone(work, 120, 500), Some(SnapZoneKind::LeftHalf));
    assert_eq!(hit_test_snap_zone(work, 1800, 500), Some(SnapZoneKind::RightHalf));
    assert_eq!(hit_test_snap_zone(work, 960, 100), Some(SnapZoneKind::Maximize));
    assert_eq!(hit_test_snap_zone(work, 720, 600), Some(SnapZoneKind::Left60));
    assert_eq!(hit_test_snap_zone(work, 1150, 600), Some(SnapZoneKind::Right40));
    assert_eq!(hit_test_snap_zone(work, -10, 500), None);
    assert_eq!(hit_test_snap_zone(work, 1920, 500), None);
    assert_eq!(hit_test_snap_zone(work, 960, 1040), None);

    // Computed Left60 + Right40 share clean gap without overlapping
    let l60 = compute_snap_zone_rect(work, SnapZoneKind::Left60, 8);
    let r40 = compute_snap_zone_rect(work, SnapZoneKind::Right40, 8);
    assert!(l60.right < r40.left);
    assert_eq!(l60.left, 8);
    assert_eq!(r40.right, 1912);
    assert_eq!(AgentRunState::Running.label(), "Aktif");
    assert_eq!(AgentRunState::WaitingApproval.label(), "Izin");
}

#[test]
fn telegram_toast_first_then_tdlib_backfills_chat_id_for_direct_reply() {
    let mut sm = DynamicIslandStateMachine::default();
    let toast = NotificationItem {
        id: "9001".into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: "Rina".into(),
        message: "Halo, sudah sampai?".into(),
        timestamp_unix_ms: 10_000,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id: 0,
    };
    assert!(sm.push_notification(toast, 10_000));
    assert_eq!(sm.active_notification.as_ref().unwrap().chat_id, 0);

    // 300ms later TDLib delivers the same message with authoritative chat_id:
    // dedup suppresses duplicate banner (returns false) BUT backfills chat_id cleanly!
    let td = NotificationItem {
        id: "td_555001_88".into(),
        app_name: "Telegram".into(),
        primary_app_id: "Telegram.TelegramDesktop".into(),
        sender: "Rina".into(),
        message: "Halo, sudah sampai?".into(),
        timestamp_unix_ms: 10_300,
        is_chat: true,
        accent_hex: "#38BDF8".into(),
        chat_id: 555_001,
    };
    assert!(!sm.push_notification(td, 10_300));
    assert_eq!(sm.active_notification.as_ref().unwrap().chat_id, 555_001);
    assert_eq!(sm.notif_queue_len(), 1);

    // Optimistic outgoing reply that fails asynchronously in TDLib is visibly marked inline!
    assert!(sm.append_outgoing_reply("Otw ya!".into(), 10_500));
    assert!(sm.active_chat_history().last().unwrap().is_outgoing);
    assert!(sm.mark_last_outgoing_reply_failed("TDLib 400 — Chat not found", 10_700));
    let last = sm.active_chat_history().last().unwrap();
    assert!(!last.is_outgoing);
    assert!(last.text.contains("Gagal kirim"));
}

#[test]
fn compact_file_index_filters_frecency_and_launcher_v5() {
    use island_core::file_index::*;
    use island_core::launcher_index::*;

    let now = 1_750_000_000_u64;
    let mut b = FileIndexBuilder::with_capacity(32);
    let c = b.push_node(None, "C:", true, false, 0, now).unwrap();
    let users = b.push_node(Some(c), "Users", true, false, 0, now).unwrap();
    let me = b.push_node(Some(users), "Me", true, false, 0, now).unwrap();
    let docs = b.push_node(Some(me), "Documents", true, false, 0, now).unwrap();
    let dl = b.push_node(Some(me), "Downloads", true, false, 0, now).unwrap();
    let proj = b.push_node(Some(me), "Projects", true, false, 0, now).unwrap();

    b.push_node(Some(docs), "Laporan-Q4-2026.pdf", false, false, 2_500_000, now - 1_800);
    b.push_node(Some(dl), "Laporan-Lama.pdf", false, false, 200_000, now - 40 * 86_400);
    b.push_node(Some(dl), "BigISO.iso", false, false, 5_000_000_000, now - 3_600);
    b.push_node(Some(proj), "main.rs", false, false, 18_400, now - 120);
    b.push_node(Some(docs), "main.rs", false, false, 4_000, now - 86_400 * 10);

    let idx = b.finish(12);
    assert_eq!(idx.total_nodes(), 11);
    // Deduplicated string pool: "main.rs" appears twice in nodes, once in unique names!
    assert_eq!(idx.unique_names(), 10);

    // 1. Extension + modified-date filter (`ext:pdf dm:today`)
    let pdfs_today = idx.search("ext:pdf dm:today", now, None, 10);
    assert_eq!(pdfs_today.len(), 1);
    assert_eq!(pdfs_today[0].name, "Laporan-Q4-2026.pdf");
    assert_eq!(pdfs_today[0].full_path, r"C:\Users\Me\Documents\Laporan-Q4-2026.pdf");

    // 2. Large-file (>4 GiB overflow table) size filter (`size:>4gb`)
    let huge = idx.search("size:>4gb", now, None, 10);
    assert_eq!(huge.len(), 1);
    assert_eq!(huge[0].name, "BigISO.iso");
    assert_eq!(huge[0].size_bytes, 5_000_000_000);

    // 3. `in:` path filter & `type:dir`
    let in_dl = idx.search("laporan in:downloads", now, None, 10);
    assert_eq!(in_dl.len(), 1);
    assert_eq!(in_dl[0].name, "Laporan-Lama.pdf");
    let dirs = idx.search("proj type:dir", now, None, 10);
    assert_eq!(dirs.len(), 1);
    assert!(dirs[0].is_dir);

    // 4. Exponential-decay Frecency lifts frequently visited copy of same-named file to #1
    let mut frec = FrecencyStore::default();
    frec.record_visit(
        r"C:\Users\Me\Documents\main.rs",
        "main.rs",
        FrecencyKind::File,
        now - 120,
    );
    frec.record_visit(
        r"C:\Users\Me\Documents\main.rs",
        "main.rs",
        FrecencyKind::File,
        now - 60,
    );
    // Within 30s repeat gap -> deduped cleanly
    let w_before = frec.boost_score(r"C:\Users\Me\Documents\main.rs", now);
    frec.record_visit(
        r"C:\Users\Me\Documents\main.rs",
        "main.rs",
        FrecencyKind::File,
        now - 45,
    );
    assert_eq!(frec.boost_score(r"C:\Users\Me\Documents\main.rs", now), w_before);

    let mains = idx.search("f main.rs", now, Some(&frec), 10);
    assert_eq!(mains.len(), 2);
    assert_eq!(mains[0].full_path, r"C:\Users\Me\Documents\main.rs");

    // 5. Atelier Lens v5 maps file search syntax automatically to File results
    assert!(is_file_search_syntax("ext:pdf dm:today"));
    assert!(is_file_search_syntax("f laporan"));
    let v5 = search_launcher_v5("f main.rs", &[], &[], &[], &mains, Some(&frec), now, 0);
    assert!(!v5.is_empty());
    assert_eq!(v5[0].category, LauncherCategory::File);
    assert_eq!(v5[0].payload, r"C:\Users\Me\Documents\main.rs");

    // 6. Regression: Remote/App frecency entries must NEVER pollute top_recent_paths (File tab)
    frec.record_visit("rdp:prod-db", "prod-db", FrecencyKind::Remote, now - 10);
    frec.record_visit("ssh:oracle-vm", "oracle-vm", FrecencyKind::Remote, now - 5);
    frec.record_visit(r"C:\Program Files\Code\Code.exe", "Code", FrecencyKind::App, now - 2);
    frec.record_visit(r"C:\Users\Me\Projects", "Projects", FrecencyKind::Folder, now - 1);
    let recent_files = frec.top_recent_paths(now, 10);
    assert_eq!(recent_files.len(), 2);
    assert!(recent_files.iter().all(|e| matches!(e.kind, FrecencyKind::File | FrecencyKind::Folder)));
    assert!(!recent_files.iter().any(|e| e.key.starts_with("rdp:") || e.key.starts_with("ssh:")));

    // 7. Regression: save_to + load_from roundtrip & non-finite weight sanitization
    let tmp_frec = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("frecency_rt.json");
    let _ = std::fs::remove_file(&tmp_frec);
    frec.save_to(&tmp_frec).expect("save frecency");
    let reloaded = FrecencyStore::load_from(&tmp_frec, now);
    assert_eq!(reloaded.top_recent_paths(now, 10).len(), 2);
    let _ = std::fs::remove_file(&tmp_frec);

    // 8. Regression: quoted `in:"Program Files"` & forward-slash normalization + equal-score tie-pruning
    let mut b2 = FileIndexBuilder::with_capacity(64);
    let c2 = b2.push_node(None, "C:", true, false, 0, now).unwrap();
    let pf = b2.push_node(Some(c2), "Program Files", true, false, 0, now).unwrap();
    for i in 0..25_u64 {
        b2.push_node(
            Some(pf),
            &format!("doc-{:02}.pdf", i),
            false,
            false,
            1_024,
            now - (25 - i) * 60,
        );
    }
    let idx2 = b2.finish(3);
    // All 25 PDFs are same-day (equal score); newest (`doc-24.pdf`) MUST win when limit=5!
    let top5 = idx2.search(r#"ext:pdf in:"Program Files""#, now, None, 5);
    assert_eq!(top5.len(), 5);
    assert_eq!(top5[0].name, "doc-24.pdf");
    // Forward-slash normalization (`in:c:/program`) also matches Windows backslashes
    let slash_q = idx2.search("ext:pdf in:c:/program", now, None, 3);
    assert_eq!(slash_q.len(), 3);
    assert_eq!(slash_q[0].name, "doc-24.pdf");

    // 9. Go-Global EN/ID i18n deserialization, loose parsing & backward compatibility
    use island_core::i18n::AppLanguage;
    assert_eq!(AppLanguage::default(), AppLanguage::Id);
    assert_eq!(AppLanguage::from_str_loose("en-US"), Some(AppLanguage::En));
    assert_eq!(AppLanguage::from_str_loose("en_US"), Some(AppLanguage::En));
    assert_eq!(AppLanguage::from_str_loose("id_ID"), Some(AppLanguage::Id));
    assert_eq!(AppLanguage::from_str_loose("English"), Some(AppLanguage::En));
    assert_eq!(AppLanguage::from_str_loose("id"), Some(AppLanguage::Id));
    assert_eq!(AppLanguage::from_str_loose("fr"), None);
    assert_eq!(AppLanguage::En.tr("Hapus Semua", "Clear All"), "Clear All");
    assert_eq!(AppLanguage::Id.tr("Hapus Semua", "Clear All"), "Hapus Semua");
    assert_eq!(serde_json::to_string(&AppLanguage::En).unwrap(), "\"en\"");
    assert_eq!(serde_json::to_string(&AppLanguage::Id).unwrap(), "\"id\"");
    let parsed_en: AppSettings = serde_json::from_str(r#"{"Language":"en"}"#).unwrap();
    assert_eq!(parsed_en.language, AppLanguage::En);
    let parsed_int: AppSettings = serde_json::from_str(r#"{"Language":1}"#).unwrap();
    assert_eq!(parsed_int.language, AppLanguage::En);
    let parsed_unknown: AppSettings = serde_json::from_str(r#"{"Language":"xx"}"#).unwrap();
    assert_eq!(parsed_unknown.language, AppLanguage::Id);
    let parsed_legacy: AppSettings = serde_json::from_str(r##"{"AccentHex":"#0A84FF"}"##).unwrap();
    assert_eq!(parsed_legacy.language, AppLanguage::Id);
}
