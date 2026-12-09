use crate::dock::DockController;
use island_core::settings::{AppSettings, DockBehaviorMode};
use island_core::state_machine::{DeviceAlertKind, IslandSurface, NotificationItem};
use island_core::parsers::create_wellness_reminder;
use island_win::d2d::{D2dContext, LayeredSurface};
use island_win::dock_draw::{draw_dock_frame, DockIconEntry, DockViewState, DOCK_CANVAS_H_DIP, DOCK_CANVAS_W_DIP};
use island_win::notch_draw::{AgentApprovalView, draw_notch_frame, NotchViewState};
use island_win::services::agent_pipe::{AgentDecision, AgentPipeEvent, AgentPipeServer};
use island_win::services::audio_hud::AudioHudController;
use island_win::services::hardware::HardwareMonitor;
use island_win::services::http::winhttp_get_text;
use island_win::services::launcher::extract_exe_icon_png;
use island_win::services::privacy::poll_privacy_consent;
use island_win::services::sfx::build_wav;
use island_win::services::shelf_share::LocalShareServer;
use island_win::services::sqlite_notif::UniversalNotifWatcher;
use island_win::services::td_ipc::TdStatusSnapshot;
use island_win::services::tray_panel::scan_real_tray_icons;
use island_win::services::weather_todo::WeatherTodoStore;
use island_win::settings_draw::{
    draw_settings_frame, draw_tg_login_frame, TgLoginViewState, SETTINGS_H_DIP, SETTINGS_W_DIP,
    TG_LOGIN_H_DIP, TG_LOGIN_W_DIP,
};
use island_win::system::{is_foreground_fullscreen, now_unix_ms};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

/// Headless M4 live-service verification suite (runs staged in Medium-IL, writes report file).
pub fn run_service_smoke_tests(report_path: &Path) -> i32 {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let failed = {
        let mut lines = Vec::new();
        let mut failed = 0;

    // 1. Hardware + Audio + Privacy
    let mut hw = HardwareMonitor::new();
    let snap = hw.poll_hardware(true);
    let audio = AudioHudController::new();
    let priv_snap = poll_privacy_consent();
    lines.push(format!(
        "HARDWARE: cpu={:.1}% gpu={:.1}% ram={:.1}/{:.1}GB bat={}% wifi={}",
        snap.cpu_load, snap.gpu_load, snap.ram_used_gb, snap.ram_total_gb, snap.battery_percent, snap.wifi_online
    ));
    lines.push(format!(
        "AUDIO_HUD: vol={}% muted={} mic_muted={} bright={}% supported={}",
        audio.volume_percent, audio.volume_muted, audio.mic_muted, audio.brightness_percent, audio.brightness_supported
    ));
    lines.push(format!(
        "PRIVACY: mic_active={}({}) cam_active={}({})",
        priv_snap.is_mic_active, priv_snap.mic_app, priv_snap.is_cam_active, priv_snap.cam_app
    ));
    if snap.ram_total_gb <= 0.5 {
        failed += 1;
        lines.push("FAIL: RAM total not read".into());
    }

    // 2. Universal Windows Notifications SQLite (wpndatabase.db via winsqlite3.dll)
    let mut notif = UniversalNotifWatcher::new();
    let _ = notif.poll_once();
    lines.push(format!("SQLITE_NOTIF: history_count={}", notif.history.len()));

    // 3. Tray Icons real scan
    let trays = scan_real_tray_icons();
    let with_png = trays.iter().filter(|t| t.icon_png.is_some()).count();
    lines.push(format!("TRAY_ICONS: count={} with_png={}", trays.len(), with_png));

    // 4. LocalShare QR HTTP server loopback download test
    let tmp_file = report_path.with_extension("share-test.txt");
    let payload = "IslandNativeV3-QR-Share-Payload-OK";
    let _ = std::fs::write(&tmp_file, payload);
    let mut share = LocalShareServer::default();
    if let Some(qr) = share.start(&tmp_file.to_string_lossy(), true) {
        let mut dl_ok = false;
        if let Some(rest) = qr.url.strip_prefix("http://") {
            if let Some((host_port, req_path)) = rest.split_once('/') {
                if let Ok(mut s) = TcpStream::connect(host_port) {
                    let req = format!(
                        "GET /{} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                        req_path, host_port
                    );
                    let _ = s.write_all(req.as_bytes());
                    let mut resp = String::new();
                    let _ = s.read_to_string(&mut resp);
                    dl_ok = resp.contains("200 OK") && resp.contains(payload);
                }
            }
        }
        lines.push(format!(
            "LOCAL_SHARE_QR: qr_size={}x{} url={} download_ok={}",
            qr.size, qr.size, qr.url, dl_ok
        ));
        if !dl_ok {
            failed += 1;
        }
    } else {
        failed += 1;
        lines.push("FAIL: LocalShareServer failed to start".into());
    }
    share.stop();
    let _ = std::fs::remove_file(&tmp_file);

    // 5. WinHTTP live weather (Open-Meteo) & lrclib lyrics check
    let mut wt = WeatherTodoStore::load(report_path.parent().unwrap_or_else(|| Path::new(".")));
    let w = wt.fetch_weather_blocking(now_unix_ms());
    lines.push(format!(
        "WEATHER: available={} temp={:.1}C cond={} city={}",
        w.available, w.temp_c, w.condition, w.city
    ));
    let lrc_ok = winhttp_get_text(
        "https://lrclib.net/api/get?track_name=Starboy&artist_name=The%20Weeknd",
        "IslandNativeV3/3.0",
        4000,
    )
    .map(|b| b.contains("syncedLyrics") || b.contains("plainLyrics"))
    .unwrap_or(false);
    lines.push(format!("LYRICS_LRCLIB: ok={}", lrc_ok));

    // 6. SFX WAV synthesis check
    let wav = build_wav(&[(587.33, 75), (880.0, 105)], 0.18);
    let wav_ok = wav.len() > 1000 && &wav[..4] == b"RIFF" && &wav[8..12] == b"WAVE";
    lines.push(format!("SFX_WAV: bytes={} ok={}", wav.len(), wav_ok));
    if !wav_ok {
        failed += 1;
    }

    // 7. Agent Named Pipe round-trip (isolated test pipe name so live v2/v3 isn't disturbed)
    let (ev_tx, ev_rx) = mpsc::channel();
    let test_pipe = format!(r"\\.\pipe\IslandNative-V3-SmokeTest-{}", std::process::id());
    let pipe = AgentPipeServer::start_with_name(test_pipe, ev_tx);
    std::thread::sleep(Duration::from_millis(120));
    let pname = pipe.pipe_name.clone();
    let client_handle = std::thread::spawn(move || -> String {
        if let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).open(&pname) {
            let msg = "{\"hook_event_name\":\"PermissionRequest\",\"tool_name\":\"Bash\",\"tool_input\":{\"command\":\"cargo test\"},\"cwd\":\"v3\"}\n";
            let _ = f.write_all(msg.as_bytes());
            let _ = f.flush();
            let mut out = String::new();
            let _ = f.read_to_string(&mut out);
            out
        } else {
            String::new()
        }
    });

    let mut pipe_ok = false;
    if let Ok(AgentPipeEvent::ApprovalRequest { view, responder, .. }) =
        ev_rx.recv_timeout(Duration::from_secs(3))
    {
        if view.tool_name == "Bash" && view.command_preview == "cargo test" {
            if let Ok(mut g) = responder.lock() {
                if let Some(tx) = g.take() {
                    let _ = tx.send(AgentDecision::AllowOnce);
                }
            }
        }
    }
    if let Ok(resp) = client_handle.join() {
        pipe_ok = resp.contains("\"decision\":\"allow\"");
        lines.push(format!("AGENT_PIPE: name={} resp={} ok={}", pipe.pipe_name, resp.trim(), pipe_ok));
    }
    if !pipe_ok {
        failed += 1;
    }

    // 8. E2E Interactive Hit-Map, Icon Extraction, Settings/TG Layout & Dock Peek Settle Check
    let mut ui_ok = true;
    let mut ui_notes = Vec::new();
    let explorer_png = extract_exe_icon_png(r"C:\Windows\explorer.exe");
    let png_valid = explorer_png
        .as_ref()
        .map(|b| b.len() > 64 && &b[..4] == b"\x89PNG")
        .unwrap_or(false);
    if !png_valid {
        ui_ok = false;
        ui_notes.push("explorer_icon_png_invalid");
    }

    // Fullscreen detector must not trigger on headless/desktop environment
    let fs_now = is_foreground_fullscreen(HWND::default());
    lines.push(format!("FULLSCREEN_CHECK: desktop_or_fg_fullscreen={}", fs_now));

    if let Ok(d2d) = D2dContext::new() {
        let settings = AppSettings::default();
        if let Ok(mut surf) = LayeredSurface::new(&d2d, 540, 392, 1.0) {
            // 8a. Chat notification hit boxes (reply box, send btn, open_app_btn, close_btn)
            let mut v = NotchViewState::default();
            v.surface = IslandSurface::NotifExpanded;
            v.width = 440.0;
            v.height = 150.0;
            v.radius = 28.0;
            v.active_notification = Some(NotificationItem {
                id: "t1".into(),
                app_name: "Telegram".into(),
                primary_app_id: "Telegram.TelegramDesktop".into(),
                sender: "Budi".into(),
                message: "Tes balasan cepat".into(),
                timestamp_unix_ms: now_unix_ms(),
                is_chat: true,
                accent_hex: "#38BDF8".into(),
                chat_id: 123,
            });
            let mut chat_hits = island_win::notch_draw::NotchHitMap::default();
            let _ = surf.render_to_buffer(&d2d, |rt, ctx| {
                chat_hits = draw_notch_frame(rt, ctx, 540.0, &settings, &v);
            });
            if chat_hits.notif_reply_box.is_empty()
                || chat_hits.notif_send_btn.is_empty()
                || chat_hits.notif_open_app_btn.is_empty()
                || chat_hits.close_btn.is_empty()
            {
                ui_ok = false;
                ui_notes.push("chat_notif_hitmap_missing");
            }

            // 8b. General notification hit box (notif_open_app_btn + close_btn)
            v.height = 96.0;
            if let Some(n) = &mut v.active_notification {
                n.is_chat = false;
            }
            let mut gen_hits = island_win::notch_draw::NotchHitMap::default();
            let _ = surf.render_to_buffer(&d2d, |rt, ctx| {
                gen_hits = draw_notch_frame(rt, ctx, 540.0, &settings, &v);
            });
            if gen_hits.notif_open_app_btn.is_empty() || gen_hits.close_btn.is_empty() {
                ui_ok = false;
                ui_notes.push("general_notif_hitmap_missing");
            }

            // 8c. All 6 interactive panels hit-maps
            for (surface, w, h) in [
                (IslandSurface::MediaPanel, 440.0, 208.0),
                (IslandSurface::HardwarePanel, 476.0, 354.0),
                (IslandSurface::FocusTimerPanel, 440.0, 198.0),
                (IslandSurface::ShelfPanel, 472.0, 268.0),
                (IslandSurface::CalendarPanel, 468.0, 274.0),
                (IslandSurface::TrayPanel, 468.0, 232.0),
            ] {
                let mut pv = NotchViewState::default();
                pv.surface = surface;
                pv.width = w;
                pv.height = h;
                pv.radius = 28.0;
                let mut hmap = island_win::notch_draw::NotchHitMap::default();
                let _ = surf.render_to_buffer(&d2d, |rt, ctx| {
                    hmap = draw_notch_frame(rt, ctx, 540.0, &settings, &pv);
                });
                if hmap.panel_tabs.len() != 6 || hmap.close_btn.is_empty() {
                    ui_ok = false;
                    ui_notes.push("panel_tabs_or_close_missing");
                }
                match surface {
                    IslandSurface::MediaPanel => {
                        if hmap.media_play.is_empty() || hmap.media_seek_bar.is_empty() {
                            ui_ok = false;
                            ui_notes.push("media_controls_missing");
                        }
                    }
                    IslandSurface::HardwarePanel => {
                        if hmap.vol_bar.is_empty()
                            || hmap.bright_bar.is_empty()
                            || hmap.ctrl_settings_btn.is_empty()
                        {
                            ui_ok = false;
                            ui_notes.push("hardware_controls_missing");
                        }
                    }
                    IslandSurface::FocusTimerPanel => {
                        if hmap.focus_toggle.is_empty() || hmap.focus_presets.len() != 3 {
                            ui_ok = false;
                            ui_notes.push("focus_controls_missing");
                        }
                    }
                    IslandSurface::ShelfPanel => {
                        if hmap.shelf_pick_qr.is_empty() || hmap.shelf_tab_clip.is_empty() {
                            ui_ok = false;
                            ui_notes.push("shelf_controls_missing");
                        }
                    }
                    IslandSurface::CalendarPanel => {
                        if hmap.todo_input_box.is_empty() || hmap.cal_prev.is_empty() {
                            ui_ok = false;
                            ui_notes.push("calendar_controls_missing");
                        }
                    }
                    IslandSurface::TrayPanel => {
                        if hmap.tray_tab_icons.is_empty() || hmap.tray_refresh.is_empty() {
                            ui_ok = false;
                            ui_notes.push("tray_controls_missing");
                        }
                    }
                    _ => {}
                }
            }

            // 8d. Wellness & Agent Approval hit-maps
            let mut wv = NotchViewState::default();
            wv.surface = IslandSurface::DeviceAlert;
            wv.width = 412.0;
            wv.height = 84.0;
            wv.radius = 28.0;
            let mut wa = create_wellness_reminder(now_unix_ms());
            wa.kind = DeviceAlertKind::WellnessReminder;
            wv.active_device_alert = Some(wa);
            let mut wh = island_win::notch_draw::NotchHitMap::default();
            let _ = surf.render_to_buffer(&d2d, |rt, ctx| {
                wh = draw_notch_frame(rt, ctx, 540.0, &settings, &wv);
            });
            if wh.wellness_done.is_empty() || wh.wellness_snooze.is_empty() {
                ui_ok = false;
                ui_notes.push("wellness_btns_missing");
            }

            let mut av = NotchViewState::default();
            av.surface = IslandSurface::AgentApproval;
            av.width = 468.0;
            av.height = 188.0;
            av.radius = 28.0;
            av.active_approval = Some(AgentApprovalView {
                agent_name: "Claude Code".into(),
                tool_name: "Bash".into(),
                command_preview: "cargo test".into(),
                cwd: "v3".into(),
                progress: 0.9,
            });
            let mut ah = island_win::notch_draw::NotchHitMap::default();
            let _ = surf.render_to_buffer(&d2d, |rt, ctx| {
                ah = draw_notch_frame(rt, ctx, 540.0, &settings, &av);
            });
            if ah.approval_allow.is_empty() || ah.approval_deny.is_empty() {
                ui_ok = false;
                ui_notes.push("approval_btns_missing");
            }
        } else {
            ui_ok = false;
            ui_notes.push("notch_surface_create_failed");
        }

        // 8e. Settings Window (all 6 tabs) & TG Login Window hit-maps
        let td_snap = TdStatusSnapshot {
            status: "Scan QR di HP".into(),
            qr_link: "tg://login?token=test_token_123456".into(),
            ..Default::default()
        };
        if let Ok(mut s_surf) = LayeredSurface::new(&d2d, SETTINGS_W_DIP, SETTINGS_H_DIP, 1.0) {
            for tab in 0..7 {
                let mut sh = island_win::settings_draw::SettingsHitMap::default();
                let _ = s_surf.render_to_buffer(&d2d, |rt, ctx| {
                    sh = draw_settings_frame(rt, ctx, SETTINGS_W_DIP as f32, SETTINGS_H_DIP as f32, &settings, tab, &td_snap);
                });
                if sh.items.len() < 8 {
                    ui_ok = false;
                    ui_notes.push("settings_tab_items_too_few");
                }
            }
        }
        // 8e-2. Atelier Lens Launcher & Atelier Canvas Desktop Widgets hit-maps
        if let Ok(mut l_surf) = LayeredSurface::new(
            &d2d,
            island_win::launcher_draw::LAUNCHER_W_DIP,
            island_win::launcher_draw::LAUNCHER_H_DIP,
            1.0,
        ) {
            let lv = island_win::launcher_draw::LauncherViewState {
                results: island_core::launcher_index::search_launcher("", &[], 0),
                ..Default::default()
            };
            let mut lh = island_win::launcher_draw::LauncherHitMap::default();
            let _ = l_surf.render_to_buffer(&d2d, |rt, ctx| {
                lh = island_win::launcher_draw::draw_launcher_frame(
                    rt,
                    ctx,
                    island_win::launcher_draw::LAUNCHER_W_DIP as f32,
                    island_win::launcher_draw::LAUNCHER_H_DIP as f32,
                    &lv,
                );
            });
            if lh.filter_tabs.len() != 6
                || lh.quick_chips.len() != 4
                || lh.result_rows.is_empty()
                || lh.refresh_index_btn.is_empty()
            {
                ui_ok = false;
                ui_notes.push("atelier_lens_hitmap_missing");
            }
        }
        if let Ok(mut w_surf) = LayeredSurface::new(
            &d2d,
            island_win::widget_draw::WIDGET_W_DIP,
            island_win::widget_draw::WIDGET_H_DIP,
            1.0,
        ) {
            let wv = island_win::widget_draw::DesktopWidgetView::default();
            let mut wh = island_win::widget_draw::WidgetHitMap::default();
            let _ = w_surf.render_to_buffer(&d2d, |rt, ctx| {
                wh = island_win::widget_draw::draw_desktop_widget_frame(
                    rt,
                    ctx,
                    island_win::widget_draw::WIDGET_W_DIP as f32,
                    island_win::widget_draw::WIDGET_H_DIP as f32,
                    &wv,
                );
            });
            if wh.drag_handle.is_empty() || wh.layout_pill.is_empty() || wh.theme_dot.is_empty() {
                ui_ok = false;
                ui_notes.push("atelier_canvas_hitmap_missing");
            }
        }
        if let Ok(mut t_surf) = LayeredSurface::new(&d2d, TG_LOGIN_W_DIP, TG_LOGIN_H_DIP, 1.0) {
            let tg_v = TgLoginViewState {
                status: td_snap.clone(),
                now_ms: now_unix_ms(),
                ..Default::default()
            };
            let mut th = island_win::settings_draw::TgLoginHitMap::default();
            let _ = t_surf.render_to_buffer(&d2d, |rt, ctx| {
                th = draw_tg_login_frame(rt, ctx, TG_LOGIN_W_DIP as f32, TG_LOGIN_H_DIP as f32, "#0A84FF", &tg_v);
            });
            if th.items.len() < 10 {
                ui_ok = false;
                ui_notes.push("tg_login_items_too_few");
            }
        }

        // 8f. Dock Normal/Peek rendering + DockController Peek settled is_animating() == false!
        if let Ok(mut d_surf) = LayeredSurface::new(&d2d, DOCK_CANVAS_W_DIP, DOCK_CANVAS_H_DIP, 1.0) {
            let dv = DockViewState {
                apps: vec![DockIconEntry {
                    title: "Explorer".into(),
                    exe_path: r"C:\Windows\explorer.exe".into(),
                    hwnd: 0,
                    is_running: true,
                    is_pinned: true,
                    is_foreground: true,
                    icon_png: explorer_png,
                }],
                ..Default::default()
            };
            let mut dh = island_win::dock_draw::DockHitMap::default();
            let _ = d_surf.render_to_buffer(&d2d, |rt, ctx| {
                dh = draw_dock_frame(rt, ctx, DOCK_CANVAS_W_DIP as f32, DOCK_CANVAS_H_DIP as f32, &settings, &dv);
            });
            if dh.icon_rects.len() != 1 || dh.status_rect.is_empty() || dh.shell_rect.is_empty() {
                ui_ok = false;
                ui_notes.push("dock_hitmap_missing");
            }
        }
        let mut peek_settings = AppSettings::default();
        peek_settings.dock_behavior = DockBehaviorMode::Peek;
        if let Some(dock) = DockController::create(&d2d, &peek_settings) {
            if dock.is_animating() {
                ui_ok = false;
                ui_notes.push("dock_peek_stuck_animating");
            }
        } else {
            ui_ok = false;
            ui_notes.push("dock_controller_create_failed");
        }
    } else {
        ui_ok = false;
        ui_notes.push("d2d_init_failed");
    }

    lines.push(format!("E2E_UI_CHECK: ok={} notes={:?}", ui_ok, ui_notes));
    if !ui_ok {
        failed += 1;
    }

    lines.push(format!("SMOKE_FAILED={}", failed));
    let _ = std::fs::write(report_path, lines.join("\r\n"));
    failed
    };
    unsafe {
        CoUninitialize();
    }
    if failed == 0 { 0 } else { 1 }
}
