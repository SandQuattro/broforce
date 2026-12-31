//! `Boss/Boss_Tank` (`BossTank.cs`): GR666 / Swiss Army Tank boss of New Guinea
//! Mission 4 (`LevelBossTest` -> `level_ng_boss`).
//!
//! Ported 1-to-1 from `BossTank.cs`, `Boss.cs`, `BossPiece.cs`, `RocketSeeking.cs`,
//! and `RocketLaunch.cs`:
//! - 5 independently damageable `BossPiece` clusters: `left_side` (120 HP),
//!   `right_side` (120 HP), `center` (140 HP, immortal until both sides drop),
//!   `tread_left` (40 HP), and `tread_right` (40 HP).
//! - Total health bar ratio = `(left + right + center) / 380` (`GetHealthPercentage`).
//! - Patterns: `ComingDown` -> `Standing` (seeking rockets, mook hatches,
//!   upward airstrike rockets spawning falling bombardment shells) <-> `Flying`
//!   (28 stepped landing pads spaced 82 px apart, crushing terrain & units) ->
//!   `DropSides` (Phase 2 hovering core launching tumbling mooks) -> `Dying`
//!   (7 s explosion chain + 2 s upward camera pan -> `LevelFinish(Success)`).

mod ai;
mod spawn;
mod state;
mod update;

use bevy::prelude::*;

use crate::fireballs::Mark;

pub use spawn::spawn_boss_tank;
pub use state::BossTankBoss;
pub use update::{strike_boss_tank, update_boss_airstrike_rockets, update_boss_tank};

pub const LEFT_SIDE_MAX_HP: i32 = 120;
pub const RIGHT_SIDE_MAX_HP: i32 = 120;
pub const CENTER_MAX_HP: i32 = 140;
pub const TREAD_MAX_HP: i32 = 40;
pub const TOTAL_BAR_HP: f32 = (LEFT_SIDE_MAX_HP + RIGHT_SIDE_MAX_HP + CENTER_MAX_HP) as f32;

/// `Boss_Tank` prefab overrides `BossTank.minYValue` from `200f` to `160f`.
pub(super) const MIN_Y_VALUE: f32 = 160.0;
pub(super) const HURT_FLASH_TIME: f32 = 0.0334;
pub(super) const DAMAGED_RATIO: f32 = 0.667;
pub(super) const LAND_POS_COUNT: usize = 28;
pub(super) const LAND_POS_STEP: f32 = 82.0;
pub(super) const GRAVITY: f32 = 800.0;

/// Exact frame sizes and centers relative to `Boss_Tank` root, extracted from
/// `/Applications/Broforce.app` by `scripts/extract_biome_assets.py`.
pub(super) const CENTER_SIZE: Vec2 = Vec2::new(76.0, 106.0);
pub(super) const CENTER_POS: Vec2 = Vec2::new(0.0, 58.0);
pub(super) const LEFT_SIDE_SIZE: Vec2 = Vec2::new(73.0, 73.0);
pub(super) const LEFT_SIDE_POS: Vec2 = Vec2::new(-27.5, 68.5);
pub(super) const RIGHT_SIDE_SIZE: Vec2 = Vec2::new(73.0, 73.0);
pub(super) const RIGHT_SIDE_POS: Vec2 = Vec2::new(27.5, 68.5);
pub(super) const CANNON_SIZE: Vec2 = Vec2::new(70.0, 46.0);
pub(super) const LEFT_CANNON_REST: Vec2 = Vec2::new(-4.0, 61.0);
pub(super) const RIGHT_CANNON_REST: Vec2 = Vec2::new(4.0, 61.0);
pub(super) const TREAD_LEFT_SIZE: Vec2 = Vec2::new(63.0, 41.0);
pub(super) const TREAD_LEFT_OPEN: Vec2 = Vec2::new(-49.5, 18.5);
pub(super) const TREAD_RIGHT_SIZE: Vec2 = Vec2::new(61.0, 39.0);
pub(super) const TREAD_RIGHT_OPEN: Vec2 = Vec2::new(49.5, 18.5);
pub(super) const TREAD_CLOSE_DELTA: f32 = 20.0;

pub(super) const THRUSTER_LEFT_OFFSET: Vec2 = Vec2::new(-31.0, 17.2);
pub(super) const THRUSTER_RIGHT_OFFSET: Vec2 = Vec2::new(30.0, 17.2);
pub(super) const LEFT_SIDE_SMOKE_OFFSET: Vec2 = Vec2::new(-41.1, 71.5);
pub(super) const RIGHT_SIDE_SMOKE_OFFSET: Vec2 = Vec2::new(40.5, 71.5);
pub(super) const CENTER_SMOKE_OFFSET: Vec2 = Vec2::new(0.3, 69.9);
pub(super) const MOOK_LAUNCH_OFFSET: Vec2 = Vec2::new(1.8, 86.9);

/// Red targeting line for `RocketBombardment` (`RocketBombardment.cs`).
pub(super) const AIRSTRIKE_MARK: Mark = Mark {
    color: Color::srgba(0.82, 0.08, 0.05, 0.9),
    left: 1.0,
    fade: 3.0,
    follows: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossTankPattern {
    ComingDown,
    Standing,
    Flying,
    Dying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CannonPose {
    Closed,
    Horizontal,
    Upward,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum BossTankPartKind {
    Center,
    LeftSide,
    RightSide,
    LeftCannon,
    RightCannon,
    TreadLeft,
    TreadRight,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct BossTankPart {
    pub owner: Entity,
    pub kind: BossTankPartKind,
    pub frame_w: f32,
    pub frame_h: f32,
}

/// Upward-flying `Rocket Launch Airstrike` (`RocketLaunch.cs`) that spawns a
/// downward `RocketBombardment` shell targeting the hero after `life` expires.
#[derive(Component, Debug, Clone)]
pub struct BossAirstrikeRocket {
    pub vel: Vec2,
    pub life: f32,
    pub smoke_tick: f32,
    pub offset_side: i32,
    pub offset_slot: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum HitPart {
    LeftSide,
    RightSide,
    TreadLeft,
    TreadRight,
    Center,
}
