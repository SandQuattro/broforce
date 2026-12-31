//! BroLee 4-way air-dash startup, stepping, and floor-skim predicate.

use bevy::prelude::*;

use crate::player::bros::anderbro::{sonic_boom, touches_ground};
use crate::player::bros::broc_snipes::AttackDir;
use crate::player::bros::{BroCtx, Motion};
use crate::player::{ActiveSpecialBuffs, TERRAIN_HALF};

use super::{
    AIRDASH_DELAY, AIRDASH_DELAY_PULLBACK, AIRDASH_DOWN_TIME_MULT, AIRDASH_MAX_TIME,
    AIRDASH_SIDE_MULT, AIRDASH_UP_TIME_MULT, BroLeeState, clear_airdash_active, with_state,
};

/// Steps active AirDash (`TestVanDammeAnim.RunAirDashing`, `TestVanDammeAnim.cs:7138-7260`).
/// Returns `Some(motion)` when AirDash handled this frame's movement.
pub(super) fn step_airdash(
    ctx: &mut BroCtx,
    s: &mut BroLeeState,
    run_speed: f32,
) -> Option<Motion> {
    if s.airdash.time <= 0.0 {
        return None;
    }
    if ctx.player.grounded {
        clear_airdash_active(&mut s.airdash);
        s.airdash.used = [false; 4];
        return None;
    }
    ctx.player.wall_dir = 0;
    let dir_now = s.airdash.dir;
    let going_left = s.airdash.left;
    match dir_now {
        Some(AttackDir::Forward) if going_left => {
            if s.airdash.delay > 0.0 {
                s.airdash.delay -= ctx.t;
                ctx.player.vel = Vec2::new(AIRDASH_DELAY_PULLBACK, 0.0);
                ctx.player.facing = -1.0;
                if s.airdash.delay <= 0.0 {
                    sonic_boom(ctx.fb, ctx.pos, Vec2::X);
                }
            } else if ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, -1) {
                clear_airdash_active(&mut s.airdash);
                return Some(Motion::default());
            } else {
                ctx.player.vel = Vec2::new(-run_speed * AIRDASH_SIDE_MULT, 0.0);
                ctx.player.facing = -1.0;
            }
        }
        Some(AttackDir::Forward) => {
            if s.airdash.delay > 0.0 {
                s.airdash.delay -= ctx.t;
                ctx.player.vel = Vec2::new(-AIRDASH_DELAY_PULLBACK, 0.0);
                ctx.player.facing = 1.0;
                if s.airdash.delay <= 0.0 {
                    sonic_boom(ctx.fb, ctx.pos, Vec2::X);
                }
            } else if ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, 1) {
                clear_airdash_active(&mut s.airdash);
                return Some(Motion::default());
            } else {
                ctx.player.vel = Vec2::new(run_speed * AIRDASH_SIDE_MULT, 0.0);
                ctx.player.facing = 1.0;
            }
        }
        Some(AttackDir::Up) => {
            ctx.player.jump_hold = 0.0;
            ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 1.5);
        }
        Some(AttackDir::Down) => {
            let was_above = ctx.player.vel.y > -50.0;
            let vy = ctx.player.vel.y;
            let next_vy = (vy - 1500.0 * ctx.t + vy.clamp(-1000.0, 18.0) * 20.0 * ctx.t)
                .clamp(ctx.def.max_fall_speed * 1.25, 300.0);
            ctx.player.vel = Vec2::new(0.0, next_vy);
            if was_above && next_vy <= -50.0 {
                sonic_boom(ctx.fb, ctx.pos, Vec2::Y);
            }
        }
        _ => {
            clear_airdash_active(&mut s.airdash);
            return Some(Motion::default());
        }
    }

    s.airdash.time -= ctx.t;
    if s.airdash.time <= 0.0 {
        ctx.player.vel.x = ctx.player.vel.x.clamp(-run_speed, run_speed);
        ctx.player.vel.y = ctx
            .player
            .vel
            .y
            .clamp(ctx.def.max_fall_speed, -ctx.def.max_fall_speed);
        if dir_now == Some(AttackDir::Up) && ctx.player.vel.y > ctx.def.jump_force * 0.8 {
            ctx.player.vel.y = ctx.def.jump_force * 0.8;
        }
        clear_airdash_active(&mut s.airdash);
    }
    Some(Motion {
        gravity: 0.0,
        max_fall: 1.25,
    })
}

/// Starts a 4-way air dash when Melee is pressed with a direction
/// (`BroLee.cs:109-132, 864-898`). `TestVanDammeAnim.Airdash`: a side goes
/// before Down, and Down before Up; in the air every direction works once.
/// Returns `false` when no dash is available so `update_player` falls back to
/// the combat knife.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    with_state(ctx, |ctx, s| {
        if s.special_active {
            return true;
        }
        let on_ground = touches_ground(ctx);
        let free = s.airdash.used.map(|used| !used);
        if ctx.input.move_x > 0.1 && (on_ground || free[2]) {
            start_side_airdash(ctx, s, false);
        } else if ctx.input.move_x < -0.1 && (on_ground || free[3]) {
            start_side_airdash(ctx, s, true);
        } else if ctx.input.move_y < -0.1 && free[1] {
            start_airdash(ctx, s, 1, AttackDir::Down);
            s.airdash.time = AIRDASH_MAX_TIME * AIRDASH_DOWN_TIME_MULT;
            ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 0.8);
        } else if ctx.input.move_y > 0.1 && free[0] {
            start_airdash(ctx, s, 0, AttackDir::Up);
            s.airdash.time = AIRDASH_MAX_TIME * AIRDASH_UP_TIME_MULT;
            ctx.player.vel = Vec2::new(0.0, ctx.def.jump_force * 1.5);
            sonic_boom(ctx.fb, ctx.pos, Vec2::NEG_Y);
        } else {
            // `BroLee.PressHighFiveMelee` (`BroLee.cs:894`): do not knife while dashing.
            return s.airdash.time > 0.0;
        }
        true
    })
}

/// What all four dashes share: `used` index, direction, and `Jumping` state.
fn start_airdash(ctx: &mut BroCtx, s: &mut BroLeeState, idx: usize, dir: AttackDir) {
    s.combo.has_attacked = [false; 3];
    s.combo.attack = None;
    s.combo.attack_frame = 0;
    s.combo.x_extra = 0.0;
    s.airdash.used[idx] = true;
    s.airdash.dir = Some(dir);
    s.airdash.left = idx == 3;
    if dir != AttackDir::Forward {
        s.airdash.delay = 0.0;
    }
    ctx.player.grounded = false;
    ctx.player.ducking = false;
    ctx.player.on_ladder = false;
    ctx.player.jump_hold = 0.0;
}

fn start_side_airdash(ctx: &mut BroCtx, s: &mut BroLeeState, left: bool) {
    start_airdash(ctx, s, if left { 3 } else { 2 }, AttackDir::Forward);
    s.airdash.used[1] = false;
    ctx.player.facing = if left { -1.0 } else { 1.0 };
    if s.airdash.time <= 0.0 {
        ctx.player.vel = Vec2::ZERO;
        s.airdash.delay = AIRDASH_DELAY;
        s.airdash.time = AIRDASH_MAX_TIME + AIRDASH_DELAY;
    } else if s.airdash.delay <= 0.0 {
        s.airdash.time = AIRDASH_MAX_TIME;
        sonic_boom(ctx.fb, ctx.pos, Vec2::X * -ctx.player.facing);
    }
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(s.airdash.delay + 0.02);
    }
}

/// `TestVanDammeAnim.ConstrainToFloor`: a side dash skims the floor without a
/// landing.
pub(crate) fn skims_floor(b: &ActiveSpecialBuffs) -> bool {
    b.bro_lee.airdash.time > 0.0 && b.bro_lee.airdash.dir == Some(AttackDir::Forward)
}
