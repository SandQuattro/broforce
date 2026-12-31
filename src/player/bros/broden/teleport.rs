use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::hearing::{Whisper, emit_whisper};
use crate::parallax::TILE;
use crate::player::TERRAIN_HALF;
use crate::player::bros::BroCtx;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::BrodenState;

pub(super) const TELEPORT_DOUBLE_TAP_WINDOW: f32 = 0.20;
pub(super) const TELEPORT_FRAME_RATE: f32 = 0.025;
const TELEPORT_POP_VY: f32 = 160.0;

/// Free-cell fallback probes (`Broden.cs:260-320`).
const TELEPORT_FALLBACK_PROBES: &[(f32, f32)] = &[
    (60.0, 0.0),
    (60.0, 16.0),
    (60.0, -16.0),
    (44.0, 0.0),
    (44.0, 16.0),
    (44.0, -16.0),
    (72.0, 0.0),
    (72.0, 16.0),
    (72.0, -16.0),
    (88.0, 0.0),
    (28.0, 0.0),
    (12.0, 0.0),
    (6.0, 0.0),
];

fn get_col(x: f32) -> i32 {
    ((x + 8.0) / TILE).floor() as i32
}

fn get_row(y: f32) -> i32 {
    ((y + 8.0) / TILE).floor() as i32
}

fn is_solid_world(grid: &TerrainGrid, x: f32, y: f32) -> bool {
    let col = get_col(x);
    let row = get_row(y);
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return true;
    }
    grid.is_solid(col, row)
}

fn is_cell_empty(grid: &TerrainGrid, col: i32, row: i32) -> bool {
    if col < 0 || row < 0 || col >= grid.width as i32 || row >= grid.height as i32 {
        return false;
    }
    !grid.is_solid(col, row)
}

fn teleport_pos_clear(grid: &TerrainGrid, feet: Vec2) -> bool {
    let world_w = grid.world_size().x;
    let world_h = grid.world_size().y;
    if feet.x < TERRAIN_HALF.x
        || feet.x > world_w - TERRAIN_HALF.x
        || feet.y < 0.0
        || feet.y + TERRAIN_HALF.y * 2.0 > world_h
    {
        return false;
    }
    !collides_solid_centered(grid, feet + Vec2::new(0.0, TERRAIN_HALF.y), TERRAIN_HALF)
}

pub(super) fn start_teleport(ctx: &mut BroCtx, st: &mut BrodenState) {
    st.teleport_frame = Some(1);
    st.teleport_counter = 0.0;
    st.teleport_to = ctx.pos;
    st.last_down_press = 0.0;
    st.uppercut_frame = None;
    st.spin_frame = None;
    st.spin_up_time = 0.0;
    ctx.player.using_special = false;
    ctx.player.ducking = false;
    ctx.player.on_ladder = false;
    ctx.player.wall_dir = 0;
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(0.5);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ElectricSparks {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}

fn find_nearby_mook(ctx: &BroCtx, x_range: f32, y_range: f32) -> Option<Vec2> {
    let enemies = &ctx.fb.strikes.as_deref()?.enemies;
    let dir = ctx.player.facing;
    let ox = ctx.pos.x + dir * 7.0;
    let oy = ctx.pos.y;
    let mut best: Option<(f32, Vec2)> = None;
    let limit = x_range.max(y_range) + 1.0;
    for &(_, feet) in enemies {
        let dx = feet.x - ox;
        if dx.abs() <= x_range && dx * dir > 0.0 {
            let dy = feet.y - oy;
            if dy.abs() <= y_range {
                let dist = dx.abs() + dy.abs();
                if dist < limit && best.is_none_or(|(b, _)| dist < b) {
                    best = Some((dist, feet));
                }
            }
        }
    }
    best.map(|(_, feet)| feet)
}

pub(super) fn execute_teleport(ctx: &mut BroCtx, st: &mut BrodenState) {
    let dir = ctx.player.facing;
    ctx.player.vel.y = TELEPORT_POP_VY;
    ctx.player.grounded = false;

    let mook = find_nearby_mook(ctx, 32.0, 32.0).or_else(|| find_nearby_mook(ctx, 90.0, 44.0));
    if let Some(mpos) = mook {
        let vanishes = Whisper::Vanishes {
            at: ctx.pos,
            reach: Vec2::splat(48.0),
        };
        emit_whisper(&mut ctx.fb.whispers, vanishes);
        let cand_24 = Vec2::new(mpos.x + dir * 24.0, mpos.y);
        let cand_14 = Vec2::new(mpos.x + dir * 14.0, mpos.y);
        let cand_8 = Vec2::new(mpos.x + dir * 8.0, mpos.y);

        let dest = if !is_solid_world(ctx.grid, mpos.x + dir * 24.0, mpos.y + 1.0)
            && is_solid_world(ctx.grid, mpos.x + dir * 22.0, mpos.y - 8.0)
            && teleport_pos_clear(ctx.grid, cand_24)
        {
            cand_24
        } else if !is_solid_world(ctx.grid, mpos.x + dir * 14.0, mpos.y + 1.0)
            && is_solid_world(ctx.grid, mpos.x + dir * 13.0, mpos.y - 8.0)
            && teleport_pos_clear(ctx.grid, cand_14)
        {
            cand_14
        } else if teleport_pos_clear(ctx.grid, cand_8) {
            cand_8
        } else if teleport_pos_clear(ctx.grid, mpos) {
            mpos
        } else {
            ctx.pos
        };
        ctx.pos = dest;
        st.teleport_to = dest;
        ctx.player.vel.x = 0.0;
        ctx.player.facing = -dir;
    } else {
        // Original quirk (`Broden.cs:260-320`): free-cell probe checks
        // `GetCollumn(X + dx)` without `dir`, then shifts by `dir * dx`.
        let mut dest = ctx.pos;
        for &(dx, dy) in TELEPORT_FALLBACK_PROBES {
            let probe_col = get_col(ctx.pos.x + dx);
            let probe_row = get_row(ctx.pos.y + dy);
            if is_cell_empty(ctx.grid, probe_col, probe_row) {
                let cand = Vec2::new(ctx.pos.x + dir * dx, ctx.pos.y + dy);
                if teleport_pos_clear(ctx.grid, cand) {
                    dest = cand;
                    break;
                }
            }
        }
        ctx.pos = dest;
        st.teleport_to = dest;
    }

    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ElectricSparks {
            pos: ctx.pos + Vec2::new(0.0, 9.0),
        },
    );
}
