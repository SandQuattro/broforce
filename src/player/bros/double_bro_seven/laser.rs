//! Double Bro Seven (`id = 25`) Laser Wrist Watch raycasting and sweep
//! (`DoubleBroSeven.cs:189-254`).

use bevy::prelude::*;

use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::{BroCtx, damage_single_cell, spawn_strike};
use super::DoubleBroSevenState;

pub(super) const LASER_START_ANGLE: f32 = 265.0;
pub(super) const LASER_END_ANGLE: f32 = 120.0;
pub(super) const LASER_START_SPEED: f32 = 120.0;
pub(super) const LASER_ACCEL: f32 = 80.0;
pub(super) const LASER_ORIGIN_OFFSET: Vec2 = Vec2::new(4.0, 11.0);
pub(super) const LASER_WIDTH: f32 = 4.0;

const LASER_STEP_DEG: f32 = 0.33;
const LASER_RANGE: f32 = 350.0;
const LASER_MISS_LEN: f32 = 300.0;
const LASER_MIN_SQ_DIST: f32 = 5.0;
const LASER_CLOSE_DIST: f32 = 15.0;
const LASER_SKIP_ANGLE_MIN: f32 = LASER_START_ANGLE - 45.0;
const LASER_BASE_DAMAGE: i32 = 5;
const LASER_REPEAT_DAMAGE: i32 = 2;

/// Exact 2D grid DDA raycast against solid terrain cells (`(col*16, row*16)`
/// centered, half-size `8 px`). Returns `(cell, distance, hit_point)`.
fn raycast_terrain(
    grid: &TerrainGrid,
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(IVec2, f32, Vec2)> {
    let shift = Vec2::splat(TILE * 0.5);
    let p = origin + shift;
    let mut cx = (p.x / TILE).floor() as i32;
    let mut cy = (p.y / TILE).floor() as i32;

    if cx >= 0
        && cy >= 0
        && (cx as usize) < grid.width
        && (cy as usize) < grid.height
        && grid.is_solid(cx, cy)
    {
        return Some((IVec2::new(cx, cy), 0.0, origin));
    }

    let step_x = if dir.x > 0.0 {
        1
    } else if dir.x < 0.0 {
        -1
    } else {
        0
    };
    let step_y = if dir.y > 0.0 {
        1
    } else if dir.y < 0.0 {
        -1
    } else {
        0
    };

    let t_delta_x = if step_x != 0 {
        (TILE / dir.x).abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if step_y != 0 {
        (TILE / dir.y).abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if step_x > 0 {
        (((cx + 1) as f32 * TILE) - p.x) / dir.x
    } else if step_x < 0 {
        ((cx as f32 * TILE) - p.x) / dir.x
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if step_y > 0 {
        (((cy + 1) as f32 * TILE) - p.y) / dir.y
    } else if step_y < 0 {
        ((cy as f32 * TILE) - p.y) / dir.y
    } else {
        f32::INFINITY
    };

    for _ in 0..64 {
        let dist = if t_max_x < t_max_y {
            let d = t_max_x;
            t_max_x += t_delta_x;
            cx += step_x;
            d
        } else {
            let d = t_max_y;
            t_max_y += t_delta_y;
            cy += step_y;
            d
        };
        if dist > max_dist {
            return None;
        }
        if cx < 0 || cy < 0 || (cx as usize) >= grid.width || (cy as usize) >= grid.height {
            continue;
        }
        if grid.is_solid(cx, cy) {
            return Some((IVec2::new(cx, cy), dist, origin + dir * dist));
        }
    }
    None
}

/// Slab ray-AABB intersection against living Mooks (`feet.x ± 6`, `feet.y..feet.y + 20`).
fn raycast_mook(
    enemies: &[(Entity, Vec2)],
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(Entity, f32, Vec2)> {
    let mut best: Option<(Entity, f32, Vec2)> = None;
    let inv_x = if dir.x.abs() > 1e-6 {
        1.0 / dir.x
    } else {
        f32::INFINITY
    };
    let inv_y = if dir.y.abs() > 1e-6 {
        1.0 / dir.y
    } else {
        f32::INFINITY
    };

    for &(entity, feet) in enemies {
        let min = Vec2::new(feet.x - 6.0, feet.y);
        let max = Vec2::new(feet.x + 6.0, feet.y + 20.0);

        let (tx1, tx2) = if inv_x.is_finite() {
            let a = (min.x - origin.x) * inv_x;
            let b = (max.x - origin.x) * inv_x;
            (a.min(b), a.max(b))
        } else if origin.x >= min.x && origin.x <= max.x {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            continue;
        };

        let (ty1, ty2) = if inv_y.is_finite() {
            let a = (min.y - origin.y) * inv_y;
            let b = (max.y - origin.y) * inv_y;
            (a.min(b), a.max(b))
        } else if origin.y >= min.y && origin.y <= max.y {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            continue;
        };

        let enter = tx1.max(ty1).max(0.0);
        let exit = tx2.min(ty2);
        if exit >= enter && enter <= max_dist && best.is_none_or(|(_, bd, _)| enter < bd) {
            best = Some((entity, enter, origin + dir * enter));
        }
    }
    best
}

/// Sweeps Bond's Laser Watch beam from `st.laser_angle` toward `target_angle`
/// in `0.33 deg` steps (`DoubleBroSeven.cs:189-254`).
pub(super) fn step_laser(ctx: &mut BroCtx, st: &mut DoubleBroSevenState, mut target_angle: f32) {
    if target_angle >= st.laser_angle {
        return;
    }
    let dir = ctx.player.facing;
    let origin = ctx.pos + Vec2::new(LASER_ORIGIN_OFFSET.x * dir, LASER_ORIGIN_OFFSET.y);
    let enemies: Vec<(Entity, Vec2)> = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.enemies.clone())
        .unwrap_or_default();

    let mut hit_anything = false;
    let mut beam_end = st.laser_last_hit.unwrap_or(origin);
    let mut spark_pos: Option<Vec2> = None;
    let mut unit_damage: Vec<(Entity, Vec2, i32)> = Vec::new();

    while st.laser_angle > target_angle && st.laser_angle > LASER_END_ANGLE {
        st.laser_angle -= LASER_STEP_DEG;
        let rad = st.laser_angle.to_radians();
        // `Math.Point3OnCircle(rad, 300f)` + `direction.x = Mathf.Abs(direction.x) * facing`
        // (`Math.cs:50, 91-94`, `DoubleBroSeven.cs:209-210`).
        let ray_dir = Vec2::new(rad.cos().abs() * dir, rad.sin());

        let terrain_hit = raycast_terrain(ctx.grid, origin, ray_dir, LASER_RANGE);
        let mut unit_max_dist = LASER_RANGE;
        if let Some((cell, dist, hit_pos)) = terrain_hit {
            unit_max_dist = dist;
            if dist < LASER_CLOSE_DIST {
                if st.laser_angle > LASER_SKIP_ANGLE_MIN {
                    st.laser_angle -= 4.0;
                    target_angle =
                        (target_angle - 4.0).clamp(-1000.0, st.laser_angle - LASER_STEP_DEG);
                    continue;
                }
                damage_single_cell(
                    ctx.grid,
                    ctx.fb,
                    cell.x as usize,
                    cell.y as usize,
                    hit_pos,
                    LASER_BASE_DAMAGE,
                );
                st.laser_target = None;
                st.laser_unit_target = None;
                st.laser_repeat = 0;
            }
        }

        let unit_hit = raycast_mook(&enemies, origin, ray_dir, unit_max_dist);
        if let Some((entity, _dist, hit_pos)) = unit_hit {
            hit_anything = true;
            beam_end = hit_pos;
            if st
                .laser_last_hit
                .is_none_or(|prev| prev.distance_squared(hit_pos) > LASER_MIN_SQ_DIST)
            {
                st.laser_last_hit = Some(hit_pos);
                spark_pos = Some(hit_pos);
                let dmg = if st.laser_unit_target == Some(entity) {
                    st.laser_repeat = st.laser_repeat.saturating_add(1);
                    LASER_REPEAT_DAMAGE
                } else {
                    st.laser_unit_target = Some(entity);
                    st.laser_target = None;
                    st.laser_repeat = 0;
                    LASER_BASE_DAMAGE
                };
                if let Some(entry) = unit_damage.iter_mut().find(|(e, _, _)| *e == entity) {
                    entry.1 = hit_pos;
                    entry.2 += dmg;
                } else {
                    unit_damage.push((entity, hit_pos, dmg));
                }
            }
        } else if let Some((cell, _dist, hit_pos)) = terrain_hit {
            hit_anything = true;
            beam_end = hit_pos;
            if st
                .laser_last_hit
                .is_none_or(|prev| prev.distance_squared(hit_pos) > LASER_MIN_SQ_DIST)
            {
                st.laser_last_hit = Some(hit_pos);
                spark_pos = Some(hit_pos);
                let dmg = if st.laser_target == Some(cell) {
                    st.laser_repeat = st.laser_repeat.saturating_add(1);
                    LASER_REPEAT_DAMAGE
                } else {
                    st.laser_target = Some(cell);
                    st.laser_unit_target = None;
                    st.laser_repeat = 0;
                    LASER_BASE_DAMAGE
                };
                damage_single_cell(
                    ctx.grid,
                    ctx.fb,
                    cell.x as usize,
                    cell.y as usize,
                    hit_pos,
                    dmg,
                );
            }
        } else {
            st.laser_target = None;
            st.laser_unit_target = None;
            st.laser_repeat = 0;
            hit_anything = false;
        }
    }

    for (_, hit_pos, dmg) in unit_damage {
        spawn_strike(
            ctx.commands,
            "bond_laser",
            hit_pos,
            Vec2::new(10.0, 12.0),
            dmg,
            1,
            Vec2::new(40.0 * dir, 40.0),
        );
    }

    if !hit_anything {
        let rad = st.laser_angle.to_radians();
        let ray_dir = Vec2::new(rad.cos().abs() * dir, rad.sin());
        beam_end = origin + ray_dir * LASER_MISS_LEN;
    }

    st.laser_width = LASER_WIDTH;
    st.laser_beam_end = beam_end;
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::LaserBeam {
            start: origin,
            end: beam_end,
            width: LASER_WIDTH,
            color: Color::srgb(1.0, 0.14, 0.14),
        },
    );
    if let Some(sp) = spark_pos {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: sp });
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::BarrelSparks { pos: sp });
    }
}
