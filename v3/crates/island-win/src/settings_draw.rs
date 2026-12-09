use crate::d2d::{
    color_hex, color_rgba, draw_line, fill_circle, fill_rounded_rect, stroke_rounded_rect,
    D2dContext, ALIGN_CENTER, ALIGN_LEFT, ALIGN_RIGHT,
};
use crate::services::td_ipc::{is_tdjson_installed, TdStatusSnapshot};
use crate::text_input::TextInputState;
use island_core::fft::build_qr_matrix;
use island_core::geometry::RectF;
use island_core::i18n::AppLanguage;
use island_core::settings::{
    AppSettings, BotMascotStyle, DockBehaviorMode, NotchPlacementStyle, VisualThemeStyle,
};
use island_core::tiling::TileLayout;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

pub const SETTINGS_W_DIP: u32 = 760;
pub const SETTINGS_H_DIP: u32 = 596;

pub const TG_LOGIN_W_DIP: u32 = 460;
pub const TG_LOGIN_H_DIP: u32 = 620;

pub const ACCENT_SWATCHES: &[(&str, &str)] = &[
    ("Blue", "#0A84FF"),
    ("Green", "#30D158"),
    ("Pink", "#FF375F"),
    ("Purple", "#BF5AF2"),
    ("Orange", "#FF9F0A"),
    ("Cyan", "#64D2FF"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    SelectTab(usize),
    SetTheme(VisualThemeStyle),
    SetAccent(usize),
    SetPlacement(NotchPlacementStyle),
    SetSpringFromX,
    ToggleNotchVisible,
    ToggleNotchAutoHide,
    ToggleBotOnlyIdle,
    CycleBotMascot,
    ToggleAudioFft,
    ToggleLyrics,
    ToggleDockVisible,
    SetDockBehavior(DockBehaviorMode),
    ToggleDockPreview,
    ToggleReplaceTaskbar,
    ToggleAutoHideFullscreen,
    ToggleNotifCompact,
    ToggleSplitLive,
    ToggleLivingBot,
    ToggleWellness,
    ToggleDeviceAlerts,
    ToggleSfx,
    ToggleStartWithWindows,
    SetLanguage(AppLanguage),
    ToggleLoginIntro,
    ToggleAutoStudioLock,
    ToggleTiling,
    ToggleTilingAutoNew,
    SetTilingLayout(TileLayout),
    ToggleDesktopWidgets,
    ToggleDynamicWallpaperAccent,
    ToggleAtelierWallpaper,
    ToggleCleanDesktopIcons,
    ToggleDesktopNotes,
    ToggleLiveBgAnim,
    CycleJsonTheme,
    PickWallpaperImage,
    ResetWallpaperImage,
    OpenAtelierLens,
    TestChatNotif,
    TestBurstNotif,
    TestGeneralNotif,
    OpenTgLogin,
    ImportTdlibDll,
    OpenTdlibFolder,
    OpenTelegramApiPortal,
    Cancel,
    Save,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsHitMap {
    pub items: Vec<(RectF, SettingsAction)>,
    pub spring_slider: RectF,
}

/// Draw the macOS Sequoia / Windows 11 Mica Dark Settings Window (760×596 DIP).
pub fn draw_settings_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    settings: &AppSettings,
    active_tab: usize,
    td: &TdStatusSnapshot,
) -> SettingsHitMap {
    let mut hits = SettingsHitMap::default();
    let accent = &settings.palette().accent_hex;

    // Window background: macOS dark #1C1C1E right pane, #141416 sidebar
    let full = RectF::new(0.0, 0.0, w, h);
    fill_rounded_rect(rt, full, 0.0, color_rgba(24, 24, 27, 1.0));
    let sidebar_w = 196.0_f32;
    fill_rounded_rect(
        rt,
        RectF::new(0.0, 0.0, sidebar_w, h),
        0.0,
        color_rgba(16, 16, 18, 1.0),
    );
    draw_line(
        rt,
        sidebar_w,
        0.0,
        sidebar_w,
        h,
        1.0,
        color_rgba(255, 255, 255, 0.08),
        None,
    );

    // Sidebar branding header
    ctx.draw_text(
        rt,
        "IslandNative",
        RectF::new(18.0, 18.0, sidebar_w - 14.0, 40.0),
        16.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    let badge_r = RectF::new(18.0, 42.0, 114.0, 60.0);
    fill_rounded_rect(rt, badge_r, 6.0, color_hex(accent, 0.22));
    ctx.draw_text(
        rt,
        "v3 · Rust Native",
        badge_r,
        10.0,
        true,
        color_hex(accent, 1.0),
        ALIGN_CENTER,
        false,
    );

    // 7 Sidebar navigation items
    let lang = settings.language;
    let navs = [
        ("\u{E790}", lang.tr("Tampilan", "Appearance")),
        ("\u{E7F4}", "Notch"),
        ("\u{E737}", "Dock"),
        ("\u{F0E2}", "Atelier & Tiling"),
        ("\u{EA8F}", lang.tr("Notifikasi & Bot", "Alerts & Bot")),
        ("\u{E713}", lang.tr("Sistem", "System")),
        ("\u{E8BD}", "Telegram"),
    ];
    let mut ny = 74.0_f32;
    for (idx, (glyph, label)) in navs.iter().enumerate() {
        let nr = RectF::new(12.0, ny, sidebar_w - 12.0, ny + 34.0);
        hits.items.push((nr, SettingsAction::SelectTab(idx)));
        let active = idx == active_tab;
        if active {
            fill_rounded_rect(rt, nr, 9.0, color_hex(accent, 0.24));
            stroke_rounded_rect(rt, nr.inflate(-0.5, -0.5), 9.0, 1.0, color_hex(accent, 0.55));
        }
        ctx.draw_glyph(
            rt,
            glyph,
            RectF::new(nr.left + 10.0, nr.top, nr.left + 32.0, nr.bottom),
            13.5,
            if active {
                color_hex(accent, 1.0)
            } else {
                color_rgba(174, 174, 178, 1.0)
            },
        );
        ctx.draw_text(
            rt,
            label,
            RectF::new(nr.left + 36.0, nr.top, nr.right - 8.0, nr.bottom),
            12.0,
            active,
            if active {
                color_rgba(255, 255, 255, 1.0)
            } else {
                color_rgba(209, 209, 214, 1.0)
            },
            ALIGN_LEFT,
            false,
        );
        ny += 39.0;
    }

    // Sidebar bottom status note
    ctx.draw_text(
        rt,
        lang.tr("Perubahan berlaku live", "Changes apply live"),
        RectF::new(16.0, h - 34.0, sidebar_w - 12.0, h - 14.0),
        10.5,
        false,
        color_rgba(142, 142, 147, 1.0),
        ALIGN_LEFT,
        false,
    );

    // Content area right side
    let cl = sidebar_w + 26.0;
    let cr = w - 26.0;
    let footer_top = h - 62.0;

    let tab_title = navs.get(active_tab).map(|(_, l)| *l).unwrap_or("Pengaturan");
    ctx.draw_text(
        rt,
        tab_title,
        RectF::new(cl, 20.0, cr, 48.0),
        20.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );

    let mut y = 62.0_f32;

    match active_tab {
        // 0: Tampilan
        0 => {
            draw_section_label(rt, ctx, cl, cr, y, "Gaya Visual");
            y += 22.0;
            let themes = [
                ("Fluent Mica", VisualThemeStyle::FluentMica),
                ("Obsidian Glass", VisualThemeStyle::ObsidianGlass),
                ("Telemetry", VisualThemeStyle::PrecisionTelemetry),
            ];
            draw_segmented_row(
                rt,
                ctx,
                RectF::new(cl, y, cr, y + 36.0),
                accent,
                &themes
                    .iter()
                    .map(|(l, v)| (*l, settings.visual_style == *v, SettingsAction::SetTheme(*v)))
                    .collect::<Vec<_>>(),
                &mut hits,
            );
            y += 50.0;

            draw_section_label(rt, ctx, cl, cr, y, "Warna Aksen");
            y += 22.0;
            let card = RectF::new(cl, y, cr, y + 54.0);
            fill_rounded_rect(rt, card, 12.0, color_rgba(34, 34, 38, 1.0));
            let sw_w = (card.width() - 24.0) / ACCENT_SWATCHES.len() as f32;
            for (i, (name, hex)) in ACCENT_SWATCHES.iter().enumerate() {
                let cx = card.left + 12.0 + i as f32 * sw_w + sw_w * 0.5;
                let cy = card.mid_y();
                let sel = settings.accent_hex.eq_ignore_ascii_case(hex);
                let sr = RectF::new(cx - 28.0, card.top + 4.0, cx + 28.0, card.bottom - 4.0);
                hits.items.push((sr, SettingsAction::SetAccent(i)));
                if sel {
                    fill_circle(rt, cx, cy - 6.0, 13.5, color_rgba(255, 255, 255, 0.92));
                }
                fill_circle(rt, cx, cy - 6.0, 10.5, color_hex(hex, 1.0));
                ctx.draw_text(
                    rt,
                    name,
                    RectF::new(sr.left, cy + 8.0, sr.right, card.bottom - 2.0),
                    9.5,
                    sel,
                    if sel {
                        color_rgba(255, 255, 255, 1.0)
                    } else {
                        color_rgba(152, 152, 157, 1.0)
                    },
                    ALIGN_CENTER,
                    false,
                );
            }
            y += 68.0;

            draw_section_label(rt, ctx, cl, cr, y, "Posisi Notch");
            y += 22.0;
            draw_segmented_row(
                rt,
                ctx,
                RectF::new(cl, y, cr, y + 36.0),
                accent,
                &[
                    (
                        "Melayang (Dynamic Island)",
                        settings.notch_style == NotchPlacementStyle::Floating,
                        SettingsAction::SetPlacement(NotchPlacementStyle::Floating),
                    ),
                    (
                        "Menempel Tepi Atas (MacBook)",
                        settings.notch_style == NotchPlacementStyle::Attached,
                        SettingsAction::SetPlacement(NotchPlacementStyle::Attached),
                    ),
                ],
                &mut hits,
            );
            y += 52.0;

            // Spring speed slider
            let s_card = RectF::new(cl, y, cr, y + 66.0);
            fill_rounded_rect(rt, s_card, 12.0, color_rgba(34, 34, 38, 1.0));
            ctx.draw_text(
                rt,
                "Kecepatan Animasi Spring",
                RectF::new(s_card.left + 14.0, s_card.top + 10.0, s_card.right - 80.0, s_card.top + 28.0),
                12.5,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text(
                rt,
                &format!("{:.2}×", settings.spring_speed),
                RectF::new(s_card.right - 72.0, s_card.top + 10.0, s_card.right - 14.0, s_card.top + 28.0),
                12.5,
                true,
                color_hex(accent, 1.0),
                ALIGN_RIGHT,
                true,
            );
            let bar = RectF::new(s_card.left + 16.0, s_card.top + 42.0, s_card.right - 16.0, s_card.top + 48.0);
            hits.spring_slider = bar.inflate(0.0, 12.0);
            hits.items.push((hits.spring_slider, SettingsAction::SetSpringFromX));
            fill_rounded_rect(rt, bar, 3.0, color_rgba(58, 58, 60, 1.0));
            let frac = ((settings.spring_speed as f32 - 0.5) / 1.5).clamp(0.0, 1.0);
            fill_rounded_rect(
                rt,
                RectF::new(bar.left, bar.top, bar.left + bar.width() * frac, bar.bottom),
                3.0,
                color_hex(accent, 1.0),
            );
            fill_circle(rt, bar.left + bar.width() * frac, bar.mid_y(), 7.5, color_rgba(255, 255, 255, 1.0));
            y += 78.0;

            // Quick Desktop Background & Lock Screen card right on Tab 0 (Tampilan)
            let bg_card = RectF::new(cl, y, cr, (y + 92.0).min(footer_top - 8.0));
            fill_rounded_rect(rt, bg_card, 12.0, color_rgba(34, 34, 38, 1.0));
            let has_custom_wp = settings.atelier_wallpaper_enabled
                && !settings.custom_wallpaper_path.trim().is_empty();
            ctx.draw_text(
                rt,
                "Desktop Background & Lock Screen",
                RectF::new(bg_card.left + 14.0, bg_card.top + 8.0, bg_card.right - 14.0, bg_card.top + 26.0),
                12.5,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            let bg_sub = if has_custom_wp {
                "Gambar custom HD aktif (PNG lossless · Desktop + Lock Screen)".to_string()
            } else if settings.atelier_wallpaper_enabled {
                format!("Tema aktif: {} (otomatis sinkron Desktop & Lock Screen)", settings.active_theme_id)
            } else {
                "Menggunakan wallpaper asli Windows".to_string()
            };
            ctx.draw_text(
                rt,
                &bg_sub,
                RectF::new(bg_card.left + 14.0, bg_card.top + 26.0, bg_card.right - 14.0, bg_card.top + 44.0),
                10.5,
                false,
                color_rgba(152, 152, 157, 1.0),
                ALIGN_LEFT,
                false,
            );
            let by_top = bg_card.bottom - 38.0;
            let by_bot = bg_card.bottom - 8.0;
            let bg_gap = 8.0;
            let inner_w = bg_card.width() - 28.0 - bg_gap * 2.0;
            let bw1 = (inner_w * 0.36).round();
            let bw2 = (inner_w * 0.31).round();
            let b_pick = RectF::new(bg_card.left + 14.0, by_top, bg_card.left + 14.0 + bw1, by_bot);
            let b_mid = RectF::new(b_pick.right + bg_gap, by_top, b_pick.right + bg_gap + bw2, by_bot);
            let b_anim = RectF::new(b_mid.right + bg_gap, by_top, bg_card.right - 14.0, by_bot);
            hits.items.push((b_pick, SettingsAction::PickWallpaperImage));
            hits.items.push((
                b_mid,
                if has_custom_wp {
                    SettingsAction::ResetWallpaperImage
                } else {
                    SettingsAction::CycleJsonTheme
                },
            ));
            hits.items.push((b_anim, SettingsAction::ToggleLiveBgAnim));

            fill_rounded_rect(rt, b_pick, 9.0, color_hex(accent, 0.24));
            ctx.draw_text(
                rt,
                "Ganti Gambar…",
                b_pick.inflate(-6.0, 0.0),
                10.8,
                true,
                color_hex(accent, 1.0),
                ALIGN_CENTER,
                false,
            );
            fill_rounded_rect(
                rt,
                b_mid,
                9.0,
                if has_custom_wp {
                    color_rgba(232, 131, 75, 0.20)
                } else {
                    color_rgba(48, 48, 52, 1.0)
                },
            );
            ctx.draw_text(
                rt,
                if has_custom_wp { "Reset Bawaan" } else { "Ganti Tema" },
                b_mid.inflate(-6.0, 0.0),
                10.8,
                true,
                if has_custom_wp {
                    color_rgba(245, 169, 127, 1.0)
                } else {
                    color_rgba(242, 242, 247, 1.0)
                },
                ALIGN_CENTER,
                false,
            );
            fill_rounded_rect(
                rt,
                b_anim,
                9.0,
                if settings.live_bg_anim_enabled {
                    color_hex(accent, 0.18)
                } else {
                    color_rgba(48, 48, 52, 1.0)
                },
            );
            ctx.draw_text(
                rt,
                if settings.live_bg_anim_enabled {
                    "Animasi: ON"
                } else {
                    "Animasi: OFF"
                },
                b_anim.inflate(-6.0, 0.0),
                10.8,
                true,
                if settings.live_bg_anim_enabled {
                    color_hex(accent, 1.0)
                } else {
                    color_rgba(174, 174, 178, 1.0)
                },
                ALIGN_CENTER,
                false,
            );
        }

        // 1: Notch
        1 => {
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Tampilkan Notch Dynamic Island",
                "Aktifkan kapsul melayang di bagian atas layar",
                settings.notch_visible,
                SettingsAction::ToggleNotchVisible,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Auto-Hide Ultra-Top Edge (0ms)",
                "Garis 3px click-through; muncul saat kursor mentok atas",
                settings.notch_auto_hide,
                SettingsAction::ToggleNotchAutoHide,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Mode Bot-Only saat Idle",
                "Tampilkan maskot bot mini ringkas tanpa teks jam",
                settings.bot_only_idle,
                SettingsAction::ToggleBotOnlyIdle,
                &mut hits,
            );
            // Bot mascot cycle button card
            let mr = RectF::new(cl, y, cr, y + 52.0);
            hits.items.push((mr, SettingsAction::CycleBotMascot));
            fill_rounded_rect(rt, mr, 12.0, color_rgba(34, 34, 38, 1.0));
            ctx.draw_text(
                rt,
                "Karakter Maskot Bot",
                RectF::new(mr.left + 14.0, mr.top + 8.0, mr.right - 160.0, mr.top + 26.0),
                12.5,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text(
                rt,
                "Klik baris ini untuk ganti karakter Pastel Squad",
                RectF::new(mr.left + 14.0, mr.top + 27.0, mr.right - 160.0, mr.bottom - 6.0),
                10.5,
                false,
                color_rgba(152, 152, 157, 1.0),
                ALIGN_LEFT,
                false,
            );
            let pill = RectF::new(mr.right - 152.0, mr.mid_y() - 13.0, mr.right - 12.0, mr.mid_y() + 13.0);
            fill_rounded_rect(rt, pill, 10.0, color_hex(accent, 0.24));
            ctx.draw_text(
                rt,
                mascot_label(settings.bot_mascot),
                pill,
                11.0,
                true,
                color_hex(accent, 1.0),
                ALIGN_CENTER,
                false,
            );
            y += 60.0;

            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Spektrum Audio FFT 12-Band (Lazy)",
                "Visualisasi musik real-time (0 KB saat musik dijeda)",
                settings.audio_fft_enabled,
                SettingsAction::ToggleAudioFft,
                &mut hits,
            );
            let _ = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Lirik Tersinkronisasi (lrclib.net)",
                "Tampilkan lirik berjalan otomatis di panel Media",
                settings.lyrics_enabled,
                SettingsAction::ToggleLyrics,
                &mut hits,
            );
        }

        // 2: Dock
        2 => {
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Tampilkan macOS Sequoia Glass Dock",
                "Dock bawah dengan Gaussian magnification 1.45×",
                settings.dock_visible,
                SettingsAction::ToggleDockVisible,
                &mut hits,
            );
            draw_section_label(rt, ctx, cl, cr, y + 4.0, "Perilaku Sembunyi Dock");
            y += 26.0;
            draw_segmented_row(
                rt,
                ctx,
                RectF::new(cl, y, cr, y + 36.0),
                accent,
                &[
                    (
                        "Selalu Tampil",
                        settings.dock_behavior == DockBehaviorMode::Fixed,
                        SettingsAction::SetDockBehavior(DockBehaviorMode::Fixed),
                    ),
                    (
                        "Auto-Hide (0ms)",
                        settings.dock_behavior == DockBehaviorMode::AutoHide,
                        SettingsAction::SetDockBehavior(DockBehaviorMode::AutoHide),
                    ),
                    (
                        "Peek (Garis 4px)",
                        settings.dock_behavior == DockBehaviorMode::Peek,
                        SettingsAction::SetDockBehavior(DockBehaviorMode::Peek),
                    ),
                ],
                &mut hits,
            );
            y += 50.0;
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Live Preview Jendela (DWM Thumbnail)",
                "Pratinjau langsung jendela aplikasi saat hover ikon Dock",
                settings.dock_window_preview,
                SettingsAction::ToggleDockPreview,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Ganti Taskbar Bawaan Windows",
                "Sembunyikan taskbar Windows (Ctrl+Alt+T untuk toggle cepat)",
                settings.replace_taskbar,
                SettingsAction::ToggleReplaceTaskbar,
                &mut hits,
            );
            let _ = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Sembunyikan Otomatis saat Fullscreen",
                "Otomatis nonaktif saat main game atau menonton layar penuh",
                settings.auto_hide_fullscreen,
                SettingsAction::ToggleAutoHideFullscreen,
                &mut hits,
            );
        }

        // 3: Atelier & Tiling Window Manager
        3 => {
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Tiling Window Manager Otomatis",
                "Tata jendela otomatis dengan gap rapi (nonaktif = jendela bebas)",
                settings.tiling_enabled,
                SettingsAction::ToggleTiling,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Jangan Perkecil Aplikasi Baru (Auto-Float)",
                "Aplikasi yang baru dibuka tetap ukuran asli/penuh (tidak di-tile)",
                !settings.tiling_auto_tile_new_windows,
                SettingsAction::ToggleTilingAutoNew,
                &mut hits,
            );
            draw_section_label(rt, ctx, cl, cr, y + 2.0, "Preset Layout Tiling");
            y += 22.0;
            draw_segmented_row(
                rt,
                ctx,
                RectF::new(cl, y, cr, y + 36.0),
                accent,
                &[
                    ("BSP", settings.tiling_layout == TileLayout::Bsp, SettingsAction::SetTilingLayout(TileLayout::Bsp)),
                    ("Tall", settings.tiling_layout == TileLayout::Tall, SettingsAction::SetTilingLayout(TileLayout::Tall)),
                    ("Grid", settings.tiling_layout == TileLayout::Grid, SettingsAction::SetTilingLayout(TileLayout::Grid)),
                    ("Monocle", settings.tiling_layout == TileLayout::Monocle, SettingsAction::SetTilingLayout(TileLayout::Monocle)),
                ],
                &mut hits,
            );
            y += 46.0;
            let wp_subtitle = if settings.custom_wallpaper_path.trim().is_empty() {
                "Terapkan latar studio & tema aktif (Desktop + Lock Screen)".to_string()
            } else {
                "Gambar custom HD aktif (Desktop + Lock Screen · PNG lossless)".to_string()
            };
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Wallpaper Estetik Atelier (Auto-Sync Tema)",
                &wp_subtitle,
                settings.atelier_wallpaper_enabled,
                SettingsAction::ToggleAtelierWallpaper,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Clean Desktop (Sembunyikan Ikon Windows)",
                "Sembunyikan ikon desktop agar rapi tanpa menghapus file apa pun",
                settings.clean_desktop_icons,
                SettingsAction::ToggleCleanDesktopIcons,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Catatan Desktop (File & Aplikasi Klik-Buka)",
                "Rapikan semua file & shortcut desktop dalam kartu catatan interaktif",
                settings.desktop_notes_enabled,
                SettingsAction::ToggleDesktopNotes,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Atelier Canvas (Jam Editorial & Gauge CPU/RAM)",
                "Widget transparan di lapisan wallpaper (bisa digeser)",
                settings.desktop_widgets_enabled,
                SettingsAction::ToggleDesktopWidgets,
                &mut hits,
            );

            // JSON Theme Cycler + Custom HD Wallpaper Picker (+ Reset when custom active) + Live 3D Anim Toggle
            let has_custom_wp = settings.atelier_wallpaper_enabled
                && !settings.custom_wallpaper_path.trim().is_empty();
            if has_custom_wp {
                let gap = 6.0;
                let avail = cr - cl - gap * 3.0;
                let w_theme = (avail * 0.30).round();
                let w_wp = (avail * 0.27).round();
                let w_reset = (avail * 0.22).round();
                let b_theme = RectF::new(cl, y, cl + w_theme, y + 38.0);
                let b_wp = RectF::new(b_theme.right + gap, y, b_theme.right + gap + w_wp, y + 38.0);
                let b_reset = RectF::new(b_wp.right + gap, y, b_wp.right + gap + w_reset, y + 38.0);
                let b_anim = RectF::new(b_reset.right + gap, y, cr, y + 38.0);
                hits.items.push((b_theme, SettingsAction::CycleJsonTheme));
                hits.items.push((b_wp, SettingsAction::PickWallpaperImage));
                hits.items.push((b_reset, SettingsAction::ResetWallpaperImage));
                hits.items.push((b_anim, SettingsAction::ToggleLiveBgAnim));

                fill_rounded_rect(rt, b_theme, 11.0, color_rgba(38, 38, 42, 1.0));
                ctx.draw_text(
                    rt,
                    &format!("Tema: {}", settings.active_theme_id),
                    b_theme.inflate(-6.0, 0.0),
                    10.2,
                    true,
                    color_rgba(242, 242, 247, 1.0),
                    ALIGN_CENTER,
                    false,
                );
                fill_rounded_rect(rt, b_wp, 11.0, color_hex(accent, 0.24));
                ctx.draw_text(
                    rt,
                    "Ganti Gambar…",
                    b_wp.inflate(-6.0, 0.0),
                    10.4,
                    true,
                    color_hex(accent, 1.0),
                    ALIGN_CENTER,
                    false,
                );
                fill_rounded_rect(rt, b_reset, 11.0, color_rgba(232, 131, 75, 0.20));
                ctx.draw_text(
                    rt,
                    "Reset Bawaan",
                    b_reset.inflate(-6.0, 0.0),
                    10.4,
                    true,
                    color_rgba(245, 169, 127, 1.0),
                    ALIGN_CENTER,
                    false,
                );
                fill_rounded_rect(
                    rt,
                    b_anim,
                    11.0,
                    if settings.live_bg_anim_enabled {
                        color_hex(accent, 0.24)
                    } else {
                        color_rgba(38, 38, 42, 1.0)
                    },
                );
                ctx.draw_text(
                    rt,
                    if settings.live_bg_anim_enabled {
                        "Anim: ON"
                    } else {
                        "Anim: OFF"
                    },
                    b_anim.inflate(-6.0, 0.0),
                    10.4,
                    true,
                    if settings.live_bg_anim_enabled {
                        color_hex(accent, 1.0)
                    } else {
                        color_rgba(174, 174, 178, 1.0)
                    },
                    ALIGN_CENTER,
                    false,
                );
            } else {
                let bw = (cr - cl - 16.0) / 3.0;
                let b_theme = RectF::new(cl, y, cl + bw, y + 38.0);
                let b_wp = RectF::new(b_theme.right + 8.0, y, b_theme.right + 8.0 + bw, y + 38.0);
                let b_anim = RectF::new(b_wp.right + 8.0, y, cr, y + 38.0);
                hits.items.push((b_theme, SettingsAction::CycleJsonTheme));
                hits.items.push((b_wp, SettingsAction::PickWallpaperImage));
                hits.items.push((b_anim, SettingsAction::ToggleLiveBgAnim));
                fill_rounded_rect(rt, b_theme, 11.0, color_rgba(38, 38, 42, 1.0));
                ctx.draw_text(
                    rt,
                    &format!("Tema: {}", settings.active_theme_id),
                    b_theme.inflate(-6.0, 0.0),
                    10.5,
                    true,
                    color_rgba(242, 242, 247, 1.0),
                    ALIGN_CENTER,
                    false,
                );
                fill_rounded_rect(rt, b_wp, 11.0, color_rgba(44, 48, 56, 1.0));
                ctx.draw_text(
                    rt,
                    "Ganti Gambar…",
                    b_wp.inflate(-6.0, 0.0),
                    10.5,
                    true,
                    color_rgba(242, 242, 247, 1.0),
                    ALIGN_CENTER,
                    false,
                );
                fill_rounded_rect(
                    rt,
                    b_anim,
                    11.0,
                    if settings.live_bg_anim_enabled {
                        color_hex(accent, 0.24)
                    } else {
                        color_rgba(38, 38, 42, 1.0)
                    },
                );
                ctx.draw_text(
                    rt,
                    if settings.live_bg_anim_enabled {
                        "Animasi 3D: ON"
                    } else {
                        "Animasi 3D: OFF"
                    },
                    b_anim.inflate(-6.0, 0.0),
                    10.5,
                    true,
                    if settings.live_bg_anim_enabled {
                        color_hex(accent, 1.0)
                    } else {
                        color_rgba(174, 174, 178, 1.0)
                    },
                    ALIGN_CENTER,
                    false,
                );
            }
        }

        // 4: Notifikasi & Bot
        4 => {
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Fase Notif Ringkas ala iPhone",
                "Banner menyusut jadi kapsul sebelum kembali ke posisi idle",
                settings.iphone_notif_compact_phase,
                SettingsAction::ToggleNotifCompact,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Split Live Activity Pill",
                "Kapsul bulat sekunder di kanan saat musik & aktivitas paralel",
                settings.split_live_activity_enabled,
                SettingsAction::ToggleSplitLive,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Living Bot Companion",
                "Bot mengikuti kursor, mengantuk setelah 5 mnt idle, dan merayakan fokus",
                settings.living_bot_enabled,
                SettingsAction::ToggleLivingBot,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Pengingat Istirahat & Minum (45 Menit)",
                "Ingatkan untuk istirahatkan mata setiap 45 menit kerja aktif",
                settings.wellness_reminder_enabled,
                SettingsAction::ToggleWellness,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Alert Perangkat (Bluetooth & Charger)",
                "Notifikasi cepat saat earphone BT tersambung atau charger dicolok",
                settings.device_alerts_enabled,
                SettingsAction::ToggleDeviceAlerts,
                &mut hits,
            );
            let _ = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                "Efek Suara UI (Chime & Klik)",
                "Nada klik halus & lonceng notifikasi PCM ringan",
                settings.sfx_enabled,
                SettingsAction::ToggleSfx,
                &mut hits,
            );
        }

        // 5: Sistem / System
        5 => {
            draw_section_label(rt, ctx, cl, cr, y, lang.tr("Bahasa Antarmuka (Go-Global)", "Display Language"));
            y += 22.0;
            let lw = (cr - cl - 8.0) * 0.5;
            for (i, lopt) in [AppLanguage::Id, AppLanguage::En].iter().enumerate() {
                let lr = RectF::new(cl + i as f32 * (lw + 8.0), y, cl + i as f32 * (lw + 8.0) + lw, y + 32.0);
                hits.items.push((lr, SettingsAction::SetLanguage(*lopt)));
                let sel = settings.language == *lopt;
                fill_rounded_rect(
                    rt,
                    lr,
                    9.0,
                    if sel { color_hex(accent, 0.28) } else { color_rgba(38, 38, 42, 1.0) },
                );
                if sel {
                    stroke_rounded_rect(rt, lr.inflate(-0.5, -0.5), 9.0, 1.0, color_hex(accent, 0.8));
                }
                ctx.draw_text(
                    rt,
                    lopt.display_name(),
                    lr,
                    11.5,
                    sel,
                    if sel { color_rgba(255, 255, 255, 1.0) } else { color_rgba(209, 209, 214, 1.0) },
                    ALIGN_CENTER,
                    false,
                );
            }
            y += 42.0;
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                lang.tr("Jalankan Otomatis bersama Windows", "Start Automatically with Windows"),
                lang.tr(
                    "Daftar di HKCU Run agar IslandNative v3 aktif saat login",
                    "Registers HKCU Run so IslandNative starts at sign-in",
                ),
                settings.start_with_windows,
                SettingsAction::ToggleStartWithWindows,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                lang.tr("Intro Login Retro CRT (Startup & Unlock)", "Retro CRT Login Intro (Startup & Unlock)"),
                lang.tr(
                    "Animasi boot CRT singkat (~2 dtk, 0 KB setelah selesai) saat masuk desktop",
                    "Short CRT boot intro (~2s, 0 KB when done) on desktop unlock",
                ),
                settings.login_intro_enabled,
                SettingsAction::ToggleLoginIntro,
                &mut hits,
            );
            y = draw_toggle_row(
                rt, ctx, cl, cr, y, accent,
                lang.tr("Auto Studio Lock Animasi (5 Menit Idle)", "Auto Animated Studio Lock (5m Idle)"),
                lang.tr(
                    "Aktifkan Studio Lock Screen CRT otomatis saat PC diam 5 menit (Pure Rust)",
                    "Launch pure-Rust CRT Studio Lock Screen automatically after 5m idle",
                ),
                settings.auto_studio_lock_idle_sec > 0,
                SettingsAction::ToggleAutoStudioLock,
                &mut hits,
            );
            y += 4.0;
            draw_section_label(rt, ctx, cl, cr, y, lang.tr("Uji Notifikasi Live", "Test Live Notifications"));
            y += 22.0;
            let bw = (cr - cl - 16.0) / 3.0;
            let b1 = RectF::new(cl, y, cl + bw, y + 34.0);
            let b2 = RectF::new(b1.right + 8.0, y, b1.right + 8.0 + bw, y + 34.0);
            let b3 = RectF::new(b2.right + 8.0, y, cr, y + 34.0);
            hits.items.push((b1, SettingsAction::TestChatNotif));
            hits.items.push((b2, SettingsAction::TestBurstNotif));
            hits.items.push((b3, SettingsAction::TestGeneralNotif));
            fill_rounded_rect(rt, b1, 10.0, color_rgba(44, 44, 46, 1.0));
            ctx.draw_text(rt, lang.tr("Tes 1 Chat", "Test 1 Chat"), b1, 11.5, true, color_rgba(242, 242, 247, 1.0), ALIGN_CENTER, false);
            fill_rounded_rect(rt, b2, 10.0, color_hex(accent, 0.24));
            stroke_rounded_rect(rt, b2, 10.0, 1.0, color_hex(accent, 0.55));
            ctx.draw_text(rt, lang.tr("Tes Burst 3 Chat", "Test 3-Chat Burst"), b2, 11.5, true, color_hex(accent, 1.0), ALIGN_CENTER, false);
            fill_rounded_rect(rt, b3, 10.0, color_rgba(44, 44, 46, 1.0));
            ctx.draw_text(rt, lang.tr("Tes Umum", "Test Alert"), b3, 11.5, true, color_rgba(242, 242, 247, 1.0), ALIGN_CENTER, false);
            y += 42.0;

            let info = RectF::new(cl, y, cr, (y + 84.0).min(h - 68.0));
            fill_rounded_rect(rt, info, 12.0, color_rgba(34, 34, 38, 1.0));
            ctx.draw_text(
                rt,
                "IslandNative v4 — Pure Rust & Direct2D",
                RectF::new(info.left + 14.0, info.top + 8.0, info.right - 14.0, info.top + 26.0),
                12.5,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text_wrapped(
                rt,
                lang.tr(
                    "• Alt+Space — Atelier Lens (File, App, Remote) · Alt+Shift+O — OCR\n• Ctrl+Alt+L — Studio Lock · Ctrl+Alt+Space / T / Q — Command / Taskbar / Keluar",
                    "• Alt+Space — Atelier Lens (Files, Apps, Remotes) · Alt+Shift+O — OCR\n• Ctrl+Alt+L — Studio Lock · Ctrl+Alt+Space / T / Q — Command / Taskbar / Quit",
                ),
                RectF::new(info.left + 14.0, info.top + 28.0, info.right - 14.0, info.bottom - 6.0),
                10.3,
                false,
                color_rgba(174, 174, 178, 1.0),
            );
        }

        // 6: Telegram & Notifikasi Universal
        _ => {
            let dll_ready = is_tdjson_installed();
            let card = RectF::new(cl, y, cr, y + 218.0);
            fill_rounded_rect(rt, card, 14.0, color_rgba(34, 34, 38, 1.0));
            ctx.draw_text(
                rt,
                "Telegram TDLib (Notifikasi & Balas Langsung)",
                RectF::new(card.left + 16.0, card.top + 14.0, card.right - 16.0, card.top + 34.0),
                13.5,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            let status_col = if td.ready {
                color_rgba(48, 209, 88, 1.0)
            } else {
                color_rgba(255, 159, 10, 1.0)
            };
            let st_txt = if td.status.is_empty() {
                "belum terhubung"
            } else {
                &td.status
            };
            ctx.draw_text(
                rt,
                &format!("Status: {}", st_txt),
                RectF::new(card.left + 16.0, card.top + 36.0, card.right - 16.0, card.top + 54.0),
                11.8,
                true,
                status_col,
                ALIGN_LEFT,
                false,
            );
            let dll_txt = if dll_ready {
                "✓ Library tdjson.dll terdeteksi & siap digunakan"
            } else {
                "! tdjson.dll belum dipasang — klik Impor tdjson.dll atau Buka Folder"
            };
            ctx.draw_text(
                rt,
                dll_txt,
                RectF::new(card.left + 16.0, card.top + 56.0, card.right - 16.0, card.top + 74.0),
                10.8,
                true,
                if dll_ready {
                    color_rgba(124, 232, 181, 0.96)
                } else {
                    color_rgba(245, 169, 127, 0.96)
                },
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text_wrapped(
                rt,
                "Langkah cepat: 1) Impor tdjson.dll (+ DLL dependensi di folder sama)  ·  2) Ambil API ID & Hash di my.telegram.org  ·  3) Login QR / OTP.",
                RectF::new(card.left + 16.0, card.top + 78.0, card.right - 16.0, card.top + 112.0),
                10.4,
                false,
                color_rgba(168, 168, 174, 1.0),
            );

            // Row 1: Primary Login QR / OTP button
            let btn_login = RectF::new(card.left + 16.0, card.top + 118.0, card.right - 16.0, card.top + 154.0);
            hits.items.push((btn_login, SettingsAction::OpenTgLogin));
            fill_rounded_rect(rt, btn_login, 10.0, color_hex(accent, 1.0));
            ctx.draw_text(
                rt,
                "Pengaturan Login Telegram (QR / OTP)…",
                btn_login.inflate(-8.0, 0.0),
                12.0,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_CENTER,
                false,
            );

            // Row 2: 3 self-service TDLib setup helper buttons
            let gap = 8.0;
            let row2_w = card.width() - 32.0 - gap * 2.0;
            let w_imp = (row2_w * 0.36).round();
            let w_dir = (row2_w * 0.34).round();
            let r2_t = card.top + 164.0;
            let r2_b = card.top + 200.0;
            let b_imp = RectF::new(card.left + 16.0, r2_t, card.left + 16.0 + w_imp, r2_b);
            let b_dir = RectF::new(b_imp.right + gap, r2_t, b_imp.right + gap + w_dir, r2_b);
            let b_api = RectF::new(b_dir.right + gap, r2_t, card.right - 16.0, r2_b);
            hits.items.push((b_imp, SettingsAction::ImportTdlibDll));
            hits.items.push((b_dir, SettingsAction::OpenTdlibFolder));
            hits.items.push((b_api, SettingsAction::OpenTelegramApiPortal));

            fill_rounded_rect(
                rt,
                b_imp,
                9.5,
                if dll_ready {
                    color_rgba(48, 48, 52, 1.0)
                } else {
                    color_hex(accent, 0.24)
                },
            );
            ctx.draw_text(
                rt,
                "Impor tdjson.dll…",
                b_imp.inflate(-6.0, 0.0),
                10.6,
                true,
                if dll_ready {
                    color_rgba(242, 242, 247, 1.0)
                } else {
                    color_hex(accent, 1.0)
                },
                ALIGN_CENTER,
                false,
            );
            fill_rounded_rect(rt, b_dir, 9.5, color_rgba(48, 48, 52, 1.0));
            ctx.draw_text(
                rt,
                "Buka Folder TDLib",
                b_dir.inflate(-6.0, 0.0),
                10.6,
                true,
                color_rgba(242, 242, 247, 1.0),
                ALIGN_CENTER,
                false,
            );
            fill_rounded_rect(rt, b_api, 9.5, color_rgba(48, 48, 52, 1.0));
            ctx.draw_text(
                rt,
                "Ambil API ID ↗",
                b_api.inflate(-6.0, 0.0),
                10.6,
                true,
                color_rgba(242, 242, 247, 1.0),
                ALIGN_CENTER,
                false,
            );
            y += 232.0;

            let uni = RectF::new(cl, y, cr, (y + 114.0).min(footer_top - 8.0));
            fill_rounded_rect(rt, uni, 14.0, color_rgba(34, 34, 38, 1.0));
            ctx.draw_text(
                rt,
                "Notifikasi Universal Windows (Tanpa TDLib)",
                RectF::new(uni.left + 16.0, uni.top + 12.0, uni.right - 16.0, uni.top + 32.0),
                13.0,
                true,
                color_rgba(255, 255, 255, 1.0),
                ALIGN_LEFT,
                false,
            );
            ctx.draw_text_wrapped(
                rt,
                "IslandNative v3 tetap otomatis menangkap toast dari semua aplikasi Windows (Telegram Desktop, WhatsApp, Discord, Slack, Mail, Browser). Dengan TDLib aktif, balasan dikirim langsung tanpa membuka jendela Telegram.",
                RectF::new(uni.left + 16.0, uni.top + 36.0, uni.right - 16.0, uni.bottom - 10.0),
                11.0,
                false,
                color_rgba(174, 174, 178, 1.0),
            );
        }
    }

    // Bottom footer separator + Cancel / Save buttons
    draw_line(
        rt,
        sidebar_w,
        footer_top,
        w,
        footer_top,
        1.0,
        color_rgba(255, 255, 255, 0.08),
        None,
    );
    let save_r = RectF::new(cr - 116.0, footer_top + 14.0, cr, footer_top + 48.0);
    let cancel_r = RectF::new(save_r.left - 100.0, footer_top + 14.0, save_r.left - 10.0, footer_top + 48.0);
    hits.items.push((save_r, SettingsAction::Save));
    hits.items.push((cancel_r, SettingsAction::Cancel));
    fill_rounded_rect(rt, cancel_r, 10.0, color_rgba(44, 44, 46, 1.0));
    ctx.draw_text(rt, lang.tr("Batal", "Cancel"), cancel_r, 12.5, true, color_rgba(229, 229, 234, 1.0), ALIGN_CENTER, false);
    fill_rounded_rect(rt, save_r, 10.0, color_hex(accent, 1.0));
    ctx.draw_text(rt, lang.tr("Simpan", "Save"), save_r, 12.5, true, color_rgba(255, 255, 255, 1.0), ALIGN_CENTER, false);

    hits
}

fn draw_section_label(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    left: f32,
    right: f32,
    y: f32,
    text: &str,
) {
    ctx.draw_text(
        rt,
        text,
        RectF::new(left, y, right, y + 18.0),
        11.0,
        true,
        color_rgba(152, 152, 157, 1.0),
        ALIGN_LEFT,
        false,
    );
}

fn draw_segmented_row(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    accent: &str,
    opts: &[(&str, bool, SettingsAction)],
    hits: &mut SettingsHitMap,
) {
    fill_rounded_rect(rt, rect, 10.0, color_rgba(34, 34, 38, 1.0));
    let n = opts.len().max(1) as f32;
    let sw = (rect.width() - 8.0) / n;
    for (i, &(label, active, action)) in opts.iter().enumerate() {
        let r = RectF::new(
            rect.left + 4.0 + i as f32 * sw,
            rect.top + 4.0,
            rect.left + 4.0 + (i + 1) as f32 * sw,
            rect.bottom - 4.0,
        );
        hits.items.push((r, action));
        if active {
            fill_rounded_rect(rt, r, 7.0, color_hex(accent, 0.90));
        }
        ctx.draw_text(
            rt,
            label,
            r,
            11.5,
            active,
            if active {
                color_rgba(255, 255, 255, 1.0)
            } else {
                color_rgba(199, 199, 204, 1.0)
            },
            ALIGN_CENTER,
            false,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle_row(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    left: f32,
    right: f32,
    y: f32,
    accent: &str,
    title: &str,
    subtitle: &str,
    value: bool,
    action: SettingsAction,
    hits: &mut SettingsHitMap,
) -> f32 {
    let row = RectF::new(left, y, right, y + 52.0);
    hits.items.push((row, action));
    fill_rounded_rect(rt, row, 12.0, color_rgba(34, 34, 38, 1.0));
    ctx.draw_text(
        rt,
        title,
        RectF::new(row.left + 14.0, row.top + 8.0, row.right - 68.0, row.top + 26.0),
        12.5,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    ctx.draw_text(
        rt,
        subtitle,
        RectF::new(row.left + 14.0, row.top + 27.0, row.right - 68.0, row.bottom - 6.0),
        10.5,
        false,
        color_rgba(152, 152, 157, 1.0),
        ALIGN_LEFT,
        false,
    );

    // macOS pill toggle switch
    let sw = RectF::new(row.right - 54.0, row.mid_y() - 12.0, row.right - 14.0, row.mid_y() + 12.0);
    fill_rounded_rect(
        rt,
        sw,
        12.0,
        if value {
            color_hex(accent, 1.0)
        } else {
            color_rgba(68, 68, 72, 1.0)
        },
    );
    let knob_x = if value { sw.right - 12.0 } else { sw.left + 12.0 };
    fill_circle(rt, knob_x, sw.mid_y(), 9.0, color_rgba(255, 255, 255, 1.0));

    y + 60.0
}

fn mascot_label(style: BotMascotStyle) -> &'static str {
    match style {
        BotMascotStyle::AutoSquad => "Auto Squad (6)",
        BotMascotStyle::LavenderMusic => "Lavender Music",
        BotMascotStyle::MintExplorer => "Mint Explorer",
        BotMascotStyle::PeachWizard => "Peach Wizard",
        BotMascotStyle::SkyStarGlasses => "Sky Star",
        BotMascotStyle::ButterGoggles => "Butter Goggles",
        BotMascotStyle::LilacBeanie => "Lilac Beanie",
        BotMascotStyle::ClassicFluent => "Classic Fluent",
    }
}

// =========================================================================
// Telegram TDLib Login Window Renderer (460×560 DIP)
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TgLoginAction {
    FocusField(usize),
    LoginQr,
    LoginPhone,
    SubmitCode,
    SubmitPassword,
    ResetSession,
    Close,
}

#[derive(Debug, Clone, Default)]
pub struct TgLoginViewState {
    pub status: TdStatusSnapshot,
    pub api_id: TextInputState,
    pub api_hash: TextInputState,
    pub phone: TextInputState,
    pub code: TextInputState,
    pub password: TextInputState,
    pub now_ms: i64,
}

#[derive(Debug, Clone, Default)]
pub struct TgLoginHitMap {
    pub items: Vec<(RectF, TgLoginAction)>,
}

pub fn draw_tg_login_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    accent: &str,
    v: &TgLoginViewState,
) -> TgLoginHitMap {
    let mut hits = TgLoginHitMap::default();
    fill_rounded_rect(rt, RectF::new(0.0, 0.0, w, h), 0.0, color_rgba(22, 22, 25, 1.0));

    let l = 22.0_f32;
    let r = w - 22.0;

    ctx.draw_text(
        rt,
        "Koneksi Telegram (TDLib)",
        RectF::new(l, 18.0, r, 44.0),
        18.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );

    // Live status pill
    let st_box = RectF::new(l, 50.0, r, 86.0);
    let st_col = if v.status.ready {
        color_rgba(48, 209, 88, 1.0)
    } else if v.status.status.starts_with("galat") {
        color_rgba(255, 69, 58, 1.0)
    } else {
        color_hex(accent, 1.0)
    };
    fill_rounded_rect(
        rt,
        st_box,
        10.0,
        if v.status.ready {
            color_rgba(48, 209, 88, 0.16)
        } else {
            color_rgba(36, 36, 40, 1.0)
        },
    );
    let st_text = if v.status.status.is_empty() {
        "Belum terhubung"
    } else {
        &v.status.status
    };
    ctx.draw_text(
        rt,
        st_text,
        st_box.inflate(-12.0, 0.0),
        11.5,
        true,
        st_col,
        ALIGN_LEFT,
        false,
    );

    let mut y = 98.0_f32;

    // QR Code card if TDLib provided a tg://login link!
    if !v.status.qr_link.trim().is_empty() {
        if let Some((qsz, qbits)) = build_qr_matrix(&v.status.qr_link) {
            let qr_size = 140.0_f32;
            let qr_box = RectF::new((w - qr_size) * 0.5, y, (w + qr_size) * 0.5, y + qr_size);
            fill_rounded_rect(rt, qr_box, 12.0, color_rgba(255, 255, 255, 1.0));
            let pad = 14.0_f32;
            let cell = (qr_size - pad * 2.0) / qsz as f32;
            let blk = color_rgba(0, 0, 0, 1.0);
            for row in 0..qsz {
                for col in 0..qsz {
                    if qbits[row * qsz + col] {
                        let mx = qr_box.left + pad + col as f32 * cell;
                        let my = qr_box.top + pad + row as f32 * cell;
                        fill_rounded_rect(rt, RectF::new(mx, my, mx + cell + 0.35, my + cell + 0.35), 0.2, blk);
                    }
                }
            }
            y += qr_size + 12.0;
        }
    }

    // Credential fields
    let half = (r - l - 10.0) * 0.5;
    draw_input_box(rt, ctx, RectF::new(l, y, l + half, y + 48.0), accent, "API ID", "Contoh: 12345678", &v.api_id, false, v.now_ms, 0, &mut hits);
    draw_input_box(rt, ctx, RectF::new(l + half + 10.0, y, r, y + 48.0), accent, "Nomor Telepon", "+62812…", &v.phone, false, v.now_ms, 2, &mut hits);
    y += 58.0;

    draw_input_box(rt, ctx, RectF::new(l, y, r, y + 48.0), accent, "API Hash (my.telegram.org)", "32 karakter hex", &v.api_hash, false, v.now_ms, 1, &mut hits);
    y += 58.0;

    // QR + Phone connect buttons
    let qr_btn = RectF::new(l, y, l + half, y + 36.0);
    let ph_btn = RectF::new(l + half + 10.0, y, r, y + 36.0);
    hits.items.push((qr_btn, TgLoginAction::LoginQr));
    hits.items.push((ph_btn, TgLoginAction::LoginPhone));
    fill_rounded_rect(rt, qr_btn, 10.0, color_hex(accent, 1.0));
    ctx.draw_text(rt, "Login via QR Code", qr_btn, 12.0, true, color_rgba(255, 255, 255, 1.0), ALIGN_CENTER, false);
    fill_rounded_rect(rt, ph_btn, 10.0, color_rgba(44, 44, 48, 1.0));
    ctx.draw_text(rt, "Hubungkan Telepon", ph_btn, 12.0, true, color_rgba(242, 242, 247, 1.0), ALIGN_CENTER, false);
    y += 50.0;

    // OTP Code row
    let code_btn = RectF::new(r - 110.0, y + 18.0, r, y + 48.0);
    draw_input_box(rt, ctx, RectF::new(l, y, code_btn.left - 8.0, y + 48.0), accent, "Kode OTP Telegram", "5 digit kode", &v.code, false, v.now_ms, 3, &mut hits);
    hits.items.push((code_btn, TgLoginAction::SubmitCode));
    fill_rounded_rect(rt, code_btn, 9.0, color_hex(accent, 0.24));
    ctx.draw_text(rt, "Kirim OTP", code_btn, 11.5, true, color_hex(accent, 1.0), ALIGN_CENTER, false);
    y += 58.0;

    // 2FA Password row
    let pw_btn = RectF::new(r - 110.0, y + 18.0, r, y + 48.0);
    draw_input_box(rt, ctx, RectF::new(l, y, pw_btn.left - 8.0, y + 48.0), accent, "Sandi 2FA (jika aktif)", "••••••••", &v.password, true, v.now_ms, 4, &mut hits);
    hits.items.push((pw_btn, TgLoginAction::SubmitPassword));
    fill_rounded_rect(rt, pw_btn, 9.0, color_hex(accent, 0.24));
    ctx.draw_text(rt, "Kirim 2FA", pw_btn, 11.5, true, color_hex(accent, 1.0), ALIGN_CENTER, false);

    // Bottom buttons: Reset Session & Close
    let reset_r = RectF::new(l, h - 50.0, l + 160.0, h - 16.0);
    let close_r = RectF::new(r - 104.0, h - 50.0, r, h - 16.0);
    hits.items.push((reset_r, TgLoginAction::ResetSession));
    hits.items.push((close_r, TgLoginAction::Close));
    fill_rounded_rect(rt, reset_r, 9.0, color_rgba(255, 69, 58, 0.18));
    ctx.draw_text(rt, "Keluar / Reset Sesi", reset_r, 11.5, true, color_rgba(255, 69, 58, 1.0), ALIGN_CENTER, false);
    fill_rounded_rect(rt, close_r, 9.0, color_rgba(44, 44, 48, 1.0));
    ctx.draw_text(rt, "Tutup", close_r, 12.0, true, color_rgba(242, 242, 247, 1.0), ALIGN_CENTER, false);

    hits
}

#[allow(clippy::too_many_arguments)]
fn draw_input_box(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    rect: RectF,
    accent: &str,
    label: &str,
    placeholder: &str,
    inp: &TextInputState,
    masked: bool,
    now_ms: i64,
    field_idx: usize,
    hits: &mut TgLoginHitMap,
) {
    ctx.draw_text(
        rt,
        label,
        RectF::new(rect.left, rect.top, rect.right, rect.top + 16.0),
        10.5,
        true,
        color_rgba(174, 174, 178, 1.0),
        ALIGN_LEFT,
        false,
    );
    let box_r = RectF::new(rect.left, rect.top + 18.0, rect.right, rect.bottom);
    hits.items.push((box_r, TgLoginAction::FocusField(field_idx)));
    fill_rounded_rect(rt, box_r, 9.0, color_rgba(34, 34, 38, 1.0));
    stroke_rounded_rect(
        rt,
        box_r.inflate(-0.5, -0.5),
        9.0,
        1.0,
        if inp.focused {
            color_hex(accent, 0.90)
        } else {
            color_rgba(255, 255, 255, 0.10)
        },
    );
    let inner = box_r.inflate(-9.0, 0.0);
    let shown = if masked {
        "•".repeat(inp.text.chars().count())
    } else {
        inp.text.clone()
    };
    if shown.is_empty() {
        ctx.draw_text(rt, placeholder, inner, 11.5, false, color_rgba(116, 116, 122, 1.0), ALIGN_LEFT, false);
    } else {
        ctx.draw_text(rt, &shown, inner, 11.5, false, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, false);
    }
    if inp.caret_visible(now_ms) {
        let pre = if masked {
            "•".repeat(inp.text_before_cursor().chars().count())
        } else {
            inp.text_before_cursor().to_string()
        };
        let pw = ctx.measure_text_width(&pre, 11.5, false);
        let cx = (inner.left + pw).min(inner.right - 2.0);
        draw_line(rt, cx, box_r.top + 6.0, cx, box_r.bottom - 6.0, 1.2, color_hex(accent, 1.0), None);
    }
}
