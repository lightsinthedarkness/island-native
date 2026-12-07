use crate::notch_draw::LocalQrView;
use crate::services::http::url_encode;
use crate::system::{get_local_time_hhmm, now_unix_ms, to_wide};
use island_core::fft::build_qr_matrix;
use island_core::{ClipboardEntry, ShelfFileItem};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ClipboardDisk {
    #[serde(alias = "Text", alias = "text")]
    text: String,
    #[serde(alias = "IsPinned", alias = "is_pinned", default)]
    is_pinned: bool,
    #[serde(alias = "IsImage", alias = "is_image", default)]
    is_image: bool,
    #[serde(alias = "ImagePath", alias = "image_path", default)]
    image_path: Option<String>,
    #[serde(alias = "ImageW", alias = "image_w", default)]
    image_w: u32,
    #[serde(alias = "ImageH", alias = "image_h", default)]
    image_h: u32,
}

pub struct ShelfClipboardStore {
    pub files: Vec<ShelfFileItem>,
    pub clipboard: Vec<ClipboardEntry>,
    last_clip_text: String,
    last_image_hash: u64,
    persist_path: PathBuf,
    clip_images_dir: PathBuf,
}

impl ShelfClipboardStore {
    pub const MAX_FILES: usize = 12;
    pub const MAX_CLIPBOARD: usize = 20;

    pub fn load(data_dir: &Path) -> Self {
        let v3_path = data_dir.join("v3-clipboard.json");
        let v2_path = data_dir.join("v2-clipboard.json");
        let clip_images_dir = data_dir.join("clip-images");
        let mut clipboard = Vec::new();
        let src = if v3_path.exists() {
            Some(&v3_path)
        } else if v2_path.exists() {
            Some(&v2_path)
        } else {
            None
        };
        if let Some(p) = src {
            if let Ok(raw) = std::fs::read_to_string(p) {
                if let Ok(items) = serde_json::from_str::<Vec<ClipboardDisk>>(&raw) {
                    for it in items
                        .into_iter()
                        .filter(|c| c.is_pinned && !c.text.trim().is_empty())
                        .take(Self::MAX_CLIPBOARD)
                    {
                        if it.is_image {
                            let valid_local = it
                                .image_path
                                .as_deref()
                                .and_then(|ip| {
                                    let p = Path::new(ip);
                                    let fname = p.file_name()?.to_str()?;
                                    let confined = clip_images_dir.join(fname);
                                    if !fname.starts_with("clip-") || !fname.ends_with(".png") {
                                        return None;
                                    }
                                    let meta = std::fs::symlink_metadata(&confined).ok()?;
                                    if meta.file_type().is_symlink()
                                        || (meta.file_attributes() & 0x0400) != 0
                                        || !meta.is_file()
                                    {
                                        return None;
                                    }
                                    Some(confined.to_string_lossy().into_owned())
                                });
                            let Some(safe_path) = valid_local else {
                                continue;
                            };
                            clipboard.push(ClipboardEntry {
                                text: it.text,
                                copied_at: String::new(),
                                is_pinned: true,
                                is_image: true,
                                image_path: Some(safe_path),
                                image_w: it.image_w,
                                image_h: it.image_h,
                            });
                            continue;
                        }
                        clipboard.push(ClipboardEntry {
                            text: it.text,
                            copied_at: String::new(),
                            is_pinned: true,
                            is_image: false,
                            image_path: None,
                            image_w: 0,
                            image_h: 0,
                        });
                    }
                }
            }
        }
        let store = Self {
            files: Vec::new(),
            clipboard,
            last_clip_text: String::new(),
            last_image_hash: 0,
            persist_path: v3_path,
            clip_images_dir,
        };
        store.prune_orphan_images();
        store
    }

    pub fn add_files(&mut self, paths: &[String]) -> bool {
        let mut changed = false;
        for raw in paths {
            let p = raw.trim();
            if p.is_empty() || self.files.iter().any(|f| f.full_path.eq_ignore_ascii_case(p)) {
                continue;
            }
            let path = Path::new(p);
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(p)
                .to_string();
            let mut ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_uppercase();
            if ext.is_empty() {
                ext = "FILE".into();
            }
            let size_text = if let Ok(meta) = std::fs::metadata(path) {
                if meta.is_dir() {
                    ext = "DIR".into();
                    "Folder".into()
                } else {
                    format_file_size(meta.len())
                }
            } else {
                "—".into()
            };
            self.files.insert(
                0,
                ShelfFileItem {
                    full_path: p.to_string(),
                    file_name,
                    extension: ext,
                    size_text,
                },
            );
            if self.files.len() > Self::MAX_FILES {
                self.files.truncate(Self::MAX_FILES);
            }
            changed = true;
        }
        changed
    }

    pub fn record_clipboard_text(&mut self, raw: &str) -> bool {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed == self.last_clip_text {
            return false;
        }
        self.last_clip_text = trimmed.to_string();
        self.last_image_hash = 0;
        let was_pinned = self
            .clipboard
            .iter()
            .find(|c| c.text == trimmed)
            .map(|c| c.is_pinned)
            .unwrap_or(false);
        self.clipboard.retain(|c| c.text != trimmed);
        let insert_idx = if was_pinned {
            0
        } else {
            self.clipboard.iter().filter(|c| c.is_pinned).count()
        };
        self.clipboard.insert(
            insert_idx,
            ClipboardEntry {
                text: trimmed.to_string(),
                copied_at: get_local_time_hhmm(),
                is_pinned: was_pinned,
                ..Default::default()
            },
        );
        while self.clipboard.len() > Self::MAX_CLIPBOARD {
            if let Some(pos) = self.clipboard.iter().rposition(|c| !c.is_pinned) {
                self.clipboard.remove(pos);
            } else {
                self.clipboard.pop();
            }
        }
        if was_pinned {
            self.save_pinned();
        }
        self.prune_orphan_images();
        true
    }

    pub fn record_clipboard_image(&mut self, w: u32, h: u32, png_bytes: &[u8]) -> bool {
        if w == 0 || h == 0 || png_bytes.is_empty() {
            return false;
        }
        let hash = fnv1a_64(png_bytes);
        if hash == self.last_image_hash {
            return false;
        }
        self.last_image_hash = hash;
        self.last_clip_text.clear();

        if std::fs::symlink_metadata(&self.clip_images_dir)
            .map(|m| m.file_type().is_symlink() || (m.file_attributes() & 0x0400) != 0)
            .unwrap_or(false)
        {
            return false;
        }
        if std::fs::create_dir_all(&self.clip_images_dir).is_err() {
            return false;
        }
        let fname = format!("clip-{}-{:016x}.png", now_unix_ms(), hash);
        let path = self.clip_images_dir.join(fname);
        if std::fs::write(&path, png_bytes).is_err() {
            return false;
        }
        let insert_idx = self.clipboard.iter().filter(|c| c.is_pinned).count();
        let hhmm = get_local_time_hhmm();
        self.clipboard.insert(
            insert_idx,
            ClipboardEntry {
                text: format!("Gambar {}×{} · {}", w, h, hhmm),
                copied_at: hhmm,
                is_pinned: false,
                is_image: true,
                image_path: Some(path.to_string_lossy().into_owned()),
                image_w: w,
                image_h: h,
            },
        );
        // Keep at most 6 unpinned images on disk to keep disk footprint tiny
        let mut unpinned_img_seen = 0usize;
        let mut idx = 0usize;
        while idx < self.clipboard.len() {
            if self.clipboard[idx].is_image && !self.clipboard[idx].is_pinned {
                unpinned_img_seen += 1;
                if unpinned_img_seen > 6 {
                    self.clipboard.remove(idx);
                    continue;
                }
            }
            idx += 1;
        }
        while self.clipboard.len() > Self::MAX_CLIPBOARD {
            if let Some(pos) = self.clipboard.iter().rposition(|c| !c.is_pinned) {
                self.clipboard.remove(pos);
            } else {
                self.clipboard.pop();
            }
        }
        self.prune_orphan_images();
        true
    }

    pub fn toggle_pin_at(&mut self, idx: usize) -> bool {
        if idx >= self.clipboard.len() {
            return false;
        }
        let mut entry = self.clipboard.remove(idx);
        entry.is_pinned = !entry.is_pinned;
        let insert_idx = if entry.is_pinned {
            0
        } else {
            self.clipboard.iter().filter(|c| c.is_pinned).count()
        };
        self.clipboard.insert(insert_idx, entry);
        self.save_pinned();
        true
    }

    pub fn clear_files(&mut self) -> bool {
        if self.files.is_empty() {
            return false;
        }
        self.files.clear();
        true
    }

    pub fn clear_unpinned_clipboard(&mut self) -> bool {
        let before = self.clipboard.len();
        self.clipboard.retain(|c| c.is_pinned);
        self.last_clip_text.clear();
        self.last_image_hash = 0;
        self.prune_orphan_images();
        self.clipboard.len() != before
    }

    fn prune_orphan_images(&self) {
        if std::fs::symlink_metadata(&self.clip_images_dir)
            .map(|m| m.file_type().is_symlink() || (m.file_attributes() & 0x0400) != 0)
            .unwrap_or(false)
        {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&self.clip_images_dir) else {
            return;
        };
        for ent in entries.flatten() {
            let p = ent.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink()
                || (meta.file_attributes() & 0x0400) != 0
                || !meta.is_file()
            {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !fname.starts_with("clip-") || !fname.ends_with(".png") {
                continue;
            }
            let referenced = self
                .clipboard
                .iter()
                .filter_map(|c| c.image_path.as_deref())
                .filter_map(|ip| Path::new(ip).file_name().and_then(|s| s.to_str()))
                .any(|rf| rf.eq_ignore_ascii_case(fname));
            if !referenced {
                let _ = std::fs::remove_file(&p);
            }
        }
    }

    fn save_pinned(&self) {
        if let Some(parent) = self.persist_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let pinned: Vec<ClipboardDisk> = self
            .clipboard
            .iter()
            .filter(|c| c.is_pinned)
            .map(|c| ClipboardDisk {
                text: c.text.clone(),
                is_pinned: true,
                is_image: c.is_image,
                image_path: c.image_path.clone(),
                image_w: c.image_w,
                image_h: c.image_h,
            })
            .collect();
        if let Ok(json) = serde_json::to_string_pretty(&pinned) {
            let tmp = self.persist_path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &self.persist_path);
            }
        }
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Discover active LAN IPv4 address using UDP route lookup (zero FFI, instant).
pub fn get_best_lan_ipv4() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".into()
}

/// Lightweight local LAN HTTP file-share server for AirDrop QR to phone.
pub struct LocalShareServer {
    stop_flag: Option<Arc<AtomicBool>>,
    pub active_qr: Option<LocalQrView>,
}

impl Default for LocalShareServer {
    fn default() -> Self {
        Self {
            stop_flag: None,
            active_qr: None,
        }
    }
}

impl LocalShareServer {
    pub fn start(&mut self, file_path: &str, force_loopback: bool) -> Option<LocalQrView> {
        self.stop();
        let path = PathBuf::from(file_path);
        if !path.is_file() {
            return None;
        }
        let bind_addr = if force_loopback {
            "127.0.0.1:0"
        } else {
            "0.0.0.0:0"
        };
        let listener = TcpListener::bind(bind_addr).ok()?;
        let port = listener.local_addr().ok()?.port();
        let _ = listener.set_nonblocking(true);

        let ip = if force_loopback {
            "127.0.0.1".into()
        } else {
            get_best_lan_ipv4()
        };
        let token = format!("{:010x}", (now_unix_ms() as u64).wrapping_mul(2654435761) & 0xFF_FFFF_FFFF);
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        let url = format!("http://{}:{}/f/{}/{}", ip, port, token, url_encode(&file_name));
        let (size, modules) = build_qr_matrix(&url)?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let serve_path = path.clone();
        let serve_name = file_name.clone();
        let serve_token = token.clone();

        let _ = std::thread::Builder::new()
            .name("island-localshare".into())
            .spawn(move || {
                while !stop_bg.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let p = serve_path.clone();
                            let n = serve_name.clone();
                            let t = serve_token.clone();
                            let _ = std::thread::spawn(move || {
                                handle_http_download(stream, &p, &n, &t);
                            });
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                        }
                        Err(_) => break,
                    }
                }
            });

        let qr = LocalQrView {
            file_name,
            url,
            size,
            modules,
        };
        self.stop_flag = Some(stop);
        self.active_qr = Some(qr.clone());
        Some(qr)
    }

    pub fn stop(&mut self) {
        if let Some(flag) = self.stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_qr = None;
    }
}

impl Drop for LocalShareServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn handle_http_download(mut stream: TcpStream, file_path: &Path, file_name: &str, token: &str) {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(30)));
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut req_line = String::new();
    if reader.read_line(&mut req_line).is_err() || req_line.is_empty() {
        return;
    }
    // Drain headers
    let mut hdr = String::new();
    while reader.read_line(&mut hdr).unwrap_or(0) > 0 {
        if hdr == "\r\n" || hdr == "\n" {
            break;
        }
        hdr.clear();
    }

    let expected_prefix = format!("/f/{}/", token);
    if !req_line.to_ascii_lowercase().contains(&expected_prefix.to_ascii_lowercase())
        || !file_path.is_file()
    {
        let _ = stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found",
        );
        return;
    }

    if let Ok(mut file) = std::fs::File::open(file_path) {
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        let safe_name = file_name.replace('"', "");
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nConnection: close\r\n\r\n",
            len, safe_name
        );
        if stream.write_all(resp.as_bytes()).is_ok() {
            let _ = std::io::copy(&mut file, &mut stream);
            let _ = stream.flush();
        }
    }
}

/// Native Win32 Open File Dialog for Shelf "+ QR File ke HP".
pub fn pick_file_dialog(owner: HWND) -> Option<String> {
    unsafe {
        let mut buf = vec![0u16; 1024];
        let filter: Vec<u16> = "Semua Berkas (*.*)\0*.*\0\0".encode_utf16().collect();
        let title = to_wide("Pilih berkas untuk dikirim lewat QR AirDrop Lokal");
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: owner,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.trim().is_empty() {
                return Some(s);
            }
        }
        None
    }
}
