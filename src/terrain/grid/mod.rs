//! `TerrainGrid`: cell storage, destructibility, supports, cages, and queries.

mod collapse;
mod doodads;
mod queries;

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::*;

use super::collapse::is_bridge;
use super::*;
use crate::alien_earth::Wound;
use crate::alien_flesh::{ALIEN_FLESH, Flesh};
use crate::ammo_box::SupplyDrop;
use crate::big_blocks;
use crate::block_fires::BlockFires;
use crate::decor::{TOWER, is_wire};
use crate::doodads::ALIEN_CAGE;
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::mouth_pipes::Pipes;
use crate::parallax::TILE;
use crate::roofs::Roofs;
use crate::skulls::Skulls;
use crate::ziplines::{ZIPLINE, holders};

pub use doodads::unlocked_supply_pool;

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
    /// Indices (`WideCrate::doodad`) of wide crates suspended by a `ChainAnchor`
    /// (`Hell Chandelier 1`) until their chain breaks.
    pub chained_crates: HashSet<usize>,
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
    /// Where broken crates threw their ammo/supply drops out.
    pub spilled: Vec<(Vec2, SupplyDrop)>,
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
            is_city: matches!(level.biome_theme(), BiomeTheme::City | BiomeTheme::America),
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
                if wide.is_chained() && !grid.is_solid(d.x + 1, d.y - 1) {
                    grid.chained_crates.insert(wide.doodad);
                }
            }
            let block = match (d.dtype, d.variation, level.biome_theme()) {
                // `TyreBlock` among the `outdoorDoodads`.
                (11, 0, BiomeTheme::Forest) => TYRE,
                // `crateAmmo` / `cratePerk` / special crates (`Map.cs:5705-5743`).
                (59, _, _) => 18,
                _ => continue,
            };
            let at = (d.x as usize, d.y as usize);
            if let Some(cell) = grid.cells.get_mut(at.1).and_then(|row| row.get_mut(at.0)) {
                *cell = block;
                if block == 18 {
                    let variant = SupplyDrop::from_doodad_var(d.variation)
                        .map_or(AMMO_CRATE, SupplyDrop::crate_variant);
                    grid.rolled.entry(at).or_default().variant = variant;
                }
            }
        }
        let is_cage = |d: &&Doodad| matches!(d.dtype, 1 | 2 | ALIEN_CAGE);
        for d in level.doodads.iter().filter(is_cage) {
            grid.stand_cage((d.x, d.y - 1), CAGE_HEALTH, d.dtype == ALIEN_CAGE);
        }
        let wire = level
            .doodads
            .iter()
            .filter(|d| is_wire(d, grid.is_city && grid.theme != BiomeTheme::America));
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
        Self::load_with_seed(level, seed_nanos())
    }

    /// Deterministic variant of [`Self::load`] using an explicit RNG seed
    /// (shared between online Host and Client so initial barrels/crates match).
    pub fn load_with_seed(level: &LevelData, seed: u32) -> Self {
        let mut grid = Self::from_level(level);
        // `Random.Range(0, 145)` and `Random.Range(0, 100)`.
        grid.hide_ammo(level, seed % 145);
        grid.roll_barrels(level, seed as usize / 1000 % 100);
        grid
    }

    /// Loads the level with exact campaign supply-drop unlock gating
    /// (`CrateBlock.cs:122-205`, `Map.IsMapOpenAboveCrate`).
    pub fn load_for_campaign(
        level: &LevelData,
        progress: &crate::save::CampaignProgress,
        mode: crate::save::GameMode,
        in_campaign: bool,
    ) -> Self {
        Self::load_for_campaign_with_seed(level, progress, mode, in_campaign, seed_nanos())
    }

    /// Deterministic variant of [`Self::load_for_campaign`] using an explicit seed.
    pub fn load_for_campaign_with_seed(
        level: &LevelData,
        progress: &crate::save::CampaignProgress,
        mode: crate::save::GameMode,
        in_campaign: bool,
        seed: u32,
    ) -> Self {
        let mut grid = Self::from_level(level);
        let pool = unlocked_supply_pool(level, progress, mode, in_campaign);
        grid.hide_ammo_with_pool(level, seed % 145, &pool);
        let flex_pool = crate::player::flex::unlocked_flex_powers(progress);
        grid.hide_flex_prize(level, seed, &flex_pool);
        grid.roll_barrels(level, seed as usize / 1000 % 100);
        grid
    }
}

pub fn generate_level_seed() -> u32 {
    seed_nanos()
}

/// Every game of the tests gets the same levels.
#[cfg(test)]
fn seed_nanos() -> u32 {
    123_456_789
}

#[cfg(not(test))]
fn seed_nanos() -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() * 1000.0) as u32
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos())
    }
}
