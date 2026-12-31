//! Desperabro weapons: dual sawed-off shotguns, Mariachi serenade trigger, and knife melee.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::{BroCtx, blow_doodads, spawn_strike, strike_wall};
use crate::player::weapons::spawn_primary_shot;
use crate::vfx::{VfxEvent, emit_vfx};

use super::frame::{finish_serenading_and_unleash_hell, start_serenading};
use super::{
    BULLET_SPEED, DELAY_AFTER_HAND_NEG, DELAY_AFTER_HAND_POS, HAND_MUZZLE_STEP, HAND_RESET_TIME,
    MELEE_BASE_RATE, MELEE_DAMAGE, MELEE_DASH_HOLD, MELEE_FAST_RATE, MELEE_FL3_HOLD, MELEE_FORCE,
    MELEE_HALF, MELEE_OFFSET, MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y, MeleeStance, PELLET_DAMAGE,
    PELLET_LIFE,
};

/// Runs Desperabro's alternating dual sawed-off shotguns (`Desperabro.cs:246-285`)
/// and handles Fire-to-end-serenade early cancellation.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (serenading, ended_now, melee_active, delay) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            let s = &b.desperabro;
            (
                s.serenading,
                s.ended_serenade_this_frame,
                s.melee_active,
                s.fire_delay,
            )
        })
        .unwrap_or((false, false, false, 0.0));

    // Fire during serenade ends it early without firing pellets (`Desperabro.cs:248-252`).
    if serenading {
        if ctx.input.fire_just_pressed || (ctx.input.fire_held && !ctx.player.was_fire) {
            finish_serenading_and_unleash_hell(ctx);
        }
        return true;
    }
    if ended_now {
        return true;
    }

    let can_fire = !ctx.player.using_special && !melee_active;
    let fire = can_fire && ctx.input.fire_held;
    if fire && let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.desperabro.rolling_frames = 0;
    }
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        0.1
    };

    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) && delay <= 0.0 {
        ctx.player.fire_counter = fire_rate;
    }
    if !fire || delay > 0.0 {
        return true;
    }

    ctx.player.fire_counter += ctx.t;
    if ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        fire_desperabro_shotgun(ctx);
    }
    true
}

/// Fires 4 `BulletDesperabro` pellets from the alternating hand muzzle
/// (`Desperabro.cs:246-285`).
fn fire_desperabro_shotgun(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let hand = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            if b.desperabro.hand == 0 {
                1
            } else {
                b.desperabro.hand
            }
        })
        .unwrap_or(1);

    let muzzle = Vec2::new(
        ctx.pos.x + (MUZZLE_OFFSET_X + HAND_MUZZLE_STEP * hand as f32) * dir,
        ctx.pos.y + MUZZLE_OFFSET_Y,
    );

    let mut pdef = ctx.def.projectile;
    pdef.damage = PELLET_DAMAGE;
    pdef.life = PELLET_LIFE;
    let image = ctx.sprites.projectile.clone();
    let facing_left = dir < 0.0;

    for (vx_mult, vy) in [(1.0_f32, 75.0_f32), (1.1, 25.0), (1.1, -25.0), (1.0, -75.0)] {
        spawn_primary_shot(
            ctx.commands,
            muzzle,
            Vec2::new(dir * BULLET_SPEED * vx_mult, vy),
            pdef,
            1,
            image.clone(),
            Color::WHITE,
            facing_left,
        );
    }

    ctx.player.gun_frame = 3;
    ctx.player.gun_counter = 0.0;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        st.gun_frame = 3;
        st.gun_counter = 0.0;
        st.hand = -hand;
        st.hand_reset = HAND_RESET_TIME;
        // `Desperabro.UseFire` checks `firingHand` AFTER `FireWeapon` flipped it:
        // hand +1 flips to -1 -> `0.05 s`; hand -1 flips to +1 -> `0.4 s`.
        st.fire_delay = if st.hand == 1 {
            DELAY_AFTER_HAND_NEG
        } else {
            DELAY_AFTER_HAND_POS
        };
        st.last_attack_cooldown = 1.6;
        st.idle_frames = 0;
        st.idle_guitar_playing = false;
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::Shotgun);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: muzzle,
            facing: dir,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
    for i in 0..2 {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::RocketSmoke {
                pos: muzzle + Vec2::new(i as f32 * 2.0 * dir, (i as f32 - 0.5) * 2.0),
            },
        );
    }
}

/// Starts or ends Desperabro's Mariachi Serenade (`Desperabro.cs:304-322`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let (serenading, ended_now, melee_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.desperabro.serenading,
                b.desperabro.ended_serenade_this_frame,
                b.desperabro.melee_active,
            )
        })
        .unwrap_or((false, false, false));

    if ended_now {
        ctx.player.using_special = false;
        return true;
    }

    if serenading {
        if ctx.input.special_just_pressed {
            finish_serenading_and_unleash_hell(ctx);
        }
        return true;
    }

    if ctx.player.using_special {
        if !melee_active && ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            start_serenading(ctx);
        } else {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
        }
    }
    true
}

/// Starts Desperabro's custom knife melee or ends serenade early (`Desperabro.cs:466-477`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.serenading)
    {
        finish_serenading_and_unleash_hell(ctx);
        return true;
    }
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return false;
    };
    let st = &mut b.desperabro;
    if st.melee_active {
        if st.melee_frame <= 3 {
            st.melee_followup = true;
        }
        return true;
    }
    st.melee_active = true;
    st.melee_frame = 0;
    // `BroBase.StartMeleeCommon`.
    st.melee_counter = -0.05;
    st.melee_hit = false;
    st.melee_followup = false;
    st.rolling_frames = 0;
    st.last_attack_cooldown = 1.6;
    st.idle_frames = 0;
    st.idle_guitar_playing = false;
    st.melee_stance = if !ctx.player.grounded {
        MeleeStance::Jumping
    } else if ctx.player.vel.x.abs() > 5.0 || ctx.input.move_x.abs() > 0.0 {
        MeleeStance::Dashing
    } else {
        MeleeStance::Standing
    };
    emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    true
}

/// Steps Desperabro's custom knife melee (`Desperabro.cs:428-489`):
/// FL2/FL3 at `0.0125 s`, FL3 hold `0.066 s`, damage 4 half `(14, 24)` at
/// `(X + 8*dir, Y + 8)` force `(200*dir, 500)`, ends FL7.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let mut hit_from_strike = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        let before = sh.hits.len();
        sh.hits.retain(|h| h.tag != "desperabro_knife");
        hit_from_strike = sh.hits.len() < before;
    }
    if hit_from_strike
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && !b.desperabro.melee_hit
    {
        b.desperabro.melee_hit = true;
        emit_sfx(&mut ctx.fb.sfx, Sfx::GuitarMelee);
    }

    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.desperabro.melee_active);
    if !active {
        return;
    }

    let dir = ctx.player.facing;
    let mut strike_unit = false;
    let mut strike_terrain = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.desperabro;
        let rate = if st.melee_frame == 2 || st.melee_frame == 3 {
            MELEE_FAST_RATE
        } else {
            MELEE_BASE_RATE
        };
        st.melee_counter += ctx.t;
        while st.melee_counter >= rate {
            st.melee_counter -= rate;
            st.melee_frame += 1;
            if st.melee_stance == MeleeStance::Dashing
                && (st.melee_frame == 4 || st.melee_frame == 5)
            {
                st.melee_counter -= MELEE_DASH_HOLD;
            }
            if st.melee_frame == 1 {
                // `BroBase.AnimateMeleeCommon`.
                st.melee_counter -= 0.0334;
            }
            if st.melee_frame == 3 {
                st.melee_counter -= MELEE_FL3_HOLD;
                strike_unit = true;
                strike_terrain = true;
            } else if st.melee_frame > 3 && st.melee_frame < 7 && !st.melee_hit {
                strike_unit = true;
            }
            if st.melee_frame == 6 && st.melee_followup {
                st.melee_frame = 1;
                st.melee_counter -= 0.08;
                st.melee_followup = false;
                st.melee_hit = false;
                break;
            }
            if st.melee_frame >= 7 {
                st.melee_active = false;
                st.melee_frame = 0;
                st.melee_counter = 0.0;
                st.melee_followup = false;
                break;
            }
        }
    }

    if strike_unit {
        blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
        spawn_strike(
            ctx.commands,
            "desperabro_knife",
            ctx.pos + Vec2::new(MELEE_OFFSET.x * dir, MELEE_OFFSET.y),
            MELEE_HALF,
            MELEE_DAMAGE,
            1,
            Vec2::new(MELEE_FORCE.x * dir, MELEE_FORCE.y),
        );
    }
    if strike_terrain {
        let wall_hit = strike_wall(
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(0.0, 8.0),
            ctx.pos + Vec2::new(14.0 * dir, 8.0),
            2,
        );
        if wall_hit && let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.desperabro.melee_hit = true;
        }
    }
}
