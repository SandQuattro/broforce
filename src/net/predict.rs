//! Deterministic local Client-Side Prediction and Server Reconciliation for
//! the local player's bro (`Hero.IsMine` feel with 0 ms input latency).

use bevy::prelude::*;
use platformer_core::net::{InputHistory, decay_visual_offset, reconcile_position};

use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::player::TERRAIN_HALF;
use crate::terrain::{
    OneWayPlatform, TerrainGrid, land_on_one_way_platforms, move_and_collide,
    standing_on_one_way_platform, standing_on_solid,
};

const MAX_PRED_DT: f32 = 0.0334;
const RUN_ACCEL: f32 = 220.0;
const RUN_REVERSE_ACCEL: f32 = 286.0;
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
/// Matches `TestVanDammeAnim.maxFallSpeed = -400f` (`src/player/update/motion.rs`).
const MAX_FALL_SPEED: f32 = -400.0;
const DASH_SPEED_MULT: f32 = 1.33;
const RECONCILE_DEADZONE: f32 = 0.25;
const RECONCILE_SNAP_DIST: f32 = 48.0;
const VISUAL_DECAY_RATE: f32 = 18.0;

/// Minimal kinematic state tracked locally by Client-Side Prediction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PredictedState {
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub jump_hold: f32,
}

fn accel_right(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > max_speed {
        x = max_speed;
    } else if x < 50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(max_speed);
    }
    x
}

/// Steps one tick of Broforce hero horizontal + variable-hold jump + gravity
/// kinematics against `TerrainGrid`, ladder tops, `OneWayPlatform`s, and map
/// horizontal edges (`TestVanDammeAnim`).
#[allow(clippy::too_many_arguments)]
pub fn step_predicted_bro(
    state: &mut PredictedState,
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    input: &PlayerInput,
    run_speed: f32,
    jump_force: f32,
    jump_time: f32,
    dt: f32,
) {
    let t = dt.clamp(0.0, MAX_PRED_DT);
    if t <= 0.0 {
        return;
    }

    let ignore_one_way = input.move_y < -0.5;
    let on_solid = standing_on_solid(grid, state.pos, TERRAIN_HALF.x)
        || grid.standing_on_ladder_top(state.pos, TERRAIN_HALF.x, ignore_one_way)
        || standing_on_one_way_platform(platforms, state.pos, TERRAIN_HALF.x, ignore_one_way)
            .is_some();
    if state.vel.y <= 0.0 && on_solid {
        state.grounded = true;
    } else if !on_solid {
        state.grounded = false;
    }

    if input.move_x.abs() > 0.05 {
        state.facing = input.move_x.signum();
        let dir = state.facing;
        let mut x = state.vel.x * dir;
        let mut limit = run_speed;
        if input.dash_held && input.move_y >= 0.0 {
            limit *= DASH_SPEED_MULT;
            x = x.max(25.0) + RUN_ACCEL * t;
        }
        state.vel.x = accel_right(x, limit, t) * dir;
    } else if state.grounded {
        state.vel.x *= (1.0 - GROUND_FRICTION * t).max(0.0);
    }

    if state.grounded && (input.jump_just_pressed || input.jump_button_just_pressed) {
        state.vel.y = jump_force;
        state.grounded = false;
        state.jump_hold = jump_time;
    }

    // Authentic `TestVanDammeAnim` jump-hold window: clamp `vel.y >= jump_force`
    // before gravity runs on the same tick (matches `src/player/update/motion.rs`).
    let holding_jump = input.jump_held || (state.jump_hold > 0.0 && input.move_y > 0.0);
    if holding_jump && !state.grounded && state.jump_hold > 0.0 {
        if state.vel.y < jump_force {
            state.vel.y = jump_force;
        }
        state.jump_hold = (state.jump_hold - t).max(0.0);
    } else {
        state.jump_hold = 0.0;
    }
    if !state.grounded {
        state.vel.y = (state.vel.y - GRAVITY * t).max(MAX_FALL_SPEED);
    }

    let prev_pos = state.pos;
    let delta = state.vel * t;
    let (mut new_pos, hit_x, mut hit_y) = move_and_collide(grid, state.pos, TERRAIN_HALF, delta);
    if state.vel.y <= 0.0 {
        if let Some(plat_top) =
            land_on_one_way_platforms(platforms, prev_pos, new_pos, TERRAIN_HALF.x, ignore_one_way)
        {
            new_pos.y = plat_top;
            hit_y = true;
        }
        if let Some(lad_top) =
            grid.land_on_ladder_top(prev_pos, new_pos, TERRAIN_HALF.x, ignore_one_way)
        {
            new_pos.y = new_pos.y.max(lad_top);
            hit_y = true;
        }
    }
    let min_x = grid.left_edge() + TERRAIN_HALF.x;
    let max_x = (grid.width as f32 * TILE - TILE * 0.5 - TERRAIN_HALF.x).max(min_x);
    new_pos.x = new_pos.x.clamp(min_x, max_x);

    state.pos = new_pos;
    if hit_x {
        state.vel.x = 0.0;
    }
    if hit_y {
        if state.vel.y < 0.0 {
            state.grounded = true;
        }
        state.vel.y = 0.0;
        state.jump_hold = 0.0;
    } else if !standing_on_solid(grid, state.pos, TERRAIN_HALF.x)
        && !grid.standing_on_ladder_top(state.pos, TERRAIN_HALF.x, ignore_one_way)
        && standing_on_one_way_platform(platforms, state.pos, TERRAIN_HALF.x, ignore_one_way)
            .is_none()
    {
        state.grounded = false;
    }
}

/// Reconciles local predicted state against an authoritative Host snapshot:
/// acknowledges `last_input_seq`, seeds `jump_hold` from Host's authoritative
/// `auth_jump_hold`, replays all remaining unacknowledged inputs over
/// `TerrainGrid` + `OneWayPlatform`s, and updates `visual_offset` smoothly.
#[allow(clippy::too_many_arguments)]
pub fn reconcile_local_bro(
    current_pred: &mut Option<PredictedState>,
    visual_offset: &mut Vec2,
    history: &mut InputHistory<PlayerInput>,
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    auth_pos: Vec2,
    auth_vel: Vec2,
    auth_facing: f32,
    auth_grounded: bool,
    auth_jump_hold: f32,
    last_input_seq: u32,
    run_speed: f32,
    jump_force: f32,
    jump_time: f32,
) {
    // Before Host has acknowledged a single ClientInput (`seq == 0`), never replay
    // accumulated history on top of `auth_pos` (that would fling the bro across the map).
    if last_input_seq == 0 {
        history.clear();
        *visual_offset = Vec2::ZERO;
        *current_pred = Some(PredictedState {
            pos: auth_pos,
            vel: auth_vel,
            facing: auth_facing,
            grounded: auth_grounded,
            jump_hold: auth_jump_hold,
        });
        return;
    }

    history.ack(last_input_seq);
    let mut replayed = PredictedState {
        pos: auth_pos,
        vel: auth_vel,
        facing: auth_facing,
        grounded: auth_grounded,
        jump_hold: auth_jump_hold,
    };
    for rec in history.unacked() {
        step_predicted_bro(
            &mut replayed,
            grid,
            platforms,
            &rec.input,
            run_speed,
            jump_force,
            jump_time,
            rec.dt,
        );
    }
    if let Some(prev) = *current_pred {
        let (logical, new_off) = reconcile_position(
            prev.pos,
            replayed.pos,
            *visual_offset,
            RECONCILE_DEADZONE,
            RECONCILE_SNAP_DIST,
        );
        replayed.pos = logical;
        *visual_offset = new_off;
    } else {
        *visual_offset = Vec2::ZERO;
    }
    *current_pred = Some(replayed);
}

/// Applies `visual_offset` to `logical_pos` while colliding against `TerrainGrid`
/// so reconciliation smoothing can never draw the hero inside solid blocks.
pub fn safe_visual_pos(grid: &TerrainGrid, logical_pos: Vec2, visual_offset: Vec2) -> Vec2 {
    if visual_offset.length_squared() < 1e-4 {
        return logical_pos;
    }
    let (clamped, _, _) = move_and_collide(grid, logical_pos, TERRAIN_HALF, visual_offset);
    clamped
}

/// Decays residual reconciliation offset smoothly toward zero each frame.
pub fn tick_visual_offset(offset: Vec2, dt: f32) -> Vec2 {
    decay_visual_offset(offset, dt, VISUAL_DECAY_RATE)
}
