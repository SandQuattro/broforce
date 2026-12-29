//! Lossless parser & campaign catalog for Broforce `.full` level files.
//!
//! Files are written by `scripts/extract_level1_prefabs.py` (`level1a.full`)
//! and `scripts/extract_campaigns.py` (`level1.full`, `level2b.full`,
//! `level2.full`) from `WM_Intro(mouse)` in `/Applications/Broforce.app`:
//! ASCII grids, raw `TerrainType` hex grids (`RAWFG` / `RAWBG`), `DoodadList`,
//! plus optional `META` and `TRIGGER` / `ACTION` records.

use std::path::Path;

use bevy::prelude::{Resource, Vec2};

use crate::ambush::Ambush;
use crate::bombardment::Bomb;
use crate::parallax::{TILE, VIEW_HALF_WIDTH};
use crate::scenes::{Call, Order};
use crate::weather::Sky;

#[derive(Debug, Clone, Copy)]
pub struct CampaignMission {
    pub id: &'static str,
    pub display_name: &'static str,
    pub file: &'static str,
    pub territory: Territory,
}

/// `WorldTerritory3D`: a campaign on the map of the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Territory {
    Vietnam,
    Cambodia,
    Indonesia,
    HongKong,
    SouthKorea,
    India,
    America,
    Panama,
    Congo,
    Amazon,
    Ukraine,
}

impl Territory {
    /// `properties.theme`.
    pub fn theme(self) -> BiomeTheme {
        match self {
            Self::HongKong | Self::SouthKorea => BiomeTheme::City,
            Self::India => BiomeTheme::BurningJungle,
            Self::America => BiomeTheme::Hell,
            Self::Ukraine => BiomeTheme::Forest,
            _ => BiomeTheme::Jungle,
        }
    }

    /// `weatherType`.
    pub fn sky(self) -> Sky {
        match self {
            Self::India => Sky::Burning,
            Self::America => Sky::Overcast,
            _ => Sky::Day,
        }
    }
}

/// Ordered Jungle campaign missions (`WM_Intro(mouse)` + `WM_Mission1(mouse)`).
pub const CAMPAIGN_MISSIONS: &[CampaignMission] = &[
    CampaignMission {
        id: "level1a",
        display_name: "1. JUNGLE INSERTION",
        file: "levels/level1a.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level1",
        display_name: "2. BURNING BRIDGE",
        file: "levels/level1.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level2b",
        display_name: "3. HIGHLAND AMBUSH",
        file: "levels/level2b.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level2",
        display_name: "4. FORTRESS SUMMIT",
        file: "levels/level2.full",
        territory: Territory::Vietnam,
    },
    CampaignMission {
        id: "level3b",
        display_name: "5. OUTPOST ASSAULT",
        file: "levels/level3b.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_suicide",
        display_name: "6. BOMBER VALLEY",
        file: "levels/level_suicide.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_trucks",
        display_name: "7. CONVOY RUN",
        file: "levels/level_trucks.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_kopterboss",
        display_name: "8. TERRORCOPTER BOSS",
        file: "levels/level_kopterboss.full",
        territory: Territory::Cambodia,
    },
    CampaignMission {
        id: "level_dogs",
        display_name: "9. DOG KENNELS",
        file: "levels/level_dogs.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_propane",
        display_name: "10. PROPANE GAUNTLET",
        file: "levels/level_propane.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_scout",
        display_name: "11. SCOUT & TANK",
        file: "levels/level_scout.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_mooklauncher",
        display_name: "12. MOOK LAUNCHER",
        file: "levels/level_mooklauncher.full",
        territory: Territory::Indonesia,
    },
    CampaignMission {
        id: "level_city1",
        display_name: "13. CITY ASSAULT",
        file: "levels/level_city1.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_burning1",
        display_name: "14. BURNING JUNGLE",
        file: "levels/level_burning1.full",
        territory: Territory::India,
    },
    CampaignMission {
        id: "level_hell1",
        display_name: "15. GATES OF HELL",
        file: "levels/level_hell1.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_alien1",
        display_name: "16. ALIEN HIVE",
        file: "levels/level_alien1.full",
        territory: Territory::Amazon,
    },
    CampaignMission {
        id: "level_hell_portal",
        display_name: "17. HELL PORTAL",
        file: "levels/level_hell_portal.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_sandworm",
        display_name: "18. SANDWORM BOSS",
        file: "levels/level_sandworm.full",
        territory: Territory::Panama,
    },
    CampaignMission {
        id: "level_mammoth",
        display_name: "19. MECH & MAMMOTH",
        file: "levels/level_mammoth.full",
        territory: Territory::India,
    },
    CampaignMission {
        id: "level_turrets",
        display_name: "20. TURRET FORTRESS",
        file: "levels/level_turrets.full",
        territory: Territory::Ukraine,
    },
    CampaignMission {
        id: "level_skyfortress",
        display_name: "21. SKY FORTRESS BOSS",
        file: "levels/level_skyfortress.full",
        territory: Territory::SouthKorea,
    },
    CampaignMission {
        id: "level_alienqueen",
        display_name: "22. ALIEN QUEEN BOSS",
        file: "levels/level_alienqueen.full",
        territory: Territory::Congo,
    },
    CampaignMission {
        id: "level_beefysatan",
        display_name: "23. SATAN TRUE FORM",
        file: "levels/level_beefysatan.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_megasatan",
        display_name: "24. MEGA SATAN FINAL",
        file: "levels/level_megasatan.full",
        territory: Territory::America,
    },
    CampaignMission {
        id: "level_goliath",
        display_name: "25. GOLIATH TERRORBOT",
        file: "levels/level_goliath.full",
        territory: Territory::Ukraine,
    },
    CampaignMission {
        id: "level_grenadier",
        display_name: "26. GRENADIER INTRO",
        file: "levels/level_grenadier.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_city_demo",
        display_name: "27. CITY DEMO",
        file: "levels/level_city_demo.full",
        territory: Territory::HongKong,
    },
    CampaignMission {
        id: "level_city_ziplines",
        display_name: "28. CITY ZIPLINES",
        file: "levels/level_city_ziplines.full",
        territory: Territory::HongKong,
    },
];

/// Original `LevelTheme` (`LevelTheme.cs`) biome palette selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BiomeTheme {
    #[default]
    Jungle,
    City,
    BurningJungle,
    Forest,
    Hell,
}

impl BiomeTheme {
    pub fn from_raw(theme: u8) -> Self {
        match theme {
            1 | 5 => Self::City,
            2 | 6 => Self::BurningJungle,
            3 => Self::Forest,
            4 => Self::Hell,
            _ => Self::Jungle,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Jungle => "jungle",
            Self::City => "city",
            Self::BurningJungle => "burning_jungle",
            Self::Forest => "forest",
            Self::Hell => "hell",
        }
    }
}

/// Active campaign mission index (`0..CAMPAIGN_MISSIONS.len()`).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct CampaignState {
    pub index: usize,
}

impl CampaignState {
    pub fn territory(self) -> Territory {
        CAMPAIGN_MISSIONS[self.index % CAMPAIGN_MISSIONS.len()].territory
    }

    pub fn advance(&mut self) {
        self.index = (self.index + 1) % CAMPAIGN_MISSIONS.len();
    }
}

/// Startup mission index from `BF_LEVEL` (`0..3` or slug like `level1`, `level2b`, `level2`).
pub fn initial_campaign_state() -> CampaignState {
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
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    parse_level(&text).unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerKind {
    Area,
    OnScreen,
    Time,
    /// The end of the unit in the cell.
    Entity,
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
        legs: Vec<CameraLeg>,
    },
    /// `LevelEventActionType.SetCameraZoom`.
    CameraZoom {
        delay: f32,
        zoom: f32,
        seconds: f32,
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
            | Self::LevelEvent { delay, .. }
            | Self::Weather { delay, .. }
            | Self::Bloom { delay, .. }
            | Self::Cage { delay, .. }
            | Self::Walk { delay, .. }
            | Self::Lives { delay, .. }
            | Self::Orders { delay, .. }
            | Self::Call { delay, .. } => delay,
            Self::Ambush(_) => 0.0,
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
        const EVERYWHERE: [u16; 17] = [
            15, 16, 17, 18, 41, 43, 60, 61, 62, 79, 80, 81, 83, 87, 91, 95, 96,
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

fn parse_hex_grid(
    lines: &mut std::str::Lines<'_>,
    width: usize,
    height: usize,
    marker: &str,
) -> Result<Vec<Vec<u8>>, String> {
    match lines.next() {
        Some(l) if l == marker => {}
        other => return Err(format!("expected {marker}, got {other:?}")),
    }
    let mut top_down: Vec<Vec<u8>> = Vec::with_capacity(height);
    for _ in 0..height {
        let row = lines
            .next()
            .ok_or_else(|| format!("unexpected end of {marker}"))?;
        if row.len() != width * 2 {
            return Err(format!("{marker} row has bad width: {row:?}"));
        }
        let mut parsed = Vec::with_capacity(width);
        for pair in row.as_bytes().chunks(2) {
            let text = std::str::from_utf8(pair).map_err(|_| "bad hex pair")?;
            parsed.push(u8::from_str_radix(text, 16).map_err(|_| format!("bad hex {text:?}"))?);
        }
        top_down.push(parsed);
    }
    // The file stores rows top-to-bottom; expose y = 0 at the bottom (map row 0).
    top_down.reverse();
    Ok(top_down)
}

fn cell_of<'a>(parts: &mut impl Iterator<Item = &'a str>) -> (i32, i32) {
    let mut next = || parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (next(), next())
}

pub fn parse_level(text: &str) -> Result<LevelData, String> {
    let mut lines = text.lines();
    let header = lines.next().ok_or("missing size header")?;
    let mut hp = header.split_whitespace();
    let width: usize = hp
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("bad level width in {header:?}"))?;
    let height: usize = hp
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("bad level height in {header:?}"))?;
    if width == 0 || height == 0 {
        return Err("empty level".to_string());
    }

    let mut spawn_tile = DEFAULT_SPAWN;
    let mut peeked: Option<&str> = None;
    let first = lines.next().ok_or("unexpected end after header")?;
    if let Some(rest) = first.strip_prefix("SPAWN ") {
        let mut sp = rest.split_whitespace();
        let sx: usize = sp
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad SPAWN x")?;
        let sy: usize = sp
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad SPAWN y")?;
        spawn_tile = (sx.min(width - 1), sy.min(height - 1));
    } else {
        peeked = Some(first);
    }

    let take_grid_row = |peeked: &mut Option<&str>, lines: &mut std::str::Lines<'_>| {
        peeked
            .take()
            .map(str::to_string)
            .or_else(|| lines.next().map(str::to_string))
            .ok_or_else(|| "unexpected end of level grid".to_string())
    };

    let mut fg_lines = Vec::with_capacity(height);
    for _ in 0..height {
        let row = take_grid_row(&mut peeked, &mut lines)?;
        if row.chars().count() != width {
            return Err(format!("foreground row has bad width: {row:?}"));
        }
        fg_lines.push(row);
    }
    let mut bg_lines = Vec::with_capacity(height);
    for _ in 0..height {
        let row = take_grid_row(&mut peeked, &mut lines)?;
        if row.chars().count() != width {
            return Err(format!("background row has bad width: {row:?}"));
        }
        bg_lines.push(row);
    }

    let raw_terrain = parse_hex_grid(&mut lines, width, height, "RAWFG")?;
    let raw_back = parse_hex_grid(&mut lines, width, height, "RAWBG")?;

    let mut meta = LevelMeta::default();
    let mut doodads = Vec::new();
    let mut triggers: Vec<TriggerDef> = Vec::new();
    for line in lines {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("META") => {
                for kv in parts {
                    if let Some((k, v)) = kv.split_once('=') {
                        match k {
                            "theme" => {
                                if let Ok(n) = v.parse() {
                                    meta.theme = n;
                                }
                            }
                            "spawn_mode" => {
                                if let Ok(n) = v.parse() {
                                    meta.spawn_mode = n;
                                }
                            }
                            "suicide_mook" => {
                                if let Ok(n) = v.parse() {
                                    meta.suicide_mook_prob = n;
                                }
                            }
                            "big_mook" => {
                                if let Ok(n) = v.parse() {
                                    meta.big_mook_prob = n;
                                }
                            }
                            "oil" => {
                                if let Ok(n) = v.parse() {
                                    meta.oil_barrel_prob = n;
                                }
                            }
                            "propane" => {
                                if let Ok(n) = v.parse() {
                                    meta.propane_prob = n;
                                }
                            }
                            "acid" => {
                                if let Ok(n) = v.parse() {
                                    meta.acid_barrel_prob = n;
                                }
                            }
                            "ammo_crates" => meta.ammo_crates = v == "1",
                            "weather" => meta.weather = v.parse().unwrap_or(0),
                            "ambience" => meta.ambience = v.parse().unwrap_or(0),
                            "music" => meta.music = v.parse().unwrap_or(0),
                            "bloom" => {
                                meta.bloom = v
                                    .split_once(',')
                                    .and_then(|(i, t)| Some((i.parse().ok()?, t.parse().ok()?)));
                            }
                            _ => {}
                        }
                    }
                }
            }
            Some("DOODAD") => {
                let x: i32 = parts
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("bad doodad x")?;
                let y: i32 = parts
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("bad doodad y")?;
                let dtype: u16 = parts
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("bad doodad type")?;
                let variation: i32 = parts
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("bad doodad variation")?;
                doodads.push(Doodad {
                    x,
                    y,
                    dtype,
                    variation,
                });
            }
            Some("TRIGGER") => {
                let kind = match parts.next() {
                    Some("Area") => TriggerKind::Area,
                    Some("OnScreen") => TriggerKind::OnScreen,
                    Some("Time") => TriggerKind::Time,
                    Some("Entity") => TriggerKind::Entity,
                    _ => continue,
                };
                let (Some(bl_c), Some(bl_r), Some(ur_c), Some(ur_r), Some(once)) = (
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse::<u8>().ok()),
                ) else {
                    continue;
                };
                triggers.push(TriggerDef {
                    kind,
                    bottom_left: (bl_c, bl_r),
                    upper_right: (ur_c, ur_r),
                    only_once: once != 0,
                    needs_brotality: parts.next() == Some("1"),
                    actions: Vec::new(),
                });
            }
            Some("ACTION") => {
                let Some(last) = triggers.last_mut() else {
                    continue;
                };
                let act_name = parts.next().unwrap_or("");
                let delay: f32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let action = match act_name {
                    "Collapse" => Some(TriggerActionDef::Collapse {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Explosion" => Some(TriggerActionDef::Explosion {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        damage: parts.next().and_then(|v| v.parse().ok()).unwrap_or(30),
                    }),
                    "SpawnMooks" => Some(TriggerActionDef::SpawnMooks {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        mooks: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        suicide_mooks: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        parachute: parts.next().and_then(|v| v.parse::<u8>().ok()).unwrap_or(0)
                            != 0,
                        x_range: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                        y_range: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                        alert: parts.next() == Some("1"),
                        truck: parts.next() == Some("1"),
                    }),
                    "Bombardment" => Some(TriggerActionDef::Bombardment {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        repeat: parts.next() == Some("1"),
                        bomb: match parts.next() {
                            Some("1") => Bomb::Fire,
                            Some("2") => Bomb::FireFromAbove,
                            _ => Bomb::Shell,
                        },
                    }),
                    "CameraMove" => {
                        let mut first = CameraLeg {
                            col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                            row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                            zoom: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                            seconds: 0.0,
                        };
                        first.seconds = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.5);
                        let hold = parts.next() == Some("1");
                        let letterbox = parts.next().and_then(|v| v.parse().ok());
                        let mut legs = vec![first];
                        // The further targets end at the word `zooms`.
                        legs.extend(std::iter::from_fn(|| {
                            Some(CameraLeg {
                                col: parts.next()?.parse().ok()?,
                                row: parts.next()?.parse().ok()?,
                                seconds: parts.next()?.parse().ok()?,
                                zoom: first.zoom,
                            })
                        }));
                        let lock_zoom = parts.next() == Some("1");
                        let mut lock_x = false;
                        let mut rest = legs[1..].iter_mut();
                        for word in parts {
                            if word == "lock_x" {
                                lock_x = true;
                            } else if let Some(leg) = rest.next() {
                                leg.zoom = word.parse().unwrap_or(leg.zoom);
                            }
                        }
                        Some(TriggerActionDef::CameraMove {
                            delay,
                            hold,
                            letterbox,
                            lock_zoom,
                            lock_x,
                            legs,
                        })
                    }
                    "CameraZoom" => Some(TriggerActionDef::CameraZoom {
                        delay,
                        zoom: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        seconds: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                    }),
                    "LevelEvent" => Some(TriggerActionDef::LevelEvent {
                        delay,
                        action_type: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        cutscene: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Weather" => Some(TriggerActionDef::Weather {
                        delay,
                        weather: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        rain: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        ambience: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Bloom" => Some(TriggerActionDef::Bloom {
                        delay,
                        intensity: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        threshold: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                    }),
                    "Cage" => Some(TriggerActionDef::Cage {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Walk" => Some(TriggerActionDef::Walk {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        seconds: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                    }),
                    "Lives" => Some(TriggerActionDef::Lives {
                        delay,
                        count: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Orders" => Some(TriggerActionDef::Orders {
                        delay,
                        cell: cell_of(&mut parts),
                        orders: parts.filter_map(Order::parse).collect(),
                    }),
                    "Call" => {
                        let cell = cell_of(&mut parts);
                        let function = parts.next().and_then(Call::parse);
                        function.map(|function| TriggerActionDef::Call {
                            delay,
                            cell,
                            function,
                        })
                    }
                    _ => None,
                };
                if let Some(a) = action {
                    last.actions.push(a);
                }
            }
            _ => {}
        }
    }

    triggers.extend(doodads.iter().filter_map(Ambush::trigger));
    Ok(LevelData {
        width,
        height,
        spawn_tile,
        meta,
        fg_lines,
        bg_lines,
        raw_terrain,
        raw_back,
        doodads,
        triggers,
        start: None,
        first_col: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(line: &str) -> TriggerActionDef {
        let text =
            format!("1 1\nSPAWN 0 0\n.\n.\nRAWFG\n00\nRAWBG\n00\nTRIGGER Area 0 0 0 0 1\n{line}\n");
        parse_level(&text).unwrap().triggers[0].actions[0].clone()
    }

    /// `WorldTerritory3D.properties` against the levels of its campaign.
    #[test]
    fn a_territory_looks_like_its_levels() {
        let root = crate::assets::local_assets_dir();
        let others = CAMPAIGN_MISSIONS
            .iter()
            .enumerate()
            .filter(|(index, mission)| {
                load_mission_level(&root, *index).biome_theme() != mission.territory.theme()
            });
        let others: Vec<_> = others.map(|(_, mission)| mission.id).collect();
        // The Amazon is a jungle on the map and a forest in its levels.
        assert_eq!(others, ["level_alien1"]);
    }

    #[test]
    fn an_event_gives_orders_to_a_unit_or_calls_a_function_of_it() {
        let orders = "wait:2.5 fire:3.0 move:44,12 face:26,2.0 alert panic:1.0 idle";
        let expected = TriggerActionDef::Orders {
            delay: 0.5,
            cell: (45, 13),
            orders: vec![
                Order::Wait(2.5),
                Order::Fire(3.0),
                Order::Move((44, 12)),
                Order::Face(26, 2.0),
                Order::Alert,
                Order::Panic(1.0),
                Order::Idle,
            ],
        };
        assert_eq!(
            action(&format!("ACTION Orders 0.5 45 13 {orders}")),
            expected
        );
        for (name, function) in [("GoUp", Call::GoUp), ("DestroyUnit", Call::DestroyUnit)] {
            let expected = TriggerActionDef::Call {
                delay: 9.3,
                cell: (48, 12),
                function,
            };
            assert_eq!(action(&format!("ACTION Call 9.3 48 12 {name}")), expected);
        }
    }

    #[test]
    fn a_spawn_event_brings_alerted_enemies_or_a_truck() {
        for (line, flags) in [
            ("ACTION SpawnMooks 0.0 60 18 0 2 0 16 0 1 0", (true, false)),
            ("ACTION SpawnMooks 0.0 57 18 1 0 0 16 0 0 1", (false, true)),
        ] {
            let TriggerActionDef::SpawnMooks { alert, truck, .. } = action(line) else {
                panic!("{line}");
            };
            assert_eq!((alert, truck), flags, "{line}");
        }
    }

    #[test]
    fn weather_of_the_level_and_of_its_events() {
        let level = |meta: &str| {
            let text = format!("1 1\nSPAWN 0 0\n.\n.\nRAWFG\n00\nRAWBG\n00\nMETA {meta}\n");
            parse_level(&text).unwrap().meta
        };
        let meta = level("theme=3 weather=3 ambience=1 bloom=0.8024,0.9958");
        assert_eq!((meta.weather, meta.ambience), (3, 1));
        assert_eq!(meta.bloom, Some((0.8024, 0.9958)));
        assert_eq!(level("theme=0 weather=1 ambience=1").bloom, None);
        assert_eq!(
            action("ACTION Weather 4.0 3 2 11"),
            TriggerActionDef::Weather {
                delay: 4.0,
                weather: 3,
                rain: 2,
                ambience: 11,
            }
        );
        assert_eq!(
            action("ACTION Bloom 1.2 0.9916 0.9022"),
            TriggerActionDef::Bloom {
                delay: 1.2,
                intensity: 0.9916,
                threshold: 0.9022,
            }
        );
    }

    #[test]
    fn events_of_the_satan_fight() {
        assert_eq!(
            action("ACTION Cage 15.0 108 58"),
            TriggerActionDef::Cage {
                delay: 15.0,
                col: 108,
                row: 58,
            }
        );
        assert_eq!(
            action("ACTION Walk 0.0 96 45 5.0"),
            TriggerActionDef::Walk {
                delay: 0.0,
                col: 96,
                row: 45,
                seconds: 5.0,
            }
        );
        assert_eq!(
            action("ACTION Lives 2.0 1"),
            TriggerActionDef::Lives {
                delay: 2.0,
                count: 1,
            }
        );
    }

    #[test]
    fn camera_move_parses_its_legs() {
        let leg = |row, seconds, zoom| CameraLeg {
            col: 226,
            row,
            seconds,
            zoom,
        };
        assert_eq!(
            action(
                "ACTION CameraMove 0.5 226 19 0.8 1.0 1 0.6 226 19 1.6 226 25 0.8 zooms 1 0.8 1.4"
            ),
            TriggerActionDef::CameraMove {
                delay: 0.5,
                hold: true,
                letterbox: Some(0.6),
                lock_zoom: true,
                lock_x: false,
                legs: vec![leg(19, 1.0, 0.8), leg(19, 1.6, 0.8), leg(25, 0.8, 1.4)],
            }
        );
        for (line, last_zoom) in [
            (
                "ACTION CameraMove 4.0 102 47 1.33 2.0 0 - zooms 1 lock_x",
                1.33,
            ),
            (
                "ACTION CameraMove 4.0 102 47 1.33 2.0 0 - 102 40 1.0 zooms 1 0.5 lock_x",
                0.5,
            ),
        ] {
            let TriggerActionDef::CameraMove { lock_x, legs, .. } = action(line) else {
                unreachable!()
            };
            assert!(lock_x, "{line}");
            assert_eq!(legs.last().unwrap().zoom, last_zoom, "{line}");
        }
        assert_eq!(
            action("ACTION CameraZoom 3.0 2.0 1.5"),
            TriggerActionDef::CameraZoom {
                delay: 3.0,
                zoom: 2.0,
                seconds: 1.5,
            }
        );
        let TriggerActionDef::CameraMove {
            hold, letterbox, ..
        } = action("ACTION CameraMove 0 95 16 1.0 2.0 0 - 95 20 4.0 zooms 0 1.0")
        else {
            unreachable!()
        };
        assert_eq!((hold, letterbox), (false, None));
    }

    /// `Map.FindStartLocation` looks for air first.
    #[test]
    fn the_truck_stops_under_an_overhang() {
        let level = LevelData {
            width: 1,
            height: 4,
            raw_terrain: vec![vec![1], vec![1], vec![0], vec![1]],
            ..Default::default()
        };
        assert_eq!(level.start_location(), Vec2::new(80.0, 24.0));
    }

    #[test]
    fn all_four_wm_intro_missions_parse_with_triggers_and_spawn() {
        let root = crate::assets::local_assets_dir();
        if !root.join("levels/level1.full").exists() {
            return;
        }
        for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
            let lvl = load_mission_level(&root, i);
            assert!(lvl.width >= 60 && lvl.height >= 32, "{}", m.id);
            let ts = lvl.start_location();
            assert!(
                ts.x >= 0.0 && ts.x < lvl.width as f32 * TILE && ts.y >= 24.0,
                "{} {ts:?}",
                m.id
            );
            if i < 4 {
                assert!(
                    (ts.x - 80.0).abs() < 0.01 && ts.y >= 100.0,
                    "{} {ts:?}",
                    m.id
                );
            }
            assert!(!lvl.doodads.is_empty(), "{} doodads", m.id);
            if i > 0 {
                assert!(!lvl.triggers.is_empty(), "{} triggers", m.id);
            }
        }
    }

    #[test]
    fn parses_minimal_level_with_doodads() {
        let text = "\
2 1
SPAWN 1 0
##
ee
RAWFG
0120
RAWBG
0709
DOODAD -3 4 15 -1
DOODAD 10 20 41 0
";
        let lvl = parse_level(text).expect("level parses");
        assert_eq!((lvl.width, lvl.height), (2, 1));
        assert_eq!(lvl.spawn_tile, (1, 0));
        assert_eq!(lvl.raw_terrain, vec![vec![0x01, 0x20]]);
        assert_eq!(lvl.raw_back, vec![vec![0x07, 0x09]]);
        assert_eq!(lvl.doodads.len(), 2);
        assert_eq!(
            lvl.doodads[0],
            Doodad {
                x: -3,
                y: 4,
                dtype: 15,
                variation: -1
            }
        );
        assert_eq!(lvl.doodads[1].dtype, 41);
    }

    #[test]
    fn raw_grid_is_bottom_up() {
        let text = "2 2\n##\n##\nee\nee\nRAWFG\n0102\n0300\nRAWBG\n0000\n0000\n";
        let lvl = parse_level(text).expect("level parses");
        assert_eq!(lvl.raw_terrain.len(), 2);
        assert_eq!(lvl.raw_terrain[0][0], 0x03); // bottom row
        assert_eq!(lvl.raw_terrain[1][0], 0x01); // top row
        assert_eq!(lvl.raw_terrain[1][1], 0x02);
    }

    #[test]
    fn rejects_wrong_row_width() {
        let text = "2 1\n#\nee\nRAWFG\n0120\nRAWBG\n0709\n";
        assert!(parse_level(text).is_err());
    }

    #[test]
    fn variant_index_uses_explicit_value_or_hashes() {
        let base = Doodad {
            x: 4,
            y: 7,
            dtype: 14,
            variation: 2,
        };
        assert_eq!(base.variant_index(3), 2);
        let random = Doodad {
            variation: -1,
            ..base
        };
        assert!(random.variant_index(3) < 3);
        let out_of_range = Doodad {
            variation: 99,
            ..base
        };
        assert!(out_of_range.variant_index(3) < 3);
    }

    #[test]
    fn biome_campaign_missions_parse_with_themes_and_solid_terrain() {
        let root = crate::assets::local_assets_dir();
        let expected = [
            (12, BiomeTheme::City, false),
            (13, BiomeTheme::BurningJungle, false),
            (14, BiomeTheme::Hell, false),
            (15, BiomeTheme::Forest, true),
        ];
        for (idx, theme, alien) in expected {
            let path = root.join(CAMPAIGN_MISSIONS[idx].file);
            if !path.exists() {
                continue;
            }
            let lvl = load_mission_level(&root, idx);
            assert_eq!(lvl.biome_theme(), theme, "mission {idx} biome theme");
            assert_eq!(lvl.has_alien_content(), alien, "mission {idx} alien flag");
            let grid = crate::terrain::TerrainGrid::from_level(&lvl);
            let solid_count = (0..grid.height)
                .flat_map(|y| (0..grid.width).map(move |x| (x as i32, y as i32)))
                .filter(|&(x, y)| grid.is_solid(x, y))
                .count();
            assert!(
                solid_count > 100,
                "mission {idx} must recognize biome terrain as solid (got {solid_count})"
            );
        }
    }

    #[test]
    fn biome_terrain_types_are_solid_climbable_and_destructible() {
        let mut grid = crate::terrain::TerrainGrid {
            width: 8,
            height: 4,
            cells: vec![vec![0; 8]; 4],
            back: vec![vec![0; 8]; 4],
            ..Default::default()
        };
        // CityBrick(59), CityRoad(78), HellEarth(47), HellRock(48),
        // AlienEarth(14), AlienFlesh(36), MetalLadder(63), AlienLadder(39)
        grid.cells[1] = vec![59, 78, 47, 48, 14, 36, 63, 39];
        for col in 0..6 {
            assert!(grid.is_solid(col, 1), "col {col} should be solid");
            assert!(
                grid.health_of(grid.cells[1][col as usize]) > 0,
                "col {col} should be destructible"
            );
        }
        assert!(grid.is_ladder(6, 1), "MetalLadder (63) should be climbable");
        assert!(grid.is_ladder(7, 1), "AlienLadder (39) should be climbable");
        assert!(!grid.is_solid(6, 1));
        assert!(!grid.is_solid(7, 1));
    }
}
