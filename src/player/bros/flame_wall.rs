//! Shared `FlameWallExplosion` / `FlashBangExplosion` / `BombermanStyleExplosion`
//! flood-fill system used by Ellen Ripbro (`id = 18`), Demolition Bro (`id = 36`),
//! and later liftoff/flooding specials (T6.2, T6.4).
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

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{
    ActiveBroDef, FreezePulse, MAX_DT, Player, PlayerFeedback, PlayerLife, SPRITE_OFFSET_Y,
};
use super::{damage_ground, damage_single_cell, demolition_bro, spawn_strike};

const UNIT_HIT_RADIUS: f32 = 12.0;
const SHOT_HIT_RADIUS: f32 = 9.0;
const BLAST_SHOT_HIT_RADIUS: f32 = 16.0;
const BLAST_GROUND_RADIUS: f32 = 16.0;
const BLAST_BONUS_KNOCK_RADIUS: f32 = 32.0;
const BLAST_BONUS_KNOCK_Y: f32 = 100.0;
const FREEZE_RADIUS: f32 = 24.0;
const FREEZE_PANIC_RADIUS: f32 = 32.0;
const FREEZE_DURATION: f32 = 2.5;
const MAX_PUFF_DELAY: f32 = 0.04;
const FORCE_DAMAGE_GROUND_CHANCE: f32 = 0.15;
const STEP_SHAKE: f32 = 0.2;

/// Flood expansion topology (`FlameWallExplosion` and subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodShape {
    /// Standard directional cell flood (`FlameWallExplosion.RunPoints` / `FlashBangExplosion.RunPoints`).
    Open,
    /// Four-way cardinal cross limited to `range` cells along origin row/col (`BombermanStyleExplosion.RunPoints`).
    Cross { range: i32 },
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
                counter: 0.0,
                elapsed: 0.0,
                max_time: params.total as f32 * params.rate,
                explosions_remaining: params.total as i32,
                rng: seed,
            },
            Transform::from_xyz(origin.x, origin.y, 0.0),
        ))
        .id()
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
    enemy_shots: &mut [(Entity, Vec2, bool)],
    freezes: &mut Option<MessageWriter<FreezePulse>>,
    mooks: &mut Query<
        (
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
        ),
    >,
    player_q: &mut Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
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
            for (mut mook, _, mtf) in mooks.iter_mut() {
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
                damage_ground(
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
            for (mut mook, extra, mtf) in mooks.iter_mut() {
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
    }
    wall.explosions_remaining -= 1;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run_points(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    enemy_shots: &mut [(Entity, Vec2, bool)],
    freezes: &mut Option<MessageWriter<FreezePulse>>,
    mooks: &mut Query<
        (
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
        ),
    >,
    player_q: &mut Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
        ),
    >,
    active_bro_id: usize,
    wall: &mut FlameWallExplosion,
) {
    let prev = std::mem::take(&mut wall.active);
    let mut next: Vec<FloodPoint> = Vec::with_capacity(prev.len() * 2);
    let mut spawned_any = false;

    match wall.params.shape {
        FloodShape::Open if wall.params.effect == FloodEffect::Fire => {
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
                                    enemy_shots,
                                    freezes,
                                    mooks,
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
                                    enemy_shots,
                                    freezes,
                                    mooks,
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
                        enemy_shots,
                        freezes,
                        mooks,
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
                        enemy_shots,
                        freezes,
                        mooks,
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
        }
    } else {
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

/// Steps all active [`FlameWallExplosion`] flood-fill waves.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_flame_walls(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    active_bro: Option<Res<ActiveBroDef>>,
    mut freezes: Option<MessageWriter<FreezePulse>>,
    mut walls: Query<(Entity, &mut FlameWallExplosion)>,
    enemy_bullets: Query<
        (Entity, &Transform),
        (
            With<crate::doodads::EnemyBullet>,
            Without<FlameWallExplosion>,
        ),
    >,
    mut mooks: Query<
        (
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<Player>,
        ),
    >,
    mut player_q: Query<
        (&mut Player, &Transform, Option<&PlayerLife>),
        (
            Without<FlameWallExplosion>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
        ),
    >,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let active_bro_id = active_bro.map(|a| a.0.id).unwrap_or(0);
    let mut shots: Vec<(Entity, Vec2, bool)> = enemy_bullets
        .iter()
        .map(|(e, tf)| (e, tf.translation.truncate(), false))
        .collect();

    for (entity, mut wall) in &mut walls {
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
                FloodShape::Open if wall.params.effect != FloodEffect::Fire => (
                    (col - wall.params.max_columns).clamp(0, gw),
                    (col + wall.params.max_columns + 1).clamp(0, gw),
                    (row - wall.params.max_rows).clamp(0, gh),
                    (row + wall.params.max_rows + 1).clamp(0, gh),
                ),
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
            wall.max_time = wall.params.total as f32 * wall.params.rate;
            wall.elapsed = 0.0;
            wall.counter = 0.0;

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
            if wall.params.effect == FloodEffect::Fire && wall.dir == WallDir::Any {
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
                    &mut fb,
                    &mut shots,
                    &mut freezes,
                    &mut mooks,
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
                &mut fb,
                &mut shots,
                &mut freezes,
                &mut mooks,
                &mut player_q,
                active_bro_id,
                &mut wall,
            );
            if wall.params.effect == FloodEffect::Blast && wall.params.block_damage > 0 {
                // `BombermanStyleExplosion.EffectFirstUpdate` (`BombermanStyleExplosion.cs:23-32`):
                // origin cell `damage_ground` `groundDamageAmount + 3` (`6`) in radius `16`.
                let origin_center = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                damage_ground(
                    &mut commands,
                    &mut grid,
                    &mut fb,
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
            flush_burn_blocks(&mut commands, &mut grid, &mut fb, &mut wall);
            if wall.elapsed > wall.max_time
                || wall.explosions_remaining <= 0
                || wall.active.is_empty()
            {
                commands.entity(entity).try_despawn();
            }
            continue;
        }

        wall.elapsed += dt;
        wall.counter += dt;
        if wall.counter >= wall.params.rate {
            wall.counter -= wall.params.rate;
            run_points(
                &mut commands,
                &mut grid,
                &mut fb,
                &mut shots,
                &mut freezes,
                &mut mooks,
                &mut player_q,
                active_bro_id,
                &mut wall,
            );
        }
        flush_burn_blocks(&mut commands, &mut grid, &mut fb, &mut wall);
        if wall.elapsed > wall.max_time || wall.explosions_remaining <= 0 || wall.active.is_empty()
        {
            commands.entity(entity).try_despawn();
        }
    }
}
