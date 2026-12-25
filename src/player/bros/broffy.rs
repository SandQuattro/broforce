//! **Broffy (`id = 39`)** — exact 1-to-1 parity module matching `Broffy.cs`,
//! `HolyWaterExplosion.cs`, `GrenadeTearGas.cs`, `BroHalo.cs`,
//! `BrocheteMachete.cs`, `TestVanDammeAnim.cs`, `BroBase.cs`, and
//! `HeroController.cs` in `Assembly-CSharp.dll`.
//!
//! Sources:
//! - `Broffy.cs:5-42` (`FireWeapon`, `UseFire`, `RunGun`, `SetGunPosition`:
//!   `gunFrame = 7`, releases one stake on `gunFrame == 3` from
//!   `(X + 10*dir, Y + 10..=12)` at `(400*dir, Random.Range(-8, 8))`,
//!   `gunCounter -= 0.025f`, `PlayAttackSound(0.45f)`, gun X offset `+5`)
//! - `Broffy.cs:44-171` (`PerformKnifeMeleeAttack`, `AnimateKnifeMelee`,
//!   `RunKnifeMeleeMovement`: standing cells `(25 + clamp(FL, 0, 6), 0)` hit at
//!   FL3 silent / no knock / ends FL6; dashing/jumping cells
//!   `(17 + clamp(FL, 0, 9), 5)` hit at FL5 when dashing with force
//!   `(300*dir, 240)` / ends FL9; FL4 & FL5 extra `0.0334 s` hold, hit frame
//!   extra `0.066 s` hold; damage `4`, half `(14, 24)` at `(X + 8*dir, Y + 8)`;
//!   dash speed `1.0x` until FL3 (`0.5*speed + 6*dx` with target), `0.3x` until
//!   FL5)
//! - `Broffy.cs:173-198` (`UseSpecial`: standing `(X + 8*dir, Y + 8)` vel
//!   `(200*dir, 150)`; ducking `(X + 6*dir, Y + 3)` vel `(30*dir, 70)`)
//! - `GrenadeTearGas.cs:1-62` (`bounceOffWallsAndCeilings = 1`, `isHolyWater = 1`:
//!   bounces off walls/ceilings, breaks on first floor contact to spawn
//!   `HolyWaterExplosion`)
//! - `HolyWaterExplosion.cs:1-138` (`totalExplosions = 7`, `explosionRate = 0.1`,
//!   `maxTimeOverride = 27.0`, floor-hugging spread `dr in -1..=1`, wet cells
//!   removed when `!IsBlockSolid(c, r - 1)`, `SetHeroesWillComebackToLife`
//!   within `24 px` sets `blessed = 1.7 s` every `0.2 s`)
//! - `TestVanDammeAnim.cs:2163-2175, 6486-6494, 9300-9400, 9768-9771` &
//!   `BroBase.cs:323-326, 382-411, 822-837, 1163-1181, 1643-1660` (`willComeBackToLife`,
//!   `DelayedRevive(0.75f)`, `CanReduceLives`, `HolyWaterRevive` `yI = 110`,
//!   `SetInvulnerable(0.2f)`, `AnimateMeleeCommon` `0.025 s` + FL1 `-0.0334 s`)
//! - `BroHalo.cs:1-54` & `Broffy.prefab` (`halo`: `BroffyHalo` `96×8`, 12 frames
//!   of `8×8` @ `0.0667 s`, `localPosition = (0, 8, -1)`, `offset = (0, 15, 0)`)
//! - `Broffy.prefab` (`speed = 110`, `_jumpForce = 280`, `fireRate = 0.25`,
//!   `originalSpecialAmmo = 3`, `projectile` `BrocheteMachete` `damage = 7`,
//!   `life = 0.19`, `maxPenetrations = 1`, `unimpalementDamage = 8`,
//!   `specialGrenade` `GrenadeTearGas` `damage = 25`, `range = 48`)
//!
//! Unused / out-of-scope original code (C8):
//! - `EXTRA_VISCERA` (`1`, `Viscera` -> `bros/39_viscera.rgba`) is extracted per
//!   spec (C5) but not drawn: only `Brochete.cs:447` reads
//!   `disembowelmentViscera`, and Broffy never runs that code path.
//! - Continuous holy-water damage (`HolyWaterExplosion.cs:34-39`: `5` fire
//!   damage every `0.5 s` via `Map.HitHellUnits`) applies to hell units only;
//!   current levels contain no hell units so it is out of scope, and normal
//!   Mooks take no damage.
//! - Out-of-scope original calls: `Map.DisturbWildLife`, `KickDoors`,
//!   `HeroController.FlashSpecialAmmo`, `HeroController.SetAvatarCalm`,
//!   `TimeController.StopTime`.

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::{move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::apply_ground_friction;
use super::super::specials::Grenade;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, Bullet, GRAVITY, GUN_ANIM_STEP, Player, PlayerLife,
    TERRAIN_HALF, Z_BULLET, Z_PLAYER,
};
use super::{BodyLook, BroCtx, GunLook, Motion, brochete, spawn_strike, strike_wall};

/// Index into `PlayerSprites.extra` for Broffy (`id = 39`):
/// `BroffyHalo` (`96×8`, 12 frames of `8×8` @ `0.0667 s`, `BroHalo.cs:5-42`).
pub(crate) const EXTRA_HALO: usize = 0;

/// Index into `PlayerSprites.extra` for Broffy (`id = 39`):
/// `Viscera` (`512×16`, `BroBase.disembowelmentViscera`). Extracted per spec
/// (C5) but not drawn: only `Brochete.cs:447` reads `disembowelmentViscera`.
#[allow(dead_code)]
pub(crate) const EXTRA_VISCERA: usize = 1;

const STAKE_SPEED: f32 = 400.0;
const STAKE_SPREAD_Y: f32 = 8.0;
const STAKE_UNIMPALE_DAMAGE: i32 = 8;
const GUN_X_OFFSET: f32 = 5.0;
const GUN_THROW_PAUSE: f32 = 0.025;

const KNIFE_FRAME_RATE: f32 = 0.025;
const KNIFE_DAMAGE: i32 = 4;
const KNIFE_TERRAIN_DAMAGE: i32 = 2;
const KNIFE_HALF: Vec2 = Vec2::new(14.0, 24.0);
const KNIFE_DASH_FORCE: Vec2 = Vec2::new(300.0, 240.0);
const KNIFE_STRIKE_TAG: &str = "broffy_knife";

pub(crate) const VIAL_GRAVITY: f32 = 500.0;
const VIAL_FUSE: f32 = 2.5;
const REVIVE_DELAY: f32 = 0.75;
const REVIVE_VY: f32 = 110.0;
const REVIVE_INVULN: f32 = 0.2;

const HALO_FRAMES: usize = 12;
const HALO_FRAME_RATE: f32 = 0.0667;
const HALO_SIZE: f32 = 8.0;
/// `Broffy.prefab halo`: `localPosition.y (8) + SpriteSM.offset.y (15) = 23 px` above feet.
const HALO_OFFSET_Y: f32 = 23.0;

/// Marker on Broffy's thrown holy water vial (`GrenadeTearGas` with `isHolyWater = 1`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HolyWaterVial;

/// Visual halo sprite floating over Broffy while `blessed > 0` (`BroHalo.cs`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BroffyHalo;

/// Per-bro runtime state for Broffy (`id = 39`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BroffyState {
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub melee_frame: Option<i32>,
    pub melee_counter: f32,
    pub dashing: bool,
    pub airborne: bool,
    pub melee_hit: bool,
    pub blessed: f32,
    pub revive_delay: f32,
    pub halo_time: f32,
    /// Optional nearest-enemy target X captured at dashing knife start
    /// (`Broffy.cs:148-153`, `TestVanDammeAnim.cs:9397`).
    pub melee_target_x: Option<f32>,
    /// True while downed awaiting the `0.75 s` holy-water self-revive.
    pub reviving: bool,
    /// Active [`BroffyHalo`] visual entity while `blessed > 0`.
    pub halo_entity: Option<Entity>,
    /// Follow-up melee press queued on `FL <= 3` (`BroBase.cs:830-836, 1170-1179`).
    pub melee_followup: bool,
    /// Primary stake throw counter (`Broffy.cs:5, 34`).
    pub fire_count: u32,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB40F_F739;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

fn cancel_melee(st: &mut BroffyState) {
    st.melee_frame = None;
    st.melee_counter = 0.0;
    st.dashing = false;
    st.airborne = false;
    st.melee_hit = false;
    st.melee_target_x = None;
    st.melee_followup = false;
}

fn find_melee_target_x(ctx: &BroCtx) -> Option<f32> {
    let strikes = ctx.fb.strikes.as_deref()?;
    let probe = ctx.pos + Vec2::new(ctx.player.facing * 16.0, 8.0);
    let mut best: Option<(f32, f32)> = None;
    for &(_, feet) in &strikes.enemies {
        let center = feet + Vec2::new(0.0, 8.0);
        if (center.x - probe.x).abs() <= 28.0 && (center.y - probe.y).abs() <= 14.0 {
            let d = (feet.x - ctx.pos.x).abs();
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, feet.x));
            }
        }
    }
    best.map(|(_, x)| x)
}

/// Per-frame live update: consumes knife `StrikeHits`, ticks `blessed` &
/// `halo_time` (`TestVanDammeAnim.cs:2163-2175`), and cancels melee on Fire.
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let mut hit_from_strike = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        let before = sh.hits.len();
        sh.hits.retain(|h| h.tag != KNIFE_STRIKE_TAG);
        hit_from_strike = sh.hits.len() < before;
    }

    let mut play_hit_sfx = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broffy;
        st.reviving = false;
        st.revive_delay = 0.0;

        if hit_from_strike && !st.melee_hit {
            st.melee_hit = true;
            play_hit_sfx = true;
        }

        if st.blessed > 0.0 {
            st.blessed = (st.blessed - ctx.t).max(0.0);
            if st.blessed > 0.0 {
                st.halo_time += ctx.t;
            } else {
                st.halo_time = 0.0;
            }
        } else {
            st.halo_time = 0.0;
        }

        if st.melee_frame.is_some()
            && (ctx.input.fire_held || ctx.input.fire_just_pressed)
            && !ctx.player.on_ladder
            && ctx.player.wall_dir == 0
            && !ctx.player.using_special
        {
            cancel_melee(st);
        }
    }

    if play_hit_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }
}

/// Applies Broffy's knife melee dash/standing movement (`Broffy.cs:122-171`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return Motion::default();
    };
    let st = &mut b.broffy;
    let Some(f) = st.melee_frame else {
        return Motion::default();
    };
    if st.airborne {
        return Motion::default();
    }
    let dir = ctx.player.facing;
    if st.dashing {
        if f <= 3 {
            if let Some(tx) = st.melee_target_x {
                ctx.player.vel.x = run_speed * 0.5 * dir + (tx - ctx.pos.x) * 6.0;
            } else {
                ctx.player.vel.x = run_speed * dir;
                ctx.player.vel.y = 0.0;
            }
            return Motion {
                gravity: 0.0,
                max_fall: 1.0,
            };
        }
        if f <= 5 {
            ctx.player.vel.x = run_speed * 0.3 * dir;
        }
        return Motion::default();
    }
    // Standing melee: cancel if Broffy leaves the ground (`Broffy.cs:167-170`).
    if !ctx.player.grounded {
        cancel_melee(st);
    } else {
        ctx.player.vel.x = 0.0;
    }
    Motion::default()
}

fn spawn_stake(ctx: &mut BroCtx) {
    let dir = ctx.player.facing;
    let y_rand = (next_unit(ctx.rng) * 3.0).floor().clamp(0.0, 2.0);
    let vy = (next_unit(ctx.rng) * 2.0 - 1.0) * STAKE_SPREAD_Y;
    let origin = Vec2::new(ctx.pos.x + dir * 10.0, ctx.pos.y + 10.0 + y_rand);
    let vel = Vec2::new(dir * STAKE_SPEED, vy);
    let pdef = ctx.def.projectile;
    let pierce = pdef.max_penetrations.max(1) as i32;
    let image = ctx.sprites.projectile.clone().unwrap_or_default();
    let angle = if vel.x >= 0.0 {
        vel.y.atan2(vel.x.max(0.01))
    } else {
        (-vel.y).atan2(-vel.x)
    };
    ctx.commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: pierce,
            hit_cooldown: 0.0,
        },
        brochete::MacheteProjectile {
            super_machete: false,
            last_trail_pos: origin,
            impaled: None,
            unimpale_damage: STAKE_UNIMPALE_DAMAGE,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            // `proj/39.rgba` is authored with the stake tip pointing left (-X).
            flip_x: vel.x >= 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET)
            .with_rotation(Quat::from_rotation_z(angle)),
    ));
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
}

/// Runs Broffy's stake-throw primary (`Broffy.cs:7-37`):
/// `UseFire` sets `gunFrame = 7`; `RunGun` decrements every `0.0334 s` and
/// releases one impaling stake when `gunFrame == 3` with `-0.025 s` throw pause.
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let mut spawn_now = false;
    let can_fire = !ctx.player.on_ladder
        && ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && ctx
            .fb
            .buffs
            .as_deref()
            .is_none_or(|b| b.broffy.melee_frame.is_none());

    // 1) `Broffy.RunGun` (`Broffy.cs:17-37`) runs before `RunFiring`.
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broffy;
        if st.gun_frame > 0 {
            st.gun_counter += ctx.t;
            if st.gun_counter > GUN_ANIM_STEP {
                st.gun_counter -= GUN_ANIM_STEP;
                st.gun_frame -= 1;
                if st.gun_frame == 3 {
                    spawn_now = true;
                    st.fire_count = st.fire_count.wrapping_add(1);
                    st.gun_counter -= GUN_THROW_PAUSE;
                }
            }
        }
    }

    if spawn_now {
        spawn_stake(ctx);
    }

    // 2) `RunFiring` -> `Broffy.UseFire` (`Broffy.cs:12-16`).
    if ctx.player.fire_counter > 0.0 {
        ctx.player.fire_counter = (ctx.player.fire_counter - ctx.t).max(0.0);
    }
    let fire = can_fire && (ctx.input.fire_held || ctx.input.fire_just_pressed);
    let fresh_press = can_fire && (ctx.input.fire_just_pressed || (fire && !ctx.player.was_fire));
    if fire
        && (fresh_press || ctx.player.fire_counter <= 0.0)
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        let st = &mut b.broffy;
        if fresh_press || st.gun_frame <= 0 {
            st.gun_frame = 7;
            st.gun_counter = 0.0;
            ctx.player.fire_counter = ctx.def.fire_rate;
        }
    }
    true
}

/// Throws Broffy's holy water vial on FL4 of `AnimateSpecial` (`Broffy.cs:173-198`,
/// `TestVanDammeAnim.cs:3501-3522`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    if !ctx.player.using_special {
        return true;
    }
    if ctx
        .fb
        .buffs
        .as_deref()
        .is_some_and(|b| b.broffy.melee_frame.is_some())
    {
        ctx.player.using_special = false;
        ctx.player.special_thrown = false;
        return true;
    }
    if ctx.player.frame >= 4 && !ctx.player.special_thrown {
        ctx.player.special_thrown = true;
        if ctx.player.special_ammo > 0 {
            ctx.player.special_ammo -= 1;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            let dir = ctx.player.facing.signum();
            let (gx, gy, vx, vy) = if ctx.player.ducking && ctx.player.grounded {
                (ctx.pos.x + dir * 6.0, ctx.pos.y + 3.0, dir * 30.0, 70.0)
            } else {
                (ctx.pos.x + dir * 8.0, ctx.pos.y + 8.0, dir * 200.0, 150.0)
            };
            let sdef = ctx.def.special;
            let simage = ctx
                .sprites
                .special
                .clone()
                .unwrap_or_else(|| ctx.sprites.grenade.clone());
            ctx.commands.spawn((
                Grenade {
                    vel: Vec2::new(vx, vy),
                    life: VIAL_FUSE,
                    spin: (-dir * 260.0_f32).to_radians(),
                    def: sdef,
                    stuck: false,
                },
                HolyWaterVial,
                Sprite {
                    image: simage,
                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                    ..default()
                },
                Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
            ));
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

/// Starts Broffy's standing / dashing / jumping knife melee
/// (`BroBase.cs:1163-1181`, `TestVanDammeAnim.cs:9299-9333`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    let airborne = !ctx.player.grounded;
    let dashing = !airborne && ctx.input.move_x.abs() > 0.1;
    let target_x = if dashing {
        find_melee_target_x(ctx)
    } else {
        None
    };
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return true;
    };
    let st = &mut b.broffy;
    if st.melee_frame.is_none_or(|f| f > 3) {
        st.melee_frame = Some(0);
        st.melee_counter = -0.05;
        st.dashing = dashing;
        st.airborne = airborne;
        st.melee_hit = false;
        st.melee_followup = false;
        st.melee_target_x = target_x;
        ctx.player.jump_hold = 0.0;
    } else {
        st.melee_followup = true;
    }
    true
}

/// Steps Broffy's knife melee frames and emits `PerformKnifeMeleeAttack`
/// (`Broffy.cs:44-120`, `BroBase.cs:822-837`).
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    let (strike, try_terrain, play_miss_sfx, dashing) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let st = &mut b.broffy;
        let Some(mut f) = st.melee_frame else {
            return;
        };
        st.melee_counter += ctx.t;
        let mut strike = false;
        let mut try_terrain = false;
        let mut play_miss_sfx = false;
        let is_dashing = st.dashing;

        while st.melee_counter >= KNIFE_FRAME_RATE {
            st.melee_counter -= KNIFE_FRAME_RATE;
            f += 1;

            // `BroBase.AnimateMeleeCommon` (`BroBase.cs:826-836`).
            if f == 1 {
                st.melee_counter -= 0.0334;
            }
            if f == 6 && st.melee_followup {
                st.melee_counter -= 0.08;
                f = 1;
                st.melee_followup = false;
                st.melee_hit = false;
            }

            // `Broffy.AnimateKnifeMelee` (`Broffy.cs:89-96`): extra hold on FL4 & FL5 when dashing.
            if is_dashing && (f == 4 || f == 5) {
                st.melee_counter -= 0.0334;
            }

            let hit_f = if is_dashing { 5 } else { 3 };
            if f == hit_f {
                st.melee_counter -= 0.066;
                strike = true;
                try_terrain = true;
                play_miss_sfx = true;
            } else if f > hit_f && !st.melee_hit {
                strike = true;
            }

            let end_f = if is_dashing { 9 } else { 6 };
            if f >= end_f {
                cancel_melee(st);
                break;
            }
            st.melee_frame = Some(f);
        }
        (strike, try_terrain, play_miss_sfx, is_dashing)
    };

    if !strike {
        return;
    }

    let dir = ctx.player.facing;
    let center = Vec2::new(ctx.pos.x + dir * 8.0, ctx.pos.y + 8.0);
    let force = if dashing {
        Vec2::new(KNIFE_DASH_FORCE.x * dir, KNIFE_DASH_FORCE.y)
    } else {
        Vec2::ZERO
    };
    spawn_strike(
        ctx.commands,
        KNIFE_STRIKE_TAG,
        center,
        KNIFE_HALF,
        KNIFE_DAMAGE,
        1,
        force,
    );
    if play_miss_sfx {
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    }

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.broffy.melee_target_x = None;
    }
    if try_terrain
        && strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(-dir * 4.0, 4.0),
            ctx.pos + Vec2::new(dir * 16.0, 4.0),
            KNIFE_TERRAIN_DAMAGE,
        )
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
    {
        b.broffy.melee_hit = true;
    }
}

/// Body sprite override during Broffy's knife melee (`Broffy.cs:77-99`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    let f = b.broffy.melee_frame?;
    let cell = if b.broffy.dashing || b.broffy.airborne {
        (17 + f.clamp(0, 9) as usize, 5)
    } else {
        (25 + f.clamp(0, 6) as usize, 0)
    };
    Some(BodyLook { sheet: None, cell })
}

/// Gun sprite override (`Broffy.cs:14, 28, 39-42`, C5):
/// `+5 px` X offset, hidden during melee, special, ladders, and wall-cling.
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = b.broffy.melee_frame.is_some()
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.broffy.gun_frame > 0 {
        (b.broffy.gun_frame.clamp(0, 7) as usize, 0)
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

/// Cancels life deduction when Broffy dies while blessed by holy water
/// (`TestVanDammeAnim.cs:9768-9771`, `BroBase.cs:1643-1660`).
pub(crate) fn intercept_death(
    b: &mut ActiveSpecialBuffs,
    life: &mut PlayerLife,
    _player: &mut Player,
) -> bool {
    let st = &mut b.broffy;
    if st.reviving {
        return true;
    }
    if st.blessed > 0.0 {
        st.reviving = true;
        st.revive_delay = REVIVE_DELAY;
        st.blessed = 0.0;
        life.hit_applied = false;
        return true;
    }
    false
}

/// Ticks Broffy's `0.75 s` holy-water resurrection timer while dead and stands
/// Broffy back up with `yI = 110`, `invuln = 0.2 s`, and zero lives lost
/// (`BroBase.cs:323-326, 382-411`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    ctx.player.special_thrown = false;

    let mut do_revive = false;
    let mut still_reviving = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let st = &mut b.broffy;
        st.gun_frame = 0;
        st.gun_counter = 0.0;
        cancel_melee(st);

        // Pit fall out-of-bounds cannot revive.
        if ctx.pos.y < -TILE * 3.0 {
            st.reviving = false;
            st.revive_delay = 0.0;
            st.blessed = 0.0;
            return;
        }

        if !st.reviving && st.blessed > 0.0 {
            st.reviving = true;
            st.revive_delay = REVIVE_DELAY;
            st.blessed = 0.0;
        }

        if st.reviving {
            st.revive_delay = (st.revive_delay - ctx.t).max(0.0);
            if st.revive_delay <= 0.0 {
                st.reviving = false;
                do_revive = true;
            } else {
                still_reviving = true;
            }
        }
    }

    if do_revive {
        if let Some(life) = ctx.life.as_deref_mut() {
            life.dead = false;
            life.hit_applied = false;
            life.timer = 0.0;
            life.invuln = REVIVE_INVULN;
        }
        ctx.player.vel.y = REVIVE_VY;
        ctx.player.grounded = false;
        let fx_pos = ctx.pos + Vec2::new(0.0, 10.0);
        emit_sfx(&mut ctx.fb.sfx, Sfx::BroffyResuscitate);
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: fx_pos });
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::ElectricSparks { pos: fx_pos });
        return;
    }

    // Settle airborne downed body onto terrain during the `0.75 s` revive delay.
    if still_reviving {
        if ctx.player.grounded && !standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x) {
            ctx.player.grounded = false;
        }
        if !ctx.player.grounded {
            ctx.player.vel.x = apply_ground_friction(ctx.player.vel.x, ctx.t);
            ctx.player.vel.y = (ctx.player.vel.y - GRAVITY * ctx.t).max(-400.0);
            let (moved, _, hit_y) =
                move_and_collide(ctx.grid, ctx.pos, TERRAIN_HALF, ctx.player.vel * ctx.t);
            ctx.pos = moved;
            if (hit_y && ctx.player.vel.y < 0.0)
                || standing_on_solid(ctx.grid, moved, TERRAIN_HALF.x)
            {
                ctx.player.grounded = true;
                ctx.player.vel = Vec2::ZERO;
            }
        }
    }
}

/// Synchronizes Broffy's `EXTRA_HALO` (`BroffyHalo`, `12×8×8` @ `0.0667 s`)
/// above Broffy's head while `blessed > 0`, despawning it cleanly on expiry,
/// death, or bro switch (`BroHalo.cs:1-54`).
#[allow(clippy::type_complexity)]
pub(crate) fn sync_halo(
    commands: &mut Commands,
    active_bro_id: usize,
    hero_alive: bool,
    player_feet: Vec2,
    sprites: &PlayerSprites,
    b: &mut ActiveSpecialBuffs,
    halos: &mut Query<
        (Entity, &mut Transform, &mut Sprite),
        (
            With<BroffyHalo>,
            Without<Player>,
            Without<super::super::GunVisual>,
            Without<crate::doodads::EnemyBullet>,
            Without<Bullet>,
            Without<super::indiana::IndianaWhipVisual>,
            Without<super::brade::BradeAfterimage>,
            Without<super::anderbro::ReturnZoneVisual>,
            Without<super::broinblack::NeuraliserBeam>,
        ),
    >,
) {
    let show = active_bro_id == 39 && hero_alive && b.broffy.blessed > 0.0;
    if !show {
        for (e, _, _) in halos.iter() {
            commands.entity(e).try_despawn();
        }
        b.broffy.halo_entity = None;
        return;
    }

    let frame = ((b.broffy.halo_time / HALO_FRAME_RATE) as usize) % HALO_FRAMES;
    let rect = Rect::new(
        frame as f32 * HALO_SIZE,
        0.0,
        (frame + 1) as f32 * HALO_SIZE,
        HALO_SIZE,
    );
    let halo_pos = Vec3::new(
        player_feet.x,
        player_feet.y + HALO_OFFSET_Y,
        Z_PLAYER + 0.25,
    );

    let mut found = false;
    for (e, mut tf, mut sp) in halos.iter_mut() {
        if !found {
            found = true;
            b.broffy.halo_entity = Some(e);
            tf.translation = halo_pos;
            sp.rect = Some(rect);
            if let Some(img) = sprites.extra.get(EXTRA_HALO)
                && sp.image != *img
            {
                sp.image = img.clone();
            }
        } else {
            commands.entity(e).try_despawn();
        }
    }

    if !found {
        let img = sprites
            .extra
            .get(EXTRA_HALO)
            .cloned()
            .unwrap_or_else(|| sprites.body.clone());
        let e = commands
            .spawn((
                BroffyHalo,
                Sprite {
                    image: img,
                    rect: Some(rect),
                    custom_size: Some(Vec2::splat(HALO_SIZE)),
                    ..default()
                },
                Transform::from_translation(halo_pos),
            ))
            .id();
        b.broffy.halo_entity = Some(e);
    }
}
