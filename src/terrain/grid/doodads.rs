//! Barrels, supply/ammo crates, flex prizes, cages, and wide crates stored on [`TerrainGrid`].

use bevy::prelude::*;

use super::super::collapse::is_bridge;
use super::super::crates::SMALL_CRATE;
use super::super::health::explosive_fuse;
use super::super::*;
use super::TerrainGrid;
use crate::ammo_box::SupplyDrop;
use crate::level::LevelData;
use crate::parallax::TILE;

impl TerrainGrid {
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

    pub(in crate::terrain) fn cage_at(&self, x: usize, y: usize) -> Option<usize> {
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

    pub(in crate::terrain) fn damage_crate(
        &mut self,
        index: usize,
        damage: i32,
    ) -> CellDamageResult {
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
