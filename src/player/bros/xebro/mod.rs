//! **Xebro (`id = 35`)** — exact 1-to-1 parity module for Xebro's 48×48 sword
//! swing with 32 px wall rays and sweep frames, acrobatic flip attack (with
//! mid-flip slash, 0.7× gravity, 0.5 s invulnerability, and 0.2 s landing
//! chain window), shared `DEFAULT_PUNCH` melee that switches to flip while the
//! Chakram is out, and the ricocheting returning Chakram special.
//!
//! Sources:
//! - `Xebro.cs:40-59` (`WallDrag`: clears `_hasFlipped`, cancels melee, blocks
//!   wall-drag while `gunFrame > 0`)
//! - `Xebro.cs:62-75, 588-599` (`OnDisable`, `Death`: destroys active Chakram)
//! - `Xebro.cs:130-140` (`UseFire`: `gunFrame = 8`, resets hit flags)
//! - `Xebro.cs:142-212` (`PressHighFiveMelee`, `StartFiring`: Fire + direction
//!   starts flip attack when not ducking and no wall within 24 px and
//!   `gunFrame <= 4`; mid-flip Fire strikes for 5 dmg, radius 19 at
//!   `(X + 5*dir, Y - 5)`, force `(220*dir, 260)`)
//! - `Xebro.cs:214-248` (`AttackWithNormalSword`, `RunFiring`, `IsAttacking`,
//!   `CanStartNewMelee`, `IsLockedInMelee`)
//! - `Xebro.cs:250-303` (`StartCustomMelee`, `Land`, `RunCustomMeleeMovement`,
//!   `HitCeiling`: grounded start FL3 -> FL9 launch `vy = 160 * 1.2`, speed
//!   `1.33×`; airborne start FL2 `vy = 160`; `invulnerableTime = 0.5 s`)
//! - `Xebro.cs:304-392` (`AnimateCustomMelee`, `CancelMelee`: cells
//!   `(19 + FL % 12, 10)` at `0.025 s`, 0.2 s landing chain window within
//!   34 px of ground)
//! - `Xebro.cs:432-496` (`MakeEffects`, sounds, `UseSpecial`, `ThrowChakram`,
//!   `CatchChakram`: spawn at `(X + 6.5*dir, Y + 6.5)`, dir `(dir, -1)`
//!   normalised, switches melee to flip while out, catch restores +1 ammo)
//! - `Xebro.cs:497-666` (`RunGun`: step `0.04 s`, sound at 6, grounded freeze
//!   at 5, `DealSwordDamage` at 4 with 32 px rays, deflect + `SwingSwordGround`
//!   + `SwingSwordEnemies` below 4; `SetGunPosition` `(+5, +4)`, `SetGunSprite`)
//! - `Xebro.cs:678-688` (`ApplyFallingGravity`: `0.7×` gravity while flipping)
//! - `Chakram.cs:105-458` (`Update`, `Fire`, `RunProjectile`, `HitUnits`,
//!   `Bounce`, `Richochet`, `TryReturnFromOffScreen`, `RunChakramCatch`,
//!   `RunLife`: never expires, accelerates 140 -> 200 at 400 px/s², returns
//!   after 6 bounces or unit hit, off-screen return after 1.5 s, catchable
//!   after >1 bounce or while returning within `|dx| < 9, |dy| < 14` of
//!   `Y + 10`, panics enemies within 32 px)
//! - `Xebro` prefab (`speed = 110`, `_jumpForce = 260`,
//!   `originalSpecialAmmo = 1`, `groundSwordDamage = 4`,
//!   `enemySwordDamage = 5`, `horizontalKnockForce = 120`,
//!   `verticalKnockForce = 150`, `flipJumpYI = 160`, `flipGravityM = 0.7`,
//!   `wallInFrontAttackDistance = 24`, `gunSprite` 48×48 at local `(+5, +4)`)
//! - `Chakram` prefab (`startingSpeed = 140`, `maxSpeed = 200`,
//!   `acceleration = 400`, `returningTargettingSpeed = 3`, `spinSpeed = -2000`,
//!   `damage = 6`, `projectileSize = 5`, `bouncesToReturn = 6`,
//!   `maxTargetsToKillToReturn = 6`, `offScreenReturnDelay = 1.5`,
//!   `causePanic = 1`, `panicRadius = 32`)
//! - `MapController.cs:88` (`DamageGround` uses `OverlapSphere` radius
//!   `range * 0.5f`, so Xebro's `range = 6` extra ground sweep uses radius 3)

mod chakram;
mod melee;
mod sword;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};

use super::super::{Action, ActiveSpecialBuffs, Player};
use super::punch;
use super::{BodyLook, BroCtx, GunLook, Motion};

pub(crate) use chakram::{run_special, step_chakram};
pub(crate) use melee::{start_melee, tick_melee};
pub(crate) use sword::run_primary;

const GUN_SIZE: Vec2 = Vec2::splat(48.0);
const GUN_OFFSET: Vec2 = Vec2::new(5.0, 4.0);
const GUN_STEP: f32 = 0.04;

const GROUND_SWORD_DAMAGE: i32 = 4;
const ENEMY_SWORD_DAMAGE: i32 = 5;
const HORIZONTAL_KNOCK_FORCE: f32 = 120.0;
const VERTICAL_KNOCK_FORCE: f32 = 150.0;
const SWORD_RAY_LEN: f32 = 32.0;

const WALL_IN_FRONT_ATTACK_DIST: f32 = 24.0;
const FLIP_JUMP_VY: f32 = 160.0;
const FLIP_GRAVITY_M: f32 = 0.7;
const FLIP_INVULN: f32 = 0.5;
const FLIP_CHAIN_WINDOW: f32 = 0.2;
const FLIP_FRAME_RATE: f32 = 0.025;
const FLIP_WINDUP_FAST_RATE: f32 = 0.022;
const FLIP_WINDUP_SLOW_RATE: f32 = 0.033;

const CHAKRAM_START_SPEED: f32 = 140.0;
const CHAKRAM_MAX_SPEED: f32 = 200.0;
const CHAKRAM_ACCEL: f32 = 400.0;
const CHAKRAM_RETURN_TURN_SPEED: f32 = 3.0;
const CHAKRAM_SPIN_DEG_PER_SEC: f32 = -2000.0;
const CHAKRAM_DAMAGE: i32 = 6;
const CHAKRAM_SIZE: f32 = 5.0;
const CHAKRAM_HALF: Vec2 = Vec2::splat(2.5);
const CHAKRAM_BOUNCES_TO_RETURN: u8 = 6;
const CHAKRAM_OFFSCREEN_DELAY: f32 = 1.5;
const CHAKRAM_PIERCE_POOL: i32 = 10_000;
/// Panic radius around an active visible Chakram (`Chakram` prefab `panicRadius = 32`).
pub(crate) const CHAKRAM_PANIC_RADIUS: f32 = 32.0;
pub(crate) const CHAKRAM_PANIC_TIME: f32 = 0.1;

/// Per-bro runtime state for Xebro (`id = 35`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XebroState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub flipping: bool,
    pub flip_frame: i32,
    pub flip_counter: f32,
    pub chakram_out: bool,
    pub chakram_caught: bool,
    /// True during both the grounded flip windup (`FL3..=8`) and airborne flip.
    pub flip_melee: bool,
    /// `Xebro._hasFlipped` (`Xebro.cs:34, 258`): prevents double airborne launch.
    pub has_flipped: bool,
    /// Remaining countdown (seconds) of the `0.2 s` landing flip-chain window
    /// (`Xebro._lastXebroFlipAttackPressTime`, `Xebro.cs:149, 323`).
    pub flip_press_window: f32,
    pub has_hit_with_slice: bool,
    pub has_hit_with_wall: bool,
    pub has_played_attack_hit_sound: bool,
    pub was_grounded: bool,
    pub prev_vel_y: f32,
    pub flip_speed_mult: f32,
}

/// Per-shot component for Xebro's Chakram (`Chakram.cs`).
#[derive(Component, Debug, Clone, Copy)]
pub struct ChakramState {
    pub dir: Vec2,
    pub speed: f32,
    pub bounces: u8,
    pub returning: bool,
    pub hidden_for: f32,
    pub last_pierce: i32,
    pub returning_from_offscreen: bool,
    pub can_be_caught: bool,
    pub spin_angle: f32,
    pub bloodiness: u8,
    pub bounce_fx_cooldown: f32,
    pub played_return_swoosh: bool,
}

/// Consumes `StrikeHits` for sword/flip hits, ticks the 0.2 s flip-chain
/// window, and applies caught-Chakram ammo restoration (`Xebro.cs:492-496`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut sliced = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| match h.tag {
            "xebro_sword" => {
                sliced = true;
                false
            }
            "xebro_flip" => false,
            _ => true,
        });
    }

    let mut play_slice_sfx = false;
    let mut do_shake = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let x = &mut b.xebro;
        if x.flip_press_window > 0.0 {
            x.flip_press_window = (x.flip_press_window - ctx.t).max(0.0);
        }
        if x.chakram_caught {
            x.chakram_caught = false;
            x.chakram_out = false;
            ctx.player.special_ammo = ctx.player.special_ammo.saturating_add(1);
        }
        if sliced {
            if !x.has_hit_with_slice {
                do_shake = true;
            }
            x.has_hit_with_slice = true;
            if !x.has_played_attack_hit_sound {
                x.has_played_attack_hit_sound = true;
                play_slice_sfx = true;
            }
        }
    }

    if play_slice_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);
    }
    if do_shake && let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.15);
    }
}

/// Applies punch movement or flip-attack air lerp & 0.7× gravity
/// (`Xebro.cs:40-59, 288-302, 678-688`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let (punch_active, flip_melee, flipping, gun_frame) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.punch.active,
                b.xebro.flip_melee,
                b.xebro.flipping,
                b.xebro.gun_frame,
            )
        })
        .unwrap_or((false, false, false, 0));

    // `Xebro.WallDrag` (`Xebro.cs:54-57`): ignore wall drag while swinging sword.
    if gun_frame > 0 {
        ctx.player.wall_dir = 0;
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro.prev_vel_y = ctx.player.vel.y;
    }

    if punch_active {
        punch::punch_movement(ctx, run_speed);
        return Motion::default();
    }

    if flip_melee {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let x = &mut b.xebro;
            if !ctx.player.grounded {
                let mult = if x.flip_speed_mult > 0.0 {
                    x.flip_speed_mult
                } else {
                    1.25
                };
                let target_vx = (ctx.def.speed * mult) * 1.26 * ctx.player.facing;
                let k = (ctx.t * 15.0).clamp(0.0, 1.0);
                ctx.player.vel.x += (target_vx - ctx.player.vel.x) * k;
                x.flip_speed_mult = 1.25;
            } else {
                x.flip_speed_mult = 1.0;
                if x.flip_frame <= 2 {
                    ctx.player.vel = Vec2::ZERO;
                }
            }
        }
        if flipping {
            return Motion {
                gravity: FLIP_GRAVITY_M,
                max_fall: 1.0,
            };
        }
    }

    Motion::default()
}

/// Body sprite override for flip attack (`row 10`) and shared punch melee
/// (`Xebro.cs:356, 365-372`, `BroBase.cs:870`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.xebro.flip_melee {
        let cell = if b.xebro.flipping {
            (19 + (b.xebro.flip_frame.max(0) as usize) % 12, 10)
        } else {
            (b.xebro.flip_frame.clamp(0, 15) as usize, 10)
        };
        return Some(BodyLook { sheet: None, cell });
    }
    if b.punch.active {
        return Some(BodyLook {
            sheet: None,
            cell: punch::punch_cell(b),
        });
    }
    None
}

/// Gun sprite override (`Xebro.cs:565-586`, C5): 48×48 sheet at `(+5, +4)`,
/// hidden while meleeing (punch or flip), throwing Chakram, on ladders, or
/// wall-dragging.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let x = &b.xebro;
    let hidden = x.flip_melee
        || b.punch.active
        || player.using_special
        || player.on_ladder
        || (player.wall_dir != 0 && x.gun_frame <= 0);
    let cell = if x.gun_frame > 0 {
        (x.gun_frame.clamp(0, 8) as usize, 0)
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
        size: GUN_SIZE,
        offset: GUN_OFFSET,
        hidden,
    }
}

/// Clears Xebro state on death (`Xebro.cs:62-75, 588-599`). Active Chakrams
/// are despawned by `step_chakram` when `player_feet` is `None`.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.xebro = XebroState::default();
        punch::cancel_punch(b);
    }
}
