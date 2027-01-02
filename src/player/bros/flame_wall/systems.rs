//! Runtime update system stepping active [`FlameWallExplosion`] waves and [`MatildaTarget`] marks.

use bevy::prelude::*;

use crate::audio::Turns;
use crate::coop::PlayerSlot;
use crate::parallax::TILE;
use crate::player::bros::damage_ground_range;
use crate::player::{
    BroEntityEnv, EnemyExplosion, FreezePulse, MAX_DT, Player, PlayerLife, emit_missile_hit,
};
use crate::terrain::TerrainGrid;

use super::effects::{apply_cell_effect, bless_hero_in_puddle, step_matilda_targets};
use super::flood::run_points;
use super::{
    BLAST_GROUND_RADIUS, BLAST_SHOT_HIT_RADIUS, FlameWallExplosion, FloodEffect, FloodPoint,
    FloodShape, HOLY_WATER_BLESS_INTERVAL, HOLY_WATER_MAX_TIME, MatildaTarget, WallDir,
    despawn_puddle_visuals, flame_wall_owned_by, has_floor_below, scorch_hero, spawn_puddle_visual,
    world_to_cell,
};

/// Steps all active [`FlameWallExplosion`] flood-fill waves and [`MatildaTarget`] marks.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_flame_walls(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut env: BroEntityEnv,
    mut freezes: Option<MessageWriter<FreezePulse>>,
    mut enemy_booms: Option<MessageWriter<EnemyExplosion>>,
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
) {
    if env.paused() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let bros = &env.bros;
    let vfx_sprites = env.vfx_sprites.as_deref();
    let fb = &mut env.fb;

    let mut turns = Turns::start(&fb.sfx);
    for (entity, mut wall) in &mut walls {
        turns.pass(&fb.sfx, &mut fb.voices, wall.owner);
        let owner = bros.def(wall.owner);
        if owner.is_some_and(|def| !flame_wall_owned_by(wall.params, def.id)) {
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
                    &mut freezes,
                    &mut mooks,
                    &cages,
                    &mut player_q,
                    bros,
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
                &mut freezes,
                &mut mooks,
                &cages,
                &mut player_q,
                bros,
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
                    &mut grid,
                    fb,
                    origin_center,
                    BLAST_GROUND_RADIUS,
                    wall.params.block_damage + 3,
                );
                emit_missile_hit(
                    &mut fb.missile_hits,
                    origin_center,
                    Vec2::splat(BLAST_SHOT_HIT_RADIUS),
                    wall.params.block_damage,
                    0.1,
                );
            }
            scorch_hero(&mut enemy_booms, &mut wall);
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
                    &mut freezes,
                    &mut mooks,
                    &cages,
                    &mut player_q,
                    bros,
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
        scorch_hero(&mut enemy_booms, &mut wall);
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
    turns.pass(&fb.sfx, &mut fb.voices, PlayerSlot::P1);

    step_matilda_targets(
        &mut commands,
        dt,
        bros,
        fb,
        &mut matilda_rng,
        &mut matilda_targets,
        &mooks,
        &cages,
    );
}
