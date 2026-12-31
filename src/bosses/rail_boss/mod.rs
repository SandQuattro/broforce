//! `Vertical Boss Machine` (`DoodadType.ExperimentalTerrainBoss = 54`, `variation = 0`)
//! & `Expendabros Boss Rail Vertical` (`DoodadType.ExpendabrosBoss = 49`, `variation = 4`):
//! the ascending Rail Fortress boss of Kazakhstan Mission 4 (`Boss Fight Vertical New`
//! -> `level_kz_boss`).
//!
//! Ported 1-to-1 from `BossBlocksHolder.cs`, `BossBlocksMover.cs`, `BossBlockPiece.cs`,
//! `BossBlockPieceSheathed.cs`, `BossBlockWeapon.cs`, `BossBlockRocketBattery.cs`,
//! `BossWeakSpot.cs`, and the exact `Vertical Boss Machine` / `Expendabros Boss Rail Vertical`
//! prefabs in `Themeholder Forest`:
//! - `Expendabros Boss Rail Vertical` (`64×256` track segments at `pos + (0, 8)`, behind
//!   terrain) runs vertically up column 47.
//! - `BossBlocksMover` ascends in `64 px` steps along `DirectionEnum.Up` (max climb `832 px`,
//!   lerping `speed: 128 -> 64 px/s` and `stayOutOfYRange: 128 -> 16 px` cubically over
//!   `832 px`, `thinkRate = 0.333 s`, `pauseBeforeMoving = 1.0 s`, `xSensitivityRange = 330 px`).
//! - 54 solid destructible `BossBlockPiece` armor/rail/steel/button tiles (`FinalBoss_Temp`),
//!   43 interior background & decorative tiles (equipment, animated TV screen, spinning rail
//!   gears), 8 `BossBlockPieceSheathed` panels (`sheathedBlock`), 6 `BossBlockRocketBattery`
//!   turrets (4 outer + 2 hidden inner batteries, each firing 3-rocket barrages and breaking
//!   into 4 `Block Broken` tiles), 4 top `SawBlade`s, and the central `BossWeakSpot` core
//!   (`Weak Spot` + animated `Brovil_TV_01`).
//! - Destroying BOTH side red buttons (`Boss Button left` & `Boss Button Right`, `12 HP`,
//!   volatile) satisfies `unsheathTriggerCountRequirement = 2`, unsheathing the 2 hidden
//!   rocket batteries (`0.3 s`) and 8 sheathed blocks (`3.5..3.8 s`).
//! - Destroying the `Weak Spot` (`10 HP`) stops `BossBlocksMover`, deactivates `Weak Spot TV`,
//!   shatters glass, triggers mission victory (`levelFinishDelay = 0.0`), and plays huge
//!   chain explosions across `±96 × ±96` around the core.

mod layout_specs;
mod solid_specs;
mod spawn;
mod state;
mod update;

use bevy::prelude::Vec2;

use crate::doodads::Z_DOODAD;
use crate::terrain::Z_TERRAIN;

pub use spawn::{spawn, spawn_rail_segment};
#[cfg(test)]
pub use state::BossRailSegment;
pub use state::RailBoss;
pub use update::{strike_rail_boss, update_rail_boss};

/// `Expendabros Boss Rail Vertical` (`SpriteSM.offset.z = 12`): behind terrain & boss.
pub(super) const Z_RAIL_TRACK: f32 = Z_TERRAIN - 12.0;
pub(super) const Z_BOSS_BG_BASE: f32 = Z_DOODAD - 8.0;
pub(super) const Z_BOSS_BROKEN_BASE: f32 = Z_DOODAD - 5.5;
pub(super) const Z_BOSS_WEAK_SPOT: f32 = Z_DOODAD - 2.0;
pub(super) const Z_BOSS_WEAK_TV: f32 = Z_DOODAD - 1.5;
pub(super) const Z_BOSS_SOLID_BASE: f32 = Z_DOODAD + 2.0;
pub(super) const Z_BOSS_BATTERY_BASE: f32 = Z_DOODAD + 3.5;
pub(super) const Z_BOSS_SAW_BASE: f32 = Z_DOODAD + 5.0;

// --- `BossBlocksMover` prefab constants on `Vertical Boss Machine` -----------

pub(super) const MOVER_STAY_Y_MAX: f32 = 128.0;
pub(super) const MOVER_STAY_Y_MIN: f32 = 16.0;
pub(super) const MOVER_DISTANCE_LERP: f32 = 832.0;
pub(super) const MOVER_MAX_DISTANCE: f32 = 832.0;
pub(super) const MOVER_SPEED_MAX: f32 = 128.0;
pub(super) const MOVER_SPEED_MIN: f32 = 64.0;
pub(super) const MOVER_THINK_RATE: f32 = 0.333;
pub(super) const MOVER_PAUSE_BEFORE_MOVING: f32 = 1.0;
pub(super) const MOVER_X_SENSITIVITY: f32 = 330.0;
pub(super) const MOVER_STEP_Y: f32 = 64.0;

// --- Piece / weapon / weak-spot constants ------------------------------------

pub(super) const HURT_TIME: f32 = 0.05;
pub(super) const DELAYED_DEATH_TIME: f32 = 0.33;
pub(super) const FRAME_TIME: f32 = 0.045;
pub(super) const ANIM_TV_RATE: f32 = 0.0667;

pub(super) const BATTERY_COLLIDER_HALF: Vec2 = Vec2::new(16.0, 16.0);
pub(super) const BATTERY_SIGHT_X: f32 = 220.0;
pub(super) const BATTERY_SIGHT_Y: f32 = 180.0;
pub(super) const BATTERY_SIGHT_SCREEN_OFF: f32 = -24.0;
pub(super) const BATTERY_REST_FRAME: usize = 8;
pub(super) const BATTERY_FIRE_FRAME: usize = 3;
pub(super) const BATTERY_FRAMES_PER_BARREL: usize = 6;
pub(super) const BATTERY_BARRAGE_COUNT: usize = 3;
pub(super) const BATTERY_DELAY_BETWEEN: f32 = 0.333;
pub(super) const BATTERY_ROCKET_SPEED: f32 = 90.0;
pub(super) const BATTERY_THINK_RATE: f32 = 0.5;
pub(super) const BATTERY_UNSHEATH_DELAY: f32 = 0.3;

pub const WEAK_SPOT_MAX_HP: i32 = 10;
pub(super) const WEAK_SPOT_LOCAL: Vec2 = Vec2::new(8.0, 56.0);
pub(super) const WEAK_SPOT_HALF: Vec2 = Vec2::new(18.0, 12.0);
pub(super) const WEAK_TV_LOCAL: Vec2 = Vec2::new(8.0, 53.0);
pub(super) const WEAK_EXPLOSION_W: f32 = 96.0;
pub(super) const WEAK_EXPLOSION_H: f32 = 96.0;
