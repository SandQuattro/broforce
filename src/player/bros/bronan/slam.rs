use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::ActiveSpecialBuffs;
use crate::player::bros::brade::{HERO_FADER, fader_trail};
use crate::player::bros::bro_caesar;
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::bros::{BroCtx, damage_ground_range};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{HEAD_HEIGHT, spawn_air_giant_wave};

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
fn start_slam(ctx: &mut BroCtx, params: &SlamParams) {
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
        let dashing = ctx.fb.buffs.as_deref().is_some_and(|b| b.sprint.active);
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
            cs.burst_time = bro_caesar::SPECIAL_BURST_TIME;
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
                b.bro_caesar.wind_up = bro_caesar::MINI_GUN_FIRE_DELAY;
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
        let (pos, strength) = (ctx.pos, 1.0);
        emit_vfx(&mut ctx.fb.vfx, VfxEvent::HotFlash { pos, strength });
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
        ctx.commands.spawn(fader_trail(
            ctx.sprites,
            (col, row),
            ctx.player.facing,
            ctx.pos,
            HERO_FADER,
        ));
    }

    if still_airborne {
        on_air(ctx);
    }
    true
}

/// Body sprite cell `(clamp(FL, 0, 8), 7)` for `BronanTheBrobarian.AnimateSpecial`.
pub(super) fn slam_cell(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (b.bronan.slam_frame.clamp(0, 8) as usize, 7)
}
