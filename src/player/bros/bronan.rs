//! **Bronan the Brobarian (`id = 17`)** — exact 1-to-1 parity module, plus
//! shared leap-slam (`start_slam`/`tick_slam`/`slam_cell`, used by Bro Caesar
//! `id = 44`) and uppercut/meteor-smash (`meleeType = 10`, used by Tank Bro
//! `id = 33`).
//!
//! Sources:
//! - `BronanTheBrobarian.cs:30-49` (`CalculateMovement`, `IsOverLadder`)
//! - `BronanTheBrobarian.cs:54-57` (`SetGunPosition`: `+3 px` gun X offset)
//! - `BronanTheBrobarian.cs:77-109` (`ApplyFallingGravity`, `Damage`, `Death`)
//! - `BronanTheBrobarian.cs:111-170` (`PressSpecial`, `CheckInput`, `Update`)
//! - `BronanTheBrobarian.cs:172-204` (`StartFiring`, `ReleaseFire`)
//! - `BronanTheBrobarian.cs:206-322` (`AnimateSpecial`, `Land`, `UseSpecial`,
//!   `CreateMinorGroundWave`)
//! - `BronanTheBrobarian.cs:324-466` (`UseFire`, `RunGun`, `ShowMaxCharge`,
//!   `SwingSwordGround`, `SwingSwordEnemies`, `FireWeapon`)
//! - `BronanTheBrobarian.cs:468-664` (`PerformUpperCut`, `AnimateBronanPunch`,
//!   `StartCustomMelee`, `AnimateCustomMelee`, `RunCustomMeleeMovement`,
//!   `MakeSmashBlast`)
//! - `Blade.cs:81-155` (`FireWeapon`, `TryHitWalls`, `DealDamageToGround`,
//!   `DeflectProjectiles` recharge)
//! - `BroBase.cs:822-844` (`AnimateMeleeCommon`), `:916-960`
//!   (`RunPunchMovement`), `:1247-1275` (`PerformSmashAttack`)
//! - `BronanAlternative.prefab` (`enemySwordDamage = 0`,
//!   `groundSwordDamage = 3`, `BulletShockWave`: `damage = 3`, `life = 0.11`,
//!   `maxPenetrations = 3`)
//!
//! Unreachable original code documented per C8:
//! - `BronanTheBrobarian.cs:15, 524`: `punchCount` is only read
//!   (`punchCount % 2 == 0`), never written, so `bronanPunchAnimationRow`
//!   stays Unity row 9 (repo row 8) and the grounded uppercut never alternates.
//! - `BronanTheBrobarian.cs:66-68`: empty `if (health > 0) {}` in `RunFiring`.
//! - `BronanTheBrobarian.cs:478-480`: empty `else if (!playMissSound) {}` in
//!   `PerformUpperCut`.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::terrain::standing_on_solid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::movement::frame_rect;
use super::super::weapons::spawn_primary_shot;
use super::super::{
    Action, ActiveSpecialBuffs, BODY_SIZE, BradeAfterimage, Player, SPRITE_OFFSET_Y, TERRAIN_HALF,
    Z_PLAYER,
};
use super::ground_wave::{ExplosionGroundWave, WaveKind, spawn_ground_wave};
use super::{
    BodyLook, BroCtx, GunLook, Motion, ShockWaveState, damage_ground_range, spawn_strike,
    strike_wall,
};

const HEAD_HEIGHT: f32 = 12.0;
const GUN_X_OFFSET: f32 = 3.0;
const GROUND_SWORD_DAMAGE: i32 = 3;
const DEFLECT_MAX_ENERGY: f32 = 0.45;
const DEFLECT_RECHARGE_RATE: f32 = 0.5;
const MELEE_FRAME_RATE: f32 = 0.025;

/// Leap-slam lifecycle shared with Bro Caesar (`BronanTheBrobarian.cs:111-297`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SlamPhase {
    #[default]
    Idle,
    Leaping,
    ReadyForBlast,
    Landing,
}

/// Configurable per-bro parameters for the shared leap-slam special
/// (`BronanTheBrobarian.cs:111-297`, `BroCeasar.cs:50-396`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SlamParams {
    pub ground_damage: i32,
    pub ground_radius: f32,
    pub launch: Vec2,
    pub blast_x: f32,
    pub air_waves: bool,
}

/// Bronan's leap-slam parameters (`BronanTheBrobarian.cs:119-145, 269`).
pub(crate) const BRONAN_SLAM: SlamParams = SlamParams {
    ground_damage: 20,
    ground_radius: 16.0,
    launch: Vec2::new(90.0, 210.0),
    blast_x: 0.0,
    air_waves: true,
};

/// Bro Caesar's leap-slam parameters (`BroCeasar.cs:220-243, 370`).
pub(crate) const CAESAR_SLAM: SlamParams = SlamParams {
    ground_damage: 20,
    ground_radius: 16.0,
    launch: Vec2::new(110.0, 230.0),
    blast_x: 140.0,
    air_waves: false,
};

/// Shared `meleeType = 10` state (grounded uppercut + airborne meteor smash).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SmashState {
    pub active: bool,
    pub smashing: bool,
    pub frame: i32,
    pub counter: f32,
    pub hit: bool,
    pub followup: bool,
    pub blasted: bool,
    pub target_x: Option<f32>,
}

/// Configurable per-bro parameters for the shared uppercut / meteor-smash melee.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SmashParams {
    pub uppercut_add: Vec2,
    pub landing_half: Vec2,
    pub wave_range: f32,
}

/// Bronan's `meleeType = 10` parameters (`BronanTheBrobarian.cs:474, 652-661`).
pub(crate) const BRONAN_SMASH: SmashParams = SmashParams {
    uppercut_add: Vec2::new(10.0, 750.0),
    landing_half: Vec2::new(64.0, 20.0),
    wave_range: 80.0,
};

/// Per-bro runtime state for Bronan (`id = 17`) and shared slam/smash helpers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BronanState {
    pub charging: bool,
    pub hold_time: f32,
    pub gun_frame: i32,
    pub gun_counter: f32,
    pub has_shown_max_charge: bool,
    pub release_hop_pending: bool,
    pub deflect_energy: f32,
    pub slam: SlamPhase,
    pub slam_frame: i32,
    pub slam_counter: f32,
    pub slam_facing: f32,
    pub stamp_delay: f32,
    pub smash: SmashState,
}

fn spawn_air_giant_wave(
    commands: &mut Commands,
    origin: Vec2,
    range: f32,
    left: bool,
    right: bool,
) -> Entity {
    let e = spawn_ground_wave(commands, WaveKind::Giant, origin, range, left, right);
    commands.queue(move |world: &mut World| {
        if let Some(mut w) = world.get_mut::<ExplosionGroundWave>(e) {
            w.create_air_waves = true;
        }
    });
    e
}

/// Passive per-frame tick (`BronanTheBrobarian.cs:169-179, 94-102`).
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if b.bronan.stamp_delay > 0.0 {
        b.bronan.stamp_delay = (b.bronan.stamp_delay - ctx.t).max(0.0);
    }
    if b.bronan.slam == SlamPhase::Idle {
        b.bronan.deflect_energy =
            (b.bronan.deflect_energy + ctx.t * DEFLECT_RECHARGE_RATE).min(DEFLECT_MAX_ENERGY);
    } else {
        // `IsOverLadder` returns false while `usingSpecial`.
        ctx.player.on_ladder = false;
        // `Damage`: immune while `usingSpecial` (`BronanTheBrobarian.cs:94-102`).
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.05);
        }
    }
}

/// Locks player movement/actions during `stampDelay`, leap-slam, or custom melee.
pub(crate) fn input_locked(b: &ActiveSpecialBuffs) -> bool {
    b.bronan.stamp_delay > 0.0 || b.bronan.slam != SlamPhase::Idle || b.bronan.smash.active
}

/// Gravity/velocity hook for Bronan's slam (`0.5×` gravity until ready) and
/// custom melee (`smash_movement`).
pub(crate) fn run_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let slam = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| b.bronan.slam)
        .unwrap_or(SlamPhase::Idle);
    match slam {
        SlamPhase::Leaping => Motion {
            gravity: 0.5,
            max_fall: 1.0,
        },
        SlamPhase::ReadyForBlast => Motion::default(),
        SlamPhase::Landing => {
            ctx.player.vel.x *= (1.0 - ctx.t * 12.0).max(0.0);
            Motion::default()
        }
        SlamPhase::Idle => smash_movement(ctx, run_speed),
    }
}

/// `BronanTheBrobarian.StartFiring` / `ReleaseFire` / `RunGun` / `FireWeapon`
/// (`BronanTheBrobarian.cs:172-204, 324-466`).
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    let (slam_idle, smash_active, stamp_ready) = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.bronan.slam == SlamPhase::Idle,
                b.bronan.smash.active,
                b.bronan.stamp_delay <= 0.0,
            )
        })
        .unwrap_or((true, false, true));

    let can_fire = ctx.player.wall_dir == 0
        && !ctx.player.using_special
        && slam_idle
        && !smash_active
        && stamp_ready;
    let fire = can_fire && ctx.input.fire_held;

    let mut do_fire_hold: Option<f32> = None;
    let mut show_max = false;
    let mut apply_release_hop = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let br = &mut b.bronan;

        if fire && (!ctx.player.was_fire || ctx.input.fire_just_pressed) {
            br.hold_time = 0.0;
            br.has_shown_max_charge = false;
            br.charging = true;
            br.release_hop_pending = false;
            if br.gun_frame < 4 {
                br.gun_frame = 17;
                br.gun_counter = 0.0;
            }
        }

        if !fire && ctx.player.was_fire && can_fire && ctx.player.grounded {
            if br.gun_frame >= 4 {
                br.release_hop_pending = true;
            } else {
                apply_release_hop = true;
            }
        }

        if slam_idle && !ctx.player.using_special && !smash_active {
            if br.gun_frame <= 0 {
                br.gun_counter = 0.0;
                br.charging = false;
            } else {
                br.gun_counter += ctx.t;
                if br.gun_counter > 0.033 {
                    let step = if br.hold_time < 0.6 {
                        0.0333
                    } else if br.hold_time < 1.6 {
                        0.0252
                    } else {
                        0.0121
                    };
                    br.gun_counter -= step;
                    br.gun_frame -= 1;
                    if br.gun_frame >= 15 {
                        br.gun_counter -= 0.05;
                    }
                    if br.gun_frame == 4 && fire {
                        br.hold_time += ctx.player.frame_rate * 5.0;
                        br.gun_frame += 5;
                        if br.hold_time >= 4.5 && !br.has_shown_max_charge {
                            br.has_shown_max_charge = true;
                            show_max = true;
                        }
                    }
                    if (4..=15).contains(&br.gun_frame) && !fire {
                        do_fire_hold = Some(br.hold_time);
                        br.gun_frame = 4;
                        br.charging = false;
                        br.hold_time = 0.0;
                        br.has_shown_max_charge = false;
                        if br.release_hop_pending {
                            br.release_hop_pending = false;
                            apply_release_hop = true;
                        }
                    }
                    if br.gun_frame <= 0 {
                        br.gun_frame = 0;
                        br.gun_counter = 0.0;
                        br.charging = false;
                    }
                }
            }
        }
    }

    if show_max {
        emit_sfx(&mut ctx.fb.sfx, Sfx::BrobocopChargeReady);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(0.0, 19.0),
            },
        );
    }

    if let Some(hold_time) = do_fire_hold {
        fire_weapon(ctx, hold_time);
    }

    if apply_release_hop {
        // `BronanTheBrobarian.cs:190-198`: `yI = 95f; xIBlast += dir * 20f;`
        // Applied after `fire_weapon` so `xIBlast` never contaminates the
        // `BulletShockWave` base `xI` term.
        ctx.player.vel.y = 95.0;
        ctx.player.vel.x += ctx.player.facing * 20.0;
        ctx.player.grounded = false;
    }

    ctx.player.was_fire = fire;
    true
}

fn fire_weapon(ctx: &mut BroCtx, hold_time: f32) {
    let dir = ctx.player.facing;
    let mash = (hold_time * 3.0).floor().max(0.0) as i32;
    let speed_factor = if hold_time > 2.0 {
        1.0
    } else if hold_time > 0.6 {
        2.0 / 3.0
    } else {
        1.0 / 3.0
    };

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.deflect_timer = b.deflect_timer.max(b.bronan.deflect_energy);
        b.bronan.deflect_energy = 0.0;
    }

    // `Blade.TryHitWalls` (`Blade.cs:109-132`): dual horizontal raycasts 19 px
    // ahead (`groundSwordDamage = 3`). If wall hit, `SwingSwordGround` deals
    // 3 dmg in radius 8 (`BronanTheBrobarian.cs:405-417`); otherwise
    // `SwingSwordEnemies` does nothing (`enemySwordDamage = 0`).
    let hit_wall = [12.0_f32, 17.0_f32].into_iter().any(|y_off| {
        strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(3.0 * dir, y_off),
            ctx.pos + Vec2::new(22.0 * dir, y_off),
            GROUND_SWORD_DAMAGE,
        )
    });
    if hit_wall {
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.15);
        }
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(15.0 * dir, 12.0),
            },
        );
        spawn_strike(
            ctx.commands,
            "bronan_ground_swing",
            ctx.pos + Vec2::new(0.0, 8.0),
            Vec2::new(8.0, 8.0),
            3,
            8,
            Vec2::new(dir * 820.0, 360.0),
        );
    }

    let mut pdef = ctx.def.projectile;
    pdef.damage += (mash * mash * 3).clamp(0, 30);
    if hold_time > 4.0 {
        pdef.life += 0.075;
    }
    if hold_time > 6.0 {
        pdef.life += 0.075;
    }
    let spawn_pos = Vec2::new(ctx.pos.x + 15.0 * dir, ctx.pos.y + 14.0);
    let wave_vel = Vec2::new(ctx.player.vel.x + 250.0 * speed_factor * dir, 0.0);
    let pierce = pdef.max_penetrations.max(1) as i32;
    let shot = spawn_primary_shot(
        ctx.commands,
        spawn_pos,
        wave_vel,
        pdef,
        pierce,
        ctx.sprites.projectile.clone(),
        Color::WHITE,
        dir < 0.0,
    );
    ctx.commands.entity(shot).insert(ShockWaveState {
        full_life: pdef.life,
        last_pierce: pierce,
    });

    if hold_time > 6.0 {
        spawn_air_giant_wave(
            ctx.commands,
            Vec2::new(spawn_pos.x - 12.0 * dir, ctx.pos.y + 6.5 + HEAD_HEIGHT),
            72.0,
            dir < 0.0,
            dir > 0.0,
        );
        emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    }

    emit_sfx(&mut ctx.fb.sfx, Sfx::SwordSlash);

    if mash > 2 {
        let stun_range = 48.0 + ((mash - 2).clamp(0, 11) * 8) as f32;
        spawn_ground_wave(
            ctx.commands,
            WaveKind::Stun,
            Vec2::new(ctx.pos.x - 6.0 * dir, ctx.pos.y + HEAD_HEIGHT),
            stun_range,
            dir < 0.0,
            dir > 0.0,
        );
    }
    if mash > 5
        && let Some(sh) = ctx.fb.shake.as_deref_mut()
    {
        sh.add(0.4);
    }
}

struct SlamSlot<'a> {
    slam: &'a mut SlamPhase,
    frame: &'a mut i32,
    counter: &'a mut f32,
    stamp_delay: &'a mut f32,
    gun_frame: &'a mut i32,
}

fn slam_slot(id: usize, b: &mut ActiveSpecialBuffs) -> SlamSlot<'_> {
    if id == 44 {
        SlamSlot {
            slam: &mut b.bro_caesar.slam,
            frame: &mut b.bro_caesar.slam_frame,
            counter: &mut b.bro_caesar.slam_counter,
            stamp_delay: &mut b.bro_caesar.stamp_delay,
            gun_frame: &mut b.bro_caesar.gun_frame,
        }
    } else {
        SlamSlot {
            slam: &mut b.bronan.slam,
            frame: &mut b.bronan.slam_frame,
            counter: &mut b.bronan.slam_counter,
            stamp_delay: &mut b.bronan.stamp_delay,
            gun_frame: &mut b.bronan.gun_frame,
        }
    }
}

/// Begins the shared leap-slam special (`BronanTheBrobarian.cs:111-157`,
/// `BroCeasar.cs:213-253`).
pub(crate) fn start_slam(ctx: &mut BroCtx, params: &SlamParams) {
    let can_start = ctx.player.special_ammo > 0
        && ctx.fb.buffs.as_deref().is_some_and(|b| {
            if ctx.def.id == 44 {
                b.bro_caesar.slam == SlamPhase::Idle && !b.rambro_knife_active
            } else {
                b.bronan.slam == SlamPhase::Idle && !b.bronan.smash.active
            }
        });
    if !can_start {
        ctx.player.using_special = false;
        return;
    }

    damage_ground_range(
        ctx.commands,
        ctx.grid,
        ctx.fb,
        ctx.pos,
        params.ground_radius,
        params.ground_damage,
    );
    spawn_ground_wave(ctx.commands, WaveKind::Poof, ctx.pos, 2.0, true, true);
    emit_sfx(&mut ctx.fb.sfx, Sfx::Jump);

    let dir = ctx.player.facing;
    ctx.player.on_ladder = false;
    if params.blast_x != 0.0 {
        ctx.player.vel.y = params.launch.y;
        ctx.player.vel.x = dir * (params.launch.x + params.blast_x);
    } else {
        let dashing = ctx.player.vel.x.abs() > ctx.def.speed * 0.5;
        if dashing {
            ctx.player.vel.y = 280.0;
            ctx.player.vel.x = dir * 200.0;
        } else {
            ctx.player.vel.y = params.launch.y;
            ctx.player.vel.x = dir * params.launch.x;
        }
    }
    ctx.player.grounded = false;
    ctx.player.using_special = true;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        if ctx.def.id == 44 {
            let cs = &mut b.bro_caesar;
            cs.slam = SlamPhase::Leaping;
            cs.slam_frame = 0;
            cs.slam_counter = 0.0;
            cs.burst_time = super::bro_caesar::SPECIAL_BURST_TIME;
            cs.recoil = 1.0;
            cs.fire_counter = 0.0;
            cs.wind_up = 0.0;
            cs.x_blast = dir * params.blast_x;
            cs.applied_x_blast = cs.x_blast;
        } else {
            b.bronan.slam = SlamPhase::Leaping;
            b.bronan.slam_frame = 0;
            b.bronan.slam_counter = 0.0;
            b.bronan.slam_facing = dir;
            b.bronan.charging = false;
            b.bronan.hold_time = 0.0;
            b.bronan.release_hop_pending = false;
        }
    }
}

/// Advances the shared leap-slam animation and landing shockwave
/// (`BronanTheBrobarian.cs:206-297`, `BroCeasar.cs:50-112, 369-396`).
/// Calls `on_air(ctx)` each airborne tick (used by Bro Caesar's mid-air
/// minigun fire). Returns `true` when slam is active or just launched.
pub(crate) fn tick_slam(ctx: &mut BroCtx, params: &SlamParams, on_air: fn(&mut BroCtx)) -> bool {
    let phase = ctx
        .fb
        .buffs
        .as_deref()
        .map(|b| {
            if ctx.def.id == 44 {
                b.bro_caesar.slam
            } else {
                b.bronan.slam
            }
        })
        .unwrap_or(SlamPhase::Idle);

    if phase == SlamPhase::Idle {
        if ctx.player.using_special {
            start_slam(ctx, params);
            return true;
        }
        return false;
    }

    // `Land()` (`BronanTheBrobarian.cs:256-297`, `BroCeasar.cs:100-112, 369-396`)
    if phase == SlamPhase::ReadyForBlast && ctx.player.grounded {
        let dir = ctx.player.facing;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            let slot = slam_slot(ctx.def.id, b);
            *slot.slam = SlamPhase::Landing;
            *slot.frame = 3;
            *slot.counter = 0.0;
            *slot.stamp_delay = 0.4;
            if ctx.def.id == 44 {
                b.bro_caesar.x_blast = 0.0;
                b.bro_caesar.applied_x_blast = 0.0;
                b.bro_caesar.burst_time = 0.0;
                b.bro_caesar.recoil = 1.0;
                b.bro_caesar.wind_up = super::bro_caesar::MINI_GUN_FIRE_DELAY;
            }
        }
        let head_h = if ctx.def.id == 44 { 15.0 } else { HEAD_HEIGHT };
        let origin = Vec2::new(ctx.pos.x - 12.0 * dir, ctx.pos.y + head_h);
        if params.air_waves {
            spawn_air_giant_wave(ctx.commands, origin, 144.0, dir < 0.0, dir > 0.0);
        } else {
            spawn_ground_wave(
                ctx.commands,
                WaveKind::Giant,
                origin,
                144.0,
                dir < 0.0,
                dir > 0.0,
            );
        }
        if let Some(fl) = ctx.fb.flash.as_deref_mut() {
            fl.timer = fl.timer.max(0.18);
        }
        ctx.player.special_ammo = ctx.player.special_ammo.saturating_sub(1);
        emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
        if let Some(sh) = ctx.fb.shake.as_deref_mut() {
            sh.add(0.4);
        }
        ctx.player.vel = Vec2::new(0.0, 50.0);
        ctx.player.grounded = false;
        return true;
    }

    let mut spawn_trail: Option<(usize, usize)> = None;
    let mut still_airborne = false;

    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        let is_caesar = ctx.def.id == 44;
        let slot = slam_slot(ctx.def.id, b);
        *slot.counter += ctx.t;
        loop {
            let step = if *slot.frame == 0 {
                0.18
            } else if is_caesar && *slot.frame == 3 {
                0.1
            } else {
                0.034
            };
            if *slot.counter < step {
                break;
            }
            *slot.counter -= step;
            *slot.frame += 1;
            if *slot.frame > 0 {
                spawn_trail = Some(((*slot.frame).clamp(0, 8) as usize, 7));
            }
            if *slot.frame == 2 && *slot.slam == SlamPhase::Leaping {
                *slot.slam = SlamPhase::ReadyForBlast;
            }
            if *slot.slam == SlamPhase::ReadyForBlast && *slot.frame > 2 {
                *slot.frame = 2;
                break;
            }
            if *slot.slam == SlamPhase::Landing {
                if *slot.frame == 8 {
                    *slot.counter -= 0.15;
                }
                if *slot.frame >= 10 {
                    *slot.slam = SlamPhase::Idle;
                    *slot.frame = 0;
                    *slot.counter = 0.0;
                    *slot.stamp_delay = 0.0;
                    *slot.gun_frame = 0;
                    ctx.player.using_special = false;
                    ctx.player.frame = 0;
                    break;
                }
            }
        }
        still_airborne = matches!(*slot.slam, SlamPhase::Leaping | SlamPhase::ReadyForBlast);
    }

    if let Some((col, row)) = spawn_trail {
        ctx.commands.spawn((
            BradeAfterimage {
                timer: 0.14,
                max_time: 0.14,
            },
            Sprite {
                image: ctx.sprites.body.clone(),
                rect: Some(frame_rect(col, row)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                color: Color::srgba(1.0, 0.92, 0.72, 0.45),
                flip_x: ctx.player.facing < 0.0,
                ..default()
            },
            Transform::from_xyz(ctx.pos.x, ctx.pos.y + SPRITE_OFFSET_Y, Z_PLAYER - 0.5),
        ));
    }

    if still_airborne {
        on_air(ctx);
    }
    true
}

/// Body sprite cell `(clamp(FL, 0, 8), 7)` for `BronanTheBrobarian.AnimateSpecial`.
pub(crate) fn slam_cell(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (b.bronan.slam_frame.clamp(0, 8) as usize, 7)
}

fn find_smash_target_x(ctx: &BroCtx) -> Option<f32> {
    let dir = ctx.player.facing;
    let strikes = ctx.fb.strikes.as_deref()?;
    let range_x = 24.0;
    let range_y = 128.0;
    let search_cx = ctx.pos.x + range_x * dir - 6.0;
    let search_cy = ctx.pos.y - range_y;
    strikes.enemies.iter().find_map(|&(_, feet)| {
        if (feet.x - search_cx).abs() <= range_x && (feet.y - search_cy).abs() <= range_y {
            let dx = (feet.x - ctx.pos.x).abs();
            let dy = (feet.y - ctx.pos.y).abs();
            if dx * 1.5 < dy && feet.y < ctx.pos.y {
                return Some(feet.x);
            }
        }
        None
    })
}

fn smash_slot(id: usize, b: &ActiveSpecialBuffs) -> &SmashState {
    if id == 33 {
        &b.tank_bro.smash
    } else {
        &b.bronan.smash
    }
}

fn smash_slot_mut(id: usize, b: &mut ActiveSpecialBuffs) -> &mut SmashState {
    if id == 33 {
        &mut b.tank_bro.smash
    } else {
        &mut b.bronan.smash
    }
}

/// Begins the shared `meleeType = 10` uppercut / airborne meteor smash
/// (`BronanTheBrobarian.cs:518-561`, `TankBro.cs:261-298`).
pub(crate) fn start_smash(ctx: &mut BroCtx) {
    let on_ground = ctx.player.grounded
        || (ctx.player.vel.y <= 0.0 && standing_on_solid(ctx.grid, ctx.pos, TERRAIN_HALF.x));
    // `TankBro.cs:273` punches in place on a ladder, Bronan jumps off it.
    let smashing = !on_ground && !(ctx.def.id == 33 && ctx.player.on_ladder);
    if smashing {
        ctx.player.on_ladder = false;
    }
    let target_x = if smashing {
        find_smash_target_x(ctx)
    } else {
        None
    };
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if ctx.def.id == 17 && (b.bronan.slam != SlamPhase::Idle || b.bronan.stamp_delay > 0.0) {
        return;
    }
    let sm = smash_slot_mut(ctx.def.id, b);
    if sm.active && !sm.smashing && sm.frame <= 4 {
        sm.followup = true;
        return;
    }
    *sm = SmashState {
        active: true,
        smashing,
        frame: 0,
        counter: -0.05,
        hit: false,
        followup: false,
        blasted: false,
        target_x,
    };
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
}

/// Movement and gravity override for the shared uppercut / airborne meteor smash
/// (`BronanTheBrobarian.cs:588-649`, `BroBase.cs:916-960`).
pub(crate) fn smash_movement(ctx: &mut BroCtx, run_speed: f32) -> Motion {
    let Some(b) = ctx.fb.buffs.as_deref() else {
        return Motion::default();
    };
    let sm = smash_slot(ctx.def.id, b);
    if !sm.active {
        return Motion::default();
    }
    if !sm.smashing {
        // Ground uppercut (`RunPunchMovement`): brief windup stop then grounded.
        if sm.frame < 2 || sm.frame > 4 {
            ctx.player.vel.x = 0.0;
        }
        return Motion::default();
    }
    if let Some(tx) = sm.target_x {
        let max_vx = run_speed * 1.7;
        ctx.player.vel.x = ((tx - ctx.pos.x) / 0.1).clamp(-max_vx, max_vx);
    } else {
        ctx.player.vel.x *= (1.0 - ctx.t * 6.0).max(0.0);
    }
    if sm.frame > 2 && !ctx.player.grounded {
        // `ApplyFallingGravity()` + extra `yI -= 1100*t` with `maxFallSpeed * 1.3`.
        Motion {
            gravity: 2.0,
            max_fall: 1.3,
        }
    } else {
        Motion::default()
    }
}

/// Advances the shared uppercut / airborne meteor smash (`BronanTheBrobarian.cs:468-664`).
pub(crate) fn tick_smash(ctx: &mut BroCtx, params: &SmashParams) {
    let dir = ctx.player.facing;

    // Consume any enemy hits reported by our uppercut or air-smash StrikeBoxes.
    let mut struck_unit = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        let before = sh.hits.len();
        sh.hits
            .retain(|h| h.tag != "bronan_uppercut" && h.tag != "bronan_air_smash");
        struck_unit = sh.hits.len() < before;
    }
    if struck_unit {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            smash_slot_mut(ctx.def.id, b).hit = true;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(8.0 * dir, 8.0),
            },
        );
    }

    let (do_uppercut, do_air_smash, do_landing_blast) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        let sm = smash_slot_mut(ctx.def.id, b);
        if !sm.active {
            return;
        }
        if ctx.input.melee_just_pressed && !sm.smashing && sm.frame <= 4 {
            sm.followup = true;
        }

        sm.counter += ctx.t;
        while sm.counter >= MELEE_FRAME_RATE {
            sm.counter -= MELEE_FRAME_RATE;
            sm.frame += 1;
            if sm.frame == 1 {
                sm.counter -= 0.0334;
            }
            if !sm.smashing {
                if sm.frame == 4 {
                    sm.counter = -0.066;
                }
                if sm.frame == 6 && sm.followup {
                    sm.frame = 1;
                    sm.counter -= 0.08;
                    sm.followup = false;
                    sm.hit = false;
                    break;
                }
                if sm.frame >= 7 {
                    *sm = SmashState::default();
                    break;
                }
            } else {
                if sm.frame == 4 {
                    sm.counter -= 0.3;
                }
                if ctx.input.melee_held && sm.frame > 4 && !ctx.player.grounded {
                    sm.frame = 4;
                    break;
                }
                if sm.frame >= 7 {
                    *sm = SmashState::default();
                    break;
                }
            }
        }

        if !sm.active {
            return;
        }

        if !sm.smashing {
            let upper = (3..=5).contains(&sm.frame) && !sm.hit;
            (upper, false, false)
        } else {
            let mid_air = sm.frame == 4 && !sm.hit && !ctx.player.grounded && !ctx.player.on_ladder;
            let mut land_blast = false;
            if ctx.player.grounded {
                if sm.frame < 5 {
                    sm.frame = 5;
                    sm.counter = 0.0;
                }
                if !sm.blasted {
                    sm.blasted = true;
                    sm.counter = -0.2;
                    land_blast = true;
                }
            }
            (false, mid_air, land_blast)
        }
    };

    if do_uppercut {
        spawn_strike(
            ctx.commands,
            "bronan_uppercut",
            ctx.pos + Vec2::new(8.0 * dir, 8.0),
            Vec2::new(6.0, 12.0),
            4,
            1,
            Vec2::new(
                ctx.player.vel.x + params.uppercut_add.x * dir,
                ctx.player.vel.y + params.uppercut_add.y,
            ),
        );
        let hit_terrain = strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(-4.0 * dir, 6.0),
            ctx.pos + Vec2::new(16.0 * dir, 6.0),
            3,
        ) || (ctx.def.id == 33
            && strike_wall(
                ctx.commands,
                ctx.grid,
                ctx.fb,
                ctx.pos + Vec2::new(-4.0 * dir, 12.0),
                ctx.pos + Vec2::new(16.0 * dir, 12.0),
                3,
            ));
        if hit_terrain && let Some(b) = ctx.fb.buffs.as_deref_mut() {
            smash_slot_mut(ctx.def.id, b).hit = true;
        }
    }

    if do_air_smash {
        spawn_strike(
            ctx.commands,
            "bronan_air_smash",
            ctx.pos + Vec2::new(8.0 * dir, 8.0),
            Vec2::new(8.0, 16.0),
            10,
            1,
            Vec2::new(20.0 * dir, 50.0),
        );
        if strike_wall(
            ctx.commands,
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(-4.0 * dir, 6.0),
            ctx.pos + Vec2::new(16.0 * dir, 6.0),
            3,
        ) && let Some(b) = ctx.fb.buffs.as_deref_mut()
        {
            smash_slot_mut(ctx.def.id, b).hit = true;
        }
    }

    if do_landing_blast {
        if let Some(life) = ctx.life.as_deref_mut() {
            life.invuln = life.invuln.max(0.2);
        }
        make_smash_blast(ctx, params);
    }
}

fn make_smash_blast(ctx: &mut BroCtx, params: &SmashParams) {
    spawn_strike(
        ctx.commands,
        "bronan_smash_blast",
        ctx.pos + Vec2::new(0.0, 8.0),
        params.landing_half,
        10,
        16,
        Vec2::new(300.0, 240.0),
    );
    damage_ground_range(ctx.commands, ctx.grid, ctx.fb, ctx.pos, 25.0, 15);
    spawn_ground_wave(
        ctx.commands,
        WaveKind::Poof,
        ctx.pos + Vec2::new(0.0, 1.0),
        params.wave_range,
        true,
        true,
    );
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::WhitePop { pos: ctx.pos });
    emit_vfx(&mut ctx.fb.vfx, VfxEvent::DistortionRing { pos: ctx.pos });
    emit_sfx(&mut ctx.fb.sfx, Sfx::Explosion);
    if let Some(sh) = ctx.fb.shake.as_deref_mut() {
        sh.add(0.3);
    }
}

/// Body sprite cell `(24 + clamp(FL, 0, 8), 8 | 10)` for `meleeType = 10`.
pub(crate) fn smash_cell(sm: &SmashState) -> (usize, usize) {
    let col = (24 + sm.frame.clamp(0, 8) as usize).min(31);
    let row = if sm.smashing { 10 } else { 8 };
    (col, row)
}

/// Body sprite override for Bronan (`id = 17`).
pub(crate) fn body_look(b: &ActiveSpecialBuffs) -> Option<BodyLook> {
    if b.bronan.smash.active {
        Some(BodyLook {
            sheet: None,
            cell: smash_cell(&b.bronan.smash),
        })
    } else if b.bronan.slam != SlamPhase::Idle {
        Some(BodyLook {
            sheet: None,
            cell: slam_cell(b),
        })
    } else {
        None
    }
}

/// Gun sprite override for Bronan (`id = 17`): hides sword during melee/slam/
/// ladder/wall, otherwise renders `17_gun.rgba` frames `0..=17` at `+3 px` X
/// (`BronanTheBrobarian.cs:54-57, 324-396`).
pub(crate) fn gun_look(b: &ActiveSpecialBuffs, player: &Player) -> GunLook {
    let hidden = b.bronan.smash.active
        || b.bronan.slam != SlamPhase::Idle
        || player.using_special
        || player.on_ladder
        || player.wall_dir != 0;
    let cell = if b.bronan.gun_frame > 0 {
        (b.bronan.gun_frame.clamp(0, 17) as usize, 0)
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

/// Clears Bronan's special/melee state on death (`BronanTheBrobarian.cs:104-109`).
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    ctx.player.using_special = false;
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.bronan = BronanState::default();
    }
}
