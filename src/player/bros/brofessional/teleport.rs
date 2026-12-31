use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::player::TERRAIN_HALF;
use crate::player::bros::BroCtx;
use crate::terrain::{
    TerrainGrid, collides_solid_centered, standing_on_solid, sweep_solid_centered,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{BrofessionalState, HALF_WIDTH, HEAD_HEIGHT, TELEPORT_LUNGE_SPEED, get_col, get_row};

const TELEPORT_ARRIVAL_OFFSET: f32 = 15.0;
const POST_TELEPORT_INVULN: f32 = 0.25;

fn is_solid_world(grid: &TerrainGrid, x: f32, y: f32) -> bool {
    let col = get_col(x);
    let row = get_row(y);
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return true;
    }
    grid.is_solid(col, row)
}

fn teleport_pos_clear(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world = grid.world_size();
    if feet.x < TERRAIN_HALF.x
        || feet.x > world.x - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world.y
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

/// Returns `true` when fewer than `max_solid` solid cells stand at hero waist row
/// between `from.x` and `x` (`TheBrofessional.CanTeleportTo`, `TheBrofessional.cs:189-231`).
pub(super) fn can_teleport_to(grid: &TerrainGrid, from: Vec2, x: f32, max_solid: u32) -> bool {
    let target_col = get_col(x);
    let mut cur_col = get_col(from.x);
    // `TestVanDammeAnim.cs:1322`: `row = (int)(Y + 12f) / 16`.
    let row = ((from.y + 12.0) / TILE).floor() as i32;
    let mut solid_count = 0u32;
    if target_col < cur_col {
        let mut steps = 0;
        while cur_col > target_col && steps < 40 {
            cur_col -= 1;
            if grid.is_solid(cur_col, row) {
                solid_count += 1;
            }
            if solid_count >= max_solid {
                return false;
            }
            steps += 1;
        }
    } else if target_col > cur_col {
        let mut steps = 0;
        while cur_col < target_col && steps < 40 {
            cur_col += 1;
            if grid.is_solid(cur_col, row) {
                solid_count += 1;
            }
            if solid_count >= max_solid {
                return false;
            }
            steps += 1;
        }
    }
    true
}

fn find_floor_below(grid: &TerrainGrid, x: f32, y: f32, dist: f32) -> bool {
    sweep_solid_centered(
        grid,
        Vec2::new(x, y),
        Vec2::new(x, y - dist),
        Vec2::splat(1.0),
    )
}

fn raycast_wall_x(grid: &TerrainGrid, start: Vec2, dir: f32, dist: f32) -> Option<f32> {
    let steps = (dist.ceil() as i32).max(1);
    for i in 1..=steps {
        let d = (i as f32).min(dist);
        let px = start.x + dir * d;
        if is_solid_world(grid, px, start.y) {
            let col = get_col(px);
            let edge = if dir > 0.0 {
                col as f32 * TILE - TILE * 0.5
            } else {
                col as f32 * TILE + TILE * 0.5
            };
            return Some(edge);
        }
    }
    None
}

fn find_nearby_mook(
    enemies: &[(Entity, Vec2)],
    x_range: f32,
    y_range: f32,
    from: Vec2,
    dir: f32,
) -> Option<(Entity, Vec2)> {
    let mut best: Option<(f32, Entity, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(e, feet) in enemies {
        let dx = feet.x - from.x;
        let same_side = if dir > 0.0 { dx >= 0.0 } else { dx < 0.0 };
        if dx.abs() <= x_range && same_side {
            let dy = feet.y - from.y;
            if dy.abs() <= y_range {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _, _)| dist < b) {
                    best = Some((dist, e, feet));
                }
            }
        }
    }
    best.map(|(_, e, feet)| (e, feet))
}

fn find_nearby_mook_vertical(
    enemies: &[(Entity, Vec2)],
    x_range: f32,
    y_range: f32,
    from: Vec2,
    vdir: f32,
) -> Option<(Entity, Vec2)> {
    let mut best: Option<(f32, Entity, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(e, feet) in enemies {
        let dx = feet.x - from.x;
        if dx.abs() <= x_range {
            let dy = feet.y - from.y;
            let same_dir = if vdir > 0.0 { dy > 0.0 } else { dy < 0.0 };
            if dy.abs() <= y_range && same_dir {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _, _)| dist < b) {
                    best = Some((dist, e, feet));
                }
            }
        }
    }
    best.map(|(_, e, feet)| (e, feet))
}

/// `TheBrofessional.CalculateTeleportTarget` (`TheBrofessional.cs:157-187`).
pub(super) fn calculate_teleport_target(
    ctx: &BroCtx,
    st: &BrofessionalState,
) -> Option<(Entity, Vec2)> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let mut found = if st.pressed_up {
        find_nearby_mook_vertical(enemies, 40.0, 96.0, ctx.pos, 1.0)
    } else if st.pressed_down {
        find_nearby_mook_vertical(enemies, 40.0, 96.0, ctx.pos, -1.0)
    } else {
        None
    };
    let look_dir = if ctx.input.move_x < -0.5 {
        -1.0
    } else if ctx.input.move_x > 0.5 {
        1.0
    } else {
        ctx.player.facing
    };
    let up = ctx.input.move_y > 0.5;
    let down = ctx.input.move_y < -0.5;
    if found.is_none() && !up && !down {
        found = find_nearby_mook(enemies, 160.0, 12.0, ctx.pos, look_dir);
    }
    if found.is_none() && !up && !down {
        found = find_nearby_mook(enemies, 15.0, 12.0, ctx.pos, -look_dir);
    }
    if found.is_none() && !ctx.player.grounded {
        let probe = if ctx.player.vel.y > 20.0 {
            ctx.pos + Vec2::new(0.0, 12.0)
        } else if ctx.player.vel.y < -20.0 {
            ctx.pos - Vec2::new(0.0, 12.0)
        } else {
            ctx.pos
        };
        found = find_nearby_mook(enemies, 100.0, 24.0, probe, look_dir);
    }
    found
}

pub(super) fn execute_teleport(
    ctx: &mut BroCtx,
    st: &mut BrofessionalState,
    target_pos: Option<Vec2>,
) {
    let world_w = ctx.grid.world_size().x;
    if let Some(tpos) = target_pos {
        let mut tdir = if st.dir < 0.0 { -1.0 } else { 1.0 };
        if (st.pressed_down || st.pressed_up) && (tpos.y - ctx.pos.y).abs() > 8.0 {
            tdir = (tpos.y - ctx.pos.y).signum();
            if is_solid_world(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
            ) {
                tdir = -tdir;
            }
            if is_solid_world(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
            ) {
                tdir = 0.0;
            }
        } else {
            let ray_dist = (ctx.pos.x - tpos.x).abs() + HALF_WIDTH + TELEPORT_ARRIVAL_OFFSET;
            let wall_between = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + HEAD_HEIGHT - 2.0),
                tdir,
                ray_dist,
            )
            .is_some();
            if wall_between {
                if !is_solid_world(
                    ctx.grid,
                    tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                ) {
                    tdir = -tdir;
                } else if !is_solid_world(
                    ctx.grid,
                    tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                ) {
                    tdir = 0.0;
                }
            } else if !find_floor_below(
                ctx.grid,
                tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET,
                tpos.y + 2.0,
                8.0,
            ) {
                if find_floor_below(
                    ctx.grid,
                    tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET,
                    tpos.y + 2.0,
                    8.0,
                ) {
                    tdir = -tdir;
                } else {
                    tdir = 0.0;
                }
            }
        }

        // Guaranteed non-solid arrival: behind -> in front -> on target -> stay put.
        let primary = Vec2::new(
            (tpos.x + tdir * TELEPORT_ARRIVAL_OFFSET)
                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );
        let alt = Vec2::new(
            (tpos.x - tdir * TELEPORT_ARRIVAL_OFFSET)
                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );
        let on_target = Vec2::new(
            tpos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
            tpos.y,
        );

        let dest = if teleport_pos_clear(ctx.grid, primary) {
            primary
        } else if tdir != 0.0 && teleport_pos_clear(ctx.grid, alt) {
            tdir = -tdir;
            alt
        } else if teleport_pos_clear(ctx.grid, on_target) {
            tdir = 0.0;
            on_target
        } else {
            ctx.pos
        };
        ctx.pos = dest;
        st.dir = tdir;
        ctx.player.vel.x = -tdir * TELEPORT_LUNGE_SPEED;
        if tdir != 0.0 {
            ctx.player.facing = -tdir;
        }
    } else {
        let tdir = if st.dir < 0.0 { -1.0 } else { 1.0 };
        let mut moved = false;
        if st.pressed_up {
            for &(dy, vy) in &[(36.0, 125.0), (48.0, 125.0), (64.0, 160.0), (72.0, 160.0)] {
                let cand = Vec2::new(ctx.pos.x, ctx.pos.y + dy);
                if !is_solid_world(ctx.grid, cand.x, cand.y) && teleport_pos_clear(ctx.grid, cand) {
                    ctx.pos = cand;
                    ctx.player.vel.y = vy;
                    ctx.player.grounded = false;
                    moved = true;
                    break;
                }
            }
        }
        if !moved && st.pressed_down {
            for &dy in &[32.0, 48.0, 63.0] {
                let cand = Vec2::new(ctx.pos.x, ctx.pos.y - dy);
                if !is_solid_world(ctx.grid, cand.x, cand.y) && teleport_pos_clear(ctx.grid, cand) {
                    ctx.pos = cand;
                    ctx.player.grounded = false;
                    moved = true;
                    break;
                }
            }
        }
        if !moved {
            let hit_head = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + HEAD_HEIGHT - 2.0),
                tdir,
                32.0 + HALF_WIDTH,
            );
            let hit_feet = raycast_wall_x(
                ctx.grid,
                Vec2::new(ctx.pos.x, ctx.pos.y + 2.0),
                tdir,
                32.0 + HALF_WIDTH,
            );
            let wall_hit = match (hit_head, hit_feet) {
                (Some(a), Some(b)) => Some(if tdir > 0.0 { a.min(b) } else { a.max(b) }),
                (a, b) => a.or(b),
            };
            if let Some(hit_x) = wall_hit {
                let cand_48 = Vec2::new(
                    (ctx.pos.x + tdir * 48.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                let cand_32 = Vec2::new(
                    (ctx.pos.x + tdir * 32.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                let cand_wall = Vec2::new(
                    (hit_x - tdir * HALF_WIDTH).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                if !is_solid_world(ctx.grid, cand_48.x, cand_48.y + 2.0)
                    && teleport_pos_clear(ctx.grid, cand_48)
                {
                    ctx.pos = cand_48;
                } else if !is_solid_world(ctx.grid, cand_32.x, cand_32.y + 2.0)
                    && teleport_pos_clear(ctx.grid, cand_32)
                {
                    ctx.pos = cand_32;
                } else if teleport_pos_clear(ctx.grid, cand_wall) {
                    ctx.pos = cand_wall;
                }
            } else {
                let cand_32 = Vec2::new(
                    (ctx.pos.x + tdir * 32.0).clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                    ctx.pos.y,
                );
                if teleport_pos_clear(ctx.grid, cand_32) {
                    ctx.pos = cand_32;
                }
            }
        }
        ctx.player.vel.x = 0.0;
    }

    ctx.player.grounded =
        standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) && ctx.player.vel.y <= 0.0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(POST_TELEPORT_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::WhitePop {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}
