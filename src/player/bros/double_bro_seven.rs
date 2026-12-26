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

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::{body_frame_with_flags, wall_climb_frame, wall_drag_frame};
use super::super::specials::Grenade;
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, GRENADE_LIFE, GUN_ANIM_STEP, Player, Z_BULLET,
};
use super::flame_wall::{LIFTOFF_WALL_SMALL, WallDir, spawn_flame_wall};
use super::punch;
use super::{BodyLook, BroCtx, GunLook, Motion, damage_single_cell, spawn_strike};

/// Index into `PlayerSprites.extra` matching `EXTRA_SHEETS[25]` in
/// `scripts/extract_bro_defs.py` and `extra_sheets(25)` in `src/assets/mod.rs`.
pub(crate) const EXTRA_BALACLAVA: usize = 0;

const FIRE_RATE: f32 = 0.27;
const MUZZLE_OFFSET_X: f32 = 14.0;
const MUZZLE_OFFSET_Y: f32 = 9.5;
const BULLET_SPEED: f32 = 250.0;

const SPECIAL_FRAME_RATE: f32 = 0.0334;
const MARTINI_FL5_HOLD: f32 = 0.25;
const MARTINI_THROW_OFFSET: Vec2 = Vec2::new(6.0, 10.0);
const MARTINI_THROW_VEL: Vec2 = Vec2::new(100.0, 110.0);
const TEARGAS_THROW_VEL: Vec2 = Vec2::new(200.0, 150.0);

const JETPACK_FUEL: f32 = 0.8;
const JETPACK_LIFTOFF_VY: f32 = 250.0;
const JETPACK_THRUST: f32 = 200.0;
const JETPACK_DAMP: f32 = 3.0;
const JETPACK_WALL_OFFSET: Vec2 = Vec2::new(-5.0, 9.0);

const LASER_START_ANGLE: f32 = 265.0;
const LASER_END_ANGLE: f32 = 120.0;
const LASER_START_SPEED: f32 = 120.0;
const LASER_ACCEL: f32 = 80.0;
const LASER_STEP_DEG: f32 = 0.33;
const LASER_RANGE: f32 = 350.0;
const LASER_MISS_LEN: f32 = 300.0;
const LASER_ORIGIN_OFFSET: Vec2 = Vec2::new(4.0, 11.0);
const LASER_MIN_SQ_DIST: f32 = 5.0;
const LASER_CLOSE_DIST: f32 = 15.0;
const LASER_SKIP_ANGLE_MIN: f32 = LASER_START_ANGLE - 45.0;
const LASER_BASE_DAMAGE: i32 = 5;
const LASER_REPEAT_DAMAGE: i32 = 2;
const LASER_WIDTH: f32 = 4.0;
const LASER_WIDTH_DECAY: f32 = 24.0;

const BALACLAVA_DURATION: f32 = 5.0;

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

fn with_state<R>(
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

fn stop_using_special(player: &mut Player, st: &mut DoubleBroSevenState) {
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
        && ctx.player.wall_dir == 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }

    with_state(ctx, |ctx, st| {
        st.forget_mooks_pending = false;

        if st.gun_frame > 0 {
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
    let can_fire = ctx.player.wall_dir == 0 && !ctx.player.using_special && !punch_busy;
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

/// Exact 2D grid DDA raycast against solid terrain cells (`(col*16, row*16)`
/// centered, half-size `8 px`). Returns `(cell, distance, hit_point)`.
fn raycast_terrain(
    grid: &TerrainGrid,
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(IVec2, f32, Vec2)> {
    let shift = Vec2::splat(TILE * 0.5);
    let p = origin + shift;
    let mut cx = (p.x / TILE).floor() as i32;
    let mut cy = (p.y / TILE).floor() as i32;

    if cx >= 0
        && cy >= 0
        && (cx as usize) < grid.width
        && (cy as usize) < grid.height
        && grid.is_solid(cx, cy)
    {
        return Some((IVec2::new(cx, cy), 0.0, origin));
    }

    let step_x = if dir.x > 0.0 {
        1
    } else if dir.x < 0.0 {
        -1
    } else {
        0
    };
    let step_y = if dir.y > 0.0 {
        1
    } else if dir.y < 0.0 {
        -1
    } else {
        0
    };

    let t_delta_x = if step_x != 0 {
        (TILE / dir.x).abs()
    } else {
        f32::INFINITY
    };
    let t_delta_y = if step_y != 0 {
        (TILE / dir.y).abs()
    } else {
        f32::INFINITY
    };

    let mut t_max_x = if step_x > 0 {
        (((cx + 1) as f32 * TILE) - p.x) / dir.x
    } else if step_x < 0 {
        ((cx as f32 * TILE) - p.x) / dir.x
    } else {
        f32::INFINITY
    };
    let mut t_max_y = if step_y > 0 {
        (((cy + 1) as f32 * TILE) - p.y) / dir.y
    } else if step_y < 0 {
        ((cy as f32 * TILE) - p.y) / dir.y
    } else {
        f32::INFINITY
    };

    for _ in 0..64 {
        let dist = if t_max_x < t_max_y {
            let d = t_max_x;
            t_max_x += t_delta_x;
            cx += step_x;
            d
        } else {
            let d = t_max_y;
            t_max_y += t_delta_y;
            cy += step_y;
            d
        };
        if dist > max_dist {
            return None;
        }
        if cx < 0 || cy < 0 || (cx as usize) >= grid.width || (cy as usize) >= grid.height {
            continue;
        }
        if grid.is_solid(cx, cy) {
            return Some((IVec2::new(cx, cy), dist, origin + dir * dist));
        }
    }
    None
}

/// Slab ray-AABB intersection against living Mooks (`feet.x ± 6`, `feet.y..feet.y + 20`).
fn raycast_mook(
    enemies: &[(Entity, Vec2)],
    origin: Vec2,
    dir: Vec2,
    max_dist: f32,
) -> Option<(Entity, f32, Vec2)> {
    let mut best: Option<(Entity, f32, Vec2)> = None;
    let inv_x = if dir.x.abs() > 1e-6 {
        1.0 / dir.x
    } else {
        f32::INFINITY
    };
    let inv_y = if dir.y.abs() > 1e-6 {
        1.0 / dir.y
    } else {
        f32::INFINITY
    };

    for &(entity, feet) in enemies {
        let min = Vec2::new(feet.x - 6.0, feet.y);
        let max = Vec2::new(feet.x + 6.0, feet.y + 20.0);

        let (tx1, tx2) = if inv_x.is_finite() {
            let a = (min.x - origin.x) * inv_x;
            let b = (max.x - origin.x) * inv_x;
            (a.min(b), a.max(b))
        } else if origin.x >= min.x && origin.x <= max.x {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            continue;
        };

        let (ty1, ty2) = if inv_y.is_finite() {
            let a = (min.y - origin.y) * inv_y;
            let b = (max.y - origin.y) * inv_y;
            (a.min(b), a.max(b))
        } else if origin.y >= min.y && origin.y <= max.y {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            continue;
        };

        let enter = tx1.max(ty1).max(0.0);
        let exit = tx2.min(ty2);
        if exit >= enter && enter <= max_dist && best.is_none_or(|(_, bd, _)| enter < bd) {
            best = Some((entity, enter, origin + dir * enter));
        }
    }
    best
}

/// Sweeps Bond's Laser Watch beam from `st.laser_angle` toward `target_angle`
/// in `0.33 deg` steps (`DoubleBroSeven.cs:189-254`).
fn step_laser(ctx: &mut BroCtx, st: &mut DoubleBroSevenState, mut target_angle: f32) {
    if target_angle >= st.laser_angle {
        return;
    }
    let dir = ctx.player.facing;
    let origin = ctx.pos + Vec2::new(LASER_ORIGIN_OFFSET.x * dir, LASER_ORIGIN_OFFSET.y);
    let enemies: Vec<(Entity, Vec2)> = ctx
        .fb
        .strikes
        .as_deref()
        .map(|s| s.enemies.clone())
        .unwrap_or_default();

    let mut hit_anything = false;
    let mut beam_end = st.laser_last_hit.unwrap_or(origin);
    let mut spark_pos: Option<Vec2> = None;
    let mut unit_damage: Vec<(Entity, Vec2, i32)> = Vec::new();

    while st.laser_angle > target_angle && st.laser_angle > LASER_END_ANGLE {
        st.laser_angle -= LASER_STEP_DEG;
        let rad = st.laser_angle.to_radians();
        // `Math.Point3OnCircle(rad, 300f)` + `direction.x = Mathf.Abs(direction.x) * facing`
        // (`Math.cs:50, 91-94`, `DoubleBroSeven.cs:209-210`).
        let ray_dir = Vec2::new(rad.cos().abs() * dir, rad.sin());

        let terrain_hit = raycast_terrain(ctx.grid, origin, ray_dir, LASER_RANGE);
        let mut unit_max_dist = LASER_RANGE;
        if let Some((cell, dist, hit_pos)) = terrain_hit {
            unit_max_dist = dist;
            if dist < LASER_CLOSE_DIST {
                if st.laser_angle > LASER_SKIP_ANGLE_MIN {
                    st.laser_angle -= 4.0;
                    target_angle =
                        (target_angle - 4.0).clamp(-1000.0, st.laser_angle - LASER_STEP_DEG);
                    continue;
                }
                damage_single_cell(
                    ctx.commands,
                    ctx.grid,
                    ctx.fb,
                    cell.x as usize,
                    cell.y as usize,
                    hit_pos,
                    LASER_BASE_DAMAGE,
                );
                st.laser_target = None;
                st.laser_unit_target = None;
                st.laser_repeat = 0;
            }
        }

        let unit_hit = raycast_mook(&enemies, origin, ray_dir, unit_max_dist);
        if let Some((entity, _dist, hit_pos)) = unit_hit {
            hit_anything = true;
            beam_end = hit_pos;
            if st
                .laser_last_hit
                .is_none_or(|prev| prev.distance_squared(hit_pos) > LASER_MIN_SQ_DIST)
            {
                st.laser_last_hit = Some(hit_pos);
                spark_pos = Some(hit_pos);
                let dmg = if st.laser_unit_target == Some(entity) {
                    st.laser_repeat = st.laser_repeat.saturating_add(1);
                    LASER_REPEAT_DAMAGE
                } else {
                    st.laser_unit_target = Some(entity);
                    st.laser_target = None;
                    st.laser_repeat = 0;
                    LASER_BASE_DAMAGE
                };
                if let Some(entry) = unit_damage.iter_mut().find(|(e, _, _)| *e == entity) {
                    entry.1 = hit_pos;
                    entry.2 += dmg;
                } else {
                    unit_damage.push((entity, hit_pos, dmg));
                }
            }
        } else if let Some((cell, _dist, hit_pos)) = terrain_hit {
            hit_anything = true;
            beam_end = hit_pos;
            if st
                .laser_last_hit
                .is_none_or(|prev| prev.distance_squared(hit_pos) > LASER_MIN_SQ_DIST)
            {
                st.laser_last_hit = Some(hit_pos);
                spark_pos = Some(hit_pos);
                let dmg = if st.laser_target == Some(cell) {
                    st.laser_repeat = st.laser_repeat.saturating_add(1);
                    LASER_REPEAT_DAMAGE
                } else {
                    st.laser_target = Some(cell);
                    st.laser_unit_target = None;
                    st.laser_repeat = 0;
                    LASER_BASE_DAMAGE
                };
                damage_single_cell(
                    ctx.commands,
                    ctx.grid,
                    ctx.fb,
                    cell.x as usize,
                    cell.y as usize,
                    hit_pos,
                    dmg,
                );
            }
        } else {
            st.laser_target = None;
            st.laser_unit_target = None;
            st.laser_repeat = 0;
            hit_anything = false;
        }
    }

    for (_, hit_pos, dmg) in unit_damage {
        spawn_strike(
            ctx.commands,
            "bond_laser",
            hit_pos,
            Vec2::new(10.0, 12.0),
            dmg,
            1,
            Vec2::new(40.0 * dir, 40.0),
        );
    }

    if !hit_anything {
        let rad = st.laser_angle.to_radians();
        let ray_dir = Vec2::new(rad.cos().abs() * dir, rad.sin());
        beam_end = origin + ray_dir * LASER_MISS_LEN;
    }

    st.laser_width = LASER_WIDTH;
    st.laser_beam_end = beam_end;
    emit_vfx(
        &mut ctx.fb.vfx,
        VfxEvent::LaserBeam {
            start: origin,
            end: beam_end,
            width: LASER_WIDTH,
            color: Color::srgb(1.0, 0.14, 0.14),
        },
    );
    if let Some(sp) = spark_pos {
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: sp });
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::BarrelSparks { pos: sp });
    }
}

/// Starts and steps Bond's ammo-selected spy gadget specials
/// (`DoubleBroSeven.cs:103-175, 315-586`).
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    let punch_busy = ctx.fb.buffs.as_deref().is_some_and(|b| b.punch.active);
    with_state(ctx, |ctx, st| {
        // Start a new gadget when `update.rs` latched `player.using_special`.
        let starting_new = ctx.player.using_special
            && (st.gadget == Gadget::None
                || (st.gadget == Gadget::Balaclava
                    && !st.removing
                    && st.balaclava_time > 0.0
                    && st.frame >= 5));
        if starting_new {
            if punch_busy || ctx.player.special_ammo == 0 {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return;
            }
            let next = gadget_for_ammo(ctx.player.special_ammo);
            if next == Gadget::None {
                ctx.player.using_special = false;
                ctx.player.special_thrown = false;
                return;
            }
            st.gadget = next;
            st.frame = 0;
            st.counter = 0.0;
            st.removing = false;
            st.jetpack_activated = false;
            st.teargas_thrown = false;
            st.balaclava_time = 0.0;
            match next {
                Gadget::Jetpack => {
                    st.fuel = JETPACK_FUEL;
                    st.plume_timer = 0.0;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
                }
                Gadget::Laser => {
                    st.laser_angle = LASER_START_ANGLE;
                    st.laser_speed = LASER_START_SPEED;
                    st.laser_target = None;
                    st.laser_unit_target = None;
                    st.laser_repeat = 0;
                    st.laser_last_hit = None;
                    st.laser_sfx_timer = 0.0;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::TargetBeep);
                }
                Gadget::Balaclava => {
                    st.balaclava_time = BALACLAVA_DURATION;
                    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                }
                Gadget::Martini | Gadget::TearGas | Gadget::None => {}
            }
        }

        match st.gadget {
            Gadget::None => {}
            Gadget::Martini => {
                st.counter += ctx.t;
                loop {
                    let rate = if st.frame == 5 {
                        MARTINI_FL5_HOLD
                    } else {
                        SPECIAL_FRAME_RATE
                    };
                    if st.counter < rate {
                        break;
                    }
                    st.counter -= rate;
                    st.frame += 1;
                    if st.frame == 5 {
                        st.martinis = st.martinis.saturating_add(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    } else if st.frame == 10 {
                        let dir = ctx.player.facing;
                        let origin = ctx.pos
                            + Vec2::new(MARTINI_THROW_OFFSET.x * dir, MARTINI_THROW_OFFSET.y);
                        let image = ctx
                            .sprites
                            .special
                            .clone()
                            .unwrap_or_else(|| ctx.sprites.grenade.clone());
                        let sdef = ctx.def.special;
                        ctx.commands.spawn((
                            Grenade {
                                vel: Vec2::new(MARTINI_THROW_VEL.x * dir, MARTINI_THROW_VEL.y),
                                life: GRENADE_LIFE,
                                spin: dir * 12.0,
                                def: sdef,
                                stuck: false,
                            },
                            MartiniShard,
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    } else if st.frame >= 11 {
                        stop_using_special(ctx.player, st);
                        break;
                    }
                }
            }
            Gadget::Jetpack => {
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 5 && !st.jetpack_activated {
                        st.jetpack_activated = true;
                        let dir = ctx.player.facing;
                        ctx.player.vel.y = JETPACK_LIFTOFF_VY;
                        ctx.player.grounded = false;
                        let wall_pos =
                            ctx.pos + Vec2::new(JETPACK_WALL_OFFSET.x * dir, JETPACK_WALL_OFFSET.y);
                        spawn_flame_wall(ctx.commands, &LIFTOFF_WALL_SMALL, wall_pos, WallDir::Any);
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
                        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
                            sh.add(0.25);
                        }
                    }
                }
                st.fuel -= ctx.t;
                if st.fuel <= 0.0 {
                    stop_using_special(ctx.player, st);
                } else if st.frame >= 5 {
                    st.plume_timer -= ctx.t;
                    if st.plume_timer <= 0.0 {
                        st.plume_timer = 0.04;
                        let dir = ctx.player.facing;
                        emit_vfx(
                            &mut ctx.fb.vfx,
                            VfxEvent::RocketSmoke {
                                pos: ctx.pos + Vec2::new(-5.0 * dir, 5.0),
                            },
                        );
                        emit_vfx(
                            &mut ctx.fb.vfx,
                            VfxEvent::RocketSmoke {
                                pos: ctx.pos + Vec2::new(4.0 * dir, 5.0),
                            },
                        );
                    }
                }
            }
            Gadget::Laser => {
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 9 {
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                    }
                }
                if st.frame >= 9 {
                    st.laser_sfx_timer -= ctx.t;
                    if st.laser_sfx_timer <= 0.0 {
                        st.laser_sfx_timer = 0.14;
                        emit_sfx(&mut ctx.fb.sfx, Sfx::LaserBeam);
                    }
                    st.laser_speed += LASER_ACCEL * ctx.t;
                    let next_angle = st.laser_angle - st.laser_speed * ctx.t;
                    if st.laser_angle > LASER_END_ANGLE {
                        step_laser(ctx, st, next_angle);
                    }
                    if st.laser_angle <= LASER_END_ANGLE {
                        stop_using_special(ctx.player, st);
                    }
                }
            }
            Gadget::Balaclava => {
                if st.removing {
                    st.counter += ctx.t;
                    while st.counter >= SPECIAL_FRAME_RATE {
                        st.counter -= SPECIAL_FRAME_RATE;
                        st.frame += 1;
                        if st.frame >= 5 {
                            stop_using_special(ctx.player, st);
                            break;
                        }
                    }
                } else if ctx.player.using_special {
                    st.counter += ctx.t;
                    while st.counter >= SPECIAL_FRAME_RATE {
                        st.counter -= SPECIAL_FRAME_RATE;
                        st.frame += 1;
                        if st.frame == 5 {
                            st.forget_mooks_pending = true;
                            ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                            ctx.player.using_special = false;
                            ctx.player.special_thrown = false;
                            break;
                        }
                    }
                }
            }
            Gadget::TearGas => {
                // `DoubleBroSeven.cs:445-451`: unreachable with prefab max ammo 4,
                // kept for 1-to-1 parity when 5 ammo is held.
                st.counter += ctx.t;
                while st.counter >= SPECIAL_FRAME_RATE {
                    st.counter -= SPECIAL_FRAME_RATE;
                    st.frame += 1;
                    if st.frame == 4 && !st.teargas_thrown {
                        st.teargas_thrown = true;
                        let dir = ctx.player.facing;
                        let origin = ctx.pos
                            + Vec2::new(MARTINI_THROW_OFFSET.x * dir, MARTINI_THROW_OFFSET.y);
                        let image = ctx
                            .sprites
                            .alt_special
                            .clone()
                            .or_else(|| ctx.sprites.special.clone())
                            .unwrap_or_else(|| ctx.sprites.grenade.clone());
                        let tg_def = bro_defs::SpecialDef {
                            class: "GrenadeTearGas",
                            range: 64.0,
                            ..ctx.def.special
                        };
                        ctx.commands.spawn((
                            Grenade {
                                vel: Vec2::new(TEARGAS_THROW_VEL.x * dir, TEARGAS_THROW_VEL.y),
                                life: 1.4,
                                spin: dir * 12.0,
                                def: tg_def,
                                stuck: false,
                            },
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(16.0)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
                        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
                    }
                    if st.frame >= 8 {
                        stop_using_special(ctx.player, st);
                        break;
                    }
                }
            }
        }
    });
    true
}

/// Starts Bond's shared `BroBase` punch melee (`DoubleBroSeven` prefab `meleeType = 1`).
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    punch::start_punch(ctx, &punch::DEFAULT_PUNCH);
    true
}

/// Steps Bond's shared `BroBase` punch melee, cancelling on wall drag.
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    if ctx.player.wall_dir != 0
        && let Some(b) = ctx.fb.buffs.as_deref_mut()
        && b.punch.active
    {
        punch::cancel_punch(b);
    }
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
