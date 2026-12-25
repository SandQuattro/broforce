//! **Broney Ross (`id = 41`)** — exact 1-to-1 parity module for Broney Ross's
//! alternating dual handguns, 3-grenade sequential `GrenadeSticky` swarm
//! special, and `BroBase` combat knife melee.
//!
//! Sources:
//! - `BroneyRoss.cs:15-18` (`SetGunPosition`: `xOffset + 2f`)
//! - `BroneyRoss.cs:20-56` (`UseFire`, `FireWeapon`: alternating muzzles
//!   `X + 5.5*dir` rear hand / `X + 16.5*dir` front hand at `Y + 9.5`,
//!   `gunFrame = 6` rear / `3` front, circular spray
//!   `Math.Point3OnCircle(Random.value * 0.2f - 0.05f, 450f)`,
//!   `PlayAttackSound`, `CreateMuzzleFlashEffect`)
//! - `BroneyRoss.cs:58-74` (`RunGun`: `0.0334 s` step, `gunFrame--`,
//!   `if (gunFrame == 3) gunFrame = 0`)
//! - `BroneyRoss.cs:76-90` (`SetGunSprite`: normal `(gunFrame, 0)`,
//!   `Run` `(frame % 8, 1)`, `DuckRun` `(8 + frame % 8, 1)`)
//! - `BroneyRoss.cs:92-160` (`UseSpecial`, `AnimateSpecial`: `0.0334 s`,
//!   cells `(17 + clamp(FL, 0, 7), 4)`, FL4 throws `GrenadeSticky` at
//!   `(X + 8*dir, Y + 8)` with velocities `(115*dir, 105)`, `(160*dir, 130)`,
//!   `(200*dir, 155)`, sets `stickGrenadeSwarmIndex = 0, 1, 2`, loops FL4 -> FL1
//!   until 3 thrown, decrements `SpecialAmmo` on the third throw only, ends at
//!   FL7, `PlayThrowLightSound(0.4f)`)
//! - `GrenadeSticky.cs:17-169` (`Bounce`, `RunMovement`, `CheckStuck`, `Update`,
//!   `TryStickToUnit`, `StickToUnit`, `PlayStuckSound`, `DetachFromUnit`: fuse
//!   clamped to `1 + 0.25 * stickGrenadeSwarmIndex` s on first terrain or unit
//!   stick; stuck unit panics for `life + 0.2` s; detaches on unit death;
//!   unsticks when supporting terrain breaks)
//! - `BroneyRoss` prefab (`speed = 110`, `_jumpForce = 260`, `fireRate = 0.1`,
//!   `originalSpecialAmmo = 3`, `meleeType = 0` combat knife, `Projectile`
//!   `damage = 2`, `life = 0.22`, `GrenadeSticky` `damage = 25`, `range = 48`,
//!   `lifeM = 0.8` -> initial fuse `2.0 s`, `gravityM = 1.0` -> `500 px/s^2`,
//!   `size = 3.0`)
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`BroneyRoss.cs:24`, no wildlife entities)
//! - `SetGunSprite` one-armed ladder hang / zipline `+ 9` column branch
//!   (`BroneyRoss.cs:78-85`, no one-armed ladder hang or zipline entities)
//! - `HeroController.FlashSpecialAmmo` (`BroneyRoss.cs:131`, no HUD ammo flash)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::specials::Grenade;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player, SPECIAL_FRAME_RATE, Z_BULLET,
};
use super::{BodyLook, BroCtx, GunLook};

const REAR_MUZZLE_X: f32 = 5.5;
const FRONT_MUZZLE_X: f32 = 16.5;
const MUZZLE_Y: f32 = 9.5;
const GUN_OFFSET_X: f32 = 2.0;
const FIRE_RATE: f32 = 0.1;

/// Initial `GrenadeSticky` fuse from `Shrapnel.Launch`: `2.5 * lifeM (0.8) = 2.0 s`.
pub(crate) const STICKY_INITIAL_LIFE: f32 = 2.0;
/// `Shrapnel.ApplyGravity` (`gravityM = 1.0`): `500 px/s^2`.
pub(crate) const STICKY_GRAVITY: f32 = 500.0;

const THROW_OFFSET_X: f32 = 8.0;
const THROW_OFFSET_Y: f32 = 8.0;
const THROW_VELOCITIES: [(f32, f32); 3] = [(115.0, 105.0), (160.0, 130.0), (200.0, 155.0)];

/// Per-bro runtime state for Broney Ross (`id = 41`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroneyRossState {
    pub rear_hand: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub special_frame: Option<i32>,
    pub special_counter: f32,
    pub thrown: u8,
}

/// Marker on Broney Ross's `GrenadeSticky` special (`BroneyRoss.cs:117-125`,
/// `GrenadeSticky.cs:17-36, 134-137`). Determines the post-stick fuse
/// `1.0 + 0.25 * index` s.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwarmSticky {
    pub index: u8,
}

/// Unit-attachment state for `GrenadeSticky` (`GrenadeSticky.cs:8-13, 104-169`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct StickyUnit {
    pub target: Option<(Entity, Vec2)>,
    pub sticky_to_units: bool,
}

impl Default for StickyUnit {
    fn default() -> Self {
        Self {
            target: None,
            sticky_to_units: true,
        }
    }
}

/// Steps Broney Ross's gun recoil decay (`BroneyRoss.RunGun`, `BroneyRoss.cs:58-74`):
/// rear hand decays `6 -> 5 -> 4 -> 0` (skipping `3`), front hand `3 -> 2 -> 1 -> 0`.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broney_ross;
        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
                if st.gun_frame == 3 {
                    st.gun_frame = 0;
                }
            }
        }
        ctx.player.gun_frame = st.gun_frame;
        ctx.player.gun_counter = st.gun_counter;
    }
}

/// Fires Broney Ross's alternating dual handguns (`BroneyRoss.UseFire` /
/// `FireWeapon`, `BroneyRoss.cs:20-56`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let busy = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.rambro_knife_active || b.broney_ross.special_frame.is_some());
    let can_fire =
        !ctx.player.on_ladder && ctx.player.wall_dir == 0 && !ctx.player.using_special && !busy;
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
        // `BroneyRoss.cs`: `frontgun` starts `false`, so shot 0 fires rear hand
        // (`5.5`, `gunFrame = 6`), then toggles to front hand (`16.5`, `gunFrame = 3`).
        let rear = ctx
            .fb
            .buffs
            .as_deref_mut()
            .map(|b| {
                let st = &mut b.broney_ross;
                let use_rear = !st.rear_hand;
                st.rear_hand = use_rear;
                st.gun_frame = if use_rear { 6 } else { 3 };
                st.gun_counter = 0.0;
                use_rear
            })
            .unwrap_or(true);

        ctx.player.gun_frame = if rear { 6 } else { 3 };
        ctx.player.gun_counter = 0.0;

        let muzzle_x = if rear { REAR_MUZZLE_X } else { FRONT_MUZZLE_X };
        let muzzle = Vec2::new(ctx.pos.x + dir * muzzle_x, ctx.pos.y + MUZZLE_Y);

        super::brohard::spawn_dual_smg_shot(
            ctx.commands,
            ctx.def,
            ctx.sprites,
            ctx.fb,
            ctx.rng,
            muzzle,
            dir,
        );
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::ShellCasing {
                pos: muzzle - Vec2::new(dir * 6.0, 0.0),
                facing: dir,
            },
        );
    }
    true
}

/// Steps Broney Ross's 3-grenade sticky-swarm special animation
/// (`BroneyRoss.UseSpecial` / `AnimateSpecial`, `BroneyRoss.cs:92-160`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let active = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broney_ross.special_frame.is_some());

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
            b.broney_ross.special_frame = Some(0);
            b.broney_ross.special_counter = 0.0;
            b.broney_ross.thrown = 0;
        }
    }

    let mut pending_throws: Vec<u8> = Vec::new();
    let mut finished = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut()
        && let Some(mut fl) = b.broney_ross.special_frame
    {
        let st = &mut b.broney_ross;
        st.special_counter += ctx.t;
        while st.special_counter >= SPECIAL_FRAME_RATE {
            st.special_counter -= SPECIAL_FRAME_RATE;
            fl += 1;
            if fl == 4 {
                let idx = st.thrown;
                pending_throws.push(idx);
                st.thrown = st.thrown.saturating_add(1);
                if st.thrown < 3 {
                    fl = 1;
                }
            }
            if fl >= 7 {
                st.special_frame = None;
                st.special_counter = 0.0;
                st.thrown = 0;
                finished = true;
                break;
            }
            st.special_frame = Some(fl);
        }
    }

    for idx in pending_throws {
        if ctx.player.special_ammo == 0 {
            continue;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        if idx == 2 {
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        }
        let dir = ctx.player.facing;
        let (vx, vy) = THROW_VELOCITIES[usize::from(idx.min(2))];
        let origin = ctx.pos + Vec2::new(dir * THROW_OFFSET_X, THROW_OFFSET_Y);
        let sdef = ctx.def.special;
        let simage = ctx
            .sprites
            .special
            .clone()
            .unwrap_or_else(|| ctx.sprites.grenade.clone());
        ctx.commands.spawn((
            Grenade {
                vel: Vec2::new(dir * vx, vy),
                life: STICKY_INITIAL_LIFE,
                spin: (-dir * 260.0_f32).to_radians(),
                def: sdef,
                stuck: false,
            },
            SwarmSticky { index: idx },
            StickyUnit::default(),
            Sprite {
                image: simage,
                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
        ));
    }

    if finished {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        ctx.player.frame = 0;
        ctx.player.frame_counter = 0.0;
    }
    true
}

/// Special animation body override: `(17 + clamp(FL, 0, 7), 4)`
/// (`BroneyRoss.AnimateSpecial`, `BroneyRoss.cs:141-142`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let fl = b.broney_ross.special_frame?;
    Some(BodyLook {
        sheet: None,
        cell: (17 + fl.clamp(0, 7) as usize, 4),
    })
}

/// Gun sprite override: hidden during knife melee, special throw, ladder, and
/// wall climb/drag (C5); gun X offset `+2` (`BroneyRoss.cs:15-18, 76-90`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = player.using_special
        || b.broney_ross.special_frame.is_some()
        || b.rambro_knife_active
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.broney_ross.gun_frame > 0 {
        (b.broney_ross.gun_frame.clamp(0, 6) as usize, 0)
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
        offset: Vec2::new(GUN_OFFSET_X, 0.0),
        hidden,
    }
}

/// Resets transient Broney Ross state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broney_ross = BroneyRossState::default();
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}
