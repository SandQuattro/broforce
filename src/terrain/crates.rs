//! Wide crates, rolling barrels, falling blocks, and explosive ammunition crates.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::render::cut;
use super::*;
use crate::assets::L1TerrainSprites;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::TILE;

/// The picture of a block that can fall, and where it stands.
#[derive(Component)]
pub struct Loose {
    pub(super) cell: (usize, usize),
    pub(super) home: f32,
    /// A board or a post of a hut.
    pub(super) is_behind: bool,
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

/// Accumulated horizontal push progress against a standing barrel per player slot
/// (`FallingBlock.Push` / `Block.RunPushLogic`).
#[derive(Resource, Default, Debug)]
pub struct BarrelPushState {
    pub cell: Option<(usize, usize)>,
    pub force: f32,
    pub extra: [(Option<(usize, usize)>, f32); 3],
}

impl BarrelPushState {
    pub fn slot_mut(&mut self, slot: u8) -> (&mut Option<(usize, usize)>, &mut f32) {
        match slot {
            0 => (&mut self.cell, &mut self.force),
            i => {
                let idx = (i as usize - 1).min(self.extra.len() - 1);
                let (c, f) = &mut self.extra[idx];
                (c, f)
            }
        }
    }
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

/// Picture of a block that falls whole, for a transform in the center of its
/// base cell. A tank is two cells tall.
pub fn loose_sprite(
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
        18 if variant >= FLEX_CRATE_BASE => {
            let piece = art.sets.wood.get(AMMO_CRATE);
            let cell = Vec2::splat(TILE);
            let (image, size) = match piece {
                Some(p) => (p.image.clone(), p.size),
                None => (Handle::default(), cell),
            };
            return (
                Sprite {
                    image,
                    color: Color::srgb(1.0, 0.88, 0.35),
                    custom_size: Some(size),
                    ..default()
                },
                Anchor::CENTER,
            );
        }
        18 if variant >= SUPPLY_CRATE_BASE => {
            if let Some(img) = art.crate_supply.get(variant - SUPPLY_CRATE_BASE) {
                return (
                    Sprite {
                        image: img.clone(),
                        custom_size: Some(Vec2::splat(TILE)),
                        ..default()
                    },
                    Anchor::CENTER,
                );
            }
            art.sets.wood.get(AMMO_CRATE)
        }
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
/// Base variant index on `raw == 18` wood crates for Covert Mission supply drops
/// (`TimeSlow`, `RemoteControlCar`, `Airstrike`, `MechDrop`, `AlienPheromones`, `Steroids`).
pub const SUPPLY_CRATE_BASE: usize = 20;
/// Base variant index on `raw == 18` wood crates for Muscle Temple Flex Prize crates
/// (`GoldenLight`, `Invulnerability`, `AirJump`, `Teleport`).
pub const FLEX_CRATE_BASE: usize = 30;
/// `Doodad Small Crate 1` among the prefabs, and its look with ammo in it.
pub(super) const SMALL_CRATE: usize = 1;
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
/// containers of the City, the boulders, those of Hell, and `Hell Chandelier 1`.
pub(super) const CONTAINERS: usize = 5;
pub(super) const BOULDERS: usize = 7;
pub(super) const HELL_BOULDERS: usize = 9;
/// `Themeholder Hell.boulders[4]` (`Hell Chandelier 1`): 3×1 hanging `BoulderBlock`.
pub const HELL_CHANDELIER: usize = 14;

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
    pub(super) hp: i32,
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
    pub(super) fn of(doodad: usize, d: &Doodad, theme: BiomeTheme) -> Option<Self> {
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
            (63, 4, BiomeTheme::Hell) => HELL_CHANDELIER,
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
        if self.look == HELL_CHANDELIER {
            3
        } else if self.is_small() {
            1
        } else {
            2
        }
    }

    pub(super) fn rows(self) -> usize {
        if (1..CONTAINERS).contains(&self.look) || self.is_small() || self.look == HELL_CHANDELIER {
            1
        } else {
            2
        }
    }

    /// Suspended by a `ChainAnchor` (`Hell Chandelier 1`) until the chain snaps.
    pub fn is_chained(self) -> bool {
        self.look == HELL_CHANDELIER
    }

    /// A small boulder.
    pub fn is_small(self) -> bool {
        matches!(self.look, 7 | 9 | 10)
    }

    pub(super) fn cols(self) -> std::ops::Range<usize> {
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
    pub(super) fn sprite(self, art: Option<&L1TerrainSprites>) -> (Sprite, Anchor) {
        self.sprite_for(art, false)
    }

    pub(super) fn sprite_for(
        self,
        art: Option<&L1TerrainSprites>,
        flashing: bool,
    ) -> (Sprite, Anchor) {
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
