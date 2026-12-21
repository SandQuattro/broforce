use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use bevy::prelude::*;

pub const PROFILE_FORMAT_VERSION: u32 = 1;

/// Persistent player profile and user settings stored atomically on disk.
/// Tracks completed missions by stable mission ID so reordering levels never breaks progress.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct UserProfile {
    pub completed_missions: BTreeSet<String>,
    pub last_mission_id: Option<String>,
    pub best_score: u32,
    pub total_rescues: u32,
    pub music_volume: f32,
    pub sfx_volume: f32,
    pub screen_shake: bool,
    /// Non-persisted runtime path & read-only status (e.g. when disk is unwritable or in tests).
    pub save_path: Option<PathBuf>,
    pub read_only: bool,
    pub load_warning: Option<String>,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self {
            completed_missions: BTreeSet::new(),
            last_mission_id: None,
            best_score: 0,
            total_rescues: 0,
            music_volume: 0.35,
            sfx_volume: 0.85,
            screen_shake: true,
            save_path: None,
            read_only: false,
            load_warning: None,
        }
    }
}

impl UserProfile {
    /// Returns the macOS/Unix user profile path inside Application Support / home config.
    pub fn default_disk_path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("broforce-rs")
                .join("profile.cfg"),
        )
    }

    pub fn load_or_default_from_disk() -> Self {
        let Some(path) = Self::default_disk_path() else {
            return Self {
                read_only: true,
                load_warning: Some("NO HOME DIR - SAVE DISABLED".to_string()),
                ..default()
            };
        };
        load_profile_from(&path)
    }

    pub fn record_mission_complete(
        &mut self,
        completed_id: &str,
        next_mission_id: Option<&str>,
        score: u32,
        rescues: u32,
    ) {
        self.completed_missions.insert(completed_id.to_string());
        if let Some(next_id) = next_mission_id {
            self.last_mission_id = Some(next_id.to_string());
        }
        self.best_score = self.best_score.max(score);
        self.total_rescues = self.total_rescues.saturating_add(rescues);
        self.try_save();
    }

    pub fn try_save(&mut self) {
        if self.read_only {
            return;
        }
        let Some(path) = self.save_path.clone() else {
            return;
        };
        if let Err(err) = save_profile_to(&path, self) {
            self.read_only = true;
            self.load_warning = Some(format!("SAVE DISABLED: {err}"));
        }
    }

    pub fn is_mission_completed(&self, mission_id: &str) -> bool {
        self.completed_missions.contains(mission_id)
    }
}

/// Serializes the profile into a clean, versioned line-based text format.
pub fn serialize_profile(p: &UserProfile) -> String {
    let mut out = String::new();
    out.push_str(&format!("version={PROFILE_FORMAT_VERSION}\n"));
    let completed: Vec<&str> = p.completed_missions.iter().map(|s| s.as_str()).collect();
    out.push_str(&format!("completed={}\n", completed.join(",")));
    if let Some(ref last) = p.last_mission_id {
        out.push_str(&format!("last_mission={last}\n"));
    }
    out.push_str(&format!("best_score={}\n", p.best_score));
    out.push_str(&format!("total_rescues={}\n", p.total_rescues));
    out.push_str(&format!(
        "music_volume={:.2}\n",
        p.music_volume.clamp(0.0, 1.0)
    ));
    out.push_str(&format!("sfx_volume={:.2}\n", p.sfx_volume.clamp(0.0, 1.0)));
    out.push_str(&format!(
        "screen_shake={}\n",
        if p.screen_shake { 1 } else { 0 }
    ));
    out
}

/// Parses a serialized profile strictly checking format version and field validity.
pub fn parse_profile(text: &str) -> Result<UserProfile, String> {
    let mut version: Option<u32> = None;
    let mut profile = UserProfile::default();

    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            return Err(format!("malformed line {}", line_no + 1));
        };
        match key.trim() {
            "version" => {
                let v: u32 = val
                    .trim()
                    .parse()
                    .map_err(|_| "invalid version number".to_string())?;
                version = Some(v);
            }
            "completed" => {
                for id in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    profile.completed_missions.insert(id.to_string());
                }
            }
            "last_mission" => {
                let id = val.trim();
                if !id.is_empty() {
                    profile.last_mission_id = Some(id.to_string());
                }
            }
            "best_score" => {
                profile.best_score = val
                    .trim()
                    .parse()
                    .map_err(|_| "invalid best_score".to_string())?;
            }
            "total_rescues" => {
                profile.total_rescues = val
                    .trim()
                    .parse()
                    .map_err(|_| "invalid total_rescues".to_string())?;
            }
            "music_volume" => {
                let v: f32 = val
                    .trim()
                    .parse()
                    .map_err(|_| "invalid music_volume".to_string())?;
                profile.music_volume = v.clamp(0.0, 1.0);
            }
            "sfx_volume" => {
                let v: f32 = val
                    .trim()
                    .parse()
                    .map_err(|_| "invalid sfx_volume".to_string())?;
                profile.sfx_volume = v.clamp(0.0, 1.0);
            }
            "screen_shake" => {
                profile.screen_shake = match val.trim() {
                    "1" | "true" => true,
                    "0" | "false" => false,
                    _ => return Err("invalid screen_shake".to_string()),
                };
            }
            _ => {}
        }
    }

    match version {
        Some(v) if v == PROFILE_FORMAT_VERSION => Ok(profile),
        Some(v) => Err(format!("unsupported format version {v}")),
        None => Err("missing format version".to_string()),
    }
}

/// Atomically writes `profile` to `path` via a sibling `.tmp` file + rename.
pub fn save_profile_to(path: &Path, profile: &UserProfile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
    }
    let tmp_path = path.with_extension("cfg.tmp");
    let content = serialize_profile(profile);
    {
        let mut file = fs::File::create(&tmp_path).map_err(|e| format!("create tmp: {e}"))?;
        file.write_all(content.as_bytes())
            .map_err(|e| format!("write tmp: {e}"))?;
        file.sync_all().map_err(|e| format!("sync tmp: {e}"))?;
    }
    fs::rename(&tmp_path, path).map_err(|e| format!("rename tmp: {e}"))?;
    Ok(())
}

/// Loads `UserProfile` from `path`. If the file is corrupt or has an unknown format version,
/// backs up the original file to `.bak` for recovery and returns a safe read-only default.
pub fn load_profile_from(path: &Path) -> UserProfile {
    if !path.exists() {
        return UserProfile {
            save_path: Some(path.to_path_buf()),
            ..default()
        };
    }

    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(err) => {
            return UserProfile {
                save_path: Some(path.to_path_buf()),
                read_only: true,
                load_warning: Some(format!("READ ERROR: {err}")),
                ..default()
            };
        }
    };

    match parse_profile(&text) {
        Ok(mut profile) => {
            profile.save_path = Some(path.to_path_buf());
            profile
        }
        Err(reason) => {
            // Preserve original file as .bak so user data is never lost silently
            let bak = path.with_extension("cfg.bak");
            let _ = fs::copy(path, &bak);
            UserProfile {
                save_path: Some(path.to_path_buf()),
                read_only: true,
                load_warning: Some(format!("PROFILE CORRUPT ({reason}) - READ ONLY")),
                ..default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("broforce_rs_test_{name}"));
        let _ = fs::remove_dir_all(&dir);
        dir.join("profile.cfg")
    }

    #[test]
    fn atomic_save_and_reload_preserve_ids_and_settings() {
        let path = temp_path("roundtrip");
        let mut p = UserProfile {
            save_path: Some(path.clone()),
            music_volume: 0.6,
            sfx_volume: 0.4,
            screen_shake: false,
            ..default()
        };
        p.record_mission_complete("jungle_outpost", Some("iron_fortress"), 3400, 2);
        assert!(!p.read_only);
        assert!(path.exists());
        assert!(!path.with_extension("cfg.tmp").exists());

        let loaded = load_profile_from(&path);
        assert!(!loaded.read_only);
        assert!(loaded.is_mission_completed("jungle_outpost"));
        assert_eq!(loaded.last_mission_id.as_deref(), Some("iron_fortress"));
        assert_eq!(loaded.best_score, 3400);
        assert_eq!(loaded.total_rescues, 2);
        assert!((loaded.music_volume - 0.6).abs() < 0.02);
        assert!((loaded.sfx_volume - 0.4).abs() < 0.02);
        assert!(!loaded.screen_shake);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_or_unknown_version_backs_up_original_and_falls_back_safely() {
        let path = temp_path("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "version=99\ncompleted=jungle_outpost\n").unwrap();

        let loaded = load_profile_from(&path);
        assert!(loaded.read_only);
        assert!(loaded.load_warning.is_some());
        assert!(path.with_extension("cfg.bak").exists());

        // Broken syntax also triggers safe fallback
        fs::write(&path, "not a valid key value line").unwrap();
        let loaded2 = load_profile_from(&path);
        assert!(loaded2.read_only);
        assert!(loaded2.completed_missions.is_empty());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
