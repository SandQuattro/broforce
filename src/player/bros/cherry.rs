//! **Cherry Broling (`id = 22`)** — exact 1-to-1 parity module for Cherry
//! Broling's prosthetic leg machine-gun (mid-air hover aim-rotation and
//! grounded Down horizontal spray), `Rocket` special with somersault flip,
//! and bouncing knife-kick melee.
//!
//! Sources:
//! - `CherryBroling.cs:5-28` (`currentFireDirection`, aim vectors,
//!   `hoverSinSpeed`, `hoverSinStart`, `hoverSinForce`, `defaultHoverForce`,
//!   `somersaulting`, `somersaultFrame`, `hoverTime`)
//! - `CherryBroling.cs:34-47` (`WallDrag` cancels `somersaulting`)
//! - `CherryBroling.cs:60-85` (`Jump` resets `hoverSinCounter = hoverSinStart`
//!   and seeds `currentFireDirection`; `Land` cancels somersault and resets
//!   `hoverSinCounter`)
//! - `CherryBroling.cs:143-151` (`CheckInput`: grounded Down or ducking+Fire
//!   suppresses `left`/`right`)
//! - `CherryBroling.cs:153-165` (`RunFiring`: `1.2x` cadence while
//!   `hoverTime > 0`, blocked during `somersaulting`)
//! - `CherryBroling.cs:167-195` (`PressSpecial`, `AnimateSpecial`: clears
//!   `invulnerableTime`, cancels `doingMelee`, runs `UseSpecial` immediately
//!   with no throw windup)
//! - `CherryBroling.cs:197-220` (`Update`: `hoverTime` decay, `hoverSinCounter`
//!   decay while airborne and `yI < 70`, somersault cancel off-air/wall;
//!   `AnimateActualIdleDuckingFrames` cell `(8, 3)`)
//! - `CherryBroling.cs:222-306` (`UseFire`: grounded Down/ducking fires from
//!   `(X + 10*dir, Y + 6)` at `(400*dir, ±20)`; otherwise rotates
//!   `currentFireDirection` by `0.2`/`0.3`/`0.4` rad (`45` mag delta) toward
//!   target direction, fires from `(X - 2.5*dir + (9|5)*nx, Y - 1)`, applies
//!   3-band hover lift and side push `-aim.x * (0.05|0.025)`)
//! - `CherryBroling.cs:308-346` (`SetGunPosition(x, y - 2)`, `FireWeapon`:
//!   `gunFrame = 3`, `vx + 0.166*xI`, `vy + 0.33*yI`,
//!   `CreateMuzzleFlashRoundEffect`; `ActivateGun`, `SetGunSprite` ducking
//!   `(f + 12, 0)`, straight down `(f, 0)`, forward `(f, 1)`, backward
//!   `(f + 6, 1)`)
//! - `CherryBroling.cs:348-369` (`Knock`: clamps knock and sets `hoverTime = 1`;
//!   `AnimateJumping`: somersault cells `(0..=10, 7)` at `0.04 s`)
//! - `CherryBroling.cs:371-419` (`UseSpecial`: ammo `-1`; grounded ducking/Down
//!   fires `Rocket` from `(X + 10*dir, Y + 6)` at `(400*dir, 0)` with
//!   `-60*dir` push and no somersault; otherwise somersaults, resets aim,
//!   applies `vy -= 0.5*aim.y`, `vx -= 0.1*aim.x`, and fires `Rocket` from
//!   `(X, Y + 4)` at `1.2*aim`)
//! - `CherryBroling.cs:421-560` (`PerformKnifeKickMeleeAttack`,
//!   `StartCustomMelee`, `RunCustomMeleeMovement`, `AnimateCustomMelee`: cells
//!   `(18 + clamp(FL, 0, 11), 8)`, FL0..=4 frozen, FL5..=7 `1.5*speed` &
//!   `vy = 50` (or homing `0.5*speed + (target_x - X)*6`), FL8..=13
//!   `0.8*speed`, FL9..=13 strike dmg `8`, half `(10, 24)` at
//!   `(X + 8*dir, Y + 8 - (vy < -60 ? 6 : 0))`, force `(200*dir, 500)`; hit
//!   cancels melee, gives `vy = 400`, `invuln = 0.2`, and starts somersault)
//! - `BroBase.cs:666-693, 822-844` (`TryMeleeTerrain`, `AnimateMeleeCommon`)
//! - `TestVanDammeAnim.cs:6123-6136, 9299-9333, 9397, 9535-9546`
//!   (`StartFiring`, `SetMeleeType`, `Map.IsUnitNearby` homing probe, `RunGun`)
//! - `Rocket.cs:96, 179-198` (`Rocket.RunSmokeTrail`, `MakeEffects`)
//! - `CherryBroling` prefab (`speed = 125`, `_jumpForce = 260`,
//!   `fireRate = 0.0925`, `originalSpecialAmmo = 5`,
//!   `fireLeftDirection = (-160, -330)`, `fireRightDirection = (160, -330)`,
//!   `fireLeftWallDirection = (-330, -160)`, `fireRightWallDirection = (330, -160)`,
//!   `fireDownDirection = (0, -370)`, `hoverSinSpeed = 5.0`,
//!   `hoverSinStart = 3.0`, `hoverSinForce = 0.12`, `defaultHoverForce = 0.20`,
//!   `projectile` `BulletRambro` `damage = 2`, `life = 0.35`,
//!   `rocketGrenade` `Rocket` `damage = 10`, `life = 0.62`, `range = 48.0`,
//!   `gunSprite` 32×32 at offset `(0, 15)`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`CherryBroling.cs:298`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`CherryBroling.cs:186, 415`, no HUD flash)
//! - `RollOnLand` / `KickDoors` (`CherryBroling.cs:81, 89, 543`, no roll/door system)

use std::f32::consts::PI;

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::apply_ground_friction;
use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, GUN_ANIM_STEP, Player, TERRAIN_HALF, Z_BULLET,
};
use super::brommando::BrommandoRocket;
use super::{BodyLook, BroCtx, GunLook, Motion, spawn_strike, strike_wall};

/// Prefab `CherryBroling` aim vectors (`CherryBroling.cs:5-18`, serialized prefab values).
const FIRE_DOWN_DIR: Vec2 = Vec2::new(0.0, -370.0);
const FIRE_LEFT_DIR: Vec2 = Vec2::new(-160.0, -330.0);
const FIRE_RIGHT_DIR: Vec2 = Vec2::new(160.0, -330.0);
const FIRE_LEFT_WALL_DIR: Vec2 = Vec2::new(-330.0, -160.0);
const FIRE_RIGHT_WALL_DIR: Vec2 = Vec2::new(330.0, -160.0);

const ROTATE_SIDE_RAD: f32 = 0.2;
const ROTATE_DOWN_RAD: f32 = 0.3;
const ROTATE_WALL_RAD: f32 = 0.4;
const ROTATE_MAG_DELTA: f32 = 45.0;

/// Prefab `CherryBroling` hover constants (`CherryBroling.cs:20-28`, prefab overrides).
const HOVER_SIN_SPEED: f32 = 5.0;
const HOVER_SIN_START: f32 = 3.0;
const HOVER_SIN_FORCE: f32 = 0.12;
const DEFAULT_HOVER_FORCE: f32 = 0.20;
const HOVER_SIN_VY_CAP: f32 = 70.0;
const HOVER_LOW_VY: f32 = 30.0;
const HOVER_MID_VY: f32 = 80.0;
const HOVER_MID_FORCE: f32 = 0.15;
const HOVER_HIGH_FORCE: f32 = 0.05;
const SIDE_PUSH_NORMAL: f32 = 0.05;
const SIDE_PUSH_DASH: f32 = 0.025;

const KNOCK_BOOST_TIME: f32 = 1.0;
const KNOCK_BOOST_RATE_MULT: f32 = 1.2;

const GROUND_FIRE_SPEED: f32 = 400.0;
const GROUND_FIRE_OFFSET_X: f32 = 10.0;
const GROUND_FIRE_OFFSET_Y: f32 = 6.0;
const AIR_FIRE_OFFSET_X: f32 = 2.5;
const AIR_FIRE_OFFSET_Y: f32 = -1.0;
const AIR_FIRE_SIDE_NORM_X: f32 = 9.0;
const AIR_FIRE_DOWN_NORM_X: f32 = 5.0;
const INHERIT_VX: f32 = 0.166;
const INHERIT_VY: f32 = 0.33;
const GUN_RECOIL_FRAME: i32 = 3;

const FLIP_FRAME_RATE: f32 = 0.04;
const FLIP_MAX_FRAME: i32 = 10;

/// Prefab `CherryBroling.rocketGrenade` (`Rocket`) constants (`CherryBroling.cs:371-410`).
const ROCKET_LIFE: f32 = 0.62;
const ROCKET_SPEED_MULT: f32 = 1.2;
const ROCKET_DUCK_SPEED: f32 = 400.0;
const ROCKET_DUCK_PUSH: f32 = 60.0;
const ROCKET_AIR_VY_RECOIL: f32 = 0.5;
const ROCKET_AIR_VX_RECOIL: f32 = 0.1;

/// Knife-kick melee constants (`CherryBroling.cs:421-560`, `BroBase.cs:666-693, 822-844`).
const KICK_FRAME_RATE: f32 = 0.025;
const KICK_STRIKE_RATE: f32 = 0.0167;
const KICK_START_COUNTER: f32 = -0.05;
const KICK_FL1_HOLD: f32 = 0.0334;
const KICK_FOLLOWUP_HOLD: f32 = 0.08;
const KICK_HOP_VY: f32 = 50.0;
const KICK_DAMAGE: i32 = 8;
const KICK_TERRAIN_DAMAGE: i32 = 2;
const KICK_HALF: Vec2 = Vec2::new(10.0, 24.0);
const KICK_OFFSET_X: f32 = 8.0;
const KICK_OFFSET_Y: f32 = 8.0;
const KICK_FALL_Y_SHIFT: f32 = -6.0;
const KICK_FALL_VY_THRESHOLD: f32 = -60.0;
const KICK_FORCE_X: f32 = 200.0;
const KICK_FORCE_Y: f32 = 500.0;
const KICK_BOUNCE_VY: f32 = 400.0;
const KICK_HIT_INVULN: f32 = 0.2;
const KICK_TARGET_RANGE: f32 = 44.0;
const KICK_TARGET_VERT: f32 = 14.0;
const KICK_TAG: &str = "cherry_kick";

/// Per-bro runtime state for Cherry Broling (`id = 22`).
#[derive(Debug, Clone, PartialEq)]
pub struct CherryState {
    pub aim: Vec2,
    pub fire_counter: f32,
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub hover_sin: f32,
    pub boost_time: f32,
    pub flip_frame: Option<i32>,
    pub flip_counter: f32,
    pub kick_frame: Option<i32>,
    pub kick_counter: f32,
    pub kick_hit: bool,
    pub kick_jumping: bool,
    pub kick_facing: f32,
    pub kick_target_x: Option<f32>,
    pub kick_followup: bool,
    pub kick_played_miss: bool,
    pub was_grounded: bool,
    pub prev_vel_x: f32,
    pub prev_facing: f32,
    pub holding_down_ground: bool,
    pub was_down: bool,
}

impl Default for CherryState {
    fn default() -> Self {
        Self {
            aim: FIRE_DOWN_DIR,
            fire_counter: 0.0,
            fire_delay: 0.0,
            gun_frame: 0,
            gun_counter: 0.0,
            hover_sin: HOVER_SIN_START,
            boost_time: 0.0,
            flip_frame: None,
            flip_counter: 0.0,
            kick_frame: None,
            kick_counter: 0.0,
            kick_hit: false,
            kick_jumping: false,
            kick_facing: 1.0,
            kick_target_x: None,
            kick_followup: false,
            kick_played_miss: false,
            was_grounded: false,
            prev_vel_x: 0.0,
            prev_facing: 1.0,
            holding_down_ground: false,
            was_down: false,
        }
    }
}

/// Unity `Vector3.RotateTowards(current, target, maxRadiansDelta, maxMagnitudeDelta)`
/// in the 2D XY plane (`CherryBroling.cs:240, 248, 258, 266, 275`).
fn rotate_towards(cur: Vec2, target: Vec2, max_rad: f32, max_mag: f32) -> Vec2 {
    let cur_len = cur.length();
    let tgt_len = target.length();
    if cur_len < 1e-4 {
        return target.normalize_or_zero() * tgt_len.min(max_mag);
    }
    if tgt_len < 1e-4 {
        return cur.normalize_or_zero() * (cur_len - max_mag).max(0.0);
    }
    let a_cur = cur.y.atan2(cur.x);
    let a_tgt = target.y.atan2(target.x);
    let mut diff = a_tgt - a_cur;
    while diff > PI {
        diff -= 2.0 * PI;
    }
    while diff < -PI {
        diff += 2.0 * PI;
    }
    let a_new = a_cur + diff.clamp(-max_rad, max_rad);
    let len_new = cur_len + (tgt_len - cur_len).clamp(-max_mag, max_mag);
    Vec2::new(a_new.cos(), a_new.sin()) * len_new
}

/// Applies `CherryBroling.Knock` (`CherryBroling.cs:348-354`): clamps knock
/// impulse and activates the 1 s `1.2x` fire-rate boost (`hoverTime = 1f`).
#[allow(dead_code)]
pub(crate) fn apply_knock(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    dv: Vec2,
    dashing: bool,
) {
    let blast_div = if dashing { 3.0 } else { 2.0 };
    player.vel.x = (player.vel.x + dv.x / 2.0 + dv.x / blast_div).clamp(-200.0, 200.0);
    player.vel.y = (player.vel.y + dv.y).clamp(-20_000.0, 400.0);
    if dv.y > 0.0 {
        player.grounded = false;
        player.ducking = false;
    }
    b.cherry.boost_time = KNOCK_BOOST_TIME;
}

fn find_nearest_target_x(ctx: &BroCtx) -> Option<f32> {
    let dir = ctx.player.facing;
    let strikes = ctx.fb.strikes.as_deref()?;
    strikes
        .enemies
        .iter()
        .filter_map(|&(_, feet)| {
            let dx = (feet.x - ctx.pos.x) * dir;
            let dy = (feet.y - ctx.pos.y).abs();
            if (0.0..=KICK_TARGET_RANGE).contains(&dx) && dy <= KICK_TARGET_VERT {
                Some((dx, feet.x))
            } else {
                None
            }
        })
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(_, x)| x)
}

fn cancel_kick(st: &mut CherryState) {
    st.kick_frame = None;
    st.kick_counter = 0.0;
    st.kick_hit = false;
    st.kick_jumping = false;
    st.kick_target_x = None;
    st.kick_followup = false;
    st.kick_played_miss = false;
}

fn start_somersault(player: &mut Player, st: &mut CherryState) {
    st.flip_frame = Some(0);
    st.flip_counter = 0.0;
    player.on_ladder = false;
    player.grounded = false;
    player.ducking = false;
    player.action = Action::Air;
}

/// Steps Cherry's passive timers (`hoverTime`, `hoverSinCounter`, landing
/// reset, somersault frames, and `RunGun` recoil) (`CherryBroling.cs:74-84,
/// 197-211, 356-369`, `TestVanDammeAnim.cs:9535-9546`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.cherry;

    st.prev_vel_x = ctx.player.vel.x;
    st.prev_facing = ctx.player.facing;
    let down = ctx.input.move_y < 0.0;
    st.holding_down_ground = ctx.player.grounded && down;
    // `CherryBroling.PressDown`.
    if down && !st.was_down && ctx.player.grounded && ctx.player.vel.x.abs() > 30.0 {
        b.acrobatics.start_roll();
    }
    st.was_down = down;

    // `CherryBroling.Land` (`CherryBroling.cs:74-84`): landing clears
    // somersault and resets `hoverSinCounter = hoverSinStart`.
    if !st.was_grounded && ctx.player.grounded {
        st.flip_frame = None;
        st.flip_counter = 0.0;
        st.hover_sin = HOVER_SIN_START;
    }

    // `CherryBroling.Update` (`CherryBroling.cs:197-211`):
    st.boost_time = (st.boost_time - ctx.t).max(0.0);
    if !ctx.player.grounded && ctx.player.vel.y < HOVER_SIN_VY_CAP {
        st.hover_sin = (st.hover_sin - ctx.t * HOVER_SIN_SPEED).clamp(0.0, 10.0);
    }

    if ctx.player.grounded || ctx.player.wall_dir != 0 || ctx.player.on_ladder {
        st.flip_frame = None;
        st.flip_counter = 0.0;
    } else if st.flip_frame.is_some() {
        // `CherryBroling.AnimateJumping` (`CherryBroling.cs:356-369`):
        // somersault plays cols `0..=10` of row `7` at `0.04 s` per frame.
        st.flip_counter += ctx.t;
        while st.flip_counter >= FLIP_FRAME_RATE {
            st.flip_counter -= FLIP_FRAME_RATE;
            if let Some(fl) = st.flip_frame.as_mut() {
                *fl += 1;
                if *fl > FLIP_MAX_FRAME {
                    st.flip_frame = None;
                    st.flip_counter = 0.0;
                    break;
                }
            }
        }
    }

    // `TestVanDammeAnim.RunGun` (`TestVanDammeAnim.cs:9535-9546`).
    if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
        st.gun_counter += ctx.t;
        while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
            st.gun_counter -= GUN_ANIM_STEP;
            st.gun_frame -= 1;
        }
    }
    ctx.player.gun_frame = st.gun_frame;
    ctx.player.gun_counter = st.gun_counter;
}

/// Applies Cherry's jump aim-seeding, grounded Down input suppression, and
/// knife-kick movement (`CherryBroling.cs:60-72, 143-151, 474-530`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let nearest = find_nearest_target_x(ctx);
    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;

    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return Motion::default();
    };
    let st = &mut b.cherry;

    // `CherryBroling.Jump` (`CherryBroling.cs:60-72`): leaving the ground resets
    // `hoverSinCounter` and seeds `currentFireDirection` opposite the held side.
    if st.was_grounded && !ctx.player.grounded {
        st.hover_sin = HOVER_SIN_START;
        if left {
            st.aim = FIRE_RIGHT_DIR;
        } else if right {
            st.aim = FIRE_LEFT_DIR;
        }
    }
    st.was_grounded = ctx.player.grounded;

    // `CherryBroling.RunCustomMeleeMovement` (`CherryBroling.cs:474-530`).
    if let Some(fl) = st.kick_frame {
        if st.kick_jumping {
            return Motion::default();
        }
        ctx.player.facing = st.kick_facing;
        let dir = st.kick_facing;
        if st.kick_target_x.is_none() && fl <= 7 {
            st.kick_target_x = nearest;
        }
        if fl <= 4 {
            ctx.player.vel = Vec2::ZERO;
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }
        if fl <= 7 {
            if let Some(tx) = st.kick_target_x {
                ctx.player.vel.x = run_speed * 0.5 * dir + (tx - ctx.pos.x) * 6.0;
                ctx.player.vel.y = 0.0;
            } else {
                ctx.player.vel.x = run_speed * 1.5 * dir;
                ctx.player.vel.y = KICK_HOP_VY;
                ctx.player.grounded = false;
            }
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }
        if fl <= 13 {
            ctx.player.vel.x = run_speed * 0.8 * dir;
        }
        return Motion::default();
    }

    // `CherryBroling.CheckInput` (`CherryBroling.cs:143-151`):
    // `if (((ducking && fire) || down) && IsOnGround()) { left = right = false; }`.
    if ctx.player.grounded
        && (ctx.input.move_y < 0.0 || (ctx.player.ducking && ctx.input.fire_held))
    {
        ctx.player.facing = st.prev_facing;
        if ctx.input.move_x != 0.0 {
            ctx.player.vel.x = if b.acrobatics.roll_frames > 0 {
                b.acrobatics
                    .slide(ctx.grid, ctx.pos, st.prev_facing, st.prev_vel_x, ctx.t)
            } else {
                apply_ground_friction(st.prev_vel_x, ctx.t)
            };
        }
        st.holding_down_ground = true;
    }

    Motion::default()
}

/// Runs Cherry's prosthetic leg machine-gun (`CherryBroling.cs:153-165, 222-323`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let rate_mult = if b.cherry.boost_time > 0.0 {
        KNOCK_BOOST_RATE_MULT
    } else {
        1.0
    };
    b.cherry.fire_delay = (b.cherry.fire_delay - ctx.t * rate_mult).max(0.0);

    let busy = b.cherry.kick_frame.is_some() || b.cherry.flip_frame.is_some();
    let can_fire = !ctx.player.using_special && !busy;
    let fire = can_fire && (ctx.input.fire_held || ctx.input.fire_just_pressed);
    let fire_rate = ctx.def.fire_rate.max(0.033);

    if fire && b.cherry.fire_delay <= 0.0 {
        // `TestVanDammeAnim.StartFiring` (`TestVanDammeAnim.cs:6123-6136`):
        // `fireRate (0.0925) < 0.3` primes `fireCounter = fireRate` on fresh press.
        if !ctx.player.was_fire || ctx.input.fire_just_pressed {
            b.cherry.fire_counter = fire_rate;
        }
        b.cherry.fire_counter += ctx.t * rate_mult;
        if b.cherry.fire_counter >= fire_rate {
            b.cherry.fire_counter -= fire_rate;
            if ctx.player.wall_dir != 0 {
                // `TestVanDammeAnim.cs:4730`: firing disengages wall-drag so Cherry
                // can blast into the adjacent wall with `fire*WallDirection`.
                ctx.player.wall_dir = 0;
            }
            use_fire(ctx);
        }
    }

    true
}

fn use_fire(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let down = ctx.input.move_y < 0.0;
    let grounded = ctx.player.grounded;
    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;
    let can_touch_left = ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, -1);
    let can_touch_right = ctx.grid.wall_touching(ctx.pos, TERRAIN_HALF, 1);

    let (muzzle, base_vel, air_aim) = if (down || ctx.player.ducking) && grounded {
        // `CherryBroling.UseFire` (`CherryBroling.cs:233-235`):
        // grounded Down/ducking fires horizontally `(400*dir, ±20)` from `(X + 10*dir, Y + 6)`.
        let spread_y = spread_next(ctx.rng);
        (
            ctx.pos + Vec2::new(dir * GROUND_FIRE_OFFSET_X, GROUND_FIRE_OFFSET_Y),
            Vec2::new(dir * GROUND_FIRE_SPEED, spread_y),
            None,
        )
    } else {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let st = &mut b.cherry;
        let side_norm = if left {
            if can_touch_left {
                st.aim = rotate_towards(
                    st.aim,
                    FIRE_LEFT_WALL_DIR,
                    ROTATE_WALL_RAD,
                    ROTATE_MAG_DELTA,
                );
            } else if grounded {
                st.aim = FIRE_RIGHT_DIR;
            } else {
                st.aim = rotate_towards(st.aim, FIRE_RIGHT_DIR, ROTATE_SIDE_RAD, ROTATE_MAG_DELTA);
            }
            AIR_FIRE_SIDE_NORM_X
        } else if right {
            if can_touch_right {
                st.aim = rotate_towards(
                    st.aim,
                    FIRE_RIGHT_WALL_DIR,
                    ROTATE_WALL_RAD,
                    ROTATE_MAG_DELTA,
                );
            } else if grounded {
                st.aim = FIRE_LEFT_DIR;
            } else {
                st.aim = rotate_towards(st.aim, FIRE_LEFT_DIR, ROTATE_SIDE_RAD, ROTATE_MAG_DELTA);
            }
            AIR_FIRE_SIDE_NORM_X
        } else {
            st.aim = rotate_towards(st.aim, FIRE_DOWN_DIR, ROTATE_DOWN_RAD, ROTATE_MAG_DELTA);
            AIR_FIRE_DOWN_NORM_X
        };
        let aim = st.aim;
        let nx = aim.normalize_or_zero().x;
        let muzzle = Vec2::new(
            ctx.pos.x - dir * AIR_FIRE_OFFSET_X + nx * side_norm,
            ctx.pos.y + AIR_FIRE_OFFSET_Y,
        );
        (muzzle, aim, Some((aim, st.hover_sin)))
    };

    // `CherryBroling.FireWeapon` (`CherryBroling.cs:313-322`) runs BEFORE hover
    // lift and side recoil are added (`CherryBroling.cs:249-303`), so the bullet
    // inherits pre-recoil `(0.166 * xI, 0.33 * yI)`.
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.cherry.gun_frame = GUN_RECOIL_FRAME;
        b.cherry.gun_counter = 0.0;
    }
    ctx.player.gun_frame = GUN_RECOIL_FRAME;
    ctx.player.gun_counter = 0.0;

    if base_vel.y < 0.0 && base_vel.y.abs() > base_vel.x.abs() * 0.66 {
        ctx.player.grounded = false;
        ctx.player.ducking = false;
        ctx.player.on_ladder = false;
        ctx.player.action = Action::Air;
    }

    let shot_vel = Vec2::new(
        base_vel.x + ctx.player.vel.x * INHERIT_VX,
        base_vel.y + ctx.player.vel.y * INHERIT_VY,
    );
    let pdef = ctx.def.projectile;
    spawn_primary_shot(
        ctx.commands,
        muzzle,
        shot_vel,
        pdef,
        1,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        shot_vel.x < 0.0,
    );

    if let Some((aim, hover_sin)) = air_aim {
        // 3-band hover lift (`CherryBroling.cs:281-293`).
        if ctx.player.vel.y < HOVER_LOW_VY {
            ctx.player.vel.y -= aim.y * (DEFAULT_HOVER_FORCE + HOVER_SIN_FORCE * hover_sin.sin());
        } else if ctx.player.vel.y < HOVER_MID_VY {
            ctx.player.vel.y -= aim.y * HOVER_MID_FORCE;
        } else {
            ctx.player.vel.y -= aim.y * HOVER_HIGH_FORCE;
        }

        // Side recoil push (`CherryBroling.cs:294-303`).
        if (aim.x < 0.0 && right) || (aim.x > 0.0 && left) || (!right && !left) {
            let dashing = ctx.player.vel.x.abs() > ctx.def.speed * 1.1;
            let push = if dashing {
                SIDE_PUSH_DASH
            } else {
                SIDE_PUSH_NORMAL
            };
            ctx.player.vel.x -= aim.x * push;
        }
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::BroPrimary);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing: dir,
        },
    );
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::ShellCasing {
            pos: muzzle - Vec2::new(dir * 4.0, 0.0),
            facing: dir,
        },
    );
}

fn spawn_cherry_rocket(ctx: &mut BroCtx, origin: Vec2, vel: Vec2) {
    let sdef = ctx.def.special;
    let rdef = bro_defs::ProjectileDef {
        class: "Rocket",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage.max(10),
        life: ROCKET_LIFE,
        size: 8.0,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: sdef.range.max(48.0),
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 0,
    };
    let facing_right = vel.x >= 0.0;
    let pitch = if facing_right {
        vel.y.atan2(vel.x.max(0.01))
    } else {
        (-vel.y).atan2((-vel.x).max(0.01))
    };
    ctx.commands.spawn((
        Bullet {
            vel,
            life: rdef.life,
            anim_time: 0.0,
            def: rdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        BrommandoRocket::default(),
        Sprite {
            image: ctx.sprites.special.clone().unwrap_or_default(),
            rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
            custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
            flip_x: facing_right,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET)
            .with_rotation(Quat::from_rotation_z(pitch)),
    ));
}

/// Runs Cherry's instant `Rocket` special + somersault (`CherryBroling.cs:167-195, 371-419`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    if ctx.player.special_ammo == 0 {
        return true;
    }

    // `CherryBroling.PressSpecial` (`CherryBroling.cs:175-180`):
    // clears invulnerability and cancels melee before firing `UseSpecial`.
    if let Some(life) = ctx.life.as_deref_mut()
        && life.invuln > 0.0
    {
        life.invuln = 0.0;
    }
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        cancel_kick(&mut b.cherry);
    }

    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    let dir = ctx.player.facing;
    let down = ctx.input.move_y < 0.0;

    if (ctx.player.ducking || down) && ctx.player.grounded {
        // `CherryBroling.UseSpecial` grounded ducking (`CherryBroling.cs:379-386`):
        // fires horizontal Rocket at `(X + 10*dir, Y + 6)` with `400*dir`,
        // pushes hero `-60*dir`, no somersault.
        let origin = ctx.pos + Vec2::new(dir * GROUND_FIRE_OFFSET_X, GROUND_FIRE_OFFSET_Y);
        spawn_cherry_rocket(ctx, origin, Vec2::new(dir * ROCKET_DUCK_SPEED, 0.0));
        ctx.player.vel.x -= dir * ROCKET_DUCK_PUSH;
        emit_sfx(&mut ctx.fb.sfx, Sfx::Rocket);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: dir,
            },
        );
        return true;
    }

    // `CherryBroling.UseSpecial` airborne/standing (`CherryBroling.cs:387-408`):
    // starts somersault, resets aim from held direction, recoils hero, fires Rocket at `1.2 * aim`.
    let left = ctx.input.move_x < -0.1;
    let right = ctx.input.move_x > 0.1;
    let aim = if left {
        FIRE_RIGHT_DIR
    } else if right {
        FIRE_LEFT_DIR
    } else {
        FIRE_DOWN_DIR
    };
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.cherry.aim = aim;
        start_somersault(ctx.player, &mut b.cherry);
    }

    ctx.player.vel.y -= aim.y * ROCKET_AIR_VY_RECOIL;
    ctx.player.vel.x -= aim.x * ROCKET_AIR_VX_RECOIL;
    let origin = ctx.pos + Vec2::new(0.0, 4.0);
    spawn_cherry_rocket(ctx, origin, aim * ROCKET_SPEED_MULT);
    emit_sfx(&mut ctx.fb.sfx, Sfx::Rocket);
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin,
            facing: dir,
        },
    );
    true
}

/// Starts or queues Cherry's knife-kick melee (`CherryBroling.cs:451-472`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let target_x = find_nearest_target_x(ctx);
    let jumping = !ctx.player.grounded || ctx.player.on_ladder;
    let dir = ctx.player.facing;

    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let st = &mut b.cherry;

    if let Some(fl) = st.kick_frame {
        if fl > 10 {
            st.kick_frame = Some(3);
            st.kick_counter = KICK_START_COUNTER;
            st.kick_hit = false;
            st.kick_followup = false;
            st.kick_played_miss = false;
            st.kick_jumping = jumping;
            st.kick_facing = dir;
            st.kick_target_x = target_x;
        } else {
            st.kick_followup = true;
        }
        return true;
    }

    st.flip_frame = None;
    st.flip_counter = 0.0;
    st.kick_frame = Some(0);
    st.kick_counter = KICK_START_COUNTER;
    st.kick_hit = false;
    st.kick_jumping = jumping;
    st.kick_facing = dir;
    st.kick_target_x = target_x;
    st.kick_followup = false;
    st.kick_played_miss = false;
    if !jumping {
        ctx.player.vel.x = dir * ctx.def.speed;
    }
    true
}

/// Steps Cherry's knife-kick melee, resolves FL9..=13 strikes, and bounces off
/// connected hits (`CherryBroling.cs:421-449, 532-560`, `BroBase.cs:666-693, 822-844`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    // Consume any enemy hit reported by the previous frame's knife-kick StrikeBox.
    let mut hit_pos: Option<Vec2> = None;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        sh.hits.retain(|h| {
            if h.tag == KICK_TAG {
                if hit_pos.is_none() {
                    hit_pos = Some(h.pos);
                }
                false
            } else {
                true
            }
        });
    }
    if let Some(hpos) = hit_pos {
        // `CherryBroling.PerformKnifeKickMeleeAttack` (`CherryBroling.cs:426-437`):
        // cancel melee, bounce with `yI = 400`, `invulnerableTime = 0.2`, somersault!
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            cancel_kick(&mut b.cherry);
            start_somersault(ctx.player, &mut b.cherry);
        }
        ctx.player.vel.y = KICK_BOUNCE_VY;
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(KICK_HIT_INVULN);
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: hpos + Vec2::new(0.0, 10.0),
            },
        );
        return;
    }

    if ctx.player.wall_dir != 0 {
        if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && b.cherry.kick_frame.is_some()
        {
            cancel_kick(&mut b.cherry);
        }
        return;
    }

    let next_target = find_nearest_target_x(ctx);
    let grounded = ctx.player.grounded;

    let should_strike = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let st = &mut b.cherry;
        let Some(mut fl) = st.kick_frame else {
            return;
        };

        let mut strike = false;
        st.kick_counter += ctx.t;
        loop {
            let rate = if (9..=13).contains(&fl) && !st.kick_hit {
                KICK_STRIKE_RATE
            } else {
                KICK_FRAME_RATE
            };
            if st.kick_counter < rate {
                break;
            }
            st.kick_counter -= rate;
            fl += 1;

            // `BroBase.AnimateMeleeCommon` (`BroBase.cs:826-836`).
            if fl == 1 {
                st.kick_counter -= KICK_FL1_HOLD;
            }
            if fl == 6 && st.kick_followup {
                st.kick_counter -= KICK_FOLLOWUP_HOLD;
                fl = 1;
                st.kick_followup = false;
                st.kick_hit = false;
                st.kick_played_miss = false;
                st.kick_target_x = next_target;
                break;
            }

            if (9..=13).contains(&fl) && !st.kick_hit {
                strike = true;
            }

            if fl > 13 {
                fl = 13;
                if grounded {
                    cancel_kick(st);
                    return;
                }
                break;
            }
        }
        st.kick_frame = Some(fl);
        strike
    };

    if should_strike {
        let dir = ctx.player.facing;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.cherry.kick_target_x = None;
        }
        let y_shift = if ctx.player.vel.y < KICK_FALL_VY_THRESHOLD {
            KICK_FALL_Y_SHIFT
        } else {
            0.0
        };
        let center = ctx.pos + Vec2::new(dir * KICK_OFFSET_X, KICK_OFFSET_Y + y_shift);
        spawn_strike(
            ctx.commands,
            KICK_TAG,
            center,
            KICK_HALF,
            KICK_DAMAGE,
            1,
            Vec2::new(dir * KICK_FORCE_X, KICK_FORCE_Y),
        );

        let hit_wall = strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(-dir * 4.0, 4.0),
            ctx.pos + Vec2::new(dir * 12.0, 4.0),
            KICK_TERRAIN_DAMAGE,
        );
        if hit_wall {
            if let Some(b) = ctx.fb.buffs.as_deref_mut() {
                b.cherry.kick_hit = true;
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::WhitePop {
                    pos: ctx.pos + Vec2::new(dir * 6.0, 12.0),
                },
            );
        } else if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && !b.cherry.kick_played_miss
        {
            b.cherry.kick_played_miss = true;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        }
    }
}

/// Body sprite override for Cherry Broling (`CherryBroling.cs:213-220, 356-369, 539-540`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs, player: &Player) -> Option<BodyLook> {
    let st = &b.cherry;
    if let Some(fl) = st.kick_frame {
        let col = 18 + fl.clamp(0, 11) as usize;
        return Some(BodyLook {
            sheet: None,
            cell: (col, 8),
        });
    }
    if let Some(fl) = st.flip_frame {
        let col = fl.clamp(0, FLIP_MAX_FRAME) as usize;
        return Some(BodyLook {
            sheet: None,
            cell: (col, 7),
        });
    }
    if player.action == Action::DuckIdle && b.acrobatics.roll_frames == 0 {
        // `CherryBroling.AnimateActualIdleDuckingFrames` (`CherryBroling.cs:213-220`):
        // col 8, unity row 4 -> repo `(8, 3)`.
        return Some(BodyLook {
            sheet: None,
            cell: (8, 3),
        });
    }
    None
}

/// Gun sprite override for Cherry Broling (`CherryBroling.cs:308-346, 358, 467`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let st = &b.cherry;
    let duck_grounded = (player.ducking || st.holding_down_ground) && player.grounded;
    let active = !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && st.kick_frame.is_none()
        && st.flip_frame.is_none()
        && (!player.grounded
            || duck_grounded
            || st.gun_frame > 0
            || player.vel.y > 0.0
            || player.action == Action::Air);

    let f = st.gun_frame.clamp(0, 3) as usize;
    let cell = if duck_grounded {
        (f + 12, 0)
    } else if st.aim.x.abs() < 50.0 {
        (f, 0)
    } else if st.aim.x * player.facing < 0.0 {
        (f + 6, 1)
    } else {
        (f, 1)
    };

    // `CherryBroling.SetGunPosition(x, y)` shifts `y` by `-2`, and
    // `AnimateActualIdleDuckingFrames` passes `(0, 2)` -> net `(0, 0)` while
    // `gun_offset(DuckIdle)` contributes `(2, -1)`.
    let offset = if matches!(player.action, Action::DuckIdle | Action::DuckRun) {
        Vec2::new(-2.0, 1.0)
    } else {
        Vec2::new(0.0, -2.0)
    };

    GunLook {
        sheet: None,
        cell,
        size: Vec2::splat(BODY_SIZE),
        offset,
        hidden: !active,
    }
}

/// Clears Cherry's transient runtime state on death.
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.cherry = CherryState::default();
    }
}
