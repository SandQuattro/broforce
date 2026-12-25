//! Shared Van Damme Kick melee (`VanDammeBro.cs:7-188`) used by Time Bro
//! (`id = 19`) and Broniversal Soldier (`id = 20`).
//!
//! Sources:
//! - `VanDammeBro.cs:7-39` (`RunCustomMeleeMovement`: FL0 frozen `xI = 0,
//!   yI = 0`; FL1..=3 `dir * speed`, or half speed with homing
//!   `dir * speed * 0.5 + (target_x - X) * 6.0` when a target is chosen)
//! - `VanDammeBro.cs:41-103` (`AnimateCustomMelee`: `frameRate = 0.025 s`;
//!   FL7 follow-up restart `frame = 1, counter -= 0.08`; jumping FL5 air hold
//!   `counter -= 0.066` and hold FL6 while melee held in air; grounded FL6 hold
//!   `counter -= 0.0334`; FL2 ground hop `vy = 150`; hit check `frame > 4 &&
//!   !hit`; cells `(24 + FL, 8)` standing/rising jump, `(24 + FL, 10)` falling
//!   jump, `(24 + FL, 9)` split kick; ends after FL7)
//! - `VanDammeBro.cs:105-123` (`StartCustomMelee`: immediate restart when
//!   `frame > 5`, follow-up queue when already kicking, `splitkick = |vx| < 30`,
//!   `hasJumpedForKick = !grounded`)
//! - `VanDammeBro.cs:125-188` (`PerformVanDammeKickMelee` &
//!   `CalculateKickForce`: `TryMeleeTerrain` 16 px ray dmg 2; front strike
//!   half `(3, 9)` at `(X + 7*dir, Y)`, dmg 5, non-penetrating, force
//!   `((350 + |vx|) * force_scale * dir, -250 if falling jump kick else 250)`;
//!   split kick rear strike at `(X - 11*dir, Y)`, force `vy = 250`;
//!   hit/miss SFX)
//! - `BroBase.cs:666-693, 846-869` (`TryMeleeTerrain`, `StartMeleeCommon`
//!   `counter = -0.05`, `ResetMeleeValues`)
//! - `TestVanDammeAnim.cs:9299-9333, 9397` (`SetMeleeType`, `Map.IsUnitNearby`
//!   homing target probe at `X + 16*dir`, half `(28, 14)`)
//!
//! Out-of-scope original code not ported:
//! - `ThrowBackMook` (`VanDammeBro.cs:53-58`)
//! - `KickDoors` (`VanDammeBro.cs:129`)
//! - `Achievement.broadway` (`VanDammeBro.cs:160-178`)

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::ActiveSpecialBuffs;
use super::{BroCtx, spawn_strike, strike_wall};

const KICK_FRAME_RATE: f32 = 0.025;
const KICK_START_COUNTER: f32 = -0.05;
const KICK_FOLLOWUP_HOLD: f32 = 0.08;
const KICK_JUMP_FL5_HOLD: f32 = 0.066;
const KICK_GROUND_FL6_HOLD: f32 = 0.0334;
const KICK_HOP_VY: f32 = 150.0;
const SPLIT_KICK_VX_LIMIT: f32 = 30.0;

const KICK_DAMAGE: i32 = 5;
const KICK_TERRAIN_DAMAGE: i32 = 2;
const KICK_HALF: Vec2 = Vec2::new(3.0, 9.0);
const KICK_FRONT_X: f32 = 7.0;
const KICK_SPLIT_REAR_X: f32 = 11.0;
const KICK_BASE_FORCE_X: f32 = 350.0;
const KICK_FORCE_Y: f32 = 250.0;

const KICK_TARGET_RANGE: f32 = 44.0;
const KICK_TARGET_VERT: f32 = 14.0;
const KICK_TAG: &str = "van_damme_kick";

/// Stance variant for [`VanDammeKickState`] (`VanDammeBro.cs:84-94, 118-121`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KickKind {
    #[default]
    Standing,
    Jumping,
    Split,
}

/// Per-bro runtime state for the shared Van Damme kick (`VanDammeBro.cs`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VanDammeKickState {
    pub active: bool,
    pub frame: i32,
    pub counter: f32,
    pub kind: KickKind,
    pub hit: bool,
    pub follow_up: bool,
    pub jumping: bool,
    pub dashing: bool,
    pub rising: bool,
    pub has_jumped: bool,
    pub target_x: Option<f32>,
    pub played_miss: bool,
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

/// Begins a Van Damme kick or queues a follow-up press (`VanDammeBro.cs:105-123`).
pub(crate) fn start_kick(ctx: &mut BroCtx) {
    let target_x = find_nearest_target_x(ctx);
    let grounded = ctx.player.grounded;
    let vx = ctx.player.vel.x;
    let vy = ctx.player.vel.y;
    let moving_x = ctx.input.move_x.abs() > 0.01;
    let kind = if vx.abs() < SPLIT_KICK_VX_LIMIT {
        KickKind::Split
    } else if !grounded {
        KickKind::Jumping
    } else {
        KickKind::Standing
    };

    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if b.van_damme_kick.active && b.van_damme_kick.frame <= 5 {
        b.van_damme_kick.follow_up = true;
        return;
    }
    b.van_damme_kick = VanDammeKickState {
        active: true,
        frame: 0,
        counter: KICK_START_COUNTER,
        kind,
        hit: false,
        follow_up: false,
        jumping: !grounded,
        dashing: grounded && moving_x,
        rising: vy > 0.0,
        has_jumped: !grounded,
        target_x,
        played_miss: false,
    };
}

/// Advances the Van Damme kick frame clock, holds, FL2 ground hop, and FL5+
/// strike (`VanDammeBro.cs:41-103, 125-188`).
pub(crate) fn tick_kick(ctx: &mut BroCtx, force_scale: f32) {
    let dir = ctx.player.facing;

    // Consume any enemy hit reported by the previous frame's kick StrikeBox.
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
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.van_damme_kick.hit = true;
        }
        emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        emit_vfx(
            &mut ctx.fb.vfx,
            VfxEvent::WhitePop {
                pos: hpos + Vec2::new(0.0, 10.0),
            },
        );
    }

    if ctx.player.wall_dir != 0 || ctx.player.on_ladder {
        if let Some(b) = ctx.fb.buffs.as_deref_mut()
            && b.van_damme_kick.active
        {
            cancel_kick(b);
        }
        return;
    }

    let next_target = find_nearest_target_x(ctx);
    let grounded = ctx.player.grounded;
    let melee_held = ctx.input.melee_held;
    let vel_y = ctx.player.vel.y;

    let (should_strike, jump_now, kind, jumping) = {
        let Some(b) = ctx.fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.van_damme_kick.active {
            return;
        }
        b.van_damme_kick.rising = vel_y > 0.0;
        let mut strike = false;
        let mut hop = false;
        b.van_damme_kick.counter += ctx.t;
        while b.van_damme_kick.counter >= KICK_FRAME_RATE {
            b.van_damme_kick.counter -= KICK_FRAME_RATE;
            b.van_damme_kick.frame += 1;

            if b.van_damme_kick.frame == 7 && b.van_damme_kick.follow_up {
                b.van_damme_kick.counter -= KICK_FOLLOWUP_HOLD;
                b.van_damme_kick.frame = 1;
                b.van_damme_kick.follow_up = false;
                b.van_damme_kick.hit = false;
                b.van_damme_kick.played_miss = false;
                b.van_damme_kick.has_jumped = !grounded;
                b.van_damme_kick.target_x = next_target;
                break;
            }

            if b.van_damme_kick.jumping {
                if b.van_damme_kick.frame == 5 && !grounded {
                    b.van_damme_kick.counter -= KICK_JUMP_FL5_HOLD;
                }
                if melee_held && !grounded && b.van_damme_kick.frame > 6 {
                    b.van_damme_kick.frame = 6;
                }
            } else if b.van_damme_kick.frame == 6 {
                b.van_damme_kick.counter -= KICK_GROUND_FL6_HOLD;
            }

            if b.van_damme_kick.frame > 4 && !b.van_damme_kick.hit {
                strike = true;
            }

            if b.van_damme_kick.frame == 2 && !b.van_damme_kick.has_jumped {
                if grounded {
                    hop = true;
                }
                b.van_damme_kick.has_jumped = true;
            }

            if b.van_damme_kick.frame > 7 {
                cancel_kick(b);
                break;
            }
        }
        (strike, hop, b.van_damme_kick.kind, b.van_damme_kick.jumping)
    };

    if jump_now {
        ctx.player.vel.y = KICK_HOP_VY;
        ctx.player.grounded = false;
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.van_damme_kick.rising = true;
        }
    }

    if should_strike {
        if let Some(b) = ctx.fb.buffs.as_deref_mut() {
            b.van_damme_kick.target_x = None;
        }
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
                b.van_damme_kick.hit = true;
            }
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
            emit_vfx(
                &mut ctx.fb.vfx,
                VfxEvent::WhitePop {
                    pos: ctx.pos + Vec2::new(dir * 6.0, 12.0),
                },
            );
        }

        let force_x = (KICK_BASE_FORCE_X + ctx.player.vel.x.abs()) * force_scale;
        let force_y = if ctx.player.vel.y < 0.0 && jumping && kind != KickKind::Split {
            -KICK_FORCE_Y
        } else {
            KICK_FORCE_Y
        };

        spawn_strike(
            ctx.commands,
            KICK_TAG,
            ctx.pos + Vec2::new(KICK_FRONT_X * dir, 0.0),
            KICK_HALF,
            KICK_DAMAGE,
            1,
            Vec2::new(dir * force_x, force_y),
        );

        if kind == KickKind::Split {
            spawn_strike(
                ctx.commands,
                KICK_TAG,
                ctx.pos + Vec2::new(-KICK_SPLIT_REAR_X * dir, 0.0),
                KICK_HALF,
                KICK_DAMAGE,
                1,
                Vec2::new(-dir * force_x, KICK_FORCE_Y),
            );
        }

        if !hit_wall
            && let Some(b) = ctx.fb.buffs.as_deref_mut()
            && !b.van_damme_kick.played_miss
        {
            b.van_damme_kick.played_miss = true;
            emit_sfx(&mut ctx.fb.sfx, Sfx::Melee);
        }
    }
}

/// Applies `VanDammeBro.RunCustomMeleeMovement` (`VanDammeBro.cs:7-39`):
/// FL0 frozen, FL1..=3 full speed or half speed with homing `(target_x - X) * 6`.
pub(crate) fn kick_movement(ctx: &mut BroCtx, run_speed: f32) {
    let dir = ctx.player.facing;
    let nearest = find_nearest_target_x(ctx);
    let Some(b) = ctx.fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.van_damme_kick.active {
        return;
    }
    b.van_damme_kick.rising = ctx.player.vel.y > 0.0;
    if b.van_damme_kick.jumping || !b.van_damme_kick.dashing {
        return;
    }
    if b.van_damme_kick.target_x.is_none() && b.van_damme_kick.frame <= 3 {
        b.van_damme_kick.target_x = nearest;
    }
    if b.van_damme_kick.frame <= 0 {
        ctx.player.vel = Vec2::ZERO;
    } else if b.van_damme_kick.frame <= 3 {
        if let Some(tx) = b.van_damme_kick.target_x {
            ctx.player.vel.x = run_speed * 0.5 * dir + (tx - ctx.pos.x) * 6.0;
        } else {
            ctx.player.vel.x = run_speed * dir;
        }
    }
}

/// Body sprite cell for `VanDammeBro.AnimateCustomMelee` (`VanDammeBro.cs:84-95`):
/// `(24 + FL, 8)` standing/rising jump, `(24 + FL, 10)` falling jump,
/// `(24 + FL, 9)` split kick.
pub(crate) fn kick_cell(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let k = &b.van_damme_kick;
    let col = 24 + k.frame.clamp(0, 7) as usize;
    let row = match k.kind {
        KickKind::Split => 9,
        KickKind::Jumping => {
            if k.rising {
                8
            } else {
                10
            }
        }
        KickKind::Standing => 8,
    };
    (col, row)
}

/// Clears Van Damme kick state (`BroBase.CancelMelee`).
pub(crate) fn cancel_kick(b: &mut ActiveSpecialBuffs) {
    b.van_damme_kick = VanDammeKickState::default();
}
