//! Built-in Level Editor (`LevelEditorGUI.cs`), Custom Campaigns browser
//! (`MainMenu.TransitionToCustomCampaign`), and Procedural Level Generator
//! (`MainMenu.LoadProcGen`).

pub mod editor_sys;
pub mod procgen;
pub mod storage;
pub mod ui;

#[cfg(test)]
mod tests;

use bevy::prelude::*;
pub use platformer_core::editor::{DoodadBrush, EditorTool, GridHistory, TileBrush, cycle_index};

use crate::level::LevelData;

pub use editor_sys::update_level_editor;
pub use procgen::generate_procgen_level;
pub use storage::CustomLevelEntry;
pub use ui::update_custom_campaigns_menu;

/// Names for the 7 original `LevelTheme` biomes (`0..=6`).
pub const THEME_NAMES: [&str; 7] = [
    "JUNGLE",
    "CITY",
    "BURNING JUNGLE",
    "FOREST",
    "HELL",
    "AMERICA",
    "DESERT",
];

/// Active custom / editor / procgen play mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CustomPlayMode {
    #[default]
    Off,
    /// Playing the live unsaved/saved level directly from `GameScreen::Editor` (`F5` / `P`).
    EditorPlaytest,
    /// Playing a saved `.full` custom campaign playlist from `custom_levels/`.
    CustomCampaign,
    /// Endless procedural Broforce campaign (`MainMenu.LoadProcGen`, `BF_PROCGEN`).
    ProcGen,
}

/// Curated foreground `TerrainType` palette for the Level Editor.
pub const FG_BRUSHES: &[TileBrush] = &[
    TileBrush {
        raw: 1,
        label: "EARTH",
    },
    TileBrush {
        raw: 2,
        label: "STONE",
    },
    TileBrush {
        raw: 3,
        label: "BUNKER",
    },
    TileBrush {
        raw: 4,
        label: "BRIDGE",
    },
    TileBrush {
        raw: 6,
        label: "LADDER",
    },
    TileBrush {
        raw: 13,
        label: "STEEL",
    },
    TileBrush {
        raw: 16,
        label: "OIL BARREL",
    },
    TileBrush {
        raw: 17,
        label: "PROPANE",
    },
    TileBrush {
        raw: 18,
        label: "WOOD",
    },
    TileBrush {
        raw: 21,
        label: "CAVE ROCK",
    },
    TileBrush {
        raw: 14,
        label: "ALIEN EARTH",
    },
    TileBrush {
        raw: 47,
        label: "HELL EARTH",
    },
    TileBrush {
        raw: 48,
        label: "HELL ROCK",
    },
    TileBrush {
        raw: 59,
        label: "CITY BRICK",
    },
    TileBrush {
        raw: 56,
        label: "DESERT EARTH",
    },
    TileBrush {
        raw: 61,
        label: "METAL BRIDGE",
    },
    TileBrush {
        raw: 83,
        label: "SANDBAG",
    },
    TileBrush {
        raw: 85,
        label: "METAL",
    },
    TileBrush {
        raw: 0,
        label: "ERASE (EMPTY)",
    },
];

/// Curated background `TerrainType` palette (`RAWBG`).
pub const BG_BRUSHES: &[TileBrush] = &[
    TileBrush {
        raw: 7,
        label: "BG EARTH",
    },
    TileBrush {
        raw: 9,
        label: "BG STONE",
    },
    TileBrush {
        raw: 10,
        label: "BG FACTORY",
    },
    TileBrush {
        raw: 11,
        label: "BG BUNKER",
    },
    TileBrush {
        raw: 33,
        label: "BG WOOD",
    },
    TileBrush {
        raw: 69,
        label: "BG CITY BRICK",
    },
    TileBrush {
        raw: 66,
        label: "BG DESERT",
    },
    TileBrush {
        raw: 0,
        label: "ERASE BG",
    },
];

/// Curated `DoodadType` palette covering enemies, cages, checkpoints, Satan, traps, vehicles & bosses.
pub const DOODAD_BRUSHES: &[DoodadBrush] = &[
    DoodadBrush {
        dtype: 5,
        variation: 0,
        label: "MOOK TROOPER",
    },
    DoodadBrush {
        dtype: 5,
        variation: 1,
        label: "SUICIDE MOOK",
    },
    DoodadBrush {
        dtype: 5,
        variation: 2,
        label: "BIG GUY",
    },
    DoodadBrush {
        dtype: 5,
        variation: 3,
        label: "RIOT SHIELD",
    },
    DoodadBrush {
        dtype: 5,
        variation: 4,
        label: "ATTACK DOG",
    },
    DoodadBrush {
        dtype: 5,
        variation: 5,
        label: "SCOUT MOOK",
    },
    DoodadBrush {
        dtype: 5,
        variation: 6,
        label: "BAZOOKA MOOK",
    },
    DoodadBrush {
        dtype: 1,
        variation: 0,
        label: "RESCUE CAGE",
    },
    DoodadBrush {
        dtype: 3,
        variation: 0,
        label: "CHECKPOINT",
    },
    DoodadBrush {
        dtype: 4,
        variation: 0,
        label: "SATAN (FINISH)",
    },
    DoodadBrush {
        dtype: 59,
        variation: 0,
        label: "AMMO CRATE",
    },
    DoodadBrush {
        dtype: 46,
        variation: 3,
        label: "EXPLOSIVE CRATE",
    },
    DoodadBrush {
        dtype: 26,
        variation: 0,
        label: "DOOR",
    },
    DoodadBrush {
        dtype: 10,
        variation: 0,
        label: "MOOK DOOR",
    },
    DoodadBrush {
        dtype: 21,
        variation: 0,
        label: "SPIKES TRAP",
    },
    DoodadBrush {
        dtype: 14,
        variation: 0,
        label: "TREE / PALM",
    },
    DoodadBrush {
        dtype: 7,
        variation: 0,
        label: "ROCKET TANK",
    },
    DoodadBrush {
        dtype: 9,
        variation: 0,
        label: "TERRORCOPTER",
    },
    DoodadBrush {
        dtype: 6,
        variation: 0,
        label: "ALIEN XENO",
    },
    DoodadBrush {
        dtype: 74,
        variation: 0,
        label: "HELL UNDEAD",
    },
];

/// Shared resource driving the Level Editor, Custom Campaigns menu, and ProcGen Run.
#[derive(Resource, Debug, Clone)]
pub struct EditorState {
    pub play_mode: CustomPlayMode,
    /// Working level currently open in the Level Editor (and used for `EditorPlaytest`).
    pub draft: LevelData,
    pub history: GridHistory<LevelData>,
    pub draft_name: String,
    pub tool: EditorTool,
    pub fg_brush: usize,
    pub bg_brush: usize,
    pub doodad_brush: usize,
    /// World grid cell currently targeted by mouse/keyboard cursor.
    pub cursor_cell: (i32, i32),
    /// True whenever the editor world visuals need to be rebuilt from `draft`.
    pub stage_dirty: bool,
    pub show_help: bool,
    pub status_msg: String,
    // --- ProcGen Run ---
    pub procgen_seed: u64,
    pub procgen_biome: u8,
    pub procgen_stage: u32,
    // --- Custom Campaigns browser ---
    pub custom_levels: Vec<CustomLevelEntry>,
    pub custom_loaded: bool,
    pub custom_index: usize,
    pub menu_selected: usize,
    pub menu_anim_time: f32,
}

impl Default for EditorState {
    fn default() -> Self {
        Self {
            play_mode: CustomPlayMode::Off,
            draft: generate_procgen_level(1984, 0),
            history: GridHistory::new(48),
            draft_name: "my_level".to_string(),
            tool: EditorTool::Terrain,
            fg_brush: 0,
            bg_brush: 0,
            doodad_brush: 0,
            cursor_cell: (10, 8),
            stage_dirty: true,
            show_help: true,
            status_msg: "LMB: PAINT  |  RMB: ERASE  |  [F5] PLAYTEST  |  [S] SAVE".to_string(),
            procgen_seed: 1984,
            procgen_biome: 0,
            procgen_stage: 1,
            custom_levels: Vec::new(),
            custom_loaded: false,
            custom_index: 0,
            menu_selected: 0,
            menu_anim_time: 0.0,
        }
    }
}

impl EditorState {
    pub fn is_custom_play(&self) -> bool {
        self.play_mode != CustomPlayMode::Off
    }

    pub fn stop_custom_play(&mut self) {
        self.play_mode = CustomPlayMode::Off;
    }

    pub fn current_fg(&self) -> TileBrush {
        FG_BRUSHES[self.fg_brush % FG_BRUSHES.len()]
    }

    pub fn current_bg(&self) -> TileBrush {
        BG_BRUSHES[self.bg_brush % BG_BRUSHES.len()]
    }

    pub fn current_doodad(&self) -> DoodadBrush {
        DOODAD_BRUSHES[self.doodad_brush % DOODAD_BRUSHES.len()]
    }

    pub fn active_brush_label(&self) -> &'static str {
        match self.tool {
            EditorTool::Terrain => self.current_fg().label,
            EditorTool::Backwall => self.current_bg().label,
            EditorTool::Doodad => self.current_doodad().label,
            EditorTool::Spawn => "HERO START TILE",
        }
    }

    pub fn cycle_brush(&mut self, delta: isize) {
        match self.tool {
            EditorTool::Terrain => {
                self.fg_brush = cycle_index(self.fg_brush, FG_BRUSHES.len(), delta);
            }
            EditorTool::Backwall => {
                self.bg_brush = cycle_index(self.bg_brush, BG_BRUSHES.len(), delta);
            }
            EditorTool::Doodad => {
                self.doodad_brush = cycle_index(self.doodad_brush, DOODAD_BRUSHES.len(), delta);
            }
            EditorTool::Spawn => {}
        }
    }

    /// Restores the previous editor snapshot from [`GridHistory`].
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.history.undo(self.draft.clone()) else {
            return false;
        };
        self.draft = prev;
        self.stage_dirty = true;
        true
    }

    /// Re-applies the most recently undone editor snapshot from [`GridHistory`].
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.history.redo(self.draft.clone()) else {
            return false;
        };
        self.draft = next;
        self.stage_dirty = true;
        true
    }

    pub fn refresh_custom_levels(&mut self) {
        storage::ensure_starter_custom_levels();
        self.custom_levels = storage::list_custom_levels();
        self.custom_loaded = true;
        if !self.custom_levels.is_empty() {
            self.custom_index = self.custom_index.min(self.custom_levels.len() - 1);
        } else {
            self.custom_index = 0;
        }
    }

    /// Returns the active custom / editor / procgen [`LevelData`] when `is_custom_play()` is true.
    pub fn active_level(&self) -> Option<LevelData> {
        match self.play_mode {
            CustomPlayMode::Off => None,
            CustomPlayMode::EditorPlaytest => Some(self.draft.clone()),
            CustomPlayMode::ProcGen => Some(generate_procgen_level(
                self.procgen_seed,
                self.procgen_biome,
            )),
            CustomPlayMode::CustomCampaign => self
                .custom_levels
                .get(self.custom_index)
                .and_then(|e| storage::load_custom_level(&e.path).ok())
                .or_else(|| Some(self.draft.clone())),
        }
    }
}

/// Initializes [`EditorState`] from `BF_PROCGEN=<seed>` or `BF_EDITOR=1`.
pub fn initial_editor_state() -> EditorState {
    let mut state = EditorState::default();
    if let Ok(raw) = std::env::var("BF_PROCGEN") {
        let seed = raw.trim().parse::<u64>().unwrap_or(1984);
        let biome = std::env::var("BF_BIOME")
            .ok()
            .and_then(|v| v.trim().parse::<u8>().ok())
            .map(|b| b % 7)
            .unwrap_or((seed % 7) as u8);
        state.procgen_seed = seed;
        state.procgen_biome = biome;
        state.procgen_stage = 1;
        state.draft = generate_procgen_level(seed, biome);
        state.play_mode = CustomPlayMode::ProcGen;
    }
    state
}
