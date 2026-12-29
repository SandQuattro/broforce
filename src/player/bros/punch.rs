//! Shared `BroBase` punch melee (`BroBase.cs:870-1152`) used by punching bros
//! (standard punch and jetpack punch).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::ActiveSpecialBuffs;
use super::{BroCtx, blow_doodads, spawn_strike, strike_wall};

const PUNCH_FRAME_RATE: f32 = 0.025;
const PUNCH_TARGET_RANGE: f32 = 56.0;
const PUNCH_TARGET_VERT: f32 = 20.0;

/// Per-bro runtime state for the shared `BroBase` punch animation and combo.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PunchState {
    pub active: bool,
    pub frame: i32,
    pub counter: f32,
    pub hit: bool,
    pub followup: bool,
    pub jumping: bool,
    pub dashing: bool,
    pub target_x: Option<f32>,
    pub flame_counter: f32,
    pub jet_blast_x: f32,
}

/// Configurable parameters for a bro's punch attack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PunchParams {
    pub damage: i32,
    pub force: Vec2,
    pub jetpack: bool,
    /// Forward/vertical offset of `Map.DamageDoodads` (`(13, 8)` in `BroBase`, `(8, 0)` in `TheBrolander`).
    pub blow_offset: Vec2,
}

/// Default `BroBase.PerformPunchAttack` parameters (`damage = 4`, `force = (250, 250)`).
pub const DEFAULT_PUNCH: PunchParams = PunchParams {
    damage: 4,
    force: Vec2::new(250.0, 250.0),
    jetpack: false,
    blow_offset: Vec2::new(13.0, 8.0),
};

fn find_nearest_target_x(ctx: &BroCtx) -> Option<f32> {
    let dir = ctx.player.facing;
    let strikes = ctx.fb.strikes.as_deref()?;
    strikes
        .enemies
        .iter()
        .filter_map(|&(_, feet)| {
            let dx = (feet.x - ctx.pos.x) * dir;
            let dy = (feet.y - ctx.pos.y).abs();
            if (0.0..=PUNCH_TARGET_RANGE).contains(&dx) && dy <= PUNCH_TARGET_VERT {
                Some((dx, feet.x))
            } else {
                None
            }
        })
        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(_, x)| x)
}

/// Begins a new punch or queues a follow-up combo press after FL4 (`BroBase.StartPunch`).
pub(crate) fn start_punch(ctx: &mut BroCtx, params: &PunchParams) {
    let target_x = find_nearest_target_x(ctx);
    let grounded = ctx.player.grounded;
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.punch.active {
        b.punch = PunchState {
            active: true,
            frame: 0,
            counter: -0.05,
            hit: false,
            followup: false,
            jumping: !grounded,
            dashing: grounded,
            target_x,
            flame_counter: 0.0,
            jet_blast_x: 0.0,
        };
        if params.jetpack {
            emit_sfx(&mut ctx.fb.sfx, Sfx::Jetpack);
        }
    } else if b.punch.frame >= 4 {
        b.punch.followup = true;
    }
}

/// Consumes any enemy hit reported by the previous frame's `"punch"` StrikeBox
/// and applies hit VFX/SFX plus `JetpackPunch` upward/backward recoil
/// (`BroBase.PerformPunchAttack`, `BroBase.cs:1066-1081`).
pub(crate) fn consume_punch_hit(ctx: &mut BroCtx, params: &PunchParams) {
    let dir = ctx.player.facing;
    let mut struck_unit = false;
    if let Some(sh) = ctx.fb.strikes.as_deref_mut() {
        let before = sh.hits.len();
        sh.hits.retain(|h| h.tag != "punch");
        struck_unit = sh.hits.len() < before;
    }
    if struck_unit {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.punch.hit = true;
            b.punch.target_x = None;
            if params.jetpack {
                b.punch.jet_blast_x = -90.0 * dir;
            }
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: ctx.pos + Vec2::new(dir * 12.0, 12.0),
            },
        );
        if params.jetpack {
            ctx.player.vel.y += 80.0;
            ctx.player.grounded = false;
            if let Some(shake) = ctx.fb.shake.as_deref_mut() {
                shake.add(0.3);
            }
        }
    }
}

/// Steps the punch: spawns the FL3 strike box and wall hit.
pub(crate) fn tick_punch(ctx: &mut BroCtx, params: &PunchParams) {
    if advance_punch(ctx, params) {
        strike(ctx, params);
    }
}

/// Advances the punch frame clock, holds (FL1 +0.0334, FL3 +0.0334, FL5 +0.1002),
/// and handles follow-up restart at FL1. `true`: the punch strikes now.
pub(crate) fn advance_punch(ctx: &mut BroCtx, params: &PunchParams) -> bool {
    let dir = ctx.player.facing;

    // Consume any enemy hit reported by the previous frame's `"punch"` StrikeBox.
    consume_punch_hit(ctx, params);

    let next_target = find_nearest_target_x(ctx);
    let (should_strike, emit_jet_flame) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return false;
        };
        if !b.punch.active {
            return false;
        }
        let mut strike = false;
        b.punch.counter += ctx.t;
        while b.punch.counter >= PUNCH_FRAME_RATE {
            b.punch.counter -= PUNCH_FRAME_RATE;
            b.punch.frame += 1;
            match b.punch.frame {
                1 => {
                    b.punch.counter -= 0.0334;
                }
                3 => {
                    b.punch.counter -= 0.0334;
                    if !b.punch.hit {
                        strike = true;
                    }
                }
                4 => {
                    if params.jetpack && !b.punch.hit {
                        strike = true;
                    }
                }
                5 => {
                    b.punch.counter -= 0.1002;
                    if params.jetpack && !b.punch.hit {
                        strike = true;
                    }
                }
                6 => {
                    if b.punch.followup {
                        b.punch.frame = 1;
                        b.punch.counter -= 0.08;
                        b.punch.followup = false;
                        b.punch.hit = false;
                        b.punch.target_x = next_target;
                        break;
                    }
                }
                f if f >= 7 => {
                    cancel_punch(b);
                    break;
                }
                _ => {}
            }
        }
        let mut flame = false;
        if params.jetpack
            && b.punch.active
            && b.punch.frame > 1
            && b.punch.frame < 5
            && !b.punch.hit
        {
            b.punch.jet_blast_x = 200.0 * dir;
            b.punch.flame_counter += ctx.t;
            if b.punch.flame_counter > 0.0225 {
                b.punch.flame_counter -= 0.025;
                flame = true;
            }
        }
        (strike, flame)
    };

    if emit_jet_flame {
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::FlamePuff {
                pos: ctx.pos + Vec2::new(-dir * 8.0, 8.0),
            },
        );
    }

    should_strike
}

/// `BroBase.PerformPunchAttack`.
pub(crate) fn strike(ctx: &mut BroCtx, params: &PunchParams) {
    let dir = ctx.player.facing;
    blow_doodads(
        ctx.fb,
        ctx.pos + Vec2::new(params.blow_offset.x * dir, params.blow_offset.y),
    );
    let center = ctx.pos + Vec2::new(13.0 * dir, 8.0);
    spawn_strike(
        ctx.commands,
        "punch",
        center,
        Vec2::new(6.0, 12.0),
        params.damage,
        1,
        Vec2::new(params.force.x * dir, params.force.y),
    );
    emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
    if let Some(b) = ctx.fb.buffs.as_deref_mut() {
        b.punch.target_x = None;
    }
    let terrain_dmg = if params.jetpack { 10 } else { 2 };
    let hit_wall = strike_wall(
        ctx.grid,
        ctx.fb,
        ctx.pos + Vec2::new(-dir * 4.0, 4.0),
        ctx.pos + Vec2::new(dir * 16.0, 4.0),
        terrain_dmg,
    );
    if hit_wall {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.punch.hit = true;
            if params.jetpack {
                b.punch.jet_blast_x = -90.0 * dir;
            }
        }
        if params.jetpack {
            ctx.player.vel.y += 80.0;
            ctx.player.grounded = false;
        }
    }
}

/// Applies `BroBase.RunPunchMovement` / `RunJetPackPunchMovement`:
/// `dir * run_speed` until FL4 (or target lunge `(target_x - 8*dir - X) / 0.1`
/// capped at `1.7 * run_speed`), then `0` after FL4.
pub(crate) fn punch_movement(ctx: &mut BroCtx, run_speed: f32) {
    let dir = ctx.player.facing;
    let nearest = find_nearest_target_x(ctx);
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.punch.active {
        return;
    }
    if b.punch.target_x.is_none() && !b.punch.hit && b.punch.frame <= 4 {
        b.punch.target_x = nearest;
    }
    if b.punch.jumping {
        if b.punch.jet_blast_x.abs() > 1.0 {
            ctx.player.vel.x = b.punch.jet_blast_x;
            b.punch.jet_blast_x *= (1.0 - ctx.t * 14.0).max(0.0);
        }
        return;
    }
    if b.punch.frame <= 4 {
        if let Some(tx) = b.punch.target_x {
            let max_vx = run_speed * 1.7;
            ctx.player.vel.x = ((tx - 8.0 * dir - ctx.pos.x) / 0.1).clamp(-max_vx, max_vx);
        } else if b.punch.jet_blast_x.abs() > 1.0 {
            ctx.player.vel.x = b.punch.jet_blast_x;
            if b.punch.hit {
                b.punch.jet_blast_x *= (1.0 - ctx.t * 14.0).max(0.0);
            } else if b.punch.dashing {
                ctx.player.vel.y = 0.0;
            }
        } else {
            ctx.player.vel.x = dir * run_speed;
            if b.punch.dashing && !b.punch.hit {
                ctx.player.vel.y = 0.0;
            }
        }
    } else if b.punch.jet_blast_x.abs() > 1.0 {
        ctx.player.vel.x = b.punch.jet_blast_x;
        b.punch.jet_blast_x *= (1.0 - ctx.t * 14.0).max(0.0);
    } else {
        ctx.player.vel.x = 0.0;
    }
}

/// Body sprite cell `(25 + clamp(FL, 0, 8), 8)` for `BroBase.AnimatePunch`.
pub fn punch_cell(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (25 + b.punch.frame.clamp(0, 8) as usize, 8)
}

/// Clears punch melee state (`BroBase.CancelMelee`).
pub fn cancel_punch(b: &mut ActiveSpecialBuffs) {
    b.punch = PunchState::default();
}
