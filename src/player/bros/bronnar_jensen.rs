//! **Bronnar Jensen (`id = 43`)** — exact 1-to-1 parity module for Bronnar
//! Jensen's arcing side-wall/unit-sticking `GrenadeStickyPrimary` launcher,
//! player-driven `RemoteControlExplosiveCar` special with `0.56 s` arming delay,
//! `0.25 s` post-control input lock, owner-death detonation, and standard
//! `BroBase` combat knife melee.
//!
//! Sources:
//! - `BronnarJensen.cs:24-33` (`PressSpecial`: requires `!doingMelee`,
//!   `SpecialAmmo > 0`, `health > 0`; sets `usingSpecial = true`, `frame = 0`,
//!   `gunFrame = 4`, runs FL0 immediately)
//! - `BronnarJensen.cs:35-56` (`UseSpecial`: spawns `remoteControlVehiclePrefab`
//!   at hero with `Knock(Bounce, 100*dir, 100)` and `SpecialAmmo--`; refuses a
//!   second car while `remoteVehicle != null`)
//! - `BronnarJensen.cs:58-74` (`AnimateSpecial`: `frameRate = 0.0334`, gun
//!   cells `(5 - FL, 0)`, FL0 `UseSpecial`, ends at `FL >= 5`)
//! - `BronnarJensen.cs:76-109` (`UseFire` / `FireWeapon`: muzzle
//!   `(X + 6*dir, Y + 10)`, velocity `(240*dir + 0.45*vx, 75 + 0.3*max(vy, 0))`,
//!   `fireDelay = 0.6`, `gunFrame = 3`, muzzle flash at `(x + 1, y + 1)`,
//!   `PlayAttackSound(0.4f)`)
//! - `BronnarJensen.cs:111-155` (`CheckInput`: forwards Left/Right/Jump to
//!   `remoteVehicle` while freezing hero; Fire or Special after `0.56 s`
//!   detonates the car; holds `controllingRCVDelay = 0.25` after control ends)
//! - `BronnarJensen.cs:157-164` (`Death`: explodes live `remoteVehicle`)
//! - `GrenadeStickyPrimary.cs:14-224` (`Fire` spin `rI = -2.2 * xI`,
//!   `ApplyGravity` `500`, `CheckSpawnPoint` side-wall raycasts `16/12 px`,
//!   `HitWalls` side-wall stick & floor/ceiling bounce `bounceYM = 0.5`,
//!   `frictionM = 0.5`, floor spin `-3 * xI`, settle `< -40`, ceiling bounce
//!   `-(bounceYM + 0.1)`, `SetRotation` when unstuck, `Animate` cols `1..=3`
//!   at `life / 4 + 0.03` when stuck)
//! - `SachelPack.cs:56-106` (`MakeEffects`: ground + unit explosion, burn
//!   ground alight, `Shake(0.7)`, death SFX)
//! - `RemoteControlExplosiveCar.cs:20-113` (`maxLife = 10`, `PanicUnits` radius
//!   `48` every `0.05 s`, `Explode`/`Death`/`MakeEffects`: 5 plumes @ `360`,
//!   `DamageGround(damage=50, range=50)`, `ExplodeUnits(range=50, range*0.8=40`
//!   at `Y - 32`, force `(200, 200))`, `BurnUnitsAround(5, range=50)`,
//!   `HitProjectiles(range=50)`, `ShakeTrees`, `Shake(1.0)`)
//! - Prefabs: `BronnarJensen.prefab` (`speed = 110`, `_jumpForce = 260`,
//!   `originalSpecialAmmo = 3`, `meleeType = 0` combat knife,
//!   `shootGrenadeSpeedX = 240`, `shootGrenadeSpeedY = 75`);
//!   `GrenadeStickyPrimary.prefab` (`life = 1.5`, `damage = 15`, `range = 40`,
//!   `bounceXM = 0.75`, `bounceYM = 0.5`, `frictionM = 0.5`,
//!   `heightOffGround = 2`, `sticky = 1`, `stickyToUnits = 1`);
//!   `RemoteControlExplosiveCar.prefab` (`speed = 130`, `_jumpForce = 260`,
//!   `maxFallSpeed = -400`, `damage = 50`, `range = 50`, `width = 8`,
//!   `height = 6`, `SpriteSM` `32×32`, `offset.y = 15`).
//!
//! Out-of-scope original code not ported:
//! - `Map.DisturbWildLife` (`BronnarJensen.cs:83`, no wildlife entities)
//! - `HeroController.FlashSpecialAmmo` (`BronnarJensen.cs:53`, no HUD flash)
//! - `hasBeenCoverInAcid` guard (`BronnarJensen.cs:37`, no alien acid status)
//! - `HeroController.TryFollow` camera switch to car & looping engine AudioSource
//!   pitch modulation (`RemoteControlExplosiveCar.cs:28-39, 65-66`)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::Blaze;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::super::movement::raycast_solid_terrain;
use super::super::specials::{Explosion, RemoteControlCar, UnitBlast};
use super::super::weapons::units_of;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, GUN_ANIM_STEP, Player, PlayerFeedback,
    SPRITE_OFFSET_Y, Z_BULLET,
};
use super::macbrover::SachelPackSticky;
use super::{BroCtx, GunLook};

const MUZZLE_OFFSET_X: f32 = 6.0;
const MUZZLE_OFFSET_Y: f32 = 10.0;
const SHOOT_GRENADE_SPEED_X: f32 = 240.0;
const SHOOT_GRENADE_SPEED_Y: f32 = 75.0;
const INHERIT_VX: f32 = 0.45;
const INHERIT_VY: f32 = 0.3;
const PRIMARY_FIRE_DELAY: f32 = 0.6;
const GUN_RECOIL_FRAME: i32 = 3;

const STICKY_HEIGHT_OFF_GROUND: f32 = 2.0;
const STICKY_FLOOR_SETTLE_VY: f32 = -40.0;
const STICKY_SPIN_MULT: f32 = -2.2;
const STICKY_BOUNCE_SPIN_MULT: f32 = -3.0;

const SPECIAL_FRAME_RATE: f32 = 0.0334;
const CAR_LAUNCH_VX: f32 = 100.0;
const CAR_LAUNCH_VY: f32 = 100.0;
const CAR_ARM_DELAY: f32 = 0.56;
const CAR_POST_LOCK_TIME: f32 = 0.25;
pub(crate) const CAR_SPEED: f32 = 130.0;
pub(crate) const CAR_JUMP_FORCE: f32 = 260.0;
pub(crate) const CAR_JUMP_TIME: f32 = 0.123;
pub(crate) const CAR_MAX_FALL_SPEED: f32 = -400.0;
pub(crate) const CAR_MAX_LIFE: f32 = 10.0;
pub(crate) const CAR_PANIC_RADIUS: f32 = 48.0;
pub(crate) const CAR_PANIC_INTERVAL: f32 = 0.05;
pub(crate) const CAR_PANIC_TIME: f32 = 0.1;
pub(crate) const CAR_PLUME_COUNT: u8 = 5;
pub(crate) const CAR_PLUME_SPEED: f32 = 360.0;
pub(crate) const CAR_SHAKE: f32 = 1.0;

/// Directional driving inputs forwarded from Bronnar Jensen to his live RC car
/// (`BronnarJensen.CheckInput`, `BronnarJensen.cs:114-126`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DriveInput {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
}

/// Per-bro runtime state for Bronnar Jensen (`id = 43`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BronnarJensenState {
    pub car: Option<Entity>,
    pub drive: DriveInput,
    pub car_age: f32,
    pub explode: bool,
    pub lock_time: f32,
    pub special_frame: Option<i32>,
    pub special_counter: f32,
    pub fire_delay: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
}

/// Per-projectile rotation and stuck-blink state for Bronnar Jensen's
/// `GrenadeStickyPrimary` (`GrenadeStickyPrimary.cs:6-10, 23-27, 200-216`),
/// paired with [`SachelPackSticky`] for Mook sticking in `resolve_doodad_hits`.
#[derive(Component, Debug, Clone, Copy)]
pub struct StickyPrimaryGrenade {
    pub rot_vel_deg: f32,
    pub angle_deg: f32,
    pub anim_delay: f32,
    pub anim_frame: usize,
}

/// Locks Bronnar Jensen's own inputs while driving his RC car or during the
/// `0.25 s` post-control cooldown (`BronnarJensen.cs:111-155`).
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bronnar_jensen.car.is_some() || b.bronnar_jensen.lock_time > 0.0
}

/// Ticks fire delay, special remote animation, gun recoil, RC car input
/// forwarding, post-0.56 s detonation trigger, and `0.25 s` post-control lock
/// (`BronnarJensen.cs:58-74, 111-155`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    let st = &mut b.bronnar_jensen;
    st.fire_delay = (st.fire_delay - ctx.t).max(0.0);

    if let Some(mut fl) = st.special_frame {
        st.special_counter += ctx.t;
        while st.special_counter >= SPECIAL_FRAME_RATE {
            st.special_counter -= SPECIAL_FRAME_RATE;
            fl += 1;
        }
        if fl >= 5 {
            st.special_frame = None;
            st.special_counter = 0.0;
            st.gun_frame = 0;
            st.gun_counter = 0.0;
        } else {
            st.special_frame = Some(fl);
        }
    } else if ctx.player.wall_dir == 0 && st.gun_frame > 0 {
        st.gun_counter += ctx.t;
        while st.gun_counter > GUN_ANIM_STEP && st.gun_frame > 0 {
            st.gun_counter -= GUN_ANIM_STEP;
            st.gun_frame -= 1;
        }
    }
    ctx.player.gun_frame = st.gun_frame;
    ctx.player.gun_counter = st.gun_counter;

    if st.car.is_some() {
        st.car_age += ctx.t;
        st.drive = DriveInput {
            left: ctx.input.move_x < -0.1,
            right: ctx.input.move_x > 0.1,
            jump: ctx.input.jump_held
                || ctx.input.jump_just_pressed
                || ctx.input.jump_button_just_pressed
                || ctx.input.move_y > 0.1,
        };
        if st.car_age > CAR_ARM_DELAY
            && (ctx.input.special_just_pressed || ctx.input.fire_just_pressed)
        {
            st.explode = true;
        }
        st.lock_time = CAR_POST_LOCK_TIME;
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
    } else {
        st.drive = DriveInput::default();
        st.car_age = 0.0;
        st.explode = false;
        if st.lock_time > 0.0 {
            st.lock_time = (st.lock_time - ctx.t).max(0.0);
        }
    }
}

/// Checks `GrenadeStickyPrimary.CheckSpawnPoint` side-wall raycasts
/// (`GrenadeStickyPrimary.cs:162-198`): `16 px` left from `(X + 6, Y)` when
/// moving left, `12 px` right from `(X - 6, Y)` when moving right.
fn check_spawn_side_wall_stick(grid: &TerrainGrid, pos: &mut Vec2, vel: &mut Vec2) -> (bool, bool) {
    if vel.x < 0.0 {
        let start = Vec2::new(pos.x + 6.0, pos.y);
        if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::NEG_X, 16.0) {
            pos.x = col as f32 * TILE + TILE * 0.5 + STICKY_HEIGHT_OFF_GROUND;
            *vel = Vec2::ZERO;
            return (true, false);
        }
    } else if vel.x > 0.0 {
        let start = Vec2::new(pos.x - 6.0, pos.y);
        if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::X, 12.0) {
            pos.x = col as f32 * TILE - TILE * 0.5 - STICKY_HEIGHT_OFF_GROUND;
            *vel = Vec2::ZERO;
            return (false, true);
        }
    }
    (false, false)
}

/// Fires Bronnar Jensen's `GrenadeStickyPrimary` (`BronnarJensen.cs:76-109`,
/// `BronnarJensen.prefab`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let blocked = ctx.fb.buffs.as_deref().is_some_and(|b| {
        input_locked(b)
            || b.rambro_knife_active
            || b.bronnar_jensen.special_frame.is_some()
            || b.bronnar_jensen.fire_delay > 0.0
    });
    let can_fire = !blocked && !ctx.player.using_special;
    let wants_fire = ctx.input.fire_held || ctx.input.fire_just_pressed;
    if !can_fire || !wants_fire {
        return true;
    }

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let mut origin = ctx.pos + Vec2::new(MUZZLE_OFFSET_X * dir, MUZZLE_OFFSET_Y);
    let vx = SHOOT_GRENADE_SPEED_X * dir + ctx.player.vel.x * INHERIT_VX;
    let vy = SHOOT_GRENADE_SPEED_Y + ctx.player.vel.y.max(0.0) * INHERIT_VY;
    let mut vel = Vec2::new(vx, vy);
    let rot_vel_deg = vx * STICKY_SPIN_MULT;
    let (stuck_left, stuck_right) = check_spawn_side_wall_stick(ctx.grid, &mut origin, &mut vel);
    let stuck_any = stuck_left || stuck_right;

    let pdef = ctx.def.projectile;
    ctx.commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        SachelPackSticky {
            stuck_unit: None,
            stuck_local_offset: Vec2::ZERO,
            stick_to_dead: false,
            sticky_to_units: !stuck_any,
            stuck_left,
            stuck_right,
            stuck_up: false,
            height_off_ground: STICKY_HEIGHT_OFF_GROUND,
            spark_timer: 0.12,
        },
        StickyPrimaryGrenade {
            rot_vel_deg,
            angle_deg: 0.0,
            anim_delay: 0.0,
            anim_frame: 0,
        },
        Sprite {
            image: ctx
                .sprites
                .projectile
                .clone()
                .unwrap_or_else(|| ctx.sprites.grenade.clone()),
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            flip_x: dir < 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET),
    ));

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bronnar_jensen.fire_delay = PRIMARY_FIRE_DELAY;
        b.bronnar_jensen.gun_frame = GUN_RECOIL_FRAME;
        b.bronnar_jensen.gun_counter = 0.0;
    }
    ctx.player.gun_frame = GUN_RECOIL_FRAME;
    ctx.player.gun_counter = 0.0;

    emit_sfx(&mut ctx.fb.sfx, Sfx::Rocket);
    if stuck_any {
        emit_sfx(&mut ctx.fb.sfx, Sfx::TileBreakWood);
    }
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: origin + Vec2::new(1.0, 1.0),
            facing: dir,
        },
    );
    true
}

/// Spawns Bronnar Jensen's drivable `RemoteControlExplosiveCar` on FL0 of his
/// special animation (`BronnarJensen.cs:24-74`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let active_or_locked = ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.bronnar_jensen.special_frame.is_some() || input_locked(b));
    if active_or_locked || !ctx.player.using_special {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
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

    let dir = if ctx.player.facing < 0.0 { -1.0 } else { 1.0 };
    let sdef = ctx.def.special;
    let simage = ctx
        .sprites
        .special
        .clone()
        .unwrap_or_else(|| ctx.sprites.grenade.clone());
    let car_entity = ctx
        .commands
        .spawn((
            ctx.fb.slot(),
            RemoteControlCar {
                vel: Vec2::new(CAR_LAUNCH_VX * dir, CAR_LAUNCH_VY),
                dir,
                life: CAR_MAX_LIFE,
                anim_time: 0.0,
                noise_delay: 0.0,
                grounded: false,
                jump_hold: 0.0,
                was_jump: false,
                damage: sdef.damage.max(50),
                range: sdef.range.max(50.0),
            },
            Sprite {
                image: simage,
                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                flip_x: dir < 0.0,
                ..default()
            },
            Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_BULLET - 0.1),
        ))
        .id();

    ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.bronnar_jensen;
        st.car = Some(car_entity);
        st.drive = DriveInput::default();
        st.car_age = 0.0;
        st.explode = false;
        st.lock_time = CAR_POST_LOCK_TIME;
        st.special_frame = Some(0);
        st.special_counter = 0.0;
        st.gun_frame = 4;
        st.gun_counter = 0.0;
    }
    ctx.player.gun_frame = 4;
    ctx.player.gun_counter = 0.0;
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    true
}

/// Spawns a pocketed `RemoteControlCar` for ANY bro (`BroBase.ReleaseRemoteControlCar`).
pub(crate) fn spawn_pocketed_rc_car(
    commands: &mut Commands,
    car_image: Handle<Image>,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    dir: f32,
) {
    let sdef = crate::assets::bro_defs::BROS[43].special;
    let car_entity = commands
        .spawn((
            fb.slot(),
            RemoteControlCar {
                vel: Vec2::new(CAR_LAUNCH_VX * dir, CAR_LAUNCH_VY),
                dir,
                life: CAR_MAX_LIFE,
                anim_time: 0.0,
                noise_delay: 0.0,
                grounded: false,
                jump_hold: 0.0,
                was_jump: false,
                damage: sdef.damage.max(50),
                range: sdef.range.max(50.0),
            },
            Sprite {
                image: car_image,
                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                flip_x: dir < 0.0,
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, Z_BULLET - 0.1),
        ))
        .id();
    emit_sfx(&mut fb.sfx, Sfx::Melee);
    if let Some(b) = fb.buffs.as_deref_mut() {
        let st = &mut b.bronnar_jensen;
        st.car = Some(car_entity);
        st.drive = DriveInput::default();
        st.car_age = 0.0;
        st.explode = false;
        st.lock_time = CAR_POST_LOCK_TIME;
    }
}

/// Steps RC Car driving & detonation input for non-Bronnar bros using a pocketed RC Car.
pub(crate) fn tick_pocketed_car(b: &mut ActiveSpecialBuffs, input: &PlayerInput, t: f32) {
    let st = &mut b.bronnar_jensen;
    if st.car.is_some() {
        st.car_age += t;
        st.drive = DriveInput {
            left: input.move_x < -0.1,
            right: input.move_x > 0.1,
            jump: input.jump_held || input.jump_just_pressed || input.jump_button_just_pressed,
        };
        if st.car_age > 0.15
            && (input.fire_just_pressed || input.special_just_pressed || input.melee_just_pressed)
        {
            st.explode = true;
        }
    } else if st.lock_time > 0.0 {
        st.lock_time = (st.lock_time - t).max(0.0);
    }
}

/// Gun sprite override: hidden during knife melee (C5), ladder, and wall
/// climb/drag; shows `(5 - FL, 0)` during `AnimateSpecial` (`BronnarJensen.cs:58-74`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = b.rambro_knife_active || player.on_ladder || player.wall_dir != 0;
    let (col, row) = if let Some(fl) = b.bronnar_jensen.special_frame {
        ((5 - fl).clamp(0, 5) as usize, 0)
    } else if b.bronnar_jensen.gun_frame > 0 {
        (b.bronnar_jensen.gun_frame.clamp(0, 3) as usize, 0)
    } else if player.action == Action::DuckRun {
        (8 + (player.frame.max(0) % 8) as usize, 1)
    } else if player.action.is_run() {
        ((player.frame.max(0) % 8) as usize, 1)
    } else {
        (0, 0)
    };
    GunLook {
        sheet: None,
        cell: (col, row),
        size: Vec2::splat(BODY_SIZE),
        offset: Vec2::ZERO,
        hidden,
    }
}

/// Owner death explodes any live RC car (`BronnarJensen.cs:157-164`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.bronnar_jensen;
        if st.car.is_some() {
            st.explode = true;
        }
        st.drive = DriveInput::default();
        st.special_frame = None;
        st.special_counter = 0.0;
        st.fire_delay = 0.0;
        st.lock_time = 0.0;
    }
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;
}

/// Steps one `GrenadeStickyPrimary` `Bullet` (`GrenadeStickyPrimary.cs:14-216`):
/// gravity `500`, side-wall stick (`stuckLeft` / `stuckRight`), floor/ceiling
/// bounce (`bounceYM = 0.5`, `frictionM = 0.5`, ceiling `0.6`), `-2.2 * vx`
/// spin, stuck 3-frame blink, and `40 px / 15 dmg` fiery explosion at `1.5 s`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_sticky_grenade(
    commands: &mut Commands,
    entity: Entity,
    bullet: &mut Bullet,
    sticky: &mut SachelPackSticky,
    sp: &mut StickyPrimaryGrenade,
    transform: &mut Transform,
    sprite: &mut Sprite,
    grid: &TerrainGrid,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    dt: f32,
) {
    bullet.life -= dt;
    bullet.anim_time += dt;

    let def = bullet.def;
    let mut pos = transform.translation.truncate();
    let h = sticky.height_off_ground.max(2.0);

    if sticky.stuck_unit.is_none() {
        if sticky.is_wall_stuck() {
            if sticky.stuck_up {
                let start = Vec2::new(pos.x, pos.y - 6.0);
                if let Some((_, _, row)) = raycast_solid_terrain(grid, start, Vec2::Y, 14.0 + h) {
                    pos.y = row as f32 * TILE - TILE * 0.5 - h;
                    bullet.vel = Vec2::ZERO;
                } else {
                    sticky.stuck_up = false;
                }
            }
            if sticky.stuck_left {
                let start = Vec2::new(pos.x + 6.0, pos.y);
                if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::NEG_X, 10.0 + h)
                {
                    pos.x = col as f32 * TILE + TILE * 0.5 + h;
                    bullet.vel = Vec2::ZERO;
                } else {
                    sticky.stuck_left = false;
                }
            }
            if sticky.stuck_right {
                let start = Vec2::new(pos.x - 6.0, pos.y);
                if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::X, 10.0 + h) {
                    pos.x = col as f32 * TILE - TILE * 0.5 - h;
                    bullet.vel = Vec2::ZERO;
                } else {
                    sticky.stuck_right = false;
                }
            }
        }
        if !sticky.is_wall_stuck() {
            bullet.vel.y -= def.gravity * dt;
            let prev = pos;
            let mut next = prev + bullet.vel * dt;
            let half = Vec2::splat(h);

            // Side-wall stick (`GrenadeStickyPrimary.cs:81-118`).
            let mut newly_stuck = false;
            if bullet.vel.x < 0.0 {
                let start = Vec2::new(prev.x + 4.0, prev.y);
                let dist = 6.0 + h + (-bullet.vel.x * dt).max(0.0);
                if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::NEG_X, dist) {
                    sticky.stuck_left = true;
                    sticky.sticky_to_units = false;
                    next.x = col as f32 * TILE + TILE * 0.5 + h;
                    next.y = prev.y;
                    bullet.vel = Vec2::ZERO;
                    newly_stuck = true;
                    emit_sfx(sfx, Sfx::TileBreakWood);
                } else if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
                    sticky.stuck_left = true;
                    sticky.sticky_to_units = false;
                    next.x = prev.x;
                    next.y = prev.y;
                    bullet.vel = Vec2::ZERO;
                    newly_stuck = true;
                    emit_sfx(sfx, Sfx::TileBreakWood);
                }
            } else if bullet.vel.x > 0.0 {
                let start = Vec2::new(prev.x - 4.0, prev.y);
                let dist = 4.0 + h + (bullet.vel.x * dt).max(0.0);
                if let Some((_, col, _)) = raycast_solid_terrain(grid, start, Vec2::X, dist) {
                    sticky.stuck_right = true;
                    sticky.sticky_to_units = false;
                    next.x = col as f32 * TILE - TILE * 0.5 - h;
                    next.y = prev.y;
                    bullet.vel = Vec2::ZERO;
                    newly_stuck = true;
                    emit_sfx(sfx, Sfx::TileBreakWood);
                } else if collides_solid_centered(grid, Vec2::new(next.x, prev.y), half) {
                    sticky.stuck_right = true;
                    sticky.sticky_to_units = false;
                    next.x = prev.x;
                    next.y = prev.y;
                    bullet.vel = Vec2::ZERO;
                    newly_stuck = true;
                    emit_sfx(sfx, Sfx::TileBreakWood);
                }
            }

            // Floor & ceiling bounce (`GrenadeStickyPrimary.cs:119-143`).
            if !newly_stuck && collides_solid_centered(grid, Vec2::new(next.x, next.y), half) {
                if bullet.vel.y < 0.0 {
                    sp.rot_vel_deg = bullet.vel.x * STICKY_BOUNCE_SPIN_MULT;
                    bullet.vel.x *= def.friction;
                    if bullet.vel.y < STICKY_FLOOR_SETTLE_VY {
                        bullet.vel.y = -bullet.vel.y * def.bounce_y;
                        emit_sfx(sfx, Sfx::TileBreakDirt);
                    } else {
                        bullet.vel.y = 0.0;
                        sp.rot_vel_deg = 0.0;
                    }
                } else if bullet.vel.y > 0.0 {
                    bullet.vel.y = -bullet.vel.y * (def.bounce_y + 0.1);
                    emit_sfx(sfx, Sfx::TileBreakDirt);
                }
                next.y = prev.y;
            }
            pos = next;
        }
    }

    let is_stuck = sticky.stuck_left || sticky.stuck_right || sticky.stuck_unit.is_some();
    if !is_stuck {
        sp.angle_deg += sp.rot_vel_deg * dt;
        transform.rotation = Quat::from_rotation_z(sp.angle_deg.to_radians());
    } else {
        sp.anim_delay -= dt;
        if sp.anim_delay < 0.0 {
            sp.anim_frame = (sp.anim_frame + 1) % 3;
            let col = (1 + sp.anim_frame) as f32;
            sprite.rect = Some(Rect::new(
                col * def.frame_w,
                0.0,
                (col + 1.0) * def.frame_w,
                def.frame_h,
            ));
            sp.anim_delay = bullet.life.max(0.0) / 4.0 + 0.03;
        }
    }

    transform.translation.x = pos.x;
    transform.translation.y = pos.y;

    sticky.spark_timer -= dt;
    if sticky.spark_timer <= 0.0 {
        sticky.spark_timer = 0.18;
        emit_vfx(
            vfx,
            VfxEvent::BarrelSparks {
                pos: pos + Vec2::new(0.0, 2.0),
            },
        );
    }

    let world = grid.world_size();
    let out_of_bounds =
        pos.x < -32.0 || pos.y < -64.0 || pos.x > world.x + 32.0 || pos.y > world.y + 64.0;
    if bullet.life <= 0.0 || out_of_bounds {
        if !out_of_bounds {
            booms.write(Explosion {
                pos,
                radius: def.explode_range,
                damage: def.damage,
                units: units_of(def.class, def.explode_range, 0.0),
                ..default()
            });
            let blaze = Blaze::new(def.explode_range * 1.1, 5).lighting_blocks();
            commands.spawn(blaze.at(pos));
            emit_sfx(sfx, Sfx::Explosion);
            emit_vfx(vfx, VfxEvent::FlamePuff { pos });
        }
        commands.entity(entity).try_despawn();
    }
}

/// Executes `RemoteControlExplosiveCar.MakeEffects` (`RemoteControlExplosiveCar.cs:92-112`):
/// `Explosion(damage=50, range=50)` that strikes the units from `(X, Y - 32)`,
/// 5 plumes at `360 px/s`, and `CameraShake` `1.0`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn detonate_rc_car(
    commands: &mut Commands,
    blast_pos: Vec2,
    damage: i32,
    range: f32,
    booms: &mut MessageWriter<Explosion>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    shake: &mut Option<ResMut<CameraShake>>,
) {
    booms.write(Explosion {
        pos: blast_pos,
        radius: range,
        damage,
        units: UnitBlast::new(range, range * 0.8, 200.0, 200.0).raised(-32.0),
        ..default()
    });
    let blaze = Blaze::new(range, 5).lighting_blocks();
    commands.spawn(blaze.at(blast_pos));
    if let Some(s) = shake.as_deref_mut() {
        s.add(CAR_SHAKE);
    }
    emit_sfx(sfx, Sfx::Explosion);
    let flash = VfxEvent::HotFlash {
        pos: blast_pos,
        strength: 0.9,
    };
    emit_vfx(vfx, flash);
    emit_vfx(
        vfx,
        VfxEvent::Plumes {
            pos: blast_pos,
            count: CAR_PLUME_COUNT,
            speed: CAR_PLUME_SPEED,
        },
    );
    emit_vfx(vfx, VfxEvent::FlamePuff { pos: blast_pos });
}
