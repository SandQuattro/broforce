//! Level-start transports of the hero and the release from them.
//!
//! The truck itself is in `hero_truck.rs`. When it has stopped:
//! - `ReleaseBros` drops the hero out: `(x + 16 + i*8, y + 24)` if
//!   `y >= 0` else y=64, `xI = 60`, `yI = 360 + Random.value * 70`,
//!   `actionState = Jumping`, then the hero is enabled.

mod spawn;
mod systems;
#[cfg(test)]
mod tests;

pub use spawn::spawn_intro_for_level;
pub use systems::{update_heli_and_portal_intro, update_intro};

use bevy::prelude::*;

use crate::level::LevelData;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

const MAX_DT: f32 = 0.0334;
const HELI_FRAME_W: f32 = 96.0;
const HELI_FRAME_H: f32 = 64.0;
const HELI_ROTOR_W: f32 = 96.0;
const HELI_ROTOR_H: f32 = 16.0;
const HELI_ROTOR_TIME: f32 = 0.0167;
/// `AshBrolliams`.
const ASH: usize = 13;
const HELI_TAIL_SPIN: f32 = 3000.0_f32.to_radians();

/// Resolved level-start hero insertion mode (`HeroSpawnMode.cs` + `Map.AddBroToHeroTransport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntroMode {
    Truck,
    Helicopter,
    Portal,
    Instant,
}

/// Exact `Map.ShouldTheBrosArriveByHeli(startLocation)`: marches left in 16 px
/// steps from `destination`; if a solid wall blocks the truck's path OR there
/// is an open chasm with no road underneath, the hero arrives by Helicopter!
pub fn should_arrive_by_heli(grid: &TerrainGrid, destination: Vec2) -> bool {
    let mut x = destination.x;
    let row_body = ((destination.y + 4.0 + TILE * 0.5) / TILE).floor() as i32;
    let row_floor = ((destination.y - 12.0 + TILE * 0.5) / TILE).floor() as i32;
    while x > 0.0 {
        let col = ((x + TILE * 0.5) / TILE).floor() as i32;
        if grid.is_solid(col, row_body) {
            return true;
        }
        if !grid.is_solid(col, row_floor) {
            return true;
        }
        x -= TILE;
    }
    false
}

/// How the hero comes into the level, and where.
fn arrival(level: &LevelData, grid: &TerrainGrid) -> (IntroMode, Vec2) {
    let destination = level.start_location();
    let has_point = level.spawn_point().is_some();
    let mode = resolve_intro_mode(level.meta.spawn_mode, has_point, grid, destination);
    (mode, destination)
}

/// Resolves `IntroMode` from `BF_INTRO` override or `LevelMeta::spawn_mode`
/// (`HeroSpawnMode`: `0 = Auto`, `1 = Truck`, `2 = Helicopter`, `3 = Portal`, `4 = SpawnPoint`).
/// `Auto` needs a spawn point to let the hero in without a transport, and the
/// original never reads `SpawnPoint`.
fn resolve_intro_mode(
    spawn_mode: u8,
    has_spawn_point: bool,
    grid: &TerrainGrid,
    destination: Vec2,
) -> IntroMode {
    if let Ok(ov) = std::env::var("BF_INTRO") {
        match ov.trim().to_ascii_lowercase().as_str() {
            "truck" => return IntroMode::Truck,
            "heli" | "helicopter" => return IntroMode::Helicopter,
            "portal" => return IntroMode::Portal,
            "instant" | "spawn" => return IntroMode::Instant,
            _ => {}
        }
    }
    match spawn_mode {
        1 => IntroMode::Truck,
        2 => IntroMode::Helicopter,
        3 => IntroMode::Portal,
        0 if has_spawn_point => IntroMode::Instant,
        _ => {
            if should_arrive_by_heli(grid, destination) {
                IntroMode::Helicopter
            } else {
                IntroMode::Truck
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeliDropPhase {
    Approaching,
    Hovering,
    Departing,
    Crashing,
}

/// `Helicopter.DropOffHeliInstance`: flies in from upper-left to `destination + (0, 70)`,
/// hovers briefly while releasing the hero off the dangling rope ladder, then climbs away!
/// Like the extraction helicopter, it has `3 HP` and can be shot down into a smoking crash.
#[derive(Component)]
pub struct IntroHeli {
    pub pos: Vec2,
    pub vel: Vec2,
    pub target: Vec2,
    pub phase: HeliDropPhase,
    pub health: i32,
    pub timer: f32,
    pub rotor_time: f32,
    pub smoke: f32,
    pub spin_frame: usize,
    pub frame_time: f32,
    pub released: bool,
    pub fx_spawned: bool,
}

#[derive(Component)]
pub struct IntroHeliTopRotor;

#[derive(Component)]
pub struct IntroHeliTailRotor;

#[derive(Component)]
pub struct IntroHeliLadder;

/// `Player.WorkOutSpawnScenario`: the hero stands at the spawn point without a transport.
#[derive(Component)]
#[require(Transform)]
pub struct AtOnce(Vec2);

#[cfg(test)]
const TARGET_X: f32 = 80.0;
#[cfg(test)]
const START_Y: f32 = 168.0;

/// Horizontal jagged level-start wipe (`Fader.FadeHorizontalSwipe`,
/// `BlackTriangleSwipeHorizontal` sweeping right at `1450 px/s`).
#[derive(Component)]
pub struct IntroSwipe {
    pub timer: f32,
}
