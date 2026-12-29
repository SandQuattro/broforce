//! Level 1 terrain: grid collision, and exact prefab-driven rendering ported
//! from `DirtBlock.ShowForeground`, `BrickBlock.ShowForeground`,
//! `BrickBlockBig.ShowForeground`, `DirtBlock.ShowBrokenBackground` and
//! `Map.PlaceGround` (see `.superpowers/plans/` for the REA notes).
//!
//! Cell `(x, y)` is centred at world `(x * 16, y * 16)` and spans ±8 units.
//! Layer order follows the original Unity z offsets: background walls behind,
//! centre tile pieces, decorative/edge overlays in front.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::alien_earth::{self, ALIEN_EARTH, Wound};
use crate::alien_flesh::{self, ALIEN_FLESH, Flesh, Skin};
use crate::assets::decor_prefabs::Bits;
use crate::assets::terrain_compat::is_terrain_compatible;
use crate::assets::terrain_mask::background_piece;
use crate::assets::terrain_sets::{BackgroundSet, BloodStrip, BrickSet, ForegroundSet, PipeSet};
use crate::assets::{BridgeSprites, L1Piece, L1TerrainSprites};
use crate::big_blocks::{self, BIG_BRICK, STATUE};
use crate::block_fires::{BlockFires, kindle};
use crate::decor::{TOWER, TREE_DEPTH, is_wire, layer};
use crate::doodads::ALIEN_CAGE;
use crate::eggs;
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::mouth_pipes::{self, MOUTH_PIPE, Pipes};
use crate::parallax::{Looks, TILE};
use crate::player::{GRENADE_HALF, Grenade, SPRITE_OFFSET_Y, TERRAIN_HALF};
use crate::roofs::{BOARDS, HUT, Roofs, is_roof, shake_time, stand, stand_girders};
use crate::skulls::{self, SKULLS, Skulls};
use crate::stains::{Edge, Side};
use crate::vfx::next_unit;
use crate::ziplines::{ZIPLINE, holders};

pub const Z_TERRAIN: f32 = -160.0;
pub const Z_BACKWALL: f32 = -180.0;
pub const Z_TILE_OVERLAY: f32 = Z_TERRAIN + 20.0;
pub const Z_FOREGROUND_DOODADS: f32 = -170.0;
/// Before all of the doodads, and behind the units.
const Z_GRASS: f32 = layer(1.8);
/// The crates and the barrels cover the edges of the blocks around them.
const Z_LOOSE: f32 = layer(4.0);
const Z_WIDE_CRATE: f32 = layer(6.0);
/// Before the units.
const Z_RAILING: f32 = layer(-2.0);

/// Bevy sorts 2D sprites by z only with an unstable sort, so two overlapping
/// sprites sharing a z may swap draw order whenever the visible set changes
/// (as the camera moves). Every spawned piece gets a monotonically increasing
/// z offset smaller than the gap between layers to keep draw order stable and
/// deterministic in spawn order.
pub const Z_UNIQUE_STEP: f32 = 1e-4;

/// The edges of bricks stick out from behind them (`Block.AddEdgePiece`).
pub const Z_BRICK_EDGE: f32 = Z_TERRAIN - 3.0;
/// The edges that a broken brick keeps.
const Z_BROKEN_EDGE: f32 = Z_BRICK_EDGE - 1.0;
/// The curbs of the city (`topEdgesOpen` with 0.4 instead of -3).
const Z_CURB: f32 = layer(5.2);
/// `foregroundCentreZOffset` of a pipe, its machines, and what lies on it.
const Z_PIPE: f32 = layer(1.0);
const Z_MACHINE: f32 = layer(-2.0);
const Z_ON_PIPE: f32 = layer(8.0);
const Z_ON_ALIEN_EARTH: f32 = layer(5.0);
/// `AssMouthBlock.FirstFrame`: 10 nearer than the other blocks.
const Z_MOUTH_PIPE: f32 = layer(-3.0);
const Z_MOUTH_PIPE_EDGE: f32 = layer(1.0);
const Z_BROKEN_MOUTH_PIPE: f32 = layer(7.0);

/// GroundTypes accepted by `Map.IsBlockSolidTerrain` as solid terrain.
const SOLID_TERRAIN_TYPES: &[u8] = &[
    0, 2, 42, 74, 75, 48, 7, 55, 79, 62, 63, 64, 40, 38, 18, 54, 82, 83, 84, 112, 85, 86, 93, 98,
    99, 101, 104, 115,
];

/// `Map.IsGroundTypeSolid`: what hides the edges of the blocks beside it. A list
/// of its own, with skulls, pipes, and containers.
const EDGE_HIDING_TYPES: &[u8] = &[
    0, 2, 7, 10, 11, 18, 32, 38, 40, 42, 48, 49, 54, 55, 56, 62, 69, 70, 71, 72, 74, 75, 79, 82,
    83, 84, 85, 86, 93, 96, 98, 99, 103, 104, 112, 115,
];

/// Stored `groundType`s of the blocks that turn a bridge below them into a
/// support (`BridgeWithGirders.FirstFrame`).
const OVER_SUPPORTS: &[u8] = &[0, 2, 7, 12, 35, 42, 48, 52, 55, 79];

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

/// Seconds until the blocks around a destroyed one give way
/// (`Block.collapseDelayTime`).
const COLLAPSE_DELAY: f32 = 0.2;
/// How long a slab shakes before it falls after `StepOnBlock`.
const STEP_SHAKE_TIME: f32 = 0.35 * 1.425;
/// `CrumbleSurroundingBridges`: the chance that a falling block gives to those
/// beside it, the one that a slab, a barrel or a crate falls with it, the same of
/// a wide crate, and how much of it they keep.
const FALL_PUSH: f32 = 0.5;
const PUSH_LOOSE: f32 = 0.4;
const PUSH_WIDE: f32 = 0.1;
const PUSH_KEPT: f32 = 0.8;
/// `waistHeight` and `toeHeight`: where a hero touches a wall.
const GRIPS: [f32; 2] = [10.0, 4.0];

/// A block that is gone and has yet to bring down the ones around it.
#[derive(Debug, Clone, Copy)]
struct Broken {
    cell: (usize, usize),
    raw: u8,
    /// `collapseChance`: how surely the next one follows.
    chance: f32,
    delay: f32,
}

/// What comes down with the destroyed blocks.
#[derive(Debug, Clone, Default)]
pub struct Collapse {
    /// The blocks that are gone, for [`COLLAPSE_DELAY`].
    broken: Vec<Broken>,
    /// The bridges that have just gone with a block beside them.
    crumbled: Vec<((usize, usize), u8)>,
    /// `collapseChance` of the loose blocks where it is no longer 1.
    chances: BTreeMap<(usize, usize), f32>,
    /// How many slabs have just begun to shake.
    groans: usize,
    seed: u32,
}

/// `BridgeBlock`.
fn is_bridge(raw: u8) -> bool {
    matches!(raw, 4 | 5 | 40 | 61)
}

/// `BoulderBlock`: the raw value of the boulders and the containers, which are
/// doodads in the levels.
pub const HEAVY: u8 = 90;
/// `SandbagBlock`.
pub const SANDBAG: u8 = 83;
/// `SmallCageBlock`.
pub const SMALL_CAGE: u8 = 53;
/// `TyreBlock`: a crate of rubber. The levels have it as a doodad of the forest.
pub const TYRE: u8 = 19;

/// `FallingBlock`: slabs, sandbags, barrels, tanks, crates, tyres, small cages, boulders,
/// roofs and huts fall whole. The eggs have a system of their own.
pub fn is_loose(raw: u8) -> bool {
    matches!(raw, 12 | 16..=TYRE | HEAVY | SANDBAG | SMALL_CAGE) || is_roof(raw)
}

/// What a loss of the block `below` does to the one `above`, by the rules of
/// `Block.DelayedCollapseAbove`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follows {
    Never,
    ByChance,
    Always,
}

fn follows(below: u8, above: u8) -> Follows {
    // The same `groundType` of the prefabs.
    let kind = |raw| match raw {
        43 | 45 | 46 | 57 => 1,
        3 | 50 | 59 => 2,
        78 => 21,
        raw => raw,
    };
    match (below, above) {
        // The chance of a ladder is 0.
        (_, 0 | 6 | 39 | 63..=65 | 13) => Follows::Never,
        (_, 26 | PIPE | MOUTH_PIPE | 42) | (26 | 42, _) => Follows::Never,
        (_, 31..=33) if is_bridge(below) => Follows::ByChance,
        (_, 31..=33) if matches!(kind(below), 1 | 21 | 47 | 48) => Follows::ByChance,
        (_, 31..=33) => Follows::Never,
        _ if is_bridge(above) || is_loose(above) => Follows::Always,
        _ if is_bridge(below) || matches!(kind(below), 1 | 21 | 47 | 48) => Follows::ByChance,
        _ if kind(below) == kind(above) => Follows::ByChance,
        _ => Follows::Never,
    }
}

/// The picture of a block that can fall, and where it stands.
#[derive(Component)]
pub struct Loose {
    cell: (usize, usize),
    home: f32,
    /// A board or a post of a hut.
    is_behind: bool,
}

/// `FallingBlock.Update`: a disturbed block shakes, and is still for a moment
/// before it falls.
pub fn shake_loose_blocks(grid: Res<TerrainGrid>, mut pieces: Query<(&Loose, &mut Transform)>) {
    for (loose, mut tf) in &mut pieces {
        let shaking = if loose.is_behind {
            &grid.roofs.shaking
        } else {
            &grid.shaking
        };
        let shake = match shaking.get(&loose.cell) {
            Some(&left) if left > 0.15 => (left * 60.0).sin(),
            _ => 0.0,
        };
        let x = loose.home + shake;
        if tf.translation.x != x {
            tf.translation.x = x;
        }
    }
}

/// Accumulated horizontal push progress against a standing barrel
/// (`FallingBlock.Push` / `Block.RunPushLogic`).
#[derive(Resource, Default, Debug)]
pub struct BarrelPushState {
    pub cell: Option<(usize, usize)>,
    pub force: f32,
}

/// What a barrel or a pushed block keeps in its new cell. A crate with ammo has
/// it from the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rolled {
    /// The kind of a barrel ([`TerrainGrid::roll_barrels`]), or [`AMMO_CRATE`].
    pub variant: usize,
    /// Quarter turns to the left, negative to the right.
    pub turns: i32,
}

/// What a cell of a ladder shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderLook {
    Rungs,
    /// The top beside a floor.
    Ledge,
    /// The top in the open.
    End,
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
    /// The look of a boulder.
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

/// Takes out the blocks that have shaken long enough.
fn shaken(shaking: &mut BTreeMap<(usize, usize), f32>, dt: f32) -> Vec<(usize, usize)> {
    let mut done = Vec::new();
    shaking.retain(|&cell, left| {
        *left -= dt;
        if *left <= 0.0 {
            done.push(cell);
        }
        *left > 0.0
    });
    done
}

/// Picture of a block that falls whole, for a transform in the center of its
/// base cell. A tank is two cells tall.
fn loose_sprite(
    art: &L1TerrainSprites,
    is_hell: bool,
    raw: u8,
    variant: usize,
) -> (Sprite, Anchor) {
    let piece = match raw {
        SANDBAG => {
            let bags = cut(&art.sandbag, variant % 2, variant / 2);
            return (bags, Anchor::CENTER);
        }
        SMALL_CAGE => return (cut(&art.small_cage, 0, 0), Anchor::CENTER),
        TYRE => return (cut(&art.tyre, 0, 0), Anchor::CENTER),
        12 | 17 => None,
        HEAVY => art.crate_doodads.get(variant),
        18 => art.sets.wood.get(variant),
        _ => art.sets.barrels.get(variant),
    };
    let cell = Vec2::splat(TILE);
    let (image, size, anchor) = match piece {
        Some(piece) => (&piece.image, piece.size, Anchor::CENTER),
        None if raw == 12 && is_hell => (&art.biome_tiles.hell_falling, cell, Anchor::CENTER),
        None if raw == 12 => (&art.falling_block, cell, Anchor::CENTER),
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

/// The same barrel in the paint of `BarrelBlock.warningMaterial`.
pub fn warning_sprite(art: &L1TerrainSprites, raw: u8, variant: usize) -> (Sprite, Anchor) {
    let (mut sprite, anchor) = loose_sprite(art, false, raw, variant);
    if let Some(piece) = art.sets.barrel_warnings.get(variant) {
        sprite.image = piece.image.clone();
        sprite.custom_size = Some(piece.size);
    }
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
    let look = art.map(|art| loose_sprite(art, false, barrel.raw, barrel.variant));
    let tf = Transform::from_xyz(pos.x, pos.y, z).with_rotation(quarter_turns(barrel.turns));
    commands.spawn((barrel, look.unwrap_or_default(), tf)).id()
}

/// A block in its fall: it crushes whoever is below. A slab (raw 12) lies on the
/// ground then, and all the others go to pieces.
#[derive(Component, Clone, Copy, Debug)]
pub struct FallingBlock {
    pub vel_y: f32,
    pub raw: u8,
    /// [`AMMO_CRATE`] of a single crate, or the look of a roof.
    pub variant: usize,
    /// The cell that it left.
    pub home: (usize, usize),
}

/// `blockPrefabWood[1]`: the variant of a crate with special ammo in it.
pub const AMMO_CRATE: usize = 1;
/// `Doodad Small Crate 1` among the prefabs, and its look with ammo in it.
const SMALL_CRATE: usize = 1;
/// `Doodad Small Crate 3 Explosives` and its flashing frame (`ammoCrateLowerLeftY = 64`).
pub const EXPLOSIVE_CRATE: usize = 3;
pub const EXPLOSIVE_CRATE_FLASH: usize = 13;
pub const WIDE_AMMO_CRATE: usize = 4;

/// `DoodadCrate`: cooking state of a `Doodad Small Crate 3 Explosives` once
/// shot, burned, or bounced (`explosiveAmmunitionTotal = 26`).
#[derive(Clone, Debug)]
pub struct ExplosiveCook {
    pub counter: f32,
    pub flash_counter: f32,
    pub flash_count: u32,
    pub shots_fired: usize,
    pub directions: Vec<Vec2>,
}

impl ExplosiveCook {
    pub const TOTAL_SHOTS: usize = 26;

    pub fn new(seed: usize) -> Self {
        use std::f32::consts::PI;
        // `DoodadCrate.SetupBlockAtStart`: 26 angles across `[-PI/2, +PI/2)`
        // (`Math.Point2OnCircle(angle, 1)` = `(sin(a), cos(a))`), shuffled.
        let mut dirs: Vec<Vec2> = (0..Self::TOTAL_SHOTS)
            .map(|i| {
                let a = -PI * 0.5 + (PI / Self::TOTAL_SHOTS as f32) * i as f32;
                Vec2::new(a.sin(), a.cos())
            })
            .collect();
        let mut s = (seed as u64)
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        for i in (1..dirs.len()).rev() {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            let j = ((s >> 33) as usize) % (i + 1);
            dirs.swap(i, j);
        }
        Self {
            counter: 0.0,
            flash_counter: 0.0,
            flash_count: 0,
            shots_fired: 0,
            directions: dirs,
        }
    }

    pub fn is_flashing(&self) -> bool {
        self.flash_count % 2 == 1
    }
}

/// Looks of a [`WideCrate`] among the crate prefabs: first the wooden ones, then the
/// containers of the City, the boulders, and those of Hell.
const CONTAINERS: usize = 5;
const BOULDERS: usize = 7;
const HELL_BOULDERS: usize = 9;

/// `BoulderBlock`: a wide wooden crate, a container (`DoodadCrate`), or a boulder. It
/// takes one or two columns and rows, and its cells break, fall and stand together.
#[derive(Component, Clone, Copy, Debug)]
pub struct WideCrate {
    /// Index into `LevelData::doodads`.
    pub doodad: usize,
    /// Index into the crate prefabs.
    pub look: usize,
    /// The lower left cell.
    pub col: usize,
    pub row: usize,
    /// Quarter turns to the left: a small boulder rolls.
    pub turns: i32,
    /// What is left of its `health` down to `collapseHealthPoint`.
    hp: i32,
}

impl WideCrate {
    pub fn new(doodad: usize, look: usize, (col, row): (usize, usize)) -> Self {
        let hp = match look {
            0 => 6,
            EXPLOSIVE_CRATE => 13,
            1..CONTAINERS => 2,
            7 | 9 | 10 => 12,
            _ => 15,
        };
        Self {
            doodad,
            look,
            col,
            row,
            turns: 0,
            hp,
        }
    }

    /// The block that a doodad of a level is.
    fn of(doodad: usize, d: &Doodad, theme: BiomeTheme) -> Option<Self> {
        let look = match (d.dtype, d.variation, theme) {
            (46, .., BiomeTheme::City) => {
                [0, 1, 2, CONTAINERS, CONTAINERS + 1, EXPLOSIVE_CRATE][d.variant_index(6)]
            }
            (46, .., BiomeTheme::Hell) => d.variant_index(3),
            (46, ..) => d.variant_index(4),
            (11, 1, BiomeTheme::Forest) => 0,
            (11, 4, BiomeTheme::Forest) => 2,
            (11, 5, BiomeTheme::Forest) => SMALL_CRATE,
            (12, 16 | 17, BiomeTheme::City) => CONTAINERS + d.variation as usize - 16,
            (63, 0..=3, BiomeTheme::Hell) => HELL_BOULDERS + d.variation as usize,
            (63, 0 | 1, _) => BOULDERS + d.variation as usize,
            _ => return None,
        };
        let cell = (usize::try_from(d.x).ok()?, usize::try_from(d.y).ok()?);
        Some(Self::new(doodad, look, cell))
    }

    /// `DoodadCrate.fullOfExplosiveAmmunition`.
    pub fn is_explosive(self) -> bool {
        self.look == EXPLOSIVE_CRATE
    }

    /// Remaining health down to `collapseHealthPoint`.
    pub fn hp(self) -> i32 {
        self.hp
    }

    /// The raw value of its cells.
    pub fn raw(self) -> u8 {
        if self.look < CONTAINERS { 18 } else { HEAVY }
    }

    /// `collapseOnLand` and `breakOnHitUnit` of the flat non-explosive crates.
    pub fn is_flat(self) -> bool {
        (1..CONTAINERS).contains(&self.look) && !self.is_explosive()
    }

    /// `collumnWidth`.
    pub fn width(self) -> usize {
        if self.is_small() { 1 } else { 2 }
    }

    fn rows(self) -> usize {
        if (1..CONTAINERS).contains(&self.look) || self.is_small() {
            1
        } else {
            2
        }
    }

    /// A small boulder.
    pub fn is_small(self) -> bool {
        matches!(self.look, 7 | 9 | 10)
    }

    fn cols(self) -> std::ops::Range<usize> {
        self.col..self.col + self.width()
    }

    pub fn cells(self) -> impl Iterator<Item = (usize, usize)> {
        let rows = self.row..self.row + self.rows();
        rows.flat_map(move |y| self.cols().map(move |x| (x, y)))
    }

    /// `landDamage`.
    pub fn land_damage(self) -> Option<i32> {
        (CONTAINERS..BOULDERS).contains(&self.look).then_some(2)
    }

    /// Its picture around the center of the lower left cell.
    fn sprite(self, art: Option<&L1TerrainSprites>) -> (Sprite, Anchor) {
        self.sprite_for(art, false)
    }

    fn sprite_for(self, art: Option<&L1TerrainSprites>, flashing: bool) -> (Sprite, Anchor) {
        let idx = if self.is_explosive() && flashing {
            EXPLOSIVE_CRATE_FLASH
        } else {
            self.look
        };
        let piece = art.and_then(|art| art.crate_doodads.get(idx));
        let sprite = Sprite {
            image: piece.map(|p| p.image.clone()).unwrap_or_default(),
            custom_size: piece.map(|p| p.size),
            ..default()
        };
        (
            sprite,
            Anchor(piece.map_or(Vec2::ZERO, |p| -p.center / p.size)),
        )
    }
}

/// The blocks around the destroyed ones give way, and the loose ones shake and
/// fall.
#[allow(clippy::too_many_arguments)]
pub fn update_block_collapse(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<crate::cutscene::CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    terrain_art: Option<Res<L1TerrainSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: ResMut<TerrainDirty>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    mut z_seq: Local<u32>,
    mut rng: Local<u32>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (cell, raw) in grid.crumble(dt) {
        if let Some(hp) = terrain_hp.as_deref_mut() {
            hp.hp[cell.1][cell.0] = 0;
        }
        dirty.0 = true;
        let pos = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
        if raw == SKULLS {
            skulls::scatter(&mut sfx, &mut vfx, pos, None);
            continue;
        }
        if raw == ALIEN_EARTH {
            alien_earth::burst(&mut sfx, &mut vfx, pos, &mut rng);
            continue;
        }
        if raw == ALIEN_FLESH {
            alien_flesh::burst(&mut sfx, &mut vfx, pos, &mut rng);
            continue;
        }
        let stone = matches!(raw, 2 | BIG_BRICK | 21 | STATUE);
        let sound = if is_bridge(raw) {
            crate::audio::Sfx::TileBreakWood
        } else if stone {
            crate::audio::Sfx::TileBreakStone
        } else {
            crate::audio::Sfx::TileBreakDirt
        };
        crate::audio::emit_sfx(&mut sfx, sound);
        let look = if is_bridge(raw) {
            crate::vfx::VfxEvent::WoodDebris { pos }
        } else {
            crate::vfx::VfxEvent::CeilingDebris { pos, stone }
        };
        crate::vfx::emit_vfx(&mut vfx, look);
    }
    dirty.0 |= !grid.crate_debris.is_empty();
    for ((x, y), raw) in std::mem::take(&mut grid.roofs.debris) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        crate::roofs::break_up(&mut sfx, &mut vfx, raw, pos);
    }
    for ((x, y), damage) in std::mem::take(&mut grid.skulls.shot) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        skulls::scatter(&mut sfx, &mut vfx, pos, Some(damage));
    }
    for wound in std::mem::take(&mut grid.wounds) {
        dirty.0 |= wound.is_broken;
        wound.bleed(&mut sfx, &mut vfx, &mut rng);
    }
    for (x, y) in std::mem::take(&mut grid.flesh.broken) {
        dirty.0 = true;
        let pos = Vec2::new(x as f32, y as f32) * TILE;
        alien_flesh::burst(&mut sfx, &mut vfx, pos, &mut rng);
    }
    for _ in 0..std::mem::take(&mut grid.collapse.groans) {
        crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::SlabShake);
    }
    for cell in shaken(&mut grid.roofs.shaking, dt) {
        *z_seq = z_seq.wrapping_add(1);
        let art = terrain_art.as_deref();
        let hp = terrain_hp.as_deref_mut();
        dirty.0 |= drop_behind(&mut commands, art, &mut grid, hp, cell, *z_seq);
    }
    for cell in shaken(&mut grid.shaking, dt) {
        *z_seq = z_seq.wrapping_add(1);
        let art = terrain_art.as_deref();
        let has_fallen = match grid.crate_at(cell.0, cell.1) {
            Some(i) => drop_wide_crate(
                &mut commands,
                art,
                &mut grid,
                terrain_hp.as_deref_mut(),
                i,
                *z_seq,
            ),
            None => {
                drop_block(&mut commands, art, &mut grid, cell, *z_seq);
                true
            }
        };
        if let Some(hp) = terrain_hp.as_deref_mut()
            && has_fallen
        {
            hp.hp[cell.1][cell.0] = 0;
        }
        dirty.0 = true;
    }
}

/// Where the falling blocks are drawn: the crates before the units, and the
/// slabs behind them.
fn falling_z(raw: u8, z_seq: u32) -> f32 {
    let z = if matches!(raw, 12 | SANDBAG) {
        layer(2.0)
    } else {
        crate::vfx::Z_VFX + 0.45
    };
    z + z_seq as f32 * Z_UNIQUE_STEP
}

/// `FallingBlock.StartFalling` of a block of one cell.
fn drop_block(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    (x, y): (usize, usize),
    z_seq: u32,
) {
    let raw = grid.cells[y][x];
    let Rolled { variant, turns } = grid.release_cell(x, y);
    let pos = Vec2::new(x as f32, y as f32) * TILE;
    if matches!(raw, 16 | 17) {
        let barrel = RollingBarrel {
            raw,
            variant,
            turns,
            phase: BarrelPhase::Falling,
            z_angle: 0.0,
            z_angle_vel: 0.0,
            z_angle_target: 0.0,
            pivot: pos,
            start_pos: pos,
            start_col: x,
            row: y,
            roll_dir: 0,
            rolled_onto_units: false,
            vel_y: 0.0,
            fuse: None,
        };
        spawn_rolling_barrel(commands, art, barrel, pos, z_seq);
        return;
    }
    let block = FallingBlock {
        vel_y: 0.0,
        raw,
        variant,
        home: (x, y),
    };
    if is_roof(raw) {
        drop_roof(commands, art, grid.is_city, block, z_seq);
        return;
    }
    let sprite = art.map(|art| loose_sprite(art, grid.is_hell, raw, variant).0);
    let tf = Transform::from_translation(pos.extend(falling_z(raw, z_seq)))
        .with_rotation(quarter_turns(turns));
    commands.spawn((block, sprite.unwrap_or_default(), tf));
}

/// The same of a board or a post of a hut. Returns `false` if it has nowhere to
/// fall to.
fn drop_behind(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    terrain_hp: Option<&mut TerrainHealth>,
    cell: (usize, usize),
    z_seq: u32,
) -> bool {
    let (x, y) = cell;
    let raw = grid.back[y][x];
    if raw == BOARDS && is_barrel_supported(grid, x, y) {
        // `CrateBlock.Land` breaks only what is fast.
        if let Some(board) = grid.roofs.behind.get_mut(&cell) {
            board.is_settled = true;
        }
        grid.let_go(cell, raw, FALL_PUSH);
        // `landDamage`.
        let hit = terrain_hp.map(|hp| crush_terrain_cell(grid, hp, x, y - 1, 1));
        if let Some(CellDamageResult::Destroyed(raw)) = hit {
            grid.collapse.crumbled.push(((x, y - 1), raw));
        }
        // `RoofBlock.Land`.
        grid.disturb(x as i32, y as i32 - 1);
        return false;
    }
    let Some(piece) = grid.roofs.behind.remove(&cell) else {
        return false;
    };
    grid.back[y][x] = 0;
    if raw == BOARDS {
        grid.let_go(cell, raw, FALL_PUSH);
    } else {
        // `canCollapseAboveBlocks` of the posts is off.
        grid.pull(cell, FALL_PUSH);
    }
    let block = FallingBlock {
        vel_y: 0.0,
        raw,
        variant: piece.look,
        home: cell,
    };
    drop_roof(commands, art, grid.is_city, block, z_seq);
    true
}

fn drop_roof(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    is_city: bool,
    block: FallingBlock,
    z_seq: u32,
) {
    let (x, y) = block.home;
    let at = Vec2::new(x as f32, y as f32) * TILE;
    let look = (block.raw, block.variant);
    // Between two of those that stand.
    let lift = (z_seq as f32 + 0.5) * Z_UNIQUE_STEP;
    let roof = stand(commands, art, is_city, look, at, lift);
    commands.entity(roof).insert(block);
}

/// The same of a wide crate. Returns `false` if something still holds it.
fn drop_wide_crate(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    grid: &mut TerrainGrid,
    terrain_hp: Option<&mut TerrainHealth>,
    index: usize,
    z_seq: u32,
) -> bool {
    let wide = grid.crates[index];
    // `BoulderBlock.DamageGroundUnderneath`: whatever still holds one half gives
    // way as well, unless it is too hard.
    if let Some(hp) = terrain_hp {
        for col in wide.cols() {
            if is_barrel_supported(grid, col, wide.row) {
                crush_terrain_cell(grid, hp, col, wide.row - 1, 15);
            }
        }
    }
    let mut cols = wide.cols();
    if cols.any(|col| is_barrel_supported(grid, col, wide.row)) {
        return false;
    }
    grid.release_crate(index);
    commands.spawn((
        FallingBlock {
            vel_y: 0.0,
            raw: wide.raw(),
            variant: 0,
            home: (wide.col, wide.row),
        },
        wide,
        wide.sprite(art),
        Transform::from_xyz(
            wide.col as f32 * TILE,
            wide.row as f32 * TILE,
            falling_z(18, z_seq),
        )
        .with_rotation(quarter_turns(wide.turns)),
    ));
    true
}

/// `health` of a cage.
pub const CAGE_HEALTH: i32 = 5;

/// `Cage`: the bars around a captive, two columns and two rows. They are solid
/// ([`TerrainGrid::caged`]) but no terrain.
#[derive(Clone, Copy, Debug)]
pub struct Bars {
    /// The lower left cell.
    cell: (i32, i32),
    hp: i32,
    is_alien: bool,
}

impl Bars {
    fn cells(self) -> [(i32, i32); 4] {
        let (x, y) = self.cell;
        [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
    }
}

/// What is left of the health of each cell.
#[derive(Resource, Debug, Clone)]
pub struct TerrainHealth {
    pub width: usize,
    pub height: usize,
    pub hp: Vec<Vec<i32>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellDamageResult {
    None,
    /// Also a roof, a boulder, a cage, skulls or flesh that break, or any blow on alien
    /// earth: `update_block_collapse` and `update_rescue_cages` do the rest.
    IgnitedBarrel,
    Chipped(u8),
    Destroyed(u8),
}

/// `health` of the block prefab, down to its `collapseHealthPoint`. 0 for what
/// cannot be destroyed. The themes only differ in the city.
fn block_health(raw: u8, is_city: bool) -> i32 {
    match raw {
        2 if is_city => 8,
        4 if is_city => 10,
        21 if is_city => 9,
        12 | 20 | 30 => 1 - collapse_point(raw),
        31 => 3 - collapse_point(raw),
        32 => 5 - collapse_point(raw),
        SANDBAG => SANDBAG_SHOTS,
        1..=5 | 14 | 36 | 40 | 43 | 45 | 47 | 50 | 52 | 57 => 5,
        8 | 34 | 78 => 9,
        16 | 17 | 37 => 1,
        18 | 44 | 53 => 2,
        TYRE | 61 => 10,
        21 | 46 | 48 => 12,
        MOUTH_PIPE | 26 | 42 | 59 => 8,
        28 => 3,
        _ => 0,
    }
}

/// `health` 4 and `collapseHealthPoint` -1, in halves: only every second shot or
/// strike at a sandbag takes 1.
const SANDBAG_SHOTS: i32 = 10;

/// `collapseHealthPoint`: these start to fall long before they break.
fn collapse_point(raw: u8) -> i32 {
    match raw {
        12 | 20 => -15,
        30 => -5,
        31 => -1,
        32 => -3,
        _ => 0,
    }
}

impl TerrainHealth {
    pub fn from_grid(grid: &TerrainGrid) -> Self {
        let hp = grid
            .cells
            .iter()
            .map(|row| row.iter().map(|&raw| grid.health_of(raw)).collect())
            .collect();
        Self {
            width: grid.width,
            height: grid.height,
            hp,
        }
    }
}

/// In [`TerrainGrid::back`]: what is left of a block that leaves something else
/// than a wall. The rest is the raw value of the block.
const BROKEN: u8 = 0x80;
pub const PIPE: u8 = 28;
/// `PipeBlock.explodeDelayTime`.
const PIPE_FUSE: f32 = 0.11;
const VAULT: u8 = 50;
const CITY_BRICK: u8 = 59;
/// The earth of the jungle behind a block of Hell.
const BROKEN_EARTH: u8 = BROKEN | 1;
const BROKEN_HELL_BRICK: u8 = BROKEN | 2;
/// `BackgroundStoneDoodads`: windows in the back wall.
const WINDOWS: u8 = 29;

/// Background wall type left behind when a foreground terrain block collapses
/// (`Block.SetCollapsedVisuals` -> `DirtBlock.ShowBrokenBackground`), matching
/// each prefab's `backgroundPrefabs` (`DirtBlockBackgroundPrefabs` = 7,
/// `BrickBlockBackgroundPrefabs` = 9; bridges, wood, and barrels leave air).
fn collapsed_back_raw(raw: u8, is_city: bool, is_hell: bool) -> u8 {
    match raw {
        1 | 21 | STATUE | SKULLS | 48 if is_hell => BROKEN_EARTH,
        2 if is_hell => BROKEN_HELL_BRICK,
        1 | 21 | STATUE | 43..=48 | 57 | 78 => 7, // Earth / HellEarth / CityEarth / CaveRock -> dark earth background
        2 if is_city => BROKEN | CITY_BRICK,
        3 | PIPE | MOUTH_PIPE | VAULT | CITY_BRICK => BROKEN | raw,
        2 | 8 => 9, // Brick / BrickBlockBig -> dark brick background
        ALIEN_EARTH | 36 | 37 | 52 => 41, // AlienEarth / AlienFlesh -> alien hive background
        _ => 0,     // Bridges, wood, barrels, ladders, eggs -> empty
    }
}

fn promote_collapsed_background(grid: &mut TerrainGrid, x: usize, y: usize, raw: u8) {
    let back = collapsed_back_raw(raw, grid.is_city, grid.is_hell);
    let wall = grid.back[y][x];
    // `Map.PlaceGround` puts these before the wall behind them.
    let is_before = matches!(raw, 1 | MOUTH_PIPE | 21 | 43 | 48 | 57 | CITY_BRICK | 78);
    if back != 0 && (wall == 0 || is_before && WAS_EARTH_BG.contains(&wall)) {
        grid.back[y][x] = back;
    }
}

/// Seconds an explosive block burns in place after being hit
/// (`BarrelBlock.delayExplosionTime`), or `None` for other blocks.
fn explosive_fuse(raw: u8, variant: usize) -> Option<f32> {
    match raw {
        16 if variant == 0 => Some(0.12),
        16 | 17 | 37 => Some(1.0), // Oil and acid / PropaneBarrel / AlienExplodingFlesh
        eggs::ACID_EGG => Some(eggs::FUSE_TIME),
        _ => None,
    }
}

/// Fuse of a loose propane tank; other barrels blow up as soon as they land.
pub(crate) fn propane_fuse(raw: u8) -> Option<f32> {
    (raw == 17).then(|| explosive_fuse(raw, 2)).flatten()
}

/// Applies the `damage` of a shot or a strike to foreground cell `(x, y)`,
/// returning whether a barrel ignited, a block chipped, or a block shattered.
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
    if grid.raw(x as i32, y as i32) != SANDBAG {
        return wear_terrain_cell(grid, health, x, y, damage);
    }
    // `SandbagBlock.Damage`.
    grid.disturb(x as i32, y as i32);
    wear_terrain_cell(grid, health, x, y, 1)
}

/// The same for a blow of a bro at arm's length.
pub fn strike_terrain_cell(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    x: usize,
    y: usize,
    damage: i32,
) -> CellDamageResult {
    let damage = grid.melee_damage((x, y), damage);
    damage_terrain_cell(grid, health, x, y, damage)
}

/// The same for a blast or a weight.
pub fn crush_terrain_cell(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    x: usize,
    y: usize,
    damage: i32,
) -> CellDamageResult {
    let is_bag = grid.raw(x as i32, y as i32) == SANDBAG;
    let damage = if is_bag { damage * 2 } else { damage };
    wear_terrain_cell(grid, health, x, y, damage)
}

fn wear_terrain_cell(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    x: usize,
    y: usize,
    damage: i32,
) -> CellDamageResult {
    if x >= grid.width || y >= grid.height || x >= health.width || y >= health.height {
        return CellDamageResult::None;
    }
    if let Some(i) = grid.crate_at(x, y) {
        return grid.damage_crate(i, damage.max(1));
    }
    if let Some(i) = grid.cage_at(x, y) {
        let bars = &mut grid.cages[i];
        bars.hp -= damage.max(1);
        let Bars { cell, hp, is_alien } = *bars;
        if is_alien {
            grid.wounds.push(Wound::of_cage(cell, x as i32 > cell.0));
        }
        if hp <= 0 {
            grid.break_cage(cell);
        } else if !is_alien {
            return CellDamageResult::Chipped(SMALL_CAGE);
        }
        return CellDamageResult::IgnitedBarrel;
    }
    if grid.flesh.tear((x as i32, y as i32)) {
        return CellDamageResult::IgnitedBarrel;
    }
    let (x, y) = grid.whole_block((x, y));
    let raw = grid.cells[y][x];
    if raw == 0 || matches!(raw, 6 | 13 | 39 | 63 | 64 | 65) {
        return CellDamageResult::None;
    }
    if grid.light_barrel(x, y) {
        if raw == eggs::ACID_EGG {
            health.hp[y][x] -= damage;
            if health.hp[y][x] <= 0 {
                grid.lit_barrels.insert((x, y), 0.0);
            }
        }
        return CellDamageResult::IgnitedBarrel;
    }
    if health.hp[y][x] <= 0 {
        health.hp[y][x] = grid.health_of(raw);
    }
    let damage = damage.max(1);
    let is_lit = grid.lit_barrels.contains_key(&(x, y));
    let fuse = match raw {
        PIPE => Some(PIPE_FUSE),
        MOUTH_PIPE => Some(mouth_pipes::FUSE),
        _ => None,
    };
    if let Some(fuse) = fuse
        && (is_lit || damage >= health.hp[y][x])
    {
        // `PipeBlock.Collapse`: the next blow does not wait.
        let fuse = if is_lit { 0.0 } else { fuse };
        grid.lit_barrels.insert((x, y), fuse);
        return CellDamageResult::IgnitedBarrel;
    }
    let point = collapse_point(raw);
    if grid.roofs.spent.contains(&(x, y)) {
        health.hp[y][x] = health.hp[y][x].min(-point);
    }
    if matches!(raw, 12 | 20 | 31 | 32) && damage > health.hp[y][x] + point {
        grid.disturb(x as i32, y as i32);
    }
    health.hp[y][x] -= damage;
    if health.hp[y][x] <= 0 {
        grid.collapse_cell(x, y);
        health.hp[y][x] = 0;
        if raw == SKULLS {
            grid.skulls.shot.push(((x, y), damage));
            return CellDamageResult::IgnitedBarrel;
        }
        if raw == ALIEN_EARTH {
            grid.wounds.push(Wound::of(grid, (x, y), true));
            return CellDamageResult::IgnitedBarrel;
        }
        if raw == ALIEN_FLESH {
            grid.flesh.broken.push((x, y));
            return CellDamageResult::IgnitedBarrel;
        }
        if is_roof(raw) || matches!(raw, SANDBAG | SMALL_CAGE | TYRE) {
            grid.roofs.debris.push(((x, y), raw));
            return CellDamageResult::IgnitedBarrel;
        }
        CellDamageResult::Destroyed(raw)
    } else {
        if is_roof(raw) && health.hp[y][x] + point <= 0 {
            grid.roofs.spent.insert((x, y));
        }
        if raw == ALIEN_EARTH {
            grid.wounds.push(Wound::of(grid, (x, y), false));
            return CellDamageResult::IgnitedBarrel;
        }
        CellDamageResult::Chipped(raw)
    }
}

/// The cells with this kind of a block.
pub fn places_of(kind: u8, cells: &[Vec<u8>]) -> BTreeSet<(i32, i32)> {
    let cells = cells.iter().zip(0..).flat_map(|(row, y)| {
        let row = row.iter().zip(0..);
        row.map(move |(&raw, x)| (raw, (x, y)))
    });
    let places = cells.filter(|&(raw, _)| raw == kind);
    places.map(|(_, cell)| cell).collect()
}

/// Raw `TerrainType` foreground grid with `y = 0` at the bottom.
#[derive(Resource, Debug, Clone, Default)]
pub struct TerrainGrid {
    pub width: usize,
    pub height: usize,
    /// There is nothing to the left of this column (`LevelData::start_from`).
    pub first_col: usize,
    pub cells: Vec<Vec<u8>>,
    /// Raw background wall grid (`RAWBG`), same indexing as `cells`.
    pub back: Vec<Vec<u8>>,
    /// Cells marked `Block.replaceOnCollapse = true` (`GroundType.Steel`),
    /// matching `CheckPoint.Update`: the 3 ground blocks directly underneath
    /// each checkpoint (`(x-1, y-1)`, `(x, y-1)`, `(x+1, y-1)`), and the 5 ones
    /// underneath a tower (`SuperCheckpoint.Start`), turn into indestructible
    /// `Steel` (`13`) when destroyed so flags never float in air.
    pub steel_on_collapse: HashSet<(usize, usize)>,
    /// Indices into `LevelData::doodads` of the broken crates.
    pub collapsed_doodads: HashSet<usize>,
    /// Where the crates have just gone to pieces, and their looks.
    pub crate_debris: Vec<(Vec2, usize)>,
    /// Cooking explosive ammunition crates keyed by `WideCrate::doodad`.
    pub cooking_crates: HashMap<usize, ExplosiveCook>,
    /// World centers of cells belonging to explosive crates that just detonated.
    pub explosive_crate_blasts: Vec<Vec2>,
    /// The small boulders that a blow rolls away, and to which side.
    pub shoved: Vec<((usize, usize), i32)>,
    /// All barrels and roofs, and the other blocks with a look or a turn of their
    /// own.
    pub rolled: HashMap<(usize, usize), Rolled>,
    /// Burning explosive cells and the seconds left on their fuses.
    pub lit_barrels: BTreeMap<(usize, usize), f32>,
    /// Cells of the cages: solid, but not terrain.
    pub caged: HashSet<(i32, i32)>,
    /// The cages of the captive bros that stand or hang.
    pub cages: Vec<Bars>,
    /// The wide crates that stand.
    pub crates: Vec<WideCrate>,
    pub collapse: Collapse,
    /// The loose blocks that lost their hold, and the seconds until they fall.
    /// A wide crate is in its lower left cell.
    pub shaking: BTreeMap<(usize, usize), f32>,
    pub roofs: Roofs,
    pub skulls: Skulls,
    /// The blows on alien earth in this frame.
    pub wounds: Vec<Wound>,
    pub flesh: Flesh,
    pub fires: BlockFires,
    pub pipes: Pipes,
    /// `otherBigBlockPieces`: what breaks with a cell of a big block or a statue.
    pub joined: HashMap<(i32, i32), Vec<(i32, i32)>>,
    /// Where broken crates threw their ammo out.
    pub spilled: Vec<Vec2>,
    /// Where broken cages let their prisoners go.
    pub freed: Vec<Vec2>,
    /// The closed doors, and the glass that is whole.
    pub barriers: Vec<Rect>,
    /// The bridges below other blocks: a support without a deck
    /// (`BridgeWithGirders.underneathPiece`).
    pub supports: HashSet<(usize, usize)>,
    /// The blocks under barbed wire, and if a hero has bled on it.
    pub wire: HashMap<(i32, i32), bool>,
    /// How many blocks have been destroyed.
    pub destroyed: u32,
    pub theme: BiomeTheme,
    pub is_city: bool,
    pub is_hell: bool,
}

impl TerrainGrid {
    pub fn from_level(level: &LevelData) -> Self {
        let is_hell = level.biome_theme() == BiomeTheme::Hell;
        let is_ground = |&(x, y): &(i32, i32)| {
            let row = usize::try_from(y)
                .ok()
                .and_then(|y| level.raw_terrain.get(y));
            let raw = row.and_then(|row| row.get(usize::try_from(x).ok()?));
            raw.is_some_and(|raw| !matches!(raw, 0 | 6 | 13 | 16 | 17))
        };
        let mut steel_on_collapse = HashSet::new();
        for d in &level.doodads {
            let below = |reach: i32| (-reach..=reach).map(|aside| (d.x + aside, d.y - 1));
            let cells: Vec<_> = match d.dtype {
                3 => below(1).collect(),
                TOWER => below(2).collect(),
                ZIPLINE => holders(d, is_hell, is_ground),
                _ => continue,
            };
            let cells = cells.into_iter().filter(is_ground);
            steel_on_collapse.extend(cells.map(|(x, y)| (x as usize, y as usize)));
        }
        let mut grid = Self {
            width: level.width,
            height: level.height,
            first_col: level.first_col,
            cells: level.raw_terrain.clone(),
            back: level.raw_back.clone(),
            steel_on_collapse,
            collapsed_doodads: HashSet::new(),
            crate_debris: Vec::new(),
            rolled: HashMap::new(),
            lit_barrels: BTreeMap::new(),
            caged: crate::corpse_cages::covered_cells(level),
            theme: level.biome_theme(),
            is_city: level.biome_theme() == BiomeTheme::City,
            is_hell: level.biome_theme() == BiomeTheme::Hell,
            flesh: Flesh::of(&level.raw_terrain),
            pipes: Pipes::of(&level.raw_terrain),
            ..default()
        };
        for (cells, back) in grid.cells.iter().zip(&mut grid.back) {
            for (raw, back) in cells.iter().zip(back) {
                // `Map.PlaceGround` puts a wall behind every slab.
                if *raw == 12 {
                    *back = 9;
                }
                // `AlienFleshBlock.Update`.
                if *raw == ALIEN_FLESH && *back == 0 {
                    *back = 41;
                }
            }
        }
        let cells = (0..grid.height).flat_map(|y| (0..grid.width).map(move |x| (x, y)));
        grid.supports = cells
            .filter(|&(x, y)| {
                let (x, y) = (x as i32, y as i32);
                is_bridge(grid.raw(x, y))
                    && grid.raw(x, y + 1) != 0
                    && OVER_SUPPORTS.contains(&grid.block_ground_type(x, y + 1))
            })
            .collect();
        grid.settle_roofs(&level.doodads);
        grid.join_blocks();
        grid.pile_sandbags();
        grid.roll_barrels(level, 0);
        for (doodad, d) in level.doodads.iter().enumerate() {
            if let Some(wide) = WideCrate::of(doodad, d, level.biome_theme()) {
                // `BoulderBlock.AddSelfToMapGridAtStart`: whatever is there.
                for (x, y) in wide.cells() {
                    if let Some(cell) = grid.cells.get_mut(y).and_then(|row| row.get_mut(x)) {
                        *cell = 0;
                    }
                }
                grid.stand_crate(wide);
            }
            let block = match (d.dtype, d.variation, level.biome_theme()) {
                // `TyreBlock` among the `outdoorDoodads`.
                (11, 0, BiomeTheme::Forest) => TYRE,
                // `crateAmmo`.
                (59, 0, _) => 18,
                _ => continue,
            };
            let at = (d.x as usize, d.y as usize);
            if let Some(cell) = grid.cells.get_mut(at.1).and_then(|row| row.get_mut(at.0)) {
                *cell = block;
                if block == 18 {
                    grid.rolled.entry(at).or_default().variant = AMMO_CRATE;
                }
            }
        }
        let is_cage = |d: &&Doodad| matches!(d.dtype, 1 | 2 | ALIEN_CAGE);
        for d in level.doodads.iter().filter(is_cage) {
            grid.stand_cage((d.x, d.y - 1), CAGE_HEALTH, d.dtype == ALIEN_CAGE);
        }
        let wire = level.doodads.iter().filter(|d| is_wire(d, grid.is_city));
        let wire = wire.map(|d| (d.x, d.y - 1));
        grid.wire = wire
            .filter(|&(x, y)| grid.is_solid(x, y))
            .map(|block| (block, false))
            .collect();
        grid
    }

    /// `ShowForeground` of the big blocks and the statues.
    pub fn join_blocks(&mut self) {
        let cells =
            (0..self.height as i32).flat_map(|y| (0..self.width as i32).map(move |x| (x, y)));
        let mates = cells.filter_map(|(x, y)| Some(((x, y), big_blocks::part(self, x, y)?.mates)));
        self.joined = mates.collect();
    }

    /// `Map.PlaceGround`: which picture every sandbag has, and whether it is one
    /// of the top of a heap.
    fn pile_sandbags(&mut self) {
        let is_open = |x, y| matches!(self.raw(x, y), 0 | SANDBAG);
        let mut piled = vec![];
        for (y, row) in self.cells.iter().enumerate() {
            for x in (0..row.len()).filter(|&x| row[x] == SANDBAG) {
                let (col, row) = (x as i32, y as i32);
                let is_top =
                    self.raw(col, row + 1) == 0 && is_open(col - 1, row) && is_open(col + 1, row);
                let variant = usize::from(is_top) + 2 * (x % 2);
                piled.push(((x, y), Rolled { variant, turns: 0 }));
            }
        }
        self.rolled.extend(piled);
    }

    /// The block under the barbed wire around a unit
    /// (`TestVanDammeAnim.IsSurroundedByBarbedWire`).
    pub fn wire_at(&self, feet: Vec2) -> Option<(i32, i32)> {
        const HEIGHT: f32 = 10.0;
        // The feet on the ground are not always exactly there.
        const BELOW: f32 = 0.5;
        let up = feet.y - TILE * 0.5 + BELOW;
        let block = (
            (feet.x / TILE + 0.5).floor() as i32,
            (up / TILE).floor() as i32,
        );
        let is_in = up.rem_euclid(TILE) < HEIGHT + BELOW
            && self.wire.contains_key(&block)
            && self.is_solid(block.0, block.1);
        is_in.then_some(block)
    }

    /// A level as the game starts it: `Map.woodBlockCount` and
    /// `Map.barrelBlockCount` begin anywhere.
    pub fn load(level: &LevelData) -> Self {
        let mut grid = Self::from_level(level);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        // `Random.Range(0, 145)` and `Random.Range(0, 100)`.
        grid.hide_ammo(level, nanos % 145);
        grid.roll_barrels(level, nanos as usize / 1000 % 100);
        grid
    }

    /// Chooses the kind of every barrel by the odds of the level
    /// (`Map.PlaceGround`), when `count` of them went before: 0 ordinary, 1 oil,
    /// 2 propane, 3 acid.
    pub fn roll_barrels(&mut self, level: &LevelData, mut count: usize) {
        let odds = &level.meta;
        for x in 0..level.width {
            for (y, row) in level.raw_terrain.iter().enumerate() {
                if row[x] != 16 {
                    continue;
                }
                count += 1;
                let roll = |modulus: usize| (count * x * y % modulus) as f32 / (modulus - 1) as f32;
                let above = level.raw_terrain.get(y + 1).map(|row| row[x]);
                let variant = if odds.propane_prob > roll(57) && above == Some(0) {
                    2
                } else if odds.oil_barrel_prob > roll(67) {
                    1
                } else if odds.acid_barrel_prob > roll(79) {
                    3
                } else {
                    0
                };
                // The same prefab as `PropaneBarrel`.
                self.cells[y][x] = if variant == 2 { 17 } else { 16 };
                self.rolled.insert((x, y), Rolled { variant, turns: 0 });
            }
        }
        // `TerrainHelperRotateLeft` and `TerrainHelperRotateRight`.
        for d in level.doodads.iter().filter(|d| d.dtype == 30) {
            if matches!(self.raw(d.x, d.y), 16..=18) {
                let block = self.rolled.entry((d.x as usize, d.y as usize));
                block.or_default().turns = if d.variation == 0 { 1 } else { -1 };
            }
        }
    }

    /// Lights the explosive block at `(x, y)`, if there is one.
    pub fn light_barrel(&mut self, x: usize, y: usize) -> bool {
        let variant = barrel_variant_at(self, x, y);
        let fuse = explosive_fuse(self.cells[y][x], variant);
        if let Some(fuse) = fuse {
            self.lit_barrels.entry((x, y)).or_insert(fuse);
        }
        fuse.is_some()
    }

    /// `BarrelBlock.Burn` and `ForceBurn`: its fuse burns anew.
    pub fn relight_barrel(&mut self, (x, y): (usize, usize)) -> bool {
        let raw = self.cells[y][x];
        let fuse = explosive_fuse(raw, barrel_variant_at(self, x, y));
        let Some(fuse) = fuse.filter(|_| matches!(raw, 16 | 17)) else {
            return false;
        };
        self.lit_barrels.insert((x, y), fuse);
        true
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

    /// The cell that stands for the whole block in `(x, y)`: wide crates and
    /// tanks have more of them.
    pub fn whole_block(&self, (x, y): (usize, usize)) -> (usize, usize) {
        match (self.crate_at(x, y), self.cage_at(x, y)) {
            (Some(i), _) => (self.crates[i].col, self.crates[i].row),
            (_, Some(i)) => {
                let (x, y) = self.cages[i].cell;
                (x as usize, y as usize)
            }
            _ => self.tank_under(x as i32, y as i32).unwrap_or((x, y)),
        }
    }

    fn cage_at(&self, x: usize, y: usize) -> Option<usize> {
        let cell = (x as i32, y as i32);
        self.cages.iter().position(|c| c.cells().contains(&cell))
    }

    /// `Cage.PlaceCageBlocks`. `cell` is the lower left one.
    pub fn stand_cage(&mut self, cell: (i32, i32), hp: i32, is_alien: bool) {
        let bars = Bars { cell, hp, is_alien };
        self.caged.extend(bars.cells());
        self.cages.push(bars);
    }

    /// `IsBouncy` of the cages.
    pub fn has_alien_cage(&self, cell: (i32, i32)) -> bool {
        let mut cages = self.cages.iter();
        cages.any(|bars| bars.is_alien && bars.cells().contains(&cell))
    }

    pub fn has_cage(&self, cell: (i32, i32)) -> bool {
        self.cages.iter().any(|bars| bars.cell == cell)
    }

    /// `Cage.Collapse`: what stands on either half comes down.
    pub fn break_cage(&mut self, cell: (i32, i32)) {
        let Some(i) = self.cages.iter().position(|bars| bars.cell == cell) else {
            return;
        };
        for cell in self.cages.swap_remove(i).cells() {
            self.caged.remove(&cell);
        }
        self.destroyed += 1;
        let (x, y) = cell;
        self.disturb(x, y + 2);
        self.disturb(x + 1, y + 2);
    }

    /// `BroBase.TryMeleeTerrain`: a blow at arm's length opens a cage at once.
    pub fn melee_damage(&self, (x, y): (usize, usize), damage: i32) -> i32 {
        if self.cage_at(x, y).is_some() {
            CAGE_HEALTH
        } else {
            damage
        }
    }

    /// Fills the cells of a crate. Returns `false` if there is no room.
    pub fn stand_crate(&mut self, wide: WideCrate) -> bool {
        let free = |(x, y): (usize, usize)| self.cells.get(y).and_then(|r| r.get(x)) == Some(&0);
        if !wide.cells().all(free) {
            return false;
        }
        for (x, y) in wide.cells() {
            self.cells[y][x] = wide.raw();
            self.rolled.remove(&(x, y));
        }
        self.crates.push(wide);
        true
    }

    /// Starts the `Doodad Small Crate 3 Explosives` cook-off if not already burning.
    pub fn ignite_explosive_crate(&mut self, doodad: usize) {
        self.cooking_crates
            .entry(doodad)
            .or_insert_with(|| ExplosiveCook::new(doodad));
    }

    pub fn is_explosive_crate_flashing(&self, doodad: usize) -> bool {
        self.cooking_crates
            .get(&doodad)
            .is_some_and(ExplosiveCook::is_flashing)
    }

    fn damage_crate(&mut self, index: usize, damage: i32) -> CellDamageResult {
        let (doodad, is_explosive, raw, col, row, hp) = {
            let wide = &mut self.crates[index];
            wide.hp -= damage;
            (
                wide.doodad,
                wide.is_explosive(),
                wide.raw(),
                wide.col,
                wide.row,
                wide.hp,
            )
        };
        if is_explosive {
            self.ignite_explosive_crate(doodad);
        }
        if hp > 0 {
            return CellDamageResult::Chipped(raw);
        }
        self.collapse_cell(col, row);
        if raw == HEAVY {
            return CellDamageResult::IgnitedBarrel;
        }
        CellDamageResult::Destroyed(raw)
    }

    /// `FallingBlock.DamageInternal`: a small boulder without `health` rolls away from
    /// the blow until it reaches its `collapseHealthPoint` of -10.
    pub fn shove(&mut self, (x, y): (usize, usize), from: f32) {
        let away = x as f32 * TILE - from;
        let is_worn = |i: usize| self.crates[i].is_small() && self.crates[i].hp < 10;
        if away != 0.0 && self.crate_at(x, y).is_some_and(is_worn) {
            self.shoved.push(((x, y), away.signum() as i32));
        }
    }

    /// Leaves the debris of a crate that is no longer in the grid.
    pub fn shatter_crate(&mut self, wide: WideCrate) {
        self.collapsed_doodads.insert(wide.doodad);
        let debris = wide
            .cells()
            .map(|(x, y)| (Vec2::new(x as f32, y as f32) * TILE, wide.look));
        self.crate_debris.extend(debris);
        if wide.is_explosive() {
            self.cooking_crates.remove(&wide.doodad);
            for (x, y) in wide.cells() {
                self.explosive_crate_blasts
                    .push(Vec2::new(x as f32, y as f32) * TILE);
            }
        }
        if wide.look == WIDE_AMMO_CRATE {
            // `ammoXOffset`: half a cell.
            let middle = Vec2::new(wide.col as f32 + 0.5, wide.row as f32);
            self.spilled.push(middle * TILE);
        }
    }

    /// Collapses foreground cell `(x, y)`. Returns `true` if `replaceOnCollapse`
    /// turned it into indestructible `Steel` (`13`), or `false` if it became air.
    pub fn collapse_cell(&mut self, x: usize, y: usize) -> bool {
        self.break_cell(x, y, 1.0)
    }

    /// `Block.Collapse` with the chance that the next block follows.
    fn break_cell(&mut self, x: usize, y: usize, chance: f32) -> bool {
        self.destroyed += 1;
        if let Some(i) = self.crate_at(x, y) {
            let wide = self.release_crate(i);
            for cell in wide.cells() {
                self.remember(cell, wide.raw(), 0.0);
            }
            self.shatter_crate(wide);
            return false;
        }
        let raw = self.cells[y][x];
        if self.steel_on_collapse.remove(&(x, y)) {
            self.clear_cell(x, y);
            self.cells[y][x] = 13;
            return true;
        }
        let rolled = self.burn_out(x, y, chance);
        self.spill(raw, rolled.variant, Vec2::new(x as f32, y as f32) * TILE);
        promote_collapsed_background(self, x, y, raw);
        false
    }

    /// What was in a crate or a small cage that breaks.
    pub fn spill(&mut self, raw: u8, variant: usize, at: Vec2) {
        match (raw, variant) {
            (18, AMMO_CRATE) => self.spilled.push(at),
            (SMALL_CAGE, _) => self.freed.push(at),
            _ => {}
        }
    }

    /// `Block.DestroyBlockInternal`: the block is gone where it stood. Returns how
    /// it lay.
    pub fn burn_out(&mut self, x: usize, y: usize, chance: f32) -> Rolled {
        let raw = self.cells[y][x];
        self.roofs.held.remove(&(x, y));
        // `FallingBlock.DelayedCollapseAbove` has no chance of its own.
        let chance = if is_loose(raw) { 0.0 } else { chance };
        self.remember((x, y), raw, chance);
        if is_loose(raw) {
            self.release_cell(x, y)
        } else {
            self.clear_cell(x, y)
        }
    }

    /// `FallingBlock.StartFalling`: takes a loose block out of the cell whole.
    /// Returns how it lay.
    fn release_cell(&mut self, x: usize, y: usize) -> Rolled {
        let raw = self.cells[y][x];
        let push = self.push_of((x, y));
        let rolled = self.clear_cell(x, y);
        self.let_go((x, y), raw, push);
        rolled
    }

    /// The same of a wide crate.
    fn release_crate(&mut self, index: usize) -> WideCrate {
        let wide = self.crates.swap_remove(index);
        let push = self.push_of((wide.col, wide.row));
        for (x, y) in wide.cells() {
            self.clear_cell(x, y);
        }
        for cell in wide.cells() {
            self.let_go(cell, wide.raw(), push);
        }
        wide
    }

    fn push_of(&self, cell: (usize, usize)) -> f32 {
        self.collapse.chances.get(&cell).unwrap_or(&1.0) * FALL_PUSH
    }

    /// `FallingBlock.ClearBlockOnRoll`: a barrel, a crate, or a boulder rolls away.
    pub fn roll_cell(&mut self, x: usize, y: usize) -> Rolled {
        self.crates.retain(|wide| (wide.col, wide.row) != (x, y));
        let rolled = self.clear_cell(x, y);
        self.disturb(x as i32, y as i32 + 1);
        rolled
    }

    /// Empties the cell. Returns how the block lay.
    fn clear_cell(&mut self, x: usize, y: usize) -> Rolled {
        let cell = (x, y);
        self.cells[y][x] = 0;
        self.lit_barrels.remove(&cell);
        self.shaking.remove(&cell);
        self.collapse.chances.remove(&cell);
        self.roofs.spent.remove(&cell);
        self.skulls.clear(cell);
        self.rolled.remove(&cell).unwrap_or_default()
    }

    /// `FallingBlock.CollapseSurroundingBlocksOnFall`: what a loose block does to
    /// those around it as soon as it has gone.
    fn let_go(&mut self, (x, y): (usize, usize), raw: u8, push: f32) {
        self.tear_below((x, y), raw);
        if !matches!(raw, 18 | TYRE | HEAVY | SMALL_CAGE) {
            let (x, y) = (x as i32, y as i32);
            for (x, y) in [(x, y), (x, y + 1), (x - 1, y), (x + 1, y)] {
                if self.back_raw(x, y) == BOARDS {
                    self.loosen(x, y);
                }
            }
        }
        self.pull((x, y), push);
    }

    /// The same without what stands behind.
    fn pull(&mut self, (x, y): (usize, usize), push: f32) {
        let (x, y) = (x as i32, y as i32);
        self.topple(x, y + 1);
        for side in [1, -1] {
            // The ray of 24 px touches the block behind a gap.
            let is_gap = !self.is_solid(x + side, y) && self.is_solid(x + 2 * side, y);
            let hit = if is_gap { x + 2 * side } else { x + side };
            self.crumble_beside(hit, y, push);
        }
    }

    /// The rest follows after [`COLLAPSE_DELAY`].
    fn remember(&mut self, cell: (usize, usize), raw: u8, chance: f32) {
        let (chance, delay) = match raw {
            // `SandBlock.RunCollapseLogic`.
            SKULLS => (1.0, self.skulls.delay(cell)),
            _ => (chance, COLLAPSE_DELAY),
        };
        self.collapse.broken.push(Broken {
            cell,
            raw,
            chance,
            delay,
        });
    }

    /// A block that fell out of the cell `home` has gone to pieces.
    pub fn wreck_fallen(&mut self, home: (usize, usize), raw: u8) {
        self.destroyed += 1;
        self.roofs.held.remove(&home);
        self.remember(home, raw, 0.0);
    }

    /// `FallingBlock.Disturb`: a loose block without a hold begins to shake.
    pub fn disturb(&mut self, x: i32, y: i32) {
        self.shake(x, y, shake_time(self.raw(x, y)));
    }

    /// The same of what stands in the cell, be it a post of a hut.
    fn topple(&mut self, x: i32, y: i32) {
        if self.back_raw(x, y) == HUT {
            self.loosen(x, y);
        } else {
            self.disturb(x, y);
        }
    }

    fn shake(&mut self, x: i32, y: i32, seconds: f32) {
        if x < 0 || y < 0 || !is_loose(self.raw(x, y)) {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let wide = self.crate_at(x, y).map(|i| self.crates[i]);
        let cell = wide.map_or((x, y), |wide| (wide.col, wide.row));
        let is_held = match (wide, self.cells[y][x]) {
            (Some(wide), _) => wide
                .cols()
                .all(|col| is_barrel_supported(self, col, wide.row)),
            // Either end of a lying tank holds it.
            (None, 17) => {
                let far = x as i32 - self.rolled.get(&cell).map_or(0, |r| r.turns.signum());
                [x, far.max(0) as usize]
                    .iter()
                    .any(|&col| is_barrel_supported(self, col, y))
            }
            (None, raw) => {
                is_barrel_supported(self, x, y)
                    || self.roofs.held.contains(&cell) && !is_roof(raw)
                    || is_roof(raw) && self.is_hung(x as i32, y as i32)
            }
        };
        if !is_held && let Entry::Vacant(entry) = self.shaking.entry(cell) {
            entry.insert(seconds);
            self.collapse.groans += usize::from(self.cells[y][x] == 12);
        }
    }

    /// `Block.RunCollapseLogic` of the blocks that broke [`COLLAPSE_DELAY`] ago.
    /// Returns the ones that crumbled with them.
    fn crumble(&mut self, dt: f32) -> Vec<((usize, usize), u8)> {
        let mut ready = Vec::new();
        self.collapse.broken.retain_mut(|broken| {
            broken.delay -= dt;
            if broken.delay <= 0.0 {
                ready.push(*broken);
            }
            broken.delay > 0.0
        });
        for cell in self.skulls.broken(dt) {
            self.collapse.crumbled.push((cell, SKULLS));
            self.break_cell(cell.0, cell.1, 1.0);
        }
        for Broken {
            cell: (x, y),
            raw,
            mut chance,
            ..
        } in ready
        {
            let (ix, iy) = (x as i32, y as i32);
            if matches!(raw, BIG_BRICK | STATUE) {
                self.break_mates((ix, iy));
                chance = 0.001;
            }
            let above = match (self.back_raw(ix, iy + 1), self.raw(ix, iy + 1)) {
                (HUT, _) => HUT,
                // Only one that came to rest stands on the block.
                (BOARDS, 0) => BOARDS,
                (_, raw) => raw,
            };
            let is_unlucky = next_unit(&mut self.collapse.seed) <= chance;
            let goes = match follows(raw, above) {
                Follows::Never => false,
                Follows::ByChance => is_unlucky,
                Follows::Always => true,
            };
            // `collapseChanceMultiplier`: 0.5 of the metal and the stone bridge.
            let is_wooden = matches!(raw, 4 | 5 | 40) && !(raw == 5 && self.is_hell);
            let fade = if is_wooden { 1.0 } else { 0.5 };
            let faded = (chance * fade).min(1.0);
            if goes && above == BOARDS {
                self.wake_board((x, y + 1));
            } else if goes && is_loose(above) {
                if chance > 0.0 {
                    let block = self.whole_block((x, y + 1));
                    let kept = self.collapse.chances.entry(block).or_insert(1.0);
                    *kept = kept.min(faded);
                }
                self.topple(ix, iy + 1);
            } else if goes && chance > 0.0 {
                self.collapse.crumbled.push(((x, y + 1), above));
                self.break_cell(x, y + 1, faded);
            }
            self.topple(ix, iy - 1);
            if y > 0 {
                self.wake_board((x, y - 1));
            }
            let push = match raw {
                BOARDS => 0.0,
                raw if is_roof(raw) => 0.0,
                raw if is_bridge(raw) => chance,
                _ => 1.0,
            };
            for side in [ix + 1, ix - 1] {
                self.crumble_beside(side, iy, push);
            }
            if is_bridge(raw) {
                self.crumble_beside(ix, iy - 1, 1.0);
            }
            if raw == SKULLS {
                // The ray of 24 px touches the block behind a gap.
                let is_gap = !self.is_solid(ix, iy - 1) && self.is_solid(ix, iy - 2);
                self.crumble_beside(ix, iy - 1 - i32::from(is_gap), -1.0);
            }
        }
        std::mem::take(&mut self.collapse.crumbled)
    }

    /// `StatueBlock.DelayedCollapseAbove`: the other pieces, whatever stands there.
    fn break_mates(&mut self, cell: (i32, i32)) {
        for (x, y) in self.joined.get(&cell).cloned().unwrap_or_default() {
            let raw = self.raw(x, y);
            if is_loose(raw) {
                self.disturb(x, y);
            } else if self.health_of(raw) > 0 {
                let cell = (x as usize, y as usize);
                self.collapse.crumbled.push((cell, raw));
                self.break_cell(cell.0, cell.1, 1.0);
            }
        }
    }

    /// `CrumbleBridge` of a block beside a lost one.
    fn crumble_beside(&mut self, x: i32, y: i32, chance: f32) {
        let raw = self.raw(x, y);
        let cell = (x.max(0) as usize, y.max(0) as usize);
        if raw == 0 {
            self.wake_board(cell);
        } else if is_bridge(raw) {
            // Two planks go with a broken one, and all those that hang on nothing.
            let chance = if chance <= 0.7 && !self.is_bridge_held(x, y) {
                2.0
            } else {
                chance
            };
            if chance > 0.7 {
                self.break_cell(cell.0, cell.1, chance * 0.8);
                self.collapse.crumbled.push((cell, raw));
            }
        } else if raw == SKULLS {
            self.skulls.crumble(cell, chance);
        } else if is_roof(raw) {
            if chance > 0.7 || !self.is_hung(x, y) {
                self.roofs.spent.insert(cell);
                self.disturb(x, y);
            }
        } else if is_loose(raw) {
            let is_wide = self.crate_at(cell.0, cell.1).is_some();
            if chance > if is_wide { PUSH_WIDE } else { PUSH_LOOSE } {
                let block = self.whole_block(cell);
                self.collapse.chances.insert(block, chance * PUSH_KEPT);
                self.disturb(x, y);
            }
        }
    }

    /// `Block.IsSolid`, on which a roof can lean.
    pub fn is_firm(&self, x: i32, y: i32) -> bool {
        match self.raw(x, y) {
            0 => false,
            raw if is_bridge(raw) => self.is_bridge_held(x, y),
            raw => !is_loose(raw),
        }
    }

    /// `BridgeBlock.IsConnectedToGround`, as odd as it is: on the right any
    /// block will do, even another plank.
    fn is_bridge_held(&self, x: i32, y: i32) -> bool {
        let to_the_left = || (1..=20).map(|step| self.raw(x - step, y));
        self.raw(x + 1, y) != 0
            || to_the_left()
                .find(|&raw| !is_bridge(raw) && !matches!(raw, 19 | 20 | 83))
                .is_some_and(|raw| raw != 0)
    }

    /// Health of a whole block of this level.
    pub fn health_of(&self, raw: u8) -> i32 {
        block_health(raw, self.is_city)
    }

    /// `Block.health`: some blocks do not break before it is far below 0.
    pub fn strength(&self, health: &TerrainHealth, (x, y): (usize, usize)) -> i32 {
        if let Some(i) = self.crate_at(x, y) {
            // `collapseHealthPoint` of all `DoodadCrate` is -1.
            return self.crates[i].hp - 1;
        }
        let raw = self.cells[y][x];
        let left = match health.hp[y][x] {
            left @ 1.. => left,
            _ => self.health_of(raw),
        };
        left + collapse_point(raw)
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
            MOUTH_PIPE => 56,
            16 => 26,
            17 => 27, // PropaneBarrel
            18 => 33,
            19 => 34, // Tyre
            20 => 35, // Roof
            21 => 42,
            26 => 47, // AlienEgg
            28 => 49, // Pipe
            HEAVY => 32,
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
    /// EarthMiddle/Earth/CaveEarth prefabs all store 2, every brick block
    /// stores 7, and the road of the city is a `CaveRock`.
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
            2 | 3 | VAULT | CITY_BRICK => 7,
            4 | 5 | TYRE | 40 | 61 | 83 => 12,
            6 | 39 | 63 | 64 | 65 => 16,
            7 => 3,
            8 => 18,
            9 => 8,
            12 => 22,
            13 => 48,
            14 => 55,
            MOUTH_PIPE => 56,
            16 => 26,
            17 => 27,
            18 => 33,
            20 => 35,
            21 | 78 => 42,
            26 => 47,
            PIPE => 49,
            HEAVY => 32,
            30 => 51,
            31 => 60,
            32 => 52,
            34 => 54,
            36 => 62,
            37 => 63,
            42 => 68,
            43 if self.is_hell => 74,
            43 => 2,
            44 => 70,
            45 => 71,
            46 => 72,
            47 => 74,
            48 => 75,
            52 => 79,
            53 => 80,
            57 => 0,
            _ => 4,
        }
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        is_solid_gt(self.ground_type(x, y)) && !self.is_support(x, y)
            || self.tank_under(x, y).is_some()
            || self.caged.contains(&(x, y))
    }

    /// What is solid in a cell and in the way of this box: all of the cell, or as much as
    /// the flesh in it has grown.
    fn solid_part(&self, (x, y): (i32, i32), min: Vec2, max: Vec2) -> Option<(Vec2, Vec2)> {
        if self.is_solid(x, y) {
            return Some(cell_bounds(x, y));
        }
        let part = self.flesh.grown((x, y))?;
        let is_hit = part.min.cmplt(max).all() && part.max.cmpgt(min).all();
        is_hit.then_some((part.min, part.max))
    }

    fn is_support(&self, x: i32, y: i32) -> bool {
        is_bridge(self.raw(x, y)) && self.supports.contains(&(x as usize, y as usize))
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
    /// ground type is in the solid-terrain set. There is ground around the map.
    pub fn is_block_solid_terrain(&self, x: i32, y: i32) -> bool {
        self.is_one_of(SOLID_TERRAIN_TYPES, x, y)
    }

    /// `Map.IsBlockSolidTerrain` with a ground type, as `ShowForeground` asks.
    fn hides_edge(&self, x: i32, y: i32) -> bool {
        self.is_one_of(EDGE_HIDING_TYPES, x, y)
    }

    /// Whether the block is of these ground types; there are some all around the map.
    fn is_one_of(&self, types: &[u8], x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return true;
        }
        self.raw(x, y) != 0 && types.contains(&self.block_ground_type(x, y))
    }

    /// `Map.IsBlockCompatible`: neighbor block exists and its ground type is
    /// compatible with `gt_self`.
    pub fn is_block_compatible(&self, gt_self: u8, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return true;
        }
        if self.raw(x, y) == 0 {
            return false;
        }
        is_terrain_compatible(gt_self, self.block_ground_type(x, y))
    }

    /// What the ladder at `(x, y)` shows (`Map.PlaceGround`). The original asks
    /// while it builds the level column by column: the right neighbour does not
    /// stand yet, and neither do the barrels, the crates, and the tyres.
    pub fn ladder_look(&self, x: i32, y: i32) -> LadderLook {
        let is_ladder = |x, y| matches!(self.raw(x, y), 6 | 39 | 63..=65);
        let is_solid = |x: i32, y: i32| {
            let is_inside = x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32;
            !is_inside || !(matches!(self.raw(x, y), 0 | 16..=TYRE | HEAVY) || is_ladder(x, y))
        };
        if is_solid(x - 1, y) && !is_solid(x - 1, y + 1) && !is_solid(x - 1, y + 2) {
            LadderLook::Ledge
        } else if is_ladder(x, y + 1) {
            LadderLook::Rungs
        } else {
            LadderLook::End
        }
    }

    /// `Map.WasBlockEarth`: used by the background-wall autotiler.
    pub fn was_block_earth(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return true;
        }
        let bg = self.back_raw(x, y);
        if bg != 0 {
            return bg & BROKEN != 0 || WAS_EARTH_BG.contains(&bg);
        }
        WAS_EARTH_FG.contains(&self.raw(x, y))
    }

    /// `Map.WasBlockOriginallySolid` or `Map.WasBlockEarth`.
    pub fn was_solid(&self, x: i32, y: i32) -> bool {
        WAS_EARTH_FG.contains(&self.raw(x, y)) || self.was_block_earth(x, y)
    }

    pub fn left_edge(&self) -> f32 {
        self.first_col as f32 * TILE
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
                    if let Some((cmin, cmax)) = grid.solid_part((tx, ty), min, max) {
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
                    if let Some((cmin, cmax)) = grid.solid_part((tx, ty), min, max) {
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
    /// A slab that nobody falls through when he holds Down, or as a bomber who runs
    /// at the hero, and that stops a head from below.
    pub is_floor: bool,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct OneWayPlatforms(pub Vec<OneWayPlatform>);

impl OneWayPlatforms {
    /// Puts the platforms of something that moves in place of those that it had.
    pub fn lay(
        &mut self,
        laid: &mut Vec<OneWayPlatform>,
        platforms: impl IntoIterator<Item = OneWayPlatform>,
    ) {
        self.0.retain(|platform| !laid.contains(platform));
        laid.clear();
        laid.extend(platforms);
        self.0.extend_from_slice(laid);
    }
}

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
    if next_pos.y > prev_pos.y + 0.05 {
        return None;
    }
    let min_x = next_pos.x - half_width + SKIN;
    let max_x = next_pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x || (ignore && !p.is_floor) {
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
    let min_x = pos.x - half_width + SKIN;
    let max_x = pos.x + half_width - SKIN;
    let mut best: Option<f32> = None;
    for p in platforms {
        if max_x <= p.min_x || min_x >= p.max_x || (ignore && !p.is_floor) {
            continue;
        }
        if (pos.y - p.top).abs() <= 0.8 {
            best = Some(best.map_or(p.top, |b| b.max(p.top)));
        }
    }
    best
}

/// [`standing_on_solid`] for those who never hold Down: the enemies and the dead.
pub fn standing_on_floor(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half_width: f32,
) -> bool {
    standing_on_solid(grid, pos, half_width)
        || standing_on_one_way_platform(platforms, pos, half_width, false).is_some()
}

/// [`move_and_collide`] for those who never hold Down: the enemies and the dead.
pub fn move_on_floors(
    grid: &TerrainGrid,
    platforms: &[OneWayPlatform],
    pos: Vec2,
    half: Vec2,
    delta: Vec2,
) -> (Vec2, bool, bool) {
    let (mut moved, hit_x, hit_y) = move_and_collide(grid, pos, half, delta);
    let floor = land_on_one_way_platforms(platforms, pos, moved, half.x, false);
    if let Some(top) = floor.filter(|_| delta.y < 0.0) {
        moved.y = top;
        return (moved, hit_x, true);
    }
    (moved, hit_x, hit_y)
}

/// Where the feet stay when the head meets a floor on the way up.
pub fn bump_into_floor(
    platforms: &[OneWayPlatform],
    prev_pos: Vec2,
    next_pos: Vec2,
    half: Vec2,
) -> Option<f32> {
    const DEPTH: f32 = 5.0;
    /// A cabin on its way down comes to meet the head.
    const SLACK: f32 = 4.0;
    if next_pos.y <= prev_pos.y {
        return None;
    }
    platforms
        .iter()
        .filter(|p| p.is_floor && next_pos.x + half.x > p.min_x && next_pos.x - half.x < p.max_x)
        .map(|p| p.top - DEPTH - half.y * 2.0)
        .filter(|&y| next_pos.y > y && prev_pos.y <= y + SLACK)
        .reduce(f32::min)
}

/// True if there is solid ground immediately under the feet at `pos`.
pub fn standing_on_solid(grid: &TerrainGrid, pos: Vec2, half_width: f32) -> bool {
    const SKIN: f32 = 0.05;
    let probe = pos - Vec2::new(0.0, 0.5);
    let ty = ((probe.y + TILE * 0.5) / TILE).floor() as i32;
    let tx0 = ((probe.x - half_width + SKIN + TILE * 0.5) / TILE).floor() as i32;
    let tx1 = ((probe.x + half_width - SKIN + TILE * 0.5) / TILE).floor() as i32;
    let reach = Vec2::new(half_width - SKIN, 0.0);
    (tx0..=tx1).any(|tx| {
        let part = grid.solid_part((tx, ty), probe - reach, probe + reach);
        part.is_some()
    })
}

/// True if any solid cell overlaps the centre-origin AABB `center ± half`
/// (used for bullets and small projectiles).
pub fn collides_solid_centered(grid: &TerrainGrid, center: Vec2, half: Vec2) -> bool {
    let min = center - half;
    let max = center + half;
    let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
    for ty in ty0..=ty1 {
        for tx in tx0..=tx1 {
            if grid.solid_part((tx, ty), min, max).is_some() {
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
                if grid.solid_part((tx, ty), p - half, p + half).is_some() {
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
pub struct Rng(u64, i64);

impl Rng {
    /// Per-cell deterministic PRNG so destroying one tile during
    /// `rebuild_terrain` never reshuffles textures of unrelated tiles.
    pub fn for_cell(x: usize, y: usize, layer: u64) -> Self {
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

    pub fn range(&mut self, len: usize) -> usize {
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

fn spawn_sprite(
    commands: &mut Commands,
    sprite: Sprite,
    pos: Vec2,
    z: f32,
    seq: &mut u32,
) -> Entity {
    let z = z + (*seq as f32) * Z_UNIQUE_STEP;
    *seq += 1;
    let place = Transform::from_translation(pos.extend(z));
    commands.spawn((sprite, place, TerrainPiece)).id()
}

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    pos: Vec2,
    z: f32,
    seq: &mut u32,
) -> Entity {
    let sprite = Sprite {
        image: piece.image.clone(),
        custom_size: Some(piece.size),
        ..default()
    };
    spawn_sprite(commands, sprite, pos + piece.center, z, seq)
}

/// One picture of a cell from a sheet of them.
fn cut(sheet: &Handle<Image>, column: usize, row: usize) -> Sprite {
    let corner = Vec2::new(column as f32, row as f32) * TILE;
    Sprite {
        image: sheet.clone(),
        rect: Some(Rect::from_corners(corner, corner + TILE)),
        custom_size: Some(Vec2::splat(TILE)),
        ..default()
    }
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
) -> Option<Entity> {
    let index = rng.range(list.len());
    let piece = list.get(index)?;
    let entity = spawn_piece(commands, piece, cell, z, seq);
    if let Some(blood) = blood.get(index) {
        commands.entity(entity).insert(Edge {
            cell: (cell / TILE).round().as_ivec2().into(),
            side,
            blood: blood.clone(),
        });
    }
    Some(entity)
}

/// The blocks as they stand, and as the level began.
struct Ground<'a> {
    grid: &'a TerrainGrid,
    start: &'a TerrainGrid,
}

#[allow(clippy::too_many_arguments)]
/// Exact `DirtBlock.ShowForeground(first, second, third)`. `third` is `arg3`:
/// false for earth/cave blocks, true for the brick/brick-big surface overlays.
/// Only edges appear later, where a neighbour is lost (`ShowTopEdge`).
fn dirt_show_foreground(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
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
    let local4 = !start.hides_edge(ix, iy + 1);
    let local5 = !start.hides_edge(ix, iy - 1);
    let local6 = !grid.hides_edge(ix - 1, iy);
    let local7 = !grid.hides_edge(ix + 1, iy);

    // Before the edges, or a new edge would change it.
    let centre = if third {
        None
    } else if local4 {
        rng.pick(&set.solid_shallows)
    } else if rng.pseudo(x, y, 92) > 0.93 {
        rng.pick(&set.solid_deep_decorations)
            .or_else(|| rng.pick(&set.solid_deeps))
    } else {
        rng.pick(&set.solid_deeps)
    };

    let mut effective_gt = gt_self;
    let (blood, z) = (
        &set.blood,
        if third { Z_BRICK_EDGE } else { Z_TILE_OVERLAY },
    );

    if third {
        if !grid.hides_edge(ix, iy + 1) {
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
        if !grid.hides_edge(ix, iy - 1) {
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
            if grid.is_city { Z_CURB } else { Z_GRASS },
            rng,
            seq,
        );
        if add_decorations {
            if local7 && !set.right_edges_open.is_empty() {
                spawn_random(commands, &set.right_edges_open, cell, Z_GRASS, rng, seq);
            }
            if local6 && !set.left_edges_open.is_empty() {
                spawn_random(commands, &set.left_edges_open, cell, Z_GRASS, rng, seq);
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
                spawn_random(commands, list, cell, Z_GRASS, rng, seq);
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

    if let Some(piece) = centre {
        spawn_piece(commands, piece, cell, Z_TERRAIN, seq);
    }
}

/// Some specialized junction/single-corner arrays are empty in some sets, so
/// fall back to the cardinal-only mask (`mask | 0xf0`) and then solid pieces so
/// carved walls never leave blank holes.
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

/// The mask of [`background_piece`]: which of the 8 cells around are of the kind.
fn surrounds(x: usize, y: usize, is_of_kind: impl Fn(i32, i32) -> bool) -> u8 {
    const AROUND: [(i32, i32); 8] = [
        (0, 1),
        (0, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (-1, -1),
        (1, 1),
        (1, -1),
    ];
    let bits = AROUND.iter().enumerate();
    bits.filter(|(_, (dx, dy))| is_of_kind(x as i32 + dx, y as i32 + dy))
        .fold(0, |mask, (bit, _)| mask | 1 << bit)
}

/// The edges on the sides that are not in the `mask`.
fn spawn_edges(
    commands: &mut Commands,
    set: &ForegroundSet,
    (cell, mask): (Vec2, u8),
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let sides = [
        &set.top_edges,
        &set.bottom_edges,
        &set.left_edges,
        &set.right_edges,
    ];
    for (bit, edges) in sides.into_iter().enumerate() {
        if mask & 1 << bit == 0 {
            spawn_random(commands, edges, cell, z, rng, seq);
        }
    }
}

/// `DirtBlock.ShowBrokenBackground`.
fn spawn_masked(
    commands: &mut Commands,
    set: &BackgroundSet,
    (x, y, mask): (usize, usize, u8),
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    if let Some(piece) = pick_background_mask(set, mask, x, y, rng) {
        spawn_piece(commands, piece, cell, z, seq);
    }
}

/// `BrickBlock.ShowForeground`: the body stays as it was at the start.
fn spawn_brick(
    commands: &mut Commands,
    ground: &Ground,
    (body, edges): (&BackgroundSet, &ForegroundSet),
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let mask = surrounds(x, y, |x, y| ground.start.is_block_solid_terrain(x, y));
    spawn_masked(commands, body, (x, y, mask), Z_TERRAIN, rng, seq);
    let gt = ground.grid.block_ground_type(x as i32, y as i32);
    dirt_show_foreground(commands, ground, edges, x, y, gt, true, true, rng, seq);
}

/// The pictures of a machine on a pipe, 30 a second.
#[derive(Component)]
pub struct Machine;

pub fn turn_machines(
    time: Res<Time>,
    images: Res<Assets<Image>>,
    mut machines: Query<&mut Sprite, With<Machine>>,
) {
    for mut sprite in &mut machines {
        let Some(strip) = images.get(&sprite.image) else {
            continue;
        };
        let pictures = strip.width() as f32 / TILE;
        let left = (time.elapsed_secs() * 30.0).floor() % pictures * TILE;
        sprite.rect = Some(Rect::new(left, 0.0, left + TILE, TILE));
    }
}

/// `PipeBlock.ShowForeground`.
fn spawn_pipe(
    commands: &mut Commands,
    start: &TerrainGrid,
    set: &PipeSet,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    /// The bits of [`surrounds`]: two sides and the cell between them.
    const CORNERS: [(u8, u8); 4] = [
        (0b1001, 0x40),
        (0b0101, 0x10),
        (0b0110, 0x20),
        (0b1010, 0x80),
    ];
    let mask = surrounds(x, y, |x, y| start.raw(x, y) == PIPE);
    spawn_masked(commands, &set.body, (x, y, mask), Z_PIPE, rng, seq);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    if !start.is_solid(x as i32, y as i32 + 1) && rng.pseudo(x, y, 89) > 0.85 {
        spawn_random(commands, &set.tops, cell, Z_ON_PIPE, rng, seq);
    }
    let is_corner = CORNERS
        .iter()
        .any(|&(sides, between)| mask & 0b1111 == sides && mask & between != 0);
    if is_corner
        && rng.pseudo(x, y, 83) > 0.25
        && let Some(machine) = rng.pick(&set.machines)
    {
        let machine = spawn_piece(commands, machine, cell, Z_MACHINE, seq);
        commands.entity(machine).insert(Machine);
    }
}

/// `BridgeWithGirders.FirstFrame`, `OffsetSprite` and `BridgeUnderPiece`.
fn spawn_bridge(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    bridge: &BridgeSprites,
    tint: Color,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let has_left = start.raw(ix - 1, iy) != 0;
    let has_right = start.raw(ix + 1, iy) != 0;
    if grid.is_support(ix, iy) {
        let (row, column) = match (has_left, has_right) {
            (false, _) => (3, 0),
            (_, false) => (4, 0),
            _ if grid.raw(ix - 1, iy) == 0 => (1, 1),
            _ if grid.raw(ix + 1, iy) == 0 => (2, 1),
            _ => (0, 1),
        };
        let column = column * (1 + x % 2 + 2 * rng.range(3) + y % 2) % 6;
        if let Some(support) = bridge.support.get(row * 6 + column) {
            spawn_piece(commands, support, cell, Z_TERRAIN + 4.8, seq);
        }
        return;
    }
    let row = match (has_left, has_right) {
        (false, _) => 1,
        (_, false) => 2,
        _ => 0,
    };
    if let Some(deck) = bridge.deck.get(row * 2 + (x + 1) % 2) {
        let sprite = Sprite {
            image: deck.image.clone(),
            color: tint,
            custom_size: Some(deck.size),
            ..default()
        };
        spawn_sprite(commands, sprite, cell + deck.center, Z_TERRAIN + 5.0, seq);
    }
    for hanging in &bridge.hanging {
        spawn_piece(commands, hanging, cell, Z_TERRAIN + 4.9, seq);
    }
    // `OffsetSprite.modulateColumns` of those with a left end.
    let railing = if bridge.left_end.is_empty() {
        rng.range(bridge.railing.len())
    } else {
        x % 6
    };
    if let Some(railing) = bridge.railing.get(railing) {
        spawn_piece(commands, railing, cell, Z_RAILING, seq);
    }
    if matches!(start.raw(ix, iy + 1), 0 | 6 | 16 | 18 | 39 | 53 | 63..=65) {
        let is_end = |side| start.raw(side, iy) == 0 || start.block_ground_type(side, iy) != 12;
        for (side, end) in [(ix + 1, &bridge.right_end), (ix - 1, &bridge.left_end)] {
            for end in end.iter().filter(|_| is_end(side)) {
                spawn_piece(commands, end, cell, Z_RAILING, seq);
            }
        }
    }
}

fn rungs(pieces: &[L1Piece], place: usize) -> Option<&L1Piece> {
    pieces.get(place.checked_rem(pieces.len())?)
}

/// The piece of a wide window that belongs to a cell of [`WINDOWS`], among solid
/// walls (`Map.FindLargeBlockDimensions` and `useLargeWindowPieces`).
fn window_pieces<'a>(
    start: &TerrainGrid,
    set: &'a BackgroundSet,
    (x, y): (i32, i32),
) -> &'a [L1Piece] {
    let is_window = |x, y| start.back_raw(x, y) == WINDOWS;
    let reach = |dx, dy| {
        let along = (1..).take_while(|step| is_window(x + dx * step, y + dy * step));
        along.count() as i32
    };
    let (left, down) = (reach(-1, 0), reach(0, -1));
    let (right, up) = (reach(1, 0), reach(0, 1));
    if left + right == 0 || down + up == 0 || !is_window(x + right, y + up) {
        &set.error_pieces
    } else if left % 2 == 0 && down % 2 == 0 {
        &set.solid_two_by_twos
    } else {
        &[]
    }
}

/// `BrickBlockBig.ShowForeground` and `StatueBlock.ShowForeground`: a part of the whole
/// picture with the edges of bricks.
fn spawn_big_block(
    commands: &mut Commands,
    ground: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    is_hell: bool,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let Some(big_blocks::Part { picture, .. }) = big_blocks::part(ground.start, ix, iy) else {
        return;
    };
    let raw = ground.grid.raw(ix, iy);
    if raw == STATUE {
        let sheet = if is_hell {
            &art.statue_hell
        } else {
            &art.statue
        };
        spawn_sprite(
            commands,
            cut(sheet, picture.0, picture.1),
            cell,
            Z_TERRAIN,
            seq,
        );
    } else {
        let set = &art.sets.big_body;
        let list = match picture {
            (0, 0) => &set.top_left_corner,
            (0, _) => &set.bottom_left_corner,
            (_, 0) => &set.top_right_corner,
            _ => &set.bottom_right_corner,
        };
        spawn_random(commands, list, cell, Z_TERRAIN, rng, seq);
    }
    let gt = ground.grid.block_ground_type(ix, iy);
    let edges = &art.sets.brick_surf;
    dirt_show_foreground(commands, ground, edges, x, y, gt, true, true, rng, seq);
}

/// `BrickBlock.ShowForeground` and `AlienEarthBlock.ShowForeground`. The edges appear
/// only where a neighbour is lost (`AlienEarthBlock.ShowTopEdge`).
fn spawn_alien_earth(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    bones: &[alien_earth::Bone],
    rng: &mut Rng,
    seq: &mut u32,
) {
    /// The neighbour, and the edge on its side in `alien_broken`.
    const EDGES: [((i32, i32), [f32; 4]); 4] = [
        ((0, 1), [7.0, 0.0, 23.0, 7.0]),
        ((0, -1), [7.0, 23.0, 23.0, 30.0]),
        ((-1, 0), [0.0, 7.0, 7.0, 23.0]),
        ((1, 0), [23.0, 7.0, 30.0, 23.0]),
    ];
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let set = &art.sets.alien_earth;
    let mask = surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
    match pick_background_mask(set, mask, x, y, rng) {
        Some(edge) if !set.is_inside(edge) => {
            spawn_piece(commands, edge, cell, Z_TERRAIN, seq);
        }
        _ => {
            let centre = cut(&art.alien_centre, x % 10, y % 6);
            spawn_sprite(commands, centre, cell, Z_TERRAIN, seq);
        }
    }
    for ((dx, dy), [left, top, right, bottom]) in EDGES {
        let beside = (x as i32 + dx, y as i32 + dy);
        if start.raw(beside.0, beside.1) != 0 && grid.raw(beside.0, beside.1) == 0 {
            let edge = Sprite {
                image: art.alien_broken.clone(),
                rect: Some(Rect::new(left, top, right, bottom)),
                ..default()
            };
            let at = cell + Vec2::new(dx as f32, dy as f32) * 6.5;
            spawn_sprite(commands, edge, at, Z_ON_ALIEN_EARTH, seq);
        }
    }
    for bone in bones {
        let sprite = Sprite {
            image: art.alien_bones.clone(),
            rect: Some(bone.picture),
            ..default()
        };
        let turn = quarter_turns(bone.turns);
        let drawn = spawn_sprite(commands, sprite, cell + bone.at, Z_ON_ALIEN_EARTH, seq);
        let mut drawn = commands.entity(drawn);
        let mut place = drawn.entry::<Transform>();
        place.and_modify(move |mut place| place.rotation = turn);
    }
}

/// `DirtBlock.ShowForeground` of an `AlienFleshBlock`, whose edges come and go frame by
/// frame.
fn spawn_alien_flesh(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let set = &art.sets.alien_flesh;
    let cell = (x as i32, y as i32);
    let at = Vec2::new(x as f32, y as f32) * TILE;
    let is_deep = start.hides_edge(cell.0, cell.1 + 1);
    let gt = grid.block_ground_type(cell.0, cell.1);
    let centre = if !is_deep {
        rng.pick(&set.solid_shallows)
    } else if rng.pseudo(x, y, 92) > 0.93 {
        rng.pick(&set.solid_deep_decorations)
    } else {
        rng.pick(&set.solid_deeps)
    };
    let mut pieces: Vec<_> = centre
        .map(|piece| spawn_piece(commands, piece, at, Z_TERRAIN, seq))
        .into_iter()
        .collect();
    for side in Side::ALL {
        let beside = side.beside(cell);
        let is_rim = side == Side::Top && !is_deep;
        if !is_rim && grid.is_block_compatible(gt, beside.0, beside.1)
            || grid.flesh.is_fading_in(cell, side)
        {
            continue;
        }
        let blood = &set.blood;
        let (edges, strips, z) = match side {
            Side::Top if is_rim => (&set.top_edges_open, &blood.top_open, Z_GRASS),
            Side::Top => (&set.top_edges, &blood.top, Z_TILE_OVERLAY),
            Side::Bottom => (&set.bottom_edges, &blood.bottom, Z_TILE_OVERLAY),
            Side::Left => (&set.left_edges, &blood.left, Z_TILE_OVERLAY),
            Side::Right => (&set.right_edges, &blood.right, Z_TILE_OVERLAY),
        };
        pieces.extend(show_edge(commands, (edges, strips), side, at, z, rng, seq));
    }
    for piece in pieces {
        commands.entity(piece).insert(Skin(cell));
    }
}

/// The kind of a barrel, or whether a crate holds ammo.
pub fn barrel_variant_at(grid: &TerrainGrid, x: usize, y: usize) -> usize {
    grid.rolled.get(&(x, y)).map_or(0, |rolled| rolled.variant)
}

/// `MapController.DamageGround`: hits every block that the circle of half the
/// `range` touches, once. Returns the destroyed ones.
pub fn blast_ground(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    center: Vec2,
    range: f32,
    damage: i32,
) -> Vec<((usize, usize), u8)> {
    wear_ground(center, range, grid, |grid, cell| {
        crush_terrain_cell(grid, health, cell.0, cell.1, damage)
    })
}

/// The same by `DamageType.Fire`.
pub fn scorch_ground(
    grid: &mut TerrainGrid,
    health: &mut TerrainHealth,
    center: Vec2,
    range: f32,
    damage: i32,
) -> Vec<((usize, usize), u8)> {
    wear_ground(center, range, grid, |grid, cell| {
        match kindle(grid, health, cell, damage) {
            0 => CellDamageResult::None,
            left => crush_terrain_cell(grid, health, cell.0, cell.1, left),
        }
    })
}

fn wear_ground(
    center: Vec2,
    range: f32,
    grid: &mut TerrainGrid,
    mut wear: impl FnMut(&mut TerrainGrid, (usize, usize)) -> CellDamageResult,
) -> Vec<((usize, usize), u8)> {
    let mut struck: HashSet<(usize, usize)> = HashSet::new();
    let mut destroyed = Vec::new();
    for cell in cells_in_circle(grid, center, range * 0.5) {
        let whole = grid.whole_block(cell);
        if struck.insert(whole) {
            if let CellDamageResult::Destroyed(raw) = wear(grid, cell) {
                destroyed.push((whole, raw));
            }
            grid.shove(whole, center.x);
        }
    }
    destroyed
}

/// The solid cells that a circle touches.
pub fn cells_in_circle(grid: &TerrainGrid, center: Vec2, radius: f32) -> Vec<(usize, usize)> {
    let reach = Vec2::splat(radius.max(0.0));
    let (x0, x1, y0, y1) = overlapping_cells(center - reach, center + reach);
    let touches = |&(x, y): &(i32, i32)| {
        let part = grid.solid_part((x, y), center - reach, center + reach);
        part.is_some_and(|(min, max)| center.clamp(min, max).distance(center) <= radius)
    };
    (y0.max(0)..=y1)
        .flat_map(|y| (x0.max(0)..=x1).map(move |x| (x, y)))
        .filter(touches)
        .map(|(x, y)| (x as usize, y as usize))
        .collect()
}

/// `FallingBlock.StepOn`: a slab begins to shake when somebody lands on it, when
/// the hero holds on to it or jumps against it, and when a grenade touches it. A
/// grenade does nothing to skulls (`SandBlock.StepOn`).
pub fn update_falling_slabs(
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    input: Option<Res<crate::input::PlayerInput>>,
    heroes: Query<(Entity, &crate::player::Player, &Transform)>,
    mooks: Query<(
        Entity,
        &crate::doodads::Mook,
        &crate::doodads::MookExtra,
        &Transform,
    )>,
    grenades: Query<(&Grenade, &Transform)>,
    mut falling: Local<EntityHashSet>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut touched = Vec::new();
    let feet_of = |tf: &Transform, offset| tf.translation.truncate() - Vec2::new(0.0, offset);
    let holds_up = input.is_some_and(|input| input.jump_held || input.move_y > 0.0);
    for (_, hero, tf) in &heroes {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        // `ConstrainToWalls`.
        if hero.wall_dir != 0 {
            let side = hero.wall_dir as f32 * (TERRAIN_HALF.x + 2.0);
            for height in GRIPS {
                touched.push(feet + Vec2::new(side, height));
            }
        }
        // `HitCeiling`.
        if hero.vel.y > 0.0 && holds_up {
            touched.push(feet + Vec2::new(0.0, TERRAIN_HALF.y * 2.0 + hero.vel.y * dt + 1.0));
        }
    }
    let heroes = heroes
        .iter()
        .map(|(who, hero, tf)| (who, hero.vel, feet_of(tf, SPRITE_OFFSET_Y)));
    let mooks = mooks
        .iter()
        .map(|(who, mook, ex, tf)| (who, mook.vel, feet_of(tf, ex.kind.frame_dims().2)));
    // `TestVanDammeAnim.Land`: only a fall counts.
    let fell = std::mem::take(&mut *falling);
    for (who, vel, feet) in heroes.chain(mooks) {
        if vel.y < -50.0 {
            falling.insert(who);
        } else if vel.y >= 0.0
            && fell.contains(&who)
            && standing_on_solid(&grid, feet, TERRAIN_HALF.x)
        {
            touched.extend([0.0, 6.0, -6.0].map(|side| feet + Vec2::new(side, -1.0)));
        }
    }
    for at in &touched {
        let (col, row) = (cell_at(at.x), cell_at(at.y));
        if grid.raw(col, row) == SKULLS {
            grid.skulls.step_on((col as usize, row as usize));
        }
    }
    // `Map.ConstrainToBlocks`.
    for (grenade, tf) in &grenades {
        let at = tf.translation.truncate();
        for way in [Vec2::X, Vec2::Y] {
            let speed = grenade.vel.dot(way);
            if speed != 0.0 {
                touched.push(at + way * (speed * dt + speed.signum() * (GRENADE_HALF.x + 1.0)));
            }
        }
    }
    for at in touched {
        let (col, row) = (cell_at(at.x), cell_at(at.y));
        if matches!(grid.raw(col, row), 12 | SANDBAG) {
            grid.shake(col, row, STEP_SHAKE_TIME);
        }
    }
}

/// Column or row of a coordinate.
fn cell_at(at: f32) -> i32 {
    ((at + TILE * 0.5) / TILE).floor() as i32
}

/// Re-renders all terrain after blocks came or went.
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
    for (pos, look) in grid.crate_debris.drain(..) {
        let (sound, bits) = match look {
            ..CONTAINERS => {
                crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::TileBreakWood);
                crate::vfx::emit_vfx(&mut vfx, crate::vfx::VfxEvent::WoodDebris { pos });
                continue;
            }
            CONTAINERS..BOULDERS => {
                let is_blue = look == CONTAINERS;
                let bits = if is_blue {
                    Bits::BlueMetal
                } else {
                    Bits::RedMetal
                };
                (crate::audio::Sfx::TurretBreak, bits)
            }
            BOULDERS..HELL_BOULDERS => (crate::audio::Sfx::TileBreakStone, Bits::Rubble),
            _ => (crate::audio::Sfx::TileBreakStone, Bits::HellRubble),
        };
        crate::audio::emit_sfx(&mut sfx, sound);
        // `DoodadCrate.EffectsDestroyed`, and the force of `Block.EffectsDestroyed`.
        let (spread, force, up) = if look < BOULDERS {
            (12.0, 150.0, 120.0)
        } else {
            (8.0, 100.0, 40.0)
        };
        let debris = crate::vfx::VfxEvent::Bits {
            bits,
            pos,
            spread,
            force,
            vel: Vec2::new(0.0, up),
        };
        crate::vfx::emit_vfx(&mut vfx, debris);
    }
    for e in &pieces {
        commands.entity(e).try_despawn();
    }
    spawn_terrain(&mut commands, &art, &grid, &level);
}

/// Draws a part of a roof or a hut in its cell. Returns the lift of the next one.
fn stand_loose(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    is_city: bool,
    look: (u8, usize),
    cell: (usize, usize),
    is_behind: bool,
    lift: f32,
) -> f32 {
    let at = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
    let block = stand(commands, Some(art), is_city, look, at, lift);
    let loose = Loose {
        cell,
        home: at.x,
        is_behind,
    };
    commands.entity(block).insert((TerrainPiece, loose));
    lift + Z_UNIQUE_STEP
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
    let is_city = theme == BiomeTheme::City;
    let is_hell = theme == BiomeTheme::Hell;
    let start = TerrainGrid {
        width: level.width,
        height: level.height,
        cells: level.raw_terrain.clone(),
        back: level.raw_back.clone(),
        is_city,
        is_hell,
        ..default()
    };
    let ground = Ground {
        grid,
        start: &start,
    };

    let spawn_tile_img = |commands: &mut Commands,
                          image: &Handle<Image>,
                          cell: Vec2,
                          z: f32,
                          color: Color,
                          size: Vec2,
                          seq: &mut u32| {
        let sprite = Sprite {
            image: image.clone(),
            color,
            custom_size: Some(size),
            ..default()
        };
        spawn_sprite(commands, sprite, cell, z, seq);
    };

    let windows = crate::decor::windows(grid, &level.doodads);
    // Background walls first (behind every foreground tile).
    for y in 0..grid.height {
        for x in 0..grid.width {
            let back = grid.back_raw(x as i32, y as i32);
            if back == 0 || windows.contains(&(x as i32, y as i32)) {
                continue;
            }
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            let mut rng = Rng::for_cell(x, y, 0);
            // `RandomLowerLeftPixel`: one of 8 pictures in a row.
            let strip = match back {
                11 if is_city => Some(&art.city_vent),
                25 => Some(&art.shaft),
                49 => Some(&art.city_vent),
                _ => None,
            };
            if let Some(strip) = strip {
                let picture = cut(strip, rng.range(8), 0);
                spawn_sprite(commands, picture, cell, Z_BACKWALL, &mut seq);
                continue;
            }
            let earth = surrounds(x, y, |x, y| grid.was_block_earth(x, y));
            let solid = || surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
            const BROKEN_SEWER: u8 = BROKEN | 3;
            const BROKEN_PIPE: u8 = BROKEN | PIPE;
            const BROKEN_MOUTH_PIPE: u8 = BROKEN | MOUTH_PIPE;
            const BROKEN_VAULT: u8 = BROKEN | VAULT;
            const BROKEN_CITY_BRICK: u8 = BROKEN | CITY_BRICK;
            let (set, mask) = match back {
                7 if is_city => (&sets.city_earth_back, earth),
                7 if is_hell => (&sets.hell_earth_back, earth),
                7 | BROKEN_EARTH => (&sets.earth_back, earth),
                9 | WINDOWS if is_city => (&sets.sewer_back, earth),
                9 | WINDOWS if is_hell => (&sets.hell_brick_back, earth),
                9 | WINDOWS => (&sets.brick_back, earth),
                10 => (&sets.factory_back, earth),
                11 | 69 => (&sets.sewer_back, earth),
                41 => (&sets.alien_earth_back, earth),
                51 => (&sets.vault_back, earth),
                BROKEN_SEWER => (&sets.sewer.broken, earth),
                BROKEN_CITY_BRICK => (&sets.city_brick.broken, earth),
                // `rememberOriginalSurrounds`.
                BROKEN_VAULT => (&sets.vault.broken, solid()),
                BROKEN_MOUTH_PIPE => (&sets.mouth_pipe.broken, solid()),
                BROKEN_HELL_BRICK => (&sets.hell_brick.broken, solid()),
                BROKEN_PIPE => {
                    let pipes = surrounds(x, y, |x, y| start.raw(x, y) == PIPE);
                    (&sets.pipe.broken, pipes)
                }
                _ => continue,
            };
            if back == BROKEN_HELL_BRICK {
                let dark = &sets.hell_brick_dark;
                let sides = (cell, mask);
                spawn_edges(commands, dark, sides, Z_BROKEN_EDGE, &mut rng, &mut seq);
            }
            if back == WINDOWS && mask == 0xff {
                let pieces = window_pieces(&start, set, (x as i32, y as i32));
                spawn_random(commands, pieces, cell, Z_BACKWALL, &mut rng, &mut seq);
            } else {
                let z = if back == BROKEN_MOUTH_PIPE {
                    Z_BROKEN_MOUTH_PIPE
                } else {
                    Z_BACKWALL
                };
                spawn_masked(commands, set, (x, y, mask), z, &mut rng, &mut seq);
            }
        }
    }

    // The boards and the posts of the huts.
    let mut lift = 0.0;
    for (&(x, y), piece) in &grid.roofs.behind {
        let look = (grid.back[y][x], piece.look);
        lift = stand_loose(commands, art, is_city, look, (x, y), true, lift);
    }
    stand_girders(commands, art, grid);

    let bones = alien_earth::bones(&start);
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
            if is_roof(raw) {
                let look = (raw, grid.rolled.get(&(x, y)).map_or(0, |r| r.variant));
                lift = stand_loose(commands, art, is_city, look, (x, y), false, lift);
                continue;
            }
            if is_loose(raw) {
                // A wide crate has a picture of its own.
                if grid.crate_at(x, y).is_none() {
                    let rolled = grid.rolled.get(&(x, y)).copied().unwrap_or_default();
                    let is_low = matches!(raw, 12 | SANDBAG);
                    let z = if is_low { Z_TERRAIN } else { Z_LOOSE };
                    let z = z + seq as f32 * Z_UNIQUE_STEP;
                    seq += 1;
                    commands.spawn((
                        loose_sprite(art, is_hell, raw, rolled.variant),
                        Transform::from_xyz(cell.x, cell.y, z)
                            .with_rotation(quarter_turns(rolled.turns)),
                        TerrainPiece,
                        Loose {
                            cell: (x, y),
                            home: cell.x,
                            is_behind: false,
                        },
                    ));
                }
                continue;
            }
            // Earth and rock with borders, and whether they have decorations.
            let earth = match raw {
                1 if !is_city => Some((&sets.earth_fg, true)),
                1 | 57 => Some((&sets.city_earth, true)),
                21 if !is_city => Some((&sets.cave_rock_fg, false)),
                21 | 78 => Some((&sets.city_road, true)),
                43 if !is_hell => Some((&sets.cave_earth_fg, false)),
                43 | 45..=47 => Some((&sets.hell_earth, true)),
                SKULLS => Some((&sets.skulls, true)),
                48 => Some((&sets.hell_rock, false)),
                _ => None,
            };
            if let Some((set, is_decorated)) = earth {
                dirt_show_foreground(
                    commands,
                    &ground,
                    set,
                    x,
                    y,
                    gt,
                    false,
                    is_decorated,
                    &mut rng,
                    &mut seq,
                );
                continue;
            }
            let brick = match raw {
                2 if is_city => Some(&sets.city_brick),
                2 if is_hell => Some(&sets.hell_brick),
                3 => Some(&sets.sewer),
                VAULT => Some(&sets.vault),
                CITY_BRICK => Some(&sets.city_brick),
                _ => None,
            };
            if let Some(BrickSet { body, edges, .. }) = brick {
                let look = (body, edges);
                spawn_brick(commands, &ground, look, (x, y), &mut rng, &mut seq);
                continue;
            }
            match raw {
                2 => {
                    let look = (&sets.brick_body, &sets.brick_surf);
                    spawn_brick(commands, &ground, look, (x, y), &mut rng, &mut seq);
                }
                4 | 5 | 40 | 61 => {
                    let bridge = match (raw, theme) {
                        (61, _) | (4, BiomeTheme::City) => &art.metal_bridge,
                        (5, BiomeTheme::Forest) => &art.forest_bridge,
                        (5, BiomeTheme::Hell) => &art.stone_bridge,
                        (5, _) | (4, BiomeTheme::Forest | BiomeTheme::Hell) => &art.plank_bridge,
                        _ => &art.rope_bridge,
                    };
                    let tint = match raw {
                        40 => Color::srgb(0.58, 0.85, 0.52), // AlienBridge
                        _ => Color::WHITE,
                    };
                    let cell = (x, y);
                    spawn_bridge(commands, &ground, bridge, tint, cell, &mut rng, &mut seq);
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
                    let piece = match grid.ladder_look(x as i32, y as i32) {
                        _ if is_city && raw == 6 => sets.city_ladder.first(),
                        LadderLook::Rungs if is_hell => rungs(&sets.hell_ladder, x * y),
                        _ if is_hell => sets.hell_ladder_top.first(),
                        LadderLook::Rungs => rungs(&art.ladders, x * y),
                        LadderLook::Ledge => sets.ladder_top_middle.first(),
                        LadderLook::End => sets.ladder_top_alone.first(),
                    };
                    if let Some(piece) = piece {
                        spawn_piece(commands, piece, cell, Z_TERRAIN, &mut seq);
                    }
                }
                BIG_BRICK | STATUE => {
                    spawn_big_block(commands, &ground, art, (x, y), is_hell, &mut rng, &mut seq);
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
                ALIEN_EARTH => {
                    let bones = bones.get(&(x as i32, y as i32));
                    let bones = bones.map_or(&[][..], Vec::as_slice);
                    spawn_alien_earth(commands, &ground, art, (x, y), bones, &mut rng, &mut seq);
                }
                // [`eggs::spawn_eggs`].
                26 | 42 => {}
                PIPE => spawn_pipe(commands, &start, &sets.pipe, (x, y), &mut rng, &mut seq),
                MOUTH_PIPE => {
                    let solid = surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
                    let set = &sets.mouth_pipe;
                    let body = (x, y, solid);
                    spawn_masked(commands, &set.body, body, Z_MOUTH_PIPE, &mut rng, &mut seq);
                    let hidden = surrounds(x, y, |x, y| grid.hides_edge(x, y));
                    let sides = (cell, hidden);
                    let z = Z_MOUTH_PIPE_EDGE;
                    spawn_edges(commands, &set.edges, sides, z, &mut rng, &mut seq);
                }
                ALIEN_FLESH => {
                    spawn_alien_flesh(commands, &ground, art, (x, y), &mut rng, &mut seq);
                }
                37 => spawn_tile_img(
                    commands,
                    &bt.alien_flesh,
                    cell,
                    Z_TERRAIN,
                    Color::srgb(0.65, 1.0, 0.50),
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
        let at = Vec2::new(wide.col as f32, wide.row as f32) * TILE;
        let z = Z_WIDE_CRATE + seq as f32 * Z_UNIQUE_STEP;
        seq += 1;
        let flashing = grid.is_explosive_crate_flashing(wide.doodad);
        commands.spawn((
            wide.sprite_for(Some(art), flashing),
            Transform::from_translation(at.extend(z)).with_rotation(quarter_turns(wide.turns)),
            TerrainPiece,
            Loose {
                cell: (wide.col, wide.row),
                home: at.x,
                is_behind: false,
            },
        ));
    }

    // The trees placed by Map.PlaceDoodad.
    // Thousands of steps would bring them before the back wall.
    let mut seq = 0;
    for d in level.doodads.iter().filter(|d| d.dtype == 14) {
        if biome_trees.is_empty() {
            break;
        }
        let z = layer(TREE_DEPTH);
        let piece = &biome_trees[d.variant_index(biome_trees.len())];
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        let ent = spawn_piece(commands, piece, pos, z, &mut seq);
        let sprite_pos = Vec2::new(pos.x + piece.center.x, pos.y + piece.center.y);
        let final_z = z + ((seq - 1) as f32) * Z_UNIQUE_STEP;
        commands.entity(ent).insert(crate::vfx::SwayingFoliage::new(
            sprite_pos,
            Vec2::new(pos.x, pos.y - TILE * 0.5),
            final_z,
        ));
        commands.entity(ent).insert(Looks::of(piece));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::terrain_sets::TerrainSets;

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

    fn campaign_level(name: &str) -> TerrainGrid {
        let path = crate::assets::local_assets_dir().join(format!("levels/{name}.full"));
        let text = std::fs::read_to_string(path).unwrap();
        TerrainGrid::from_level(&crate::level::parse_level(&text).unwrap())
    }

    /// The ledges and the ends of the ladders in the running original.
    #[test]
    fn ladders_end_as_in_the_original() {
        let ends = |name: &str, look: LadderLook| {
            let grid = campaign_level(name);
            let mut cells = Vec::new();
            for y in 0..grid.height as i32 {
                for x in 0..grid.width as i32 {
                    let is_ladder = matches!(grid.raw(x, y), 6 | 63..=65);
                    if is_ladder && grid.ladder_look(x, y) == look {
                        cells.push((x, y));
                    }
                }
            }
            cells
        };
        assert_eq!(
            ends("level1a", LadderLook::Ledge),
            [(53, 17), (46, 20), (57, 20), (24, 21), (46, 23), (60, 26)]
        );
        assert_eq!(ends("level1a", LadderLook::End), []);
        assert_eq!(
            ends("level1", LadderLook::Ledge),
            [(59, 33), (73, 33), (69, 36), (75, 39)]
        );
        assert_eq!(ends("level1", LadderLook::End), [(54, 26), (56, 30)]);
        assert_eq!(ends("level2b", LadderLook::End), [(64, 8), (56, 21)]);
        assert_eq!(ends("level2", LadderLook::End), [(14, 40)]);
        assert_eq!(ends("level3b", LadderLook::End), [(194, 13), (48, 22)]);
        // A tyre stands beside it.
        assert!(!ends("level_goliath", LadderLook::Ledge).contains(&(61, 36)));
    }

    /// `TerrainHelperRotateLeft` and `…Right` turn the block of their cell.
    #[test]
    fn a_rotator_turns_the_block_of_its_cell() {
        let grid = campaign_level("level3b");
        assert_eq!(grid.rolled[&(81, 29)].turns, 1);
        assert_eq!(grid.tank_under(80, 29), Some((81, 29)));
        assert_eq!(grid.rolled[&(101, 25)].turns, -1);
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
        let stored = [
            (3, 7),
            (VAULT, 7),
            (CITY_BRICK, 7),
            (21, 42),
            (78, 42),
            (57, 0),
            (83, 12),
            (TYRE, 12),
            (MOUTH_PIPE, 56),
        ];
        for (raw, gt) in stored {
            grid.cells[0][0] = raw;
            assert_eq!(grid.block_ground_type(0, 0), gt, "block {raw}");
        }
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
        let mut hp = TerrainHealth::from_grid(&grid);
        assert!(!blast_ground(&mut grid, &mut hp, center, 24.0, 10).is_empty());
        assert_eq!(grid.cells[5][4], 0, "dirt within radius destroyed");
        assert_eq!(grid.cells[5][6], 6, "ladder untouched");
        assert_eq!(grid.cells[6][5], 16, "the barrel burns first");
        assert!(grid.lit_barrels.contains_key(&(5, 6)));
        assert_eq!(grid.cells[5][5], 0, "bridge is destructible");
        assert_eq!(grid.cells[3][3], 1, "far dirt untouched");
    }

    #[test]
    fn background_mask_table_covers_known_patterns() {
        // All 256 masks map to sensible fields in the generated table.
        let bg = crate::assets::terrain_sets::BackgroundSet::default();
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
    /// The pictures of a level: their places, depths, and files.
    struct Drawing {
        art: L1TerrainSprites,
        pieces: Vec<(Vec3, Handle<Image>)>,
        sprites: Vec<(Vec3, Sprite)>,
        images: Assets<Image>,
    }

    impl Drawing {
        fn of(grid: &TerrainGrid, level: &LevelData) -> Self {
            let mut images = Assets::<Image>::default();
            let art = L1TerrainSprites::load(&crate::assets::local_assets_dir(), &mut images);
            let mut world = World::new();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            spawn_terrain(&mut Commands::new(&mut queue, &world), &art, grid, level);
            queue.apply(&mut world);
            let mut pieces = world.query_filtered::<(&Sprite, &Transform), With<TerrainPiece>>();
            let sprites: Vec<_> = pieces
                .iter(&world)
                .map(|(sprite, tf)| (tf.translation, sprite.clone()))
                .collect();
            let pieces = sprites.iter().map(|(at, s)| (*at, s.image.clone()));
            Self {
                art,
                pieces: pieces.collect(),
                sprites,
                images,
            }
        }

        /// The part of a sheet that a sprite shows is not empty.
        fn is_seen(&self, sprite: &Sprite) -> bool {
            let image = self.images.get(&sprite.image).unwrap();
            let whole = Rect::from_corners(Vec2::ZERO, image.size_f32());
            let URect { min, max } = sprite.rect.unwrap_or(whole).as_urect();
            let alpha = |x, y| image.pixel_bytes(uvec3(x, y, 0)).unwrap()[3];
            (min.y..max.y).any(|y| (min.x..max.x).any(|x| alpha(x, y) > 0))
        }

        /// What is drawn in a cell from a depth up to the next layer.
        fn at(&self, (x, y): (usize, usize), depth: f32) -> Vec<&Handle<Image>> {
            let cell = Vec2::new(x as f32, y as f32) * TILE;
            let is_here = |at: &Vec3| {
                (at.truncate() - cell).abs().max_element() < TILE * 0.5
                    && (depth..depth + 2.0).contains(&at.z)
            };
            let here = self.pieces.iter().filter(|(at, _)| is_here(at));
            here.map(|(_, image)| image).collect()
        }
    }

    fn level_of(name: &str) -> LevelData {
        let path = crate::assets::local_assets_dir().join(format!("levels/{name}.full"));
        crate::level::parse_level(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn cells(grid: &TerrainGrid) -> impl Iterator<Item = (usize, usize)> + use<> {
        let (width, height) = (grid.width, grid.height);
        (0..height).flat_map(move |y| (0..width).map(move |x| (x, y)))
    }

    fn masks(set: &BackgroundSet) -> impl Iterator<Item = &L1Piece> {
        let edges = (0..=u8::MAX).flat_map(|mask| background_piece(set, mask));
        edges
            .chain(&set.solid_shallows)
            .chain(&set.solid_deeps)
            .chain(&set.solid_decorations)
    }

    #[test]
    fn every_piece_has_its_own_z_for_a_stable_draw_order() {
        for name in ["level1a", "level_city1", "level_hell1"] {
            let level = level_of(name);
            let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
            let total = drawing.pieces.len();
            assert!(total > 500, "{name} has many pieces ({total})");
            let zs: HashSet<u32> = drawing
                .pieces
                .iter()
                .map(|(at, _)| at.z.to_bits())
                .collect();
            assert_eq!(zs.len(), total, "{name}: the draw order flips");
        }
    }

    /// `Map.PlaceDoodad`: the trees are at 45, and the back wall is at 17.
    #[test]
    fn trees_stand_behind_the_back_wall() {
        for (name, count) in [("level1a", 9), ("level_hell1", 15)] {
            let level = level_of(name);
            let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
            let art = &drawing.art;
            let looks: Vec<_> = art.trees.iter().chain(&art.hell_trees).collect();
            let is_tree = |image: &Handle<Image>| looks.iter().any(|tree| tree.image == *image);
            let trees = drawing.pieces.iter().filter(|(_, image)| is_tree(image));
            let depths: Vec<f32> = trees.map(|(at, _)| at.z).collect();
            assert_eq!(depths.len(), count, "{name}");
            let behind = crate::parallax::Z_BUSHES_BG..Z_BACKWALL;
            assert!(
                depths.iter().all(|z| behind.contains(z)),
                "{name}: {depths:?}"
            );
        }
    }

    fn solid(set: &ForegroundSet) -> Vec<&L1Piece> {
        let deep = set.solid_deeps.iter().chain(&set.solid_deep_decorations);
        deep.chain(&set.solid_shallows).collect()
    }

    fn masked(set: &BackgroundSet) -> Vec<&L1Piece> {
        masks(set).collect()
    }

    /// Checks that every block shows one of the pictures that are `known` for it, and
    /// returns the kinds with such pictures.
    fn check_pictures(
        drawing: &Drawing,
        blocks: &[Vec<u8>],
        known: fn(&TerrainSets, u8) -> (Vec<&L1Piece>, f32),
    ) -> std::collections::BTreeSet<u8> {
        let mut kinds = std::collections::BTreeMap::new();
        for (y, row) in blocks.iter().enumerate() {
            for (x, &raw) in row.iter().enumerate() {
                let (known, depth) = kinds
                    .entry(raw)
                    .or_insert_with(|| known(&drawing.art.sets, raw));
                let drawn = drawing.at((x, y), *depth);
                assert!(
                    known.is_empty() || known.iter().any(|piece| drawn.contains(&&piece.image)),
                    "block {raw} at {x}, {y}"
                );
            }
        }
        let kinds = kinds
            .into_iter()
            .filter(|(_, (known, _))| !known.is_empty());
        kinds.map(|(raw, _)| raw).collect()
    }

    #[test]
    fn the_city_is_built_of_its_own_pieces() {
        let level = level_of("level_city1");
        let grid = TerrainGrid::from_level(&level);
        let drawing = Drawing::of(&grid, &level);
        let seen = check_pictures(&drawing, &grid.cells, |sets, raw| match raw {
            1 => (solid(&sets.city_earth), Z_TERRAIN),
            78 => (solid(&sets.city_road), Z_TERRAIN),
            2 | CITY_BRICK => (masked(&sets.city_brick.body), Z_TERRAIN),
            3 => (masked(&sets.sewer.body), Z_TERRAIN),
            VAULT => (masked(&sets.vault.body), Z_TERRAIN),
            PIPE => (masked(&sets.pipe.body), Z_PIPE),
            _ => (vec![], 0.0),
        });
        assert!(seen.into_iter().eq([1, 2, 3, PIPE, VAULT, CITY_BRICK, 78]));
    }

    const HELL: [&str; 4] = [
        "level_hell1",
        "level_hell_portal",
        "level_beefysatan",
        "level_megasatan",
    ];

    /// The rock is the one of the jungle.
    #[test]
    fn hell_is_built_of_its_own_pieces() {
        let mut blocks = std::collections::BTreeSet::new();
        let mut walls = blocks.clone();
        for name in HELL {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            blocks.extend(check_pictures(&drawing, &grid.cells, |sets, raw| {
                let pieces = match raw {
                    2 => masked(&sets.hell_brick.body),
                    21 => solid(&sets.cave_rock_fg),
                    43 | 47 => solid(&sets.hell_earth),
                    SKULLS => solid(&sets.skulls),
                    48 => solid(&sets.hell_rock),
                    _ => vec![],
                };
                (pieces, Z_TERRAIN)
            }));
            let mut back = grid.back.clone();
            for (x, y) in crate::decor::windows(&grid, &level.doodads) {
                back[y as usize][x as usize] = 0;
            }
            walls.extend(check_pictures(&drawing, &back, |sets, raw| {
                let pieces = match raw {
                    7 => masked(&sets.hell_earth_back),
                    9 => masked(&sets.hell_brick_back),
                    _ => vec![],
                };
                (pieces, Z_BACKWALL)
            }));
        }
        assert!(blocks.into_iter().eq([2, 21, 43, SKULLS, 47, 48]));
        // Both are the same prefab.
        let mut grid = campaign_level("level_megasatan");
        let (x, y) = cells(&grid).find(|&(x, y)| grid.cells[y][x] == 43).unwrap();
        let kind = grid.block_ground_type(x as i32, y as i32);
        grid.cells[y][x] = 47;
        assert_eq!(kind, grid.block_ground_type(x as i32, y as i32));
        assert!(walls.into_iter().eq([7, 9]));
    }

    /// `ShowForeground` asks `IsGroundTypeSolid`, whose list is longer than the one of
    /// `IsBlockSolidTerrain`.
    #[test]
    fn blocks_below_skulls_have_no_open_top() {
        for (name, raw) in [("level_beefysatan", SKULLS), ("level_hell_portal", 47)] {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let set = match raw {
                SKULLS => &drawing.art.sets.skulls,
                _ => &drawing.art.sets.hell_earth,
            };
            let is_open = |cell| {
                let drawn = drawing.at(cell, Z_TERRAIN);
                let mut shallows = set.solid_shallows.iter();
                shallows.any(|piece| drawn.contains(&&piece.image))
            };
            let below = |above| -> Vec<bool> {
                let ours = |&(x, y): &(usize, usize)| {
                    y + 1 < grid.height && grid.cells[y][x] == raw && grid.cells[y + 1][x] == above
                };
                cells(&grid).filter(ours).map(is_open).collect()
            };
            let covered = below(SKULLS);
            assert!(!covered.is_empty() && !covered.contains(&true), "{name}");
            assert!(!below(0).contains(&false), "{name}");
        }
    }

    /// Breaks the first block of every kind that has no wall behind it.
    fn break_each(grid: &mut TerrainGrid, kinds: &[u8]) -> Vec<(u8, (usize, usize))> {
        let mut health = TerrainHealth::from_grid(grid);
        let broken = kinds.iter().map(|&raw| {
            let (x, y) = cells(grid)
                .find(|&(x, y)| grid.cells[y][x] == raw && grid.back[y][x] == 0)
                .unwrap();
            damage_terrain_cell(grid, &mut health, x, y, 99);
            assert_eq!(grid.cells[y][x], 0, "block {raw} is broken");
            (raw, (x, y))
        });
        broken.collect()
    }

    /// `backgroundPrefabs`: only the earth and the bricks of Hell leave its own walls.
    #[test]
    fn a_block_of_hell_leaves_its_own_remains() {
        for (name, kinds) in [
            ("level_hell_portal", &[2, STATUE, SKULLS, 47, 48][..]),
            ("level_megasatan", &[21, 43]),
        ] {
            let level = level_of(name);
            let mut grid = TerrainGrid::from_level(&level);
            let broken = break_each(&mut grid, kinds);
            let drawing = Drawing::of(&grid, &level);
            let sets = &drawing.art.sets;
            for (raw, cell) in broken {
                let set = match raw {
                    2 => &sets.hell_brick.broken,
                    43 | 47 => &sets.hell_earth_back,
                    _ => &sets.earth_back,
                };
                let drawn = drawing.at(cell, Z_BACKWALL);
                assert_eq!(drawn.len(), 1, "one wall behind {raw}");
                assert!(
                    masked(set).iter().any(|piece| piece.image == *drawn[0]),
                    "behind {raw}"
                );
            }
        }
    }

    /// `backgroundEdgesPrefabs`, on the sides without a neighbour at the start.
    #[test]
    fn a_broken_brick_of_hell_keeps_dark_edges() {
        let level = level_of("level_hell1");
        let mut grid = TerrainGrid::from_level(&level);
        let is_brick = |x: usize, y: usize| level.raw_terrain[y][x] == 2;
        let (x, y) = cells(&grid)
            .find(|&(x, y)| {
                (1..grid.width - 1).contains(&x)
                    && y + 1 < grid.height
                    && [x - 1, x, x + 1].iter().all(|&x| is_brick(x, y))
                    && level.raw_terrain[y + 1][x] == 0
                    && level.raw_back[y][x] == 0
            })
            .unwrap();
        for x in [x - 1, x] {
            grid.collapse_cell(x, y);
        }
        let drawing = Drawing::of(&grid, &level);
        let drawn = drawing.at((x, y), Z_BROKEN_EDGE);
        let dark = &drawing.art.sets.hell_brick_dark;
        let count = |list: &[L1Piece]| {
            let is_one = |image: &&&Handle<Image>| list.iter().any(|piece| piece.image == ***image);
            drawn.iter().filter(is_one).count()
        };
        assert_eq!(count(&dark.top_edges), 1);
        assert_eq!(count(&dark.left_edges), 0);
        assert_eq!(count(&dark.right_edges), 0);
    }

    /// The pictures of a sheet in the cells of a kind.
    fn cuts(drawing: &Drawing, sheet: &Handle<Image>) -> Vec<((i32, i32), (usize, usize))> {
        let sprites = drawing.sprites.iter().filter(|(_, s)| s.image == *sheet);
        let cuts = sprites.map(|(at, sprite)| {
            let corner = sprite.rect.unwrap().min / TILE;
            let picture = (corner.x as usize, corner.y as usize);
            ((cell_at(at.x), cell_at(at.y)), picture)
        });
        cuts.collect()
    }

    /// The faces in the arena of the start have nothing on their left.
    #[test]
    fn statues_small_cages_and_tyres_have_their_own_pictures() {
        for (name, statues) in [("level_hell1", 8), ("level_mammoth", 12)] {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let (own, other) = (&drawing.art.statue_hell, &drawing.art.statue);
            let (own, other) = if grid.is_hell {
                (own, other)
            } else {
                (other, own)
            };
            let shown = cuts(&drawing, own);
            assert_eq!(shown.len(), statues, "{name}");
            assert_eq!(cuts(&drawing, other), []);
            for ((x, y), picture) in shown {
                let part = big_blocks::part(&grid, x, y).unwrap();
                assert_eq!(picture, part.picture, "{name}, {x}, {y}");
            }
        }
        let level = level_of("level_hell1");
        let mut grid = TerrainGrid::from_level(&level);
        // What is broken does not change the rest.
        grid.collapse_cell(183, 39);
        let drawing = Drawing::of(&grid, &level);
        let shown = cuts(&drawing, &drawing.art.statue_hell);
        for shows in [((184, 39), (1, 6)), ((183, 38), (0, 7))] {
            assert!(shown.contains(&shows), "{shown:?}");
        }
        assert_eq!(cuts(&drawing, &drawing.art.small_cage).len(), 8);
        let level = level_of("level_goliath");
        let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
        let shown = cuts(&drawing, &drawing.art.tyre);
        assert_eq!(shown, [((60, 36), (0, 0))]);
    }

    const ALIEN: [&str; 2] = ["level_alien1", "level_alienqueen"];

    /// `BlockPieceAlienTiledCentre`, `AlienEarthForegroundPrefabs`, and
    /// `BrickBlockForegroundDestroyedPrefabs` in the colours of the aliens.
    #[test]
    fn alien_earth_is_put_together_of_its_own_pieces() {
        for name in ALIEN {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let sets = &drawing.art.sets;
            let centres = cuts(&drawing, &drawing.art.alien_centre);
            let edges = masked(&sets.alien_earth);
            let (mut inner, mut outer) = (0, 0);
            for (x, y) in cells(&grid).filter(|&(x, y)| grid.cells[y][x] == ALIEN_EARTH) {
                let cell = (x as i32, y as i32);
                if surrounds(x, y, |x, y| grid.is_block_solid_terrain(x, y)) == 0xff {
                    inner += 1;
                    assert!(
                        centres.contains(&(cell, (x % 10, y % 6))),
                        "{name} {cell:?}"
                    );
                } else if !centres.iter().any(|&(at, _)| at == cell) {
                    outer += 1;
                    let drawn = drawing.at((x, y), Z_TERRAIN);
                    let is_edge = edges.iter().any(|piece| drawn.contains(&&piece.image));
                    assert!(is_edge, "{name} {cell:?}");
                }
            }
            assert!(inner > 20 && outer > 20, "{name}: {inner}, {outer}");
            let walls = masked(&sets.alien_earth_back);
            let windows = crate::decor::windows(&grid, &level.doodads);
            for (x, y) in cells(&grid).filter(|&(x, y)| grid.back[y][x] == 41) {
                let drawn = drawing.at((x, y), Z_BACKWALL);
                let is_wall = walls.iter().any(|piece| drawn.contains(&&piece.image));
                let is_window = windows.contains(&(x as i32, y as i32));
                assert!(is_wall || is_window, "{name} {x}, {y}");
            }
        }
    }

    /// `AssMouthBlock`: its paint fits the ground around it. A lying pipe shows the piece of
    /// a wall that is open to the left and to the right.
    #[test]
    fn the_pipes_with_mouths_are_drawn() {
        let level = level_of("level_alienqueen");
        let mut grid = TerrainGrid::from_level(&level);
        let is_pipe = |&(x, y): &(usize, usize)| level.raw_terrain[y][x] == MOUTH_PIPE;
        let pipes: Vec<_> = cells(&grid).filter(is_pipe).collect();
        assert_eq!(pipes.len(), 56);
        assert!(grid.is_solid(98, 20));
        let check = |grid: &TerrainGrid, set: fn(&TerrainSets) -> &BackgroundSet, depth| {
            let drawing = Drawing::of(grid, &level);
            let set = set(&drawing.art.sets);
            for (cell, pieces) in [
                ((98, 20), &set.left_right_edges),
                ((119, 9), &set.left_right_edges),
                ((106, 18), &set.top_bottom_edges),
                ((101, 20), &set.top_left_corner),
            ] {
                let drawn = drawing.at(cell, depth);
                let mut pieces = pieces.iter();
                let is_drawn = pieces.any(|piece| drawn.contains(&&piece.image));
                assert!(is_drawn, "{cell:?}");
            }
        };
        check(&grid, |sets| &sets.mouth_pipe.body, Z_MOUTH_PIPE);
        let drawing = Drawing::of(&grid, &level);
        let edges = &drawing.art.sets.mouth_pipe.edges;
        let mut open = 0;
        for &(x, y) in &pipes {
            let drawn = drawing.at((x, y), Z_MOUTH_PIPE_EDGE);
            for (side, edges) in Side::ALL.into_iter().zip([
                &edges.top_edges,
                &edges.bottom_edges,
                &edges.left_edges,
                &edges.right_edges,
            ]) {
                let beside = side.beside((x as i32, y as i32));
                let is_drawn = edges.iter().any(|piece| drawn.contains(&&piece.image));
                let is_open = grid.raw(beside.0, beside.1) == 0;
                assert_eq!(is_drawn, is_open, "{side:?} of {x}, {y}");
                open += usize::from(is_open);
            }
        }
        assert_eq!(open, 8, "those before the mouths");
        for (x, y) in pipes {
            grid.collapse_cell(x, y);
        }
        check(&grid, |sets| &sets.mouth_pipe.broken, Z_BROKEN_MOUTH_PIPE);
    }

    /// `DirtForegroundAlienTilesPrefabs` and its edges, with a rim where nothing is above.
    #[test]
    fn alien_flesh_is_put_together_of_its_own_pieces() {
        for name in ["level_alienqueen", "level_megasatan"] {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let set = &drawing.art.sets.alien_flesh;
            let has = |cell, depth, lists: &[&Vec<L1Piece>]| {
                let drawn = drawing.at(cell, depth);
                let mut pieces = lists.iter().copied().flatten();
                pieces.any(|piece| drawn.contains(&&piece.image))
            };
            let (mut rims, mut inner) = (0, 0);
            for (x, y) in cells(&grid).filter(|&(x, y)| level.raw_terrain[y][x] == ALIEN_FLESH) {
                let cell = (x, y);
                assert_ne!(grid.back[y][x], 0, "a wall is behind {cell:?}");
                let [above, below, left, right] = Side::ALL.map(|side| {
                    let (x, y) = side.beside((x as i32, y as i32));
                    grid.raw(x, y)
                });
                let is_open = above == 0;
                assert_eq!(has(cell, Z_TERRAIN, &[&set.solid_shallows]), is_open);
                let deep = [&set.solid_deeps, &set.solid_deep_decorations];
                assert_eq!(has(cell, Z_TERRAIN, &deep), !is_open);
                assert_eq!(has(cell, Z_GRASS, &[&set.top_edges_open]), is_open);
                rims += usize::from(is_open);
                inner += usize::from(!is_open);
                for (beside, edges) in [
                    (below, &set.bottom_edges),
                    (left, &set.left_edges),
                    (right, &set.right_edges),
                ] {
                    let is_there = has(cell, Z_TILE_OVERLAY, &[edges]);
                    match beside {
                        0 => assert!(is_there || y == 0, "{name} {cell:?}"),
                        ALIEN_FLESH => assert!(!is_there, "{name} {cell:?}"),
                        _ => {}
                    }
                }
                if matches!(above, 0 | ALIEN_FLESH) {
                    assert!(!has(cell, Z_TILE_OVERLAY, &[&set.top_edges]));
                }
            }
            assert!(rims > 4 && inner > 80, "{name}: {rims}, {inner}");
        }
    }

    /// `HideAbove` at the start is for good: what is dug free gets an edge, but no rim.
    #[test]
    fn flesh_that_is_dug_free_has_an_edge() {
        let level = level_of("level_megasatan");
        let mut grid = TerrainGrid::from_level(&level);
        let (x, y) = (165, 9);
        assert_eq!([grid.cells[y][x], grid.cells[y + 1][x]], [ALIEN_FLESH; 2]);
        grid.cells[y + 1][x] = 0;
        let drawing = Drawing::of(&grid, &level);
        let set = &drawing.art.sets.alien_flesh;
        let drawn = drawing.at((x, y), Z_TILE_OVERLAY);
        assert!(
            set.top_edges
                .iter()
                .any(|piece| drawn.contains(&&piece.image))
        );
        let rim = drawing.at((x, y), Z_GRASS);
        assert!(!rim.contains(&&set.top_edges_open[0].image));
    }

    /// The edges of a sheet in the cells of a kind: their places from the cell and
    /// their pictures.
    fn parts(
        drawing: &Drawing,
        sheet: &Handle<Image>,
        (x, y): (usize, usize),
    ) -> Vec<(Vec2, Rect)> {
        let cell = Vec2::new(x as f32, y as f32) * TILE;
        let sprites = drawing.sprites.iter().filter(|(_, s)| s.image == *sheet);
        let parts = sprites.map(|(at, sprite)| (at.truncate() - cell, sprite.rect.unwrap()));
        parts
            .filter(|(at, _)| at.abs().max_element() <= TILE * 0.5)
            .collect()
    }

    /// `AlienEarthBlock.ShowTopEdge` and its like; the block takes its bones along.
    #[test]
    fn alien_earth_breaks_with_ragged_edges() {
        let level = level_of("level_alien1");
        let mut grid = TerrainGrid::from_level(&level);
        let before = Drawing::of(&grid, &level);
        assert_eq!(cuts(&before, &before.art.alien_broken), []);
        // The boulders come later.
        let bones = alien_earth::bones(&TerrainGrid {
            cells: level.raw_terrain.clone(),
            ..TerrainGrid::from_level(&level)
        });
        let all = bones.values().map(Vec::len).sum::<usize>();
        let shown = |drawing: &Drawing| {
            let is_bone = |(_, s): &&(Vec3, Sprite)| s.image == drawing.art.alien_bones;
            drawing.sprites.iter().filter(is_bone).count()
        };
        assert!(all > 50);
        assert_eq!(shown(&before), all);

        let is_alien = |x: usize, y: usize| level.raw_terrain[y][x] == ALIEN_EARTH;
        let (x, y) = cells(&grid)
            .find(|&(x, y)| {
                (1..grid.width - 1).contains(&x)
                    && (1..grid.height - 1).contains(&y)
                    && is_alien(x, y)
                    && [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                        .iter()
                        .all(|&(x, y)| is_alien(x, y))
            })
            .unwrap();
        grid.collapse_cell(x, y);
        assert_eq!(grid.back[y][x], 41);
        let after = Drawing::of(&grid, &level);
        // The blocks around the hole keep their look.
        let gone = (x as i32, y as i32);
        let mut centres = cuts(&before, &before.art.alien_centre);
        centres.retain(|&(cell, _)| cell != gone);
        assert_eq!(cuts(&after, &after.art.alien_centre), centres);
        let broken = |cell| parts(&after, &after.art.alien_broken, cell);
        let edge = |at: (f32, f32), rect: (f32, f32, f32, f32)| {
            vec![(Vec2::from(at), Rect::new(rect.0, rect.1, rect.2, rect.3))]
        };
        assert_eq!(broken((x, y - 1)), edge((0.0, 6.5), (7.0, 0.0, 23.0, 7.0)));
        assert_eq!(
            broken((x, y + 1)),
            edge((0.0, -6.5), (7.0, 23.0, 23.0, 30.0))
        );
        assert_eq!(broken((x + 1, y)), edge((-6.5, 0.0), (0.0, 7.0, 7.0, 23.0)));
        assert_eq!(
            broken((x - 1, y)),
            edge((6.5, 0.0), (23.0, 7.0, 30.0, 23.0))
        );

        let is_edge = |(_, s): &&(Vec3, Sprite)| s.image == after.art.alien_broken;
        let mut edges = after.sprites.iter().filter(is_edge);
        assert!(edges.all(|(_, edge)| after.is_seen(edge)));

        let (&(x, y), lost) = bones.iter().next().unwrap();
        let mut grid = TerrainGrid::from_level(&level);
        grid.collapse_cell(x as usize, y as usize);
        assert_eq!(shown(&Drawing::of(&grid, &level)), all - lost.len());
    }

    /// `ladderPrefabs` of the theme, and `blockPrefabBridge2`.
    #[test]
    fn hell_has_its_own_ladders_and_stone_bridges() {
        let mut kinds = HashSet::new();
        for name in HELL {
            let level = level_of(name);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let (art, sets) = (&drawing.art, &drawing.art.sets);
            for (x, y) in cells(&grid) {
                let raw = grid.cells[y][x];
                let look = grid.ladder_look(x as i32, y as i32);
                let (pieces, depth) = match (raw, look) {
                    (6, LadderLook::Rungs) => (&sets.hell_ladder[x * y % 4..][..1], Z_TERRAIN),
                    (6, _) => (&sets.hell_ladder_top[..], Z_TERRAIN),
                    (4 | 5, _) if grid.is_support(x as i32, y as i32) => continue,
                    (4, _) => (&art.plank_bridge.deck[..], Z_TERRAIN + 4.95),
                    (5, _) => (&art.stone_bridge.deck[..], Z_TERRAIN + 4.95),
                    _ => continue,
                };
                let drawn = drawing.at((x, y), depth);
                assert!(
                    pieces.iter().any(|piece| drawn.contains(&&piece.image)),
                    "{raw} at {x}, {y} in {name}"
                );
                kinds.insert((raw, raw == 6 && look == LadderLook::Rungs));
            }
        }
        assert_eq!(kinds.len(), 4, "{kinds:?}");
    }

    /// `HideTerrain`: 2x2 cells from the place of the window on.
    #[test]
    fn a_window_takes_the_place_of_the_back_wall() {
        let mut level = level_of("level_city1");
        level.doodads.retain(|d| d.dtype != 85);
        let (x, y) = cells(&TerrainGrid::from_level(&level))
            .find(|&(x, y)| {
                let wall = |x: usize, y: usize| level.raw_back[y][x] == 9;
                x > 0 && x + 3 < level.width && (x - 1..x + 3).all(|x| wall(x, y) && wall(x, y + 1))
            })
            .unwrap();
        let walls = |level: &LevelData| {
            let drawing = Drawing::of(&TerrainGrid::from_level(level), level);
            [y, y + 1].map(|y| {
                let row = (x - 1..x + 3).map(|x| !drawing.at((x, y), Z_BACKWALL).is_empty());
                row.collect::<Vec<_>>()
            })
        };
        assert_eq!(walls(&level), [[true; 4]; 2]);
        level.doodads.push(crate::level::Doodad {
            x: x as i32,
            y: y as i32,
            dtype: 85,
            variation: 0,
        });
        assert_eq!(walls(&level), [[true, false, false, true]; 2]);
    }

    #[test]
    fn every_block_of_the_campaign_is_drawn() {
        let mut missing = std::collections::BTreeMap::new();
        for (index, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
            let level = crate::level::load_mission_level(&crate::assets::local_assets_dir(), index);
            let grid = TerrainGrid::from_level(&level);
            let drawing = Drawing::of(&grid, &level);
            let drawn: HashSet<(i32, i32)> = drawing
                .pieces
                .iter()
                .filter(|(at, _)| at.z > Z_BRICK_EDGE - 1.0)
                .map(|(at, _)| (cell_at(at.x), cell_at(at.y)))
                .collect();
            for (x, y) in cells(&grid) {
                let raw = grid.cells[y][x];
                // The eggs, the roofs, and the wide crates are objects of their
                // own.
                let is_object =
                    matches!(raw, 0 | 26 | 42) || is_roof(raw) || grid.crate_at(x, y).is_some();
                if !is_object && !drawn.contains(&(x as i32, y as i32)) {
                    missing.entry((raw, mission.id)).or_insert((x, y));
                }
            }
        }
        assert!(missing.is_empty(), "not drawn: {missing:?}");
    }

    /// `ShowTopEdge` and the like: a lost neighbour gives a block a new edge, and
    /// nothing else of it changes.
    #[test]
    fn a_lost_neighbour_only_adds_an_edge() {
        for (name, block, depth) in [
            ("level1a", 1, Z_TERRAIN),
            ("level1a", 2, Z_TERRAIN),
            ("level_city1", 1, Z_TERRAIN),
            ("level_city1", CITY_BRICK, Z_TERRAIN),
            ("level_hell1", 47, Z_TERRAIN),
        ] {
            let level = level_of(name);
            let mut grid = TerrainGrid::from_level(&level);
            let is_deep = |&(x, y): &(usize, usize)| {
                (y - 1..=y + 1).all(|y| grid.cells[y][x] == block) && level.raw_back[y][x] == 0
            };
            let mut cells =
                (1..grid.height - 1).flat_map(|y| (1..grid.width - 1).map(move |x| (x, y)));
            let (x, y) = cells.find(is_deep).unwrap();
            let before = Drawing::of(&grid, &level);
            grid.cells[y + 1][x] = 0;
            let after = Drawing::of(&grid, &level);
            assert_eq!(
                before.at((x, y), depth),
                after.at((x, y), depth),
                "{name}, {block}"
            );
            let grass = |drawing: &Drawing| drawing.at((x, y), Z_GRASS - 0.5).len();
            assert_eq!(
                grass(&before),
                grass(&after),
                "{name}, {block}: no new grass"
            );
        }
    }

    #[test]
    fn the_lower_rows_of_a_bridge_only_hold_it() {
        let grid = campaign_level("level_city1");
        for (first, last) in [(186, 190), (197, 201), (212, 217)] {
            for x in first..=last {
                assert!(grid.is_solid(x, 14), "the deck at {x}");
                for y in [12, 13] {
                    assert!(!grid.is_solid(x, y), "the support at {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn a_block_of_the_city_leaves_its_own_remains() {
        let left = |raw| {
            let mut grid = campaign_level("level_city1");
            let (_, (x, y)) = break_each(&mut grid, &[raw])[0];
            grid.back[y][x]
        };
        assert_eq!(left(1), 7);
        assert_eq!(left(78), 7);
        assert_eq!(left(2), BROKEN | CITY_BRICK);
        assert_eq!(left(CITY_BRICK), BROKEN | CITY_BRICK);
        assert_eq!(left(3), BROKEN | 3);
        assert_eq!(left(VAULT), BROKEN | VAULT);
        assert_eq!(left(61), 0);
    }

    #[test]
    fn a_window_of_four_cells_is_one_picture() {
        let level = level_of("level_suicide");
        let drawing = Drawing::of(&TerrainGrid::from_level(&level), &level);
        let windows = &drawing.art.sets.brick_back.solid_two_by_twos;
        let pieces = drawing.pieces.iter();
        let places = pieces
            .filter(|(_, image)| windows.iter().any(|window| window.image == *image))
            .map(|(at, _)| (at.truncate() / TILE * 10.0).round() / 10.0);
        assert_eq!(
            places.collect::<Vec<_>>(),
            [Vec2::new(39.5, 13.5), Vec2::new(43.5, 16.5)]
        );
    }

    #[test]
    fn a_machine_on_a_pipe_turns() {
        let mut app = App::new();
        app.init_resource::<Time>();
        let mut images = Assets::<Image>::default();
        let size = bevy::render::render_resource::Extent3d {
            width: 64,
            height: 16,
            depth_or_array_layers: 1,
        };
        let image = images.add(Image::new_uninit(
            size,
            bevy::render::render_resource::TextureDimension::D2,
            bevy::render::render_resource::TextureFormat::Rgba8Unorm,
            default(),
        ));
        app.insert_resource(images);
        app.add_systems(Update, turn_machines);
        let sprite = Sprite { image, ..default() };
        let machine = app.world_mut().spawn((sprite, Machine)).id();
        let mut lefts = Vec::new();
        for _ in 0..5 {
            app.update();
            let sprite = app.world().get::<Sprite>(machine).unwrap();
            lefts.push(sprite.rect.unwrap().min.x);
            let step = std::time::Duration::from_secs_f32(1.0 / 30.0 + 1e-4);
            app.world_mut().resource_mut::<Time>().advance_by(step);
        }
        assert_eq!(lefts, [0.0, 16.0, 32.0, 48.0, 0.0]);
    }

    #[test]
    fn sweep_respects_walls() {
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
            ..default()
        };
        let grid = TerrainGrid::from_level(&level);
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
        // `Map.PlaceGround` puts earth before the wall behind it, and bricks not.
        grid.cells[3][4] = 1;
        grid.back[3][4] = 9;
        grid.cells[3][5] = 2;
        grid.back[3][5] = 7;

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
        let center = Vec2::new(3.5 * TILE, 2.5 * TILE);
        blast_ground(&mut grid, &mut hp, center, 96.0, 20);
        assert_eq!(grid.back_raw(2, 2), 7, "CaveEarth leaves dark earth back");
        assert_eq!(grid.back_raw(3, 2), 7, "CaveRock leaves dark earth back");
        assert_eq!(grid.back_raw(4, 2), 9, "Brick leaves dark brick back");
        assert_eq!(
            grid.back_raw(5, 2),
            9,
            "BrickBlockBig leaves dark brick back"
        );
        assert_eq!(grid.back_raw(4, 3), 7, "the remains of earth hide a wall");
        assert_eq!(grid.back_raw(5, 3), 7, "those of a brick do not");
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
            ..default()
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
        let mut hp = TerrainHealth::from_grid(&grid);
        blast_ground(&mut grid, &mut hp, center, 56.0, 10);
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
        blast_ground(&mut grid, &mut hp, center, 80.0, 10);
        assert_eq!(
            damage_terrain_cell(&mut grid, &mut hp, 4, 1, 999),
            CellDamageResult::None
        );
        assert_eq!(grid.raw(3, 1), 13);
        assert_eq!(grid.raw(4, 1), 13);
        assert_eq!(grid.raw(5, 1), 13);
        assert!(grid.is_solid(3, 1) && grid.is_solid(4, 1) && grid.is_solid(5, 1));
    }
}
