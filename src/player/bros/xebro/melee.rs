use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::hearing::{Whisper, emit_whisper};
use crate::terrain::{standing_on_one_way_platform, standing_on_solid, sweep_hit_solid_cell};

use super::super::super::{ActiveSpecialBuffs, TERRAIN_HALF};
use super::super::{BroCtx, punch};
use super::{
    FLIP_FRAME_RATE, FLIP_INVULN, FLIP_JUMP_VY, FLIP_WINDUP_FAST_RATE, FLIP_WINDUP_SLOW_RATE,
};

fn is_ground_below_at_x(ctx: &BroCtx, x_offset: f32) -> bool {
    let probe = Vec2::new(ctx.pos.x + x_offset, ctx.pos.y);
    if standing_on_solid(ctx.grid, probe, 0.5) {
        return true;
    }
    let plats = ctx
        .fb
        .platforms
        .as_deref()
        .map(|p| p.0.as_slice())
        .unwrap_or(&[]);
    standing_on_one_way_platform(plats, probe, 0.5, false).is_some()
        || ctx.grid.standing_on_ladder_top(probe, 0.5, false)
}

fn is_near_ground(ctx: &BroCtx, max_offset: f32) -> bool {
    if ctx.player.grounded {
        return true;
    }
    let from = ctx.pos;
    let to = ctx.pos - Vec2::new(0.0, max_offset);
    if sweep_hit_solid_cell(ctx.grid, from, to, Vec2::new(TERRAIN_HALF.x, 0.5)).is_some() {
        return true;
    }
    let plats = ctx
        .fb
        .platforms
        .as_deref()
        .map(|p| p.0.as_slice())
        .unwrap_or(&[]);
    plats.iter().any(|p| {
        ctx.pos.x + TERRAIN_HALF.x > p.min_x
            && ctx.pos.x - TERRAIN_HALF.x < p.max_x
            && ctx.pos.y >= p.top - 1.0
            && ctx.pos.y - max_offset <= p.top
    })
}

pub(super) fn cancel_melee(b: &mut ActiveSpecialBuffs) {
    punch::cancel_punch(b);
    b.xebro.flip_melee = false;
    b.xebro.flipping = false;
    b.xebro.flip_frame = 0;
    b.xebro.flip_counter = 0.0;
    b.xebro.flip_speed_mult = 1.0;
}

/// `Xebro.StartCustomMelee` (`Xebro.cs:250-278`).
pub(super) fn start_flip_attack(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let ground_ahead = is_ground_below_at_x(ctx, dir * (TERRAIN_HALF.x + 0.2));
    let grounded_start = ctx.player.grounded && (!moving_horiz || ground_ahead);

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        punch::cancel_punch(b);
        let x = &mut b.xebro;
        x.flip_melee = true;
        x.flip_counter = 0.0;
        if grounded_start {
            x.flipping = false;
            x.flip_frame = 3;
            x.flip_speed_mult = 1.0;
        } else {
            if !x.has_flipped && ctx.player.vel.y < FLIP_JUMP_VY {
                ctx.player.vel.y = FLIP_JUMP_VY;
            }
            ctx.player.grounded = false;
            x.has_flipped = true;
            x.flipping = true;
            x.flip_frame = 2;
            x.flip_speed_mult = 1.33;
        }
    }
    if let Some(life) = ctx.life.as_deref_mut() {
        life.invuln = life.invuln.max(FLIP_INVULN);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
}

/// Melee entry point (`Xebro.cs:142-148, 488, 493`): punch by default, or flip
/// attack while the Chakram is out.
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let (chakram_out, flip_melee) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.xebro.chakram_out, b.xebro.flip_melee))
        .unwrap_or((false, false));
    if flip_melee {
        return true;
    }
    if chakram_out {
        start_flip_attack(ctx);
    } else {
        punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    }
    true
}

fn has_mook_in_range(ctx: &BroCtx, center: Vec2, rx: f32, ry: f32) -> bool {
    ctx.fb
        .strikes
        .as_deref()
        .is_some_and(|s| s.has_enemy_within(center, Vec2::new(rx, ry)))
}

/// Per-frame melee update (`Xebro.cs:40-59, 280-286, 301-373`) plus shared
/// `DEFAULT_PUNCH` ticking.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    // WallDrag resets `_hasFlipped` and cancels melee (`Xebro.cs:47-53`).
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        b.xebro.has_flipped = false;
        if b.xebro.flip_melee || b.punch.active {
            cancel_melee(b);
        }
    }

    // Ceiling bonk clears flip-chain press window (`Xebro.HitCeiling`, `Xebro.cs:301`).
    if !ctx.player.grounded
        && ctx.player.vel.y == 0.0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.xebro.prev_vel_y > 10.0
    {
        b.xebro.flip_press_window = 0.0;
    }

    // Detect landing (`Xebro.Land`, `Xebro.cs:280-286`).
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let landed = ctx.player.grounded && !b.xebro.was_grounded;
        b.xebro.was_grounded = ctx.player.grounded;
        if landed {
            b.xebro.flipping = false;
            b.xebro.has_flipped = false;
            b.xebro.flip_speed_mult = 1.0;
        }
    }

    let (punch_active, flip_melee) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| (b.punch.active, b.xebro.flip_melee))
        .unwrap_or((false, false));

    if punch_active {
        punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
        return;
    }

    if !flip_melee {
        return;
    }

    // `Xebro.AnimateCustomMelee` (`Xebro.cs:304-373`).
    let near_ground = is_near_ground(ctx, 34.0);
    let moving_horiz = ctx.input.move_x.abs() > 0.1;
    let mook_ahead = has_mook_in_range(
        ctx,
        ctx.pos + Vec2::new(ctx.player.facing * 7.0, 0.0),
        13.0,
        18.0,
    );
    let mut launched = false;
    let mut vanishes = None;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        x.flip_counter += ctx.t;
        loop {
            let rate = if x.flipping {
                FLIP_FRAME_RATE
            } else if x.flip_frame < 8 {
                FLIP_WINDUP_FAST_RATE
            } else {
                FLIP_WINDUP_SLOW_RATE
            };
            if x.flip_counter < rate {
                break;
            }
            x.flip_counter -= rate;
            x.flip_frame += 1;

            if (x.flip_frame == 9 || x.flip_frame == 10) && ctx.player.grounded && !x.flipping {
                x.flip_speed_mult = 1.33;
                ctx.player.vel.x = ctx.def.speed * 1.33 * ctx.player.facing;
                ctx.player.vel.y = FLIP_JUMP_VY * 1.2;
                ctx.player.grounded = false;
                x.flipping = true;
                x.has_flipped = true;
                launched = true;
                vanishes = Some(Vec2::splat(32.0));
            }

            if x.flipping
                && (x.flip_frame > 21 || ctx.player.vel.y < -80.0)
                && x.flip_press_window > 0.0
                && moving_horiz
                && near_ground
                && ctx.player.vel.y < 0.0
            {
                vanishes = Some(Vec2::new(48.0, 24.0));
                if !mook_ahead {
                    x.flip_frame = if ctx.player.vel.y > -80.0 { 2 } else { 3 };
                    x.flipping = false;
                } else {
                    x.flip_speed_mult = 1.33;
                    x.flipping = true;
                    ctx.player.vel.x = ctx.def.speed * 1.33 * ctx.player.facing;
                    ctx.player.vel.y = FLIP_JUMP_VY * 1.2;
                    x.flip_frame = (x.flip_frame - 12).max(0);
                    launched = true;
                }
                x.flip_press_window = 0.0;
            }

            if (!x.flipping && x.flip_frame > 13) || (x.flipping && x.flip_frame > 21) {
                x.flip_frame = 0;
                x.flip_melee = false;
                x.flipping = false;
                x.flip_speed_mult = 1.0;
                break;
            }
        }
    }

    if launched {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);
    }
    if let Some(reach) = vanishes {
        let at = ctx.pos;
        emit_whisper(&mut ctx.fb.whispers, Whisper::Vanishes { at, reach });
    }
}
