//! Shared `FlameWallExplosion` / `FlashBangExplosion` / `BombermanStyleExplosion`
//! / `HolyWaterExplosion` / `MatildaTargettingWave` flood-fill system used by
//! Ellen Ripbro (`id = 18`), The Brofessional (`id = 29`), Demolition Bro
//! (`id = 36`), Broffy (`id = 39`), and later liftoff specials.
//!
//! Sources:
//! - `FlameWallExplosion.cs:117-441` (`Setup`, `Start`, `RunPoints`,
//!   `CreateFlashBangPoint`, `Update`, `flameWallExplosion` prefab)
//! - `BombermanStyleExplosion.cs:12-71` (`CreateFlashBangPoint` bonus knock `100`
//!   within `32 px`, `EffectFirstUpdate` origin `damage_ground` `6` radius `16`,
//!   `RunPoints` 4-way cross `maxRange = 4`, `DemolitionBroBombExplosion` prefab)
//! - `FlashBangExplosion.cs:115-580` (`FreezeExplosion` prefab: `totalExplosions = 80`,
//!   `explosionRate = 0.2`, `freezeUnits = 1` radius `24` / `2.5 s`, `isScary = 1`
//!   panic radius `32`, `DemolitionSpecialSpread` `16×16` × 8 @ `0.045 s`, offset `+8`)
//! - `HolyWaterExplosion.cs:1-138` (`totalExplosions = 7`, `explosionRate = 0.1`,
//!   `maxTimeOverride = 27.0`, floor-hugging spread `dr in -1..=1`, persistent wet
//!   cells pruned when `!Map.IsBlockSolid(c, r - 1)`, `0.2 s` blessing tick sets
//!   `blessed = 1.7 s` within `24 px`)
//! - `MatildaTargettingWave.cs:1-58`, `MatildaTarget.cs:1-64`
//!   (`MatildaTargettingWallWave` prefab: `16` cols, `3` rows, `totalExplosions = 52`,
//!   `explosionRate = 0.07`, marks next closest unmarked Mook/object within `(20, 20)`;
//!   `MatildaTarget`: `assasinationTime = 1.25 ± 30%`, `9` unit damage / `20` object
//!   damage, force `(500*dir, 201)`, up to 3 shots `0.3..0.6 s` apart)

mod effects;
mod flood;
mod systems;

pub use systems::update_flame_walls;

use bevy::prelude::*;

use crate::block_fires::Ignition;
use crate::coop::PlayerSlot;
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, HERO_MIDDLE};
use crate::terrain::TerrainGrid;
use crate::vfx::Z_VFX;

const UNIT_HIT_RADIUS: f32 = 12.0;
const SHOT_HIT_RADIUS: f32 = 9.0;
const BLAST_SHOT_HIT_RADIUS: f32 = 16.0;
const BLAST_GROUND_RADIUS: f32 = 16.0;
const BLAST_BONUS_KNOCK_RADIUS: f32 = 32.0;
const BLAST_BONUS_KNOCK_Y: f32 = 100.0;
const FREEZE_RADIUS: f32 = 24.0;
const FREEZE_PANIC_RADIUS: f32 = 32.0;
const FREEZE_PANIC_TIME: f32 = 2.0;
const HOLY_WATER_MAX_TIME: f32 = 27.0;
const HOLY_WATER_BLESS_INTERVAL: f32 = 0.2;
const HOLY_WATER_BLESS_RADIUS: f32 = 24.0;
const HOLY_WATER_BLESS_DURATION: f32 = 1.7;
const MAX_PUFF_DELAY: f32 = 0.04;
/// `forceDamageGroundChance`.
pub(super) const FORCE_DAMAGE_GROUND_CHANCE: f32 = 0.15;
const STEP_SHAKE: f32 = 0.2;
const MATILDA_MARK_RANGE: f32 = 20.0;
const MATILDA_TIME: f32 = 1.25;
const MATILDA_VARIANCE: f32 = 0.30;
const MATILDA_UNIT_DAMAGE: i32 = 9;
const MATILDA_OBJECT_DAMAGE: i32 = 20;
const MATILDA_FORCE_X: f32 = 500.0;
const MATILDA_FORCE_Y: f32 = 201.0;
const MATILDA_MAX_SHOTS: u8 = 3;
const MATILDA_FOLLOWUP_MIN: f32 = 0.3;
const MATILDA_FOLLOWUP_MAX: f32 = 0.6;

/// Visual water shimmer strip spawned on each wet floor cell of [`HOLY_WATER`].
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct HolyWaterPuddleVisual;

/// Delayed sniper execution mark spawned by [`MATILDA_WAVE`] (`MatildaTarget.cs:1-64`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct MatildaTarget {
    /// Whose wave has marked the victim.
    pub owner: PlayerSlot,
    pub victim: Entity,
    pub delay: f32,
    pub shots_left: u8,
    pub dir: f32,
}

/// Flood expansion topology (`FlameWallExplosion` and subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodShape {
    /// Standard directional cell flood (`FlameWallExplosion.RunPoints` / `FlashBangExplosion.RunPoints`).
    Open,
    /// Four-way cardinal cross limited to `range` cells along origin row/col (`BombermanStyleExplosion.RunPoints`).
    Cross { range: i32 },
    /// Floor-hugging horizontal spread with ±1 cell steps (`HolyWaterExplosion.RunPoints`).
    Floor,
}

/// Per-cell effect payload applied by each newly flooded cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodEffect {
    /// Fire damage, flame wall puffs, optional enemy-shot clearing and ground burn.
    Fire,
    /// Explosive cross blast (`BombermanStyleExplosion`): unit damage, ground damage, bonus knock-up.
    Blast,
    /// Non-damaging freeze cloud (`FreezeExplosion`): `FreezePulse`, panic within `32 px`, frost puffs.
    Freeze,
    /// Persistent holy water floor puddle (`HolyWaterExplosion`): blesses heroes within `24 px` for `1.7 s`.
    HolyWater,
    /// Non-damaging assassination wave (`MatildaTargettingWave`): marks closest unmarked Mook/object in `(20, 20)`.
    Mark,
}

/// Static prefab parameters for a [`FlameWallExplosion`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlameWallParams {
    pub shape: FloodShape,
    pub effect: FloodEffect,
    pub max_columns: i32,
    pub max_rows: i32,
    pub total: u16,
    pub rate: f32,
    pub damage: i32,
    pub damage_shots: bool,
    pub burn_ground: bool,
    pub block_damage: i32,
    /// Of an enemy: it hurts the hero, too.
    pub hostile: bool,
}

/// `flameWallExplosion` prefab (`EllenRipbro.flameWavePrefab`).
pub const RIPBRO_WALL: FlameWallParams = FlameWallParams {
    shape: FloodShape::Open,
    effect: FloodEffect::Fire,
    max_columns: 14,
    max_rows: 3,
    total: 50,
    rate: 0.11,
    damage: 3,
    damage_shots: true,
    burn_ground: true,
    block_damage: 2,
    hostile: false,
};

/// Small liftoff flame wall shared by DoubleBroSeven (`id = 25`) and
/// Brocketeer (`id = 27`).
pub const LIFTOFF_WALL_SMALL: FlameWallParams = FlameWallParams {
    shape: FloodShape::Open,
    effect: FloodEffect::Fire,
    max_columns: 3,
    max_rows: 2,
    total: 30,
    rate: 0.11,
    damage: 1,
    damage_shots: false,
    burn_ground: false,
    block_damage: 0,
    hostile: false,
};

/// `MookHellBigGuy.flameWavePrefab`.
pub const HELL_WALL: FlameWallParams = FlameWallParams {
    max_rows: 2,
    total: 20,
    rate: 0.14,
    damage_shots: false,
    burn_ground: false,
    hostile: true,
    ..RIPBRO_WALL
};

/// The strikes of [`HELL_WALL`], which spare the brutes.
pub const HELL_FLAME: &str = "hell_flame";

/// `DemolitionBroBombExplosion` prefab (`BombermanStyleExplosion.cs`,
/// `DemolitionBroBomb.explosionPrefab`).
pub const BOMBERMAN_CROSS: FlameWallParams = FlameWallParams {
    shape: FloodShape::Cross { range: 4 },
    effect: FloodEffect::Blast,
    max_columns: 4,
    max_rows: 4,
    total: 10,
    rate: 0.125,
    damage: 5,
    damage_shots: true,
    burn_ground: false,
    block_damage: 3,
    hostile: false,
};

/// `FreezeExplosion` prefab (`FlashBangExplosion.cs`,
/// `DemolitionBroFreezeBomb.flashBangExplosion`).
pub const FREEZE_CLOUD: FlameWallParams = FlameWallParams {
    shape: FloodShape::Open,
    effect: FloodEffect::Freeze,
    max_columns: 20,
    max_rows: 10,
    total: 80,
    rate: 0.2,
    damage: 0,
    damage_shots: false,
    burn_ground: false,
    block_damage: 0,
    hostile: false,
};

/// `HolyWaterExplosion` prefab (`HolyWaterExplosion.cs`,
/// `Broffy.prefab specialGrenade.tearGasExplosion`).
pub const HOLY_WATER: FlameWallParams = FlameWallParams {
    shape: FloodShape::Floor,
    effect: FloodEffect::HolyWater,
    max_columns: 20,
    max_rows: 10,
    total: 7,
    rate: 0.1,
    damage: 0,
    damage_shots: false,
    burn_ground: false,
    block_damage: 0,
    hostile: false,
};

/// `MatildaTargettingWallWave` prefab (`MatildaTargettingWave.cs`,
/// `TheBrofessional.matildaTargettingWavePrefab`).
pub const MATILDA_WAVE: FlameWallParams = FlameWallParams {
    shape: FloodShape::Open,
    effect: FloodEffect::Mark,
    max_columns: 16,
    max_rows: 3,
    total: 52,
    rate: 0.07,
    damage: 0,
    damage_shots: false,
    burn_ground: false,
    block_damage: 0,
    hostile: false,
};

/// Allowed horizontal flood direction (`DirectionEnum`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallDir {
    Left,
    Right,
    Any,
}

#[derive(Debug, Clone, Copy)]
struct FloodPoint {
    col: i32,
    row: i32,
    dir_col: i32,
    dir_row: i32,
}

/// Active stepping flood-fill explosion entity (`FlameWallExplosion.cs`).
#[derive(Component, Debug, Clone)]
pub struct FlameWallExplosion {
    pub params: &'static FlameWallParams,
    /// Nobody of them owns a hostile wall.
    owner: PlayerSlot,
    pub origin: Vec2,
    pub dir: WallDir,
    initialized: bool,
    start_col: i32,
    start_row: i32,
    min_col: i32,
    max_col: i32,
    min_row: i32,
    max_row: i32,
    used: Vec<bool>,
    active: Vec<FloodPoint>,
    /// New cells of a hostile wall.
    scorched: Vec<Vec2>,
    persistent: Vec<(i32, i32)>,
    puddle_visuals: Vec<((i32, i32), Entity)>,
    marked_units: Vec<Entity>,
    marked_objects: Vec<Entity>,
    bless_timer: f32,
    counter: f32,
    elapsed: f32,
    max_time: f32,
    explosions_remaining: i32,
    rng: u32,
}

/// Spawns a [`FlameWallExplosion`] at `origin` flooding in `dir` with `params`.
pub fn spawn_flame_wall(
    commands: &mut Commands,
    params: &'static FlameWallParams,
    owner: PlayerSlot,
    origin: Vec2,
    dir: WallDir,
) -> Entity {
    let seed = ((origin.x.to_bits() ^ origin.y.to_bits().rotate_left(13)) | 1) ^ 0x4657_414C;
    let max_time = if params.effect == FloodEffect::HolyWater {
        HOLY_WATER_MAX_TIME
    } else {
        params.total as f32 * params.rate
    };
    commands
        .spawn((
            FlameWallExplosion {
                params,
                owner,
                origin,
                dir,
                initialized: false,
                start_col: 0,
                start_row: 0,
                min_col: 0,
                max_col: 0,
                min_row: 0,
                max_row: 0,
                used: Vec::new(),
                active: Vec::new(),
                scorched: Vec::new(),
                persistent: Vec::new(),
                puddle_visuals: Vec::new(),
                marked_units: Vec::new(),
                marked_objects: Vec::new(),
                bless_timer: 0.0,
                counter: 0.0,
                elapsed: 0.0,
                max_time,
                explosions_remaining: params.total as i32,
                rng: seed,
            },
            Transform::from_xyz(origin.x, origin.y, 0.0),
        ))
        .id()
}

fn has_floor_below(grid: &TerrainGrid, col: i32, row: i32) -> bool {
    row > 0 && (grid.is_solid(col, row - 1) || grid.is_ladder(col, row - 1))
}

fn spawn_puddle_visual(commands: &mut Commands, col: i32, row: i32, z_jitter: f32) -> Entity {
    commands
        .spawn((
            HolyWaterPuddleVisual,
            Sprite {
                color: Color::srgba(0.55, 0.90, 1.0, 0.65),
                custom_size: Some(Vec2::new(TILE, 4.0)),
                ..default()
            },
            Transform::from_xyz(
                col as f32 * TILE,
                row as f32 * TILE - TILE * 0.5 + 2.0,
                Z_VFX - 1.0 + z_jitter,
            ),
        ))
        .id()
}

fn despawn_puddle_visuals(commands: &mut Commands, wall: &mut FlameWallExplosion) {
    for (_, ve) in wall.puddle_visuals.drain(..) {
        commands.entity(ve).try_despawn();
    }
}

fn world_to_cell(v: f32) -> i32 {
    ((v + TILE * 0.5) / TILE).floor() as i32
}

fn next_unit(seed: &mut u32) -> f32 {
    if *seed == 0 {
        *seed = 0x4657_414C;
    }
    *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*seed >> 8) as f32) / ((1u32 << 24) as f32)
}

impl FlameWallExplosion {
    fn cell_index(&self, col: i32, row: i32) -> Option<usize> {
        if col < self.min_col || col >= self.max_col || row < self.min_row || row >= self.max_row {
            return None;
        }
        let cols = (self.max_col - self.min_col) as usize;
        Some(((row - self.min_row) as usize) * cols + (col - self.min_col) as usize)
    }

    fn is_used(&self, col: i32, row: i32) -> bool {
        self.cell_index(col, row)
            .is_none_or(|idx| self.used.get(idx).copied().unwrap_or(true))
    }

    fn mark_used(&mut self, col: i32, row: i32) {
        if let Some(idx) = self.cell_index(col, row)
            && let Some(slot) = self.used.get_mut(idx)
        {
            *slot = true;
        }
    }
}

/// `burnBlocksInPath`: whichever block stops the flames, the one above and to the right
/// of them burns.
fn burn_in_way(params: &FlameWallParams, from: FloodPoint) -> (Ignition, Transform) {
    let block = Vec2::new(from.col as f32 + 1.0, from.row as f32 + 1.0);
    Ignition::Block(params.block_damage).at(block * TILE)
}

/// About as far as `Map.HitUnits` with a range of 12 from the middle of a cell.
fn scorch_hero(
    enemy_booms: &mut Option<MessageWriter<EnemyExplosion>>,
    wall: &mut FlameWallExplosion,
) {
    for cell in wall.scorched.drain(..) {
        if let Some(booms) = enemy_booms {
            booms.write(EnemyExplosion {
                pos: cell - HERO_MIDDLE,
                radius: UNIT_HIT_RADIUS + 7.0,
                damage: wall.params.damage,
            });
        }
    }
}

fn flame_wall_owned_by(params: &FlameWallParams, active_bro_id: usize) -> bool {
    match params.effect {
        _ if params.hostile => true,
        FloodEffect::Fire if params.burn_ground => active_bro_id == 18,
        FloodEffect::Fire => matches!(active_bro_id, 25 | 27),
        FloodEffect::Blast | FloodEffect::Freeze => active_bro_id == 36,
        FloodEffect::HolyWater => active_bro_id == 39,
        FloodEffect::Mark => active_bro_id == 29,
    }
}
