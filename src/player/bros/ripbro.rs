//! **Ellen Ripbro (`id = 18`)** — exact 1-to-1 parity module for Ripbro's
//! `700 px/s` `PlasmaBullet` pulse rifle, FL3 directional `FlameWallExplosion`
//! special with `0.2 s` delayed ammo spend, and standard `BroBase` knife melee.
//!
//! Sources:
//! - `EllenRipbro.cs:15-19` (`Awake`)
//! - `EllenRipbro.cs:20-25` (`UseFire`: muzzle `(X + 12*dir, Y + 7.5)`,
//!   velocity `(700*dir, 0)`, `attackSounds`)
//! - `EllenRipbro.cs:27-44` (`AnimateSpecial`: `frameRate = 0.0334`, body cells
//!   `(clamp(FL, 0, 6), 6)`, `DeactivateGun`, FL3 `UseSpecial`, FL6 end +
//!   `ActivateGun`)
//! - `EllenRipbro.cs:46-63` (`PressSpecial`: requires `SpecialAmmo > 0`)
//! - `EllenRipbro.cs:65-71` (`FireWeapon`: `gunFrame = 3`, muzzle flash,
//!   `PlasmaBullet` spawn)
//! - `EllenRipbro.cs:72-91` (`UseSpecial`: `flameWaveSpecialUseDelay = 0.2`,
//!   spawns `flameWavePrefab` at `(X + 5*dir, Y + 9)` in input/facing direction)
//! - `EllenRipbro.cs:93-105` (`Update`: decrements `flameWaveSpecialUseDelay`,
//!   deducts `SpecialAmmo` once delay reaches `0`)
//! - `EllenRipbro` prefab (`fireRate = 0.2`, `originalSpecialAmmo = 3`,
//!   `meleeType = 0` combat knife, `gunSprite` 32×32 at local `(0, 0)`,
//!   `PlasmaBullet` `damage = 2`, `life = 0.18`, `projectileSize = 8`,
//!   `range = 6`, `MeshRenderer.m_Enabled = False`; `flameWallExplosion`
//!   `RIPBRO_WALL`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`EllenRipbro.cs:24`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`EllenRipbro.cs:60, 86`, no HUD flash)
//! - `hasBeenCoverInAcid` guard (`EllenRipbro.cs:48`, no alien acid status)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player};
use super::flame_wall::{RIPBRO_WALL, WallDir, spawn_flame_wall};
use super::{BodyLook, BroCtx, GunLook};

const FIRE_RATE: f32 = 0.2;
const MUZZLE_OFFSET_X: f32 = 12.0;
const MUZZLE_OFFSET_Y: f32 = 7.5;
const PLASMA_SPEED: f32 = 700.0;

const SPECIAL_FRAME_RATE: f32 = 0.0334;
const WALL_OFFSET_X: f32 = 5.0;
const WALL_OFFSET_Y: f32 = 9.0;
const AMMO_DELAY: f32 = 0.2;

/// Per-bro runtime state for Ellen Ripbro (`id = 18`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RipbroState {
    pub special_frame: Option<i32>,
    pub special_counter: f32,
    pub ammo_delay: f32,
}

/// Ticks the `0.2 s` delayed special ammo spend (`EllenRipbro.cs:93-105`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut spend_ammo = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.ripbro.ammo_delay > 0.0
    {
        b.ripbro.ammo_delay -= ctx.t;
        if b.ripbro.ammo_delay <= 0.0 {
            b.ripbro.ammo_delay = 0.0;
            spend_ammo = true;
        }
    }
    if spend_ammo {
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    }
}

/// Fires Ripbro's `PlasmaBullet` (`700 px/s`, muzzle `(X + 12*dir, Y + 7.5)`,
/// `fireRate = 0.2 s`; `EllenRipbro.cs:20-25, 65-71`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active || b.ripbro.special_frame.is_some());
    let can_fire =
        !ctx.player.on_ladder && ctx.player.wall_dir == 0 && !ctx.player.using_special && !busy;
    let fire = can_fire && ctx.input.fire_held;
    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
        ctx.player.fire_counter = FIRE_RATE - GUN_ANIM_STEP;
    }
    if !fire {
        return true;
    }
    ctx.player.fire_counter += ctx.t;
    while ctx.player.fire_counter >= FIRE_RATE {
        ctx.player.fire_counter -= FIRE_RATE;
        let dir = ctx.player.facing;
        ctx.player.gun_frame = 3;
        ctx.player.gun_counter = 0.0;
        let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
        let vel = Vec2::new(dir * PLASMA_SPEED, 0.0);
        spawn_primary_shot(
            ctx.commands,
            muzzle,
            vel,
            ctx.def.projectile,
            1,
            ctx.sprites.projectile.clone(),
            Color::NONE,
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
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::PlasmaTrail { pos: muzzle });
    }
    true
}

/// Steps Ripbro's `FlameWallExplosion` special animation (`0.0334 s`, FL3 wall
/// spawn at `(X + 5*dir, Y + 9)`, `0.2 s` ammo delay, ends at FL6;
/// `EllenRipbro.cs:27-91`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.ripbro.special_frame.is_some());

    if !active {
        if !ctx.player.using_special {
            return true;
        }
        let knife_busy = ctx
            .fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.rambro_knife_active);
        if ctx.player.special_ammo == 0 || knife_busy {
            ctx.player.using_special = false;
            ctx.player.special_thrown = false;
            return true;
        }
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.ripbro.special_frame = Some(0);
            b.ripbro.special_counter = 0.0;
        }
    }

    let mut spawn_wall = false;
    let mut finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && let Some(mut fl) = b.ripbro.special_frame
    {
        b.ripbro.special_counter += ctx.t;
        while b.ripbro.special_counter >= SPECIAL_FRAME_RATE {
            b.ripbro.special_counter -= SPECIAL_FRAME_RATE;
            fl += 1;
            if fl == 3 {
                spawn_wall = true;
                b.ripbro.ammo_delay = AMMO_DELAY;
            }
            if fl >= 6 {
                b.ripbro.special_frame = None;
                b.ripbro.special_counter = 0.0;
                finished = true;
                break;
            }
            b.ripbro.special_frame = Some(fl);
        }
    }

    if spawn_wall {
        let dir = ctx.player.facing;
        let origin = ctx.pos + Vec2::new(dir * WALL_OFFSET_X, WALL_OFFSET_Y);
        let wall_dir = if ctx.input.move_x > 0.0 {
            WallDir::Right
        } else if ctx.input.move_x < 0.0 {
            WallDir::Left
        } else if dir > 0.0 {
            WallDir::Right
        } else {
            WallDir::Left
        };
        spawn_flame_wall(ctx.commands, &RIPBRO_WALL, origin, wall_dir);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Flame);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: dir,
            },
        );
    }

    if finished {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Special animation body override: `(clamp(FL, 0, 6), 6)` (`EllenRipbro.cs:32`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let fl = b.ripbro.special_frame?;
    Some(BodyLook {
        sheet: None,
        cell: (fl.clamp(0, 6) as usize, 6),
    })
}

/// Gun sprite override: hidden during special and knife melee (C5;
/// `EllenRipbro.cs:30, 41`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = player.using_special
        || b.ripbro.special_frame.is_some()
        || b.rambro_knife_active
        || player.on_ladder
        || player.wall_dir != 0;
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

/// Resets transient Ripbro special state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.ripbro = RipbroState::default();
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}
