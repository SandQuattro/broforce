//! Burning blocks (`Block.SetAlight_Local`, `Block.Burn`, `Block.ForceBurn`, and
//! `Block.RunBurnLogic`) backed by [`platformer_core::fire`]. Wood, roofs, tyres,
//! and fuel catch fire and pass it on. Earth and stone burn only by force, which
//! does them no harm.

use std::collections::BTreeSet;

use bevy::prelude::*;
use platformer_core::fire::{
    BlockFire, FireCell as Cell, FireConfig, FireGrid, cardinal_blocks_beside, radial_ray_blocks,
};

use crate::doodads::{GROUND_FIRE, GROUND_FIRE_RATE};
use crate::eggs::ACID_EGG;
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::level::BiomeTheme;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::player::bros::damage_single_cell;
use crate::terrain::{
    SMALL_CAGE, TYRE, TerrainGrid, TerrainHealth, barrel_variant_at, cells_in_circle,
};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

const FIRE_CFG: FireConfig = FireConfig {
    lit_time: 4.0,
    caught_time: 8.0,
    spread_at: 1.0,
    spread_pause: 3.0,
    flame_rate: 0.05,
    units_rate: GROUND_FIRE_RATE,
};
/// From the middle of a cell to the blocks at its sides.
const BESIDE: f32 = 9.0;

/// The blocks that burn, and those that have burned.
pub type BlockFires = FireGrid;

/// What sets blocks alight, once, besides a [`crate::doodads::Blaze`].
#[derive(Component, Clone, Copy, Debug)]
pub enum Ignition {
    /// `MapController.BurnGround_Local`: rays of this length to all sides burn by force.
    Rays(f32),
    /// `Map.BurnLargeObjects`: so much damage by fire.
    Lick(i32),
    /// `Map.BurnBlocksAround` with 1 point.
    Beside { is_forced: bool },
    /// `Map.BurnDamageBlock`: so much damage by fire, and by force.
    Block(i32),
}

impl Ignition {
    pub fn at(self, place: Vec2) -> (Self, Transform) {
        (self, Transform::from_translation(place.extend(0.0)))
    }
}

/// `flamable` of the prefabs in the theme.
fn is_flammable(grid: &TerrainGrid, (x, y): Cell) -> bool {
    match grid.cells[y][x] {
        17 | 18 | TYRE | 20 | SMALL_CAGE => true,
        16 => barrel_variant_at(grid, x, y) != 0,
        4 => grid.theme != BiomeTheme::City,
        5 | 32 => grid.theme != BiomeTheme::Forest,
        _ => false,
    }
}

/// The fire of a block.
fn fire_in(grid: &mut TerrainGrid, (x, y): Cell) -> &mut BlockFire {
    let raw = grid.cells[y][x];
    grid.fires.fire_in((x, y), raw)
}

/// `setGroundAlight` of `Map.BurnUnitsAround_Local`, and `SetAlight_Local`.
pub fn light_blocks(grid: &mut TerrainGrid, at: Vec2, radius: f32) {
    for cell in cells_in_circle(grid, at, radius) {
        // `AlienEggExplosive.SetAlight_Local` & `DoodadCrate.fullOfExplosiveAmmunition`.
        if grid.cells[cell.1][cell.0] == ACID_EGG {
            grid.light_barrel(cell.0, cell.1);
        }
        if let Some(ci) = grid.crate_at(cell.0, cell.1)
            && grid.crates[ci].is_explosive()
        {
            let doodad = grid.crates[ci].doodad;
            grid.ignite_explosive_crate(doodad);
        }
        let block = grid.whole_block(cell);
        if !is_flammable(grid, block) {
            continue;
        }
        let raw = grid.cells[block.1][block.0];
        grid.fires.light_initial(block, raw, FIRE_CFG.lit_time);
    }
}

/// `Block.Damage` by `DamageType.Fire`: what can burn catches fire instead of taking the
/// `damage`. Returns how much is left to be done to the block now.
pub fn kindle(grid: &mut TerrainGrid, health: &TerrainHealth, cell: Cell, damage: i32) -> i32 {
    let block = grid.whole_block(cell);
    if is_flammable(grid, block) {
        burn(grid, health, block, damage)
    } else {
        damage
    }
}

/// `Block.RunBurnLogic`.
pub fn burn_blocks(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    new: Query<(Entity, &Ignition, &Transform)>,
    mut rng: Local<u32>,
) {
    if grid.fires.is_empty() && new.is_empty() {
        return;
    }
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, &ignition, place) in &new {
        commands.entity(entity).try_despawn();
        let at = place.translation.truncate();
        ignite(&mut grid, &mut fb, ignition, at, &mut rng);
    }
    let TerrainGrid { fires, cells, .. } = &mut *grid;
    fires.retain_matching(|(x, y)| cells[y][x]);
    for block in fires.active_cells() {
        let fire = fire_in(&mut grid, block);
        // The blocks around may have broken it in this frame.
        if fire.left <= 0.0 {
            continue;
        }
        let tick = fire.tick(dt, &FIRE_CFG);
        if tick.extinguished {
            if is_flammable(&grid, block) {
                singe(&mut grid, &mut fb, block);
            }
            continue;
        }
        let top = |(x, y): Cell| Vec2::new(x as f32, y as f32 + 0.5) * TILE;
        if tick.burns_units {
            commands.spawn(GROUND_FIRE.at(top(block)));
        }
        if tick.shows_flame {
            for cell in cells_of(&grid, block) {
                let mut any = |reach: f32| (next_unit(&mut rng) * 2.0 - 1.0) * reach;
                let pos = top(cell) + Vec2::new(any(6.0), any(9.0));
                emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
            }
        }
        if tick.spreads {
            pass_on(&mut grid, &mut fb, block);
            let health = fb.terrain_hp.as_deref();
            let point = health.map_or(0, |health| burn_point(&grid, health, block));
            let fire = fire_in(&mut grid, block);
            if fire.damage > point - 2 {
                fire.left = 0.0;
                singe(&mut grid, &mut fb, block);
            }
        }
    }
}

/// `Block.DamageInternal(burnDamage)`.
fn singe(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    let damage = fire_in(grid, block).damage;
    wear(grid, fb, block, damage);
}

fn wear(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, (x, y): Cell, damage: i32) {
    if damage > 0 {
        let middle = Vec2::new(x as f32, y as f32) * TILE;
        damage_single_cell(grid, fb, x, y, middle, damage);
    }
}

/// `BurnCollapsePoint`.
fn burn_point(grid: &TerrainGrid, health: &TerrainHealth, (x, y): Cell) -> i32 {
    let is_bridge = matches!(grid.cells[y][x], 4 | 5);
    grid.strength(health, (x, y)) * if is_bridge { 5 } else { 3 }
}

fn cells_of(grid: &TerrainGrid, (x, y): Cell) -> Vec<Cell> {
    match grid.crate_at(x, y) {
        Some(i) => grid.crates[i].cells().collect(),
        None => vec![(x, y)],
    }
}

fn block_at(grid: &TerrainGrid, at: Vec2) -> Option<Cell> {
    let (x, y) = (cell_of(at.x), cell_of(at.y));
    grid.is_solid(x, y)
        .then(|| grid.whole_block((x as usize, y as usize)))
}

/// `BurnSurroundingBlocks` + `Map.DamageDoodads` for adjacent static decorations.
fn pass_on(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    for (x, y) in cells_of(grid, block) {
        let center = Vec2::new(x as f32, y as f32) * TILE;
        crate::player::bros::blow_doodads(fb, center);
        for near in blocks_beside(grid, center) {
            if let Some(ci) = grid.crate_at(near.0, near.1)
                && grid.crates[ci].is_explosive()
            {
                let doodad = grid.crates[ci].doodad;
                grid.ignite_explosive_crate(doodad);
            }
            catch_fire(grid, fb, near);
        }
    }
}

fn ignite(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    ignition: Ignition,
    at: Vec2,
    rng: &mut u32,
) {
    match ignition {
        Ignition::Rays(range) => {
            let middle = (at / TILE).round() * TILE;
            for block in radial_ray_blocks(middle, range, 24, |p| block_at(grid, p)) {
                force_burn(grid, fb, block, rng);
            }
        }
        Ignition::Lick(damage) => {
            for block in blocks_around(grid, at, 7.0) {
                scorch(grid, fb, block, damage);
            }
        }
        Ignition::Beside { is_forced } => {
            for block in blocks_beside(grid, at) {
                if is_forced {
                    force_burn(grid, fb, block, rng);
                } else {
                    catch_fire(grid, fb, block);
                }
            }
        }
        Ignition::Block(damage) => {
            for block in blocks_around(grid, at, 6.0) {
                scorch(grid, fb, block, damage);
                force_burn(grid, fb, block, rng);
            }
        }
    }
}

fn blocks_beside(grid: &TerrainGrid, middle: Vec2) -> BTreeSet<Cell> {
    cardinal_blocks_beside(middle, BESIDE, |p| block_at(grid, p))
}

fn blocks_around(grid: &TerrainGrid, at: Vec2, reach: f32) -> BTreeSet<Cell> {
    let cells = cells_in_circle(grid, at, reach).into_iter();
    cells.map(|cell| grid.whole_block(cell)).collect()
}

/// `Block.Damage` by `DamageType.Fire`.
fn scorch(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell, damage: i32) {
    let Some(health) = fb.terrain_hp.as_deref() else {
        return;
    };
    let left = kindle(grid, health, block, damage);
    wear(grid, fb, block, left);
}

/// `Block.Burn`, which does nothing to earth and stone.
fn catch_fire(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    let Some(health) = fb.terrain_hp.as_deref() else {
        return;
    };
    let left = burn(grid, health, block, 1);
    wear(grid, fb, block, left);
}

/// `Block.Burn` and `BarrelBlock.Burn`. Returns the damage to be done now.
fn burn(grid: &mut TerrainGrid, health: &TerrainHealth, block: Cell, damage: i32) -> i32 {
    if grid.relight_barrel(block) || grid.light_barrel(block.0, block.1) {
        return 0;
    }
    if !is_flammable(grid, block) {
        return 0;
    }
    let point = burn_point(grid, health, block);
    let raw = grid.cells[block.1][block.0];
    grid.fires
        .apply_burn(block, raw, damage, FIRE_CFG.caught_time, point)
}

/// `Block.ForceBurn` and `BarrelBlock.ForceBurn`.
fn force_burn(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell, rng: &mut u32) {
    let Some(health) = fb.terrain_hp.as_deref() else {
        return;
    };
    if grid.cells[block.1][block.0] == 0 || grid.relight_barrel(block) {
        return;
    }
    let point = burn_point(grid, health, block);
    let raw = grid.cells[block.1][block.0];
    let left = grid
        .fires
        .apply_force_burn(block, raw, 6.0 + next_unit(rng) * 4.0, point);
    wear(grid, fb, block, left);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{Doodad, LevelData, LevelMeta};

    #[test]
    fn fire_ignites_explosive_ammo_crate() {
        let mut raw_terrain = vec![vec![0u8; 10]; 6];
        raw_terrain[0].fill(1);
        let level = LevelData {
            width: 10,
            height: 6,
            meta: LevelMeta {
                theme: 1, // City -> variation 5 is EXPLOSIVE_CRATE
                ..Default::default()
            },
            raw_back: vec![vec![0u8; 10]; 6],
            raw_terrain,
            doodads: vec![Doodad {
                dtype: 46, // Crate
                variation: 5,
                x: 4,
                y: 1,
            }],
            ..Default::default()
        };
        let mut grid = TerrainGrid::from_level(&level);
        assert!(grid.cooking_crates.is_empty());
        light_blocks(&mut grid, Vec2::new(4.0 * TILE, 1.0 * TILE), 20.0);
        assert!(
            !grid.cooking_crates.is_empty(),
            "fire near an explosive ammo crate must start its cook-off"
        );
    }
}
