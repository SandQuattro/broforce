//! Dedicated modules for bros with deep, self-contained mechanics.

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::input::PlayerInput;
use crate::terrain::TerrainGrid;

use super::{ActiveSpecialBuffs, Player, PlayerFeedback, PlayerLife};

pub mod anderbro;
pub mod ash;
pub mod boondock;
pub mod brade;
pub mod brobocop;
pub mod brochete;
pub mod brodell;
pub mod brohard;
pub mod broinblack;
pub mod brominator;
pub mod brommando;
pub mod broracus;
pub mod dredd;
pub mod indiana;
pub mod macbrover;
pub mod rambro;
pub mod snake;

/// Shared mutable context passed to per-bro hooks from `update_player`.
#[allow(dead_code)]
pub(crate) struct BroCtx<'a, 'w, 's, 'f> {
    pub commands: &'a mut Commands<'w, 's>,
    pub player: &'a mut Player,
    pub def: &'a BroDef,
    pub sprites: &'a PlayerSprites,
    pub grid: &'a mut TerrainGrid,
    pub fb: &'a mut PlayerFeedback<'f>,
    pub input: &'a PlayerInput,
    pub life: Option<&'a mut PlayerLife>,
    pub rng: &'a mut u32,
    /// Hero feet position in world pixels (writable).
    pub pos: Vec2,
    pub t: f32,
}

/// Gravity and terminal-velocity multipliers returned by [`run_movement`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub gravity: f32,
    pub max_fall: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            gravity: 1.0,
            max_fall: 1.0,
        }
    }
}

/// Body sprite override returned by [`body_look`].
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BodyLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
}

/// Gun sprite override returned by [`gun_look`].
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GunLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
    pub size: Vec2,
    pub offset: Vec2,
    pub hidden: bool,
}

/// Called each live frame before input is applied (passive timers, Fire-to-cancel).
#[allow(clippy::match_single_binding)]
pub(crate) fn run_frame(ctx: &mut BroCtx) {
    match ctx.def.id {
        _ => {}
    }
}

/// Returning `true` replaces the hero's input with `PlayerInput::default()` while
/// `ctx.input` keeps the real input.
#[allow(clippy::match_single_binding)]
pub(crate) fn input_locked(id: usize, _b: &ActiveSpecialBuffs) -> bool {
    match id {
        _ => false,
    }
}

/// Run-speed and jump-force multipliers applied to `run_speed` and `jump_force`.
#[allow(clippy::match_single_binding)]
pub(crate) fn stat_scale(id: usize, _b: &ActiveSpecialBuffs) -> (f32, f32) {
    match id {
        _ => (1.0, 1.0),
    }
}

/// Called after horizontal input and before gravity; may write `ctx.player.vel`.
#[allow(clippy::match_single_binding)]
pub(crate) fn run_movement(ctx: &mut BroCtx, _run_speed: f32) -> Motion {
    match ctx.def.id {
        _ => Motion::default(),
    }
}

/// Returning `true` skips the generic primary firing block.
#[allow(clippy::match_single_binding)]
pub(crate) fn run_primary(ctx: &mut BroCtx) -> bool {
    match ctx.def.id {
        _ => false,
    }
}

/// Returning `true` skips `execute_special_release`.
pub(crate) fn run_special(ctx: &mut BroCtx) -> bool {
    match ctx.def.id {
        16 => brochete::tick_machete_spray(
            ctx.commands,
            ctx.player,
            ctx.def,
            ctx.sprites,
            ctx.input,
            ctx.fb,
            ctx.pos,
            ctx.t,
        ),
        _ => false,
    }
}

/// Returning `true` skips the generic knife slash and sets `m.cooldown = 0.0`.
#[allow(clippy::match_single_binding)]
pub(crate) fn start_melee(ctx: &mut BroCtx) -> bool {
    match ctx.def.id {
        _ => false,
    }
}

/// Per-frame melee update called after movement.
#[allow(clippy::match_single_binding)]
pub(crate) fn tick_melee(ctx: &mut BroCtx) {
    match ctx.def.id {
        _ => {}
    }
}

/// Optional body sprite override checked first in the body frame chain.
#[allow(clippy::match_single_binding)]
pub(crate) fn body_look(id: usize, _b: &ActiveSpecialBuffs, _player: &Player) -> Option<BodyLook> {
    match id {
        _ => None,
    }
}

/// Optional gun sprite override checked first in the gun sprite section.
#[allow(clippy::match_single_binding)]
pub(crate) fn gun_look(id: usize, _b: &ActiveSpecialBuffs, _player: &Player) -> Option<GunLook> {
    match id {
        _ => None,
    }
}

/// Called in the `life.dead` early return of `update_player`.
#[allow(clippy::match_single_binding)]
pub(crate) fn run_dead(ctx: &mut BroCtx) {
    match ctx.def.id {
        _ => {}
    }
}

/// Called in `update_player_life` before `!hit_applied`; returning `true` cancels
/// life loss for this frame.
#[allow(clippy::match_single_binding)]
pub(crate) fn intercept_death(
    id: usize,
    _b: &mut ActiveSpecialBuffs,
    _life: &mut PlayerLife,
    _player: &mut Player,
    _dt: f32,
) -> bool {
    match id {
        _ => false,
    }
}
