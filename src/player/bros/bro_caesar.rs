//! **Bro Caesar (`id = 44`)** — exact 1-to-1 parity module.
//!
//! Sources:
//! - `BroCeasar.cs:8-48` (`Awake`, minigun audio & slam state fields)
//! - `BroCeasar.cs:50-98` (`AnimateSpecial`: cells `(0..=8, 7)`, `frame == 0`
//!   rate `0.18`, `frame == 3` rate `0.1`, else `0.034`, afterimage trails,
//!   `frame == 8` `-0.15` pause, `frame >= 10` finish)
//! - `BroCeasar.cs:100-165` (`Land`, `Start`, `CalculateMovement`,
//!   `IsOverLadder`, `ApplyFallingGravity`, `Damage` immunity while
//!   `usingSpecial`, `Death`)
//! - `BroCeasar.cs:167-211` (`RunGun`: `specialShootBoosTime` auto-fire,
//!   wind-up/wind-down cells `7 + spin % 2`, firing cells `3 + spin % 4`,
//!   recoil decay `3..0`, `1.5 s` decelerating spin-down)
//! - `BroCeasar.cs:213-253` (`PressSpecial`: `DamageGround(20, r=16)`,
//!   `CreateGroundWave(2)`, `specialShootBoosTime = 0.4`, `xI = speed * dir`,
//!   `yI = 230`, `xIBlast = 140 * dir`)
//! - `BroCeasar.cs:255-308` (`RunFiring`: `miniGunFireDelay = 0.35`,
//!   `fireRate = 0.033`, `pushBackForceM` `1..=12` at `+6/s`)
//! - `BroCeasar.cs:310-367` (`UseFire`, `FireWeapon`: normal `(X + 12*dir, Y + 6)`
//!   at `(400*dir, ±20)`, `-4*m*dir` blast push, air lift `clamp(3*m, 3, 16)`;
//!   special `(X - 16*dir, Y + 10)` at `(-300*dir, -0.75*|vx|)`, `+1*m*dir`
//!   blast push, `+3*m` lift plus air lift, shell casing & muzzle flash)
//! - `BroCeasar.cs:369-396` (`UseSpecial`: `CreateHugeShockWave` range `144`,
//!   `createAirWaves = false`, facing side only, `SpecialAmmo--`, `yI = 50`,
//!   `stampDelay = 0.4`)
//! - `BroCeasar.cs:417-487` (`CheckInput` `stampDelay` lock, `SetGunSprite`
//!   `+11` cols for one-armed ladder/zipline hang, `Update`,
//!   `AddSpeedLeft`/`AddSpeedRight` `±1.6*speed` blast clamp, `SetGunPosition`
//!   `+2 px` X)
//! - `BroCeasar.prefab` (`miniGunFireDelay = 0.35`, `fireRate = 0.033`,
//!   `originalSpecialAmmo = 5`, `headHeight = 15`, `meleeType = 0`, projectile
//!   `damage = 2`, `life = 0.30`)
//!
//! Unreachable original code documented per C8:
//! - `BroCeasar.cs:29`: `public Projectile specialProjectile;` is serialized
//!   on the prefab but never referenced anywhere in `BroCeasar.cs` (no rocket
//!   exists).
//! - `BroCeasar.cs:399-415`: `CreateMinorGroundWave(float range)` is never
//!   called anywhere.
//! - `BroCeasar.cs:288-290`: empty `else if (special && SpecialAmmo <= 0) {}`
//!   branch in `RunFiring`.
//! - `BroCeasar.cs:6, 35, 39, 41`: `chargeUpTime`, `holdTime`, `lastArnieTime`,
//!   and `specialAttackDirection` are never read to alter gameplay.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, BULLET_SPEED, Player};
use super::bronan::{self, CAESAR_SLAM, SlamPhase};
use super::{BodyLook, BroCtx, GunLook, Motion};

/// Serialized `BroCeasar.prefab` `miniGunFireDelay` (`0.35 s`, overriding the
/// C# field default `1.25f` at `BroCeasar.cs:8`).
pub(crate) const MINI_GUN_FIRE_DELAY: f32 = 0.35;
const WIND_DOWN_TIME: f32 = 1.5;
const SPIN_STEP: f32 = 0.0334;
const WIND_DOWN_SPIN_STEP: f32 = 0.0667;
const RECOIL_RATE: f32 = 6.0;
const MAX_RECOIL: f32 = 12.0;
const GUN_X_OFFSET: f32 = 2.0;
pub(crate) const SPECIAL_BURST_TIME: f32 = 0.4;

/// Per-bro runtime state for Bro Caesar (`id = 44`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroCaesarState {
    pub wind_up: f32,
    pub fire_counter: f32,
    pub spin: u32,
    pub spin_counter: f32,
    pub recoil: f32,
    pub wind_down: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub slam: SlamPhase,
    pub slam_frame: i32,
    pub slam_counter: f32,
    pub stamp_delay: f32,
    pub burst_time: f32,
    pub x_blast: f32,
    pub applied_x_blast: f32,
}

/// Passive per-frame tick (`BroCeasar.cs:128-157, 455-464`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.bro_caesar;

    // Strip the `x_blast` contribution added during the previous frame's
    // `run_movement` so `update.rs` ground friction only acts on `xI`.
    if st.applied_x_blast.abs() > 0.0 {
        if ctx.player.vel.x == 0.0 {
            st.x_blast = 0.0;
        } else {
            ctx.player.vel.x -= st.applied_x_blast;
        }
        st.applied_x_blast = 0.0;
    }

    if st.stamp_delay > 0.0 {
        st.stamp_delay = (st.stamp_delay - ctx.t).max(0.0);
    }

    if st.slam != SlamPhase::Idle {
        // `IsOverLadder` returns false while `usingSpecial` (`BroCeasar.cs:128-135`).
        ctx.player.on_ladder = false;
        // `Damage`: immune while `usingSpecial` (`BroCeasar.cs:151-157`).
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.05);
        }
    }
}

/// Locks player input during `stampDelay` or active leap-slam (`BroCeasar.cs:417-436`).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bro_caesar.stamp_delay > 0.0 || b.bro_caesar.slam != SlamPhase::Idle
}

/// Disables wall-climb while `usingSpecial` (`BroCeasar.cs:117-125`).
pub(crate) fn can_wall_climb(b: &ActiveSpecialBuffs) -> bool {
    b.bro_caesar.slam == SlamPhase::Idle
}

/// Horizontal `xIBlast` clamping/decay and leap-slam gravity (`BroCeasar.cs:114-149, 466-481`).
pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return Motion::default();
    };
    let st = &mut b.bro_caesar;
    let blast_cap = ctx.def.speed * 1.6;

    // `AddSpeedLeft` / `AddSpeedRight` (`BroCeasar.cs:466-481`).
    if st.slam == SlamPhase::Idle {
        if ctx.input.move_x < 0.0 && st.x_blast > blast_cap {
            st.x_blast = blast_cap;
        } else if ctx.input.move_x > 0.0 && st.x_blast < -blast_cap {
            st.x_blast = -blast_cap;
        }
    }

    let motion = match st.slam {
        SlamPhase::Leaping => {
            ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
            Motion {
                gravity: 0.5,
                max_fall: 1.0,
            }
        }
        SlamPhase::ReadyForBlast => {
            ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
            Motion::default()
        }
        SlamPhase::Landing => {
            st.x_blast = 0.0;
            ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
            Motion::default()
        }
        SlamPhase::Idle => {
            // `TestVanDammeAnim.cs:8087-8089`: `xIBlast *= 1 - t * 4`.
            st.x_blast *= (1.0 - ctx.t * 4.0).max(0.0);
            if st.x_blast.abs() < 0.5 {
                st.x_blast = 0.0;
            }
            Motion::default()
        }
    };

    if st.x_blast.abs() > 0.0 {
        ctx.player.vel.x += st.x_blast;
        st.applied_x_blast = st.x_blast;
    }
    motion
}

/// `BroCeasar.RunGun` + `RunFiring` (`BroCeasar.cs:167-211, 255-308`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (slam_idle, stamp_ready, knife_active) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.bro_caesar.slam == SlamPhase::Idle,
                b.bro_caesar.stamp_delay <= 0.0,
                b.rambro_knife_active,
            )
        })
        .unwrap_or((true, true, false));

    if !slam_idle {
        // Mid-air special minigun burst runs inside `caesar_burst`.
        return true;
    }

    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !knife_active
        && stamp_ready;
    let fire = can_fire && ctx.input.fire_held;
    let fire_rate = ctx.def.fire_rate.max(0.033);

    let mut play_windup = false;
    let mut play_winddown = false;
    let mut shots: Vec<f32> = Vec::new();

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.bro_caesar;
        if fire {
            if !ctx.player.was_fire {
                st.wind_up = MINI_GUN_FIRE_DELAY;
                st.recoil = 1.0;
                st.fire_counter = 0.0;
                play_windup = true;
            }
            st.wind_down = WIND_DOWN_TIME;
            st.spin_counter += ctx.t;
            while st.spin_counter >= SPIN_STEP {
                st.spin_counter -= SPIN_STEP;
                st.spin = st.spin.wrapping_add(1);
            }
            if st.wind_up > 0.0 {
                st.wind_up = (st.wind_up - ctx.t).max(0.0);
            } else {
                st.fire_counter += ctx.t;
                while st.fire_counter >= fire_rate {
                    st.fire_counter -= fire_rate;
                    shots.push(st.recoil.max(1.0));
                }
                st.recoil = (st.recoil + RECOIL_RATE * ctx.t).clamp(1.0, MAX_RECOIL);
            }
        } else {
            if ctx.player.was_fire {
                play_winddown = true;
            }
            st.recoil = 1.0;
            st.wind_up = MINI_GUN_FIRE_DELAY;
            st.fire_counter = 0.0;
            if st.gun_frame > 0 {
                st.gun_counter += ctx.t;
                while st.gun_counter > SPIN_STEP && st.gun_frame > 0 {
                    st.gun_counter -= SPIN_STEP;
                    st.gun_frame -= 1;
                }
            } else if st.wind_down > 0.0 {
                st.wind_down = (st.wind_down - ctx.t).max(0.0);
                st.spin_counter += ctx.t * st.wind_down;
                while st.spin_counter >= WIND_DOWN_SPIN_STEP {
                    st.spin_counter -= WIND_DOWN_SPIN_STEP;
                    st.spin = st.spin.wrapping_add(1);
                }
            }
        }
    }

    if play_windup {
        emit_sfx(&mut ctx.fb.sfx, Sfx::MinigunWindup);
    }
    if play_winddown {
        emit_sfx(&mut ctx.fb.sfx, Sfx::MinigunWinddown);
    }
    for recoil in shots {
        fire_weapon(ctx, recoil, false);
    }

    true
}

/// Shared leap-slam special (`BroCeasar.cs:50-112, 213-253, 369-396`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    bronan::tick_slam(ctx, &CAESAR_SLAM, caesar_burst);
    true
}

/// Mid-air backward-and-down minigun burst fired during the first `0.4 s` of
/// Bro Caesar's leap (`BroCeasar.cs:167-174, 233, 275-285, 310-366`).
pub(crate) fn caesar_burst(ctx: &mut BroCtx) {
    let fire_rate = ctx.def.fire_rate.max(0.033);
    let mut shots: Vec<f32> = Vec::new();
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.bro_caesar;
        if st.burst_time <= 0.0 {
            st.recoil = 1.0;
            st.wind_up = MINI_GUN_FIRE_DELAY;
            return;
        }
        st.burst_time = (st.burst_time - ctx.t).max(0.0);
        st.wind_down = WIND_DOWN_TIME;
        st.fire_counter += ctx.t;
        while st.fire_counter >= fire_rate {
            st.fire_counter -= fire_rate;
            shots.push(st.recoil.max(1.0));
        }
        st.recoil = (st.recoil + RECOIL_RATE * ctx.t).clamp(1.0, MAX_RECOIL);
        if st.burst_time <= 0.0 {
            st.recoil = 1.0;
            st.wind_up = MINI_GUN_FIRE_DELAY;
        }
    }
    for recoil in shots {
        fire_weapon(ctx, recoil, true);
    }
}

/// `BroCeasar.UseFire` + `FireWeapon` (`BroCeasar.cs:310-367`).
fn fire_weapon(ctx: &mut BroCtx, recoil: f32, during_special: bool) {
    let dir = ctx.player.facing;
    let (origin, vel) = if during_special {
        let vx = -dir * BULLET_SPEED * 0.75; // -300 * dir
        let vy = -0.75 * vx.abs(); // -225
        (
            Vec2::new(ctx.pos.x - 16.0 * dir, ctx.pos.y + 10.0),
            Vec2::new(vx, vy),
        )
    } else {
        (
            Vec2::new(ctx.pos.x + 12.0 * dir, ctx.pos.y + 6.0),
            Vec2::new(dir * BULLET_SPEED, spread_next(ctx.rng)),
        )
    };

    spawn_primary_shot(
        ctx.commands,
        origin,
        vel,
        ctx.def.projectile,
        1,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        vel.x < 0.0,
    );

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.bro_caesar;
        st.gun_frame = 3;
        st.gun_counter = 0.0;
        let dx = if during_special {
            dir * recoil
        } else {
            -dir * 4.0 * recoil
        };
        st.x_blast += dx;
        st.applied_x_blast += dx;
        ctx.player.vel.x += dx;
    }

    if during_special {
        ctx.player.vel.y += 3.0 * recoil;
    }
    if !ctx.player.grounded {
        ctx.player.vel.y += (3.0 * recoil).clamp(3.0, 16.0);
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: vel.x.signum(),
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: origin - Vec2::new(dir * 5.0, 0.0),
            facing: dir,
        },
    );
}

/// Body sprite override during leap-slam (`BroCeasar.cs:56-57`: cells `(0..=8, 7)`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.bro_caesar.slam != SlamPhase::Idle {
        Some(BodyLook {
            sheet: None,
            cell: (b.bro_caesar.slam_frame.clamp(0, 8) as usize, 7),
        })
    } else {
        None
    }
}

/// Gun sprite override (`BroCeasar.cs:167-211, 439-453, 483-486`).
///
/// `SetGunSprite` adds `+11` columns only when hanging one-armed on a ladder
/// or zipline (`BroCeasar.cs:441-447`); normal standing/ducking uses base
/// columns on `44_gun.rgba` at `+2 px` X (`SetGunPosition`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.bro_caesar;
    let hidden = st.slam != SlamPhase::Idle
        || player.using_special
        || b.rambro_knife_active
        || player.on_ladder
        || player.wall_dir != 0;

    let cell = if player.was_fire && st.wind_up > 0.0 {
        (7 + (st.spin % 2) as usize, 0)
    } else if player.was_fire {
        (3 + (st.spin % 4) as usize, 0)
    } else if st.gun_frame > 0 {
        (st.gun_frame.clamp(0, 3) as usize, 0)
    } else if st.wind_down > 0.0 {
        (7 + (st.spin % 2) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action == Action::Run {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };

    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::new(GUN_X_OFFSET, 0.0),
        hidden,
    }
}

/// Clears Bro Caesar's state on death (`BroCeasar.cs:159-165`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bro_caesar = BroCaesarState::default();
    }
}
