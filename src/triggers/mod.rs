//! Level trigger engine ported from `TriggerManager.cs` / `Trigger.cs`.
//!
//! Evaluates `LevelData.triggers` (`Area`, `OnScreen`, `Time`, `Entity`) and executes
//! delayed `TriggerActionDef` actions (`Collapse`, `Explosion`, `SpawnMooks`,
//! `Bombardment`, `CameraMove`, `LevelEvent`).

mod actions;
mod camera;
mod evaluate;
mod runtime;

#[cfg(test)]
mod tests;

use crate::player::UnitBlast;

#[cfg(test)]
pub use camera::LetterBox;
pub use camera::{apply_time_scale, hold_players_still, view_half, walk_hero};
pub use evaluate::update_triggers;
pub(crate) use evaluate::{corner, hero_cell};
pub use runtime::{LevelCue, TriggerRuntime};

/// `HiddenExplosives`.
pub const HIDDEN_EXPLOSIVES: UnitBlast = UnitBlast::new(69.6, 58.0, 640.0, 300.0);
pub(super) const VIEW_HALF_HEIGHT: f32 = 135.0;
/// `SortOfFollow.IsItSortOfVisible`.
pub(super) const SIGHT_MARGIN: f32 = 28.0;
/// `TriggerManager.Update` clamps frame delta similarly to gameplay systems.
pub(super) const MAX_DT: f32 = 0.03334;
/// `TriggerManager.Update`: holding the fire button speeds a camera move up.
pub(super) const FAST_FORWARD: f32 = 3.0;
