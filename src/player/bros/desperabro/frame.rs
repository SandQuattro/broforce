//! Desperabro per-frame passive state, serenade lifecycle, slide rolls, and movement.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::footsteps::{Move, Walker, emit_tread};
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::bros::{BroCtx, Motion};
use crate::player::{GUN_ANIM_STEP, IDLE_FRAME_RATE};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    DASH_COOLDOWN_DOWN, DASH_COOLDOWN_START, GUITAR_MAX_FRAME, HEAD_HEIGHT, IDLE_DANCE_HALF,
    IDLE_DANCE_TIME, LAND_ROLL_EXTRA_M, LAND_ROLL_MIN_VY, MeleeStance, ROLL_FRAMES, ROLL_RATE_FAST,
    ROLL_RATE_MID, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME, SERENADE_DURATION, SERENADE_STEP,
    SERENADE_WAVE_RANGE, advance_guitar_frame,
};

/// Triggers `Desperabro.StartSerenading` (`Desperabro.cs:509-533`).
pub(super) fn start_serenading(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.desperabro;
    st.serenading = true;
    st.serenade_time = 0.0;
    st.dance_tick = 0.0;
    st.guitar_counter = 0.0;
    st.guitar_frame = GUITAR_MAX_FRAME;
    st.rolling_frames = 0;
    st.slide_extra_speed = 0.0;
    st.idle_guitar_playing = false;
    st.idle_frames = 0;
    st.idle_time = 0.0;
    st.idle_guitar_elapsed = 0.0;
    st.pending_band_spawn = Some((ctx.pos, ctx.player.grounded));
    ctx.player.ducking = false;
    ctx.player.wall_dir = 0;
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
    emit_sfx(&mut ctx.fb.sfx, Sfx::MariachiJingle);
}

/// Triggers `Desperabro.FinishSerenadingAndUnleashHell` (`Desperabro.cs:535-561`):
/// stops serenade, signals band to begin gunfight & blinds Mooks within 200 px,
/// spawns a `Musical` ground wave of range 64 at head height (`Y + 15`), flashes
/// hot, and jumps when grounded.
pub(super) fn finish_serenading_and_unleash_hell(ctx: &mut BroCtx) {
    let was_serenading = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.serenading);
    if !was_serenading {
        return;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.serenading = false;
        st.serenade_time = 0.0;
        st.dance_tick = 0.0;
        st.pending_dance_pulse = None;
        st.pending_serenade_end = Some(ctx.pos);
        st.finish_serenade_cooldown = 1.0;
        st.ended_serenade_this_frame = true;
        st.rolling_frames = 0;
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    spawn_ground_wave(
        ctx.commands,
        WaveKind::Musical,
        ctx.pos + Vec2::new(0.0, HEAD_HEIGHT),
        SERENADE_WAVE_RANGE,
        true,
        true,
    );
    let (pos, strength) = (ctx.pos, 1.0);
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::HotFlash { pos, strength });
    if let Some(shake) = ctx.fb.shake.as_deref_mut() {
        shake.add(0.35);
    }
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);

    if ctx.player.grounded {
        ctx.player.vel.y = ctx.def.jump_force;
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        ctx.player.coyote = 0.0;
        ctx.player.jump_hold = ctx.def.jump_time;
        let who = Walker::Hero(ctx.fb.slot());
        emit_tread(&mut ctx.fb.treads, who, Move::Jump, ctx.pos);
    }
}

/// Per-frame Desperabro passive state update (`Desperabro.cs:126-226, 345-409, 787-835`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut serenade_expired = false;
    let mut roll_strum_sfx = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.ended_serenade_this_frame = false;
        st.death_band_triggered = false;
        st.roll_deflect_pos = None;

        // `Desperabro.Update`: hand reset timer (`0.2 s`).
        if st.hand_reset > 0.0 {
            st.hand_reset -= ctx.t;
            if st.hand_reset <= 0.0 {
                st.hand_reset = 0.0;
                st.hand = 1;
            }
        }
        if st.fire_delay > 0.0 {
            st.fire_delay = (st.fire_delay - ctx.t).max(0.0);
        }
        if st.dash_cooldown > 0.0 {
            st.dash_cooldown = (st.dash_cooldown - ctx.t).max(0.0);
        }
        if st.finish_serenade_cooldown > 0.0 {
            st.finish_serenade_cooldown = (st.finish_serenade_cooldown - ctx.t).max(0.0);
        }
        if st.last_attack_cooldown > 0.0 {
            st.last_attack_cooldown = (st.last_attack_cooldown - ctx.t).max(0.0);
        }

        // Gun recoil frame decay (`TestVanDammeAnim.RunGun`, `0.0334 s`).
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;

        let dashing = b.sprint.active;
        let cur_dir: i8 = if ctx.input.move_x > 0.0 {
            1
        } else if ctx.input.move_x < 0.0 {
            -1
        } else {
            0
        };
        // Reversing direction cancels roll (`Desperabro.CheckInput`, `:715-720`).
        if cur_dir != 0 && (cur_dir as f32) != ctx.player.facing {
            st.rolling_frames = 0;
        }

        // Landing roll below -180 px/s (`Desperabro.Land` + `CanDoRollOnLand`, `:358-380`).
        if !st.was_grounded
            && ctx.player.grounded
            && !st.serenading
            && !st.melee_active
            && st.prev_vel_y < LAND_ROLL_MIN_VY
            && cur_dir != 0
            && b.rider.mook.is_none()
        {
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.slide_extra_speed = st.prev_vel_y.abs() * LAND_ROLL_EXTRA_M;
        }

        // Dash start triggers slide roll (`Desperabro.StartDashing`, `:345-356`).
        if !st.was_dashing
            && dashing
            && ctx.player.grounded
            && !st.serenading
            && !st.melee_active
            && st.dash_cooldown <= 0.0
            && st.rolling_frames <= 0
        {
            st.slide_extra_speed = ctx.def.speed * 0.5;
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.dash_cooldown = DASH_COOLDOWN_START;
        }

        // Dash + Down triggers slide roll (`Desperabro.Update`, `:155-160`).
        if st.rolling_frames == 0
            && !st.serenading
            && !st.melee_active
            && ctx.player.grounded
            && st.dash_cooldown <= 0.0
            && dashing
            && ctx.input.move_y < 0.0
        {
            st.rolling_frames = ROLL_FRAMES;
            st.roll_counter = 0.0;
            st.dash_cooldown = DASH_COOLDOWN_DOWN;
        }

        st.was_dashing = dashing;

        // Jumping clears rolling (`Desperabro.Update`, `:221-224`, `:337`).
        if !ctx.player.grounded {
            st.rolling_frames = 0;
        }

        // Slide extra speed exponential decay (`Desperabro.Update`, `:135-143`).
        if st.slide_extra_speed > 0.0 {
            st.slide_extra_speed += (0.0 - st.slide_extra_speed) * (ctx.t * 5.0).min(1.0);
            if st.slide_extra_speed <= 0.01 || st.rolling_frames <= 0 {
                st.slide_extra_speed = 0.0;
            }
        }

        // Step rolling frames (`Desperabro.AnimateRolling`, `:391-409`).
        if st.rolling_frames > 0 {
            let rate = if (3..=11).contains(&st.rolling_frames) {
                ROLL_RATE_MID
            } else {
                ROLL_RATE_FAST
            };
            st.roll_counter += ctx.t;
            while st.roll_counter >= rate && st.rolling_frames > 0 {
                st.roll_counter -= rate;
                st.rolling_frames -= 1;
                if st.rolling_frames == 10 {
                    roll_strum_sfx = true;
                }
            }
        }

        // Slide-roll projectile deflection window (`Desperabro.Update`, `:145-154`).
        let pre_land_roll =
            !st.serenading && !ctx.player.grounded && ctx.player.vel.y < -350.0 && cur_dir != 0;
        if st.rolling_frames > 0 || pre_land_roll {
            st.roll_deflect_pos = Some((
                ctx.pos + Vec2::new(ctx.player.facing * 6.0, 6.0),
                ctx.player.facing,
            ));
        }

        // Fire cancels active melee immediately (`TestVanDammeAnim.UseFire`).
        if st.melee_active && ctx.input.fire_held {
            st.melee_active = false;
            st.melee_frame = 0;
            st.melee_counter = 0.0;
        }

        // Active serenade ticking (`Desperabro.Update`, `:161-176`).
        if st.serenading {
            st.dance_tick += ctx.t;
            if st.dance_tick >= SERENADE_STEP {
                st.dance_tick -= SERENADE_STEP;
                st.pending_dance_pulse = Some((ctx.pos, SERENADE_DANCE_HALF, SERENADE_DANCE_TIME));
            }
            st.guitar_counter += ctx.t;
            while st.guitar_counter > SERENADE_STEP {
                st.guitar_counter -= SERENADE_STEP;
                advance_guitar_frame(&mut st.guitar_frame);
            }
            st.serenade_time += ctx.t;
            if st.serenade_time >= SERENADE_DURATION {
                serenade_expired = true;
            }
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
        } else {
            // Idle guitar strumming (`Desperabro.AnimateActualIdleFrames`, `:787-835`).
            let active_input = ctx.input.move_x != 0.0
                || ctx.input.move_y != 0.0
                || ctx.input.jump_held
                || ctx.input.jump_just_pressed
                || ctx.input.fire_held
                || ctx.input.special_held
                || ctx.input.melee_held;
            if active_input
                || !ctx.player.grounded
                || ctx.player.vel.x.abs() > 5.0
                || ctx.player.ducking
                || st.melee_active
                || st.rolling_frames > 0
            {
                st.idle_frames = 0;
                st.idle_time = 0.0;
                st.idle_frame_accum = 0.0;
                st.idle_guitar_playing = false;
                st.idle_guitar_elapsed = 0.0;
            } else {
                st.idle_time += ctx.t;
                st.idle_frame_accum += ctx.t;
                while st.idle_frame_accum >= IDLE_FRAME_RATE {
                    st.idle_frame_accum -= IDLE_FRAME_RATE;
                    st.idle_frames += 1;
                    if st.idle_frames > 5
                        && st.finish_serenade_cooldown <= 0.0
                        && st.last_attack_cooldown <= 0.0
                    {
                        if !st.idle_guitar_playing {
                            st.idle_guitar_playing = true;
                            st.guitar_frame = GUITAR_MAX_FRAME;
                        }
                        advance_guitar_frame(&mut st.guitar_frame);
                    }
                }
                if st.idle_guitar_playing {
                    st.idle_guitar_elapsed += ctx.t;
                    if st.idle_guitar_elapsed > 1.0 {
                        st.pending_dance_pulse = Some((ctx.pos, IDLE_DANCE_HALF, IDLE_DANCE_TIME));
                    }
                }
            }
        }
    }

    if roll_strum_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    }
    if serenade_expired {
        finish_serenading_and_unleash_hell(ctx);
    }
}

/// Applies Desperabro melee movement and records pre-landing velocity for roll-on-land.
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        if st.serenading {
            ctx.player.ducking = false;
            ctx.player.wall_dir = 0;
        }
        if st.melee_active {
            match st.melee_stance {
                MeleeStance::Standing => {
                    ctx.player.vel.x = 0.0;
                }
                MeleeStance::Dashing => {
                    let dir = ctx.player.facing;
                    ctx.player.vel.x = match st.melee_frame {
                        0 | 1 => 0.0,
                        2 | 3 => dir * run_speed,
                        4 | 5 => dir * run_speed * 0.3,
                        _ => 0.0,
                    };
                }
                MeleeStance::Jumping => {}
            }
        }
        st.was_grounded = ctx.player.grounded;
        st.prev_vel_y = ctx.player.vel.y;
    }
    Motion::default()
}
