//! Win32 / Direct2D / WinRT platform layer for IslandNative v3.

pub mod bot_draw;
pub mod bg_anim_draw;
pub mod d2d;
pub mod dock_draw;
pub mod dock_preview;
pub mod launcher_draw;
pub mod lock_draw;
pub mod notch_draw;
pub mod notch_panels;
pub mod ops_draw;
pub mod services;
pub mod settings_draw;
pub mod system;
pub mod taskbar;
pub mod text_input;
pub mod tray;
pub mod vector_icons;
pub mod widget_draw;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("IslandNative")
}

pub fn log_info(msg: &str) {
    write_log("INFO", msg);
}

pub fn log_err(msg: &str) {
    write_log("ERR", msg);
}

fn write_log(level: &str, msg: &str) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("v3-app.log");
    // Rotate at 1 MB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() >= 1_048_576 {
            let old = dir.join("v3-app.log.old");
            let _ = fs::rename(&path, &old);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let time = system::get_local_time_hhmmss();
        let _ = writeln!(f, "{} [{}] {}", time, level, msg);
    }
}
