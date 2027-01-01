//! Disk storage for user-created `.full` levels in `custom_levels/`.

use std::path::{Path, PathBuf};

use crate::level::{LevelData, parse_level, serialize_level};
#[cfg(not(target_arch = "wasm32"))]
use crate::save::default_save_path;

use super::procgen::generate_procgen_level;

/// Metadata for one `.full` file discovered in `custom_levels/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomLevelEntry {
    pub name: String,
    pub path: PathBuf,
    pub theme: u8,
}

/// Directory storing user custom levels (`~/Library/Application Support/broforce-rs/custom_levels`).
pub fn custom_levels_dir() -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        default_save_path().and_then(|p| p.parent().map(|d| d.join("custom_levels")))
    }
}

/// Ensures at least two starter custom levels exist when `custom_levels/` is empty
/// (skipped when `BF_NO_SAVE=1` or `BF_SCREENSHOT` is set).
pub fn ensure_starter_custom_levels() {
    if std::env::var_os("BF_NO_SAVE").is_some() || std::env::var_os("BF_SCREENSHOT").is_some() {
        return;
    }
    let Some(dir) = custom_levels_dir() else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let has_any = std::fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("full"));
    if has_any {
        return;
    }
    let jungle = generate_procgen_level(1984, 0);
    let _ = save_level_to_path(&dir.join("01_jungle_outpost.full"), &jungle);
    let hell = generate_procgen_level(666, 4);
    let _ = save_level_to_path(&dir.join("02_hell_citadel.full"), &hell);
}

/// Lists all valid `.full` levels in `custom_levels/`, sorted alphabetically.
pub fn list_custom_levels() -> Vec<CustomLevelEntry> {
    let Some(dir) = custom_levels_dir() else {
        return Vec::new();
    };
    list_custom_levels_in(&dir)
}

pub fn list_custom_levels_in(dir: &Path) -> Vec<CustomLevelEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("full") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let theme = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| parse_level(&t).ok())
            .map_or(0, |l| l.meta.theme);
        list.push(CustomLevelEntry {
            name: stem.to_string(),
            path,
            theme,
        });
    }
    list.sort_by(|a, b| a.name.cmp(&b.name));
    list
}

/// Sanitizes a level name into a safe filename stem (`a-z`, `0-9`, `_`, `-`).
pub fn sanitize_level_name(name: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .take(32)
        .collect();
    if cleaned.is_empty() {
        "custom_level".to_string()
    } else {
        cleaned
    }
}

/// Saves `level` as `<custom_levels_dir>/<name>.full`.
pub fn save_custom_level(name: &str, level: &LevelData) -> Result<PathBuf, String> {
    let dir = custom_levels_dir().ok_or_else(|| "CUSTOM LEVELS DIR UNAVAILABLE".to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("MKDIR FAILED: {e}"))?;
    let stem = sanitize_level_name(name);
    let path = dir.join(format!("{stem}.full"));
    save_level_to_path(&path, level)?;
    Ok(path)
}

pub fn save_level_to_path(path: &Path, level: &LevelData) -> Result<(), String> {
    let text = serialize_level(level);
    std::fs::write(path, text).map_err(|e| format!("WRITE FAILED: {e}"))
}

pub fn load_custom_level(path: &Path) -> Result<LevelData, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("READ FAILED: {e}"))?;
    parse_level(&text)
}

pub fn delete_custom_level(path: &Path) -> Result<(), String> {
    std::fs::remove_file(path).map_err(|e| format!("DELETE FAILED: {e}"))
}
