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

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, Z_VFX, emit_vfx};

use super::super::{
    BroEntityEnv, FreezePulse, MAX_DT, Player, PlayerFeedback, PlayerLife, SPRITE_OFFSET_Y,
};
use super::{damage_ground_range, damage_single_cell, demolition_bro, spawn_strike};

const UNIT_HIT_RADIUS: f32 = 12.0;
const SHOT_HIT_RADIUS: f32 = 9.0;
const BLAST_SHOT_HIT_RADIUS: f32 = 16.0;
const BLAST_GROUND_RADIUS: f32 = 16.0;
const BLAST_BONUS_KNOCK_RADIUS: f32 = 32.0;
const BLAST_BONUS_KNOCK_Y: f32 = 100.0;
const FREEZE_RADIUS: f32 = 24.0;
const FREEZE_PANIC_RADIUS: f32 = 32.0;
const FREEZE_DURATION: f32 = 2.5;
const HOLY_WATER_MAX_TIME: f32 = 27.0;
const HOLY_WATER_BLESS_INTERVAL: f32 = 0.2;
const HOLY_WATER_BLESS_RADIUS: f32 = 24.0;
const HOLY_WATER_BLESS_DURATION: f32 = 1.7;
const MAX_PUFF_DELAY: f32 = 0.04;
const FORCE_DAMAGE_GROUND_CHANCE: f32 = 0.15;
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
};

/// Small liftoff flame wall shared by DoubleBroSeven (`id = 25`) and
/// Brocketeer (`id = 27`).
#[allow(dead_code)]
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
};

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
};

/// Allowed horizontal flood direction (`DirectionEnum`).
#[allow(dead_code)]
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
    burn_blocks: Vec<(i32, i32)>,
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
                burn_blocks: Vec::new(),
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

#[allow(clippy::type_complexity)]
fn bless_hero_in_puddle(
    wall: &FlameWallExplosion,
    fb: &mut PlayerFeedback,
    player_q: &Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
) {
    let Ok((_, ptf, life)) = player_q.single() else {
        return;
    };
    if life.is_some_and(|l| l.dead) {
        return;
    }
    let hero_feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let inside = wall.persistent.iter().any(|&(c, r)| {
        let cell = Vec2::new(c as f32 * TILE, r as f32 * TILE);
        (hero_feet.x - cell.x).abs() < HOLY_WATER_BLESS_RADIUS
            && (hero_feet.y - cell.y).abs() < HOLY_WATER_BLESS_RADIUS
    });
    if inside && let Some(b) = fb.buffs.as_deref_mut() {
        b.broffy.blessed = b.broffy.blessed.max(HOLY_WATER_BLESS_DURATION);
    }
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn apply_cell_effect(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
    enemy_shots: &mut [(Entity, Vec2, bool)],
    freezes: &mut Option<MessageWriter<FreezePulse>>,
    mooks: &mut Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
            Without<crate::doodads::Cage>,
        ),
    >,
    cages: &Query<
        (Entity, &crate::doodads::Cage, &Transform),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<Player>,
        ),
    >,
    player_q: &mut Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
    active_bro_id: usize,
    wall: &mut FlameWallExplosion,
    col: i32,
    row: i32,
    dir_col: i32,
    dir_row: i32,
) {
    let center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
    match wall.params.effect {
        FloodEffect::Fire => {
            // Unit fire damage + doodad/cage damage in radius 12 (`FlameWallExplosion.cs:374, 396`).
            spawn_strike(
                commands,
                "flame_wall",
                center,
                Vec2::splat(UNIT_HIT_RADIUS),
                wall.params.damage,
                16,
                Vec2::new(25.0 * dir_col as f32, 100.0 * dir_row as f32),
            );

            // Destroy enemy projectiles within radius 9 (`FlameWallExplosion.cs:378`).
            if wall.params.damage_shots {
                let r2 = SHOT_HIT_RADIUS * SHOT_HIT_RADIUS;
                for (shot_entity, shot_pos, dead) in enemy_shots.iter_mut() {
                    if !*dead && shot_pos.distance_squared(center) <= r2 {
                        *dead = true;
                        commands.entity(*shot_entity).try_despawn();
                        emit_vfx(&mut fb.vfx, VfxEvent::WhitePop { pos: *shot_pos });
                    }
                }
            }

            // Ignite flammable ground and barrels around the cell (`FlameWallExplosion.cs:388`).
            if wall.params.burn_ground {
                let below_row = row - 1;
                if below_row >= 0 {
                    let raw = grid.raw(col, below_row);
                    if raw == 16 || raw == 17 {
                        let bpos = Vec2::new(col as f32 * TILE, below_row as f32 * TILE);
                        damage_single_cell(
                            commands,
                            grid,
                            fb,
                            col as usize,
                            below_row as usize,
                            bpos,
                            1,
                        );
                    } else if matches!(raw, 1 | 4 | 18 | 43)
                        && next_unit(&mut wall.rng) < FORCE_DAMAGE_GROUND_CHANCE
                    {
                        commands.spawn((
                            crate::doodads::FirePatch::new(1.5, 0),
                            Transform::from_xyz(
                                col as f32 * TILE,
                                below_row as f32 * TILE + TILE * 0.5,
                                0.0,
                            ),
                        ));
                    }
                }
            }

            // Spawn one of the 3 `FlameWallTestFlame*` puffs (`FlameWallExplosion.cs:342`).
            let delay = next_unit(&mut wall.rng) * MAX_PUFF_DELAY;
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::FlameWallPuff {
                    pos: Vec2::new(center.x, center.y - 4.0),
                    dir: dir_col,
                    delay,
                },
            );
        }
        FloodEffect::Blast => {
            // `BombermanStyleExplosion.CreateFlashBangPoint` (`BombermanStyleExplosion.cs:16-19`):
            // bonus knock-up `100` within `32 px` on living Mooks and the hero.
            for (_, mut mook, _, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                if (mpos.x - center.x).abs() <= BLAST_BONUS_KNOCK_RADIUS
                    && (mpos.y - center.y).abs() <= BLAST_BONUS_KNOCK_RADIUS
                {
                    mook.vel.y += BLAST_BONUS_KNOCK_Y;
                    mook.grounded = false;
                }
            }
            if let Ok((mut player, ptf, life)) = player_q.single_mut()
                && !life.is_some_and(|l| l.dead)
            {
                let pcenter = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y - 8.0);
                if (pcenter.x - center.x).abs() <= BLAST_BONUS_KNOCK_RADIUS
                    && (pcenter.y - center.y).abs() <= BLAST_BONUS_KNOCK_RADIUS
                {
                    if active_bro_id == 36
                        && let Some(b) = fb.buffs.as_deref_mut()
                    {
                        demolition_bro::apply_knock(
                            &mut player,
                            b,
                            Vec2::new(0.0, BLAST_BONUS_KNOCK_Y),
                        );
                    } else {
                        player.vel.y += BLAST_BONUS_KNOCK_Y;
                        player.grounded = false;
                    }
                }
            }

            // `FlashBangExplosion.CreateFlashBangPoint` (`FlashBangExplosion.cs:447-469`):
            // unit damage `5` in radius `12`, ground damage `3` in radius `16`, clear enemy shots.
            spawn_strike(
                commands,
                "bomberman_blast",
                center,
                Vec2::splat(UNIT_HIT_RADIUS),
                wall.params.damage,
                16,
                Vec2::new(100.0 * dir_col as f32, 100.0 * dir_row as f32),
            );
            if wall.params.block_damage > 0 {
                damage_ground_range(
                    commands,
                    grid,
                    fb,
                    center,
                    BLAST_GROUND_RADIUS,
                    wall.params.block_damage,
                );
            }
            if wall.params.damage_shots {
                let r2 = BLAST_SHOT_HIT_RADIUS * BLAST_SHOT_HIT_RADIUS;
                for (shot_entity, shot_pos, dead) in enemy_shots.iter_mut() {
                    if !*dead && shot_pos.distance_squared(center) <= r2 {
                        *dead = true;
                        commands.entity(*shot_entity).try_despawn();
                        emit_vfx(&mut fb.vfx, VfxEvent::WhitePop { pos: *shot_pos });
                    }
                }
            }
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::Explosion {
                    pos: center,
                    radius: BLAST_GROUND_RADIUS,
                },
            );
        }
        FloodEffect::Freeze => {
            // `FlashBangExplosion.CreateFlashBangPoint` (`FlashBangExplosion.cs:477-484`):
            // `FreezeUnits` radius `24` (duration `2.5 s`) via `FreezePulse` + `PanicUnits` radius `32`.
            if let Some(fr) = freezes.as_mut() {
                fr.write(FreezePulse {
                    pos: center,
                    radius: FREEZE_RADIUS,
                });
            }
            let fr2 = FREEZE_RADIUS * FREEZE_RADIUS;
            let pr2 = FREEZE_PANIC_RADIUS * FREEZE_PANIC_RADIUS;
            for (_, mut mook, extra, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mpos = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                let d2 = mpos.distance_squared(center);
                if d2 <= fr2 {
                    mook.vel.x = 0.0;
                }
                if d2 <= pr2
                    && let Some(mut ex) = extra
                {
                    ex.panic = ex.panic.max(FREEZE_DURATION);
                    ex.panic_dir = if mpos.x >= center.x { 1.0 } else { -1.0 };
                }
            }
            emit_vfx(&mut fb.vfx, VfxEvent::FreezeSpreadPuff { pos: center });
        }
        FloodEffect::HolyWater => {
            // `HolyWaterExplosion.RunPoints` (`HolyWaterExplosion.cs:71-96`):
            // records persistent wet floor cell and emits holy shimmer VFX.
            // Normal Mooks take no damage (hell-unit damage is out of scope).
            if !wall.persistent.contains(&(col, row)) {
                wall.persistent.push((col, row));
                let z_jit = (wall.puddle_visuals.len() as f32) * 1e-4;
                let ve = spawn_puddle_visual(commands, col, row, z_jit);
                wall.puddle_visuals.push(((col, row), ve));
            }
            emit_vfx(&mut fb.vfx, VfxEvent::ElectricSparks { pos: center });
        }
        FloodEffect::Mark => {
            // `MatildaTargettingWave.TryAssassinateUnits` (`MatildaTargettingWave.cs:17-57`,
            // `FlameWallExplosion.cs:321-337, 384`): emit `TargettingWaveEffect` and mark
            // the next closest unmarked Mook (or object) within `(20, 20)`.
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::TargettingWavePuff {
                    pos: center,
                    dir_col,
                    dir_row,
                },
            );
            if active_bro_id == 29 {
                let mark_y = center.y - TILE * 0.5;
                let shot_dir = if wall.dir == WallDir::Left { -1.0 } else { 1.0 };
                let mut best_mook: Option<(f32, Entity, Vec2)> = None;
                for (me, mook, _, mtf) in mooks.iter() {
                    if !mook.alive || wall.marked_units.contains(&me) {
                        continue;
                    }
                    let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                    let in_dir = match wall.dir {
                        WallDir::Right => mfeet.x >= wall.origin.x - 5.0,
                        WallDir::Left => mfeet.x <= wall.origin.x + 5.0,
                        WallDir::Any => true,
                    };
                    if !in_dir {
                        continue;
                    }
                    let dx = (mfeet.x - center.x).abs();
                    let dy = (mfeet.y - mark_y).abs();
                    if dx <= MATILDA_MARK_RANGE && dy <= MATILDA_MARK_RANGE {
                        let dist = dx + dy;
                        if best_mook.is_none_or(|(b, _, _)| dist < b) {
                            best_mook = Some((dist, me, mfeet));
                        }
                    }
                }
                if let Some((_, victim, mfeet)) = best_mook {
                    wall.marked_units.push(victim);
                    let delay = MATILDA_TIME
                        * (1.0 - MATILDA_VARIANCE
                            + next_unit(&mut wall.rng) * MATILDA_VARIANCE * 2.0);
                    let sprite = if let Some(vs) = vfx_sprites {
                        Sprite {
                            image: vs.brobocop_targeting.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(16.0)),
                            color: Color::srgba(1.0, 0.25, 0.25, 0.9),
                            ..default()
                        }
                    } else {
                        Sprite {
                            color: Color::NONE,
                            ..default()
                        }
                    };
                    let target_z = Z_VFX
                        + 1.5
                        + (wall.marked_units.len() + wall.marked_objects.len()) as f32 * 0.001;
                    commands.spawn((
                        MatildaTarget {
                            victim,
                            delay,
                            shots_left: MATILDA_MAX_SHOTS,
                            dir: shot_dir,
                        },
                        sprite,
                        Transform::from_xyz(mfeet.x, mfeet.y + 8.0, target_z),
                    ));
                    emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                } else {
                    let mut best_obj: Option<(f32, Entity, Vec2)> = None;
                    for (ce, cage, ctf) in cages.iter() {
                        if cage.broken || wall.marked_objects.contains(&ce) {
                            continue;
                        }
                        let cpos = ctf.translation.truncate();
                        let dx = (cpos.x - center.x).abs();
                        let dy = (cpos.y - center.y).abs();
                        if dx <= MATILDA_MARK_RANGE && dy <= MATILDA_MARK_RANGE {
                            let dist = dx + dy;
                            if best_obj.is_none_or(|(b, _, _)| dist < b) {
                                best_obj = Some((dist, ce, cpos));
                            }
                        }
                    }
                    if let Some((_, victim, cpos)) = best_obj {
                        wall.marked_objects.push(victim);
                        let delay = MATILDA_TIME
                            * (1.0 - MATILDA_VARIANCE
                                + next_unit(&mut wall.rng) * MATILDA_VARIANCE * 2.0);
                        let target_z = Z_VFX
                            + 1.5
                            + (wall.marked_units.len() + wall.marked_objects.len()) as f32 * 0.001;
                        commands.spawn((
                            MatildaTarget {
                                victim,
                                delay,
                                shots_left: 1,
                                dir: shot_dir,
                            },
                            Sprite {
                                color: Color::NONE,
                                ..default()
                            },
                            Transform::from_xyz(cpos.x, cpos.y, target_z),
                        ));
                        emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                    }
                }
            }
        }
    }
    wall.explosions_remaining -= 1;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run_points(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
    enemy_shots: &mut [(Entity, Vec2, bool)],
    freezes: &mut Option<MessageWriter<FreezePulse>>,
    mooks: &mut Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
            Without<crate::doodads::Cage>,
        ),
    >,
    cages: &Query<
        (Entity, &crate::doodads::Cage, &Transform),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<Player>,
        ),
    >,
    player_q: &mut Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
    active_bro_id: usize,
    wall: &mut FlameWallExplosion,
) {
    if wall.params.shape == FloodShape::Floor && wall.explosions_remaining <= 0 {
        return;
    }
    let prev = std::mem::take(&mut wall.active);
    let mut next: Vec<FloodPoint> = Vec::with_capacity(prev.len() * 2);
    let mut spawned_any = false;

    match wall.params.shape {
        FloodShape::Open if matches!(wall.params.effect, FloodEffect::Fire | FloodEffect::Mark) => {
            for pt in prev {
                if wall.explosions_remaining <= 0 {
                    break;
                }
                // Expand left (`FlameWallExplosion.cs:234-267`).
                if pt.dir_col <= 0 && wall.dir != WallDir::Right {
                    let nc = pt.col - 1;
                    if nc >= wall.min_col && nc < wall.max_col {
                        for dr in [0, -1, 1] {
                            if wall.explosions_remaining <= 0 {
                                break;
                            }
                            let nr = pt.row + dr;
                            if nr < wall.min_row || nr >= wall.max_row || wall.is_used(nc, nr) {
                                continue;
                            }
                            if !grid.is_solid(nc, nr) {
                                wall.mark_used(nc, nr);
                                apply_cell_effect(
                                    commands,
                                    grid,
                                    fb,
                                    vfx_sprites,
                                    enemy_shots,
                                    freezes,
                                    mooks,
                                    cages,
                                    player_q,
                                    active_bro_id,
                                    wall,
                                    nc,
                                    nr,
                                    -1,
                                    dr,
                                );
                                next.push(FloodPoint {
                                    col: nc,
                                    row: nr,
                                    dir_col: -1,
                                    dir_row: 0,
                                });
                                spawned_any = true;
                            } else if wall.params.block_damage > 0
                                && !wall.burn_blocks.contains(&(nc, nr))
                            {
                                wall.burn_blocks.push((nc, nr));
                            }
                        }
                    }
                }
                // Expand right (`FlameWallExplosion.cs:268-307`).
                if pt.dir_col >= 0 && wall.dir != WallDir::Left {
                    let nc = pt.col + 1;
                    if nc >= wall.min_col && nc < wall.max_col {
                        for dr in [0, -1, 1] {
                            if wall.explosions_remaining <= 0 {
                                break;
                            }
                            let nr = pt.row + dr;
                            if nr < wall.min_row || nr >= wall.max_row || wall.is_used(nc, nr) {
                                continue;
                            }
                            if !grid.is_solid(nc, nr) {
                                wall.mark_used(nc, nr);
                                apply_cell_effect(
                                    commands,
                                    grid,
                                    fb,
                                    vfx_sprites,
                                    enemy_shots,
                                    freezes,
                                    mooks,
                                    cages,
                                    player_q,
                                    active_bro_id,
                                    wall,
                                    nc,
                                    nr,
                                    1,
                                    dr,
                                );
                                next.push(FloodPoint {
                                    col: nc,
                                    row: nr,
                                    dir_col: 1,
                                    dir_row: 0,
                                });
                                spawned_any = true;
                            } else if wall.params.block_damage > 0
                                && !wall.burn_blocks.contains(&(nc, nr))
                            {
                                wall.burn_blocks.push((nc, nr));
                            }
                        }
                    }
                }
            }
        }
        FloodShape::Open => {
            // 4-way cardinal BFS flood (`FlashBangExplosion.cs:151-244`, e.g. `FREEZE_CLOUD`).
            for pt in prev {
                for (dc, dr) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
                    if dc < 0 && (pt.dir_col > 0 || wall.dir == WallDir::Right) {
                        continue;
                    }
                    if dc > 0 && (pt.dir_col < 0 || wall.dir == WallDir::Left) {
                        continue;
                    }
                    if dr < 0 && pt.dir_row > 0 {
                        continue;
                    }
                    if dr > 0 && pt.dir_row < 0 {
                        continue;
                    }
                    let nc = pt.col + dc;
                    let nr = pt.row + dr;
                    if nc < wall.min_col
                        || nc >= wall.max_col
                        || nr < wall.min_row
                        || nr >= wall.max_row
                        || wall.is_used(nc, nr)
                        || grid.is_solid(nc, nr)
                    {
                        continue;
                    }
                    wall.mark_used(nc, nr);
                    apply_cell_effect(
                        commands,
                        grid,
                        fb,
                        vfx_sprites,
                        enemy_shots,
                        freezes,
                        mooks,
                        cages,
                        player_q,
                        active_bro_id,
                        wall,
                        nc,
                        nr,
                        dc,
                        dr,
                    );
                    next.push(FloodPoint {
                        col: nc,
                        row: nr,
                        dir_col: dc,
                        dir_row: dr,
                    });
                    spawned_any = true;
                }
            }
        }
        FloodShape::Cross { range } => {
            // 4-way axis-aligned cross stopped by solid cells (`BombermanStyleExplosion.cs:35-62`).
            let sc = wall.start_col;
            let sr = wall.start_row;
            for pt in prev {
                for (dc, dr) in [(-1_i32, 0_i32), (1, 0), (0, -1), (0, 1)] {
                    let nc = pt.col + dc;
                    let nr = pt.row + dr;
                    if dc < 0
                        && (pt.dir_col > 0
                            || wall.dir == WallDir::Right
                            || (nc != sc && pt.row != sr)
                            || (nc - sc).abs() > range)
                    {
                        continue;
                    }
                    if dc > 0
                        && (pt.dir_col < 0
                            || wall.dir == WallDir::Left
                            || (nc != sc && pt.row != sr)
                            || (nc - sc).abs() > range)
                    {
                        continue;
                    }
                    if dr < 0
                        && (pt.dir_row > 0 || (pt.col != sc && nr != sr) || (nr - sr).abs() > range)
                    {
                        continue;
                    }
                    if dr > 0
                        && (pt.dir_row < 0 || (pt.col != sc && nr != sr) || (nr - sr).abs() > range)
                    {
                        continue;
                    }
                    if nc < wall.min_col
                        || nc >= wall.max_col
                        || nr < wall.min_row
                        || nr >= wall.max_row
                        || wall.is_used(nc, nr)
                        || grid.is_solid(nc, nr)
                    {
                        continue;
                    }
                    wall.mark_used(nc, nr);
                    apply_cell_effect(
                        commands,
                        grid,
                        fb,
                        vfx_sprites,
                        enemy_shots,
                        freezes,
                        mooks,
                        cages,
                        player_q,
                        active_bro_id,
                        wall,
                        nc,
                        nr,
                        dc,
                        dr,
                    );
                    next.push(FloodPoint {
                        col: nc,
                        row: nr,
                        dir_col: dc,
                        dir_row: dr,
                    });
                    spawned_any = true;
                }
            }
        }
        FloodShape::Floor => {
            // Floor-hugging left/right spread with ±1 row steps (`HolyWaterExplosion.cs:62-97`).
            for pt in prev {
                if pt.dir_col <= 0 && wall.dir != WallDir::Right {
                    let nc = pt.col - 1;
                    if nc >= wall.min_col && nc < wall.max_col {
                        for dr in -1..=1 {
                            let nr = pt.row + dr;
                            if nr < wall.min_row
                                || nr >= wall.max_row
                                || wall.is_used(nc, nr)
                                || grid.is_solid(nc, nr)
                                || !has_floor_below(grid, nc, nr)
                            {
                                continue;
                            }
                            wall.mark_used(nc, nr);
                            apply_cell_effect(
                                commands,
                                grid,
                                fb,
                                vfx_sprites,
                                enemy_shots,
                                freezes,
                                mooks,
                                cages,
                                player_q,
                                active_bro_id,
                                wall,
                                nc,
                                nr,
                                -1,
                                0,
                            );
                            next.push(FloodPoint {
                                col: nc,
                                row: nr,
                                dir_col: -1,
                                dir_row: 0,
                            });
                            spawned_any = true;
                        }
                    }
                }
                if pt.dir_col >= 0 && wall.dir != WallDir::Left {
                    let nc = pt.col + 1;
                    if nc >= wall.min_col && nc < wall.max_col {
                        for dr in -1..=1 {
                            let nr = pt.row + dr;
                            if nr < wall.min_row
                                || nr >= wall.max_row
                                || wall.is_used(nc, nr)
                                || grid.is_solid(nc, nr)
                                || !has_floor_below(grid, nc, nr)
                            {
                                continue;
                            }
                            wall.mark_used(nc, nr);
                            apply_cell_effect(
                                commands,
                                grid,
                                fb,
                                vfx_sprites,
                                enemy_shots,
                                freezes,
                                mooks,
                                cages,
                                player_q,
                                active_bro_id,
                                wall,
                                nc,
                                nr,
                                1,
                                0,
                            );
                            next.push(FloodPoint {
                                col: nc,
                                row: nr,
                                dir_col: 1,
                                dir_row: 0,
                            });
                            spawned_any = true;
                        }
                    }
                }
            }
        }
    }

    wall.active = next;
    if spawned_any {
        match wall.params.effect {
            FloodEffect::Fire => {
                emit_sfx(&mut fb.sfx, Sfx::Flame);
                if let Some(sh) = fb.shake.as_deref_mut() {
                    sh.add(STEP_SHAKE);
                }
            }
            FloodEffect::Blast => {
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                if let Some(sh) = fb.shake.as_deref_mut() {
                    sh.add(STEP_SHAKE);
                }
            }
            FloodEffect::Freeze => {
                emit_sfx(&mut fb.sfx, Sfx::Electric);
            }
            FloodEffect::HolyWater => {
                if let Some(sh) = fb.shake.as_deref_mut() {
                    sh.add(STEP_SHAKE);
                }
            }
            FloodEffect::Mark => {}
        }
    } else if wall.params.effect != FloodEffect::HolyWater || wall.dir != WallDir::Any {
        wall.max_time = 0.0;
    }
}

fn flush_burn_blocks(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    wall: &mut FlameWallExplosion,
) {
    if wall.burn_blocks.is_empty() || wall.params.block_damage <= 0 {
        wall.burn_blocks.clear();
        return;
    }
    let dmg = wall.params.block_damage;
    let blocks = std::mem::take(&mut wall.burn_blocks);
    for (col, row) in blocks {
        if col >= 0 && row >= 0 {
            let pos = Vec2::new(col as f32 * TILE, row as f32 * TILE);
            damage_single_cell(commands, grid, fb, col as usize, row as usize, pos, dmg);
        }
    }
}

fn flame_wall_owned_by(params: &FlameWallParams, active_bro_id: usize) -> bool {
    match params.effect {
        FloodEffect::Fire if params.burn_ground => active_bro_id == 18,
        FloodEffect::Fire => matches!(active_bro_id, 25 | 27),
        FloodEffect::Blast | FloodEffect::Freeze => active_bro_id == 36,
        FloodEffect::HolyWater => active_bro_id == 39,
        FloodEffect::Mark => active_bro_id == 29,
    }
}

/// Steps all active [`FlameWallExplosion`] flood-fill waves and [`MatildaTarget`] marks.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_flame_walls(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut env: BroEntityEnv,
    mut freezes: Option<MessageWriter<FreezePulse>>,
    mut matilda_rng: Local<u32>,
    mut walls: Query<(Entity, &mut FlameWallExplosion)>,
    mut matilda_targets: Query<
        (Entity, &mut MatildaTarget, &mut Transform),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
            Without<Player>,
        ),
    >,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<crate::doodads::EnemyBullet>,
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
        ),
    >,
    mut mooks: Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
            Without<crate::doodads::Cage>,
        ),
    >,
    cages: Query<
        (Entity, &crate::doodads::Cage, &Transform),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<Player>,
        ),
    >,
    mut player_q: Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
) {
    if env.paused() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let active_bro_opt = env.active_bro.as_deref().map(|a| a.0.id);
    let active_bro_id = active_bro_opt.unwrap_or(0);
    let is_brofessional = env.owner_is(29);
    let vfx_sprites = env.vfx_sprites.as_deref();
    let fb = &mut env.fb;
    let mut shots: Vec<(Entity, Vec2, bool)> = enemy_bullets
        .iter()
        .map(|(e, tf)| (e, tf.translation.truncate(), false))
        .collect();

    for (entity, mut wall) in &mut walls {
        if active_bro_opt.is_some_and(|id| !flame_wall_owned_by(wall.params, id)) {
            despawn_puddle_visuals(&mut commands, &mut wall);
            commands.entity(entity).try_despawn();
            continue;
        }
        let is_holy = wall.params.effect == FloodEffect::HolyWater;
        if !wall.initialized {
            wall.initialized = true;
            let gw = grid.width as i32;
            let gh = grid.height as i32;
            let col = world_to_cell(wall.origin.x);
            let row = world_to_cell(wall.origin.y);
            wall.start_col = col;
            wall.start_row = row;
            let (min_c, max_c, min_r, max_r) = match wall.params.shape {
                FloodShape::Cross { range } => (
                    (col - range).clamp(0, gw),
                    (col + range + 1).clamp(0, gw),
                    (row - range).clamp(0, gh),
                    (row + range + 1).clamp(0, gh),
                ),
                FloodShape::Floor => (
                    (col - wall.params.max_columns).clamp(0, gw),
                    (col + wall.params.max_columns + 1).clamp(0, gw),
                    (row - wall.params.max_rows).clamp(0, gh),
                    (row + wall.params.max_rows + 1).clamp(0, gh),
                ),
                FloodShape::Open
                    if !matches!(wall.params.effect, FloodEffect::Fire | FloodEffect::Mark) =>
                {
                    (
                        (col - wall.params.max_columns).clamp(0, gw),
                        (col + wall.params.max_columns + 1).clamp(0, gw),
                        (row - wall.params.max_rows).clamp(0, gh),
                        (row + wall.params.max_rows + 1).clamp(0, gh),
                    )
                }
                FloodShape::Open => {
                    let (mc, xc) = match wall.dir {
                        WallDir::Right => (
                            col.clamp(0, gw),
                            (col + wall.params.max_columns + 1).clamp(0, gw),
                        ),
                        WallDir::Left => (
                            (col - wall.params.max_columns).clamp(0, gw),
                            (col + 1).clamp(0, gw),
                        ),
                        WallDir::Any => (
                            (col - wall.params.max_columns).clamp(0, gw),
                            (col + wall.params.max_columns + 1).clamp(0, gw),
                        ),
                    };
                    (
                        mc,
                        xc,
                        row.clamp(0, gh),
                        (row + wall.params.max_rows).clamp(0, gh),
                    )
                }
            };
            wall.min_col = min_c;
            wall.max_col = max_c;
            wall.min_row = min_r;
            wall.max_row = max_r;
            wall.explosions_remaining = wall.params.total as i32;
            wall.max_time = if is_holy {
                HOLY_WATER_MAX_TIME
            } else {
                wall.params.total as f32 * wall.params.rate
            };
            wall.elapsed = 0.0;
            wall.counter = 0.0;
            wall.bless_timer = 0.0;

            if min_c >= max_c
                || min_r >= max_r
                || col < min_c
                || col >= max_c
                || row < min_r
                || row >= max_r
            {
                commands.entity(entity).try_despawn();
                continue;
            }
            let cells = ((max_c - min_c) * (max_r - min_r)) as usize;
            wall.used = vec![false; cells];
            wall.mark_used(col, row);
            if is_holy && !grid.is_solid(col, row) && has_floor_below(&grid, col, row) {
                wall.persistent.push((col, row));
                let ve = spawn_puddle_visual(&mut commands, col, row, 0.0);
                wall.puddle_visuals.push(((col, row), ve));
            }
            if matches!(wall.params.effect, FloodEffect::Fire | FloodEffect::Mark)
                && wall.dir == WallDir::Any
            {
                let rows = (wall.params.max_rows - 1).max(1);
                for i in 0..rows {
                    let r = row + i;
                    if r >= min_r && r < max_r {
                        wall.mark_used(col, r);
                        wall.active.push(FloodPoint {
                            col,
                            row: r,
                            dir_col: 0,
                            dir_row: 0,
                        });
                    }
                }
            } else {
                wall.active.push(FloodPoint {
                    col,
                    row,
                    dir_col: 0,
                    dir_row: 0,
                });
            }
            if wall.params.effect == FloodEffect::Freeze {
                // Freeze units directly on the impact cell immediately as well.
                apply_cell_effect(
                    &mut commands,
                    &mut grid,
                    fb,
                    vfx_sprites,
                    &mut shots,
                    &mut freezes,
                    &mut mooks,
                    &cages,
                    &mut player_q,
                    active_bro_id,
                    &mut wall,
                    col,
                    row,
                    0,
                    0,
                );
            }
            run_points(
                &mut commands,
                &mut grid,
                fb,
                vfx_sprites,
                &mut shots,
                &mut freezes,
                &mut mooks,
                &cages,
                &mut player_q,
                active_bro_id,
                &mut wall,
            );
            if is_holy {
                bless_hero_in_puddle(&wall, fb, &player_q);
            }
            if wall.params.effect == FloodEffect::Blast && wall.params.block_damage > 0 {
                // `BombermanStyleExplosion.EffectFirstUpdate` (`BombermanStyleExplosion.cs:23-32`):
                // origin cell `damage_ground` `groundDamageAmount + 3` (`6`) in radius `16`.
                let origin_center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                damage_ground_range(
                    &mut commands,
                    &mut grid,
                    fb,
                    origin_center,
                    BLAST_GROUND_RADIUS,
                    wall.params.block_damage + 3,
                );
                let r2 = BLAST_SHOT_HIT_RADIUS * BLAST_SHOT_HIT_RADIUS;
                for (shot_entity, shot_pos, dead) in shots.iter_mut() {
                    if !*dead && shot_pos.distance_squared(origin_center) <= r2 {
                        *dead = true;
                        commands.entity(*shot_entity).try_despawn();
                        emit_vfx(&mut fb.vfx, VfxEvent::WhitePop { pos: *shot_pos });
                    }
                }
            }
            flush_burn_blocks(&mut commands, &mut grid, fb, &mut wall);
            let done = if is_holy {
                wall.elapsed > wall.max_time
                    || (wall.active.is_empty() && wall.persistent.is_empty())
            } else {
                wall.elapsed > wall.max_time
                    || wall.explosions_remaining <= 0
                    || wall.active.is_empty()
            };
            if done {
                despawn_puddle_visuals(&mut commands, &mut wall);
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        wall.elapsed += dt;
        wall.counter += dt;
        if wall.counter >= wall.params.rate {
            wall.counter -= wall.params.rate;
            if !is_holy || (!wall.active.is_empty() && wall.explosions_remaining > 0) {
                run_points(
                    &mut commands,
                    &mut grid,
                    fb,
                    vfx_sprites,
                    &mut shots,
                    &mut freezes,
                    &mut mooks,
                    &cages,
                    &mut player_q,
                    active_bro_id,
                    &mut wall,
                );
            }
        }
        if is_holy {
            // `HolyWaterExplosion.Update` (`HolyWaterExplosion.cs:51-57`):
            // drop any wet cell whose supporting floor block disappeared.
            let w = &mut *wall;
            w.persistent
                .retain(|&(c, r)| r > 0 && grid.is_solid(c, r - 1));
            w.puddle_visuals.retain(|&(cell, ve)| {
                if w.persistent.contains(&cell) {
                    true
                } else {
                    commands.entity(ve).try_despawn();
                    false
                }
            });

            // `HolyWaterExplosion.Update` (`HolyWaterExplosion.cs:40-49`):
            // every `0.2 s`, bless heroes within `24 px` of any wet cell (`blessed = 1.7 s`).
            wall.bless_timer += dt;
            if wall.bless_timer >= HOLY_WATER_BLESS_INTERVAL {
                wall.bless_timer -= HOLY_WATER_BLESS_INTERVAL;
                bless_hero_in_puddle(&wall, fb, &player_q);
            }
        }
        flush_burn_blocks(&mut commands, &mut grid, fb, &mut wall);
        let done = if is_holy {
            wall.elapsed > wall.max_time || (wall.active.is_empty() && wall.persistent.is_empty())
        } else {
            wall.elapsed > wall.max_time || wall.explosions_remaining <= 0 || wall.active.is_empty()
        };
        if done {
            despawn_puddle_visuals(&mut commands, &mut wall);
            commands.entity(entity).try_despawn();
        }
    }

    // Step active `MatildaTarget` marks (`MatildaTarget.cs:29-62`); despawn all
    // marks immediately when Brofessional is no longer the active bro.
    if !is_brofessional {
        for (te, _, _) in &mut matilda_targets {
            commands.entity(te).try_despawn();
        }
        return;
    }

    for (te, mut mt, mut ttf) in &mut matilda_targets {
        if let Ok((_, mook, extra, mtf)) = mooks.get(mt.victim) {
            if !mook.alive {
                commands.entity(te).try_despawn();
                continue;
            }
            let mfeet = mtf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            ttf.translation.x = mfeet.x;
            ttf.translation.y = mfeet.y + 8.0;
            mt.delay -= dt;
            if mt.delay <= 0.0 {
                let hit_pos = mfeet + Vec2::new(0.0, 8.0);
                spawn_strike(
                    &mut commands,
                    "matilda_shot",
                    hit_pos,
                    Vec2::splat(6.0),
                    MATILDA_UNIT_DAMAGE,
                    1,
                    Vec2::new(MATILDA_FORCE_X * mt.dir, MATILDA_FORCE_Y),
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::WhitePop {
                        pos: hit_pos + Vec2::new(0.0, 2.0),
                    },
                );
                emit_sfx(&mut fb.sfx, Sfx::Sniper);
                mt.shots_left = mt.shots_left.saturating_sub(1);
                let cur_hp = extra.map(|e| e.hp).unwrap_or(1);
                if cur_hp > MATILDA_UNIT_DAMAGE && mt.shots_left > 0 {
                    mt.delay = MATILDA_FOLLOWUP_MIN
                        + next_unit(&mut matilda_rng)
                            * (MATILDA_FOLLOWUP_MAX - MATILDA_FOLLOWUP_MIN);
                } else {
                    commands.entity(te).try_despawn();
                }
            }
        } else if let Ok((_, cage, ctf)) = cages.get(mt.victim) {
            if cage.broken {
                commands.entity(te).try_despawn();
                continue;
            }
            let cpos = ctf.translation.truncate();
            ttf.translation.x = cpos.x;
            ttf.translation.y = cpos.y;
            mt.delay -= dt;
            if mt.delay <= 0.0 {
                spawn_strike(
                    &mut commands,
                    "matilda_obj",
                    cpos,
                    Vec2::splat(8.0),
                    MATILDA_OBJECT_DAMAGE,
                    1,
                    Vec2::ZERO,
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::WhitePop {
                        pos: cpos + Vec2::new(0.0, 2.0),
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BarrelSparks {
                        pos: cpos + Vec2::new(0.0, 2.0),
                    },
                );
                emit_sfx(&mut fb.sfx, Sfx::Sniper);
                commands.entity(te).try_despawn();
            }
        } else {
            commands.entity(te).try_despawn();
        }
    }
}
