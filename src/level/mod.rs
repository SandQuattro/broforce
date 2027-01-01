//! Lossless parser & campaign catalog for Broforce `.full` level files.
//!
//! Files are written by `scripts/extract_level1_prefabs.py` (`level1a.full`)
//! and `scripts/extract_campaigns.py` (`level1.full`, `level2b.full`,
//! `level2.full`) from `WM_Intro(mouse)` in `/Applications/Broforce.app`:
//! ASCII grids, raw `TerrainType` hex grids (`RAWFG` / `RAWBG`), `DoodadList`,
//! plus optional `META` and `TRIGGER` / `ACTION` records.

mod catalog;
mod parse;
#[cfg(test)]
mod tests;

pub use catalog::{
    ARCADE_LEVEL_COUNT, BOSS_RUSH_MISSIONS, BRODOWN_ARENA, BiomeTheme, CAMPAIGN_MISSIONS,
    RACE_COURSES, Territory, VERSUS_ARENAS, arcade_has_flight_before, arcade_level_file,
    arcade_territory,
};
pub use parse::{parse_level, serialize_level};

use std::path::Path;

use bevy::prelude::{Resource, Vec2};

use crate::ambush::Ambush;
use crate::bombardment::Bomb;
use crate::parallax::{TILE, VIEW_HALF_WIDTH};
use crate::scenes::{Call, Order};

/// Active single-player / co-op campaign playlist (`WorldMap`, `Arcade`, `BossRush`).
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CampaignKind {
    #[default]
    WorldMap,
    Arcade,
    BossRush,
}

impl CampaignKind {
    pub fn mission_count(self) -> usize {
        match self {
            Self::WorldMap => CAMPAIGN_MISSIONS.len(),
            Self::Arcade => ARCADE_LEVEL_COUNT,
            Self::BossRush => BOSS_RUSH_MISSIONS.len(),
        }
    }
}

/// Active campaign mission index (`0..campaign_kind.mission_count()`).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CampaignState {
    pub index: usize,
}

impl CampaignState {
    pub fn territory(self) -> Territory {
        CAMPAIGN_MISSIONS[self.index % CAMPAIGN_MISSIONS.len()].territory
    }

    pub fn territory_for(self, kind: CampaignKind) -> Territory {
        match kind {
            CampaignKind::Arcade => arcade_territory(self.index),
            CampaignKind::WorldMap | CampaignKind::BossRush => self.territory(),
        }
    }

    pub fn advance(&mut self) {
        self.index = (self.index + 1) % CAMPAIGN_MISSIONS.len();
    }
}

/// Startup [`CampaignKind`] from `BF_ARCADE` / `BF_BOSS_RUSH` (defaults to `WorldMap`).
pub fn initial_campaign_kind() -> CampaignKind {
    if std::env::var_os("BF_ARCADE").is_some() {
        CampaignKind::Arcade
    } else if std::env::var_os("BF_BOSS_RUSH").is_some() {
        CampaignKind::BossRush
    } else {
        CampaignKind::WorldMap
    }
}

/// Startup mission index from `BF_ARCADE`, `BF_BOSS_RUSH`, or `BF_LEVEL`.
pub fn initial_campaign_state() -> CampaignState {
    if let Ok(v) = std::env::var("BF_ARCADE") {
        let idx = v
            .trim()
            .parse::<usize>()
            .map(|n| n % ARCADE_LEVEL_COUNT)
            .unwrap_or(0);
        return CampaignState { index: idx };
    }
    if let Ok(v) = std::env::var("BF_BOSS_RUSH") {
        let low = v.trim().to_ascii_lowercase();
        let idx = low
            .parse::<usize>()
            .map(|n| n % BOSS_RUSH_MISSIONS.len())
            .ok()
            .or_else(|| {
                BOSS_RUSH_MISSIONS
                    .iter()
                    .position(|m| m.id == low || m.display_name.to_ascii_lowercase().contains(&low))
            })
            .unwrap_or(0);
        return CampaignState { index: idx };
    }
    let idx = std::env::var("BF_LEVEL")
        .ok()
        .and_then(|v| {
            let low = v.trim().to_ascii_lowercase();
            if let Ok(n) = low.parse::<usize>() {
                return Some(n % CAMPAIGN_MISSIONS.len());
            }
            CAMPAIGN_MISSIONS
                .iter()
                .position(|m| m.id == low || m.display_name.to_ascii_lowercase().contains(&low))
        })
        .unwrap_or(0);
    CampaignState { index: idx }
}

/// `Map.superCheckpointStartPos`: the cell of the tower where the mission starts
/// again after a failure.
#[derive(Resource, Default)]
pub struct RestartPoint(pub Option<(i32, i32)>);

pub fn load_mission_level(root: &Path, index: usize) -> LevelData {
    let mission = CAMPAIGN_MISSIONS[index % CAMPAIGN_MISSIONS.len()];
    let path = root.join(mission.file);
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_versus_arena(root: &Path, index: usize) -> LevelData {
    let arena = VERSUS_ARENAS[index % VERSUS_ARENAS.len()];
    let path = root.join(arena.file);
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_brodown_arena(root: &Path) -> LevelData {
    let path = root.join(BRODOWN_ARENA.file);
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_race_course(root: &Path, index: usize) -> LevelData {
    let course = RACE_COURSES[index % RACE_COURSES.len()];
    let path = root.join(course.file);
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_boss_rush_level(root: &Path, index: usize) -> LevelData {
    let stage = BOSS_RUSH_MISSIONS[index % BOSS_RUSH_MISSIONS.len()];
    let path = root.join(stage.file);
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_arcade_level(root: &Path, index: usize) -> LevelData {
    let path = root.join(arcade_level_file(index));
    let text = crate::assets::vfs::read_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

pub fn load_campaign_level(root: &Path, kind: CampaignKind, index: usize) -> LevelData {
    match kind {
        CampaignKind::WorldMap => load_mission_level(root, index),
        CampaignKind::Arcade => load_arcade_level(root, index),
        CampaignKind::BossRush => load_boss_rush_level(root, index),
    }
}

/// `HeroSpawnMode.Portal`.
pub const PORTAL: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelMeta {
    pub theme: u8,
    pub spawn_mode: u8,
    pub suicide_mook_prob: f32,
    pub big_mook_prob: f32,
    pub oil_barrel_prob: f32,
    pub propane_prob: f32,
    pub acid_barrel_prob: f32,
    /// `spawnAmmoCrates`.
    pub ammo_crates: bool,
    /// `WeatherType`, `AmbienceType`, and `MusicType` (`9` = `Silence`).
    pub weather: u8,
    pub ambience: u8,
    pub music: u8,
    /// `bloomEffectM` and `bloomThresholdM`; `None` without `bloomEffect`.
    pub bloom: Option<(f32, f32)>,
    /// `MapData.onlyTriggersCanWinLevel`: boarding a helicopter flies away
    /// without finishing the level (e.g. fake extraction in `Satan Run`).
    pub only_triggers_win: bool,
    /// `MapData.forcedBros`: fixed hero roster when non-empty (e.g. `[0, 2, 1, 5]`
    /// in `WM_Whitehouse`).
    pub forced_bros_buf: [u8; 8],
    pub forced_bros_len: u8,
}

impl LevelMeta {
    pub fn forced_bros(&self) -> &[u8] {
        &self.forced_bros_buf[..self.forced_bros_len as usize]
    }
}

impl Default for LevelMeta {
    fn default() -> Self {
        Self {
            theme: 0,
            spawn_mode: 0,
            suicide_mook_prob: 0.0,
            big_mook_prob: 0.0,
            oil_barrel_prob: 0.5,
            propane_prob: 0.0,
            acid_barrel_prob: 0.0,
            ammo_crates: false,
            weather: 0,
            ambience: 0,
            music: 0,
            bloom: None,
            only_triggers_win: false,
            forced_bros_buf: [0; 8],
            forced_bros_len: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerKind {
    Area,
    OnScreen,
    Time,
    /// `TriggerType.Entity`: fires when any of the tagged doodads at these
    /// cells dies or is destroyed (`Trigger.cs:96-123`).
    Entity(Vec<(i32, i32)>),
    /// `AltarBase.triggerInfo`: fires when the `BloodAltar` at `(col, row)`
    /// completes its blood ritual (`AltarBase.Trigger`).
    Altar((i32, i32)),
    /// `TriggerType.CheckTerrain`: fires when any cell in `bottom_left..=upper_right`
    /// flips solid state from its initial value (`is_terrain_empty`: solid -> empty;
    /// `!is_terrain_empty`: empty -> solid).
    CheckTerrain {
        is_terrain_empty: bool,
    },
    /// `TriggerType.Variable`: fires when `TriggerManager.triggerVariables[name]`
    /// meets `value` (`>=` when `!smaller`, `<=` when `smaller`; or when unset
    /// and `!smaller && value < 0.0`).
    Variable {
        name: String,
        value: f32,
        smaller: bool,
    },
    /// `TriggerType.EnemyDeath`: fires every `frequency` enemy deaths
    /// (`Trigger.EvaluateEnemyDeathEvent`, `Trigger.cs:187-206`;
    /// `frequency <= 0` fires on every enemy death).
    EnemyDeath {
        frequency: i32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerActionDef {
    Collapse {
        delay: f32,
        col: i32,
        row: i32,
    },
    Explosion {
        delay: f32,
        col: i32,
        row: i32,
        damage: i32,
    },
    SpawnMooks {
        delay: f32,
        col: i32,
        row: i32,
        mooks: u32,
        suicide_mooks: u32,
        parachute: bool,
        x_range: f32,
        y_range: f32,
        /// They know where the hero is.
        alert: bool,
        /// A truck comes instead of them.
        truck: bool,
        /// `SpawnMooksActionInfo.spawnUndead`: summons undead via `WarlockPortalController`.
        undead: bool,
        /// `SpawnMooksActionInfo.spawnBoomer`: summons a `MookHellBoomer` via `WarlockPortalLarge`.
        boomer: bool,
        /// `SpawnMooksActionInfo.spawnSatan`: spawns `PureEvil` (`ZSatan`) at `(col, row)`.
        satan: bool,
    },
    Ambush(Ambush),
    Bombardment {
        delay: f32,
        col: i32,
        row: i32,
        /// It falls again and again.
        repeat: bool,
        bomb: Bomb,
    },
    CameraMove {
        delay: f32,
        /// `holdPlayersInCutscene`: the heroes neither move nor get hurt.
        hold: bool,
        /// Height of the black bars, 0 removes them; `None` leaves them alone.
        letterbox: Option<f32>,
        /// `lockZoomLevel`: the last zoom stays after the move.
        lock_zoom: bool,
        /// `lockXPosition`: the camera then follows the hero only up and down.
        lock_x: bool,
        /// `lockYPosition`: the camera keeps its vertical position after the move.
        lock_y: bool,
        legs: Vec<CameraLeg>,
    },
    /// `LevelEventActionType.SetCameraZoom`.
    CameraZoom {
        delay: f32,
        zoom: f32,
        seconds: f32,
    },
    /// `LevelEventActionType.TimeSlowdown` (9): `TimeController.StopTime(duration, scale)`.
    TimeSlowdown {
        delay: f32,
        scale: f32,
        duration: f32,
    },
    LevelEvent {
        delay: f32,
        action_type: i32,
        /// `CutsceneName`, or the index of the trigger to deactivate.
        cutscene: i32,
    },
    /// `WeatherAction`: numbers of `WeatherType`, `RainType`, `AmbienceType`.
    Weather {
        delay: f32,
        weather: u8,
        rain: u8,
        ambience: u8,
    },
    /// `LevelEventActionType.ChangeImageEffectsIntensity`.
    Bloom {
        delay: f32,
        intensity: f32,
        threshold: f32,
    },
    /// `SpawnBlockAction` of a cage: it comes on a parachute.
    Cage {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `SpawnBlockAction` / `AirdropTriggerDoodad` of an ammo crate on a parachute.
    AmmoCrate {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `CharacterAction`: the hero goes there by himself, `seconds` at most.
    Walk {
        delay: f32,
        col: i32,
        row: i32,
        seconds: f32,
    },
    /// `BroChangeAction`: lives added to the hero.
    Lives {
        delay: f32,
        count: u32,
    },
    /// `BroChangeAction`: sets special ammo count (`HeroController.SetSpecialAmmo`).
    Specials {
        delay: f32,
        count: u32,
    },
    /// `CharacterAction`: what the unit of the cell does in a scene.
    Orders {
        delay: f32,
        cell: (i32, i32),
        orders: Vec<Order>,
    },
    /// `ExecuteFunctionAction` for the object of the cell.
    Call {
        delay: f32,
        cell: (i32, i32),
        function: Call,
    },
    /// `LevelEventActionType.CallHelicopter`: summons extraction over `(col, row)`.
    CallHelicopter {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `LevelEventActionType.CallFakeHelicopter` (20): summons `HelicopterFake` over `(col, row)`.
    CallFakeHelicopter {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `LevelEventActionType.CallHellPortal` (19): spawns `HeroLevelExitPortal`
    /// offset by `PLACE` from `(col, row)`.
    CallHellPortal {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `LevelEventActionType.DamageUnit` (23): deals `damage` bullet damage to
    /// the tagged actor placed at `cell`.
    DamageUnit {
        delay: f32,
        cell: (i32, i32),
        damage: i32,
    },
    /// `SpawnResourceAction`: spawns an alien unit at `(col, row)` with `Role((col, row))`.
    SpawnAlien {
        delay: f32,
        col: i32,
        row: i32,
        kind: u8,
    },
    /// `SpawnResourceAction` for `Boss/Boss_Tank` (GR666 / Swiss Army Tank).
    SpawnBossTank {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `VariableAction`: 0 = Increment, 1 = Decrement, 2 = Set,
    /// 3 = IncrementOverTime, 4 = DecrementOverTime.
    Variable {
        delay: f32,
        manipulation: u8,
        amount: f32,
        name: String,
    },
    /// `LevelEventActionType.TextDisplayContinuous` (16): continuously formats
    /// `template` (substituting `%var`) onto `TopTextDisplay` until stopped.
    TextDisplayContinuous {
        delay: f32,
        action_name: String,
        display_decimals: bool,
        template: String,
    },
    /// `LevelEventActionType.StopTriggerAction` (15): stops active named action.
    StopTriggerAction {
        delay: f32,
        action_name: String,
    },
    /// `LevelEventActionType.CallLaserBeam` (21): spawns `BossLaserBeam` from
    /// `(col, row)` tracking the extraction helicopter or aimed at `(col2, row2)`.
    CallLaserBeam {
        delay: f32,
        col: i32,
        row: i32,
        col2: i32,
        row2: i32,
        target_heli: bool,
    },
    /// `ExecuteFunctionAction` with `callFunctionOnBros = true`.
    CallBros {
        delay: f32,
        function: BroCall,
    },
    /// `SandwormCallAction` (`CallSandwormDoodad`): repositions and restarts
    /// an available `AlienGiantSandWorm` at `(col, row)` with `direction` (`4` = Left, `5` = Right).
    CallSandworm {
        delay: f32,
        col: i32,
        row: i32,
        direction: i32,
    },
    /// `LevelEventActionType.TeleportBros (25)`: warps all active heroes to `(col, row)`
    /// and snaps the camera to that cell.
    TeleportBros {
        delay: f32,
        col: i32,
        row: i32,
    },
    /// `LevelEventActionType.CameraShake (35)`: `SortOfFollow.Shake(amount, speed)`.
    CameraShake {
        delay: f32,
        amount: f32,
        speed: f32,
    },
}

/// `ExecuteFunctionAction` methods invoked on all active heroes (`callFunctionOnBros`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroCall {
    /// `TestVanDammeAnim.SetImmuneToOutOfBounds`: suppresses bottom-of-level pit death.
    SetImmuneToOutOfBounds,
    /// `TestVanDammeAnim.Stun()`: briefly stops and stuns the hero (0.33 s).
    Stun,
}

impl BroCall {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "SetImmuneToOutOfBounds" => Some(Self::SetImmuneToOutOfBounds),
            "Stun" => Some(Self::Stun),
            _ => None,
        }
    }
}

/// One target of a `CameraMove`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraLeg {
    pub col: i32,
    pub row: i32,
    pub seconds: f32,
    /// Size of the view at the target, 1 = normal, smaller = closer.
    pub zoom: f32,
}

impl TriggerActionDef {
    pub fn delay(&self) -> f32 {
        match *self {
            Self::Collapse { delay, .. }
            | Self::Explosion { delay, .. }
            | Self::SpawnMooks { delay, .. }
            | Self::Bombardment { delay, .. }
            | Self::CameraMove { delay, .. }
            | Self::CameraZoom { delay, .. }
            | Self::TimeSlowdown { delay, .. }
            | Self::LevelEvent { delay, .. }
            | Self::Weather { delay, .. }
            | Self::Bloom { delay, .. }
            | Self::Cage { delay, .. }
            | Self::AmmoCrate { delay, .. }
            | Self::Walk { delay, .. }
            | Self::Lives { delay, .. }
            | Self::Specials { delay, .. }
            | Self::Orders { delay, .. }
            | Self::Call { delay, .. }
            | Self::CallHelicopter { delay, .. }
            | Self::CallFakeHelicopter { delay, .. }
            | Self::CallHellPortal { delay, .. }
            | Self::DamageUnit { delay, .. }
            | Self::SpawnAlien { delay, .. }
            | Self::SpawnBossTank { delay, .. }
            | Self::Variable { delay, .. }
            | Self::TextDisplayContinuous { delay, .. }
            | Self::StopTriggerAction { delay, .. }
            | Self::CallLaserBeam { delay, .. }
            | Self::CallBros { delay, .. }
            | Self::CallSandworm { delay, .. }
            | Self::TeleportBros { delay, .. }
            | Self::CameraShake { delay, .. } => delay,
            Self::Ambush(ambush) => ambush.delay,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TriggerDef {
    pub kind: TriggerKind,
    pub bottom_left: (i32, i32),
    pub upper_right: (i32, i32),
    pub only_once: bool,
    /// `useDefaultBrotality`: enemies come only to a brutal hero.
    pub needs_brotality: bool,
    /// `TriggerInfo.startEnabled`: when `false`, dormant until activated by
    /// `LevelEventActionType.ActivateTrigger (4)`.
    pub start_enabled: bool,
    pub actions: Vec<TriggerActionDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doodad {
    pub x: i32,
    pub y: i32,
    pub dtype: u16,
    pub variation: i32,
}

impl Doodad {
    /// Picks a prefab variant like `Map.PlaceDoodad`: an explicit variation is
    /// used when in range, otherwise a deterministic per-cell stand-in for the
    /// original's `UnityEngine.Random.Range` is chosen.
    pub fn variant_index(&self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        if self.variation >= 0 && (self.variation as usize) < len {
            return self.variation as usize;
        }
        let mut h = (self.x as u32).wrapping_mul(374_761_393)
            ^ (self.y as u32).wrapping_mul(668_265_263)
            ^ (self.dtype as u32).wrapping_mul(2_246_822_519);
        h ^= h >> 13;
        h = h.wrapping_mul(1_274_126_177);
        h ^= h >> 16;
        (h as usize) % len
    }
}

#[derive(Debug, Clone, Default, Resource)]
#[allow(dead_code)] // ASCII grids and backwall types are used by later terrain steps
pub struct LevelData {
    pub width: usize,
    pub height: usize,
    pub spawn_tile: (usize, usize),
    pub meta: LevelMeta,
    pub fg_lines: Vec<String>,
    pub bg_lines: Vec<String>,
    /// Raw `TerrainType` foreground grid, indexed `[y][x]` with `y = 0` at the bottom.
    pub raw_terrain: Vec<Vec<u8>>,
    /// Raw `TerrainType` background grid, indexed `[y][x]` with `y = 0` at the bottom.
    pub raw_back: Vec<Vec<u8>>,
    pub doodads: Vec<Doodad>,
    pub triggers: Vec<TriggerDef>,
    /// `Map.superCheckpointStartPos`, and the first column that is there then.
    pub start: Option<(i32, i32)>,
    pub first_col: usize,
}

impl LevelData {
    /// `Map.SetStartFromHorizontalSuperCheckPoint` and `Map.PlaceDoodad`.
    pub fn start_from(&mut self, tower: (i32, i32)) {
        const HELICOPTER: u8 = 2;
        /// `DoodadType` of the pictures behind the level and of the ziplines.
        const EVERYWHERE: [u16; 18] = [
            15, 16, 17, 18, 41, 43, 60, 61, 62, 79, 80, 81, 83, 87, 91, 95, 96, 102,
        ];
        let first = (tower.0 - 6).max(0);
        self.first_col = first as usize;
        self.start = Some(tower);
        self.meta.spawn_mode = HELICOPTER;
        for row in self.raw_terrain.iter_mut().chain(&mut self.raw_back) {
            row[..first as usize].fill(0);
        }
        self.doodads
            .retain(|d| d.x >= first || EVERYWHERE.contains(&d.dtype));
    }

    pub fn biome_theme(&self) -> BiomeTheme {
        BiomeTheme::from_raw(self.meta.theme)
    }

    pub fn has_alien_content(&self) -> bool {
        self.doodads.iter().any(|d| matches!(d.dtype, 6 | 44 | 45))
            || self
                .raw_terrain
                .iter()
                .any(|row| row.iter().any(|&v| matches!(v, 14 | 26 | 36 | 37 | 42)))
    }

    /// The first of `Map.spawnPoints`.
    pub fn spawn_point(&self) -> Option<Vec2> {
        const SPAWN_POINT: u16 = 35;
        let point = self.doodads.iter().find(|d| d.dtype == SPAWN_POINT)?;
        Some(Vec2::new(point.x as f32, point.y as f32) * TILE)
    }

    /// All `Map.spawnPoints` (`DoodadType.SpawnPoint = 35`) in world feet coordinates.
    pub fn spawn_points(&self) -> Vec<Vec2> {
        const SPAWN_POINT: u16 = 35;
        let pts: Vec<Vec2> = self
            .doodads
            .iter()
            .filter(|d| d.dtype == SPAWN_POINT)
            .map(|d| Vec2::new(d.x as f32, d.y as f32) * TILE)
            .collect();
        if pts.is_empty() {
            vec![Vec2::new(self.spawn_tile.0 as f32, self.spawn_tile.1 as f32) * TILE]
        } else {
            pts
        }
    }

    /// `Map.FindStartLocation`, or the spawn point if nobody brings the hero
    /// (`Player.WorkOutSpawnScenario`). The truck stops at `x = 80` at the height of
    /// the first column: the top of its highest block with air above it.
    pub fn start_location(&self) -> Vec2 {
        const AUTO: u8 = 0;
        const HELICOPTER: u8 = 2;
        if let Some((col, row)) = self.start {
            return Vec2::new(col as f32, row as f32) * TILE;
        }
        if matches!(self.meta.spawn_mode, AUTO | HELICOPTER | PORTAL)
            && let Some(point) = self.spawn_point()
        {
            return point;
        }
        let mut saw_air = false;
        let ground = (0..self.height).rev().find(|&row| {
            let is_air = self.raw_terrain[row][0] == 0;
            saw_air |= is_air;
            saw_air && !is_air
        });
        Vec2::new(80.0, ground.unwrap_or(0) as f32 * TILE + TILE * 0.5)
    }

    /// Initial camera center derived from the level's start location & world bounds.
    pub fn initial_camera(&self) -> Vec2 {
        let world_w = self.width as f32 * TILE;
        let world_h = self.height as f32 * TILE;
        let start = self.start_location();
        let min_x = VIEW_HALF_WIDTH.min(world_w * 0.5) + self.first_col as f32 * TILE;
        let max_x = (world_w - VIEW_HALF_WIDTH).max(min_x);
        let cx = start.x.clamp(min_x, max_x);
        let min_y = 130.0_f32.min(world_h * 0.5);
        let max_y = (world_h - 130.0).max(min_y);
        Vec2::new(cx, start.y.clamp(min_y, max_y))
    }
}

const DEFAULT_SPAWN: (usize, usize) = (6, 11);
