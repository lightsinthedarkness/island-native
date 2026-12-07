use crate::services::launcher::extract_exe_icon_png;
use crate::system::to_wide;
use island_core::desktop_notes::{
    classify_desktop_entry, sort_desktop_notes, DesktopNoteCategory, DesktopNoteItem,
};
use island_core::launcher_index::IndexedApp;
use island_core::settings::parse_hex_rgba;
use island_core::theme::{extract_vibrant_accent_hex, CustomTheme};
use std::collections::HashSet;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, GENERIC_WRITE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapFrameDecode, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapInterpolationModeHighQualityCubic,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetSystemMetrics, IsWindowVisible, SendMessageW,
    SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SW_SHOWNORMAL, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_COMMAND,
};

/// Query the active Windows desktop wallpaper file path.
pub fn get_active_wallpaper_path() -> Option<String> {
    unsafe {
        let mut buf = [0u16; 520];
        if SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
            if !s.is_empty() && Path::new(&s).is_file() {
                return Some(s);
            }
        }
        None
    }
}

/// Extract a vibrant `#RRGGBB` accent color from the active Windows wallpaper using a tiny 48×48 WIC downsample.
pub fn extract_wallpaper_accent_hex(path_override: Option<&str>) -> Option<String> {
    let path = match path_override {
        Some(p) if Path::new(p).is_file() => p.to_string(),
        _ => get_active_wallpaper_path()?,
    };
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wpath = to_wide(&path);
        let decoder = wic
            .CreateDecoderFromFilename(
                PCWSTR(wpath.as_ptr()),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, 48, 48, WICBitmapInterpolationModeFant)
            .ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut buf = vec![0u8; 48 * 48 * 4];
        conv.CopyPixels(std::ptr::null(), 48 * 4, &mut buf).ok()?;
        extract_vibrant_accent_hex(&buf)
    }
}

/// Tracks active wallpaper file path + mtime so Dynamic Accent only re-samples when the wallpaper actually changes.
pub struct WallpaperAccentWatcher {
    last_key: String,
}

impl Default for WallpaperAccentWatcher {
    fn default() -> Self {
        Self {
            last_key: String::new(),
        }
    }
}

impl WallpaperAccentWatcher {
    pub fn poll_changed_accent(&mut self, force: bool) -> Option<String> {
        let path = get_active_wallpaper_path()?;
        let mtime = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let key = format!("{}|{}", path, mtime);
        if !force && key == self.last_key {
            return None;
        }
        self.last_key = key;
        extract_wallpaper_accent_hex(Some(&path))
    }
}

/// Scan Windows Start Menu folders for installed applications (`.lnk` shortcuts) for Atelier Lens.
/// Lightweight & fast (~25ms, capped at 180 apps, icons extracted on-demand or lazily).
pub fn scan_start_menu_apps() -> Vec<IndexedApp> {
    let mut roots = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        collect_shortcuts(&root, 0, &mut seen, &mut out);
    }

    // Add core Windows built-in tools so they are always searchable with crisp names
    let builtins = [
        ("Windows Terminal", "wt.exe", "Terminal & PowerShell"),
        ("File Explorer", r"C:\Windows\explorer.exe", "Penjelajah Berkas"),
        ("Notepad", r"C:\Windows\notepad.exe", "Editor Teks Ringan"),
        ("Task Manager", r"C:\Windows\System32\Taskmgr.exe", "Monitor Proses & Sistem"),
        ("Pengaturan Windows", "ms-settings:", "System Settings"),
    ];
    for (name, path, sub) in builtins {
        if seen.insert(name.to_ascii_lowercase()) {
            let icon_png = if Path::new(path).is_file() {
                extract_exe_icon_png(path)
            } else {
                None
            };
            out.push(IndexedApp {
                name: name.to_string(),
                target_path: path.to_string(),
                subtitle: sub.to_string(),
                icon_png,
            });
        }
    }

    out.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    out
}

fn collect_shortcuts(
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<IndexedApp>,
) {
    if depth > 3 || out.len() >= 180 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        if out.len() >= 180 {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_shortcuts(&path, depth + 1, seen, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false);
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let low = stem.to_ascii_lowercase();
        if low.contains("uninstall")
            || low.contains("readme")
            || low.contains("help")
            || low.contains("manual")
            || low.contains("website")
            || low.contains("documentation")
        {
            continue;
        }
        if !seen.insert(low) {
            continue;
        }
        let folder_hint = dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|&s| !s.eq_ignore_ascii_case("Programs"))
            .unwrap_or("Aplikasi Windows");
        out.push(IndexedApp {
            name: stem.to_string(),
            target_path: path.to_string_lossy().into_owned(),
            subtitle: folder_hint.to_string(),
            icon_png: None,
        });
    }
}

/// Execute safe Windows power actions from Atelier Lens (`lock`, `sleep`, `restart`, `shutdown`).
/// Lock & sleep call native Win32 APIs directly in Rust (`LockWorkStation`, `SetSuspendState`).
pub fn execute_power_action(action: &str) {
    match action {
        "lock" => unsafe {
            let _ = windows::Win32::System::Shutdown::LockWorkStation();
        },
        "sleep" => unsafe {
            let _ = windows::Win32::System::Power::SetSuspendState(false, true, false);
        },
        "restart" => {
            let _ = Command::new("shutdown.exe").args(["/r", "/t", "2"]).spawn();
        }
        "shutdown" => {
            let _ = Command::new("shutdown.exe").args(["/s", "/t", "2"]).spawn();
        }
        _ => {}
    }
}

/// Run a shell command asynchronously in PowerShell (from Atelier Lens `> cmd`).
pub fn run_shell_command(cmd: &str) {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = Command::new("powershell.exe")
        .args(["-NoExit", "-Command", trimmed])
        .spawn();
}

/// Apply an image file as the active Windows desktop wallpaper.
pub fn set_windows_wallpaper(path: &str) -> bool {
    if path.trim().is_empty() || !Path::new(path).is_file() {
        return false;
    }
    unsafe {
        let wpath = to_wide(path);
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wpath.as_ptr() as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .is_ok()
    }
}

/// Generate (or reuse cached) Obsidian Editorial Atelier procedural wallpaper for `theme`
/// and apply it as the Windows desktop wallpaper.
pub fn generate_atelier_wallpaper_png(theme: &CustomTheme, out_path: &Path, w: u32, h: u32) -> bool {
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // Theme-specific curated palette (base, orb1, orb2, orb3)
    let (base, orb1, orb2, orb3) = match theme.id.as_str() {
        "nordic-frost" => (
            (0.075f32, 0.095f32, 0.135f32),
            (0.38, 0.62, 0.78),
            (0.32, 0.44, 0.66),
            (0.58, 0.44, 0.62),
        ),
        "sakura-dusk" => (
            (0.075f32, 0.045f32, 0.095f32),
            (0.88, 0.36, 0.64),
            (0.56, 0.34, 0.86),
            (0.92, 0.50, 0.28),
        ),
        "emerald-studio" => (
            (0.028f32, 0.075f32, 0.062f32),
            (0.08, 0.70, 0.48),
            (0.06, 0.56, 0.72),
            (0.18, 0.78, 0.54),
        ),
        _ => {
            // Obsidian Atelier (or custom JSON theme using its accent)
            let (ar, ag, ab, _) = parse_hex_rgba(&theme.accent_hex, 1.0);
            (
                (0.028f32, 0.036f32, 0.062f32),
                (ar.max(0.10), ag.max(0.42), ab.max(0.75)),
                (0.34, 0.32, 0.86),
                (0.08, 0.66, 0.62),
            )
        }
    };

    let wf = w as f32;
    let hf = h as f32;
    let mut bgra = vec![0u8; (w * h * 4) as usize];

    for y in 0..h {
        let ny = y as f32 / hf;
        let row_off = (y * w * 4) as usize;
        // Subtle vertical ambient gradient
        let v_grad = (1.0 - ny) * 0.035;

        for x in 0..w {
            let nx = x as f32 / wf;

            // 3 soft organic aurora mesh pools
            let dx1 = (nx - 0.18) * 1.35;
            let dy1 = ny - 0.24;
            let g1 = (-(dx1 * dx1 + dy1 * dy1) * 3.1).exp() * 0.38;

            let dx2 = (nx - 0.82) * 1.25;
            let dy2 = ny - 0.76;
            let g2 = (-(dx2 * dx2 + dy2 * dy2) * 2.8).exp() * 0.34;

            let dx3 = (nx - 0.56) * 1.4;
            let dy3 = ny - 0.18;
            let g3 = (-(dx3 * dx3 + dy3 * dy3) * 4.2).exp() * 0.22;

            // Editorial diagonal soft light ribbon
            let diag = (nx * 0.75 + ny * 0.55 - 0.62).abs();
            let ribbon = (-(diag * diag) * 36.0).exp() * 0.085;

            // Subtle concentric topographic contour rings around lower-right focal point
            let cdx = (nx - 0.78) * (wf / hf);
            let cdy = ny - 0.74;
            let dist = (cdx * cdx + cdy * cdy).sqrt();
            let ring_wave = (dist * 58.0).sin().abs();
            let contour = if ring_wave > 0.988 {
                (ring_wave - 0.988) / 0.012 * 0.038 * (1.0 - (dist * 0.75).min(1.0))
            } else {
                0.0
            };

            // Architectural Swiss micro-dot grid (every 36px)
            let dot = if x % 36 == 0 && y % 36 == 0 { 0.055 } else { 0.0 };

            // Subtle vignette
            let vx = (nx - 0.5) * 2.0;
            let vy = (ny - 0.5) * 2.0;
            let vig = (1.0 - (vx * vx + vy * vy) * 0.22).clamp(0.65, 1.0);

            // Deterministic micro-dither to eliminate 8-bit gradient banding
            let hash = ((x.wrapping_mul(374761393)) ^ (y.wrapping_mul(668265263))).wrapping_mul(1274126177);
            let dither = (((hash >> 24) as f32 / 255.0) - 0.5) * 0.008;

            let mut r = (base.0 + v_grad + orb1.0 * g1 + orb2.0 * g2 + orb3.0 * g3 + orb1.0 * ribbon) * vig + contour + dot + dither;
            let mut g = (base.1 + v_grad + orb1.1 * g1 + orb2.1 * g2 + orb3.1 * g3 + orb1.1 * ribbon) * vig + contour + dot + dither;
            let mut b = (base.2 + v_grad + orb1.2 * g1 + orb2.2 * g2 + orb3.2 * g3 + orb1.2 * ribbon) * vig + contour + dot + dither;

            r = r.clamp(0.0, 1.0);
            g = g.clamp(0.0, 1.0);
            b = b.clamp(0.0, 1.0);

            let idx = row_off + (x * 4) as usize;
            bgra[idx] = (b * 255.0) as u8;
            bgra[idx + 1] = (g * 255.0) as u8;
            bgra[idx + 2] = (r * 255.0) as u8;
            bgra[idx + 3] = 255;
        }
    }

    encode_bgra_to_png(&bgra, w, h, out_path)
}

/// Write a 32bpp BGRA pixel buffer to a lossless PNG file atomically via a sibling `.tmp` file.
pub fn encode_bgra_to_png(bgra: &[u8], w: u32, h: u32, out_path: &Path) -> bool {
    let Some(stride) = w.checked_mul(4) else {
        return false;
    };
    let Some(expected) = (stride as usize).checked_mul(h as usize) else {
        return false;
    };
    if w == 0 || h == 0 || bgra.len() < expected {
        return false;
    }
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp_path = out_path.with_extension("tmp.png");
    let committed = (|| unsafe {
        let Ok(wic) = CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return false;
        };
        let Ok(stream) = wic.CreateStream() else {
            return false;
        };
        let wpath = to_wide(&tmp_path.to_string_lossy());
        if stream
            .InitializeFromFilename(PCWSTR(wpath.as_ptr()), GENERIC_WRITE.0)
            .is_err()
        {
            return false;
        }
        let Ok(encoder) = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()) else {
            return false;
        };
        if encoder.Initialize(&stream, WICBitmapEncoderNoCache).is_err() {
            return false;
        }
        let mut frame = None;
        if encoder.CreateNewFrame(&mut frame, std::ptr::null_mut()).is_err() {
            return false;
        }
        let Some(frame) = frame else {
            return false;
        };
        if frame.Initialize(None).is_err() {
            return false;
        }
        if frame.SetSize(w, h).is_err() {
            return false;
        }
        let mut fmt = GUID_WICPixelFormat32bppBGRA;
        if frame.SetPixelFormat(&mut fmt).is_err() || fmt != GUID_WICPixelFormat32bppBGRA {
            return false;
        }
        if frame.WritePixels(h, stride, bgra).is_err() {
            return false;
        }
        if frame.Commit().is_err() {
            return false;
        }
        encoder.Commit().is_ok()
    })();
    if committed && std::fs::rename(&tmp_path, out_path).is_ok() {
        true
    } else {
        let _ = std::fs::remove_file(&tmp_path);
        false
    }
}

const RETRO_SLEEP_SANCTUARY_JPG: &[u8] = include_bytes!("../../assets/retro-sleep-sanctuary.jpg");

fn scale_frame_to_bgra(
    wic: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    w: u32,
    h: u32,
) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    let stride = w.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(h as usize)?;
    unsafe {
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(frame, w, h, WICBitmapInterpolationModeFant).ok()?;
        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut bgra = vec![0u8; byte_len];
        conv.CopyPixels(std::ptr::null(), stride, &mut bgra).ok()?;
        Some(bgra)
    }
}

fn decode_file_scaled_bgra(src_path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    if !src_path.is_file() || w == 0 || h == 0 {
        return None;
    }
    unsafe {
        let wic = CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .ok()?;
        let wsrc = to_wide(&src_path.to_string_lossy());
        let decoder = wic
            .CreateDecoderFromFilename(
                PCWSTR(wsrc.as_ptr()),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        scale_frame_to_bgra(&wic, &frame, w, h)
    }
}

/// Render the embedded photorealistic Analog Sleep Sanctuary (#4) wallpaper at `w×h`
/// using high-quality WIC Fant resampling plus smooth deterministic micro-dither to
/// eliminate dark-wall 8-bit gradient banding.
pub fn render_sleep_sanctuary_wallpaper_png(out_path: &Path, w: u32, h: u32) -> bool {
    if w == 0 || h == 0 {
        return false;
    }
    let mut bgra = unsafe {
        let Ok(wic) = CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        ) else {
            return false;
        };
        let Ok(stream) = wic.CreateStream() else {
            return false;
        };
        if stream.InitializeFromMemory(RETRO_SLEEP_SANCTUARY_JPG).is_err() {
            return false;
        }
        let Ok(decoder) = wic.CreateDecoderFromStream(
            &stream,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        ) else {
            return false;
        };
        let Ok(frame) = decoder.GetFrame(0) else {
            return false;
        };
        let Some(buf) = scale_frame_to_bgra(&wic, &frame, w, h) else {
            return false;
        };
        buf
    };

    // Subtle film-like ±1.5 LSB anti-banding micro-dither on dark studio wall gradients
    let wi = w as usize;
    let hi = h as usize;
    for y in 0..hi {
        for x in 0..wi {
            let hval = ((x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263))
                .wrapping_mul(1274126177);
            let dither = (((hval >> 24) & 0x3) as i16) - 1;
            let off = (y * wi + x) * 4;
            for c in 0..3 {
                bgra[off + c] = (bgra[off + c] as i16 + dither).clamp(0, 255) as u8;
            }
        }
    }

    encode_bgra_to_png(&bgra, w, h, out_path)
}

/// Compute a centered aspect-preserving cover-crop rectangle `(x, y, w, h)` inside `(src_w, src_h)`
/// so any photo (portrait, 4:3, 16:9, ultrawide) fills `(target_w, target_h)` cleanly with zero stretch.
pub fn compute_cover_crop_rect(
    src_w: u32,
    src_h: u32,
    target_w: u32,
    target_h: u32,
) -> (u32, u32, u32, u32) {
    if src_w == 0 || src_h == 0 || target_w == 0 || target_h == 0 {
        return (0, 0, src_w, src_h);
    }
    let src_ar = src_w as f64 / src_h as f64;
    let dst_ar = target_w as f64 / target_h as f64;
    if (src_ar - dst_ar).abs() <= 0.002 {
        return (0, 0, src_w, src_h);
    }
    if src_ar > dst_ar {
        let crop_w = ((src_h as f64 * dst_ar).round() as u32).clamp(1, src_w);
        let crop_x = (src_w - crop_w) / 2;
        (crop_x, 0, crop_w, src_h)
    } else {
        let crop_h = ((src_w as f64 / dst_ar).round() as u32).clamp(1, src_h);
        let crop_y = (src_h - crop_h) / 2;
        (0, crop_y, src_w, crop_h)
    }
}

/// Compute proportional target output dimensions matching screen aspect ratio while capping
/// inside 4K bounds (`3840×2160`) so portrait and super-ultrawide monitors never distort.
pub fn compute_screen_target_size(screen_w: i32, screen_h: i32) -> (u32, u32) {
    let sw = screen_w.max(640) as f64;
    let sh = screen_h.max(480) as f64;
    let down = (3840.0 / sw).min(2160.0 / sh).min(1.0);
    let w = (sw * down).round().max(640.0) as u32;
    let h = (sh * down).round().max(480.0) as u32;
    (w, h)
}

/// Convert any user-picked image into a crisp, aspect-preserved lossless PNG matched to the primary
/// screen resolution (up to 4K 3840×2160) so Desktop & Windows 11 Lock Screen never blur or stretch.
pub fn prepare_custom_wallpaper_png(src_path: &Path, out_path: &Path) -> Option<PathBuf> {
    if !src_path.is_file() {
        return None;
    }
    let (target_w, target_h) = unsafe {
        compute_screen_target_size(GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
    };
    let stride = target_w.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(target_h as usize)?;

    let bgra = unsafe {
        let wic = CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .ok()?;
        let wsrc = to_wide(&src_path.to_string_lossy());
        let decoder = wic
            .CreateDecoderFromFilename(
                PCWSTR(wsrc.as_ptr()),
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut src_w = 0u32;
        let mut src_h = 0u32;
        frame.GetSize(&mut src_w, &mut src_h).ok()?;
        // Guard against invalid/zero headers and decompression bombs (>16K per side)
        if src_w == 0 || src_h == 0 || src_w > 16_384 || src_h > 16_384 {
            return None;
        }
        let (cx, cy, cw, ch) = compute_cover_crop_rect(src_w, src_h, target_w, target_h);
        let clipper = wic.CreateBitmapClipper().ok()?;
        let clip_rect = WICRect {
            X: i32::try_from(cx).ok()?,
            Y: i32::try_from(cy).ok()?,
            Width: i32::try_from(cw).ok()?,
            Height: i32::try_from(ch).ok()?,
        };
        clipper.Initialize(&frame, &clip_rect).ok()?;

        // Fant for downsampling, HighQualityCubic for upscaling
        let interp = if cw >= target_w && ch >= target_h {
            WICBitmapInterpolationModeFant
        } else {
            WICBitmapInterpolationModeHighQualityCubic
        };
        let scaler = wic.CreateBitmapScaler().ok()?;
        scaler.Initialize(&clipper, target_w, target_h, interp).ok()?;

        let conv = wic.CreateFormatConverter().ok()?;
        conv.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let mut buf = vec![0u8; byte_len];
        conv.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
        buf
    };

    if encode_bgra_to_png(&bgra, target_w, target_h, out_path) {
        Some(out_path.to_path_buf())
    } else {
        None
    }
}

/// Upscale a source wallpaper image using high-quality Fant resampling into a screen-sized PNG.
pub fn upscale_pixel_art_wallpaper(src_path: &Path, out_path: &Path, w: u32, h: u32) -> bool {
    let Some(bgra) = decode_file_scaled_bgra(src_path, w, h) else {
        return false;
    };
    encode_bgra_to_png(&bgra, w, h, out_path)
}

/// Transform a high-resolution image into a hand-painted **Studio Ghibli gouache / watercolor**
/// style in Pure Rust: fast 5×5 Kuwahara brush smoothing + subtle warm-sepia ink contour lines
/// + lifted pastel-shadow / honey-gold highlight color grading + fine watercolor paper tooth.
pub fn stylize_ghibli_painterly_png(src_path: &Path, out_path: &Path, w: u32, h: u32) -> bool {
    let Some(src_bgra) = decode_file_scaled_bgra(src_path, w, h) else {
        return false;
    };

    let wi = w as usize;
    let hi = h as usize;
    let mut lum = vec![0.0f32; wi * hi];
    for i in 0..(wi * hi) {
        let b = src_bgra[i * 4] as f32;
        let g = src_bgra[i * 4 + 1] as f32;
        let r = src_bgra[i * 4 + 2] as f32;
        lum[i] = 0.299 * r + 0.587 * g + 0.114 * b;
    }

    // Fast 5×5 Kuwahara painterly brush + Sobel warm-sepia ink outlines + Ghibli gouache grade
    // Parallelized into row-bands across up to 4 threads (zero external deps, inspired by `cpui-render::parallel`).
    let mut out = vec![0u8; wi * hi * 4];
    let threads = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .clamp(1, 4);
    let rows_per_band = hi.div_ceil(threads).max(1);
    let src_ref = &src_bgra;
    let lum_ref = &lum;

    std::thread::scope(|scope| {
        for (band_idx, band_out) in out.chunks_mut(rows_per_band * wi * 4).enumerate() {
            let y_start = band_idx * rows_per_band;
            let band_h = band_out.len() / (wi * 4);
            scope.spawn(move || {
                for local_y in 0..band_h {
                    let y = y_start + local_y;
                    let y0 = y.saturating_sub(2);
                    let y1 = y.saturating_sub(1);
                    let y3 = (y + 1).min(hi - 1);
                    let y4 = (y + 2).min(hi - 1);

                    for x in 0..wi {
                        let x0 = x.saturating_sub(2);
                        let x1 = x.saturating_sub(1);
                        let x3 = (x + 1).min(wi - 1);
                        let x4 = (x + 2).min(wi - 1);

                        let quads = [
                            ([x0, x1, x], [y0, y1, y]),
                            ([x, x3, x4], [y0, y1, y]),
                            ([x0, x1, x], [y, y3, y4]),
                            ([x, x3, x4], [y, y3, y4]),
                        ];

                        let mut best_var = f32::MAX;
                        let mut best_rgb = (0.0f32, 0.0f32, 0.0f32);

                        for &(xs, ys) in &quads {
                            let mut sr = 0.0f32;
                            let mut sg = 0.0f32;
                            let mut sb = 0.0f32;
                            let mut sl = 0.0f32;
                            let mut sl2 = 0.0f32;
                            for &qy in &ys {
                                let row = qy * wi;
                                for &qx in &xs {
                                    let p = row + qx;
                                    let off = p * 4;
                                    sb += src_ref[off] as f32;
                                    sg += src_ref[off + 1] as f32;
                                    sr += src_ref[off + 2] as f32;
                                    let l = lum_ref[p];
                                    sl += l;
                                    sl2 += l * l;
                                }
                            }
                            let inv = 1.0 / 9.0;
                            let mean_l = sl * inv;
                            let var = (sl2 * inv - mean_l * mean_l).max(0.0);
                            if var < best_var {
                                best_var = var;
                                best_rgb = (sr * inv, sg * inv, sb * inv);
                            }
                        }

                        // Blend 82% painterly gouache + 18% original crisp micro-detail
                        let cur_off = (y * wi + x) * 4;
                        let mut r = (best_rgb.0 * 0.82 + src_ref[cur_off + 2] as f32 * 0.18) / 255.0;
                        let mut g = (best_rgb.1 * 0.82 + src_ref[cur_off + 1] as f32 * 0.18) / 255.0;
                        let mut b = (best_rgb.2 * 0.82 + src_ref[cur_off] as f32 * 0.18) / 255.0;

                        // Ghibli watercolor color-grading: boost gentle saturation, warm sunlit highlights, soft lifted shadows
                        let avg = (r + g + b) / 3.0;
                        let sat = 1.24;
                        r = avg + (r - avg) * sat;
                        g = avg + (g - avg) * sat;
                        b = avg + (b - avg) * sat;

                        // Warm honey-cream lift in highlights & gentle soft film fade in deep blacks
                        r = (r * 0.94 + 0.048 + r * r * 0.05).clamp(0.0, 1.0);
                        g = (g * 0.94 + 0.042 + g * g * 0.03).clamp(0.0, 1.0);
                        b = (b * 0.91 + 0.036).clamp(0.0, 1.0);

                        // Soft Sobel edge detection -> delicate hand-drawn warm sepia ink lines (#3A2518)
                        let tl = lum_ref[y1 * wi + x1];
                        let tc = lum_ref[y1 * wi + x];
                        let tr = lum_ref[y1 * wi + x3];
                        let ml = lum_ref[y * wi + x1];
                        let mr = lum_ref[y * wi + x3];
                        let bl = lum_ref[y3 * wi + x1];
                        let bc = lum_ref[y3 * wi + x];
                        let br = lum_ref[y3 * wi + x3];
                        let gx = -tl + tr - 2.0 * ml + 2.0 * mr - bl + br;
                        let gy = -tl - 2.0 * tc - tr + bl + 2.0 * bc + br;
                        let mag = (gx * gx + gy * gy).sqrt() / 255.0;
                        let edge = ((mag - 0.19) * 1.45).clamp(0.0, 0.62);
                        if edge > 0.01 {
                            r = r * (1.0 - edge) + 0.22 * edge;
                            g = g * (1.0 - edge) + 0.14 * edge;
                            b = b * (1.0 - edge) + 0.09 * edge;
                        }

                        // Subtle cold-pressed watercolor paper grain
                        let hval = ((x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263))
                            .wrapping_mul(1274126177);
                        let grain = (((hval >> 24) as f32 / 255.0) - 0.5) * 0.016;

                        let local_off = (local_y * wi + x) * 4;
                        band_out[local_off] = ((b + grain).clamp(0.0, 1.0) * 255.0) as u8;
                        band_out[local_off + 1] = ((g + grain).clamp(0.0, 1.0) * 255.0) as u8;
                        band_out[local_off + 2] = ((r + grain).clamp(0.0, 1.0) * 255.0) as u8;
                        band_out[local_off + 3] = 255;
                    }
                }
            });
        }
    });

    encode_bgra_to_png(&out, w, h, out_path)
}

/// Generate (if not already cached) and apply the Atelier wallpaper for `theme`.
pub fn apply_atelier_wallpaper(theme: &CustomTheme, cache_dir: &Path) -> Option<PathBuf> {
    let (sw, sh) = unsafe {
        let w = GetSystemMetrics(SM_CXSCREEN).clamp(1280, 1920) as u32;
        let h = GetSystemMetrics(SM_CYSCREEN).clamp(720, 1080) as u32;
        (w, h)
    };
    let safe_id: String = theme
        .id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let out_path = if theme.id == "retro-vintage" {
        // `lofi4` suffix invalidates previous wallpaper caches for the sunlit lo-fi desk with bright screens.
        cache_dir.join(format!("atelier-wp-{}-lofi4-{}x{}.png", safe_id, sw, sh))
    } else {
        cache_dir.join(format!("atelier-wp-{}-{}x{}.png", safe_id, sw, sh))
    };
    if !out_path.is_file() {
        let pixel_src = cache_dir.join("pixel-lab-source.jpg");
        let ok = if theme.id == "retro-vintage" {
            render_sleep_sanctuary_wallpaper_png(&out_path, sw, sh)
        } else if theme.id == "pixel-lab" && pixel_src.is_file() {
            upscale_pixel_art_wallpaper(&pixel_src, &out_path, sw, sh)
        } else {
            generate_atelier_wallpaper_png(theme, &out_path, sw, sh)
        };
        if !ok {
            return None;
        }
    }
    if set_windows_wallpaper(&out_path.to_string_lossy()) {
        Some(out_path)
    } else {
        None
    }
}

/// Locate the Windows Explorer desktop icon view (`SHELLDLL_DefView` + `SysListView32`).
fn find_desktop_def_view() -> Option<(HWND, HWND)> {
    unsafe {
        let def_cls = to_wide("SHELLDLL_DefView");
        let list_cls = to_wide("SysListView32");
        let progman_cls = to_wide("Progman");

        if let Ok(progman) = FindWindowW(PCWSTR(progman_cls.as_ptr()), None) {
            if let Ok(dv) = FindWindowExW(progman, None, PCWSTR(def_cls.as_ptr()), None) {
                if !dv.0.is_null() {
                    if let Ok(lv) = FindWindowExW(dv, None, PCWSTR(list_cls.as_ptr()), None) {
                        if !lv.0.is_null() {
                            return Some((dv, lv));
                        }
                    }
                }
            }
        }

        // Otherwise search top-level WorkerW windows
        struct SearchCtx {
            found: Option<(HWND, HWND)>,
        }
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut SearchCtx);
            let def_cls = to_wide("SHELLDLL_DefView");
            let list_cls = to_wide("SysListView32");
            if let Ok(dv) = FindWindowExW(hwnd, None, PCWSTR(def_cls.as_ptr()), None) {
                if !dv.0.is_null() {
                    if let Ok(lv) = FindWindowExW(dv, None, PCWSTR(list_cls.as_ptr()), None) {
                        if !lv.0.is_null() {
                            ctx.found = Some((dv, lv));
                            return BOOL(0);
                        }
                    }
                }
            }
            BOOL(1)
        }
        let mut ctx = SearchCtx { found: None };
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut SearchCtx as isize));
        ctx.found
    }
}

/// Returns `Some(true)` if Windows desktop icons are currently visible, `Some(false)` if hidden.
pub fn are_desktop_icons_visible() -> Option<bool> {
    let (_, lv) = find_desktop_def_view()?;
    Some(unsafe { IsWindowVisible(lv).as_bool() })
}

/// Safely hide or show Windows desktop icons without moving or deleting any files.
pub fn set_desktop_icons_hidden(hidden: bool) -> bool {
    let Some((dv, lv)) = find_desktop_def_view() else {
        return false;
    };
    unsafe {
        let currently_visible = IsWindowVisible(lv).as_bool();
        if hidden == currently_visible {
            let _ = SendMessageW(dv, WM_COMMAND, WPARAM(0x7402), LPARAM(0));
        }
    }
    true
}

/// Scan the user's Desktop + Public Desktop folders read-only into categorized Atelier Desk Notes.
pub fn scan_desktop_items() -> Vec<DesktopNoteItem> {
    let mut dirs = Vec::new();
    if let Ok(profile) = std::env::var("USERPROFILE") {
        dirs.push(PathBuf::from(profile).join("Desktop"));
    }
    if let Ok(public) = std::env::var("PUBLIC") {
        dirs.push(PathBuf::from(public).join("Desktop"));
    }

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let is_dir = path.is_dir();
            if let Some(item) = classify_desktop_entry(&path, is_dir) {
                let key = item.name.to_ascii_lowercase();
                if seen.insert(key) {
                    out.push(item);
                }
            }
        }
    }
    sort_desktop_notes(&mut out);
    // Extract real Windows shell icons for Desktop apps (capped at 36 for fast scan & tiny RAM)
    let mut icon_count = 0usize;
    for item in &mut out {
        if item.category == DesktopNoteCategory::Apps && icon_count < 36 {
            item.icon_png = extract_exe_icon_png(&item.full_path);
            icon_count += 1;
        }
    }
    out
}

/// Reveal a desktop file/shortcut in Windows Explorer (`/select`).
pub fn reveal_in_explorer(path: &str) {
    if path.trim().is_empty() {
        return;
    }
    let _ = Command::new("explorer.exe")
        .arg(format!("/select,{}", path))
        .spawn();
}

/// Native Windows file picker for custom wallpaper images (`*.png;*.jpg;*.jpeg;*.webp;*.bmp`).
pub fn pick_wallpaper_image_dialog(owner: HWND) -> Option<String> {
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut file_buf = [0u16; 520];
    let filter: Vec<u16> = "Gambar Wallpaper (*.png;*.jpg;*.jpeg;*.webp;*.bmp)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp\0Semua File (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title = to_wide("Pilih Gambar Wallpaper (Desktop & Lock Screen HD)");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let s = String::from_utf16_lossy(&file_buf[..end]).trim().to_string();
            if !s.is_empty() && Path::new(&s).is_file() {
                return Some(s);
            }
        }
    }
    None
}

/// Toggle Always-On-Top (`HWND_TOPMOST`) on the active foreground window (PowerToys Always On Top style).
/// Returns `Some((window_title, is_now_topmost))` on success.
pub fn toggle_foreground_always_on_top() -> Option<(String, bool)> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, SetWindowPos, GWL_EXSTYLE,
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_TOPMOST,
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let is_topmost = (ex & WS_EX_TOPMOST.0) != 0;
        let next_top = !is_topmost;
        let insert_after = if next_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let ok = SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .is_ok();
        if !ok {
            return None;
        }
        let mut buf = [0u16; 128];
        let len = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..len.min(buf.len())])
            .trim()
            .to_string();
        Some((
            if title.is_empty() { "Jendela Aktif".into() } else { title },
            next_top,
        ))
    }
}

/// Toggle Windows Keep-Awake / Caffeine mode (prevents display & system sleep without altering power plans).
pub fn set_keep_awake(enabled: bool) {
    use windows::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    };
    unsafe {
        let flags = if enabled {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        let _ = SetThreadExecutionState(flags);
    }
}

/// Sample the exact `#RRGGBB` screen pixel color under the mouse cursor (PowerToys Color Picker style).
pub fn pick_color_under_cursor_hex() -> Option<String> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt).ok()?;
        let hdc = GetDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let cr = GetPixel(hdc, pt.x, pt.y);
        let _ = ReleaseDC(None, hdc);
        if cr.0 == 0xFFFF_FFFF {
            return None;
        }
        let r = (cr.0 & 0xFF) as u8;
        let g = ((cr.0 >> 8) & 0xFF) as u8;
        let b = ((cr.0 >> 16) & 0xFF) as u8;
        Some(format!("#{:02X}{:02X}{:02X}", r, g, b))
    }
}

/// Sync a high-resolution image directly to the Windows 11 Lock Screen & Sleep wake screen
/// via native WinRT `Windows.System.UserProfile.LockScreen::SetImageFileAsync` in Rust
/// (zero PowerShell subprocesses, no admin required).
pub fn set_windows_lockscreen_wallpaper(path: &str) -> bool {
    let trimmed = path.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_file() {
        return false;
    }
    let abs = std::fs::canonicalize(trimmed).unwrap_or_else(|_| PathBuf::from(trimmed));
    let raw = abs.to_string_lossy();
    // Strip Win32 verbatim `\\?\` prefix because WinRT StorageFile expects standard paths.
    let clean_path = raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string();

    // WinRT async `.get()` must run on an MTA thread (or background thread if caller is UI STA).
    std::thread::spawn(move || unsafe {
        use windows::core::HSTRING;
        use windows::Storage::StorageFile;
        use windows::System::UserProfile::LockScreen;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let did_init = hr.is_ok();
        let ok = (|| -> Option<()> {
            let hpath = HSTRING::from(clean_path);
            let file = StorageFile::GetFileFromPathAsync(&hpath).ok()?.get().ok()?;
            LockScreen::SetImageFileAsync(&file).ok()?.get().ok()?;
            Some(())
        })()
        .is_some();
        if did_init {
            CoUninitialize();
        }
        ok
    })
    .join()
    .unwrap_or(false)
}

/// Open/launch a desktop shortcut, app, file, or folder using Windows Shell.
pub fn open_desktop_item(path: &str) -> bool {
    if path.trim().is_empty() {
        return false;
    }
    unsafe {
        let verb = to_wide("open");
        let target = to_wide(path);
        let h = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(target.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        (h.0 as isize) > 32
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_cover_crop_rect, compute_screen_target_size};

    #[test]
    fn cover_crop_preserves_aspect_without_stretching() {
        assert_eq!(compute_cover_crop_rect(1920, 1080, 1920, 1080), (0, 0, 1920, 1080));
        // Ultrawide 21:9 -> center-crop horizontally to 16:9
        let (x, y, w, h) = compute_cover_crop_rect(2560, 1080, 1920, 1080);
        assert_eq!((y, w, h), (0, 1920, 1080));
        assert_eq!(x, 320);
        // Portrait 1080x1920 -> center-crop vertically to 16:9
        let (x2, y2, w2, h2) = compute_cover_crop_rect(1080, 1920, 1920, 1080);
        assert_eq!((x2, w2), (0, 1080));
        assert!((h2 as i32 - 608).abs() <= 1);
        assert!(y2 > 600);
        // Proportional target sizing keeps portrait & super-ultrawide aspect ratios intact
        assert_eq!(compute_screen_target_size(1080, 1920), (1080, 1920));
        assert_eq!(compute_screen_target_size(5120, 1440), (3840, 1080));
    }
}
