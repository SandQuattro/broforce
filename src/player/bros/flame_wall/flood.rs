//! Flood-fill expansion topologies (`Open`, `Cross`, `Floor`) for [`FlameWallExplosion`].

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{Bros, PlayerSlot};
use crate::player::{FreezePulse, Player, PlayerFeedback, PlayerLife};
use crate::terrain::TerrainGrid;

use super::effects::apply_cell_effect;
use super::{
    FlameWallExplosion, FloodEffect, FloodPoint, FloodShape, MatildaTarget, STEP_SHAKE, WallDir,
    burn_in_way, has_floor_below,
};

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn run_points(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    vfx_sprites: Option<&crate::vfx::VfxSprites>,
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
        (
            &mut Player,
            &Transform,
            Option<&PlayerLife>,
            Option<&PlayerSlot>,
        ),
        (
            Without<FlameWallExplosion>,
            Without<MatildaTarget>,
            Without<crate::doodads::EnemyBullet>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::Cage>,
        ),
    >,
    bros: &Bros,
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
                                    freezes,
                                    mooks,
                                    cages,
                                    player_q,
                                    bros,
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
                            } else if wall.params.block_damage > 0 {
                                commands.spawn(burn_in_way(wall.params, pt));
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
                                    freezes,
                                    mooks,
                                    cages,
                                    player_q,
                                    bros,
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
                            } else if wall.params.block_damage > 0 {
                                commands.spawn(burn_in_way(wall.params, pt));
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
                        freezes,
                        mooks,
                        cages,
                        player_q,
                        bros,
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
                        freezes,
                        mooks,
                        cages,
                        player_q,
                        bros,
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
                                freezes,
                                mooks,
                                cages,
                                player_q,
                                bros,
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
                                freezes,
                                mooks,
                                cages,
                                player_q,
                                bros,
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
                if !wall.params.hostile || wall.elapsed == 0.0 {
                    emit_sfx(&mut fb.sfx, Sfx::Flame);
                }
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
