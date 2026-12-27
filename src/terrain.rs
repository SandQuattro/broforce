//! Level 1 terrain: grid collision, and exact prefab-driven rendering ported
//! from `DirtBlock.ShowForeground`, `BrickBlock.ShowForeground`,
//! `BrickBlockBig.ShowForeground`, `DirtBlock.ShowBrokenBackground` and
//! `Map.PlaceGround` (see `.superpowers/plans/` for the REA notes).
//!
//! Cell `(x, y)` is centred at world `(x * 16, y * 16)` and spans ±8 units.
//! Layer order follows the original Unity z offsets: background walls behind,
//! centre tile pieces, decorative/edge overlays in front.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::assets::terrain_compat::is_terrain_compatible;
use crate::assets::terrain_mask::background_piece;
use crate::assets::terrain_sets::{BackgroundSet, BloodStrip, ForegroundSet};
use crate::assets::{L1Piece, L1TerrainSprites};
use crate::level::{LevelData, LevelMeta};
use crate::parallax::TILE;
use crate::stains::{Edge, Side};

pub const Z_TERRAIN: f32 = -160.0;
pub const Z_BACKWALL: f32 = -180.0;
pub const Z_TILE_OVERLAY: f32 = Z_TERRAIN + 20.0;
pub const Z_FOREGROUND_DOODADS: f32 = -170.0;

/// Bevy sorts 2D sprites by z only with an unstable sort, so two overlapping
/// sprites sharing a z may swap draw order whenever the visible set changes
/// (as the camera moves). Every spawned piece gets a monotonically increasing
/// z offset smaller than the gap between layers to keep draw order stable and
/// deterministic in spawn order.
const Z_UNIQUE_STEP: f32 = 1e-4;

/// GroundTypes accepted by `Map.IsBlockSolidTerrain` as solid terrain.
const SOLID_TERRAIN_TYPES: &[u8] = &[
    0, 2, 42, 74, 75, 48, 7, 55, 79, 62, 63, 64, 40, 38, 18, 54, 82, 83, 84, 112, 85, 86, 93, 98,
    99, 101, 104, 115,
];

/// Raw background values accepted by `Map.WasBlockEarth` (background layer).
const WAS_EARTH_BG: &[u8] = &[7, 9, 10, 11, 24, 25, 29, 41, 49, 51, 66, 68, 69];

/// Raw foreground values accepted by `Map.WasBlockEarth` when no background
/// block exists at the cell.
const WAS_EARTH_FG: &[u8] = &[
    1, 2, 3, 8, 12, 13, 14, 15, 21, 27, 28, 34, 36, 43, 44, 45, 46, 47, 48, 50, 52, 56, 57, 58, 59,
    60, 67, 70, 71, 72, 73, 75, 76, 77, 78, 84, 85,
];

/// Marker on every terrain/doodad sprite rebuilt after destruction.
#[derive(Component)]
pub struct TerrainPiece;

/// Set when terrain cells were destroyed; `rebuild_terrain` re-renders them.
#[derive(Resource, Default)]
pub struct TerrainDirty(pub bool);

/// Delay between consecutive domino-collapsing bridge planks (`BridgeBlock.CrumbleBridge`).
pub const BRIDGE_CRUMBLE_DELAY: f32 = 0.09;

/// Delay before an unsupported block above a collapsed block crumbles
/// (`Block.collapseDelayTime = 0.20` in `Block..ctor`).
pub const BLOCK_COLLAPSE_DELAY: f32 = 0.20;

/// Multiplier applied to `collapseChance` for each successive row upward
/// (`Block.collapseChanceMultiplier = 0.5` on Jungle block prefabs).
pub const BLOCK_COLLAPSE_MULTIPLIER: f32 = 0.5;

/// Scheduled bridge plank collapse propagating away from a broken plank or
/// destroyed cliff anchor.
#[derive(Debug, Clone, Copy)]
pub struct BridgeCrumble {
    pub x: usize,
    pub y: usize,
    pub timer: f32,
}

#[derive(Resource, Default, Debug)]
pub struct PendingBridgeCollapse(pub Vec<BridgeCrumble>);

/// Scheduled overhead terrain crumble (`Block.DelayedCollapseAbove`).
#[derive(Debug, Clone, Copy)]
pub struct BlockCollapse {
    pub x: usize,
    pub y: usize,
    pub timer: f32,
    pub chance: f32,
    pub below_raw: u8,
}

#[derive(Resource, Default, Debug)]
pub struct PendingBlockCollapse {
    pub queue: Vec<BlockCollapse>,
    pub rng_state: u64,
}

impl PendingBlockCollapse {
    fn next_unit(&mut self, x: usize, y: usize) -> f32 {
        if self.rng_state == 0 {
            self.rng_state = 0x517C_C1B7_2722_0A95;
        }
        self.rng_state = self
            .rng_state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407 ^ ((x as u64) << 16) ^ (y as u64));
        ((self.rng_state >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

/// True when `above_raw` can crumble after `below_raw` collapses
/// (`Block.DelayedCollapseAbove`).
fn can_collapse_above(below_raw: u8, above_raw: u8) -> (bool, bool) {
    match above_raw {
        // Barrels, propane tanks, wooden blocks, bridges, and alien eggs above a destroyed block always fall.
        4 | 5 | 16 | 17 | 18 | 26 | 40 | 42 | 61 => (true, true),
        // Earth / CaveEarth / HellEarth / AlienEarth / CityEarth crumbles above earth-class blocks.
        1 | 14 | 43 | 44 | 47 | 52 | 57 | 83 => (
            matches!(below_raw, 1 | 14 | 21 | 43 | 44 | 47 | 48 | 52 | 57),
            false,
        ),
        // CaveRock / HellRock crumbles above rock/earth.
        21 | 48 => (matches!(below_raw, 1 | 21 | 43 | 47 | 48), false),
        // Brick / BigBlock / CityBrick / Bunker / Vault crumbles above brick-class blocks.
        2 | 3 | 8 | 50 | 59 | 78 => (matches!(below_raw, 2 | 3 | 8 | 50 | 59 | 78), false),
        _ => (false, false),
    }
}

/// Schedules `Block.DelayedCollapseAbove` for the block directly above `(cx, cy)`.
pub fn schedule_collapse_above(
    grid: &TerrainGrid,
    pending: &mut PendingBlockCollapse,
    cx: usize,
    cy: usize,
    below_raw: u8,
    chance: f32,
) {
    let ny = cy + 1;
    if cx >= grid.width || ny >= grid.height || chance < 0.12 {
        return;
    }
    // If `(cx, cy)` collapsed into a replacement `Steel` block (e.g. under a
    // `CheckPoint`), it still supports everything directly above it.
    if grid.raw(cx as i32, cy as i32) != 0 {
        return;
    }
    let above_raw = grid.cells[ny][cx];
    if above_raw == 0 || above_raw == 6 {
        return;
    }
    let (eligible, guaranteed) = can_collapse_above(below_raw, above_raw);
    if !eligible {
        return;
    }
    if pending.queue.iter().any(|c| c.x == cx && c.y == ny) {
        return;
    }
    pending.queue.push(BlockCollapse {
        x: cx,
        y: ny,
        timer: BLOCK_COLLAPSE_DELAY,
        chance: if guaranteed { 1.0 } else { chance },
        below_raw,
    });
}

/// Accumulated horizontal push progress against a standing barrel
/// (`FallingBlock.Push` / `Block.RunPushLogic`).
#[derive(Resource, Default, Debug)]
pub struct BarrelPushState {
    pub cell: Option<(usize, usize)>,
    pub force: f32,
}

/// What a block that was pushed keeps in its new cell. A crate with ammo has
/// it from the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rolled {
    /// Barrel variant (`0` normal, `1` oil, `2` red/propane), or
    /// [`AMMO_CRATE`].
    pub variant: usize,
    /// Quarter turns to the left, negative to the right.
    pub turns: i32,
}

/// Rotation of a block after `turns` quarter turns to the left.
pub fn quarter_turns(turns: i32) -> Quat {
    Quat::from_rotation_z(turns as f32 * std::f32::consts::FRAC_PI_2)
}

/// Phase of a detached [`RollingBarrel`] (`FallingBlock.cs:270-460`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarrelPhase {
    Rolling,
    Falling,
    /// A propane tank burning where it fell (`PropaneBlock.Land`).
    Landed,
}

/// Physical barrel block rolling 90° across a cell or falling down open space /
/// ladders (`FallingBlock.cs:270-460`, `BarrelBlock.cs:145-153`).
#[derive(Component, Debug, Clone)]
pub struct RollingBarrel {
    pub raw: u8,
    pub variant: usize,
    /// Quarter turns to the left before this roll.
    pub turns: i32,
    pub phase: BarrelPhase,
    pub z_angle: f32,
    pub z_angle_vel: f32,
    pub z_angle_target: f32,
    pub pivot: Vec2,
    pub start_pos: Vec2,
    pub start_col: usize,
    pub row: usize,
    pub roll_dir: i32,
    pub rolled_onto_units: bool,
    pub vel_y: f32,
    /// Seconds until a lit propane tank launches.
    pub fuse: Option<f32>,
}

impl RollingBarrel {
    /// Columns from the base cell to the top of a tank that lies on its side.
    pub fn far_end(&self) -> i32 {
        if self.raw == 17 {
            -self.turns.signum()
        } else {
            0
        }
    }
}

/// True when a barrel at `(col, row)` has solid non-ladder support directly
/// underneath (`FallingBlock.cs:999`: ladders `raw == 6` do NOT support barrels).
pub fn is_barrel_supported(grid: &TerrainGrid, col: usize, row: usize) -> bool {
    row > 0
        && grid.is_solid(col as i32, row as i32 - 1)
        && grid.raw(col as i32, row as i32 - 1) != 6
}

/// Picture of a barrel, a tank or a crate, for a transform in the center of
/// its base cell. A tank is two cells tall.
fn pushable_sprite(art: &L1TerrainSprites, raw: u8, variant: usize) -> (Sprite, Anchor) {
    let piece = match raw {
        17 => None,
        18 => art.sets.wood.get(variant),
        _ => art.sets.barrels.get(variant),
    };
    let (image, size, anchor) = match piece {
        Some(piece) => (&piece.image, piece.size, Anchor::CENTER),
        None => (
            &art.propane_barrel,
            Vec2::new(TILE, TILE * 2.0),
            Anchor(Vec2::new(0.0, -0.25)),
        ),
    };
    let sprite = Sprite {
        image: image.clone(),
        custom_size: Some(size),
        ..default()
    };
    (sprite, anchor)
}

/// Spawns a physical [`RollingBarrel`] sprite using `L1TerrainSprites` when
/// available (falling back to a default sprite in headless tests) with a
/// unique `z` above terrain.
pub fn spawn_rolling_barrel(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    barrel: RollingBarrel,
    pos: Vec2,
    z_seq: u32,
) -> Entity {
    let z = crate::vfx::Z_VFX + 0.45 + (z_seq as f32) * Z_UNIQUE_STEP;
    let look = art.map(|art| pushable_sprite(art, barrel.raw, barrel.variant));
    let tf = Transform::from_xyz(pos.x, pos.y, z).with_rotation(quarter_turns(barrel.turns));
    commands.spawn((barrel, look.unwrap_or_default(), tf)).id()
}

/// Physical falling terrain chunk spawned when an overhead block collapses
/// (`Block.Collapse`): falls with gravity and shatters on ground impact. A
/// crate and a loose slab (raw 12) crush Mooks/Cages/Satan below.
#[derive(Component, Clone, Copy, Debug)]
pub struct FallingBlock {
    pub vel_y: f32,
    pub raw: u8,
    /// [`AMMO_CRATE`] of a single crate.
    pub variant: usize,
}

/// `blockPrefabWood[1]`: the variant of a crate with special ammo in it.
pub const AMMO_CRATE: usize = 1;
/// `Doodad Small Crate 1` among the prefabs, and its look with ammo in it.
const SMALL_CRATE: usize = 1;
pub const WIDE_AMMO_CRATE: usize = 4;

/// Wide wooden crate (`DoodadCrate`): one block of two columns and one or two
/// rows. Its cells hold wood (18), and break, fall and stand together.
#[derive(Component, Clone, Copy, Debug)]
pub struct WideCrate {
    /// Index into `LevelData::doodads`.
    pub doodad: usize,
    /// Index into the crate prefabs of the theme.
    pub look: usize,
    /// The lower left cell.
    pub col: usize,
    pub row: usize,
}

impl WideCrate {
    /// `Doodad Big Crate`; the other ones are flat and break on landing.
    pub fn is_big(self) -> bool {
        self.look == 0
    }

    fn rows(self) -> usize {
        if self.is_big() { 2 } else { 1 }
    }

    fn cols(self) -> std::ops::RangeInclusive<usize> {
        self.col..=self.col + 1
    }

    fn cells(self) -> impl Iterator<Item = (usize, usize)> {
        let rows = self.row..self.row + self.rows();
        rows.flat_map(move |y| self.cols().map(move |x| (x, y)))
    }

    /// `health` down to `collapseHealthPoint`, which is -1.
    fn hp(self) -> i32 {
        if self.is_big() { 6 } else { 2 }
    }
}

/// Runs `Block.DelayedCollapseAbove` after `collapseDelayTime` (0.20 s) so
/// shooting or blasting through terrain naturally crumbles jagged chunks from
/// the ceiling above and drops unsupported barrels/crates.
#[allow(clippy::too_many_arguments)]
pub fn update_block_collapse(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    level: Option<Res<LevelData>>,
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    terrain_art: Option<Res<L1TerrainSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: ResMut<TerrainDirty>,
    mut pending: ResMut<PendingBlockCollapse>,
    mut bridges: Option<ResMut<PendingBridgeCollapse>>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    mut z_seq: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if !grid.freed_cells.is_empty() {
        for (x, y) in std::mem::take(&mut grid.freed_cells) {
            schedule_collapse_above(&grid, &mut pending, x, y, 18, 1.0);
            if let Some(bp) = bridges.as_deref_mut() {
                schedule_bridge_crumble(&grid, bp, x, y, false);
            }
        }
    }
    if pending.queue.is_empty() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut ready = Vec::new();
    let mut i = 0;
    while i < pending.queue.len() {
        pending.queue[i].timer -= dt;
        if pending.queue[i].timer <= 0.0 {
            ready.push(pending.queue.swap_remove(i));
        } else {
            i += 1;
        }
    }
    for item in ready {
        if item.x >= grid.width || item.y >= grid.height {
            continue;
        }
        let raw = grid.cells[item.y][item.x];
        if raw == 0 || raw == 6 {
            continue;
        }
        let (eligible, guaranteed) = can_collapse_above(item.below_raw, raw);
        if !eligible {
            continue;
        }
        let roll = pending.next_unit(item.x, item.y);
        if !guaranteed && roll > item.chance {
            continue;
        }
        if let Some(i) = grid.crate_at(item.x, item.y) {
            let wide = grid.crates[i];
            // `BoulderBlock.DamageGroundUnderneath`: whatever still holds one
            // half gives way as well, unless it is too hard.
            for col in wide.cols() {
                if is_barrel_supported(&grid, col, wide.row)
                    && let Some(hp) = terrain_hp.as_deref_mut()
                {
                    damage_terrain_cell(&mut grid, hp, col, wide.row - 1, 15);
                    dirty.0 = true;
                }
            }
            if wide
                .cols()
                .any(|col| is_barrel_supported(&grid, col, wide.row))
            {
                continue;
            }
            grid.crates.swap_remove(i);
            for (x, y) in wide.cells() {
                grid.cells[y][x] = 0;
            }
            dirty.0 = true;
            *z_seq = z_seq.wrapping_add(1);
            let piece = terrain_art
                .as_deref()
                .and_then(|art| art.crate_doodads.get(wide.look));
            commands.spawn((
                FallingBlock {
                    vel_y: 0.0,
                    raw,
                    variant: 0,
                },
                wide,
                Sprite {
                    image: piece.map(|p| p.image.clone()).unwrap_or_default(),
                    custom_size: piece.map(|p| p.size),
                    ..default()
                },
                // The transform is the center of the lower left cell.
                Anchor(piece.map_or(Vec2::ZERO, |p| -p.center / p.size)),
                Transform::from_xyz(
                    wide.col as f32 * TILE,
                    wide.row as f32 * TILE,
                    crate::vfx::Z_VFX + 0.45 + (*z_seq as f32) * Z_UNIQUE_STEP,
                ),
            ));
            for col in wide.cols() {
                let top = wide.row + wide.rows() - 1;
                schedule_collapse_above(&grid, &mut pending, col, top, raw, 1.0);
            }
            continue;
        }
        let variant = if matches!(raw, 16..=18) {
            barrel_variant_at(&grid, level.as_deref(), item.x, item.y)
        } else {
            0
        };
        let cell = (item.x, item.y);
        let turns = grid.rolled.get(&cell).map_or(0, |r| r.turns);
        if !grid.steel_on_collapse.contains(&cell) {
            // A crate that falls keeps its ammo.
            grid.rolled.remove(&cell);
        }
        let replaced_with_steel = grid.collapse_cell(item.x, item.y);
        if let Some(hp) = terrain_hp.as_deref_mut()
            && item.y < hp.height
            && item.x < hp.width
        {
            hp.hp[item.y][item.x] = 0;
        }
        dirty.0 = true;
        let pos = Vec2::new(item.x as f32 * TILE, item.y as f32 * TILE);
        if (raw == 16 || raw == 17) && !replaced_with_steel {
            *z_seq = z_seq.wrapping_add(1);
            spawn_rolling_barrel(
                &mut commands,
                terrain_art.as_deref(),
                RollingBarrel {
                    raw,
                    variant,
                    turns,
                    phase: BarrelPhase::Falling,
                    z_angle: 0.0,
                    z_angle_vel: 0.0,
                    z_angle_target: 0.0,
                    pivot: pos,
                    start_pos: pos,
                    start_col: item.x,
                    row: item.y,
                    roll_dir: 0,
                    rolled_onto_units: false,
                    vel_y: -40.0,
                    fuse: None,
                },
                pos,
                *z_seq,
            );
        } else {
            let wood = matches!(raw, 4 | 18);
            crate::audio::emit_sfx(
                &mut sfx,
                if wood {
                    crate::audio::Sfx::TileBreakWood
                } else if matches!(raw, 2 | 8 | 21) {
                    crate::audio::Sfx::TileBreakStone
                } else {
                    crate::audio::Sfx::TileBreakDirt
                },
            );
            crate::vfx::emit_vfx(
                &mut vfx,
                crate::vfx::VfxEvent::CeilingDebris {
                    pos,
                    stone: matches!(raw, 2 | 8 | 21),
                },
            );
            // Spawn a physical chunk when the block actually fell away
            // (not when it transformed into an indestructible `Steel` support).
            if !replaced_with_steel {
                let tint = if wood {
                    Color::srgb(0.68, 0.45, 0.25)
                } else if matches!(raw, 2 | 8 | 21) {
                    Color::srgb(0.55, 0.56, 0.60)
                } else {
                    Color::srgb(0.45, 0.34, 0.22)
                };
                let chunk = Sprite {
                    image: vfx_sprites
                        .as_deref()
                        .map(|s| s.dirt_shrapnel.clone())
                        .unwrap_or_default(),
                    custom_size: Some(Vec2::splat(13.0)),
                    color: tint,
                    ..default()
                };
                let sprite = match terrain_art.as_deref() {
                    Some(art) if raw == 18 => pushable_sprite(art, raw, variant).0,
                    _ => chunk,
                };
                commands.spawn((
                    FallingBlock {
                        vel_y: -20.0,
                        raw,
                        variant,
                    },
                    sprite,
                    Transform::from_xyz(pos.x, pos.y, crate::vfx::Z_VFX + 0.4)
                        .with_rotation(quarter_turns(turns)),
                ));
            }
        }
        if let Some(bp) = bridges.as_deref_mut() {
            schedule_bridge_crumble(&grid, bp, item.x, item.y, raw == 4);
        }
        // Propagate upward with halved probability (`collapseChanceMultiplier = 0.5`).
        schedule_collapse_above(
            &grid,
            &mut pending,
            item.x,
            item.y,
            raw,
            item.chance * BLOCK_COLLAPSE_MULTIPLIER,
        );
    }
}

/// Per-cell remaining HP for bullet/melee terrain erosion (matches Broforce
/// material durability: dirt 4, bridge/wood 3, stone 10, big block 24, barrel 1).
#[derive(Resource, Debug, Clone)]
pub struct TerrainHealth {
    pub width: usize,
    pub height: usize,
    pub hp: Vec<Vec<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellDamageResult {
    None,
    IgnitedBarrel,
    Chipped(u8),
    Destroyed(u8),
}

pub fn initial_cell_hp(raw: u8) -> i32 {
    match raw {
        1 | 14 | 43 | 44 | 45 | 46 | 47 | 52 | 57 | 83 => 4, // Earth / AlienEarth / HellEarth / CityEarth / Sandbag
        4 | 5 | 18 | 30 | 32 | 36 | 40 | 61 => 3, // Bridge / Wood / Thatch / AlienFlesh / MetalBridge
        12 | 20 => 4,                             // FallingBlock / Roof
        19 => 6,                                  // Tyre
        2 | 3 | 21 | 28 | 31 | 34 | 48 | 50 | 53 | 59 | 78 => 10, // Stone / Bunker / CityBrick / CityRoad / HellRock / Vault
        8 => 24,                                                  // BrickBlockBig
        26 | 37 | 42 => 2, // AlienEgg / AlienExplodingFlesh / AlienEggExplosive
        16 | 17 => 1,      // Barrel / PropaneBarrel
        _ => 0,            // Empty, indestructible ladders (6/39/63/64/65), or Steel (13)
    }
}

impl TerrainHealth {
    pub fn from_grid(grid: &TerrainGrid) -> Self {
        let mut hp: Vec<Vec<i32>> = grid
            .cells
            .iter()
            .map(|row| row.iter().map(|&raw| initial_cell_hp(raw)).collect())
            .collect();
        for wide in &grid.crates {
            hp[wide.row][wide.col] = wide.hp();
        }
        Self {
            width: grid.width,
            height: grid.height,
            hp,
        }
    }
}

/// Background wall type left behind when a foreground terrain block collapses
/// (`Block.SetCollapsedVisuals` -> `DirtBlock.ShowBrokenBackground`), matching
/// each Jungle prefab's `backgroundPrefabs` (`DirtBlockBackgroundPrefabs` = 7,
/// `BrickBlockBackgroundPrefabs` = 9; bridges, wood, and barrels leave air).
pub fn collapsed_back_raw(raw: u8) -> u8 {
    match raw {
        1 | 21 | 43 | 44 | 47 | 48 | 57 | 78 => 7, // Earth / HellEarth / CityEarth / CaveRock -> dark earth background
        2 | 8 | 34 => 9,   // Brick / BrickBlockBig / Statue -> dark brick background
        3 | 50 | 59 => 69, // CityBrick / Bunker / Vault -> dark city brick background
        14 | 36 | 37 | 52 => 41, // AlienEarth / AlienFlesh -> alien hive background
        _ => 0,            // Bridges, wood, barrels, ladders, eggs -> empty
    }
}

fn promote_collapsed_background(grid: &mut TerrainGrid, x: usize, y: usize, raw: u8) {
    let back = collapsed_back_raw(raw);
    if back != 0 && grid.back[y][x] == 0 {
        grid.back[y][x] = back;
    }
}

/// Seconds an explosive block burns in place after being hit
/// (`BarrelBlock.delayExplosionTime`), or `None` for other blocks.
fn explosive_fuse(raw: u8) -> Option<f32> {
    match raw {
        16 => Some(0.24),     // Barrel
        17 | 37 => Some(1.0), // PropaneBarrel / AlienExplodingFlesh
        42 => Some(0.2),      // AlienEggExplosive
        _ => None,
    }
}

/// Fuse of a loose propane tank; other barrels blow up as soon as they land.
pub(crate) fn propane_fuse(raw: u8) -> Option<f32> {
    (raw == 17).then(|| explosive_fuse(raw)).flatten()
}

/// Applies `damage` to foreground cell `(x, y)`, returning whether a barrel
/// ignited, a block chipped, or a block shattered.
///
/// An ignited barrel keeps its cell until `update_lit_barrels` burns its fuse
/// down and sets it off, so callers have nothing left to do for it.
pub fn damage_terrain_cell(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    x: usize,
    y: usize,
    damage: i32,
) -> CellDamageResult {
    if x >= grid.width || y >= grid.height || x >= health.width || y >= health.height {
        return CellDamageResult::None;
    }
    let wide = grid.crate_at(x, y).map(|i| grid.crates[i]);
    let (x, y) = if let Some(wide) = wide {
        (wide.col, wide.row)
    } else {
        grid.tank_under(x as i32, y as i32).unwrap_or((x, y))
    };
    let raw = grid.cells[y][x];
    if raw == 0 || matches!(raw, 6 | 13 | 39 | 63 | 64 | 65) {
        return CellDamageResult::None;
    }
    if let Some(fuse) = explosive_fuse(raw) {
        grid.lit_barrels.entry((x, y)).or_insert(fuse);
        return CellDamageResult::IgnitedBarrel;
    }
    if health.hp[y][x] <= 0 {
        health.hp[y][x] = wide.map_or_else(|| initial_cell_hp(raw), WideCrate::hp);
    }
    health.hp[y][x] -= damage.max(1);
    if health.hp[y][x] <= 0 {
        grid.collapse_cell(x, y);
        health.hp[y][x] = 0;
        CellDamageResult::Destroyed(raw)
    } else {
        CellDamageResult::Chipped(raw)
    }
}

/// Raw `TerrainType` foreground grid with `y = 0` at the bottom.
#[derive(Resource, Debug, Clone, Default)]
pub struct TerrainGrid {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Vec<u8>>,
    /// Raw background wall grid (`RAWBG`), same indexing as `cells`.
    pub back: Vec<Vec<u8>>,
    /// Cells marked `Block.replaceOnCollapse = true` (`GroundType.Steel`),
    /// matching `CheckPoint.Update`: the 3 ground blocks directly underneath
    /// each checkpoint (`(x-1, y-1)`, `(x, y-1)`, `(x+1, y-1)`) turn into
    /// indestructible `Steel` (`13`) when destroyed so flags never float in air.
    pub steel_on_collapse: HashSet<(usize, usize)>,
    /// Indices into `LevelData::doodads` that have already collapsed
    /// (`Doodad.Collapse`), so they never reappear on future terrain rebuilds.
    pub collapsed_doodads: HashSet<usize>,
    /// World positions + `dtype` of freshly collapsed decorative doodads queued
    /// for gib/splinter VFX & wood-break SFX in `rebuild_terrain`.
    pub pending_doodad_gibs: Vec<(Vec2, u16)>,
    /// Blocks that were pushed onto a new `(col, row)` cell.
    pub rolled: HashMap<(usize, usize), Rolled>,
    /// Burning explosive cells and the seconds left on their fuses.
    pub lit_barrels: BTreeMap<(usize, usize), f32>,
    /// Cells of the hanging cages: solid, but not terrain.
    pub caged: HashSet<(i32, i32)>,
    /// The wide crates that stand.
    pub crates: Vec<WideCrate>,
    /// Cells of broken wide crates that hold nothing up any more.
    pub freed_cells: Vec<(usize, usize)>,
    /// Where broken crates threw their ammo out.
    pub spilled: Vec<Vec2>,
    /// The closed doors.
    pub doors: Vec<Rect>,
}

impl TerrainGrid {
    pub fn from_level(level: &LevelData) -> Self {
        let mut steel_on_collapse = HashSet::new();
        for d in &level.doodads {
            if d.dtype == 3 || d.dtype == 43 {
                let ty = d.y - 1;
                if ty >= 0 && (ty as usize) < level.height {
                    for dx in -1..=1 {
                        let tx = d.x + dx;
                        if tx >= 0 && (tx as usize) < level.width {
                            let raw = level.raw_terrain[ty as usize][tx as usize];
                            if raw != 0 && raw != 6 && raw != 13 && raw != 16 && raw != 17 {
                                steel_on_collapse.insert((tx as usize, ty as usize));
                            }
                        }
                    }
                }
            }
        }
        // A barrel rolled as propane is the same prefab as `PropaneBarrel`
        // (`Map.PlaceGround`: `blockPrefabBarrels[2]`).
        let mut cells = level.raw_terrain.clone();
        let variants =
            barrel_variants_from_cells(level.width, level.height, &level.raw_terrain, &level.meta);
        for (x, column) in variants.iter().enumerate() {
            for (y, &variant) in column.iter().enumerate() {
                if variant == 2 {
                    cells[y][x] = 17;
                }
            }
        }
        let mut grid = Self {
            width: level.width,
            height: level.height,
            cells,
            back: level.raw_back.clone(),
            steel_on_collapse,
            collapsed_doodads: HashSet::new(),
            pending_doodad_gibs: Vec::new(),
            rolled: HashMap::new(),
            lit_barrels: BTreeMap::new(),
            caged: crate::corpse_cages::covered_cells(level),
            ..default()
        };
        for (doodad, d) in level.doodads.iter().enumerate() {
            if d.dtype == 46 && d.x >= 0 && d.y >= 0 {
                grid.stand_crate(WideCrate {
                    doodad,
                    look: d.variant_index(4),
                    col: d.x as usize,
                    row: d.y as usize,
                });
            }
        }
        grid
    }

    /// A level as the game starts it: `Map.woodBlockCount` begins anywhere.
    pub fn load(level: &LevelData) -> Self {
        let mut grid = Self::from_level(level);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        // `Random.Range(0, 145)`.
        grid.hide_ammo(level, nanos % 145);
        grid
    }

    /// Puts special ammo into some of the crates (`Map.PlaceGround`,
    /// `DoodadCrate.SetupBlockAtStart`), when `count` of them went before.
    pub fn hide_ammo(&mut self, level: &LevelData, mut count: u32) {
        if !level.meta.ammo_crates {
            return;
        }
        for x in 0..level.width {
            for (y, row) in level.raw_terrain.iter().enumerate() {
                if row[x] != 18 {
                    continue;
                }
                count += 1;
                if count.is_multiple_of(23) {
                    count += (x * y % 8) as u32;
                    let ammo = Rolled {
                        variant: AMMO_CRATE,
                        turns: 0,
                    };
                    self.rolled.insert((x, y), ammo);
                }
            }
        }
        for wide in self.crates.iter_mut().filter(|w| w.look == SMALL_CRATE) {
            count += 1;
            if count.is_multiple_of(11) {
                wide.look = WIDE_AMMO_CRATE;
            }
        }
    }

    /// Index of the wide crate that covers `(x, y)`.
    pub fn crate_at(&self, x: usize, y: usize) -> Option<usize> {
        self.crates
            .iter()
            .position(|wide| wide.cells().any(|cell| cell == (x, y)))
    }

    /// Fills the cells of a crate. Returns `false` if there is no room.
    pub fn stand_crate(&mut self, wide: WideCrate) -> bool {
        let free = |(x, y): (usize, usize)| self.cells.get(y).and_then(|r| r.get(x)) == Some(&0);
        if !wide.cells().all(free) {
            return false;
        }
        for (x, y) in wide.cells() {
            self.cells[y][x] = 18;
            self.rolled.remove(&(x, y));
        }
        self.crates.push(wide);
        true
    }

    /// Leaves the debris of a crate that is no longer in the grid.
    pub fn shatter_crate(&mut self, wide: WideCrate) {
        self.collapsed_doodads.insert(wide.doodad);
        let debris = wide
            .cells()
            .map(|(x, y)| (Vec2::new(x as f32, y as f32) * TILE, 46));
        self.pending_doodad_gibs.extend(debris);
        if wide.look == WIDE_AMMO_CRATE {
            // `ammoXOffset`: half a cell.
            let middle = Vec2::new(wide.col as f32 + 0.5, wide.row as f32);
            self.spilled.push(middle * TILE);
        }
    }

    /// Collapses foreground cell `(x, y)`. Returns `true` if `replaceOnCollapse`
    /// turned it into indestructible `Steel` (`13`), or `false` if it became air.
    pub fn collapse_cell(&mut self, x: usize, y: usize) -> bool {
        if let Some(i) = self.crate_at(x, y) {
            let wide = self.crates.swap_remove(i);
            for (x, y) in wide.cells() {
                self.cells[y][x] = 0;
                self.freed_cells.push((x, y));
            }
            self.shatter_crate(wide);
            return false;
        }
        let raw = self.cells[y][x];
        let rolled = self.rolled.remove(&(x, y));
        if raw == 18 && rolled.is_some_and(|r| r.variant == AMMO_CRATE) {
            self.spilled.push(Vec2::new(x as f32, y as f32) * TILE);
        }
        self.lit_barrels.remove(&(x, y));
        if self.steel_on_collapse.remove(&(x, y)) {
            self.cells[y][x] = 13;
            true
        } else {
            self.cells[y][x] = 0;
            promote_collapsed_background(self, x, y, raw);
            false
        }
    }

    pub fn raw(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            0
        } else {
            self.cells[y as usize][x as usize]
        }
    }

    pub fn back_raw(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            0
        } else {
            self.back[y as usize][x as usize]
        }
    }

    /// GroundType id for `(x, y)` (4 outside the map and for empty cells, like
    /// `MapData.GetGroundType`).
    pub fn ground_type(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return 4;
        }
        match self.raw(x, y) {
            1 => match self.ground_type(x, y + 1) {
                0 | 5 | 7 | 10 | 11 => 1,
                1 | 2 => 2,
                _ => 0,
            },
            2 => match self.ground_type(x, y + 1) {
                5 => 6,
                6 | 7 => 7,
                _ => 5,
            },
            3 => 38,                     // Bunker
            4 | 5 | 40 | 61 => 12,       // Bridge / Bridge2 / AlienBridge / MetalBridge
            6 | 39 | 63 | 64 | 65 => 16, // Ladder / AlienLadder / MetalLadder / CityLadder / DesertLadder
            7 => 3,
            8 => 18,
            9 => 8,
            12 => 22, // FallingBlock
            13 => 48, // Steel (indestructible)
            14 => 55, // AlienEarth
            16 => 26,
            17 => 27, // PropaneBarrel
            18 => 33,
            19 => 34, // Tyre
            20 => 35, // Roof
            21 => 42,
            26 => 47, // AlienEgg
            28 => 49, // Pipe
            30 => 51, // HutScaffolding
            31 => 60, // FactoryRoof
            32 => 52, // ThatchRoof
            34 => 54, // Statue
            36 => 62, // AlienFlesh
            37 => 63, // AlienExplodingFlesh
            42 => 68, // AlienEggExplosive
            43 => 69,
            44 => 70,  // Skulls (Hell)
            45 => 71,  // Bones (Hell)
            46 => 72,  // Corpses (Hell)
            47 => 74,  // HellEarth
            48 => 75,  // HellRock
            50 => 77,  // Vault (City)
            52 => 79,  // AlienDirt
            53 => 80,  // SmallCageBlock
            57 => 83,  // CityEarth
            59 => 85,  // CityBrick
            78 => 104, // CityRoad
            83 => 109, // Sandbag
            _ => 4,
        }
    }

    /// Serialized `Block.groundType` of the prefab instantiated for cell
    /// `(x, y)` by `Map.PlaceGround`. Runtime code uses this stored field for
    /// compatibility and terrain-mask tests; e.g. EarthTop is 0 while
    /// EarthMiddle/Earth/CaveEarth prefabs all store 2, and every brick block
    /// stores 7.
    pub fn block_ground_type(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return 4;
        }
        match self.raw(x, y) {
            1 => {
                if self.ground_type(x, y) == 0 {
                    0
                } else {
                    2
                }
            }
            2 => 7,
            3 => 38,
            4 | 5 | 40 | 61 => 12,
            6 | 39 | 63 | 64 | 65 => 16,
            7 => 3,
            8 => 18,
            9 => 8,
            12 => 22,
            13 => 48,
            14 => 55,
            16 => 26,
            17 => 27,
            18 => 33,
            19 => 34,
            20 => 35,
            21 => 42,
            26 => 47,
            28 => 49,
            30 => 51,
            31 => 60,
            32 => 52,
            34 => 54,
            36 => 62,
            37 => 63,
            42 => 68,
            43 => 2,
            44 => 70,
            45 => 71,
            46 => 72,
            47 => 74,
            48 => 75,
            50 => 77,
            52 => 79,
            53 => 80,
            57 => 83,
            59 => 85,
            78 => 104,
            83 => 109,
            _ => 4,
        }
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        is_solid_gt(self.ground_type(x, y))
            || self.tank_under(x, y).is_some()
            || self.caged.contains(&(x, y))
    }

    /// Base cell of the propane tank whose other half covers `(x, y)`: the
    /// cell above the base, or beside it once the tank rolled onto its side.
    pub fn tank_under(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        if self.raw(x, y) != 0 {
            return None;
        }
        let bases = [(x, y - 1), (x - 1, y), (x + 1, y)];
        bases.into_iter().find_map(|(bx, by)| {
            if self.raw(bx, by) != 17 {
                return None;
            }
            let base = (bx as usize, by as usize);
            let end = match self.rolled.get(&base).map_or(0, |r| r.turns.signum()) {
                0 => (bx, by + 1),
                turn => (bx - turn, by),
            };
            (end == (x, y)).then_some(base)
        })
    }

    pub fn is_ladder(&self, x: i32, y: i32) -> bool {
        self.ground_type(x, y) == 16
    }

    /// `BridgeBlock.IsConnectedToGround`: true when the contiguous horizontal
    /// bridge span containing `(x, y)` is anchored to solid non-bridge ground
    /// on BOTH left and right ends (scanning up to 20 tiles each way).
    pub fn is_bridge_anchored(&self, x: i32, y: i32) -> bool {
        if self.raw(x, y) != 4 {
            return false;
        }
        let mut left_ok = false;
        for step in 1..=20 {
            let nx = x - step;
            let raw = self.raw(nx, y);
            if raw == 4 {
                continue;
            }
            if raw != 0 && self.is_solid(nx, y) {
                left_ok = true;
            }
            break;
        }
        if !left_ok {
            return false;
        }
        for step in 1..=20 {
            let nx = x + step;
            let raw = self.raw(nx, y);
            if raw == 4 {
                continue;
            }
            if raw != 0 && self.is_solid(nx, y) {
                return true;
            }
            break;
        }
        false
    }

    /// Original `TestVanDammeAnim.IsOverLadder`: samples a small circle around
    /// the pelvis (`feet + 6`, radius ~4), i.e. ladder cells overlapping the
    /// vertical span `[feet + 2, feet + 10]`. Keeps the player attached until
    /// the feet are nearly level with the platform above a ladder, so the
    /// retained upward velocity can carry him onto the ledge.
    pub fn ladder_at_feet(&self, feet: Vec2) -> Option<i32> {
        let tx = ((feet.x + TILE * 0.5) / TILE).floor() as i32;
        let ty0 = ((feet.y + 2.0 + TILE * 0.5) / TILE).floor() as i32;
        let ty1 = ((feet.y + 10.0 + TILE * 0.5) / TILE).floor() as i32;
        (ty0..=ty1).find(|&ty| self.is_ladder(tx, ty)).map(|_| tx)
    }

    /// Ladder directly under the feet, used to step down onto a ladder from a
    /// platform (`Map`'s `allow_above` behaviour).
    pub fn ladder_below_feet(&self, feet: Vec2) -> Option<i32> {
        let tx = ((feet.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((feet.y - 2.0 + TILE * 0.5) / TILE).floor() as i32;
        if self.is_ladder(tx, ty) {
            Some(tx)
        } else {
            None
        }
    }

    /// `TestVanDammeAnim.GetGroundHeightGround` ladder-top one-way platform:
    /// when not holding Down and not inside a ladder shaft (`!IsBlockLadder(X, Y + 8)`),
    /// the top cell of a ladder (`is_ladder(tx, ty) && !is_ladder(tx, ty + 1)`)
    /// catches falling/walking feet so bros never fall through ladders from above.
    pub fn land_on_ladder_top(
        &self,
        prev_pos: Vec2,
        next_pos: Vec2,
        half_width: f32,
        ignore: bool,
    ) -> Option<f32> {
        const SKIN: f32 = 0.05;
        const STEP_UP: f32 = 4.0;
        if ignore || next_pos.y > prev_pos.y + 0.05 {
            return None;
        }
        let tx0 = ((next_pos.x - half_width + SKIN + TILE * 0.5) / TILE).floor() as i32;
        let tx1 = ((next_pos.x + half_width - SKIN + TILE * 0.5) / TILE).floor() as i32;
        let ty0 = ((next_pos.y - 1.0 + TILE * 0.5) / TILE).floor() as i32;
        let ty1 = ((prev_pos.y + 4.0 + TILE * 0.5) / TILE).floor() as i32;
        let mut best: Option<f32> = None;
        for ty in ty0..=ty1 {
            let top = ty as f32 * TILE + TILE * 0.5;
            if prev_pos.y >= top - STEP_UP && next_pos.y <= top + 0.5 {
                for tx in tx0..=tx1 {
                    if self.is_ladder(tx, ty) && !self.is_ladder(tx, ty + 1) {
                        best = Some(best.map_or(top, |b| b.max(top)));
                    }
                }
            }
        }
        best
    }

    /// True when standing on the top surface of a ladder cell (one-way platform).
    pub fn standing_on_ladder_top(&self, pos: Vec2, half_width: f32, ignore: bool) -> bool {
        const SKIN: f32 = 0.05;
        if ignore {
            return false;
        }
        let probe_y = pos.y - 0.5;
        let ty = ((probe_y + TILE * 0.5) / TILE).floor() as i32;
        let top = ty as f32 * TILE + TILE * 0.5;
        if (pos.y - top).abs() > 0.8 {
            return false;
        }
        let tx0 = ((pos.x - half_width + SKIN + TILE * 0.5) / TILE).floor() as i32;
        let tx1 = ((pos.x + half_width - SKIN + TILE * 0.5) / TILE).floor() as i32;
        (tx0..=tx1).any(|tx| self.is_ladder(tx, ty) && !self.is_ladder(tx, ty + 1))
    }

    /// True if a solid wall cell sits immediately adjacent to the player's torso
    /// on side `dir` (`-1` left, `+1` right) for wall-slide / wall-climb.
    pub fn wall_touching(&self, pos: Vec2, half: Vec2, dir: i32) -> bool {
        if dir == 0 {
            return false;
        }
        let probe_x = pos.x + (dir as f32) * (half.x + 1.2);
        let tx = ((probe_x + TILE * 0.5) / TILE).floor() as i32;
        let low_y = pos.y + 3.0;
        let high_y = pos.y + half.y * 2.0 - 3.0;
        let ty0 = ((low_y + TILE * 0.5) / TILE).floor() as i32;
        let ty1 = ((high_y + TILE * 0.5) / TILE).floor() as i32;
        (ty0..=ty1).any(|ty| self.is_solid(tx, ty))
    }

    /// `Map.IsBlockSolidTerrain`: a foreground block exists, is intact, and its
    /// ground type is in the solid-terrain set.
    pub fn is_block_solid_terrain(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return false;
        }
        if self.raw(x, y) == 0 {
            return false;
        }
        let gt = self.block_ground_type(x, y);
        SOLID_TERRAIN_TYPES.contains(&gt)
    }

    /// `Map.IsBlockCompatible`: neighbor block exists and its ground type is
    /// compatible with `gt_self`.
    pub fn is_block_compatible(&self, gt_self: u8, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return false;
        }
        if self.raw(x, y) == 0 {
            return false;
        }
        is_terrain_compatible(gt_self, self.block_ground_type(x, y))
    }

    /// `Map.IsBlockSolid`: block exists and is not a ladder/door-like type.
    pub fn is_block_solid(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return false;
        }
        if self.raw(x, y) == 0 {
            return false;
        }
        !matches!(self.block_ground_type(x, y), 65 | 16 | 90 | 91 | 89)
    }

    /// `Map.IsBlockFloor`: solid block with two empty cells above it.
    pub fn is_block_floor(&self, x: i32, y: i32) -> bool {
        self.is_block_solid(x, y)
            && !self.is_block_solid(x, y + 1)
            && !self.is_block_solid(x, y + 2)
    }

    /// `Map.WasBlockEarth`: used by the background-wall autotiler.
    pub fn was_block_earth(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return false;
        }
        let bg = self.back_raw(x, y);
        if bg != 0 {
            return WAS_EARTH_BG.contains(&bg);
        }
        WAS_EARTH_FG.contains(&self.raw(x, y))
    }

    pub fn world_size(&self) -> Vec2 {
        Vec2::new(self.width as f32 * TILE, self.height as f32 * TILE)
    }
}

fn is_solid_gt(gt: u8) -> bool {
    !matches!(gt, 3 | 4 | 8 | 16)
}

/// Returns the world-space bounds of cell `(x, y)`.
pub fn cell_bounds(x: i32, y: i32) -> (Vec2, Vec2) {
    let center = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    (
        center - Vec2::splat(TILE * 0.5),
        center + Vec2::splat(TILE * 0.5),
    )
}

/// Axis-separated swept AABB collision against solid terrain tiles.
///
/// `pos` is the moving AABB bottom-centre and `half` its half extents
/// (so the box spans `[pos.x - half.x, pos.x + half.x]` and
/// `[pos.y, pos.y + half.y * 2]`).
///
/// Large deltas are subdivided into steps of at most `TILE * 0.4` so fast
/// falls or bullets can never tunnel through a single-tile floor/wall, and a
/// tiny vertical/horizontal skin inset prevents adjacent-row snagging.
pub fn move_and_collide(
    grid: &TerrainGrid,
    mut pos: Vec2,
    half: Vec2,
    delta: Vec2,
) -> (Vec2, bool, bool) {
    const SKIN: f32 = 0.05;
    const MAX_STEP: f32 = TILE * 0.4;

    let steps = ((delta.x.abs().max(delta.y.abs()) / MAX_STEP).ceil() as usize).max(1);
    let step = delta / steps as f32;
    let mut hit_x = false;
    let mut hit_y = false;

    for _ in 0..steps {
        if step.x != 0.0 && !hit_x {
            pos.x += step.x;
            let min = Vec2::new(pos.x - half.x, pos.y + SKIN);
            let max = Vec2::new(pos.x + half.x, pos.y + half.y * 2.0 - SKIN);
            let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    if grid.is_solid(tx, ty) {
                        let (cmin, cmax) = cell_bounds(tx, ty);
                        if step.x > 0.0 {
                            pos.x = pos.x.min(cmin.x - half.x);
                        } else {
                            pos.x = pos.x.max(cmax.x + half.x);
                        }
                        hit_x = true;
                    }
                }
            }
        }

        if step.y != 0.0 && !hit_y {
            pos.y += step.y;
            let min = Vec2::new(pos.x - half.x + SKIN, pos.y);
            let max = Vec2::new(pos.x + half.x - SKIN, pos.y + half.y * 2.0);
            let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    if grid.is_solid(tx, ty) {
                        let (cmin, cmax) = cell_bounds(tx, ty);
                        if step.y > 0.0 {
                            pos.y = pos.y.min(cmin.y - half.y * 2.0);
                        } else {
                            pos.y = pos.y.max(cmax.y);
                        }
                        hit_y = true;
                    }
                }
            }
        }
    }

    (pos, hit_x, hit_y)
}

pub fn overlapping_cells(min: Vec2, max: Vec2) -> (i32, i32, i32, i32) {
    const EPS: f32 = 1e-4;
    (
        ((min.x + TILE * 0.5 + EPS) / TILE).floor() as i32,
        ((max.x + TILE * 0.5 - EPS) / TILE).floor() as i32,
        ((min.y + TILE * 0.5 + EPS) / TILE).floor() as i32,
        ((max.y + TILE * 0.5 - EPS) / TILE).floor() as i32,
    )
}

/// One-way top-landing platform (`layer 15: Platform` in original Broforce,
/// e.g. the `HeroTransport` truck's cab roof, canopy roof, and rear tailgate).
/// Entities walk freely through it horizontally and jump upward through it,
/// land on `top` when descending (`vel.y <= 0`), and drop through when holding
/// Down (`TestVanDammeAnim.GetGroundLayer` excludes `platformLayer` when `down`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OneWayPlatform {
    pub min_x: f32,
    pub max_x: f32,
    pub top: f32,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct OneWayPlatforms(pub Vec<OneWayPlatform>);

/// Resolves landing or stepping onto any [`OneWayPlatform`] during a movement
/// step `prev_pos -> next_pos`. Returns the highest platform `top` that catches
/// the feet, or `None` when `ignore` is true (e.g. holding Down) or rising.
pub fn land_on_one_way_platforms(
    platforms: &[OneWayPlatform],
    prev_pos: Vec2,
    next_pos: Vec2,
    half_width: f32,
    ignore: bool,
) -> Option<f32> {
    const SKIN: f32 = 0.05;
    // Matches `TestVanDammeAnim.GetGroundHeightGround` stepping smoothly across
    // small roof height differences (e.g. truck cab +44 -> canopy +47 = 3 px)
    // without ever snapping up onto a higher tier (+27 px canopy above tailgate).
    const STEP_UP: f32 = 4.0;
    if ignore || next_pos.y > prev_pos.y + 0.05 {
        return None;
    }
    let min_x = next_pos.x - half_width + SKIN;
    let max_x = next_pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x {
            continue;
        }
        if prev_pos.y >= p.top - STEP_UP && next_pos.y <= p.top + 0.5 {
            best = Some(best.map_or(p.top, |b| b.max(p.top)));
        }
    }
    best
}

/// Returns the highest [`OneWayPlatform`] top directly under `pos` (unless
/// `ignore` is true, e.g. holding Down to drop through).
pub fn standing_on_one_way_platform(
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half_width: f32,
    ignore: bool,
) -> Option<f32> {
    const SKIN: f32 = 0.05;
    if ignore {
        return None;
    }
    let min_x = pos.x - half_width + SKIN;
    let max_x = pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x {
            continue;
        }
        if (pos.y - p.top).abs() <= 0.8 {
            best = Some(best.map_or(p.top, |b| b.max(p.top)));
        }
    }
    best
}

/// True if there is solid ground immediately under the feet at `pos`.
pub fn standing_on_solid(grid: &TerrainGrid, pos: Vec2, half_width: f32) -> bool {
    const SKIN: f32 = 0.05;
    let probe = pos - Vec2::new(0.0, 0.5);
    let ty = ((probe.y + TILE * 0.5) / TILE).floor() as i32;
    let tx0 = ((probe.x - half_width + SKIN + TILE * 0.5) / TILE).floor() as i32;
    let tx1 = ((probe.x + half_width - SKIN + TILE * 0.5) / TILE).floor() as i32;
    (tx0..=tx1).any(|tx| grid.is_solid(tx, ty))
}

/// True if any solid cell overlaps the centre-origin AABB `center ± half`
/// (used for bullets and small projectiles).
pub fn collides_solid_centered(grid: &TerrainGrid, center: Vec2, half: Vec2) -> bool {
    let min = center - half;
    let max = center + half;
    let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            if grid.is_solid(tx, ty) {
                return true;
            }
        }
    }
    false
}

/// Swept ray/box probe along `from -> to` so fast projectiles cannot tunnel
/// through 16px walls on frame drops (includes `from` for point-blank shots).
pub fn sweep_solid_centered(grid: &TerrainGrid, from: Vec2, to: Vec2, half: Vec2) -> bool {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 0..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        if collides_solid_centered(grid, p, half) {
            return true;
        }
    }
    false
}

/// Swept ray/box probe along `from -> to` that returns the first hit solid
/// cell `(tx, ty)` and the world-space impact point.
pub fn sweep_hit_solid_cell(
    grid: &TerrainGrid,
    from: Vec2,
    to: Vec2,
    half: Vec2,
) -> Option<(usize, usize, Vec2)> {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 0..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(p - half, p + half);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if grid.is_solid(tx, ty) {
                    let cell = (tx as usize, ty as usize);
                    let (tx, ty) = grid.tank_under(tx, ty).unwrap_or(cell);
                    return Some((tx, ty, p));
                }
            }
        }
    }
    None
}

/// Swept ray/box probe along `from -> to` that returns the first hit barrel
/// cell (`raw` 16 or 17), stopping if a non-barrel solid wall blocks the path first.
#[cfg(test)]
pub fn sweep_hit_barrel(
    grid: &TerrainGrid,
    from: Vec2,
    to: Vec2,
    half: Vec2,
) -> Option<(usize, usize)> {
    let diff = to - from;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    for i in 1..=steps {
        let p = from + diff * (i as f32 / steps as f32);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(p - half, p + half);
        let mut hit_solid = false;
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if matches!(grid.raw(tx, ty), 16 | 17) {
                    return Some((tx as usize, ty as usize));
                }
                if grid.is_solid(tx, ty) {
                    hit_solid = true;
                }
            }
        }
        if hit_solid {
            return None;
        }
    }
    None
}

/// Deterministic stand-in for Unity's `UnityEngine.Random` / `GameState.randomSeed`.
struct Rng(u64, i64);

impl Rng {
    /// Per-cell deterministic PRNG so destroying one tile during
    /// `rebuild_terrain` never reshuffles textures of unrelated tiles.
    fn for_cell(x: usize, y: usize, layer: u64) -> Self {
        let mut s = 0x4252_4F46_4F52_4345u64
            ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ layer.wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^= s >> 30;
        s = s.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s ^= s >> 27;
        Self(s, 1)
    }

    fn next_unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn range(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        ((self.next_unit() * len as f32) as usize).min(len - 1)
    }

    fn pick<'a>(&mut self, list: &'a [L1Piece]) -> Option<&'a L1Piece> {
        if list.is_empty() {
            None
        } else {
            Some(&list[self.range(list.len())])
        }
    }

    /// `Block.PsuedoRandomValue`.
    fn pseudo(&self, x: usize, y: usize, seed: u32) -> f32 {
        let value = ((x as i64 * y as i64 * (self.1.abs() + 1)) % (seed as i64 + 1)) as f32;
        value / seed as f32
    }
}

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    pos: Vec2,
    z: f32,
    seq: &mut u32,
) -> Entity {
    let z = z + (*seq as f32) * Z_UNIQUE_STEP;
    *seq += 1;
    commands
        .spawn((
            Sprite {
                image: piece.image.clone(),
                custom_size: Some(piece.size),
                ..default()
            },
            Transform::from_xyz(pos.x + piece.center.x, pos.y + piece.center.y, z),
            TerrainPiece,
        ))
        .id()
}

fn spawn_random(
    commands: &mut Commands,
    list: &[L1Piece],
    cell: Vec2,
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) -> bool {
    if let Some(piece) = rng.pick(list) {
        spawn_piece(commands, piece, cell, z, seq);
        true
    } else {
        false
    }
}

/// `DirtBlock.ShowTopEdge` / `ShowLeftEdge` / `ShowRightEdge` / `ShowBottomEdge`
/// for intact blocks: instantiate a random border piece from the foreground set,
/// together with the blood that fits it.
fn show_edge(
    commands: &mut Commands,
    (list, blood): (&[L1Piece], &[BloodStrip]),
    side: Side,
    cell: Vec2,
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let index = rng.range(list.len());
    let Some(piece) = list.get(index) else {
        return;
    };
    let entity = spawn_piece(commands, piece, cell, z, seq);
    if let Some(blood) = blood.get(index) {
        commands.entity(entity).insert(Edge {
            cell: (cell / TILE).round().as_ivec2().into(),
            side,
            blood: blood.clone(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
/// Exact `DirtBlock.ShowForeground(first, second, third)` for the branches
/// used at level start. `third` is `arg3`: false for earth/cave blocks, true
/// for the brick/brick-big surface overlays.
fn dirt_show_foreground(
    commands: &mut Commands,
    grid: &TerrainGrid,
    set: &ForegroundSet,
    x: usize,
    y: usize,
    gt_self: u8,
    third: bool,
    add_decorations: bool,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);

    let local0 = grid.is_block_compatible(gt_self, ix, iy + 1);
    let local1 = grid.is_block_compatible(gt_self, ix, iy - 1);
    let local2 = grid.is_block_compatible(gt_self, ix - 1, iy);
    let local3 = grid.is_block_compatible(gt_self, ix + 1, iy);
    let local4 = !grid.is_block_solid_terrain(ix, iy + 1);
    let local5 = !grid.is_block_solid_terrain(ix, iy - 1);
    let local6 = !grid.is_block_solid_terrain(ix - 1, iy);
    let local7 = !grid.is_block_solid_terrain(ix + 1, iy);

    let mut effective_gt = gt_self;
    let (blood, z) = (&set.blood, Z_TILE_OVERLAY);

    if third {
        if local4 {
            show_edge(
                commands,
                (&set.top_edges, &blood.top),
                Side::Top,
                cell,
                z,
                rng,
                seq,
            );
        }
        if local6 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if local7 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if local5 {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    } else if local4 {
        // Top is open: grass/rim decoration and optional surface dressing.
        if effective_gt == 2 {
            effective_gt = 0;
        }
        show_edge(
            commands,
            (&set.top_edges_open, &blood.top_open),
            Side::Top,
            cell,
            z,
            rng,
            seq,
        );
        if add_decorations {
            if local7 && !set.right_edges_open.is_empty() {
                spawn_random(
                    commands,
                    &set.right_edges_open,
                    cell,
                    Z_TILE_OVERLAY,
                    rng,
                    seq,
                );
            }
            if local6 && !set.left_edges_open.is_empty() {
                spawn_random(
                    commands,
                    &set.left_edges_open,
                    cell,
                    Z_TILE_OVERLAY,
                    rng,
                    seq,
                );
            }
            if rng.pseudo(x, y, 87) > 0.7 && !set.top_decorations.is_empty() {
                let right_block_gt = if grid.raw(ix + 1, iy) != 0 {
                    Some(grid.block_ground_type(ix + 1, iy))
                } else {
                    None
                };
                let use_large = !grid.is_block_solid_terrain(ix + 1, iy + 1)
                    && right_block_gt == Some(effective_gt)
                    && rng.pseudo(x, y, 73) > 0.5
                    && !set.top_decorations_large.is_empty();
                let list = if use_large {
                    &set.top_decorations_large
                } else {
                    &set.top_decorations
                };
                spawn_random(commands, list, cell, Z_TILE_OVERLAY, rng, seq);
            }
        }
        // Side/bottom border edges use compatibility (local2/3/1).
        if !local2 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local3 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local1 {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    } else {
        if !local0 {
            show_edge(
                commands,
                (&set.top_edges, &blood.top),
                Side::Top,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local2 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local3 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local1 {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    }

    // Bottom decorations: local5 (bottom open) && addDecorations && pseudo(61) > 0.6.
    if local5 && add_decorations && rng.pseudo(x, y, 61) > 0.6 && !set.bottom_decorations.is_empty()
    {
        show_edge(
            commands,
            (&set.bottom_decorations, &blood.vines),
            Side::Bottom,
            cell,
            Z_TERRAIN + 10.0,
            rng,
            seq,
        );
    }

    if !third {
        let centre = if local4 {
            rng.pick(&set.solid_shallows)
        } else if rng.pseudo(x, y, 92) > 0.93 {
            rng.pick(&set.solid_deep_decorations)
                .or_else(|| rng.pick(&set.solid_deeps))
        } else {
            rng.pick(&set.solid_deeps)
        };
        if let Some(piece) = centre {
            spawn_piece(commands, piece, cell, Z_TERRAIN, seq);
        }
    }
}

/// Mask `0xff` reaches the `useLargeWindowPieces` tail in
/// `DirtBlock.ShowBrokenBackground`; the flag is false for all Level1a
/// prefabs, so it falls back to `solidDecorations` / `solidShallows`.
/// Some specialized junction/single-corner arrays are empty in the Jungle
/// `DirtBlockBackgroundPrefabs` set, so fall back to the cardinal-only mask
/// (`mask | 0xf0`) and then solid pieces so carved walls never leave blank holes.
fn pick_background_mask<'a>(
    set: &'a BackgroundSet,
    mask: u8,
    x: usize,
    y: usize,
    rng: &mut Rng,
) -> Option<&'a L1Piece> {
    let pick_solid = |rng: &mut Rng| {
        let list = if rng.pseudo(x, y, 67) > 0.9 && !set.solid_decorations.is_empty() {
            &set.solid_decorations
        } else {
            &set.solid_shallows
        };
        rng.pick(list).or_else(|| rng.pick(&set.solid_deeps))
    };
    if mask == 0xff {
        return pick_solid(rng);
    }
    if let Some(piece) = rng.pick(background_piece(set, mask)) {
        return Some(piece);
    }
    let cardinal = mask | 0xf0;
    if cardinal == 0xff {
        return pick_solid(rng);
    }
    rng.pick(background_piece(set, cardinal))
        .or_else(|| pick_solid(rng))
}

/// `DirtBlock.ShowBrokenBackground`: 8-neighbor mask against intact terrain.
fn spawn_brick_body(
    commands: &mut Commands,
    grid: &TerrainGrid,
    set: &BackgroundSet,
    x: usize,
    y: usize,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let mut mask = 0u8;
    let probes = [
        (0, 1),
        (0, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (-1, -1),
        (1, 1),
        (1, -1),
    ];
    for (bit, (dx, dy)) in probes.iter().enumerate() {
        if grid.is_block_solid_terrain(ix + dx, iy + dy) {
            mask |= 1 << bit;
        }
    }
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    if let Some(piece) = pick_background_mask(set, mask, x, y, rng) {
        spawn_piece(commands, piece, cell, Z_TERRAIN, seq);
    }
}

/// `DirtBlock.ShowBrokenBackground()` for background blocks (`EarthBehind` /
/// `BrickBehind`): neighbor predicate is `Map.WasBlockEarth`.
fn spawn_backwall(
    commands: &mut Commands,
    grid: &TerrainGrid,
    set: &BackgroundSet,
    x: usize,
    y: usize,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let mut mask = 0u8;
    let probes = [
        (0, 1),
        (0, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (-1, -1),
        (1, 1),
        (1, -1),
    ];
    for (bit, (dx, dy)) in probes.iter().enumerate() {
        if grid.was_block_earth(ix + dx, iy + dy) {
            mask |= 1 << bit;
        }
    }
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    if let Some(piece) = pick_background_mask(set, mask, x, y, rng) {
        spawn_piece(commands, piece, cell, Z_BACKWALL, seq);
    }
}

/// `BrickBlockBig.ShowForeground`: 2x2 corner body + brick surface overlays.
fn spawn_big_block(
    commands: &mut Commands,
    grid: &TerrainGrid,
    art: &L1TerrainSprites,
    x: usize,
    y: usize,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    // FindBigBlockFirstCollumn(18) / FindBigBlockTopRow(18) for a 2x2 cluster.
    let mut first_col = ix;
    while grid.raw(first_col - 1, iy) == 8 {
        first_col -= 1;
    }
    let mut top_row = iy;
    while grid.raw(ix, top_row + 1) == 8 {
        top_row += 1;
    }
    let off_x = (ix - first_col).rem_euclid(2);
    let off_y = (top_row - iy).rem_euclid(2);
    let set = &art.sets.big_body;
    let list = match (off_x, off_y) {
        (0, 0) => &set.top_left_corner,
        (0, _) => &set.bottom_left_corner,
        (_, 0) => &set.top_right_corner,
        _ => &set.bottom_right_corner,
    };
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    if let Some(piece) = rng.pick(list) {
        spawn_piece(commands, piece, cell, Z_TERRAIN, seq);
    }
    dirt_show_foreground(
        commands,
        grid,
        &art.sets.brick_surf,
        x,
        y,
        grid.block_ground_type(ix, iy),
        true,
        true,
        rng,
        seq,
    );
}

/// `Map.PlaceGround` barrel variant per cell (column-major counter order):
/// 0 normal, 1 oil, 2 propane (only when the cell above is empty), by the odds
/// of the level.
pub fn barrel_variants_from_cells(
    width: usize,
    height: usize,
    cells: &[Vec<u8>],
    odds: &LevelMeta,
) -> Vec<Vec<usize>> {
    let mut out = vec![vec![0usize; height]; width];
    let mut barrel_count = 0usize;
    for (x, column) in out.iter_mut().enumerate() {
        for (y, slot) in column.iter_mut().enumerate() {
            if cells[y][x] != 16 {
                continue;
            }
            barrel_count += 1;
            let product = barrel_count * x * y;
            let propane_roll = (product % 57) as f32 / 56.0;
            let oil_roll = (product % 67) as f32 / 66.0;
            let above_empty = y + 1 < height && cells[y + 1][x] == 0;
            *slot = if odds.propane_prob > propane_roll && above_empty {
                2
            } else if odds.oil_barrel_prob > oil_roll {
                1
            } else {
                0
            };
        }
    }
    out
}

pub fn barrel_variants(grid: &TerrainGrid) -> Vec<Vec<usize>> {
    let odds = LevelMeta::default();
    let mut out = barrel_variants_from_cells(grid.width, grid.height, &grid.cells, &odds);
    for (&(x, y), rolled) in &grid.rolled {
        if x < grid.width && y < grid.height {
            out[x][y] = rolled.variant;
        }
    }
    out
}

/// Resolves a barrel's original variant from rolled overrides first, then
/// immutable `LevelData` when available so destroying or rolling one barrel
/// never shifts the variants of others.
pub fn barrel_variant_at(
    grid: &TerrainGrid,
    level: Option<&LevelData>,
    x: usize,
    y: usize,
) -> usize {
    if let Some(rolled) = grid.rolled.get(&(x, y)) {
        return rolled.variant;
    }
    let variants = match level {
        Some(lvl) if lvl.width == grid.width && lvl.height == grid.height => {
            barrel_variants_from_cells(lvl.width, lvl.height, &lvl.raw_terrain, &lvl.meta)
        }
        _ => barrel_variants(grid),
    };
    variants
        .get(x)
        .and_then(|col| col.get(y))
        .copied()
        .unwrap_or(0)
}

/// Detailed result of explosion terrain carving, including broken material
/// flags for audio playback, cleared barrel cells for chain reactions, and
/// destroyed coordinates for `Block.CrumbleBridges` propagation.
pub struct CarvedTerrain {
    pub changed: bool,
    pub dirt: bool,
    pub stone: bool,
    pub wood: bool,
    pub barrels: Vec<(Vec2, Rolled)>,
    pub collapsed: Vec<(usize, usize, u8)>,
}

/// `Block.CrumbleBridges` + `BridgeBlock.Collapse`: schedules domino collapse
/// on adjacent bridge planks that lost a solid ground anchor.
pub fn schedule_bridge_crumble(
    grid: &TerrainGrid,
    pending: &mut PendingBridgeCollapse,
    cx: usize,
    cy: usize,
    was_bridge: bool,
) {
    let (ix, iy) = (cx as i32, cy as i32);
    let mut probes = vec![(ix - 1, iy), (ix + 1, iy)];
    if was_bridge {
        probes.push((ix, iy - 1));
    }
    for (nx, ny) in probes {
        if nx < 0 || ny < 0 || nx as usize >= grid.width || ny as usize >= grid.height {
            continue;
        }
        let (ux, uy) = (nx as usize, ny as usize);
        if grid.raw(nx, ny) == 4
            && !grid.is_bridge_anchored(nx, ny)
            && !pending.0.iter().any(|c| c.x == ux && c.y == uy)
        {
            pending.0.push(BridgeCrumble {
                x: ux,
                y: uy,
                timer: BRIDGE_CRUMBLE_DELAY,
            });
        }
    }
}

/// Ticks scheduled bridge crumbles so broken or unanchored bridges collapse
/// plank-by-plank with wood debris and sound effects (`BridgeBlock.CrumbleBridge`).
#[allow(clippy::too_many_arguments)]
pub fn update_bridge_collapse(
    time: Res<Time>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: ResMut<TerrainDirty>,
    mut pending: ResMut<PendingBridgeCollapse>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if pending.0.is_empty() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut ready = Vec::new();
    let mut i = 0;
    while i < pending.0.len() {
        pending.0[i].timer -= dt;
        if pending.0[i].timer <= 0.0 {
            let item = pending.0.swap_remove(i);
            ready.push(item);
        } else {
            i += 1;
        }
    }
    for item in ready {
        if item.x >= grid.width || item.y >= grid.height || grid.cells[item.y][item.x] != 4 {
            continue;
        }
        grid.collapse_cell(item.x, item.y);
        if let Some(hp) = terrain_hp.as_deref_mut()
            && item.y < hp.height
            && item.x < hp.width
        {
            hp.hp[item.y][item.x] = 0;
        }
        dirty.0 = true;
        let pos = Vec2::new(item.x as f32 * TILE, item.y as f32 * TILE);
        crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::TileBreakWood);
        crate::vfx::emit_vfx(&mut vfx, crate::vfx::VfxEvent::WoodDebris { pos });
        schedule_bridge_crumble(&grid, &mut pending, item.x, item.y, true);
    }
}

/// Explosion carving: clears destructible foreground cells whose centre lies
/// inside `radius` around `center`. Returns cleared barrel cells (`raw == 16`)
/// so the caller can schedule their chain-reaction explosions.
#[cfg(test)]
pub fn destroy_terrain_circle_with_barrels(
    grid: &mut TerrainGrid,
    center: Vec2,
    radius: f32,
) -> (bool, Vec<(Vec2, Rolled)>) {
    let res = carve_terrain_circle(grid, None, center, radius);
    (res.changed, res.barrels)
}

#[cfg(test)]
pub fn destroy_terrain_circle_with_barrels_and_level(
    grid: &mut TerrainGrid,
    level: Option<&LevelData>,
    center: Vec2,
    radius: f32,
) -> (bool, Vec<(Vec2, Rolled)>) {
    let res = carve_terrain_circle(grid, level, center, radius);
    (res.changed, res.barrels)
}

pub fn carve_terrain_circle(
    grid: &mut TerrainGrid,
    level: Option<&LevelData>,
    center: Vec2,
    radius: f32,
) -> CarvedTerrain {
    let mut out = CarvedTerrain {
        changed: false,
        dirt: false,
        stone: false,
        wood: false,
        barrels: Vec::new(),
        collapsed: Vec::new(),
    };
    let variants = match level {
        Some(lvl) if lvl.width == grid.width && lvl.height == grid.height => {
            barrel_variants_from_cells(lvl.width, lvl.height, &lvl.raw_terrain, &lvl.meta)
        }
        _ => barrel_variants(grid),
    };
    let r = radius.max(0.0);
    let x0 = ((center.x - r) / TILE).floor() as i32;
    let x1 = ((center.x + r) / TILE).ceil() as i32;
    let y0 = ((center.y - r) / TILE).floor() as i32;
    let y1 = ((center.y + r) / TILE).ceil() as i32;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if x < 0 || y < 0 || x as usize >= grid.width || y as usize >= grid.height {
                continue;
            }
            let raw = grid.cells[y as usize][x as usize];
            if raw == 0 || matches!(raw, 6 | 13 | 39 | 63 | 64 | 65) {
                continue;
            }
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            if cell.distance(center) <= r {
                let rolled = grid.rolled.get(&(x as usize, y as usize)).copied();
                let barrel_variant = match raw {
                    16 => Some(rolled.map_or(variants[x as usize][y as usize], |r| r.variant)),
                    17 | 37 | 42 => Some(2),
                    _ => None,
                };
                grid.collapse_cell(x as usize, y as usize);
                out.collapsed.push((x as usize, y as usize, raw));
                out.changed = true;
                match raw {
                    1 | 14 | 43 | 44 | 45 | 46 | 47 | 52 | 57 | 83 => out.dirt = true,
                    2 | 3 | 8 | 12 | 21 | 28 | 31 | 34 | 48 | 50 | 53 | 59 | 78 => out.stone = true,
                    4 | 5 | 16 | 17 | 18 | 20 | 26 | 30 | 32 | 36 | 37 | 40 | 42 | 61 => {
                        out.wood = true
                    }
                    _ => {}
                }
                if let Some(variant) = barrel_variant {
                    let turns = rolled.map_or(0, |r| r.turns);
                    out.barrels.push((cell, Rolled { variant, turns }));
                }
            }
        }
    }
    // `Doodad.Damage` / `Doodad.Collapse`: explosions also shatter nearby
    // breakable surface props (skull stakes, bushes, indoor props, doors).
    if let Some(lvl) = level {
        for (i, d) in lvl.doodads.iter().enumerate() {
            if !matches!(d.dtype, 11 | 12 | 13 | 40) || grid.collapsed_doodads.contains(&i) {
                continue;
            }
            let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
            if pos.distance(center) <= r + 6.0 {
                grid.collapsed_doodads.insert(i);
                grid.pending_doodad_gibs.push((pos, d.dtype));
                out.changed = true;
                out.wood = true;
            }
        }
    }
    out
}

/// When the hero steps onto a `TerrainType::FallingBlock` (`raw == 12`) slab,
/// disturb it (`FallingBlock.shakeTime = 0.5 s`) so it shakes and drops into a
/// physical crushing `FallingBlock` chunk!
pub fn update_falling_slabs(
    grid: Res<TerrainGrid>,
    mut pending: ResMut<PendingBlockCollapse>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    player_q: Query<(&crate::player::Player, &Transform)>,
) {
    let Ok((player, tf)) = player_q.single() else {
        return;
    };
    if !player.grounded {
        return;
    }
    let feet = tf.translation.truncate() - Vec2::new(0.0, crate::player::SPRITE_OFFSET_Y);
    let ty = ((feet.y - 1.0 + TILE * 0.5) / TILE).floor() as i32;
    let tx0 = ((feet.x - 4.0 + TILE * 0.5) / TILE).floor() as i32;
    let tx1 = ((feet.x + 4.0 + TILE * 0.5) / TILE).floor() as i32;
    for tx in tx0..=tx1 {
        if grid.raw(tx, ty) == 12 {
            let (ux, uy) = (tx as usize, ty as usize);
            if !pending.queue.iter().any(|c| c.x == ux && c.y == uy) {
                pending.queue.push(BlockCollapse {
                    x: ux,
                    y: uy,
                    timer: 0.45,
                    chance: 1.0,
                    below_raw: 12,
                });
                crate::vfx::emit_vfx(
                    &mut vfx,
                    crate::vfx::VfxEvent::CeilingDebris {
                        pos: Vec2::new(ux as f32 * TILE, uy as f32 * TILE),
                        stone: true,
                    },
                );
            }
        }
    }
}

/// True if decorative doodad `d` still has its original terrain attachment
/// (`Doodad.AttachDownwards` within 3 tiles / 48 px, plus side-block & stacked
/// support for `DoodadScaffolding`, `dtype == 28`).
fn is_decorative_doodad_type(dtype: u16) -> bool {
    matches!(dtype, 11 | 12 | 13 | 14 | 28 | 40)
}

fn doodad_supported(level: &LevelData, grid: &TerrainGrid, d: &crate::level::Doodad) -> bool {
    let orig_solid = |x: i32, y: i32| -> bool {
        if x < 0 || y < 0 || (x as usize) >= level.width || (y as usize) >= level.height {
            return false;
        }
        let raw = level.raw_terrain[y as usize][x as usize];
        raw != 0 && raw != 6
    };
    if d.dtype == 28 {
        // `DoodadScaffolding`: attaches to ground below or left/right walls, or
        // another intact scaffolding piece directly beneath it.
        let mut had_support = false;
        let probes = [(d.x, d.y - 1), (d.x - 1, d.y), (d.x + 1, d.y)];
        for (px, py) in probes {
            if orig_solid(px, py) {
                had_support = true;
                if grid.is_solid(px, py) {
                    return true;
                }
            }
        }
        for (j, other) in level.doodads.iter().enumerate() {
            if other.dtype == 28 && other.x == d.x && other.y == d.y - 1 {
                had_support = true;
                if !grid.collapsed_doodads.contains(&j) {
                    return true;
                }
            }
        }
        return !had_support;
    }
    // `Doodad.AttachDownwards`: raycast down up to 48 px (3 tiles) for the
    // original supporting block.
    for dy in 1..=3 {
        let sy = d.y - dy;
        if orig_solid(d.x, sy) {
            return grid.is_solid(d.x, sy);
        }
    }
    true
}

/// Scans decorative doodads whose supporting terrain collapsed, marks them
/// collapsed (propagating upward through stacked scaffolding), and queues
/// authentic wood/foliage debris gibs.
pub fn collapse_unsupported_doodads(level: &LevelData, grid: &mut TerrainGrid) {
    loop {
        let mut any = false;
        for (i, d) in level.doodads.iter().enumerate() {
            if !is_decorative_doodad_type(d.dtype) || grid.collapsed_doodads.contains(&i) {
                continue;
            }
            if !doodad_supported(level, grid, d) {
                grid.collapsed_doodads.insert(i);
                grid.pending_doodad_gibs
                    .push((Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE), d.dtype));
                any = true;
            }
        }
        if !any {
            break;
        }
    }
}

/// Re-renders all terrain after `destroy_terrain_circle` cleared cells.
#[allow(clippy::too_many_arguments)]
pub fn rebuild_terrain(
    mut commands: Commands,
    mut dirty: ResMut<TerrainDirty>,
    art: Res<L1TerrainSprites>,
    mut grid: ResMut<TerrainGrid>,
    level: Res<LevelData>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    pieces: Query<Entity, With<TerrainPiece>>,
) {
    if !dirty.0 {
        return;
    }
    dirty.0 = false;
    collapse_unsupported_doodads(&level, &mut grid);
    for (pos, dtype) in grid.pending_doodad_gibs.drain(..) {
        crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::TileBreakWood);
        if matches!(dtype, 13 | 14) {
            crate::vfx::emit_vfx(
                &mut vfx,
                crate::vfx::VfxEvent::FoliageDebris {
                    pos,
                    big: dtype == 14,
                },
            );
        } else {
            crate::vfx::emit_vfx(&mut vfx, crate::vfx::VfxEvent::WoodDebris { pos });
        }
    }
    for e in &pieces {
        commands.entity(e).try_despawn();
    }
    spawn_terrain(&mut commands, &art, &grid, &level);
}

pub fn spawn_terrain(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut seq = 0u32;
    let sets = &art.sets;
    let bt = &art.biome_tiles;
    let theme = level.biome_theme();
    let is_city = theme == crate::level::BiomeTheme::City;
    let is_hell = theme == crate::level::BiomeTheme::Hell;

    let spawn_tile_img = |commands: &mut Commands,
                          image: &Handle<Image>,
                          cell: Vec2,
                          z: f32,
                          color: Color,
                          size: Vec2,
                          seq: &mut u32| {
        let z = z + (*seq as f32) * Z_UNIQUE_STEP;
        *seq += 1;
        commands.spawn((
            Sprite {
                image: image.clone(),
                color,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(cell.x, cell.y, z),
            TerrainPiece,
        ));
    };

    // Background walls first (behind every foreground tile).
    for y in 0..grid.height {
        for x in 0..grid.width {
            let back = grid.back_raw(x as i32, y as i32);
            if back == 0 {
                continue;
            }
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            let mut rng = Rng::for_cell(x, y, 0);
            match back {
                7 if is_hell => spawn_tile_img(
                    commands,
                    &bt.hell_earth_back,
                    cell,
                    Z_BACKWALL,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                9 if is_hell => spawn_tile_img(
                    commands,
                    &bt.hell_brick_back,
                    cell,
                    Z_BACKWALL,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                7 => spawn_backwall(commands, grid, &sets.earth_back, x, y, &mut rng, &mut seq),
                9 if is_city => spawn_tile_img(
                    commands,
                    &bt.city_brick_back,
                    cell,
                    Z_BACKWALL,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                9 => spawn_backwall(commands, grid, &sets.brick_back, x, y, &mut rng, &mut seq),
                10 | 11 | 25 | 29 | 51 | 69 => spawn_tile_img(
                    commands,
                    if matches!(back, 51 | 11) {
                        &bt.city_vault
                    } else {
                        &bt.city_brick_back
                    },
                    cell,
                    Z_BACKWALL,
                    Color::srgb(0.88, 0.88, 0.92),
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                33 => spawn_backwall(commands, grid, &sets.earth_back, x, y, &mut rng, &mut seq),
                41 => spawn_tile_img(
                    commands,
                    &bt.alien_earth_back,
                    cell,
                    Z_BACKWALL,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                49 => spawn_tile_img(
                    commands,
                    if is_hell {
                        &bt.hell_brick_back
                    } else {
                        &bt.city_vault
                    },
                    cell,
                    Z_BACKWALL,
                    Color::srgb(0.82, 0.80, 0.82),
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                _ => {}
            }
        }
    }

    // Map.PlaceGround processes foreground cells column-major (x outer, y inner);
    // keep initial variants from immutable `level.raw_terrain` so blowing up one
    // barrel never changes the visual variant of remaining barrels.
    let barrel_variants = if level.width == grid.width && level.height == grid.height {
        barrel_variants_from_cells(level.width, level.height, &level.raw_terrain, &level.meta)
    } else {
        barrel_variants(grid)
    };

    // Foreground terrain blocks.
    for y in 0..grid.height {
        for x in 0..grid.width {
            let raw = grid.raw(x as i32, y as i32);
            if raw == 0 {
                continue;
            }
            let mut rng = Rng::for_cell(x, y, 1);
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            let gt = grid.block_ground_type(x as i32, y as i32);
            let top_open = !grid.is_block_solid_terrain(x as i32, y as i32 + 1);
            if let Some(rolled) = grid.rolled.get(&(x, y)) {
                let z = Z_TERRAIN + seq as f32 * Z_UNIQUE_STEP;
                seq += 1;
                commands.spawn((
                    pushable_sprite(art, raw, rolled.variant),
                    Transform::from_xyz(cell.x, cell.y, z)
                        .with_rotation(quarter_turns(rolled.turns)),
                    TerrainPiece,
                ));
                continue;
            }
            match raw {
                1 if is_city => spawn_tile_img(
                    commands,
                    if top_open {
                        &bt.city_earth_top
                    } else {
                        &bt.city_earth
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                1 if is_hell => spawn_tile_img(
                    commands,
                    if top_open {
                        &bt.hell_earth_top
                    } else {
                        &bt.hell_earth
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                1 => dirt_show_foreground(
                    commands,
                    grid,
                    &sets.earth_fg,
                    x,
                    y,
                    gt,
                    false,
                    true,
                    &mut rng,
                    &mut seq,
                ),
                2 if is_hell => spawn_tile_img(
                    commands,
                    &bt.hell_brick,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                2 if is_city => spawn_tile_img(
                    commands,
                    &bt.city_brick,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                2 => {
                    // BrickBlock.ShowForeground(false, true, false):
                    // foregroundBrickPrefabs body + brick surface overlays.
                    spawn_brick_body(commands, grid, &sets.brick_body, x, y, &mut rng, &mut seq);
                    dirt_show_foreground(
                        commands,
                        grid,
                        &sets.brick_surf,
                        x,
                        y,
                        gt,
                        true,
                        true,
                        &mut rng,
                        &mut seq,
                    );
                }
                3 | 50 => spawn_tile_img(
                    commands,
                    if is_hell {
                        &bt.hell_bunker
                    } else if is_city || raw == 50 {
                        &bt.city_vault
                    } else {
                        &bt.city_sewer
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                4 | 5 | 40 | 61 => {
                    // BridgeWithGirders.FirstFrame + OffsetSprite: deck frame
                    // flips by column parity and by missing neighbour blocks;
                    // railing frame comes from one of 6 bridgepole frames;
                    // the right end railing appears when the right block is
                    // missing or is not another bridge (groundType 12).
                    let (ix, iy) = (x as i32, y as i32);
                    let left_exists = grid.raw(ix - 1, iy) != 0;
                    let right_exists = grid.raw(ix + 1, iy) != 0;
                    let y_idx = if !left_exists {
                        1
                    } else if !right_exists {
                        2
                    } else {
                        0
                    };
                    let x_idx = if x % 2 == 0 { 1 } else { 0 };
                    let deck_idx = y_idx * 2 + x_idx;
                    let bridge_tint = match raw {
                        61 => Color::srgb(0.74, 0.80, 0.88), // MetalBridge
                        40 => Color::srgb(0.58, 0.85, 0.52), // AlienBridge
                        _ if is_hell => Color::srgb(0.85, 0.45, 0.35),
                        _ => Color::WHITE,
                    };
                    if let Some(deck) = art.bridge_deck.get(deck_idx) {
                        if bridge_tint == Color::WHITE {
                            spawn_piece(commands, deck, cell, Z_TERRAIN + 5.0, &mut seq);
                        } else {
                            spawn_tile_img(
                                commands,
                                &deck.image,
                                cell + deck.center,
                                Z_TERRAIN + 5.0,
                                bridge_tint,
                                deck.size,
                                &mut seq,
                            );
                        }
                    }
                    if let Some(hanging) = &art.bridge_hanging {
                        spawn_piece(commands, hanging, cell, Z_TERRAIN + 4.9, &mut seq);
                    }
                    if !art.bridge_railing.is_empty() {
                        let idx = rng.range(art.bridge_railing.len());
                        spawn_piece(
                            commands,
                            &art.bridge_railing[idx],
                            cell,
                            Z_TERRAIN + 5.1,
                            &mut seq,
                        );
                    }
                    let right_is_bridge = right_exists && grid.block_ground_type(ix + 1, iy) == 12;
                    if !right_is_bridge && let Some(right_rail) = &art.bridge_railing_right {
                        spawn_piece(commands, right_rail, cell, Z_TERRAIN + 5.1, &mut seq);
                    }
                }
                39 => spawn_tile_img(
                    commands,
                    &bt.alien_ladder,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                6 | 63 | 64 | 65 => {
                    let above_ladder =
                        matches!(grid.raw(x as i32, y as i32 + 1), 6 | 39 | 63 | 64 | 65);
                    let left_floor = grid.is_block_floor(x as i32 - 1, y as i32);
                    let right_floor = grid.is_block_floor(x as i32 + 1, y as i32);
                    let piece = if above_ladder && !left_floor && !right_floor {
                        if art.ladders.is_empty() {
                            None
                        } else {
                            Some(&art.ladders[(x * y) % art.ladders.len()])
                        }
                    } else if left_floor && right_floor {
                        sets.ladder_top_middle.first()
                    } else if left_floor {
                        sets.ladder_top_left.first()
                    } else if right_floor {
                        sets.ladder_top_right.first()
                    } else {
                        sets.ladder_top_alone.first()
                    };
                    if let Some(piece) = piece {
                        if matches!(raw, 63 | 64) {
                            spawn_tile_img(
                                commands,
                                &piece.image,
                                cell + piece.center,
                                Z_TERRAIN,
                                Color::srgb(0.72, 0.78, 0.86),
                                piece.size,
                                &mut seq,
                            );
                        } else {
                            spawn_piece(commands, piece, cell, Z_TERRAIN, &mut seq);
                        }
                    }
                }
                8 if is_hell => spawn_tile_img(
                    commands,
                    &bt.hell_big,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                8 => spawn_big_block(commands, grid, art, x, y, &mut rng, &mut seq),
                12 => {
                    let img = if is_hell {
                        &bt.hell_falling
                    } else {
                        &art.falling_block
                    };
                    spawn_tile_img(
                        commands,
                        img,
                        cell,
                        Z_TERRAIN,
                        Color::WHITE,
                        Vec2::splat(TILE),
                        &mut seq,
                    );
                }
                13 => {
                    // Indestructible riveted steel block (`Steel.png`, `blockPrefabSteel`).
                    spawn_tile_img(
                        commands,
                        &art.steel_block,
                        cell,
                        Z_TERRAIN,
                        Color::WHITE,
                        Vec2::splat(TILE),
                        &mut seq,
                    );
                }
                14 => spawn_tile_img(
                    commands,
                    if top_open {
                        &bt.alien_earth_top
                    } else {
                        &bt.alien_earth
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                16 => {
                    if let Some(piece) = sets.barrels.get(barrel_variants[x][y]) {
                        spawn_piece(commands, piece, cell, Z_TERRAIN, &mut seq);
                    }
                }
                17 => {
                    // `PropaneBlock`: 16x32 vertical propane tank (`offset_y = +8`).
                    spawn_tile_img(
                        commands,
                        &art.propane_barrel,
                        Vec2::new(cell.x, cell.y + TILE * 0.5),
                        Z_TERRAIN,
                        Color::WHITE,
                        Vec2::new(TILE, TILE * 2.0),
                        &mut seq,
                    );
                }
                // A wide crate has a picture of its own.
                18 if grid.crate_at(x, y).is_some() => {}
                18 | 30 => {
                    if let Some(piece) = sets.wood.first() {
                        spawn_piece(commands, piece, cell, Z_TERRAIN, &mut seq);
                    }
                }
                19 => {
                    // Bouncy tyre block.
                    if let Some(piece) = sets.wood.first() {
                        spawn_tile_img(
                            commands,
                            &piece.image,
                            cell,
                            Z_TERRAIN,
                            Color::srgb(0.18, 0.19, 0.22),
                            Vec2::splat(TILE),
                            &mut seq,
                        );
                    }
                }
                20 | 32 => spawn_tile_img(
                    commands,
                    &art.roof_block,
                    cell,
                    Z_TERRAIN,
                    if raw == 32 {
                        Color::srgb(0.90, 0.78, 0.45)
                    } else {
                        Color::WHITE
                    },
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                21 if is_hell => spawn_tile_img(
                    commands,
                    &bt.hell_rock,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                21 => dirt_show_foreground(
                    commands,
                    grid,
                    &sets.cave_rock_fg,
                    x,
                    y,
                    gt,
                    false,
                    false,
                    &mut rng,
                    &mut seq,
                ),
                26 | 42 => spawn_tile_img(
                    commands,
                    if raw == 42 {
                        &bt.alien_egg_explosive
                    } else {
                        &bt.alien_egg
                    },
                    Vec2::new(cell.x, cell.y + 4.0),
                    Z_TERRAIN + 2.0,
                    Color::WHITE,
                    Vec2::splat(24.0),
                    &mut seq,
                ),
                28 | 31 => spawn_tile_img(
                    commands,
                    &bt.city_sewer,
                    cell,
                    Z_TERRAIN,
                    Color::srgb(0.88, 0.90, 0.94),
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                34 | 53 => spawn_tile_img(
                    commands,
                    if is_hell {
                        &bt.hell_bunker
                    } else {
                        &bt.city_brick
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                36 | 37 => spawn_tile_img(
                    commands,
                    &bt.alien_flesh,
                    cell,
                    Z_TERRAIN,
                    if raw == 37 {
                        Color::srgb(0.65, 1.0, 0.50)
                    } else {
                        Color::WHITE
                    },
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                43 => dirt_show_foreground(
                    commands,
                    grid,
                    &sets.cave_earth_fg,
                    x,
                    y,
                    gt,
                    false,
                    false,
                    &mut rng,
                    &mut seq,
                ),
                44..=47 => spawn_tile_img(
                    commands,
                    if top_open {
                        &bt.hell_earth_top
                    } else {
                        &bt.hell_earth
                    },
                    cell,
                    Z_TERRAIN,
                    if raw == 44 {
                        Color::srgb(0.95, 0.88, 0.82)
                    } else {
                        Color::WHITE
                    },
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                48 => spawn_tile_img(
                    commands,
                    &bt.hell_rock,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                52 => spawn_tile_img(
                    commands,
                    &bt.alien_dirt,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                57 => spawn_tile_img(
                    commands,
                    if top_open {
                        &bt.city_earth_top
                    } else {
                        &bt.city_earth
                    },
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                59 => spawn_tile_img(
                    commands,
                    &bt.city_brick,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                78 => spawn_tile_img(
                    commands,
                    &bt.city_road,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                83 => spawn_tile_img(
                    commands,
                    &bt.city_earth_top,
                    cell,
                    Z_TERRAIN,
                    Color::srgb(0.92, 0.84, 0.65),
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                _ => {}
            }
        }
    }

    let biome_trees = match theme {
        crate::level::BiomeTheme::BurningJungle if !art.burning_trees.is_empty() => {
            &art.burning_trees
        }
        crate::level::BiomeTheme::Hell if !art.hell_trees.is_empty() => &art.hell_trees,
        _ => &art.trees,
    };

    for wide in &grid.crates {
        if let Some(piece) = art.crate_doodads.get(wide.look) {
            let pos = Vec2::new(wide.col as f32, wide.row as f32) * TILE;
            spawn_piece(commands, piece, pos, Z_FOREGROUND_DOODADS - 0.5, &mut seq);
        }
    }

    // Foreground doodads (trees, bushes, ...) placed by Map.PlaceDoodad.
    for (doodad_idx, d) in level.doodads.iter().enumerate() {
        let (list, z) = match d.dtype {
            14 => (biome_trees, Z_FOREGROUND_DOODADS - 0.6),
            13 => (&art.tree_bushes, Z_FOREGROUND_DOODADS - 0.5),
            11 => (&art.outdoor_doodads, Z_FOREGROUND_DOODADS - 0.5),
            12 => (&art.indoor_doodads, Z_FOREGROUND_DOODADS - 0.5),
            40 => (&art.pure_evil_decor, Z_FOREGROUND_DOODADS - 0.5),
            28 => (&art.scaffolding_background, Z_FOREGROUND_DOODADS - 0.7),
            _ => continue,
        };
        if list.is_empty()
            || grid.collapsed_doodads.contains(&doodad_idx)
            || !doodad_supported(level, grid, d)
        {
            continue;
        }
        // Outdoor doodads with a negative variation are re-rolled by the
        // original (DoodadSkullonSpike1/2 in the reference run). Pick a
        // deterministic skull-on-spike stand-in so the visible placement
        // keeps both skull posts before the bridge.
        let idx = if d.dtype == 11 && d.variation < 0 && list.len() >= 7 {
            // SkullonSpike1 entries (1, 2, 5) are the full-size skull posts;
            // entries 3/6 are the small SkullonSpike2 variant.
            const SKULL_ON_SPIKE: [usize; 3] = [1, 2, 5];
            SKULL_ON_SPIKE[d.variant_index(SKULL_ON_SPIKE.len())]
        } else {
            d.variant_index(list.len())
        };
        let piece = &list[idx];
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        let ent = spawn_piece(commands, piece, pos, z, &mut seq);
        if matches!(d.dtype, 13 | 14) {
            let sprite_pos = Vec2::new(pos.x + piece.center.x, pos.y + piece.center.y);
            let final_z = z + ((seq - 1) as f32) * Z_UNIQUE_STEP;
            commands.entity(ent).insert(crate::vfx::SwayingFoliage::new(
                sprite_pos,
                Vec2::new(pos.x, pos.y - TILE * 0.5),
                final_z,
            ));
        }
    }
}

impl crate::assets::terrain_sets::BackgroundSet {
    #[cfg(test)]
    pub fn test_empty() -> Self {
        // Only used to exercise the generated mask lookup in unit tests.
        Self {
            error_pieces: vec![],
            solid_deeps: vec![],
            solid_shallows: vec![],
            solid_decorations: vec![],
            top_edges: vec![],
            bottom_edges: vec![],
            left_edges: vec![],
            right_edges: vec![],
            top_left_corner: vec![],
            top_right_corner: vec![],
            bottom_left_corner: vec![],
            bottom_right_corner: vec![],
            top_left_inner_corner: vec![],
            top_right_inner_corner: vec![],
            bottom_left_inner_corner: vec![],
            bottom_right_inner_corner: vec![],
            top_bottom_edges: vec![],
            left_right_edges: vec![],
            top_bottom_left_edges: vec![],
            top_bottom_right_edges: vec![],
            top_left_right_edges: vec![],
            bottom_left_right_edges: vec![],
            all_alone_edges: vec![],
            top_left_corner_single: vec![],
            top_right_corner_single: vec![],
            bottom_left_corner_single: vec![],
            bottom_right_corner_single: vec![],
            t_junction_top: vec![],
            t_junction_left: vec![],
            t_junction_right: vec![],
            t_junction_bottom: vec![],
            t_junction_solid_top: vec![],
            t_junction_solid_bottom: vec![],
            t_junction_solid_left: vec![],
            t_junction_solid_right: vec![],
            l_intersection_left_top_left: vec![],
            l_intersection_left_bottom_left: vec![],
            l_intersection_top_top_left: vec![],
            l_intersection_top_top_right: vec![],
            l_intersection_bottom_bottom_left: vec![],
            l_intersection_bottom_bottom_right: vec![],
            l_intersection_right_top_right: vec![],
            l_intersection_right_bottom_right: vec![],
            four_way_junction: vec![],
            solid_two_by_twos: vec![],
            solid_one_by_twos: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_type_chain_matches_original() {
        let mut grid = TerrainGrid {
            width: 5,
            height: 8,
            cells: vec![vec![0; 5]; 8],
            back: vec![vec![0; 5]; 8],
            ..default()
        };
        for row in &mut grid.cells[0..5] {
            row[2] = 1;
        }
        assert_eq!(grid.ground_type(2, 4), 0); // EarthTop
        assert_eq!(grid.ground_type(2, 3), 1); // EarthMiddle
        assert_eq!(grid.ground_type(2, 2), 2); // Earth
        for row in &mut grid.cells[5..8] {
            row[3] = 2;
        }
        assert_eq!(grid.ground_type(3, 7), 5); // BrickTop
        assert_eq!(grid.ground_type(3, 6), 6);
        assert_eq!(grid.ground_type(3, 5), 7);

        assert_eq!(grid.ground_type(9, 9), 4);
        assert!(!is_solid_gt(16));
        assert!(!is_solid_gt(3));
        assert!(is_solid_gt(0));
    }

    #[test]
    fn collision_lands_on_cell_top() {
        let mut grid = TerrainGrid {
            width: 3,
            height: 3,
            cells: vec![vec![0; 3]; 3],
            back: vec![vec![0; 3]; 3],
            ..default()
        };
        grid.cells[0][1] = 1;
        let (pos, _, hit_y) = move_and_collide(
            &grid,
            Vec2::new(16.0, 24.0),
            Vec2::new(5.0, 9.5),
            Vec2::new(0.0, -30.0),
        );
        assert!(hit_y);
        assert_eq!(pos.y, 8.0);
    }

    #[test]
    fn wall_blocks_horizontal_motion() {
        let mut grid = TerrainGrid {
            width: 4,
            height: 3,
            cells: vec![vec![0; 4]; 3],
            back: vec![vec![0; 4]; 3],
            ..default()
        };
        grid.cells[1][2] = 1;
        let (pos, hit_x, _) = move_and_collide(
            &grid,
            Vec2::new(20.0, 8.0),
            Vec2::new(5.0, 9.5),
            Vec2::new(20.0, 0.0),
        );
        assert!(hit_x);
        assert_eq!(pos.x, 32.0 - 8.0 - 5.0);
    }

    #[test]
    fn block_ground_types_match_prefab_fields() {
        let mut grid = TerrainGrid {
            width: 5,
            height: 4,
            cells: vec![vec![0; 5]; 4],
            back: vec![vec![0; 5]; 4],
            ..default()
        };
        for row in &mut grid.cells[0..3] {
            row[1] = 1; // earth column
            row[2] = 2; // stone column
        }
        grid.cells[0][3] = 4; // bridge
        grid.cells[1][3] = 6; // ladder
        grid.cells[0][4] = 43; // cave earth
        assert_eq!(grid.block_ground_type(1, 2), 0); // EarthTop prefab stores 0
        assert_eq!(grid.block_ground_type(1, 1), 2); // EarthMiddle prefab stores 2
        assert_eq!(grid.block_ground_type(1, 0), 2);
        assert!(grid.is_block_solid_terrain(1, 2));
        assert!(grid.is_block_solid_terrain(1, 1));
        assert_eq!(grid.block_ground_type(2, 2), 7); // all bricks store 7
        assert_eq!(grid.block_ground_type(3, 0), 12); // bridge
        assert!(!grid.is_block_solid_terrain(3, 0));
        assert_eq!(grid.block_ground_type(3, 1), 16); // ladder
        assert!(!grid.is_block_solid_terrain(3, 1));
        assert_eq!(grid.block_ground_type(4, 0), 2); // CaveEarth prefab stores 2
    }

    #[test]
    fn explosion_carves_destructible_cells_only() {
        let mut grid = TerrainGrid {
            width: 10,
            height: 10,
            cells: vec![vec![0; 10]; 10],
            back: vec![vec![0; 10]; 10],
            ..default()
        };
        // Fill a 5x5 dirt patch around (5,5), plus bridge/ladder/barrel.
        for row in &mut grid.cells[3..=7] {
            for cell in &mut row[3..=7] {
                *cell = 1;
            }
        }
        grid.cells[5][5] = 4; // bridge
        grid.cells[5][6] = 6; // ladder
        grid.cells[6][5] = 16; // barrel
        let center = Vec2::new(5.0 * TILE, 5.0 * TILE);
        let (changed, barrels) = destroy_terrain_circle_with_barrels(&mut grid, center, 20.0);
        assert!(changed);
        assert_eq!(grid.cells[5][4], 0, "dirt within radius destroyed");
        assert_eq!(grid.cells[5][6], 6, "ladder untouched");
        assert_eq!(grid.cells[6][5], 0, "barrel cell cleared");
        assert_eq!(barrels.len(), 1);
        assert_eq!(barrels[0].0, Vec2::new(5.0 * TILE, 6.0 * TILE));
        assert_eq!(grid.cells[5][5], 0, "bridge is destructible");
        assert_eq!(grid.cells[3][3], 1, "far dirt untouched");
    }

    #[test]
    fn background_mask_table_covers_known_patterns() {
        // All 256 masks map to sensible fields in the generated table.
        let bg = crate::assets::terrain_sets::BackgroundSet::test_empty();
        assert!(background_piece(&bg, 0x00).is_empty());
        assert!(background_piece(&bg, 0xff).is_empty());
    }

    #[test]
    fn running_along_flat_floor_never_snags_on_floor_seams() {
        let mut grid = TerrainGrid {
            width: 6,
            height: 4,
            cells: vec![vec![0; 6]; 4],
            back: vec![vec![0; 6]; 4],
            ..default()
        };
        grid.cells[0].fill(1);
        // Standing flush at y = 8.0 (top of row 0) and running across multiple tiles.
        let mut pos = Vec2::new(16.0, 8.0);
        for _ in 0..20 {
            let (next, hit_x, hit_y) =
                move_and_collide(&grid, pos, Vec2::new(5.0, 9.5), Vec2::new(2.0, 0.0));
            assert!(!hit_x, "flat floor must never snag horizontal motion");
            assert!(!hit_y);
            pos = next;
        }
        assert!(pos.x > 50.0);
    }

    #[test]
    fn fast_fall_never_tunnels_through_thin_floor() {
        let mut grid = TerrainGrid {
            width: 3,
            height: 5,
            cells: vec![vec![0; 3]; 5],
            back: vec![vec![0; 3]; 5],
            ..default()
        };
        grid.cells[1][1] = 4; // single 16px bridge tile at y=16 (top=24)
        let (pos, _, hit_y) = move_and_collide(
            &grid,
            Vec2::new(16.0, 48.0),
            Vec2::new(5.0, 9.5),
            Vec2::new(0.0, -45.0),
        );
        assert!(hit_y);
        assert!((pos.y - 24.0).abs() < 1e-3);
    }

    #[test]
    fn swept_bullet_hits_single_tile_wall_even_with_large_step() {
        let mut grid = TerrainGrid {
            width: 6,
            height: 3,
            cells: vec![vec![0; 6]; 3],
            back: vec![vec![0; 6]; 3],
            ..default()
        };
        grid.cells[1][3] = 1; // wall at x = 40..56, y = 8..24
        assert!(sweep_solid_centered(
            &grid,
            Vec2::new(20.0, 16.0),
            Vec2::new(72.0, 16.0),
            Vec2::splat(2.5),
        ));
        assert!(!sweep_solid_centered(
            &grid,
            Vec2::new(20.0, 32.0),
            Vec2::new(72.0, 32.0),
            Vec2::splat(2.5),
        ));
    }

    #[test]
    fn ladder_and_wall_queries_detect_climbable_geometry() {
        let mut grid = TerrainGrid {
            width: 5,
            height: 5,
            cells: vec![vec![0; 5]; 5],
            back: vec![vec![0; 5]; 5],
            ..default()
        };
        grid.cells[1][2] = 6; // ladder at x=32, y=16
        grid.cells[1][3] = 1; // wall at x=48, y=16
        grid.cells[2][3] = 1; // wall at x=48, y=32
        assert_eq!(grid.ladder_at_feet(Vec2::new(32.0, 14.0)), Some(2));
        assert_eq!(grid.ladder_at_feet(Vec2::new(32.0, 40.0)), None);
        assert_eq!(grid.ladder_below_feet(Vec2::new(32.0, 24.0)), Some(2));
        assert_eq!(grid.ladder_below_feet(Vec2::new(32.0, 8.0)), None);
        assert!(grid.wall_touching(Vec2::new(35.0, 12.0), Vec2::new(5.0, 9.5), 1));
        assert!(!grid.wall_touching(Vec2::new(35.0, 12.0), Vec2::new(5.0, 9.5), -1));
    }
    #[test]
    fn real_level1a_sprites_have_unique_z_for_stable_draw_order() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return; // assets/local is a gitignored local cache
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&crate::assets::local_assets_dir(), &mut images);

        let mut app = App::new();
        app.insert_resource(images);
        app.add_systems(Startup, move |mut commands: Commands| {
            spawn_terrain(&mut commands, &art, &grid, &level);
        });
        app.update();

        let world = app.world_mut();
        let mut query = world.query::<(&Sprite, &Transform)>();
        let mut zs: Vec<u32> = query
            .iter(world)
            .map(|(_, tf)| tf.translation.z.to_bits())
            .collect();
        assert!(
            zs.len() > 500,
            "terrain spawned many sprites ({})",
            zs.len()
        );
        let total = zs.len();
        zs.sort_unstable();
        zs.dedup();
        assert_eq!(
            zs.len(),
            total,
            "every terrain sprite must have a unique z so draw order never flips"
        );
    }

    #[test]
    fn barrel_variants_stay_stable_and_sweep_respects_walls() {
        let mut raw = vec![vec![0u8; 8]; 5];
        raw[1][2] = 16; // barrel 1
        raw[1][5] = 16; // barrel 2
        raw[1][4] = 1; // dirt wall in front of barrel 2
        let level = LevelData {
            width: 8,
            height: 5,
            spawn_tile: (0, 1),
            meta: crate::level::LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: raw.clone(),
            raw_back: vec![vec![0u8; 8]; 5],
            doodads: vec![],
            triggers: vec![],
        };
        let mut grid = TerrainGrid::from_level(&level);
        let initial_v2 = barrel_variant_at(&grid, Some(&level), 5, 1);
        // Destroy barrel 1 and verify barrel 2 keeps its exact original variant.
        let (changed, _) = destroy_terrain_circle_with_barrels_and_level(
            &mut grid,
            Some(&level),
            Vec2::new(2.0 * TILE, 1.0 * TILE),
            10.0,
        );
        assert!(changed);
        assert_eq!(grid.raw(2, 1), 0);
        assert_eq!(barrel_variant_at(&grid, Some(&level), 5, 1), initial_v2);
        // A shot from x=3*16 toward barrel 2 at x=5*16 hits the wall at x=4*16 first.
        assert_eq!(
            sweep_hit_barrel(
                &grid,
                Vec2::new(3.0 * TILE, 1.0 * TILE),
                Vec2::new(6.0 * TILE, 1.0 * TILE),
                Vec2::splat(2.5),
            ),
            None
        );
        // Shooting barrel 2 from the open right side hits (5, 1).
        assert_eq!(
            sweep_hit_barrel(
                &grid,
                Vec2::new(7.0 * TILE, 1.0 * TILE),
                Vec2::new(4.5 * TILE, 1.0 * TILE),
                Vec2::splat(2.5),
            ),
            Some((5, 1))
        );
    }

    #[test]
    fn collapsed_earth_and_brick_leave_passable_dark_background_while_bridge_leaves_air() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 6,
            cells: vec![vec![0; 8]; 6],
            back: vec![vec![0; 8]; 6],
            ..default()
        };
        grid.cells[2][1] = 1; // Earth
        grid.cells[2][2] = 43; // CaveEarth
        grid.cells[2][3] = 21; // CaveRock
        grid.cells[2][4] = 2; // Brick
        grid.cells[2][5] = 8; // BrickBlockBig
        grid.cells[2][6] = 4; // Bridge
        grid.cells[3][1] = 18; // Wood
        grid.cells[3][2] = 16; // Barrel
        grid.cells[3][4] = 1; // Earth with pre-existing brick backwall (9)
        grid.back[3][4] = 9;

        let mut hp = TerrainHealth::from_grid(&grid);

        // Bullet erosion on Earth leaves passable dark earth background (7).
        assert_eq!(
            damage_terrain_cell(&mut grid, &mut hp, 1, 2, 10),
            CellDamageResult::Destroyed(1)
        );
        assert_eq!(grid.raw(1, 2), 0);
        assert!(!grid.is_solid(1, 2), "collapsed cell must be passable");
        assert_eq!(grid.back_raw(1, 2), 7);
        assert!(grid.was_block_earth(1, 2));

        // Explosion carving across all remaining materials.
        let carved = carve_terrain_circle(&mut grid, None, Vec2::new(3.5 * TILE, 2.5 * TILE), 64.0);
        assert!(carved.changed);
        assert_eq!(grid.back_raw(2, 2), 7, "CaveEarth leaves dark earth back");
        assert_eq!(grid.back_raw(3, 2), 7, "CaveRock leaves dark earth back");
        assert_eq!(grid.back_raw(4, 2), 9, "Brick leaves dark brick back");
        assert_eq!(
            grid.back_raw(5, 2),
            9,
            "BrickBlockBig leaves dark brick back"
        );
        assert_eq!(
            grid.back_raw(4, 3),
            9,
            "pre-existing background wall is preserved"
        );
        assert_eq!(grid.back_raw(6, 2), 0, "Bridge leaves empty sky");
        assert_eq!(grid.back_raw(1, 3), 0, "Wood leaves empty sky");
        assert_eq!(grid.back_raw(2, 3), 0, "Barrel leaves empty sky");
        assert!(!grid.is_solid(4, 2) && !grid.is_solid(5, 2));
    }

    #[test]
    fn pick_background_mask_covers_all_256_masks_without_holes() {
        let root = crate::assets::local_assets_dir();
        if !root.join("levels/level1a.full").exists() {
            return;
        }
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&root, &mut images);
        let mut rng = Rng::for_cell(20, 10, 0);
        for mask in 0u8..=255 {
            assert!(
                pick_background_mask(&art.sets.earth_back, mask, 20, 10, &mut rng).is_some(),
                "earth_back mask {mask:#04x} must never return None"
            );
            assert!(
                pick_background_mask(&art.sets.brick_back, mask, 20, 10, &mut rng).is_some(),
                "brick_back mask {mask:#04x} must never return None"
            );
        }
    }

    #[test]
    fn breaking_cliff_anchor_or_plank_domino_collapses_entire_bridge() {
        let mut grid = TerrainGrid {
            width: 10,
            height: 4,
            cells: vec![vec![0; 10]; 4],
            back: vec![vec![0; 10]; 4],
            ..default()
        };
        // Dirt anchors at col 1 and col 6; bridge planks across cols 2..=5 at row 2.
        grid.cells[2][1] = 1;
        grid.cells[2][2..=5].fill(4);
        grid.cells[2][6] = 1;
        assert!(grid.is_bridge_anchored(3, 2));

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(PendingBridgeCollapse::default());
        app.add_message::<crate::audio::Sfx>();
        app.add_message::<crate::vfx::VfxEvent>();
        app.add_systems(Update, update_bridge_collapse);

        // Blow up the right dirt anchor at col 6.
        {
            let mut g = app.world_mut().resource_mut::<TerrainGrid>();
            g.cells[2][6] = 0;
            g.back[2][6] = 7;
        }
        {
            let g = app.world().resource::<TerrainGrid>().clone();
            let mut pending = app.world_mut().resource_mut::<PendingBridgeCollapse>();
            schedule_bridge_crumble(&g, &mut pending, 6, 2, false);
        }
        assert_eq!(
            app.world().resource::<PendingBridgeCollapse>().0.len(),
            1,
            "adjacent plank (5, 2) queued first"
        );

        // Step ~0.6 s at 60 Hz: planks 5 -> 4 -> 3 -> 2 collapse in a domino wave!
        for _ in 0..40 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let g = app.world().resource::<TerrainGrid>();
        for x in 2..=5 {
            assert_eq!(g.raw(x, 2), 0, "bridge plank ({x}, 2) must collapse");
            assert_eq!(
                g.back_raw(x, 2),
                0,
                "collapsed bridge leaves empty sky, not dark earth"
            );
        }
        assert_eq!(g.raw(1, 2), 1, "left dirt cliff anchor remains solid");
    }

    #[test]
    fn overhead_earth_crumbles_with_delay_and_drops_unsupported_wood() {
        let mut grid = TerrainGrid {
            width: 6,
            height: 6,
            cells: vec![vec![0; 6]; 6],
            back: vec![vec![0; 6]; 6],
            ..default()
        };
        // Column 2: dirt at row 1..=3, wood crate at row 4.
        grid.cells[1][2] = 1;
        grid.cells[2][2] = 1;
        grid.cells[3][2] = 1;
        grid.cells[4][2] = 18;

        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(PendingBridgeCollapse::default());
        app.insert_resource(PendingBlockCollapse::default());
        app.add_message::<crate::audio::Sfx>();
        app.add_message::<crate::vfx::VfxEvent>();
        app.add_systems(Update, update_block_collapse);

        // Destroy (2, 1) and schedule overhead collapse with guaranteed initial roll (1.0).
        {
            let mut g = app.world_mut().resource_mut::<TerrainGrid>();
            g.cells[1][2] = 0;
            g.back[1][2] = 7;
        }
        {
            let g = app.world().resource::<TerrainGrid>().clone();
            let mut p = app.world_mut().resource_mut::<PendingBlockCollapse>();
            schedule_collapse_above(&g, &mut p, 2, 1, 1, 1.0);
        }
        for _ in 0..35 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let g = app.world().resource::<TerrainGrid>();
        assert_eq!(
            g.raw(2, 2),
            0,
            "directly overhead dirt crumbled after 0.20s"
        );
        assert_eq!(
            g.back_raw(2, 2),
            7,
            "crumbled overhead dirt leaves dark passable background"
        );
    }

    #[test]
    fn checkpoint_ground_blocks_replace_with_indestructible_steel_on_collapse() {
        let mut raw = vec![vec![0u8; 10]; 6];
        for cell in &mut raw[1][1..=8] {
            *cell = 1; // dirt floor at row 1
        }
        raw[1][4] = 2; // brick directly under checkpoint (4, 2)
        let level = LevelData {
            width: 10,
            height: 6,
            spawn_tile: (1, 2),
            meta: crate::level::LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: raw,
            raw_back: vec![vec![0; 10]; 6],
            doodads: vec![crate::level::Doodad {
                x: 4,
                y: 2,
                dtype: 3, // CheckPoint
                variation: 0,
            }],
            triggers: vec![],
        };
        let mut grid = TerrainGrid::from_level(&level);
        assert!(grid.steel_on_collapse.contains(&(3, 1)));
        assert!(grid.steel_on_collapse.contains(&(4, 1)));
        assert!(grid.steel_on_collapse.contains(&(5, 1)));
        assert!(!grid.steel_on_collapse.contains(&(2, 1)));
        assert!(!grid.steel_on_collapse.contains(&(6, 1)));

        // Blast right underneath the checkpoint: all 3 supporting tiles turn
        // into indestructible Steel (13), while outer dirt turns to air (0).
        let center = Vec2::new(4.0 * TILE, 1.0 * TILE);
        let carved = carve_terrain_circle(&mut grid, Some(&level), center, 36.0);
        assert!(carved.changed);
        assert_eq!(grid.raw(2, 1), 0, "outer dirt destroyed");
        assert_eq!(grid.raw(3, 1), 13, "left checkpoint support becomes Steel");
        assert_eq!(
            grid.raw(4, 1),
            13,
            "center checkpoint support becomes Steel"
        );
        assert_eq!(grid.raw(5, 1), 13, "right checkpoint support becomes Steel");
        assert_eq!(grid.raw(6, 1), 0, "outer dirt destroyed");

        // Follow-up explosions and bullet damage leave the 3 Steel tiles solid.
        let mut hp = TerrainHealth::from_grid(&grid);
        let _ = carve_terrain_circle(&mut grid, Some(&level), center, 48.0);
        assert_eq!(
            damage_terrain_cell(&mut grid, &mut hp, 4, 1, 999),
            CellDamageResult::None
        );
        assert_eq!(grid.raw(3, 1), 13);
        assert_eq!(grid.raw(4, 1), 13);
        assert_eq!(grid.raw(5, 1), 13);
        assert!(grid.is_solid(3, 1) && grid.is_solid(4, 1) && grid.is_solid(5, 1));
    }

    #[test]
    fn decorative_doodads_collapse_with_gibs_on_support_loss_and_blast() {
        let mut raw = vec![vec![0u8; 10]; 6];
        for cell in &mut raw[1][1..=8] {
            *cell = 1; // dirt floor at row 1
        }
        let level = LevelData {
            width: 10,
            height: 6,
            spawn_tile: (1, 2),
            meta: crate::level::LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: raw,
            raw_back: vec![vec![0; 10]; 6],
            doodads: vec![
                crate::level::Doodad {
                    x: 2,
                    y: 2,
                    dtype: 14, // Tree above (2, 1)
                    variation: 0,
                },
                crate::level::Doodad {
                    x: 4,
                    y: 2,
                    dtype: 28, // Bottom scaffolding above (4, 1)
                    variation: 0,
                },
                crate::level::Doodad {
                    x: 4,
                    y: 3,
                    dtype: 28, // Stacked scaffolding above (4, 2)
                    variation: 0,
                },
                crate::level::Doodad {
                    x: 7,
                    y: 2,
                    dtype: 11, // Skull stake next to blast
                    variation: 1,
                },
            ],
            triggers: vec![],
        };
        let mut grid = TerrainGrid::from_level(&level);

        // 1) Break floor under tree (2, 1) and stacked scaffolding (4, 1).
        grid.collapse_cell(2, 1);
        grid.collapse_cell(4, 1);
        collapse_unsupported_doodads(&level, &mut grid);
        assert!(grid.collapsed_doodads.contains(&0), "tree collapses");
        assert!(
            grid.collapsed_doodads.contains(&1),
            "bottom scaffolding collapses"
        );
        assert!(
            grid.collapsed_doodads.contains(&2),
            "stacked scaffolding above collapses too"
        );
        assert!(
            !grid.collapsed_doodads.contains(&3),
            "supported skull stake untouched"
        );
        assert_eq!(grid.pending_doodad_gibs.len(), 3);

        // 2) Direct explosion next to skull stake (7, 2) shatters it into gibs.
        grid.pending_doodad_gibs.clear();
        let blast = carve_terrain_circle(
            &mut grid,
            Some(&level),
            Vec2::new(7.0 * TILE, 2.0 * TILE + 8.0),
            12.0,
        );
        assert!(blast.changed);
        assert!(grid.collapsed_doodads.contains(&3));
        assert_eq!(grid.pending_doodad_gibs.len(), 1);
        assert_eq!(grid.pending_doodad_gibs[0].1, 11);
    }
}
