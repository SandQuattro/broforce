//! Persistent campaign progression, audio volume, gameplay mode, and custom
//! keyboard bindings.
//!
//! Stored as a lightweight JSON document at:
//! - macOS: `~/Library/Application Support/broforce-rs/progress.json`
//! - Other Unix: `~/.local/share/broforce-rs/progress.json`
//!
//! A damaged save is moved to `progress.json.bak` next to it.
//!
//! Automated runs (`BF_NO_SAVE=1` or `BF_SCREENSHOT` set) skip reading and
//! writing disk saves so unit tests and offscreen captures never pollute user
//! progression.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use bevy::prelude::*;
use platformer_core::json::{JsonValue, parse_json};

use crate::player::BroUnlocks;

/// Campaign difficulty / ruleset selectable from the Main Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameMode {
    #[default]
    Normal,
    Hard,
    Ironbro,
}

impl GameMode {
    pub fn label(self) -> &'static str {
        match self {
            GameMode::Normal => "NORMAL",
            GameMode::Hard => "HARD",
            GameMode::Ironbro => "IRONBRO",
        }
    }

    pub fn next(self) -> Self {
        match self {
            GameMode::Normal => GameMode::Hard,
            GameMode::Hard => GameMode::Ironbro,
            GameMode::Ironbro => GameMode::Normal,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            GameMode::Normal => GameMode::Ironbro,
            GameMode::Hard => GameMode::Normal,
            GameMode::Ironbro => GameMode::Hard,
        }
    }

    pub fn from_str_tag(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "hard" => GameMode::Hard,
            "ironbro" => GameMode::Ironbro,
            _ => GameMode::Normal,
        }
    }

    pub fn is_hard(self) -> bool {
        matches!(self, GameMode::Hard)
    }

    pub fn is_ironbro(self) -> bool {
        matches!(self, GameMode::Ironbro)
    }
}

/// Ordered rebindable gameplay actions exposed in the `CONTROLS` menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAction {
    Left = 0,
    Right = 1,
    Up = 2,
    Down = 3,
    Jump = 4,
    Fire = 5,
    Special = 6,
    Melee = 7,
    Respawn = 8,
}

impl ControlAction {
    pub const ALL: [ControlAction; 9] = [
        ControlAction::Left,
        ControlAction::Right,
        ControlAction::Up,
        ControlAction::Down,
        ControlAction::Jump,
        ControlAction::Fire,
        ControlAction::Special,
        ControlAction::Melee,
        ControlAction::Respawn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ControlAction::Left => "MOVE LEFT",
            ControlAction::Right => "MOVE RIGHT",
            ControlAction::Up => "MOVE UP",
            ControlAction::Down => "MOVE DOWN",
            ControlAction::Jump => "JUMP",
            ControlAction::Fire => "FIRE",
            ControlAction::Special => "SPECIAL",
            ControlAction::Melee => "MELEE",
            ControlAction::Respawn => "RESPAWN",
        }
    }

    pub fn json_key(self) -> &'static str {
        match self {
            ControlAction::Left => "key_left",
            ControlAction::Right => "key_right",
            ControlAction::Up => "key_up",
            ControlAction::Down => "key_down",
            ControlAction::Jump => "key_jump",
            ControlAction::Fire => "key_fire",
            ControlAction::Special => "key_special",
            ControlAction::Melee => "key_melee",
            ControlAction::Respawn => "key_respawn",
        }
    }
}

/// Primary keyboard bindings for every gameplay action, persisted to disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyBindings {
    pub left: KeyCode,
    pub right: KeyCode,
    pub up: KeyCode,
    pub down: KeyCode,
    pub jump: KeyCode,
    pub fire: KeyCode,
    pub special: KeyCode,
    pub melee: KeyCode,
    pub respawn: KeyCode,
}

impl Default for KeyBindings {
    fn default() -> Self {
        Self {
            left: KeyCode::ArrowLeft,
            right: KeyCode::ArrowRight,
            up: KeyCode::ArrowUp,
            down: KeyCode::ArrowDown,
            jump: KeyCode::Space,
            fire: KeyCode::KeyZ,
            special: KeyCode::KeyX,
            melee: KeyCode::KeyV,
            respawn: KeyCode::KeyR,
        }
    }
}

impl KeyBindings {
    pub fn get(&self, action: ControlAction) -> KeyCode {
        match action {
            ControlAction::Left => self.left,
            ControlAction::Right => self.right,
            ControlAction::Up => self.up,
            ControlAction::Down => self.down,
            ControlAction::Jump => self.jump,
            ControlAction::Fire => self.fire,
            ControlAction::Special => self.special,
            ControlAction::Melee => self.melee,
            ControlAction::Respawn => self.respawn,
        }
    }

    fn slot_mut(&mut self, action: ControlAction) -> &mut KeyCode {
        match action {
            ControlAction::Left => &mut self.left,
            ControlAction::Right => &mut self.right,
            ControlAction::Up => &mut self.up,
            ControlAction::Down => &mut self.down,
            ControlAction::Jump => &mut self.jump,
            ControlAction::Fire => &mut self.fire,
            ControlAction::Special => &mut self.special,
            ControlAction::Melee => &mut self.melee,
            ControlAction::Respawn => &mut self.respawn,
        }
    }

    /// Rebinds `action` to `new_key`. If another action already uses `new_key`,
    /// their keys are swapped so no two actions collide silently.
    pub fn set(&mut self, action: ControlAction, new_key: KeyCode) {
        let prev = self.get(action);
        if prev == new_key {
            return;
        }
        for other in ControlAction::ALL {
            if other != action && self.get(other) == new_key {
                *self.slot_mut(other) = prev;
            }
        }
        *self.slot_mut(action) = new_key;
    }

    /// True if `key` is currently assigned as the primary key of any action.
    pub fn is_primary_bound(&self, key: KeyCode) -> bool {
        ControlAction::ALL.iter().any(|&a| self.get(a) == key)
    }

    /// True if `action` still uses its default primary key (so default secondary
    /// keys like WASD/J/K/L remain active unless claimed by another binding).
    pub fn is_default(&self, action: ControlAction) -> bool {
        self.get(action) == Self::default().get(action)
    }
}

/// Supported bindable keyboard keys: `(KeyCode, storage_name, display_label)`.
const BINDABLE_KEYS: &[(KeyCode, &str, &str)] = &[
    (KeyCode::ArrowLeft, "ArrowLeft", "LEFT"),
    (KeyCode::ArrowRight, "ArrowRight", "RIGHT"),
    (KeyCode::ArrowUp, "ArrowUp", "UP"),
    (KeyCode::ArrowDown, "ArrowDown", "DOWN"),
    (KeyCode::Space, "Space", "SPACE"),
    (KeyCode::KeyA, "KeyA", "A"),
    (KeyCode::KeyB, "KeyB", "B"),
    (KeyCode::KeyC, "KeyC", "C"),
    (KeyCode::KeyD, "KeyD", "D"),
    (KeyCode::KeyE, "KeyE", "E"),
    (KeyCode::KeyF, "KeyF", "F"),
    (KeyCode::KeyG, "KeyG", "G"),
    (KeyCode::KeyH, "KeyH", "H"),
    (KeyCode::KeyI, "KeyI", "I"),
    (KeyCode::KeyJ, "KeyJ", "J"),
    (KeyCode::KeyK, "KeyK", "K"),
    (KeyCode::KeyL, "KeyL", "L"),
    (KeyCode::KeyM, "KeyM", "M"),
    (KeyCode::KeyN, "KeyN", "N"),
    (KeyCode::KeyO, "KeyO", "O"),
    (KeyCode::KeyP, "KeyP", "P"),
    (KeyCode::KeyQ, "KeyQ", "Q"),
    (KeyCode::KeyR, "KeyR", "R"),
    (KeyCode::KeyS, "KeyS", "S"),
    (KeyCode::KeyT, "KeyT", "T"),
    (KeyCode::KeyU, "KeyU", "U"),
    (KeyCode::KeyV, "KeyV", "V"),
    (KeyCode::KeyW, "KeyW", "W"),
    (KeyCode::KeyX, "KeyX", "X"),
    (KeyCode::KeyY, "KeyY", "Y"),
    (KeyCode::KeyZ, "KeyZ", "Z"),
    (KeyCode::Digit0, "Digit0", "0"),
    (KeyCode::Digit1, "Digit1", "1"),
    (KeyCode::Digit2, "Digit2", "2"),
    (KeyCode::Digit3, "Digit3", "3"),
    (KeyCode::Digit4, "Digit4", "4"),
    (KeyCode::Digit5, "Digit5", "5"),
    (KeyCode::Digit6, "Digit6", "6"),
    (KeyCode::Digit7, "Digit7", "7"),
    (KeyCode::Digit8, "Digit8", "8"),
    (KeyCode::Digit9, "Digit9", "9"),
    (KeyCode::ShiftLeft, "ShiftLeft", "L-SHIFT"),
    (KeyCode::ShiftRight, "ShiftRight", "R-SHIFT"),
    (KeyCode::ControlLeft, "ControlLeft", "L-CTRL"),
    (KeyCode::ControlRight, "ControlRight", "R-CTRL"),
    (KeyCode::AltLeft, "AltLeft", "L-ALT"),
    (KeyCode::AltRight, "AltRight", "R-ALT"),
    (KeyCode::Enter, "Enter", "ENTER"),
    (KeyCode::Backspace, "Backspace", "BKSP"),
    (KeyCode::Comma, "Comma", ","),
    (KeyCode::Period, "Period", "."),
    (KeyCode::Slash, "Slash", "/"),
    (KeyCode::Semicolon, "Semicolon", ";"),
    (KeyCode::Quote, "Quote", "'"),
    (KeyCode::BracketLeft, "BracketLeft", "["),
    (KeyCode::BracketRight, "BracketRight", "]"),
    (KeyCode::Minus, "Minus", "-"),
    (KeyCode::Equal, "Equal", "="),
    (KeyCode::Backslash, "Backslash", "\\"),
    (KeyCode::Backquote, "Backquote", "`"),
    (KeyCode::Numpad0, "Numpad0", "NUM0"),
    (KeyCode::Numpad1, "Numpad1", "NUM1"),
    (KeyCode::Numpad2, "Numpad2", "NUM2"),
    (KeyCode::Numpad3, "Numpad3", "NUM3"),
    (KeyCode::Numpad4, "Numpad4", "NUM4"),
    (KeyCode::Numpad5, "Numpad5", "NUM5"),
    (KeyCode::Numpad6, "Numpad6", "NUM6"),
    (KeyCode::Numpad7, "Numpad7", "NUM7"),
    (KeyCode::Numpad8, "Numpad8", "NUM8"),
    (KeyCode::Numpad9, "Numpad9", "NUM9"),
];

pub fn key_to_storage(key: KeyCode) -> Option<&'static str> {
    BINDABLE_KEYS
        .iter()
        .find_map(|&(k, storage, _)| (k == key).then_some(storage))
}

pub fn key_from_storage(name: &str) -> Option<KeyCode> {
    BINDABLE_KEYS
        .iter()
        .find_map(|&(k, storage, _)| (storage == name).then_some(k))
}

pub fn key_display_label(key: KeyCode) -> &'static str {
    BINDABLE_KEYS
        .iter()
        .find_map(|&(k, _, label)| (k == key).then_some(label))
        .unwrap_or("?")
}

/// Returns the first bindable key just pressed this frame (excluding `Escape`
/// and `Tab`, which remain reserved for menu navigation and bro debug cycling).
pub fn first_bindable_just_pressed(keys: &ButtonInput<KeyCode>) -> Option<KeyCode> {
    keys.get_just_pressed()
        .copied()
        .find(|&k| k != KeyCode::Escape && k != KeyCode::Tab && key_to_storage(k).is_some())
}

/// User-configurable audio, gameplay mode, and keybinding settings persisted to disk.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSettings {
    /// Master volume percentage (`0..=100`, default `100`).
    pub volume_pct: u8,
    pub mode: GameMode,
    pub keys: KeyBindings,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            volume_pct: 100,
            mode: GameMode::Normal,
            keys: KeyBindings::default(),
        }
    }
}

impl GameSettings {
    pub fn volume_scale(self) -> f32 {
        (self.volume_pct.min(100) as f32) / 100.0
    }

    pub fn adjust_volume(&mut self, delta: i16) {
        let next = (self.volume_pct as i16 + delta).clamp(0, 100);
        self.volume_pct = next as u8;
    }
}

/// Liberated mission tracking persisted alongside bro unlocks.
#[derive(Resource, Debug, Clone, Default)]
pub struct CampaignProgress {
    pub completed_missions: Vec<usize>,
    pub truck: TruckBlood,
    pub dirty: bool,
}

/// The truck of the heroes gets bloodier with every mission that it runs
/// somebody over in (`PlayerProgress`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TruckBlood {
    /// `truckBloodSplatter`.
    pub amount: u32,
    /// `lastMissionThatBloodiedTheTruck`.
    pub last_mission: Option<usize>,
}

impl CampaignProgress {
    pub fn mark_completed(&mut self, mission_idx: usize) {
        if !self.completed_missions.contains(&mission_idx) {
            self.completed_missions.push(mission_idx);
            self.completed_missions.sort_unstable();
        }
        self.dirty = true;
    }

    pub fn is_completed(&self, mission_idx: usize) -> bool {
        self.completed_missions.contains(&mission_idx)
    }

    /// The truck ran somebody over.
    pub fn bloody_truck(&mut self, mission_idx: usize) {
        if self.truck.last_mission != Some(mission_idx) {
            self.truck.last_mission = Some(mission_idx);
            self.truck.amount += 1;
            self.dirty = true;
        }
    }
}

/// Serialized snapshot stored in `progress.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveData {
    pub freed_bros: u32,
    pub unlocked: Vec<usize>,
    pub yet_to_be_played: Vec<usize>,
    pub completed_missions: Vec<usize>,
    pub truck: TruckBlood,
    pub volume_pct: u8,
    pub mode: GameMode,
    pub keys: KeyBindings,
}

impl Default for SaveData {
    fn default() -> Self {
        Self {
            freed_bros: 0,
            unlocked: vec![0],
            yet_to_be_played: Vec::new(),
            completed_missions: Vec::new(),
            truck: TruckBlood::default(),
            volume_pct: 100,
            mode: GameMode::Normal,
            keys: KeyBindings::default(),
        }
    }
}

impl SaveData {
    pub fn from_runtime(
        unlocks: &BroUnlocks,
        progress: &CampaignProgress,
        settings: &GameSettings,
    ) -> Self {
        Self {
            freed_bros: unlocks.freed_bros,
            unlocked: unlocks.unlocked.clone(),
            yet_to_be_played: unlocks.yet_to_be_played.clone(),
            completed_missions: progress.completed_missions.clone(),
            truck: progress.truck,
            volume_pct: settings.volume_pct.min(100),
            mode: settings.mode,
            keys: settings.keys,
        }
    }

    pub fn to_json(&self) -> String {
        let fmt_vec = |v: &[usize]| -> String {
            let inner: Vec<String> = v.iter().map(|n| n.to_string()).collect();
            format!("[{}]", inner.join(", "))
        };
        let mut lines = vec![
            format!("  \"freed_bros\": {}", self.freed_bros),
            format!("  \"unlocked\": {}", fmt_vec(&self.unlocked)),
            format!(
                "  \"yet_to_be_played\": {}",
                fmt_vec(&self.yet_to_be_played)
            ),
            format!(
                "  \"completed_missions\": {}",
                fmt_vec(&self.completed_missions)
            ),
            format!("  \"truck_blood\": {}", self.truck.amount),
            format!("  \"volume_pct\": {}", self.volume_pct.min(100)),
            format!("  \"mode\": \"{}\"", self.mode.label().to_ascii_lowercase()),
        ];
        if let Some(mission) = self.truck.last_mission {
            lines.push(format!("  \"truck_blood_mission\": {mission}"));
        }
        for action in ControlAction::ALL {
            if let Some(name) = key_to_storage(self.keys.get(action)) {
                lines.push(format!("  \"{}\": \"{}\"", action.json_key(), name));
            }
        }
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }

    /// Reads a save document. Missing, unknown, and unusable fields keep their
    /// defaults; `None` means the text is not valid JSON or has no known field.
    pub fn from_json(text: &str) -> Option<Self> {
        let json = parse_json(text)
            .inspect_err(|err| warn!(%err, "save file is not valid JSON"))
            .ok()?;
        let number = |key| json.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok());
        let string = |key| json.get(key)?.as_str();
        let mut data = Self::default();
        let mut saw_any = false;
        if let Some(v) = number("freed_bros") {
            data.freed_bros = v;
            saw_any = true;
        }
        if let Some(v) = index_list(&json, "unlocked") {
            data.unlocked = if v.is_empty() { vec![0] } else { v };
            saw_any = true;
        }
        if let Some(v) = index_list(&json, "yet_to_be_played") {
            data.yet_to_be_played = v;
            saw_any = true;
        }
        if let Some(v) = index_list(&json, "completed_missions") {
            data.completed_missions = v;
            saw_any = true;
        }
        if let Some(v) = number("truck_blood") {
            data.truck.amount = v;
            saw_any = true;
        }
        if let Some(v) = number("truck_blood_mission") {
            data.truck.last_mission = Some(v as usize);
            saw_any = true;
        }
        if let Some(v) = number("volume_pct") {
            data.volume_pct = (v.min(100)) as u8;
            saw_any = true;
        }
        if let Some(s) = string("mode") {
            data.mode = GameMode::from_str_tag(s);
            saw_any = true;
        }
        for action in ControlAction::ALL {
            if let Some(k) = string(action.json_key()).and_then(key_from_storage) {
                *data.keys.slot_mut(action) = k;
                saw_any = true;
            }
        }
        saw_any.then_some(data)
    }
}

/// Unique indices stored under `key`; entries that are not indices are skipped.
fn index_list(json: &JsonValue, key: &str) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    for item in json.get(key)?.as_array()? {
        if let Some(n) = item.as_u64().and_then(|n| usize::try_from(n).ok())
            && !out.contains(&n)
        {
            out.push(n);
        }
    }
    Some(out)
}

/// Returns the default OS app-data path for `progress.json`, or `None` when
/// persistence is disabled (`BF_NO_SAVE=1` or `BF_SCREENSHOT` automation).
pub fn default_save_path() -> Option<PathBuf> {
    if std::env::var_os("BF_NO_SAVE").is_some() || std::env::var_os("BF_SCREENSHOT").is_some() {
        return None;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    #[cfg(target_os = "macos")]
    let dir = home
        .join("Library")
        .join("Application Support")
        .join("broforce-rs");
    #[cfg(not(target_os = "macos"))]
    let dir = home.join(".local").join("share").join("broforce-rs");
    Some(dir.join("progress.json"))
}

/// Loads the save at `path`. An unreadable save is moved to `progress.json.bak`,
/// because the next `save_to_path` would otherwise overwrite it.
pub fn load_from_path(path: &Path) -> Option<SaveData> {
    let data = match std::fs::read_to_string(path) {
        Ok(text) => SaveData::from_json(&text),
        Err(err) if err.kind() == ErrorKind::NotFound => return None,
        Err(err) => {
            warn!(path = %path.display(), %err, "failed to read save file");
            None
        }
    };
    if data.is_none() {
        let backup = path.with_extension("json.bak");
        match std::fs::rename(path, &backup) {
            Ok(()) => warn!(backup = %backup.display(), "starting fresh, old save kept"),
            Err(err) => warn!(path = %path.display(), %err, "failed to back up save file"),
        }
    }
    data
}

pub fn save_to_path(path: &Path, data: &SaveData) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, data.to_json())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Loads saved progress on startup when persistence is enabled.
pub fn load_initial_save() -> Option<SaveData> {
    let path = default_save_path()?;
    load_from_path(&path)
}

/// Writes `progress.json` whenever unlocks, liberated missions, or settings
/// change during gameplay or menu navigation.
pub fn persist_progress(
    unlocks: Option<Res<BroUnlocks>>,
    settings: Option<Res<GameSettings>>,
    mut progress: Option<ResMut<CampaignProgress>>,
    mut initialized: Local<bool>,
) {
    let (Some(unlocks), Some(settings), Some(progress)) = (unlocks, settings, progress.as_mut())
    else {
        return;
    };
    if !*initialized {
        *initialized = true;
        progress.dirty = false;
        return;
    }
    let changed = progress.dirty || unlocks.is_changed() || settings.is_changed();
    if !changed {
        return;
    }
    progress.dirty = false;
    let Some(path) = default_save_path() else {
        return;
    };
    let snap = SaveData::from_runtime(&unlocks, progress, &settings);
    if let Err(err) = save_to_path(&path, &snap) {
        warn!(path = %path.display(), %err, "failed to save progress");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_data_round_trips_through_disk_json() {
        let dir =
            std::env::temp_dir().join(format!("broforce-rs-save-test-{}", std::process::id()));
        let path = dir.join("progress.json");
        let mut custom_keys = KeyBindings::default();
        custom_keys.set(ControlAction::Fire, KeyCode::KeyF);
        custom_keys.set(ControlAction::Jump, KeyCode::ShiftLeft);
        let orig = SaveData {
            freed_bros: 14,
            unlocked: vec![0, 1, 2, 3, 4],
            yet_to_be_played: vec![5],
            completed_missions: vec![0, 2],
            truck: TruckBlood {
                amount: 3,
                last_mission: Some(2),
            },
            volume_pct: 70,
            mode: GameMode::Ironbro,
            keys: custom_keys,
        };
        save_to_path(&path, &orig).expect("write save file");
        let loaded = load_from_path(&path).expect("read save file");
        assert_eq!(loaded, orig);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn key_bindings_swaps_on_conflict_and_formats_labels() {
        let mut kb = KeyBindings::default();
        assert_eq!(kb.fire, KeyCode::KeyZ);
        assert_eq!(kb.special, KeyCode::KeyX);
        // Binding FIRE to KeyX swaps FIRE and SPECIAL cleanly.
        kb.set(ControlAction::Fire, KeyCode::KeyX);
        assert_eq!(kb.fire, KeyCode::KeyX);
        assert_eq!(kb.special, KeyCode::KeyZ);
        assert_eq!(key_display_label(KeyCode::ShiftLeft), "L-SHIFT");
        assert_eq!(key_from_storage("ShiftLeft"), Some(KeyCode::ShiftLeft));
    }

    #[test]
    fn corrupted_save_file_returns_none() {
        assert_eq!(SaveData::from_json("not json at all"), None);
        assert_eq!(SaveData::from_json("{}"), None);
    }

    /// Fresh directory for one test's save files.
    fn temp_save_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("broforce-rs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create save dir");
        dir
    }

    #[test]
    fn shipped_save_format_loads_every_field() {
        let text = r#"{
  "freed_bros": 96,
  "unlocked": [0, 1, 32, 10],
  "yet_to_be_played": [],
  "completed_missions": [0, 1, 2, 3],
  "truck_blood": 2,
  "truck_blood_mission": 3,
  "volume_pct": 40,
  "mode": "hard",
  "key_left": "ArrowLeft",
  "key_right": "ArrowRight",
  "key_up": "ArrowUp",
  "key_down": "ArrowDown",
  "key_jump": "Space",
  "key_fire": "KeyZ",
  "key_special": "KeyX",
  "key_melee": "KeyC",
  "key_respawn": "KeyR"
}
"#;
        let expected = SaveData {
            freed_bros: 96,
            unlocked: vec![0, 1, 32, 10],
            yet_to_be_played: Vec::new(),
            completed_missions: vec![0, 1, 2, 3],
            truck: TruckBlood {
                amount: 2,
                last_mission: Some(3),
            },
            volume_pct: 40,
            mode: GameMode::Hard,
            keys: KeyBindings {
                melee: KeyCode::KeyC,
                ..KeyBindings::default()
            },
        };
        assert_eq!(SaveData::from_json(text), Some(expected));
    }

    #[test]
    fn the_truck_gets_bloodier_once_per_mission() {
        let mut progress = CampaignProgress::default();
        for mission in [3, 3, 4, 3] {
            progress.bloody_truck(mission);
        }
        assert_eq!(progress.truck.amount, 3);
        assert!(progress.dirty);
    }

    #[test]
    fn missing_unknown_and_unusable_fields_keep_defaults() {
        let cases = [
            // An older save without settings.
            (
                r#"{"freed_bros": 7}"#,
                SaveData {
                    freed_bros: 7,
                    ..SaveData::default()
                },
            ),
            // A newer save with fields this build does not know.
            (
                r#"{"future": {"nested": [true, null]}, "volume_pct": 30}"#,
                SaveData {
                    volume_pct: 30,
                    ..SaveData::default()
                },
            ),
            // Wrong types and unknown key names are skipped one by one.
            (
                r#"{"freed_bros": "many", "mode": 3, "key_fire": "Pedal", "completed_missions": [4]}"#,
                SaveData {
                    completed_missions: vec![4],
                    ..SaveData::default()
                },
            ),
            // Repeated and non-index entries are dropped, loudness is capped.
            (
                r#"{"unlocked": [2, 2, -1, "x", 5], "volume_pct": 250}"#,
                SaveData {
                    unlocked: vec![2, 5],
                    ..SaveData::default()
                },
            ),
            // The first bro is always available.
            (r#"{"unlocked": []}"#, SaveData::default()),
        ];
        for (text, expected) in cases {
            assert_eq!(SaveData::from_json(text), Some(expected), "{text}");
        }
    }

    #[test]
    fn text_value_equal_to_a_field_name_is_not_taken_for_the_field() {
        let text = r#"{"last_menu": "mode", "volume_pct": 50, "mode": "hard"}"#;
        let data = SaveData::from_json(text).expect("valid save");
        assert_eq!(data.mode, GameMode::Hard);
    }

    #[test]
    fn damaged_save_is_set_aside_and_survives_the_next_save() {
        let dir = temp_save_dir("damaged-save");
        let path = dir.join("progress.json");
        let backup = dir.join("progress.json.bak");
        let damaged: [&[u8]; 2] = [
            b"{\n  \"freed_bros\": 96,\n  \"unlocked\": [0, 1,\n}\n",
            b"{\"freed_bros\": 96, \"mode\": \"\xff\"}",
        ];
        for bytes in damaged {
            std::fs::write(&path, bytes).expect("write damaged save");
            assert_eq!(load_from_path(&path), None);
            save_to_path(&path, &SaveData::default()).expect("write new save");
            assert_eq!(std::fs::read(&backup).expect("read backup"), bytes);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn valid_or_missing_save_leaves_no_backup() {
        let dir = temp_save_dir("no-backup");
        let path = dir.join("progress.json");
        assert_eq!(load_from_path(&path), None);
        save_to_path(&path, &SaveData::default()).expect("write save");
        assert_eq!(load_from_path(&path), Some(SaveData::default()));
        assert!(!dir.join("progress.json.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn game_settings_clamps_volume_and_cycles_modes() {
        let mut s = GameSettings::default();
        assert_eq!(s.volume_pct, 100);
        s.adjust_volume(20);
        assert_eq!(s.volume_pct, 100);
        s.adjust_volume(-40);
        assert_eq!(s.volume_pct, 60);
        assert!((s.volume_scale() - 0.6).abs() < 1e-4);
        s.adjust_volume(-100);
        assert_eq!(s.volume_pct, 0);
        assert_eq!(GameMode::Normal.next(), GameMode::Hard);
        assert_eq!(GameMode::Hard.next(), GameMode::Ironbro);
        assert_eq!(GameMode::Ironbro.next(), GameMode::Normal);
        assert_eq!(GameMode::Normal.prev(), GameMode::Ironbro);
    }

    #[test]
    fn ironbro_pool_removes_dead_bros_and_revives_on_rescue() {
        let mut u = BroUnlocks::from_save(3, vec![0, 1, 2], Vec::new(), 0);
        assert_eq!(u.next_unlock_progress(), Some((3, 3, 5, 2)));
        assert!(u.has_alive_ironbro());

        u.mark_ironbro_dead(0);
        assert!(u.has_alive_ironbro());
        let (next, intro) = u.select_next_bro_for_mode(0, false, true);
        assert!(!intro);
        assert_ne!(next.id, 0, "dead ironbro must not be respawned");

        u.mark_ironbro_dead(1);
        u.mark_ironbro_dead(2);
        assert!(
            !u.has_alive_ironbro(),
            "all unlocked bros dead -> Ironbro mission fail"
        );

        // Rescuing a caged bro in Ironbro revives a fallen comrade.
        let (revived, _) = u.select_next_bro_for_mode(2, true, true);
        assert_eq!(revived.id, 0);
        assert!(u.has_alive_ironbro());
    }
}
