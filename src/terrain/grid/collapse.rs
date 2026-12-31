//! Cell breaking, burning, shaking, crumbling, and bridge support propagation on [`TerrainGrid`].

use std::collections::btree_map::Entry;

use bevy::prelude::*;

use super::super::collapse::{
    Broken, COLLAPSE_DELAY, FALL_PUSH, Follows, PUSH_KEPT, PUSH_LOOSE, PUSH_WIDE, follows,
    is_bridge,
};
use super::super::health::promote_collapsed_background;
use super::super::*;
use super::TerrainGrid;
use crate::ammo_box::SupplyDrop;
use crate::big_blocks::{BIG_BRICK, STATUE};
use crate::parallax::TILE;
use crate::roofs::{BOARDS, HUT, is_roof, shake_time};
use crate::skulls::SKULLS;
use crate::vfx::next_unit;

impl TerrainGrid {
    /// Collapses foreground cell `(x, y)`. Returns `true` if `replaceOnCollapse`
    /// turned it into indestructible `Steel` (`13`), or `false` if it became air.
    pub fn collapse_cell(&mut self, x: usize, y: usize) -> bool {
        self.break_cell(x, y, 1.0)
    }

    /// `Block.Collapse` with the chance that the next block follows.
    pub(in crate::terrain) fn break_cell(&mut self, x: usize, y: usize, chance: f32) -> bool {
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
    pub(in crate::terrain) fn release_cell(&mut self, x: usize, y: usize) -> Rolled {
        let raw = self.cells[y][x];
        let push = self.push_of((x, y));
        let rolled = self.clear_cell(x, y);
        self.let_go((x, y), raw, push);
        rolled
    }

    /// The same of a wide crate.
    pub(in crate::terrain) fn release_crate(&mut self, index: usize) -> WideCrate {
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
    pub(in crate::terrain) fn clear_cell(&mut self, x: usize, y: usize) -> Rolled {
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
    pub(in crate::terrain) fn let_go(&mut self, (x, y): (usize, usize), raw: u8, push: f32) {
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
    pub(in crate::terrain) fn pull(&mut self, (x, y): (usize, usize), push: f32) {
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
    pub(in crate::terrain) fn remember(&mut self, cell: (usize, usize), raw: u8, chance: f32) {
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

    pub(in crate::terrain) fn shake(&mut self, x: i32, y: i32, seconds: f32) {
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
    pub(in crate::terrain) fn crumble(&mut self, dt: f32) -> Vec<((usize, usize), u8)> {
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
}
