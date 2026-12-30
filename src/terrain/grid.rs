//! `TerrainGrid`: cell storage, destructibility, supports, cages, and queries.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::prelude::*;

use super::collapse::{
    Broken, COLLAPSE_DELAY, FALL_PUSH, Follows, PUSH_KEPT, PUSH_LOOSE, PUSH_WIDE, follows,
    is_bridge,
};
use super::collision::is_solid_gt;
use super::crates::SMALL_CRATE;
use super::health::{block_health, collapse_point, explosive_fuse, promote_collapsed_background};
use super::*;
use crate::alien_earth::Wound;
use crate::alien_flesh::{ALIEN_FLESH, Flesh};
use crate::ammo_box::SupplyDrop;
use crate::assets::terrain_compat::is_terrain_compatible;
use crate::big_blocks::{self, BIG_BRICK, STATUE};
use crate::block_fires::BlockFires;
use crate::decor::{TOWER, is_wire};
use crate::doodads::ALIEN_CAGE;
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::mouth_pipes::{MOUTH_PIPE, Pipes};
use crate::parallax::TILE;
use crate::roofs::{BOARDS, HUT, Roofs, is_roof, shake_time};
use crate::skulls::{SKULLS, Skulls};
use crate::vfx::next_unit;
use crate::ziplines::{ZIPLINE, holders};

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
        let mut grid = Self::from_level(level);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        // `Random.Range(0, 145)` and `Random.Range(0, 100)`.
        grid.hide_ammo(level, nanos % 145);
        grid.roll_barrels(level, nanos as usize / 1000 % 100);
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
        let mut grid = Self::from_level(level);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let pool = unlocked_supply_pool(level, progress, mode, in_campaign);
        grid.hide_ammo_with_pool(level, nanos % 145, &pool);
        let flex_pool = crate::player::flex::unlocked_flex_powers(progress);
        grid.hide_flex_prize(level, nanos, &flex_pool);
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

    /// `Map.IsMapOpenAboveCrate` (`Map.cs:8900-8924`): returns `false` when more
    /// than 4 solid non-ladder/non-bridge cells occupy the top 9 rows of `col`.
    pub fn is_map_open_above_crate(&self, col: usize, row: usize) -> bool {
        if col >= self.width {
            return false;
        }
        if row + 3 >= self.height {
            return true;
        }
        let mut solid = 0usize;
        let start_y = self.height.saturating_sub(9);
        for row_cells in &self.cells[start_y..self.height] {
            let raw = row_cells[col];
            if raw != 0 && raw != 6 && !is_bridge(raw) {
                solid += 1;
                if solid > 4 {
                    return false;
                }
            }
        }
        true
    }

    /// Puts special ammo into some of the crates (`Map.PlaceGround`,
    /// `DoodadCrate.SetupBlockAtStart`), when `count` of them went before.
    pub fn hide_ammo(&mut self, level: &LevelData, count: u32) {
        self.hide_ammo_with_pool(level, count, &[SupplyDrop::Standard]);
    }

    /// Marks wood crates and wide crates with ammo/supply drops drawn from `pool`
    /// (`CrateBlock.cs:166-205`). When `pool` is empty (Normal campaign before
    /// liberating `Covert: Ammo`), no random crates receive drops.
    pub fn hide_ammo_with_pool(&mut self, level: &LevelData, mut count: u32, pool: &[SupplyDrop]) {
        if !level.meta.ammo_crates || pool.is_empty() {
            return;
        }
        let mut seed = count.wrapping_mul(1_664_525).wrapping_add(1_013_904_223)
            ^ (level.width as u32).wrapping_mul(31);
        let mut next_idx = |len: usize| -> usize {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as usize) % len
        };
        for x in 0..level.width {
            for (y, row) in level.raw_terrain.iter().enumerate() {
                if row[x] != 18 || self.rolled.contains_key(&(x, y)) {
                    continue;
                }
                count += 1;
                if count.is_multiple_of(23) {
                    count += (x * y % 8) as u32;
                    let open_sky = self.is_map_open_above_crate(x, y);
                    let choices: Vec<SupplyDrop> = pool
                        .iter()
                        .copied()
                        .filter(|d| {
                            open_sky || !matches!(d, SupplyDrop::MechDrop | SupplyDrop::Airstrike)
                        })
                        .collect();
                    if choices.is_empty() {
                        continue;
                    }
                    let drop = choices[next_idx(choices.len())];
                    let ammo = Rolled {
                        variant: drop.crate_variant(),
                        turns: 0,
                    };
                    self.rolled.insert((x, y), ammo);
                }
            }
        }
        if pool.contains(&SupplyDrop::Standard) {
            for wide in self.crates.iter_mut().filter(|w| w.look == SMALL_CRATE) {
                count += 1;
                if count.is_multiple_of(11) {
                    wide.look = WIDE_AMMO_CRATE;
                }
            }
        }
    }

    /// Places one Muscle Temple Flex Prize crate in the level when any Flex Power
    /// has been unlocked (`DoodadCrate.SetupBlockAtStart` / `PickupableController`).
    pub fn hide_flex_prize(
        &mut self,
        level: &LevelData,
        seed: u32,
        flex_pool: &[crate::player::flex::FlexPower],
    ) {
        if flex_pool.is_empty() {
            return;
        }
        let power = flex_pool[(seed as usize) % flex_pool.len()];
        let variant = SupplyDrop::Flex(power).crate_variant();
        // Convert explicit `cratePerk` (`AmmoCrate(8)`) in Muscle Temples first.
        let mut placed = false;
        for d in &level.doodads {
            if d.dtype == 59 && d.variation == 8 {
                let at = (d.x as usize, d.y as usize);
                if self.cells.get(at.1).and_then(|r| r.get(at.0)) == Some(&18) {
                    self.rolled.insert(at, Rolled { variant, turns: 0 });
                    placed = true;
                }
            }
        }
        if placed {
            return;
        }
        // Otherwise pick one unmarked wood crate with open space above it (`DoodadCrate.cs:62`).
        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for x in 0..level.width {
            for (y, row) in level.raw_terrain.iter().enumerate() {
                if row[x] == 18
                    && !self.rolled.contains_key(&(x, y))
                    && !self.is_solid(x as i32, y as i32 + 1)
                {
                    candidates.push((x, y));
                }
            }
        }
        if !candidates.is_empty() {
            let pick = candidates[(seed as usize / 7) % candidates.len()];
            self.rolled.insert(pick, Rolled { variant, turns: 0 });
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

    pub(super) fn cage_at(&self, x: usize, y: usize) -> Option<usize> {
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

    pub(super) fn damage_crate(&mut self, index: usize, damage: i32) -> CellDamageResult {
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
            self.spilled.push((middle * TILE, SupplyDrop::Standard));
        }
    }

    /// Collapses foreground cell `(x, y)`. Returns `true` if `replaceOnCollapse`
    /// turned it into indestructible `Steel` (`13`), or `false` if it became air.
    pub fn collapse_cell(&mut self, x: usize, y: usize) -> bool {
        self.break_cell(x, y, 1.0)
    }

    /// `Block.Collapse` with the chance that the next block follows.
    pub(super) fn break_cell(&mut self, x: usize, y: usize, chance: f32) -> bool {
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
        if raw == 18
            && let Some(drop) = SupplyDrop::from_crate_variant(variant)
        {
            self.spilled.push((at, drop));
        } else if raw == SMALL_CAGE {
            self.freed.push(at);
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
    pub(super) fn release_cell(&mut self, x: usize, y: usize) -> Rolled {
        let raw = self.cells[y][x];
        let push = self.push_of((x, y));
        let rolled = self.clear_cell(x, y);
        self.let_go((x, y), raw, push);
        rolled
    }

    /// The same of a wide crate.
    pub(super) fn release_crate(&mut self, index: usize) -> WideCrate {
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
    pub(super) fn clear_cell(&mut self, x: usize, y: usize) -> Rolled {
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
    pub(super) fn let_go(&mut self, (x, y): (usize, usize), raw: u8, push: f32) {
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
    pub(super) fn pull(&mut self, (x, y): (usize, usize), push: f32) {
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
    pub(super) fn remember(&mut self, cell: (usize, usize), raw: u8, chance: f32) {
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

    pub(super) fn shake(&mut self, x: i32, y: i32, seconds: f32) {
        if x < 0 || y < 0 || !is_loose(self.raw(x, y)) {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let wide = self.crate_at(x, y).map(|i| self.crates[i]);
        let cell = wide.map_or((x, y), |wide| (wide.col, wide.row));
        let is_held = match (wide, self.cells[y][x]) {
            (Some(wide), _) => {
                self.chained_crates.contains(&wide.doodad)
                    || wide
                        .cols()
                        .all(|col| is_barrel_supported(self, col, wide.row))
            }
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
    pub(super) fn crumble(&mut self, dt: f32) -> Vec<((usize, usize), u8)> {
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
            56 => 82,  // DesertEarth
            57 => 83,  // CityEarth
            58 => 84,  // SacredTemple
            59 => 85,  // CityBrick
            60 => 86,  // DesertBrick
            67 => 93,  // SacredBigBlock
            71 => 97,  // DesertRoof
            75 => 101, // DesertSand
            76 => 102, // Quicksand
            77 => 103, // OilPipe
            78 => 104, // CityRoad
            81 => 107, // DesertRoofRed
            83 => 109, // Sandbag
            84 => 112, // SacredTempleGold
            85 => 115, // Metal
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
            2 | 3 | VAULT | CITY_BRICK | 58 | 60 | 84 => 7,
            4 | 5 | TYRE | 40 | 61 | 83 => 12,
            6 | 39 | 63 | 64 | 65 => 16,
            7 => 3,
            8 | 67 => 18,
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
            PIPE | 77 => 49,
            HEAVY => 32,
            30 => 51,
            31 => 60,
            32 | 71 | 81 => 52,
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
            56 => 82,
            57 => 0,
            75 => 48,
            76 => 103,
            85 => 115,
            _ => 4,
        }
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        is_solid_gt(self.ground_type(x, y)) && !self.is_support(x, y)
            || self.tank_under(x, y).is_some()
            || self.caged.contains(&(x, y))
    }

    /// Whether cell `(x, y)` is solid terrain itself, ignoring dynamic `caged`
    /// overlays (cages, turrets, boss blocks).
    pub fn is_solid_cell_only(&self, x: i32, y: i32) -> bool {
        is_solid_gt(self.ground_type(x, y)) && !self.is_support(x, y)
    }

    /// What is solid in a cell and in the way of this box: all of the cell, or as much as
    /// the flesh in it has grown.
    pub(super) fn solid_part(
        &self,
        (x, y): (i32, i32),
        min: Vec2,
        max: Vec2,
    ) -> Option<(Vec2, Vec2)> {
        if self.is_solid(x, y) {
            return Some(cell_bounds(x, y));
        }
        let part = self.flesh.grown((x, y))?;
        let is_hit = part.min.cmplt(max).all() && part.max.cmpgt(min).all();
        is_hit.then_some((part.min, part.max))
    }

    pub(super) fn is_support(&self, x: i32, y: i32) -> bool {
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
    pub(super) fn hides_edge(&self, x: i32, y: i32) -> bool {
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

/// Returns whether a level contains alien enemies (`Map.hasAliens`, `CrateBlock.cs:179`).
pub fn level_has_aliens(level: &LevelData) -> bool {
    level.meta.theme == 5
        || level
            .doodads
            .iter()
            .any(|d| matches!(d.dtype, 22 | 35 | 44 | 58))
}

/// Exact `CrateBlock.CreatePickupable` supply-drop pool (`CrateBlock.cs:122-203`).
pub fn unlocked_supply_pool(
    level: &LevelData,
    progress: &crate::save::CampaignProgress,
    mode: crate::save::GameMode,
    in_campaign: bool,
) -> Vec<SupplyDrop> {
    use crate::world_map::progress::{is_pickup_unlocked, turn};

    let has_aliens = level_has_aliens(level);
    let ironbro = mode.is_ironbro();
    let mut pool = Vec::new();
    if !in_campaign {
        pool.push(SupplyDrop::Standard);
        if ironbro || is_pickup_unlocked(SupplyDrop::Airstrike.pickup_id(), progress) {
            pool.push(SupplyDrop::Airstrike);
        }
        if ironbro || is_pickup_unlocked(SupplyDrop::RemoteControlCar.pickup_id(), progress) {
            pool.push(SupplyDrop::RemoteControlCar);
        }
        if has_aliens && is_pickup_unlocked(SupplyDrop::AlienPheromones.pickup_id(), progress) {
            pool.push(SupplyDrop::AlienPheromones);
            pool.push(SupplyDrop::AlienPheromones);
        }
        if is_pickup_unlocked(SupplyDrop::MechDrop.pickup_id(), progress) {
            pool.push(SupplyDrop::MechDrop);
        }
        if is_pickup_unlocked(SupplyDrop::Steroids.pickup_id(), progress) {
            pool.push(SupplyDrop::Steroids);
        }
        if is_pickup_unlocked(SupplyDrop::TimeSlow.pickup_id(), progress) {
            pool.push(SupplyDrop::TimeSlow);
        }
    } else {
        let cur_turn = turn(progress);
        if ironbro || is_pickup_unlocked(SupplyDrop::Standard.pickup_id(), progress) {
            pool.push(SupplyDrop::Standard);
        }
        if ironbro || is_pickup_unlocked(SupplyDrop::Airstrike.pickup_id(), progress) {
            pool.push(SupplyDrop::Airstrike);
        }
        if ironbro || is_pickup_unlocked(SupplyDrop::RemoteControlCar.pickup_id(), progress) {
            pool.push(SupplyDrop::RemoteControlCar);
        }
        if has_aliens
            && ((cur_turn > 9 && ironbro)
                || is_pickup_unlocked(SupplyDrop::AlienPheromones.pickup_id(), progress))
        {
            pool.push(SupplyDrop::AlienPheromones);
            pool.push(SupplyDrop::AlienPheromones);
        }
        if (cur_turn > 8 && ironbro)
            || is_pickup_unlocked(SupplyDrop::MechDrop.pickup_id(), progress)
        {
            pool.push(SupplyDrop::MechDrop);
        }
        if is_pickup_unlocked(SupplyDrop::Steroids.pickup_id(), progress) {
            pool.push(SupplyDrop::Steroids);
        }
        if (cur_turn > 8 && ironbro)
            || is_pickup_unlocked(SupplyDrop::TimeSlow.pickup_id(), progress)
        {
            pool.push(SupplyDrop::TimeSlow);
        }
    }
    pool
}
