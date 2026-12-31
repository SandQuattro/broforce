use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::bros::{
    BroCtx, Motion, blow_doodads, damage_ground_range, spawn_strike, strike_wall,
};
use crate::player::{ActiveSpecialBuffs, TERRAIN_HALF};
use crate::terrain::standing_on_solid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::SlamPhase;

const MELEE_FRAME_RATE: f32 = 0.025;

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
        blow_doodads(ctx.fb, ctx.pos + Vec2::X * dir * 4.0);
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
            ctx.grid,
            ctx.fb,
            ctx.pos + Vec2::new(-4.0 * dir, 6.0),
            ctx.pos + Vec2::new(16.0 * dir, 6.0),
            3,
        ) || (ctx.def.id == 33
            && strike_wall(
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
        blow_doodads(ctx.fb, ctx.pos + Vec2::new(8.0 * dir, 8.0));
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
    damage_ground_range(ctx.grid, ctx.fb, ctx.pos, 25.0, 15);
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
