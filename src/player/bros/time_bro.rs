//! **Time Bro (`id = 19`)** — exact 1-to-1 parity module for Time Bro Van
//! Damme's 6-round sustained burst rifle, unscaled-time slow-motion special,
//! and shared Van Damme kick melee.
//!
//! Sources:
//! - `TimeBroVanDamme.cs:26-35` (`SetDeltaTime`: hero runs on unscaled real
//!   frame time clamped to `0.04 s`, applied in `update_player`)
//! - `TimeBroVanDamme.cs:37-69` (`RunFiring`: one press fires the full 6-round
//!   burst at `fireRate = 0.0334 s`, then `fireDelay = 0.4 s` and
//!   `soundHolder.special2Sounds`)
//! - `TimeBroVanDamme.cs:71-87` (`UseFire` / `FireWeapon`: muzzle
//!   `(X + 10*dir, Y + 8)`, `vx = 320*dir`,
//!   `vy = -15 + n % 4 * 10 + n % 3 * 3`, `gunFrame = 3`, `SetGunSprite(3, 1)`,
//!   `CreateTimeBroMuzzleFlashEffect`, `PlayAttackSound(0.4f)`)
//! - `TimeBroVanDamme.cs:119-148` (`UseSpecial` / `TimeBroSpecialRPC`:
//!   `SpecialAmmo--`, `HeroController.TimeBroBoost(2.0)`,
//!   `HeroController.TimeBroBoostHeroes(2.3)`, `special3Sounds`,
//!   `ColorShiftController.SlowTimeEffect(2.2)`)
//! - `TimeBroVanDamme.cs:150-154` (`Death`: `HeroController.CancelTimeBroBoost()`)
//! - `VanDammeBro.cs:7-188` (shared `van_damme_kick` melee, `force_scale = 1.0`)
//! - `TestVanDammeAnim.cs:1444-1446, 3501-3522, 6123-6136, 9535-9546`
//!   (`timeBroBoostTime` decay, `AnimateSpecial` `useNewThrowingFrames` FL4/FL7
//!   at `0.0334 s`, `StartFiring`, `RunGun`)
//! - `TimeBroVanDamme` prefab (`speed = 110`, `_jumpForce = 260`,
//!   `fireRate = 0.0334`, `originalSpecialAmmo = 2`, `meleeType = 7`
//!   `VanDammeKick`, `useNewThrowingFrames = 1`, `gunSprite` 32×32 at offset
//!   `(0, 15)`; `BulletTimeBro` `damage = 2`, `life = 0.333`,
//!   `projectileSize = 12`)
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`TimeBroVanDamme.cs:75`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`TimeBroVanDamme.cs:129`, no HUD flash)
//! - `Sound.SetPitch` (`HeroController.cs:2134`, no global pitch shift)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use super::{BodyLook, BroCtx, GunLook, Motion, van_damme_kick};

pub(crate) const UNSCALED_MAX_DT: f32 = 0.04;

const BURST_COUNT: u8 = 6;
const FIRE_RATE: f32 = 0.0334;
const FIRE_DELAY: f32 = 0.4;
const MUZZLE_OFFSET_X: f32 = 10.0;
const MUZZLE_OFFSET_Y: f32 = 8.0;
const BULLET_SPEED_X: f32 = 320.0;

const TIME_SLOW_DURATION: f32 = 2.0;
const HERO_BOOST_DURATION: f32 = 2.3;

/// Per-bro runtime state for Time Bro (`id = 19`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimeBroState {
    pub burst_left: u8,
    pub burst_timer: f32,
    pub fire_delay: f32,
    pub boost_time: f32,
    pub shot_count: u32,
}

/// Decays Time Bro's `2.3 s` hero boost timer (`TestVanDammeAnim.cs:1444-1446`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.time_bro.boost_time > 0.0
    {
        b.time_bro.boost_time = (b.time_bro.boost_time - ctx.t).max(0.0);
    }
}

/// Applies shared Van Damme kick movement when kicking (`VanDammeBro.cs:7-39`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active)
    {
        van_damme_kick::kick_movement(ctx, run_speed);
    }
    Motion::default()
}

/// Runs Time Bro's 6-round sustained burst rifle (`TimeBroVanDamme.cs:37-87`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.time_bro.fire_delay > 0.0
    {
        b.time_bro.fire_delay = (b.time_bro.fire_delay - ctx.t).max(0.0);
    }

    let busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active);
    let can_fire = !ctx.player.using_special && !busy;
    if !can_fire {
        return true;
    }

    let fire = ctx.input.fire_held || ctx.input.fire_just_pressed;
    let mut should_fire = false;
    let mut burst_finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let tb = &mut b.time_bro;
        if tb.fire_delay <= 0.0 {
            if tb.burst_left == 0 && fire {
                tb.burst_left = BURST_COUNT;
                tb.burst_timer = FIRE_RATE;
            }
            if tb.burst_left > 0 {
                tb.burst_timer += ctx.t;
                if tb.burst_timer >= FIRE_RATE {
                    tb.burst_timer -= FIRE_RATE;
                    tb.burst_left -= 1;
                    should_fire = true;
                    if tb.burst_left == 0 {
                        tb.burst_timer = 0.0;
                        tb.fire_delay = FIRE_DELAY;
                        burst_finished = true;
                    }
                }
            }
        }
    }

    if should_fire {
        fire_round(ctx);
    }
    if burst_finished {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Reload);
    }
    true
}

fn fire_round(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let n = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| {
            let cur = b.time_bro.shot_count;
            b.time_bro.shot_count = cur.wrapping_add(1);
            cur
        })
        .unwrap_or(0);
    let vy = (-15 + (n % 4) as i32 * 10 + (n % 3) as i32 * 3) as f32;
    let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
    let vel = Vec2::new(dir * BULLET_SPEED_X, vy);

    ctx.player.gun_frame = 3;
    ctx.player.gun_counter = 0.0;
    spawn_primary_shot(
        ctx.commands,
        muzzle,
        vel,
        ctx.def.projectile,
        1,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
}

/// Steps Time Bro's `AnimateSpecial` (`useNewThrowingFrames = 1`, FL4 triggers
/// `TimeBroSpecialRPC`, FL7 ends; `TimeBroVanDamme.cs:119-148`,
/// `TestVanDammeAnim.cs:3501-3522`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.van_damme_kick.active)
    {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            if let Some(ts) = ctx.fb.time_slow.as_deref_mut() {
                ts.timer = TIME_SLOW_DURATION;
            }
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                crate::player::CoopBuffs::boost_all_time_bro(
                    b,
                    ctx.fb.coop_buffs.as_deref_mut(),
                    HERO_BOOST_DURATION,
                );
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Electric);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::DistortionRing {
                    pos: ctx.pos + Vec2::new(0.0, 10.0),
                },
            );
        }
    }
    if ctx.player.frame >= 7 {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Starts Time Bro's shared Van Damme kick (`VanDammeBro.cs:105-123`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    van_damme_kick::start_kick(ctx);
    true
}

/// Steps Time Bro's shared Van Damme kick (`force_scale = 1.0`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    van_damme_kick::tick_kick(ctx, 1.0);
}

/// Body sprite override during Van Damme kick (`VanDammeBro.cs:84-95`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.van_damme_kick.active {
        return Some(BodyLook {
            sheet: None,
            cell: van_damme_kick::kick_cell(b),
        });
    }
    None
}

/// Gun sprite override (C5; `TimeBroVanDamme.cs:83`, `TestVanDammeAnim.cs:9544`):
/// hidden during special, Van Damme kick, ladders, and wall-cling.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden =
        player.using_special || b.van_damme_kick.active || player.on_ladder || player.wall_dir != 0;
    let cell = if player.gun_frame == 3 {
        (3, 1)
    } else if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 7) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action.is_run() {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Cancels `TimeSlow` and hero boost on death (`TimeBroVanDamme.cs:150-154`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(ts) = ctx.fb.time_slow.as_deref_mut() {
        ts.timer = 0.0;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.time_bro = TimeBroState::default();
        van_damme_kick::cancel_kick(b);
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}
