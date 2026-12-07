use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DesktopNoteCategory {
    #[default]
    All,
    Apps,
    Files,
    Folders,
}

impl DesktopNoteCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Semua",
            Self::Apps => "Aplikasi",
            Self::Files => "Dokumen",
            Self::Folders => "Folder",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Apps,
            Self::Apps => Self::Files,
            Self::Files => Self::Folders,
            Self::Folders => Self::All,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopNoteItem {
    pub name: String,
    pub full_path: String,
    pub ext_label: String,
    pub category: DesktopNoteCategory,
    pub is_dir: bool,
    pub icon_png: Option<Vec<u8>>,
}

/// Classify a Desktop filesystem entry into a clean Atelier Desk Note item.
/// Returns `None` for hidden system files like `desktop.ini`.
pub fn classify_desktop_entry(path: &Path, is_dir: bool) -> Option<DesktopNoteItem> {
    let file_name = path.file_name()?.to_str()?.trim();
    if file_name.is_empty()
        || file_name.eq_ignore_ascii_case("desktop.ini")
        || file_name.starts_with("~$")
    {
        return None;
    }

    let full_path = path.to_string_lossy().into_owned();
    if is_dir {
        return Some(DesktopNoteItem {
            name: file_name.to_string(),
            full_path,
            ext_label: "FOLDER".to_string(),
            category: DesktopNoteCategory::Folders,
            is_dir: true,
            icon_png: None,
        });
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .trim();

    match ext.as_str() {
        "lnk" | "exe" | "appref-ms" => Some(DesktopNoteItem {
            name: if stem.is_empty() {
                file_name.to_string()
            } else {
                stem.to_string()
            },
            full_path,
            ext_label: "APP".to_string(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: None,
        }),
        "url" => Some(DesktopNoteItem {
            name: if stem.is_empty() {
                file_name.to_string()
            } else {
                stem.to_string()
            },
            full_path,
            ext_label: "WEB".to_string(),
            category: DesktopNoteCategory::Apps,
            is_dir: false,
            icon_png: None,
        }),
        "zip" | "rar" | "7z" | "tar" | "gz" => Some(DesktopNoteItem {
            name: file_name.to_string(),
            full_path,
            ext_label: ext.to_ascii_uppercase(),
            category: DesktopNoteCategory::Folders,
            is_dir: false,
            icon_png: None,
        }),
        "ps1" | "bat" | "cmd" | "sh" => Some(DesktopNoteItem {
            name: file_name.to_string(),
            full_path,
            ext_label: "SCRIPT".to_string(),
            category: DesktopNoteCategory::Folders,
            is_dir: false,
            icon_png: None,
        }),
        _ => {
            let ext_label = if ext.is_empty() {
                "FILE".to_string()
            } else {
                ext.chars().take(6).collect::<String>().to_ascii_uppercase()
            };
            Some(DesktopNoteItem {
                name: file_name.to_string(),
                full_path,
                ext_label,
                category: DesktopNoteCategory::Files,
                is_dir: false,
                icon_png: None,
            })
        }
    }
}

/// Filter desktop note items by category while preserving sort order.
pub fn filter_desktop_notes(
    items: &[DesktopNoteItem],
    category: DesktopNoteCategory,
) -> Vec<&DesktopNoteItem> {
    items
        .iter()
        .filter(|it| category == DesktopNoteCategory::All || it.category == category)
        .collect()
}

/// Filter desktop note items by category + optional case-insensitive substring query,
/// ordering pinned favorite paths first while preserving alphabetical order within groups.
pub fn filter_and_sort_desktop_notes<'a>(
    items: &'a [DesktopNoteItem],
    category: DesktopNoteCategory,
    query: &str,
    pinned_paths: &[String],
) -> Vec<(&'a DesktopNoteItem, bool)> {
    let q = query.trim().to_ascii_lowercase();
    let mut pinned = Vec::new();
    let mut normal = Vec::new();
    for it in items {
        if category != DesktopNoteCategory::All && it.category != category {
            continue;
        }
        if !q.is_empty()
            && !it.name.to_ascii_lowercase().contains(&q)
            && !it.ext_label.to_ascii_lowercase().contains(&q)
        {
            continue;
        }
        let is_pin = pinned_paths
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&it.full_path));
        if is_pin {
            pinned.push((it, true));
        } else {
            normal.push((it, false));
        }
    }
    pinned.extend(normal);
    pinned
}

/// Sort desktop note items cleanly: Apps first, then Folders/Archives, then Files; alphabetical within each group.
pub fn sort_desktop_notes(items: &mut [DesktopNoteItem]) {
    let rank = |c: DesktopNoteCategory| match c {
        DesktopNoteCategory::Apps => 0u8,
        DesktopNoteCategory::Folders => 1u8,
        DesktopNoteCategory::Files => 2u8,
        DesktopNoteCategory::All => 3u8,
    };
    items.sort_by(|a, b| {
        rank(a.category)
            .cmp(&rank(b.category))
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
}
