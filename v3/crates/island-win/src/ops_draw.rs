//! Pure Direct2D/DirectWrite renderer for the lazy Mica Dark Ops Manager Window (860×600 DIP).
//! Covers 5 tabs: Overview & RAM Trim, Startup & Tasks, Services, File Lock Finder, Ports & Connections.

use crate::d2d::{
    color_hex, color_rgba, draw_line, fill_circle, fill_rounded_rect, stroke_rounded_rect,
    D2dContext, ALIGN_CENTER, ALIGN_LEFT,
};
use crate::text_input::TextInputState;
use island_core::geometry::RectF;
use island_core::i18n::AppLanguage;
use island_core::ops_opt::{
    FileLockItem, OpsRuntimeStatus, PortConnItem, RiskLevel, RollbackEntry, ServiceItem,
    ServiceRunState, StartupItem,
};
use island_core::settings::AppSettings;
use island_core::HardwareSnapshot;
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

pub const OPS_W_DIP: u32 = 860;
pub const OPS_H_DIP: u32 = 600;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpsAction {
    SelectTab(usize),
    Refresh,
    TrimRamNow,
    ToggleAutoTrim,
    ThresholdStep(i8),
    CooldownStep(i32),
    InstallService,
    UninstallService,
    RestoreEntry(String),
    ToggleStartup(String),
    ToggleServiceRun(String),
    CycleServiceStart(String),
    BrowseLockFile,
    QueryFileLocks,
    KillLockPid(String),
    CloseTcpPort {
        local_ip: String,
        local_port: u16,
        remote_ip: String,
        remote_port: u16,
    },
    KillPortProc(String),
    FocusInput,
    ClearConfirm,
}

#[derive(Debug, Clone, Default)]
pub struct OpsHitMap {
    pub items: Vec<(RectF, OpsAction)>,
    pub input_rect: RectF,
    pub list_rect: RectF,
}

pub struct OpsViewState<'a> {
    pub active_tab: usize,
    pub scroll_offset: usize,
    pub confirm_key: Option<&'a str>,
    pub hardware: &'a HardwareSnapshot,
    pub ops: &'a OpsRuntimeStatus,
    pub startup_items: &'a [StartupItem],
    pub service_items: &'a [ServiceItem],
    pub file_locks: &'a [FileLockItem],
    pub lock_error: &'a str,
    pub ports: &'a [PortConnItem],
    pub rollback_entries: &'a [RollbackEntry],
    pub input: &'a TextInputState,
    pub filter_text: &'a str,
}

fn risk_label(risk: RiskLevel, lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::Id => risk.label_id(),
        AppLanguage::En => risk.label_en(),
    }
}

fn draw_pill_btn(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    r: RectF,
    label: &str,
    bg: (u8, u8, u8, f32),
    fg_hex: &str,
    border_hex: Option<&str>,
) {
    fill_rounded_rect(rt, r, 7.0, color_rgba(bg.0, bg.1, bg.2, bg.3));
    if let Some(bh) = border_hex {
        stroke_rounded_rect(rt, r.inflate(-0.5, -0.5), 7.0, 0.9, color_hex(bh, 0.55));
    }
    ctx.draw_text(rt, label, r, 10.0, true, color_hex(fg_hex, 1.0), ALIGN_CENTER, false);
}

fn draw_badge(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    r: RectF,
    label: &str,
    col_hex: &str,
) {
    fill_rounded_rect(rt, r, 6.0, color_hex(col_hex, 0.18));
    ctx.draw_text(rt, label, r, 9.0, true, color_hex(col_hex, 1.0), ALIGN_CENTER, false);
}

pub fn draw_ops_frame(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    w: f32,
    h: f32,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
) -> OpsHitMap {
    let mut hits = OpsHitMap::default();
    let lang = settings.language;
    let accent = &settings.palette().accent_hex;

    // Background & sidebar matching SettingsWindowHost
    fill_rounded_rect(rt, RectF::new(0.0, 0.0, w, h), 0.0, color_rgba(24, 24, 27, 1.0));
    let sidebar_w = 204.0_f32;
    fill_rounded_rect(rt, RectF::new(0.0, 0.0, sidebar_w, h), 0.0, color_rgba(16, 16, 18, 1.0));
    draw_line(rt, sidebar_w, 0.0, sidebar_w, h, 1.0, color_rgba(255, 255, 255, 0.08), None);

    // Header + privilege badge
    ctx.draw_text(
        rt,
        "IslandNative Ops",
        RectF::new(16.0, 16.0, sidebar_w - 12.0, 38.0),
        16.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    let (priv_lbl, priv_col) = if v.ops.svc_running {
        (lang.tr("Service Aktif", "Service Active"), "#30D158")
    } else if v.ops.svc_installed {
        (lang.tr("Service Siaga", "Service Stopped"), "#FF9F0A")
    } else {
        (lang.tr("Mode Non-Admin", "Non-Admin Mode"), "#38BDF8")
    };
    let badge_r = RectF::new(16.0, 40.0, 138.0, 58.0);
    draw_badge(rt, ctx, badge_r, priv_lbl, priv_col);

    // 5 Sidebar tabs
    let unrestored = v.rollback_entries.iter().filter(|e| !e.restored).count();
    let navs = [
        ("\u{E9D9}", lang.tr("Ringkasan & RAM", "Overview & RAM")),
        ("\u{E7B8}", lang.tr("Startup & Tasks", "Startup & Tasks")),
        ("\u{E713}", "Services"),
        ("\u{E72E}", "File Lock"),
        ("\u{E774}", lang.tr("Port & Koneksi", "Ports & Net")),
    ];
    let mut ny = 74.0_f32;
    for (idx, (glyph, label)) in navs.iter().enumerate() {
        let nr = RectF::new(12.0, ny, sidebar_w - 12.0, ny + 34.0);
        hits.items.push((nr, OpsAction::SelectTab(idx)));
        let active = v.active_tab == idx;
        if active {
            fill_rounded_rect(rt, nr, 8.0, color_hex(accent, 0.22));
        }
        ctx.draw_glyph(
            rt,
            glyph,
            RectF::new(nr.left + 8.0, nr.top, nr.left + 30.0, nr.bottom),
            13.0,
            if active { color_hex(accent, 1.0) } else { color_rgba(161, 161, 170, 1.0) },
        );
        ctx.draw_text(
            rt,
            label,
            RectF::new(nr.left + 34.0, nr.top, nr.right - 8.0, nr.bottom),
            12.0,
            active,
            if active { color_rgba(255, 255, 255, 1.0) } else { color_rgba(212, 212, 216, 1.0) },
            ALIGN_LEFT,
            false,
        );
        ny += 39.0;
    }

    // Sidebar footer: Rollback counter + Service Install/Uninstall opt-in button
    let rb_txt = format!("Rollback: {unrestored}");
    ctx.draw_text(
        rt,
        &rb_txt,
        RectF::new(16.0, h - 98.0, sidebar_w - 16.0, h - 78.0),
        10.5,
        true,
        if unrestored > 0 { color_hex("#FF9F0A", 1.0) } else { color_rgba(142, 142, 147, 1.0) },
        ALIGN_LEFT,
        true,
    );
    let nt_txt = if v.ops.nt_sampler_active {
        "Sampler: NT API"
    } else {
        "Sampler: Toolhelp32"
    };
    ctx.draw_text(
        rt,
        nt_txt,
        RectF::new(16.0, h - 80.0, sidebar_w - 16.0, h - 62.0),
        9.5,
        false,
        color_rgba(142, 142, 147, 1.0),
        ALIGN_LEFT,
        false,
    );

    let svc_btn = RectF::new(12.0, h - 50.0, sidebar_w - 12.0, h - 18.0);
    if v.ops.svc_installed {
        draw_pill_btn(
            rt,
            ctx,
            svc_btn,
            lang.tr("Uninstall Service", "Uninstall Service"),
            (255, 69, 58, 0.16),
            "#FF6961",
            Some("#FF453A"),
        );
        hits.items.push((svc_btn, OpsAction::UninstallService));
    } else {
        draw_pill_btn(
            rt,
            ctx,
            svc_btn,
            lang.tr("Install Service (UAC)", "Install Service (UAC)"),
            (48, 209, 88, 0.16),
            "#30D158",
            Some("#30D158"),
        );
        hits.items.push((svc_btn, OpsAction::InstallService));
    }

    // Main pane header
    let px = sidebar_w + 20.0;
    let pw = w - px - 20.0;
    let pr = RectF::new(px, 16.0, px + pw, h - 16.0);
    hits.list_rect = RectF::new(pr.left, pr.top + 88.0, pr.right, pr.bottom - 28.0);

    let title = navs.get(v.active_tab).map(|n| n.1).unwrap_or("Ops");
    ctx.draw_text(
        rt,
        title,
        RectF::new(pr.left, 16.0, pr.right - 108.0, 42.0),
        19.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    let ref_r = RectF::new(pr.right - 92.0, 18.0, pr.right, 44.0);
    draw_pill_btn(rt, ctx, ref_r, lang.tr("Muat Ulang", "Refresh"), (44, 44, 46, 1.0), "#E5E5EA", None);
    hits.items.push((ref_r, OpsAction::Refresh));

    // Content dispatch
    match v.active_tab {
        0 => draw_overview_tab(rt, ctx, pr, settings, v, &mut hits),
        1 => draw_startup_tab(rt, ctx, pr, settings, v, &mut hits),
        2 => draw_services_tab(rt, ctx, pr, settings, v, &mut hits),
        3 => draw_file_lock_tab(rt, ctx, pr, settings, v, &mut hits),
        _ => draw_ports_tab(rt, ctx, pr, settings, v, &mut hits),
    }

    // Bottom status toast strip
    let st_y = h - 32.0;
    draw_line(rt, pr.left, st_y - 4.0, pr.right, st_y - 4.0, 0.8, color_rgba(255, 255, 255, 0.06), None);
    let st_msg = if v.ops.last_message.is_empty() {
        lang.tr(
            "Aman: semua perubahan Startup/Task/Service dicatat ke rollback snapshot.",
            "Safe: every Startup/Task/Service change records a rollback snapshot first.",
        )
    } else {
        &v.ops.last_message
    };
    ctx.draw_text(
        rt,
        st_msg,
        RectF::new(pr.left, st_y, pr.right, h - 8.0),
        10.0,
        false,
        if v.ops.last_error {
            color_hex("#FF9F0A", 1.0)
        } else {
            color_rgba(161, 161, 170, 1.0)
        },
        ALIGN_LEFT,
        false,
    );

    hits
}

fn draw_overview_tab(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pr: RectF,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
    hits: &mut OpsHitMap,
) {
    let lang = settings.language;
    let hw = v.hardware;
    let ram_pct = hw.ram_percent();
    let card_gap = 10.0_f32;
    let cw = (pr.width() - card_gap * 2.0) / 3.0;
    let cy = 54.0_f32;
    let ram_sub = format!("{:.1} / {:.0} GB", hw.ram_used_gb, hw.ram_total_gb);
    let disk_sub = format!("{} {:.0} GB {}", lang.tr("dari", "of"), hw.disk_total_gb, lang.tr("kosong", "free"));
    let cards = [
        ("CPU", format!("{:.0}%", hw.cpu_load), lang.tr("Beban Sistem", "System Load"), "#0A84FF"),
        (
            "RAM",
            format!("{:.0}%", ram_pct),
            ram_sub.as_str(),
            if ram_pct >= settings.ops_ram_trim_threshold_pct as f32 { "#FF453A" } else { "#BF5AF2" },
        ),
        (
            "DISK C:",
            format!("{:.1} GB", hw.disk_free_gb),
            disk_sub.as_str(),
            if hw.is_disk_low() { "#FF453A" } else { "#38BDF8" },
        ),
    ];
    for (i, (title, val, sub, col)) in cards.iter().enumerate() {
        let x = pr.left + i as f32 * (cw + card_gap);
        let r = RectF::new(x, cy, x + cw, cy + 78.0);
        fill_rounded_rect(rt, r, 12.0, color_rgba(32, 32, 36, 1.0));
        ctx.draw_text(rt, title, RectF::new(r.left + 12.0, r.top + 8.0, r.right - 12.0, r.top + 24.0), 10.0, true, color_hex(col, 1.0), ALIGN_LEFT, false);
        ctx.draw_text(rt, val, RectF::new(r.left + 12.0, r.top + 24.0, r.right - 12.0, r.top + 54.0), 22.0, true, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, true);
        ctx.draw_text(rt, sub, RectF::new(r.left + 12.0, r.top + 54.0, r.right - 12.0, r.top + 72.0), 10.0, false, color_rgba(161, 161, 170, 1.0), ALIGN_LEFT, true);
    }

    // RAM Trim Control Card
    let trim_card = RectF::new(pr.left, cy + 92.0, pr.right, cy + 190.0);
    fill_rounded_rect(rt, trim_card, 12.0, color_rgba(32, 32, 36, 1.0));
    ctx.draw_text(
        rt,
        lang.tr("RAM Working-Set Trim (Ambang Aman)", "RAM Working-Set Trim (Threshold-Gated)"),
        RectF::new(trim_card.left + 14.0, trim_card.top + 10.0, trim_card.right - 180.0, trim_card.top + 30.0),
        13.0,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    let last_trim_str = if let Some(t) = &v.ops.last_trim {
        format!(
            "{}: {} MB ({} proc, skip {})",
            lang.tr("Terakhir", "Last"),
            t.freed_mb,
            t.processes_trimmed,
            t.processes_skipped
        )
    } else {
        lang.tr(
            "Melepas memori idle hanya saat manual atau RAM melewati ambang + cooldown.",
            "Releases idle pages only on manual trigger or RAM >= threshold + cooldown.",
        )
        .to_string()
    };
    ctx.draw_text(
        rt,
        &last_trim_str,
        RectF::new(trim_card.left + 14.0, trim_card.top + 32.0, trim_card.right - 180.0, trim_card.top + 52.0),
        10.5,
        false,
        color_rgba(161, 161, 170, 1.0),
        ALIGN_LEFT,
        false,
    );

    let trim_btn = RectF::new(trim_card.right - 160.0, trim_card.top + 14.0, trim_card.right - 14.0, trim_card.top + 46.0);
    draw_pill_btn(
        rt,
        ctx,
        trim_btn,
        lang.tr("Trim RAM Sekarang", "Trim RAM Now"),
        (191, 90, 242, 0.24),
        "#E5C6FF",
        Some("#BF5AF2"),
    );
    hits.items.push((trim_btn, OpsAction::TrimRamNow));

    // Row of controls inside trim card: Auto-trim toggle + threshold steppers + cooldown steppers
    let ry = trim_card.top + 60.0;
    let toggle_r = RectF::new(trim_card.left + 14.0, ry, trim_card.left + 174.0, ry + 26.0);
    let auto_on = settings.ops_auto_trim_enabled;
    draw_pill_btn(
        rt,
        ctx,
        toggle_r,
        if auto_on {
            lang.tr("Auto-Trim: AKTIF", "Auto-Trim: ON")
        } else {
            lang.tr("Auto-Trim: MATI", "Auto-Trim: OFF")
        },
        if auto_on { (48, 209, 88, 0.20) } else { (44, 44, 46, 1.0) },
        if auto_on { "#30D158" } else { "#AEAEB2" },
        if auto_on { Some("#30D158") } else { None },
    );
    hits.items.push((toggle_r, OpsAction::ToggleAutoTrim));

    let th_lbl = format!("{} {}%", lang.tr("Ambang:", "Threshold:"), settings.ops_ram_trim_threshold_pct);
    ctx.draw_text(rt, &th_lbl, RectF::new(toggle_r.right + 16.0, ry, toggle_r.right + 114.0, ry + 26.0), 10.5, true, color_rgba(229, 229, 234, 1.0), ALIGN_LEFT, true);
    let th_m = RectF::new(toggle_r.right + 116.0, ry, toggle_r.right + 142.0, ry + 26.0);
    let th_p = RectF::new(th_m.right + 4.0, ry, th_m.right + 30.0, ry + 26.0);
    draw_pill_btn(rt, ctx, th_m, "-", (44, 44, 46, 1.0), "#FFFFFF", None);
    draw_pill_btn(rt, ctx, th_p, "+", (44, 44, 46, 1.0), "#FFFFFF", None);
    hits.items.push((th_m, OpsAction::ThresholdStep(-5)));
    hits.items.push((th_p, OpsAction::ThresholdStep(5)));

    let cd_min = settings.ops_ram_trim_cooldown_sec / 60;
    let cd_lbl = format!("{} {}m", lang.tr("Jeda:", "Cooldown:"), cd_min);
    ctx.draw_text(rt, &cd_lbl, RectF::new(th_p.right + 16.0, ry, th_p.right + 96.0, ry + 26.0), 10.5, true, color_rgba(229, 229, 234, 1.0), ALIGN_LEFT, true);
    let cd_m = RectF::new(th_p.right + 98.0, ry, th_p.right + 124.0, ry + 26.0);
    let cd_p = RectF::new(cd_m.right + 4.0, ry, cd_m.right + 30.0, ry + 26.0);
    draw_pill_btn(rt, ctx, cd_m, "-", (44, 44, 46, 1.0), "#FFFFFF", None);
    draw_pill_btn(rt, ctx, cd_p, "+", (44, 44, 46, 1.0), "#FFFFFF", None);
    hits.items.push((cd_m, OpsAction::CooldownStep(-60)));
    hits.items.push((cd_p, OpsAction::CooldownStep(60)));

    // Rollback Snapshot Log
    let rb_y = trim_card.bottom + 14.0;
    ctx.draw_text(
        rt,
        lang.tr("Riwayat Perubahan & Rollback 1-Klik", "Change History & 1-Click Rollback"),
        RectF::new(pr.left, rb_y, pr.right, rb_y + 22.0),
        12.5,
        true,
        color_rgba(255, 255, 255, 1.0),
        ALIGN_LEFT,
        false,
    );
    let list_r = RectF::new(pr.left, rb_y + 26.0, pr.right, pr.bottom - 26.0);
    fill_rounded_rect(rt, list_r, 12.0, color_rgba(28, 28, 30, 1.0));

    let rows: Vec<&RollbackEntry> = v.rollback_entries.iter().rev().skip(v.scroll_offset).take(8).collect();
    if rows.is_empty() {
        ctx.draw_text(
            rt,
            lang.tr("Belum ada perubahan Startup/Task/Service.", "No Startup/Task/Service changes recorded yet."),
            list_r,
            11.0,
            false,
            color_rgba(142, 142, 147, 1.0),
            ALIGN_CENTER,
            false,
        );
    } else {
        for (i, e) in rows.iter().enumerate() {
            let y = list_r.top + 8.0 + i as f32 * 34.0;
            if y + 30.0 > list_r.bottom {
                break;
            }
            let row_txt = format!("{}  ({} → {})", e.display_name, e.previous_value, e.new_value);
            ctx.draw_text(rt, &row_txt, RectF::new(list_r.left + 12.0, y, list_r.right - 102.0, y + 26.0), 11.0, !e.restored, color_rgba(242, 242, 247, if e.restored { 0.55 } else { 1.0 }), ALIGN_LEFT, false);
            let br = RectF::new(list_r.right - 90.0, y + 2.0, list_r.right - 12.0, y + 24.0);
            if e.restored {
                draw_badge(rt, ctx, br, lang.tr("Pulih", "Restored"), "#30D158");
            } else {
                draw_pill_btn(rt, ctx, br, lang.tr("Restore", "Restore"), (56, 189, 248, 0.20), "#BAE6FD", Some("#38BDF8"));
                hits.items.push((br, OpsAction::RestoreEntry(e.id.clone())));
            }
        }
    }
}

fn draw_filter_bar(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    r: RectF,
    text: &str,
    placeholder: &str,
    focused: bool,
    hits: &mut OpsHitMap,
) {
    hits.input_rect = r;
    fill_rounded_rect(rt, r, 8.0, color_rgba(32, 32, 36, 1.0));
    stroke_rounded_rect(
        rt,
        r.inflate(-0.5, -0.5),
        8.0,
        1.0,
        if focused { color_hex("#0A84FF", 0.85) } else { color_rgba(255, 255, 255, 0.10) },
    );
    let shown = if text.is_empty() { placeholder } else { text };
    ctx.draw_text(
        rt,
        shown,
        RectF::new(r.left + 12.0, r.top, r.right - 12.0, r.bottom),
        11.5,
        false,
        if text.is_empty() { color_rgba(142, 142, 147, 1.0) } else { color_rgba(255, 255, 255, 1.0) },
        ALIGN_LEFT,
        false,
    );
    hits.items.push((r, OpsAction::FocusInput));
}

fn draw_startup_tab(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pr: RectF,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
    hits: &mut OpsHitMap,
) {
    let lang = settings.language;
    let f_r = RectF::new(pr.left, 52.0, pr.right, 84.0);
    draw_filter_bar(
        rt,
        ctx,
        f_r,
        v.filter_text,
        lang.tr("Filter nama, sumber (HKCU/HKLM/Task), atau path…", "Filter name, source (HKCU/HKLM/Task), or path…"),
        true,
        hits,
    );

    let list_r = RectF::new(pr.left, 94.0, pr.right, pr.bottom - 26.0);
    fill_rounded_rect(rt, list_r, 12.0, color_rgba(28, 28, 30, 1.0));
    let q = v.filter_text.trim().to_ascii_lowercase();
    let filtered: Vec<&StartupItem> = v
        .startup_items
        .iter()
        .filter(|it| {
            q.is_empty()
                || it.name.to_ascii_lowercase().contains(&q)
                || it.target.to_ascii_lowercase().contains(&q)
                || it.source.short_label().to_ascii_lowercase().contains(&q)
        })
        .collect();

    let visible: Vec<&StartupItem> = filtered.into_iter().skip(v.scroll_offset).take(11).collect();
    if visible.is_empty() {
        ctx.draw_text(rt, lang.tr("Tidak ada item startup cocok.", "No matching startup entries."), list_r, 11.5, false, color_rgba(142, 142, 147, 1.0), ALIGN_CENTER, false);
        return;
    }

    for (i, it) in visible.iter().enumerate() {
        let y = list_r.top + 8.0 + i as f32 * 39.0;
        if y + 34.0 > list_r.bottom {
            break;
        }
        fill_circle(
            rt,
            list_r.left + 14.0,
            y + 15.0,
            3.5,
            if it.enabled { color_hex("#30D158", 1.0) } else { color_rgba(99, 99, 102, 1.0) },
        );
        ctx.draw_text(rt, &it.name, RectF::new(list_r.left + 26.0, y + 1.0, list_r.right - 250.0, y + 18.0), 11.5, true, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, false);
        ctx.draw_text(rt, &it.target, RectF::new(list_r.left + 26.0, y + 18.0, list_r.right - 250.0, y + 32.0), 9.5, false, color_rgba(142, 142, 147, 1.0), ALIGN_LEFT, false);

        draw_badge(rt, ctx, RectF::new(list_r.right - 240.0, y + 7.0, list_r.right - 180.0, y + 25.0), it.source.short_label(), "#38BDF8");
        draw_badge(rt, ctx, RectF::new(list_r.right - 172.0, y + 7.0, list_r.right - 104.0, y + 25.0), risk_label(it.risk, lang), it.risk.color_hex());

        let btn_r = RectF::new(list_r.right - 96.0, y + 4.0, list_r.right - 12.0, y + 28.0);
        if it.risk == RiskLevel::Blocked {
            draw_badge(rt, ctx, btn_r, lang.tr("Terkunci", "Locked"), "#FF453A");
        } else {
            let ck = format!("startup:{}", it.id);
            let confirming = v.confirm_key == Some(ck.as_str());
            let lbl = if confirming {
                lang.tr("Yakin?", "Confirm?")
            } else if it.enabled {
                lang.tr("Nonaktifkan", "Disable")
            } else {
                lang.tr("Aktifkan", "Enable")
            };
            let bg = if confirming {
                (255, 159, 10, 0.28)
            } else if it.enabled {
                (44, 44, 46, 1.0)
            } else {
                (48, 209, 88, 0.20)
            };
            let fg = if confirming { "#FFD60A" } else if it.enabled { "#E5E5EA" } else { "#30D158" };
            draw_pill_btn(rt, ctx, btn_r, lbl, bg, fg, if confirming { Some("#FF9F0A") } else { None });
            hits.items.push((btn_r, OpsAction::ToggleStartup(it.id.clone())));
        }
    }
}

fn draw_services_tab(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pr: RectF,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
    hits: &mut OpsHitMap,
) {
    let lang = settings.language;
    let f_r = RectF::new(pr.left, 52.0, pr.right, 84.0);
    draw_filter_bar(
        rt,
        ctx,
        f_r,
        v.filter_text,
        lang.tr("Filter nama service atau status…", "Filter service name or status…"),
        true,
        hits,
    );

    let mut list_top = 94.0_f32;
    if !v.ops.svc_running {
        let banner = RectF::new(pr.left, list_top, pr.right, list_top + 32.0);
        fill_rounded_rect(rt, banner, 8.0, color_rgba(255, 159, 10, 0.14));
        stroke_rounded_rect(rt, banner.inflate(-0.5, -0.5), 8.0, 0.8, color_rgba(255, 159, 10, 0.45));
        ctx.draw_text(
            rt,
            lang.tr(
                "Daftar baca-saja. Pasang IslandNativeSvc (opt-in) untuk Start/Stop/ubah Startup Type.",
                "Read-only list. Install IslandNativeSvc (opt-in) to Start/Stop or change Startup Type.",
            ),
            RectF::new(banner.left + 12.0, banner.top, banner.right - 130.0, banner.bottom),
            10.0,
            false,
            color_hex("#FFD60A", 1.0),
            ALIGN_LEFT,
            false,
        );
        let ib = RectF::new(banner.right - 120.0, banner.top + 4.0, banner.right - 6.0, banner.bottom - 4.0);
        draw_pill_btn(rt, ctx, ib, lang.tr("Install Service", "Install Service"), (48, 209, 88, 0.22), "#30D158", Some("#30D158"));
        hits.items.push((ib, OpsAction::InstallService));
        list_top += 40.0;
    }

    let list_r = RectF::new(pr.left, list_top, pr.right, pr.bottom - 26.0);
    fill_rounded_rect(rt, list_r, 12.0, color_rgba(28, 28, 30, 1.0));
    let q = v.filter_text.trim().to_ascii_lowercase();
    let filtered: Vec<&ServiceItem> = v
        .service_items
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.name.to_ascii_lowercase().contains(&q)
                || s.display_name.to_ascii_lowercase().contains(&q)
        })
        .collect();
    let visible: Vec<&ServiceItem> = filtered.into_iter().skip(v.scroll_offset).take(10).collect();

    for (i, s) in visible.iter().enumerate() {
        let y = list_r.top + 8.0 + i as f32 * 39.0;
        if y + 34.0 > list_r.bottom {
            break;
        }
        let running = s.state == ServiceRunState::Running;
        fill_circle(rt, list_r.left + 14.0, y + 15.0, 3.5, if running { color_hex("#30D158", 1.0) } else { color_rgba(99, 99, 102, 1.0) });
        ctx.draw_text(rt, &s.display_name, RectF::new(list_r.left + 26.0, y + 1.0, list_r.right - 290.0, y + 18.0), 11.0, true, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, false);
        ctx.draw_text(rt, &s.name, RectF::new(list_r.left + 26.0, y + 18.0, list_r.right - 290.0, y + 32.0), 9.5, false, color_rgba(142, 142, 147, 1.0), ALIGN_LEFT, false);

        draw_badge(rt, ctx, RectF::new(list_r.right - 282.0, y + 7.0, list_r.right - 216.0, y + 25.0), risk_label(s.risk, lang), s.risk.color_hex());

        let ty_r = RectF::new(list_r.right - 208.0, y + 4.0, list_r.right - 122.0, y + 28.0);
        let run_r = RectF::new(list_r.right - 114.0, y + 4.0, list_r.right - 12.0, y + 28.0);
        let st_lbl = match lang {
            AppLanguage::Id => s.start_type.label_id(),
            AppLanguage::En => s.start_type.label_en(),
        };
        if s.risk == RiskLevel::Blocked {
            draw_badge(rt, ctx, ty_r, st_lbl, "#8E8E93");
            draw_badge(rt, ctx, run_r, lang.tr("Dilindungi", "Protected"), "#FF453A");
        } else {
            draw_pill_btn(rt, ctx, ty_r, st_lbl, (44, 44, 46, 1.0), "#E5E5EA", None);
            hits.items.push((ty_r, OpsAction::CycleServiceStart(s.name.clone())));
            let ck = format!("svc:{}", s.name);
            let confirming = v.confirm_key == Some(ck.as_str());
            let rlbl = if confirming {
                lang.tr("Yakin?", "Confirm?")
            } else if running {
                lang.tr("Stop", "Stop")
            } else {
                lang.tr("Start", "Start")
            };
            draw_pill_btn(
                rt,
                ctx,
                run_r,
                rlbl,
                if confirming {
                    (255, 159, 10, 0.28)
                } else if running {
                    (255, 69, 58, 0.18)
                } else {
                    (48, 209, 88, 0.18)
                },
                if confirming { "#FFD60A" } else if running { "#FF6961" } else { "#30D158" },
                if confirming { Some("#FF9F0A") } else { None },
            );
            hits.items.push((run_r, OpsAction::ToggleServiceRun(s.name.clone())));
        }
    }
}

fn draw_file_lock_tab(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pr: RectF,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
    hits: &mut OpsHitMap,
) {
    let lang = settings.language;
    let in_r = RectF::new(pr.left, 52.0, pr.right - 208.0, 84.0);
    draw_filter_bar(
        rt,
        ctx,
        in_r,
        &v.input.text,
        lang.tr(r"Masukkan path file (mis. C:\data\file.xlsx)…", r"Enter file path (e.g. C:\data\file.xlsx)…"),
        true,
        hits,
    );
    let br_r = RectF::new(in_r.right + 8.0, 52.0, in_r.right + 98.0, 84.0);
    let q_r = RectF::new(br_r.right + 8.0, 52.0, pr.right, 84.0);
    draw_pill_btn(rt, ctx, br_r, lang.tr("Pilih…", "Browse…"), (44, 44, 46, 1.0), "#E5E5EA", None);
    draw_pill_btn(rt, ctx, q_r, lang.tr("Cari Pengunci", "Find Locks"), (10, 132, 255, 0.24), "#BAE6FD", Some("#0A84FF"));
    hits.items.push((br_r, OpsAction::BrowseLockFile));
    hits.items.push((q_r, OpsAction::QueryFileLocks));

    let list_r = RectF::new(pr.left, 98.0, pr.right, pr.bottom - 26.0);
    fill_rounded_rect(rt, list_r, 12.0, color_rgba(28, 28, 30, 1.0));
    if !v.lock_error.is_empty() {
        ctx.draw_text(rt, v.lock_error, list_r, 11.5, false, color_hex("#FF9F0A", 1.0), ALIGN_CENTER, false);
        return;
    }
    if v.file_locks.is_empty() {
        ctx.draw_text(
            rt,
            lang.tr(
                "Tidak ada pengunci aktif ditemukan (Restart Manager non-admin).",
                "No active file locks found (non-admin Restart Manager).",
            ),
            list_r,
            11.5,
            false,
            color_rgba(142, 142, 147, 1.0),
            ALIGN_CENTER,
            false,
        );
        return;
    }
    for (i, lk) in v.file_locks.iter().take(11).enumerate() {
        let y = list_r.top + 8.0 + i as f32 * 38.0;
        let line = format!("{}  (PID {}) — {}", lk.process_name, lk.pid, lk.app_name);
        ctx.draw_text(rt, &line, RectF::new(list_r.left + 14.0, y, list_r.right - 114.0, y + 30.0), 11.5, true, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, true);
        let br = RectF::new(list_r.right - 104.0, y + 4.0, list_r.right - 12.0, y + 28.0);
        if lk.protected {
            draw_badge(rt, ctx, br, lang.tr("Dilindungi", "Protected"), "#FF453A");
        } else {
            let ck = format!("lock:{}", lk.process_name);
            let confirming = v.confirm_key == Some(ck.as_str());
            draw_pill_btn(
                rt,
                ctx,
                br,
                if confirming { lang.tr("Yakin? (Grup)", "All? (Group)") } else { lang.tr("Tutup Grup", "End Group") },
                if confirming { (255, 159, 10, 0.28) } else { (255, 69, 58, 0.18) },
                if confirming { "#FFD60A" } else { "#FF6961" },
                if confirming { Some("#FF9F0A") } else { None },
            );
            hits.items.push((br, OpsAction::KillLockPid(lk.process_name.clone())));
        }
    }
}

fn draw_ports_tab(
    rt: &ID2D1RenderTarget,
    ctx: &D2dContext,
    pr: RectF,
    settings: &AppSettings,
    v: &OpsViewState<'_>,
    hits: &mut OpsHitMap,
) {
    let lang = settings.language;
    let f_r = RectF::new(pr.left, 52.0, pr.right, 84.0);
    draw_filter_bar(
        rt,
        ctx,
        f_r,
        v.filter_text,
        lang.tr("Filter port (mis. 8080), TCP/UDP, LISTEN, atau nama proses…", "Filter port (e.g. 8080), TCP/UDP, LISTEN, or process…"),
        true,
        hits,
    );

    let list_r = RectF::new(pr.left, 94.0, pr.right, pr.bottom - 26.0);
    fill_rounded_rect(rt, list_r, 12.0, color_rgba(28, 28, 30, 1.0));
    let visible: Vec<&PortConnItem> = v.ports.iter().skip(v.scroll_offset).take(11).collect();
    if visible.is_empty() {
        ctx.draw_text(rt, lang.tr("Tidak ada port/koneksi cocok.", "No matching ports/connections."), list_r, 11.5, false, color_rgba(142, 142, 147, 1.0), ALIGN_CENTER, false);
        return;
    }

    for (i, p) in visible.iter().enumerate() {
        let y = list_r.top + 8.0 + i as f32 * 39.0;
        if y + 34.0 > list_r.bottom {
            break;
        }
        draw_badge(rt, ctx, RectF::new(list_r.left + 10.0, y + 7.0, list_r.left + 52.0, y + 25.0), p.protocol.label(), if p.protocol == island_core::ops_opt::PortProtocol::Tcp { "#38BDF8" } else { "#BF5AF2" });
        let addr_line = format!("{}:{}  →  {}:{}", p.local_ip, p.local_port, p.remote_ip, p.remote_port);
        ctx.draw_text(rt, &addr_line, RectF::new(list_r.left + 60.0, y + 2.0, list_r.right - 210.0, y + 18.0), 10.5, true, color_rgba(255, 255, 255, 1.0), ALIGN_LEFT, true);
        let sub_line = format!("{} (PID {}) · {}", p.process_name, p.pid, p.state);
        ctx.draw_text(rt, &sub_line, RectF::new(list_r.left + 60.0, y + 18.0, list_r.right - 210.0, y + 32.0), 9.5, false, color_rgba(142, 142, 147, 1.0), ALIGN_LEFT, true);

        let close_r = RectF::new(list_r.right - 196.0, y + 4.0, list_r.right - 104.0, y + 28.0);
        let kill_r = RectF::new(list_r.right - 96.0, y + 4.0, list_r.right - 12.0, y + 28.0);
        if p.protected {
            draw_badge(rt, ctx, kill_r, lang.tr("Dilindungi", "Protected"), "#FF453A");
        } else {
            if p.protocol == island_core::ops_opt::PortProtocol::Tcp
                && p.state == "ESTABLISHED"
                && p.remote_port > 0
            {
                draw_pill_btn(rt, ctx, close_r, lang.tr("Tutup TCP", "Close TCP"), (56, 189, 248, 0.16), "#BAE6FD", None);
                hits.items.push((
                    close_r,
                    OpsAction::CloseTcpPort {
                        local_ip: p.local_ip.clone(),
                        local_port: p.local_port,
                        remote_ip: p.remote_ip.clone(),
                        remote_port: p.remote_port,
                    },
                ));
            }
            let ck = format!("port:{}", p.process_name);
            let confirming = v.confirm_key == Some(ck.as_str());
            draw_pill_btn(
                rt,
                ctx,
                kill_r,
                if confirming { lang.tr("Yakin? (Grup)", "All? (Group)") } else { lang.tr("Tutup Grup", "End Group") },
                if confirming { (255, 159, 10, 0.28) } else { (255, 69, 58, 0.18) },
                if confirming { "#FFD60A" } else { "#FF6961" },
                if confirming { Some("#FF9F0A") } else { None },
            );
            hits.items.push((kill_r, OpsAction::KillPortProc(p.process_name.clone())));
        }
    }
}
