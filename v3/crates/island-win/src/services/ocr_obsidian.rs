use crate::system::{get_local_date_ymd, get_local_time_hhmm};
use island_core::format_obsidian_quick_note_line;
use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

/// Capture a screen rectangle in physical pixels into top-down 32bpp BGRA bytes.
pub fn capture_screen_region_bgra(
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
) -> Option<(u32, u32, Vec<u8>)> {
    if w_px < 4 || h_px < 4 || w_px > 7680 || h_px > 4320 {
        return None;
    }
    let w = w_px as u32;
    let h = h_px as u32;
    unsafe {
        let hdc_screen = GetDC(None);
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_invalid() {
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, w_px, h_px);
        if hbm.is_invalid() {
            let _ = DeleteDC(hdc_mem);
            let _ = ReleaseDC(None, hdc_screen);
            return None;
        }
        let old = SelectObject(hdc_mem, hbm);
        let blt_ok = BitBlt(hdc_mem, 0, 0, w_px, h_px, hdc_screen, x_px, y_px, SRCCOPY).is_ok();
        // Win32 requires HBITMAP to be deselected from hdc_mem BEFORE calling GetDIBits
        let _ = SelectObject(hdc_mem, old);

        let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
        let mut ok = false;
        if blt_ok {
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w_px,
                    biHeight: -h_px, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = GetDIBits(
                hdc_mem,
                hbm,
                0,
                h,
                Some(pixels.as_mut_ptr() as *mut c_void),
                &mut bi,
                DIB_RGB_COLORS,
            );
            ok = lines > 0;
        }

        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        let _ = ReleaseDC(None, hdc_screen);

        if !ok {
            return None;
        }
        // Ensure alpha channel is 255 (GDI BitBlt leaves alpha 0 on desktop surfaces)
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Some((w, h, pixels))
    }
}

/// Run offline Windows 11 WinRT `Windows.Media.Ocr.OcrEngine` on top-down 32bpp BGRA pixels.
/// Must be called on a thread with COM/WinRT initialized (`COINIT_MULTITHREADED`).
pub fn recognize_bgra_with_winrt_ocr(w: u32, h: u32, bgra: &[u8]) -> Result<String, String> {
    let expected = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    let max_dim = OcrEngine::MaxImageDimension().unwrap_or(4096);
    if w < 4 || h < 4 || bgra.len() < expected {
        return Err("Area gambar terlalu kecil untuk OCR".into());
    }
    if w > max_dim || h > max_dim {
        return Err(format!("Area OCR melebihi batas {}px", max_dim));
    }

    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .or_else(|_| {
            let lang = Language::CreateLanguage(&HSTRING::from("en-US"))?;
            OcrEngine::TryCreateFromLanguage(&lang)
        })
        .map_err(|e| format!("Windows OCR tidak tersedia: {}", e))?;

    let writer = DataWriter::new().map_err(|e| format!("DataWriter gagal: {}", e))?;
    writer
        .WriteBytes(&bgra[..expected])
        .map_err(|e| format!("WriteBytes gagal: {}", e))?;
    let ibuf = writer
        .DetachBuffer()
        .map_err(|e| format!("DetachBuffer gagal: {}", e))?;

    let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &ibuf,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )
    .map_err(|e| format!("SoftwareBitmap gagal: {}", e))?;

    let op = engine
        .RecognizeAsync(&bmp)
        .map_err(|e| format!("RecognizeAsync gagal: {}", e))?;
    let res = op.get().map_err(|e| format!("OCR gagal: {}", e))?;

    let mut lines_out = Vec::new();
    if let Ok(lines) = res.Lines() {
        let count = lines.Size().unwrap_or(0);
        for i in 0..count {
            if let Ok(line) = lines.GetAt(i) {
                if let Ok(txt) = line.Text() {
                    let s = txt.to_string();
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        lines_out.push(trimmed.to_string());
                    }
                }
            }
        }
    }
    if !lines_out.is_empty() {
        return Ok(lines_out.join("\n"));
    }
    let fallback = res
        .Text()
        .map(|t| t.to_string())
        .unwrap_or_default();
    Ok(fallback.trim().to_string())
}

fn is_reparse_or_symlink(p: &Path) -> bool {
    std::fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink() || (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
        .unwrap_or(false)
}

/// Detect the primary Obsidian Vault in `%USERPROFILE%\Documents` (prefers `Obsidian Vault`),
/// or falls back to `<data_dir>/notes` if no Obsidian vault exists.
pub fn resolve_obsidian_vault_dir(data_dir: &Path) -> (String, PathBuf) {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let docs = PathBuf::from(profile).join("Documents");
        let preferred = docs.join("Obsidian Vault");
        if preferred.is_dir() && !is_reparse_or_symlink(&preferred) && preferred.join(".obsidian").is_dir() {
            return ("Obsidian Vault".into(), preferred);
        }
        if let Ok(entries) = std::fs::read_dir(&docs) {
            let mut candidates: Vec<(String, PathBuf)> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if !p.is_dir() || is_reparse_or_symlink(&p) || !p.join(".obsidian").is_dir() {
                        return None;
                    }
                    let name = p.file_name()?.to_str()?.to_string();
                    Some((name, p))
                })
                .collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0));
            if let Some(first) = candidates.into_iter().next() {
                return first;
            }
        }
    }
    ("IslandNative Notes".into(), data_dir.join("notes"))
}

/// Append a timestamped bullet note directly to `<Vault>/Inbox/Quick-Notes-YYYY-MM-DD.md`
/// with zero Electron launch and zero background RAM.
pub fn append_obsidian_quick_note(
    data_dir: &Path,
    note_text: &str,
) -> Result<(String, PathBuf), String> {
    let (vault_name, vault_dir) = resolve_obsidian_vault_dir(data_dir);
    append_quick_note_into_vault(&vault_dir, &vault_name, note_text)
}

fn append_quick_note_into_vault(
    vault_dir: &Path,
    vault_name: &str,
    note_text: &str,
) -> Result<(String, PathBuf), String> {
    let hhmm = get_local_time_hhmm();
    let Some(bullet) = format_obsidian_quick_note_line(&hhmm, note_text) else {
        return Err("Catatan kosong".into());
    };
    if is_reparse_or_symlink(vault_dir) {
        return Err("Folder vault adalah symlink/junction".into());
    }
    let inbox_dir = vault_dir.join("Inbox");
    if is_reparse_or_symlink(&inbox_dir) {
        return Err("Folder Inbox adalah symlink/junction".into());
    }
    std::fs::create_dir_all(&inbox_dir).map_err(|e| format!("Gagal membuat folder Inbox: {}", e))?;

    let (y, m, d) = get_local_date_ymd();
    let date_str = format!("{:04}-{:02}-{:02}", y, m, d);
    let file_path = inbox_dir.join(format!("Quick-Notes-{}.md", date_str));
    if is_reparse_or_symlink(&file_path) {
        return Err("Target Quick-Notes adalah symlink".into());
    }
    let need_header = !file_path.exists()
        || std::fs::metadata(&file_path).map(|m| m.len() == 0).unwrap_or(true);

    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file_path)
        .map_err(|e| format!("Gagal menulis catatan: {}", e))?;
    if need_header {
        let header = format!("# Quick Notes — {}\n\n", date_str);
        f.write_all(header.as_bytes())
            .map_err(|e| format!("Gagal menulis header: {}", e))?;
    }
    f.write_all(bullet.as_bytes())
        .map_err(|e| format!("Gagal menyimpan catatan: {}", e))?;
    let _ = f.flush();

    Ok((vault_name.to_string(), file_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obsidian_quick_note_appends_clean_markdown_into_temp_dir() {
        let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-obsidian-note");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let line = format_obsidian_quick_note_line("09:30", "  Cek disk C:\r\nBersihkan cache  ")
            .unwrap();
        assert_eq!(line, "- **09:30** Cek disk C:\n  Bersihkan cache\n");

        // Exercise real header creation + append path on isolated vault
        let (vname, path1) =
            append_quick_note_into_vault(&base, "Test Vault", "Catatan pertama").unwrap();
        assert_eq!(vname, "Test Vault");
        let (_, path2) =
            append_quick_note_into_vault(&base, "Test Vault", "Catatan kedua\r\nBaris 2").unwrap();
        assert_eq!(path1, path2);
        let content = std::fs::read_to_string(&path1).unwrap();
        assert!(content.starts_with("# Quick Notes — "));
        assert!(content.contains("Catatan pertama\n"));
        assert!(content.contains("Catatan kedua\n  Baris 2\n"));
        assert!(append_quick_note_into_vault(&base, "Test Vault", "   ").is_err());

        let _ = std::fs::remove_dir_all(&base);
    }
}
