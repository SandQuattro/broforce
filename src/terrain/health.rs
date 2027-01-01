//! Block durability, cell damage, explosive fuses, and radial ground blasts.

use std::collections::{BTreeSet, HashSet};

use bevy::prelude::*;

use super::*;
use crate::alien_earth::{ALIEN_EARTH, Wound};
use crate::alien_flesh::ALIEN_FLESH;
use crate::big_blocks::STATUE;
use crate::block_fires::kindle;
use crate::eggs;
use crate::mouth_pipes::{self, MOUTH_PIPE};
use crate::roofs::is_roof;
use crate::skulls::SKULLS;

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
pub(super) fn block_health(raw: u8, is_city: bool) -> i32 {
    match raw {
        2 if is_city => 8,
        4 if is_city => 10,
        21 if is_city => 9,
        12 | 20 | 30 => 1 - collapse_point(raw),
        31 | 71 => 3 - collapse_point(raw),
        32 | 81 => 5 - collapse_point(raw),
        SANDBAG => SANDBAG_SHOTS,
        1..=5 | 14 | 36 | 40 | 43 | 45 | 47 | 50 | 52 | 56..=58 | 60 | 75 | 76 | 84 => 5,
        8 | 34 | 67 | 78 => 9,
        16 | 17 | 37 => 1,
        18 | 44 | 53 => 2,
        TYRE | 61 => 10,
        21 | 46 | 48 => 12,
        MOUTH_PIPE | 26 | 42 | 59 | 77 => 8,
        28 => 3,
        85 => 15,
        _ => 0,
    }
}

/// `health` 4 and `collapseHealthPoint` -1, in halves: only every second shot or
/// strike at a sandbag takes 1.
const SANDBAG_SHOTS: i32 = 10;

/// `collapseHealthPoint`: these start to fall long before they break.
pub(super) fn collapse_point(raw: u8) -> i32 {
    match raw {
        12 | 20 => -15,
        30 => -5,
        31 | 71 | 81 => -1,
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
pub(super) const BROKEN: u8 = 0x80;
pub const PIPE: u8 = 28;
/// `PipeBlock.explodeDelayTime`.
const PIPE_FUSE: f32 = 0.11;
pub(super) const VAULT: u8 = 50;
pub(super) const CITY_BRICK: u8 = 59;
/// The earth of the jungle behind a block of Hell.
pub(super) const BROKEN_EARTH: u8 = BROKEN | 1;
pub(super) const BROKEN_HELL_BRICK: u8 = BROKEN | 2;
/// `BackgroundStoneDoodads`: windows in the back wall.
pub(super) const WINDOWS: u8 = 29;

/// Background wall type left behind when a foreground terrain block collapses
/// (`Block.SetCollapsedVisuals` -> `DirtBlock.ShowBrokenBackground`), matching
/// each prefab's `backgroundPrefabs` (`DirtBlockBackgroundPrefabs` = 7,
/// `BrickBlockBackgroundPrefabs` = 9; bridges, wood, and barrels leave air).
pub(super) fn collapsed_back_raw(raw: u8, is_city: bool, is_hell: bool) -> u8 {
    match raw {
        1 | 21 | STATUE | SKULLS | 48 if is_hell => BROKEN_EARTH,
        2 if is_hell => BROKEN_HELL_BRICK,
        1 | 21 | STATUE | 43..=48 | 57 | 78 => 7, // Earth / HellEarth / CityEarth / CaveRock -> dark earth background
        56 | 75 | 76 => 66, // DesertEarth / DesertSand / Quicksand -> desert earth background
        2 if is_city => BROKEN | CITY_BRICK,
        3 | PIPE | MOUTH_PIPE | VAULT | CITY_BRICK | 58 | 60 | 77 | 84 | 85 => BROKEN | raw,
        2 | 8 => 9, // Brick / BrickBlockBig -> dark brick background
        67 => 68,   // SacredBigBlock -> desert brick background
        ALIEN_EARTH | 36 | 37 | 52 => 41, // AlienEarth / AlienFlesh -> alien hive background
        _ => 0,     // Bridges, wood, barrels, ladders, eggs -> empty
    }
}

pub(crate) fn promote_collapsed_background(grid: &mut TerrainGrid, x: usize, y: usize, raw: u8) {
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
pub(super) fn explosive_fuse(raw: u8, variant: usize) -> Option<f32> {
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
