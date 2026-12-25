//! Shared `FlameWallExplosion` flood-fill system (`FlameWallExplosion.cs`) used
//! by Ellen Ripbro (`id = 18`) and later liftoff/flooding specials (T5.2, T6.2,
//! T6.4).
//!
//! Sources:
//! - `FlameWallExplosion.cs:117-153` (`Setup`: grid bounds from `Map.GetCollumn`,
//!   `maxCollumns`, `maxRows`, `DirectionEnum`)
//! - `FlameWallExplosion.cs:155-193` (`Start`: initial seed + immediate first
//!   `RunPoints()` step, `constantAttackSound`)
//! - `FlameWallExplosion.cs:225-318` (`RunPoints`: directional neighbour flood
//!   blocked by solid terrain, `burnBlocksInPath`, `SortOfFollow.Shake(0.2f)`,
//!   terminates when no cell is added)
//! - `FlameWallExplosion.cs:320-405` (`CreateFlashBangPoint`: `explosionPuffs`
//!   at `(blocksX + 8, blocksY + 4)` with `vel = (66 * dirCol, 0)` and
//!   `maxPuffDelay = 0.04`, `Map.HitUnits` radius `12` with force
//!   `(25 * dirCol, 100 * dirRow)`, `Map.HitProjectiles` radius `9`,
//!   `Map.BurnBlocksAround`, `Map.DamageDoodads` damage `1` radius `12`)
//! - `FlameWallExplosion.cs:412-441` (`Update`: `explosionRate` step cadence,
//!   `burnBlocksInPathDamage`, despawn on `maxTime` or `explosionsRemaining <= 0`)
//! - `flameWallExplosion` prefab (`maxCollumns = 14`, `maxRows = 3`,
//!   `totalExplosions = 50`, `explosionRate = 0.11`, `damageAmount = 3`,
//!   `damageUnits = 1`, `damageProjectiles = 1`, `burnGround = 1`,
//!   `forceDamageGroundChance = 0.15`, `burnBlocksInPath = 1`,
//!   `burnBlocksInPathDamage = 2`, `screenShake = 1`, `maxPuffDelay = 0.04`,
//!   `explosionPuffs` = `FlameWallTestFlame7`, `FlameWallTestFlame4rendered`,
//!   `FlameWallTestFlame5` at 32×32, 20 frames, `0.0234 s`, `offset.y = +6`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{MAX_DT, PlayerFeedback};
use super::{damage_single_cell, spawn_strike};

const UNIT_HIT_RADIUS: f32 = 12.0;
const SHOT_HIT_RADIUS: f32 = 9.0;
const MAX_PUFF_DELAY: f32 = 0.04;
const FORCE_DAMAGE_GROUND_CHANCE: f32 = 0.15;
const STEP_SHAKE: f32 = 0.2;

/// Flood expansion topology (`FlameWallExplosion` and subclasses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodShape {
    /// Standard directional cell flood (`FlameWallExplosion.RunPoints`).
    Open,
}

/// Per-cell effect payload applied by each newly flooded cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodEffect {
    /// Fire damage, flame wall puffs, optional enemy-shot clearing and ground burn.
    Fire,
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
}

/// Active stepping flood-fill explosion entity (`FlameWallExplosion.cs`).
#[derive(Component, Debug, Clone)]
pub struct FlameWallExplosion {
    pub params: &'static FlameWallParams,
    pub origin: Vec2,
    pub dir: WallDir,
    initialized: bool,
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

#[allow(clippy::too_many_arguments)]
fn apply_cell_effect(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    enemy_shots: &mut [(Entity, Vec2, bool)],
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
    }
    wall.explosions_remaining -= 1;
}

fn run_points(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    enemy_shots: &mut [(Entity, Vec2, bool)],
    wall: &mut FlameWallExplosion,
) {
    let prev = std::mem::take(&mut wall.active);
    let mut next: Vec<FloodPoint> = Vec::with_capacity(prev.len() * 2);
    let mut spawned_any = false;

    match wall.params.shape {
        FloodShape::Open => {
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
    }

    wall.active = next;
    if spawned_any {
        emit_sfx(&mut fb.sfx, Sfx::Flame);
        if let Some(sh) = fb.shake.as_deref_mut() {
            sh.add(STEP_SHAKE);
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
pub fn update_flame_walls(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut walls: Query<(Entity, &mut FlameWallExplosion)>,
    enemy_bullets: Query<(Entity, &Transform), With<crate::doodads::EnemyBullet>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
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
            let (min_c, max_c) = match wall.dir {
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
            let min_r = row.clamp(0, gh);
            let max_r = (row + wall.params.max_rows).clamp(0, gh);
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
            if wall.dir == WallDir::Any {
                let rows = (wall.params.max_rows - 1).max(1);
                for i in 0..rows {
                    let r = row + i;
                    if r >= min_r && r < max_r {
                        wall.mark_used(col, r);
                        wall.active.push(FloodPoint {
                            col,
                            row: r,
                            dir_col: 0,
                        });
                    }
                }
            } else {
                wall.active.push(FloodPoint {
                    col,
                    row,
                    dir_col: 0,
                });
            }
            run_points(&mut commands, &mut grid, &mut fb, &mut shots, &mut wall);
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
            run_points(&mut commands, &mut grid, &mut fb, &mut shots, &mut wall);
        }
        flush_burn_blocks(&mut commands, &mut grid, &mut fb, &mut wall);
        if wall.elapsed > wall.max_time || wall.explosions_remaining <= 0 || wall.active.is_empty()
        {
            commands.entity(entity).try_despawn();
        }
    }
}
