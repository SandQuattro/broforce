//! Burning blocks (`Block.SetAlight_Local`, `Block.Burn`, and `Block.RunBurnLogic`).
//! Wood, roofs, tyres, and fuel catch fire and pass it on. Earth and stone do not.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::doodads::{GROUND_FIRE, GROUND_FIRE_RATE};
use crate::flame_worm::enemy_step;
use crate::level::BiomeTheme;
use crate::parallax::TILE;
use crate::player::PlayerFeedback;
use crate::player::bros::damage_single_cell;
use crate::terrain::{SMALL_CAGE, TYRE, TerrainGrid, barrel_variant_at, cells_in_circle};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

/// `burnTime` of a block that a blast sets alight, and of one that burning blocks do.
const LIT_TIME: f32 = 4.0;
const CAUGHT_TIME: f32 = 8.0;
/// `burnCounter`: when the flames reach the blocks around for the first time, and how
/// long until the next one.
const SPREAD_AT: f32 = 1.0;
const SPREAD_PAUSE: f32 = 3.0;
const FLAME_RATE: f32 = 0.05;

type Cell = (usize, usize);

/// The blocks that burn, and those that have burned.
#[derive(Debug, Clone, Default)]
pub struct BlockFires(BTreeMap<Cell, Fire>);

#[derive(Debug, Clone, Default)]
struct Fire {
    /// The block that burns: another one may fall into its cell.
    raw: u8,
    /// `burnTime`.
    left: f32,
    /// `burnDamage`.
    damage: i32,
    /// `burnUnitsCounter`, `burnCounter`, and `flameCounter`.
    units_clock: f32,
    spread_clock: f32,
    flame_clock: f32,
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

/// The fire of a flammable block.
fn fire_in(grid: &mut TerrainGrid, (x, y): Cell) -> &mut Fire {
    let raw = grid.cells[y][x];
    let fires = &mut grid.fires.0;
    fires
        .entry((x, y))
        .or_insert_with(|| Fire { raw, ..default() })
}

/// `setGroundAlight` of `Map.BurnUnitsAround_Local`, and `SetAlight_Local`.
pub fn light_blocks(grid: &mut TerrainGrid, at: Vec2, radius: f32) {
    for cell in cells_in_circle(grid, at, radius) {
        let block = grid.whole_block(cell);
        if !is_flammable(grid, block) {
            continue;
        }
        let fire = fire_in(grid, block);
        if fire.damage == 0 {
            (fire.left, fire.damage) = (LIT_TIME, 1);
        }
    }
}

/// `Block.RunBurnLogic`.
pub fn burn_blocks(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
) {
    if grid.fires.0.is_empty() {
        return;
    }
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let TerrainGrid { fires, cells, .. } = &mut *grid;
    fires.0.retain(|&(x, y), fire| cells[y][x] == fire.raw);
    let burning = fires.0.iter().filter(|(_, fire)| fire.left > 0.0);
    let burning: Vec<Cell> = burning.map(|(&cell, _)| cell).collect();
    for block in burning {
        let fire = fire_in(&mut grid, block);
        // The blocks around may have broken it in this frame.
        if fire.left <= 0.0 {
            continue;
        }
        fire.left -= dt;
        if fire.left <= 0.0 {
            singe(&mut grid, &mut fb, block);
            continue;
        }
        fire.units_clock += dt;
        fire.spread_clock += dt;
        fire.flame_clock += dt;
        let burns_units = fire.units_clock > GROUND_FIRE_RATE;
        if burns_units {
            fire.units_clock -= GROUND_FIRE_RATE;
        }
        let shows_flame = fire.flame_clock > FLAME_RATE;
        if shows_flame {
            fire.flame_clock -= FLAME_RATE;
        }
        let spreads = fire.spread_clock > SPREAD_AT;
        if spreads {
            fire.spread_clock -= SPREAD_PAUSE;
        }
        let top = |(x, y): Cell| Vec2::new(x as f32, y as f32 + 0.5) * TILE;
        if burns_units {
            commands.spawn(GROUND_FIRE.at(top(block)));
        }
        if shows_flame {
            for cell in cells_of(&grid, block) {
                let mut any = |reach: f32| (next_unit(&mut rng) * 2.0 - 1.0) * reach;
                let pos = top(cell) + Vec2::new(any(6.0), any(9.0));
                emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
            }
        }
        if spreads {
            pass_on(&mut grid, &mut fb, block);
            if fire_in(&mut grid, block).damage > burn_point(&grid, &fb, block) - 2 {
                break_down(&mut grid, &mut fb, block);
            }
        }
    }
}

/// `Block.DamageInternal(burnDamage)`.
fn singe(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, (x, y): Cell) {
    let damage = fire_in(grid, (x, y)).damage;
    let middle = Vec2::new(x as f32, y as f32) * TILE;
    damage_single_cell(grid, fb, x, y, middle, damage);
}

fn break_down(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    fire_in(grid, block).left = 0.0;
    singe(grid, fb, block);
}

/// `BurnCollapsePoint`.
fn burn_point(grid: &TerrainGrid, fb: &PlayerFeedback, (x, y): Cell) -> i32 {
    let health = fb.terrain_hp.as_deref();
    let left = health.map_or(0, |health| grid.strength(health, (x, y)));
    let is_bridge = matches!(grid.cells[y][x], 4 | 5);
    left * if is_bridge { 5 } else { 3 }
}

fn cells_of(grid: &TerrainGrid, (x, y): Cell) -> Vec<Cell> {
    match grid.crate_at(x, y) {
        Some(i) => grid.crates[i].cells().collect(),
        None => vec![(x, y)],
    }
}

/// `BurnSurroundingBlocks`.
fn pass_on(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    for (x, y) in cells_of(grid, block) {
        for (dx, dy) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
            let cell = (x as i32 + dx, y as i32 + dy);
            if grid.raw(cell.0, cell.1) == 0 {
                continue;
            }
            let near = grid.whole_block((cell.0 as usize, cell.1 as usize));
            if near != block {
                catch_fire(grid, fb, near);
            }
        }
    }
}

/// `Block.Burn` and `BarrelBlock.Burn`.
fn catch_fire(grid: &mut TerrainGrid, fb: &mut PlayerFeedback, block: Cell) {
    if grid.light_barrel(block.0, block.1) || !is_flammable(grid, block) {
        return;
    }
    let fire = fire_in(grid, block);
    fire.left = CAUGHT_TIME;
    fire.damage += 1;
    if fire.damage > burn_point(grid, fb, block) {
        break_down(grid, fb, block);
    }
}
