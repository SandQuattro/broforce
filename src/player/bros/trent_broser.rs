//! **Trent Broser (`id = 47`)** — exact 1-to-1 parity module for Trent Broser's
//! `800 px/s` penetrating assault rifle, standard `BroBase` knife melee, and
//! `GrenadeAirstrike` patriot bombardment special (shared with Brodell Walker
//! via `brodell::spawn_airstrike_beacon`).
//!
//! Sources:
//! - `TrentBroser.cs:5-9` (`Awake`)
//! - `TrentBroser.cs:11-18` (`UseFire`: muzzle `(X + 14*dir, Y + 8.5)`,
//!   velocity `(800*dir, Random.Range(-30, 30))`, `fireDelay = fireRate`,
//!   `PlayAttackSound`, `SortOfFollow.Shake(0.05f)`)
//! - `TestVanDammeAnim.cs:3071-3078` (`FireWeapon`: `gunFrame = 3`,
//!   `SetGunSprite(3, 0)`, `EffectsController.CreateMuzzleFlashEffect`,
//!   `SpawnPrimaryProjectile`)
//! - `TestVanDammeAnim.cs:3109-3131` (`UseSpecial`: throws `specialGrenade`
//!   `GrenadeAirstrike` beacon)
//! - `TestVanDammeAnim.cs:6123-6136, 6618-6645` (`StartFiring`, `RunFiring`)
//! - `TrentBroser` prefab (`fireRate = 0.1`, `originalSpecialAmmo = 3`,
//!   `meleeType = 0` combat knife, `BulletSnakeBroskin` `damage = 4`,
//!   `life = 0.3`, `maxPenetrations = 2`, `GrenadeAirstrike` `damage = 25`,
//!   `range = 48`)
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`TrentBroser.cs:16`, no wildlife entities)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, Player};
use super::{BroCtx, GunLook};

const FIRE_RATE: f32 = 0.1;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 8.5;
const BULLET_SPEED: f32 = 800.0;
const SPREAD_Y: f32 = 30.0;
const FIRE_SHAKE: f32 = 0.05;

fn next_spread_y(rng: &mut u32) -> f32 {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*rng >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * SPREAD_Y
}

/// Fires Trent Broser's high-velocity penetrating rifle (`800 px/s`,
/// `vy` in `-30..=30`, muzzle `(X + 14*dir, Y + 8.5)`, `fireRate = 0.1 s`,
/// `damage = 4`, `life = 0.3 s`, `2` penetrations, `0.05` shake;
/// `TrentBroser.cs:11-18`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let knife_busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active);
    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && !knife_busy;
    let fire = can_fire && ctx.input.fire_held;
    if !fire {
        return true;
    }

    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        FIRE_RATE
    };
    if !ctx.player.was_fire || ctx.input.fire_just_pressed {
        ctx.player.fire_counter = fire_rate;
    } else {
        ctx.player.fire_counter += ctx.t;
    }

    while ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        let dir = ctx.player.facing;
        ctx.player.gun_frame = 3;
        ctx.player.gun_counter = 0.0;

        let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
        let vel = Vec2::new(dir * BULLET_SPEED, next_spread_y(ctx.rng));
        let pdef = ctx.def.projectile;
        let pierce = pdef.max_penetrations.max(1) as i32;

        spawn_primary_shot(
            ctx.commands,
            muzzle,
            vel,
            pdef,
            pierce,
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
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(FIRE_SHAKE);
        }
    }
    true
}

/// Gun sprite override: hidden during knife melee, special throw, ladder, and
/// wall climb/drag (C5).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden =
        player.using_special || b.rambro_knife_active || player.on_ladder || player.wall_dir != 0;
    let cell = if player.gun_frame > 0 {
        (player.gun_frame.clamp(0, 7) as usize, 0)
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
        offset: Vec2::ZERO,
        hidden,
    }
}
