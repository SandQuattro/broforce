//! **Double Bro Seven (`id = 25`)** — exact 1-to-1 parity module for Bond's
//! silenced PPK primary, ammo-selected spy gadgets (Martini, Jetpack, Laser
//! Wrist Watch, Balaclava, and 5-ammo Tear Gas branch), drunk idle animation,
//! and shared `BroBase` punch melee.
//!
//! Sources:
//! - `DoubleBroSevenSpecialType.cs:1-10` (`None = 0`, `Balaclava = 1`,
//!   `LaserWristWatch = 2`, `Jetpack = 3`, `Martini = 4`, `TearGas = 5`,
//!   `BalaclavaRemoval = 100`)
//! - `DoubleBroSeven.cs:78-92` (`UseFire` / `FireWeapon`: muzzle
//!   `(X + 14*dir, Y + 9.5)`, velocity `(250*dir, 0)`, `gunFrame = 3`,
//!   `CreateMuzzleFlashEffect`, `BulletBroHard` projectile)
//! - `DoubleBroSeven.cs:103-175` (`RunSpecial`: laser width decay `24/s`,
//!   Balaclava `5.0 s` countdown -> `BalaclavaRemoval`, Jetpack `0.8 s` fuel
//!   lift `yI += 200*t; yI *= 1 - 3*t` + dual plumes, Laser Watch sweep
//!   acceleration `+80 deg/s²` + `laserWidth = 4`)
//! - `DoubleBroSeven.cs:177-187` (`IsInStealthMode`: `balaclavaTime > 0`)
//! - `DoubleBroSeven.cs:189-279` (`StepLaser`: `350 px` ray from
//!   `(X + 4*dir, Y + 11)`, `0.33 deg` steps, close-ground skip `< 15 px`
//!   above `220 deg`, `minSquareLaserDist = 5`, `5` base damage + `+2` per
//!   repeated hit on same cell or unit; `CheckInput` lock during Laser)
//! - `DoubleBroSeven.cs:281-313` (`ApplyFallingGravity` skip during Jetpack
//!   `FL >= 5`; `StopUsingSpecialRPC` cleanup; `Death`/`Gib` laser cutoff)
//! - `DoubleBroSeven.cs:315-466` (`PressSpecial`, `StartLaser`,
//!   `SetBalaclavaTime(5f)`, `SetFuel(0.8f)`, `PutOnBalaclava` ->
//!   `Map.ForgetPlayer` + `balaclavaMaterial`, `UseSpecial`: Jetpack `yI = 250`
//!   plus `LIFTOFF_WALL_SMALL` at `(X - 5*dir, Y + 9)` `WallDir::Any`, TearGas
//!   throw `(200*dir, 150)` from `(X + 6*dir, Y + 10)`, Martini glass throw
//!   `(100*dir, 110)` from `(X + 6*dir, Y + 10)`)
//! - `DoubleBroSeven.cs:468-590` (`AnimateActualIdleFrames`: drunk idle cells
//!   `(25 + FL % 7, 6)` when `martinisDrunk > 2`; `AnimateSpecial`: Martini
//!   `(clamp(FL, 0, 10), 6)` @ `0.0334 s` with FL5 `0.25 s` hold, FL10 throw,
//!   FL11 end; Jetpack `(14 + clamp(FL, 0, 6), 7)`; Laser `(clamp(FL, 0, 12), 7)`
//!   FL9 ammo -1; Balaclava `(26 + clamp(FL, 0, 5), 7)` forward / backward)
//! - `MartiniGlass.cs:1-27` (`Bounce -> Death`, `MakeEffects` glass shards,
//!   zero damage)
//! - Prefab `DoubleBroSeven` (`fireRate = 0.27`, `originalSpecialAmmo = 4`,
//!   `startLaserAngle = 265`, `endLaserAngle = 120`, `laserAngleSpeed = 120`,
//!   `laserAngleAcceleration = 80`, `meleeType = 1` Punch, `BulletBroHard`
//!   `damage = 4`, `life = 0.5`, `balaclavaMaterial` -> `00Bro7_Balaclava_anim`,
//!   `gunSprite` 32×32 at local `(0, 0)`).
//!
//! Out-of-scope original code not ported:
//! - `giveMartiniAchievement` (`MartiniGlass.cs:6`, no Steam achievements)
//! - `AnimateInseminationFrames` (`DoubleBroSeven.cs:71-76`, no alien facehugger)
//! - `HeroController.FlashSpecialAmmo` (`DoubleBroSeven.cs:333, 463`, no HUD flash)
//! - `PerformStomachPunchAttack` (`DoubleBroSeven.cs:596-610`, unreferenced helper;
//!   prefab `meleeType = 1` uses standard `BroBase` `DEFAULT_PUNCH`)

mod gadgets;
mod laser;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{body_frame_with_flags, wall_climb_frame, wall_drag_frame};
use super::super::weapons::spawn_primary_shot;
use super::super::{Action, ActiveSpecialBuffs, BODY_SIZE, GUN_ANIM_STEP, Player};
use super::punch;
use super::{BodyLook, BroCtx, GunLook, Motion};
use laser::{LASER_ORIGIN_OFFSET, LASER_WIDTH};

pub(crate) use gadgets::run_special;

/// Index into `PlayerSprites.extra` matching `EXTRA_SHEETS[25]` in
/// `scripts/extract_bro_defs.py` and `extra_sheets(25)` in `src/assets/mod.rs`.
pub(crate) const EXTRA_BALACLAVA: usize = 0;

const FIRE_RATE: f32 = 0.27;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 9.5;
const BULLET_SPEED: f32 = 250.0;

const JETPACK_THRUST: f32 = 200.0;
const JETPACK_DAMP: f32 = 3.0;
const LASER_WIDTH_DECAY: f32 = 24.0;

/// Marker component attached to Bond's thrown empty martini glass (`MartiniGlass.cs:1-27`).
/// Breaks on terrain contact into harmless glass shards without damaging units or terrain.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MartiniShard;

/// Active spy gadget selected by `SpecialAmmo` (`DoubleBroSevenSpecialType.cs:1-10`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Gadget {
    #[default]
    None,
    Martini,
    Jetpack,
    Laser,
    Balaclava,
    TearGas,
}

/// Maps remaining special ammo to the spy gadget fired on `PressSpecial`
/// (`DoubleBroSeven.cs:327`, `DoubleBroSevenSpecialType.cs:1-10`).
pub fn gadget_for_ammo(ammo: u8) -> Gadget {
    match ammo {
        5 => Gadget::TearGas,
        4 => Gadget::Martini,
        3 => Gadget::Jetpack,
        2 => Gadget::Laser,
        1 => Gadget::Balaclava,
        _ => Gadget::None,
    }
}

/// Per-bro runtime state for Double Bro Seven (`id = 25`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DoubleBroSevenState {
    pub gadget: Gadget,
    pub frame: i32,
    pub counter: f32,
    pub martinis: u8,
    pub fuel: f32,
    pub laser_angle: f32,
    pub laser_speed: f32,
    pub laser_target: Option<IVec2>,
    pub laser_repeat: u8,
    pub balaclava_time: f32,
    pub removing: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub jetpack_activated: bool,
    pub laser_unit_target: Option<Entity>,
    pub laser_last_hit: Option<Vec2>,
    pub laser_width: f32,
    pub laser_beam_end: Vec2,
    pub laser_sfx_timer: f32,
    pub plume_timer: f32,
    pub teargas_thrown: bool,
    pub forget_mooks_pending: bool,
}

pub(super) fn with_state<R>(
    ctx: &mut BroCtx,
    f: impl FnOnce(&mut BroCtx, &mut DoubleBroSevenState) -> R,
) -> R {
    let mut st = ctx
        .fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.double_bro_seven))
        .unwrap_or_default();
    let out = f(ctx, &mut st);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.double_bro_seven = st;
    }
    out
}

pub(super) fn stop_using_special(player: &mut Player, st: &mut DoubleBroSevenState) {
    st.gadget = Gadget::None;
    st.frame = 0;
    st.counter = 0.0;
    st.fuel = 0.0;
    st.jetpack_activated = false;
    st.laser_target = None;
    st.laser_unit_target = None;
    st.laser_repeat = 0;
    st.laser_last_hit = None;
    st.balaclava_time = 0.0;
    st.removing = false;
    st.teargas_thrown = false;
    player.using_special = false;
    player.special_thrown = false;
    player.frame = 0;
    player.frame_counter = 0.0;
}

fn is_drunk_idle(st: &DoubleBroSevenState, player: &Player) -> bool {
    st.martinis > 2
        && st.gun_frame <= 0
        && player.action == Action::Idle
        && !player.using_special
        && !player.was_fire
}

/// Steps passive per-frame timers: gun recoil decay, one-frame `ForgetPlayer`
/// pulse reset, Fire-cancels-punch, fading laser width, and Balaclava `5.0 s`
/// countdown (`DoubleBroSeven.cs:103-134`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    // Pressing Fire cancels active punch melee (`TestVanDammeAnim.UseFire`).
    if ctx.input.fire_held
        && !ctx.player.using_special
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }

    with_state(ctx, |ctx, st| {
        st.forget_mooks_pending = false;

        if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            while st.gun_counter >= GUN_ANIM_STEP && st.gun_frame > 0 {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
            }
        }

        // Fade out laser beam after `LaserWristWatch` ends (`DoubleBroSeven.cs:105-118`).
        if st.gadget != Gadget::Laser && st.laser_width > 0.0 {
            st.laser_width = (st.laser_width - LASER_WIDTH_DECAY * ctx.t).max(0.0);
            if st.laser_width > 0.1 {
                let dir = ctx.player.facing;
                let origin =
                    ctx.pos + Vec2::new(LASER_ORIGIN_OFFSET.x * dir, LASER_ORIGIN_OFFSET.y);
                emit_vfx(
                    &mut ctx.fb.vfx,
                    VfxEvent::LaserBeam {
                        start: origin,
                        end: st.laser_beam_end,
                        width: st.laser_width,
                        color: Color::srgba(
                            1.0,
                            0.15,
                            0.15,
                            (st.laser_width / LASER_WIDTH).clamp(0.0, 1.0),
                        ),
                    },
                );
            }
        }

        // Balaclava `5.0 s` countdown (`DoubleBroSeven.cs:123-134`).
        if st.gadget == Gadget::Balaclava && !st.removing {
            st.balaclava_time = (st.balaclava_time - ctx.t).max(0.0);
            if st.balaclava_time <= 0.0 {
                st.removing = true;
                st.frame = 0;
                st.counter = 0.0;
                ctx.player.using_special = true;
                ctx.player.frame = 0;
                ctx.player.frame_counter = 0.0;
                emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            }
        }
    });
}

/// Locks player input while sweeping the Laser Watch (`DoubleBroSeven.cs:256-262`).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.double_bro_seven.gadget == Gadget::Laser
}

/// Applies Jetpack lift + zero gravity (`FL >= 5`), grounded gadget windup
/// stops (`IsWalking()`), and shared `BroBase` punch movement
/// (`DoubleBroSeven.cs:135-149, 281-287, 493-586`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    if ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active) {
        punch::punch_movement(ctx, run_speed);
        return Motion::default();
    }

    with_state(ctx, |ctx, st| {
        let grounded_walking = ctx.player.grounded && ctx.player.vel.y < 10.0;
        match st.gadget {
            Gadget::Martini if st.frame < 10 && grounded_walking => {
                ctx.player.vel.x = 0.0;
            }
            Gadget::Jetpack => {
                if st.frame < 5 && grounded_walking {
                    ctx.player.vel.x = 0.0;
                } else if st.frame >= 5 && st.fuel > 0.0 {
                    ctx.player.vel.y += JETPACK_THRUST * ctx.t;
                    ctx.player.vel.y *= (1.0 - JETPACK_DAMP * ctx.t).max(0.0);
                    ctx.player.grounded = false;
                    return Motion {
                        gravity: 0.0,
                        max_fall: 1.0,
                    };
                }
            }
            Gadget::Laser if grounded_walking => {
                ctx.player.vel.x = 0.0;
            }
            Gadget::Balaclava if (ctx.player.using_special || st.removing) && grounded_walking => {
                ctx.player.vel.x = 0.0;
            }
            _ => {}
        }
        Motion::default()
    })
}

/// Fires Bond's silenced PPK (`(X + 14*dir, Y + 9.5)`, `250*dir`, `fireRate 0.27`,
/// prefab damage `4`, life `0.5`; `DoubleBroSeven.cs:78-92`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let punch_busy = ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active);
    let can_fire = !ctx.player.using_special && !punch_busy;
    let fire = can_fire && ctx.input.fire_held;
    let fire_rate = if ctx.def.fire_rate > 0.0 {
        ctx.def.fire_rate
    } else {
        FIRE_RATE
    };
    if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
        ctx.player.fire_counter = fire_rate - GUN_ANIM_STEP;
    }
    if !fire {
        return true;
    }
    ctx.player.fire_counter += ctx.t;
    while ctx.player.fire_counter >= fire_rate {
        ctx.player.fire_counter -= fire_rate;
        let dir = ctx.player.facing;
        let muzzle = ctx.pos + Vec2::new(dir * MUZZLE_OFFSET_X, MUZZLE_OFFSET_Y);
        let vel = Vec2::new(dir * BULLET_SPEED, 0.0);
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
        ctx.player.gun_frame = 3;
        ctx.player.gun_counter = 0.0;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.double_bro_seven.gun_frame = 3;
            b.double_bro_seven.gun_counter = 0.0;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: muzzle,
                facing: dir,
            },
        );
    }
    true
}

/// Starts Bond's shared `BroBase` punch melee (`DoubleBroSeven` prefab `meleeType = 1`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps Bond's shared `BroBase` punch melee.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    punch::tick_punch(ctx, &punch::DEFAULT_PUNCH);
}

/// Body sprite override: handles all spy gadget animations, Balaclava extra
/// sheet (`EXTRA_BALACLAVA`), drunk idle `(25 + FL % 7, 6)`, and `DEFAULT_PUNCH`
/// (`DoubleBroSeven.cs:468-586`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let st = &b.double_bro_seven;
    let wearing_balaclava = st.gadget == Gadget::Balaclava
        && ((st.balaclava_time > 0.0 && !player.using_special) || st.removing);
    let sheet = if wearing_balaclava {
        Some(EXTRA_BALACLAVA)
    } else {
        None
    };

    if player.using_special {
        let cell = match st.gadget {
            Gadget::Martini => (st.frame.clamp(0, 10) as usize, 6),
            Gadget::Jetpack => (14 + st.frame.clamp(0, 6) as usize, 7),
            Gadget::Laser => (st.frame.clamp(0, 12) as usize, 7),
            Gadget::Balaclava if st.removing => (26 + (5 - st.frame).clamp(0, 5) as usize, 7),
            Gadget::Balaclava => (26 + st.frame.clamp(0, 5) as usize, 7),
            Gadget::TearGas => (17 + st.frame.clamp(0, 7) as usize, 4),
            Gadget::None => return None,
        };
        return Some(BodyLook { sheet, cell });
    }

    if b.punch.active {
        return Some(BodyLook {
            sheet,
            cell: punch::punch_cell(b),
        });
    }

    if is_drunk_idle(st, player) {
        return Some(BodyLook {
            sheet,
            cell: (25 + (player.frame.max(0) as usize % 7), 6),
        });
    }

    if wearing_balaclava {
        let ordinary = || match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => wall_climb_frame(player.frame, player.knife_hand, 0.0),
            _ => body_frame_with_flags(player.action, player.frame, player.vel, true),
        };
        let cell = b.acrobatics.body_cell(player).unwrap_or_else(ordinary);
        return Some(BodyLook { sheet, cell });
    }

    None
}

/// Gun sprite override (C5): hidden during specials, punch melee, drunk idle,
/// ladder, and wall climb/drag (`DoubleBroSeven.cs:474, 490, 520, 540, 556, 574`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.double_bro_seven;
    let hidden = player.using_special
        || b.punch.active
        || player.on_ladder
        || player.wall_dir != 0
        || is_drunk_idle(st, player);
    let cell = if st.gun_frame > 0 {
        (st.gun_frame.clamp(0, 7) as usize, 0)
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

/// Clears active gadget, laser beam, balaclava, and punch state on death
/// (`DoubleBroSeven.cs:310-325`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.double_bro_seven = DoubleBroSevenState::default();
        punch::cancel_punch(b);
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}
