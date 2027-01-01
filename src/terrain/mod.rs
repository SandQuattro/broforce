//! Level 1 terrain: grid collision, and exact prefab-driven rendering ported
//! from `DirtBlock.ShowForeground`, `BrickBlock.ShowForeground`,
//! `BrickBlockBig.ShowForeground`, `DirtBlock.ShowBrokenBackground` and
//! `Map.PlaceGround` (see `.superpowers/plans/` for the REA notes).
//!
//! Cell `(x, y)` is centred at world `(x * 16, y * 16)` and spans ±8 units.
//! Layer order follows the original Unity z offsets: background walls behind,
//! centre tile pieces, decorative/edge overlays in front.

mod collapse;
mod collision;
mod crates;
mod grid;
mod health;
mod render;
#[cfg(test)]
mod tests;

pub use collapse::{
    Collapse, HEAVY, SANDBAG, SMALL_CAGE, TYRE, is_loose, update_block_collapse,
    update_falling_slabs,
};
#[cfg(test)]
#[allow(unused_imports)]
pub use collision::sweep_hit_barrel;
pub use collision::{
    OneWayPlatform, OneWayPlatforms, bump_into_floor, cell_bounds, collides_solid_centered,
    land_on_one_way_platforms, move_and_collide, move_on_floors, overlapping_cells,
    standing_on_floor, standing_on_one_way_platform, standing_on_solid, sweep_hit_solid_cell,
    sweep_solid_centered,
};
pub use crates::{
    AMMO_CRATE, BarrelPhase, BarrelPushState, ExplosiveCook, FLEX_CRATE_BASE, FallingBlock,
    LadderLook, Loose, Rolled, RollingBarrel, SUPPLY_CRATE_BASE, WIDE_AMMO_CRATE, WideCrate,
    is_barrel_supported, loose_sprite, quarter_turns, shake_loose_blocks, spawn_rolling_barrel,
    warning_sprite,
};
#[cfg(test)]
pub use crates::{EXPLOSIVE_CRATE, HELL_CHANDELIER};
#[cfg(test)]
pub use grid::unlocked_supply_pool;
pub use grid::{TerrainGrid, generate_level_seed};
pub(crate) use health::promote_collapsed_background;
pub(crate) use health::propane_fuse;
use health::{BROKEN, BROKEN_EARTH, BROKEN_HELL_BRICK, CITY_BRICK, VAULT, WINDOWS};
pub use health::{
    CellDamageResult, PIPE, TerrainHealth, barrel_variant_at, blast_ground, cells_in_circle,
    crush_terrain_cell, damage_terrain_cell, places_of, scorch_ground, strike_terrain_cell,
};
pub use render::{Rng, rebuild_terrain, spawn_terrain, turn_machines};

use crate::decor::layer;
use bevy::prelude::*;

pub const Z_TERRAIN: f32 = -160.0;
pub const Z_BACKWALL: f32 = -180.0;
pub const Z_TILE_OVERLAY: f32 = Z_TERRAIN + 20.0;
pub const Z_FOREGROUND_DOODADS: f32 = -170.0;
/// Before all of the doodads, and behind the units.
pub(super) const Z_GRASS: f32 = layer(1.8);
/// The crates and the barrels cover the edges of the blocks around them.
pub(super) const Z_LOOSE: f32 = layer(4.0);
pub(super) const Z_WIDE_CRATE: f32 = layer(6.0);
/// Before the units.
pub(super) const Z_RAILING: f32 = layer(-2.0);

/// Bevy sorts 2D sprites by z only with an unstable sort, so two overlapping
/// sprites sharing a z may swap draw order whenever the visible set changes
/// (as the camera moves). Every spawned piece gets a monotonically increasing
/// z offset smaller than the gap between layers to keep draw order stable and
/// deterministic in spawn order.
pub const Z_UNIQUE_STEP: f32 = 1e-4;

/// The edges of bricks stick out from behind them (`Block.AddEdgePiece`).
pub const Z_BRICK_EDGE: f32 = Z_TERRAIN - 3.0;
/// The edges that a broken brick keeps.
pub(super) const Z_BROKEN_EDGE: f32 = Z_BRICK_EDGE - 1.0;
/// The curbs of the city (`topEdgesOpen` with 0.4 instead of -3).
pub(super) const Z_CURB: f32 = layer(5.2);
/// `foregroundCentreZOffset` of a pipe, its machines, and what lies on it.
pub(super) const Z_PIPE: f32 = layer(1.0);
pub(super) const Z_MACHINE: f32 = layer(-2.0);
pub(super) const Z_ON_PIPE: f32 = layer(8.0);
pub(super) const Z_ON_ALIEN_EARTH: f32 = layer(5.0);
/// `AssMouthBlock.FirstFrame`: 10 nearer than the other blocks.
pub(super) const Z_MOUTH_PIPE: f32 = layer(-3.0);
pub(super) const Z_MOUTH_PIPE_EDGE: f32 = layer(1.0);
pub(super) const Z_BROKEN_MOUTH_PIPE: f32 = layer(7.0);

/// GroundTypes accepted by `Map.IsBlockSolidTerrain` as solid terrain.
pub(super) const SOLID_TERRAIN_TYPES: &[u8] = &[
    0, 2, 42, 74, 75, 48, 7, 55, 79, 62, 63, 64, 40, 38, 18, 54, 82, 83, 84, 112, 85, 86, 93, 98,
    99, 101, 104, 115,
];

/// `Map.IsGroundTypeSolid`: what hides the edges of the blocks beside it. A list
/// of its own, with skulls, pipes, and containers.
pub(super) const EDGE_HIDING_TYPES: &[u8] = &[
    0, 2, 7, 10, 11, 18, 32, 38, 40, 42, 48, 49, 54, 55, 56, 62, 69, 70, 71, 72, 74, 75, 79, 82,
    83, 84, 85, 86, 93, 96, 98, 99, 103, 104, 112, 115,
];

/// Stored `groundType`s of the blocks that turn a bridge below them into a
/// support (`BridgeWithGirders.FirstFrame`).
pub(super) const OVER_SUPPORTS: &[u8] = &[0, 2, 7, 12, 35, 42, 48, 52, 55, 79];

/// Raw background values accepted by `Map.WasBlockEarth` (background layer).
pub(super) const WAS_EARTH_BG: &[u8] = &[7, 9, 10, 11, 24, 25, 29, 41, 49, 51, 66, 68, 69];

/// Raw foreground values accepted by `Map.WasBlockEarth` when no background
/// block exists at the cell.
pub(super) const WAS_EARTH_FG: &[u8] = &[
    1, 2, 3, 8, 12, 13, 14, 15, 21, 27, 28, 34, 36, 43, 44, 45, 46, 47, 48, 50, 52, 56, 57, 58, 59,
    60, 67, 70, 71, 72, 73, 75, 76, 77, 78, 84, 85,
];

/// Marker on every terrain/doodad sprite rebuilt after destruction.
#[derive(Component)]
pub struct TerrainPiece;

/// Set when terrain cells were destroyed; `rebuild_terrain` re-renders them.
#[derive(Resource, Default)]
pub struct TerrainDirty(pub bool);

/// `health` of a cage.
pub const CAGE_HEALTH: i32 = 5;

/// `Cage`: the bars around a captive, two columns and two rows. They are solid
/// ([`TerrainGrid::caged`]) but no terrain.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    /// The lower left cell.
    pub(super) cell: (i32, i32),
    pub(super) hp: i32,
    pub(super) is_alien: bool,
}

impl Bars {
    pub(super) fn cells(self) -> [(i32, i32); 4] {
        let (x, y) = self.cell;
        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
    }
}
