//! Deterministic local Client-Side Prediction and Server Reconciliation for
//! the local player's bro (`Hero.IsMine` feel with 0 ms input latency).

use bevy::prelude::*;
use platformer_core::net::{InputHistory, decay_visual_offset, reconcile_position};

use crate::input::PlayerInput;
use crate::player::TERRAIN_HALF;
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};

const MAX_PRED_DT: f32 = 0.0334;
const RUN_ACCEL: f32 = 220.0;
const RUN_REVERSE_ACCEL: f32 = 286.0;
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const DASH_SPEED_MULT: f32 = 1.33;
const RECONCILE_DEADZONE: f32 = 2.0;
const RECONCILE_SNAP_DIST: f32 = 48.0;
const VISUAL_DECAY_RATE: f32 = 18.0;

/// Minimal kinematic state tracked locally by Client-Side Prediction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PredictedState {
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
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

/// Steps one tick of Broforce hero horizontal + jump + gravity kinematics
/// against `TerrainGrid` (`TestVanDammeAnim` / `BroBase` formulas).
pub fn step_predicted_bro(
    state: &mut PredictedState,
    grid: &TerrainGrid,
    input: &PlayerInput,
    run_speed: f32,
    jump_force: f32,
    dt: f32,
) {
    let t = dt.clamp(0.0, MAX_PRED_DT);
    if t <= 0.0 {
        return;
    }

    let on_solid = standing_on_solid(grid, state.pos, TERRAIN_HALF.x);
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
    }

    state.vel.y = (state.vel.y - GRAVITY * t).max(-520.0);

    let delta = state.vel * t;
    let (new_pos, hit_x, hit_y) = move_and_collide(grid, state.pos, TERRAIN_HALF, delta);
    state.pos = new_pos;
    if hit_x {
        state.vel.x = 0.0;
    }
    if hit_y {
        if state.vel.y < 0.0 {
            state.grounded = true;
        }
        state.vel.y = 0.0;
    } else if !standing_on_solid(grid, state.pos, TERRAIN_HALF.x) {
        state.grounded = false;
    }
}

/// Reconciles local predicted state against an authoritative Host snapshot:
/// acknowledges `last_input_seq`, replays all remaining unacknowledged inputs
/// over `TerrainGrid`, and updates `visual_offset` smoothly.
#[allow(clippy::too_many_arguments)]
pub fn reconcile_local_bro(
    current_pred: &mut Option<PredictedState>,
    visual_offset: &mut Vec2,
    history: &mut InputHistory<PlayerInput>,
    grid: &TerrainGrid,
    auth_pos: Vec2,
    auth_vel: Vec2,
    auth_facing: f32,
    auth_grounded: bool,
    last_input_seq: u32,
    run_speed: f32,
    jump_force: f32,
) {
    history.ack(last_input_seq);
    let mut replayed = PredictedState {
        pos: auth_pos,
        vel: auth_vel,
        facing: auth_facing,
        grounded: auth_grounded,
    };
    for rec in history.unacked() {
        step_predicted_bro(
            &mut replayed,
            grid,
            &rec.input,
            run_speed,
            jump_force,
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

/// Decays residual reconciliation offset smoothly toward zero each frame.
pub fn tick_visual_offset(offset: Vec2, dt: f32) -> Vec2 {
    decay_visual_offset(offset, dt, VISUAL_DECAY_RATE)
}
