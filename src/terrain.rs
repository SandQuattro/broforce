//! Level 1 terrain grid, collision queries, and prefab-based rendering.
//!
//! Tile `(x, y)` is centred at world `(x * 16, y * 16)` and spans ±8 units,
//! matching `Map.GetCollumn(v) = floor((v + 8) / 16)` and `Map.PlaceDoodad`
//! (`col * 16, row * 16`). Earth rendering follows `DirtBlock.ShowForeground`.

use bevy::prelude::*;

use crate::assets::{L1Piece, L1TerrainSprites};
use crate::level::LevelData;
use crate::parallax::TILE;

pub const Z_TERRAIN: f32 = -100.0;
pub const Z_FOREGROUND_DOODADS: f32 = -101.0;

/// Raw `TerrainType` foreground grid with `y = 0` at the bottom.
#[derive(Resource, Debug, Clone)]
pub struct TerrainGrid {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Vec<u8>>,
    /// Raw background wall grid (`RAWBG`), same indexing as `cells`.
    pub back: Vec<Vec<u8>>,
}

impl TerrainGrid {
    pub fn from_level(level: &LevelData) -> Self {
        Self {
            width: level.width,
            height: level.height,
            cells: level.raw_terrain.clone(),
            back: level.raw_back.clone(),
        }
    }

    pub fn raw(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            0
        } else {
            self.cells[y as usize][x as usize]
        }
    }

    /// GroundType id for `(x, y)` (0 outside the map, like `MapData.GetGroundType`).
    pub fn ground_type(&self, x: i32, y: i32) -> u8 {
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
            4 => 12,
            6 => 16,
            7 => 3,
            8 => 18,
            9 => 8,
            16 => 26,
            18 => 33,
            21 => 42,
            43 => 69,
            _ => 4,
        }
    }

    pub fn back_raw(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            0
        } else {
            self.back[y as usize][x as usize]
        }
    }

    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        is_solid_gt(self.ground_type(x, y))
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

/// Clips an AABB against every solid cell it overlaps. `pos` is the moving AABB
/// bottom-centre and `half_size` its half extents (with `pos.y` as its bottom).
pub fn move_and_collide(
    grid: &TerrainGrid,
    mut pos: Vec2,
    half: Vec2,
    delta: Vec2,
) -> (Vec2, bool, bool) {
    let mut hit_x = false;
    let mut hit_y = false;

    // Horizontal sweep.
    pos.x += delta.x;
    if delta.x != 0.0 {
        let (min, max) = aabb(pos, half);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if grid.is_solid(tx, ty) {
                    let (cmin, cmax) = cell_bounds(tx, ty);
                    if delta.x > 0.0 {
                        pos.x = cmin.x - half.x;
                    } else {
                        pos.x = cmax.x + half.x;
                    }
                    hit_x = true;
                }
            }
        }
    }

    // Vertical sweep.
    pos.y += delta.y;
    if delta.y != 0.0 {
        let (min, max) = aabb(pos, half);
        let (tx0, tx1, ty0, ty1) = overlapping_cells(min, max);
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if grid.is_solid(tx, ty) {
                    let (cmin, cmax) = cell_bounds(tx, ty);
                    if delta.y > 0.0 {
                        pos.y = cmin.y - half.y * 2.0;
                    } else {
                        pos.y = cmax.y;
                    }
                    hit_y = true;
                }
            }
        }
    }

    (pos, hit_x, hit_y)
}

pub fn aabb(pos: Vec2, half: Vec2) -> (Vec2, Vec2) {
    (
        Vec2::new(pos.x - half.x, pos.y),
        Vec2::new(pos.x + half.x, pos.y + half.y * 2.0),
    )
}

pub fn overlapping_cells(min: Vec2, max: Vec2) -> (i32, i32, i32, i32) {
    (
        ((min.x + TILE * 0.5) / TILE).floor() as i32,
        ((max.x + TILE * 0.5) / TILE).floor() as i32,
        ((min.y + TILE * 0.5) / TILE).floor() as i32,
        ((max.y + TILE * 0.5) / TILE).floor() as i32,
    )
}

/// True if there is solid ground immediately under the feet at `pos`.
pub fn standing_on_solid(grid: &TerrainGrid, pos: Vec2, half_width: f32) -> bool {
    let probe = pos - Vec2::new(0.0, 0.5);
    let ty = ((probe.y + TILE * 0.5) / TILE).floor() as i32;
    let tx0 = ((probe.x - half_width + TILE * 0.5) / TILE).floor() as i32;
    let tx1 = ((probe.x + half_width + TILE * 0.5) / TILE).floor() as i32;
    (tx0..=tx1).any(|tx| grid.is_solid(tx, ty))
}

/// True if any solid cell overlaps the AABB `pos ± half` (bottom-origin AABB).
pub fn collides_solid(grid: &TerrainGrid, pos: Vec2, half: Vec2) -> bool {
    let (min, max) = aabb(pos, half);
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

fn pseudo_random(x: usize, y: usize, seed: u32) -> f32 {
    let value = ((x as i64 * y as i64).abs() % (seed as i64 + 1)) as f32;
    value / seed as f32
}

fn pick_variant(list: &[L1Piece], x: usize, y: usize, salt: u32) -> Option<L1Piece> {
    if list.is_empty() {
        return None;
    }
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    Some(list[(h as usize) % list.len()].clone())
}

fn spawn_piece(commands: &mut Commands, piece: &L1Piece, pos: Vec2, z: f32) {
    commands.spawn((
        Sprite {
            image: piece.image.clone(),
            custom_size: Some(piece.size),
            ..default()
        },
        Transform::from_xyz(pos.x + piece.center.x, pos.y + piece.center.y, z),
    ));
}

fn spawn_piece_tinted(commands: &mut Commands, piece: &L1Piece, pos: Vec2, z: f32, color: Color) {
    commands.spawn((
        Sprite {
            image: piece.image.clone(),
            custom_size: Some(piece.size),
            color,
            ..default()
        },
        Transform::from_xyz(pos.x + piece.center.x, pos.y + piece.center.y, z),
    ));
}

fn spawn_earth_tile(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    grid: &TerrainGrid,
    x: usize,
    y: usize,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    let gt = grid.ground_type(ix, iy);
    let g_above = grid.ground_type(ix, iy + 1);
    let solid_above = is_solid_gt(g_above);
    let solid_below = is_solid_gt(grid.ground_type(ix, iy - 1));
    let solid_left = is_solid_gt(grid.ground_type(ix - 1, iy));
    let solid_right = is_solid_gt(grid.ground_type(ix + 1, iy));

    if !solid_above {
        if let Some(p) = pick_variant(&art.dirt_top_edges_open, x, y, 11) {
            spawn_piece(commands, &p, cell, Z_TERRAIN + 0.12);
        }
        if !solid_right && let Some(p) = pick_variant(&art.dirt_right_edges_open, x, y, 12) {
            spawn_piece(commands, &p, cell, Z_TERRAIN + 0.10);
        }
        if !solid_left && let Some(p) = pick_variant(&art.dirt_left_edges_open, x, y, 13) {
            spawn_piece(commands, &p, cell, Z_TERRAIN + 0.10);
        }
        if pseudo_random(x, y, 87) > 0.7 && !art.dirt_top_decorations.is_empty() {
            let use_large = g_above == gt
                && pseudo_random(x, y, 73) > 0.5
                && !art.dirt_top_decorations_large.is_empty();
            let list = if use_large {
                &art.dirt_top_decorations_large
            } else {
                &art.dirt_top_decorations
            };
            if let Some(p) = pick_variant(list, x, y, 14) {
                spawn_piece(commands, &p, cell, Z_TERRAIN + 0.11);
            }
        }
    }
    if !solid_below
        && pseudo_random(x, y, 61) > 0.6
        && let Some(p) = pick_variant(&art.dirt_bottom_decorations, x, y, 15)
    {
        spawn_piece(commands, &p, cell, Z_TERRAIN + 0.05);
    }
    let centre = if !solid_above {
        pick_variant(&art.dirt_solid_shallows, x, y, 21)
            .or_else(|| pick_variant(&art.dirt_solid_deeps, x, y, 23))
    } else if pseudo_random(x, y, 92) > 0.93 {
        pick_variant(&art.dirt_solid_deep_decorations, x, y, 22)
            .or_else(|| pick_variant(&art.dirt_solid_deeps, x, y, 23))
    } else {
        pick_variant(&art.dirt_solid_deeps, x, y, 23)
    };
    if let Some(p) = centre {
        spawn_piece(commands, &p, cell, Z_TERRAIN);
    }
}

pub fn spawn_terrain(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    for y in 0..grid.height {
        for x in 0..grid.width {
            let raw = grid.raw(x as i32, y as i32);
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            if raw == 0 {
                let back = grid.back_raw(x as i32, y as i32);
                if back != 0
                    && let Some(p) = pick_variant(&art.dirt_solid_deeps, x, y, 37)
                {
                    spawn_piece_tinted(
                        commands,
                        &p,
                        cell,
                        Z_TERRAIN - 2.0,
                        Color::srgb(0.62, 0.58, 0.52),
                    );
                }
                continue;
            }
            match raw {
                1 => spawn_earth_tile(commands, art, grid, x, y),
                // Stone/wood/cave blocks use earth centre pieces as a
                // temporary placeholder until their prefabs are extracted in
                // the tile-destruction step.
                2 | 8 | 16 | 18 | 21 | 43 => {
                    if let Some(p) = pick_variant(&art.dirt_solid_deeps, x, y, 31) {
                        spawn_piece(commands, &p, cell, Z_TERRAIN);
                    }
                }
                4 => {
                    if let Some(bridge) = &art.bridge {
                        spawn_piece(commands, bridge, cell, Z_TERRAIN + 0.02);
                    }
                }
                6 if !art.ladders.is_empty() => {
                    let idx = (x * y) % art.ladders.len();
                    spawn_piece(commands, &art.ladders[idx], cell, Z_TERRAIN);
                }
                _ => {}
            }
        }
    }

    // Foreground doodads (trees, bushes, crates, ...) placed by Map.PlaceDoodad.
    for d in &level.doodads {
        let (list, z) = match d.dtype {
            14 => (&art.trees, Z_FOREGROUND_DOODADS - 0.6),
            13 => (&art.tree_bushes, Z_FOREGROUND_DOODADS - 0.5),
            11 => (&art.outdoor_doodads, Z_FOREGROUND_DOODADS - 0.5),
            12 => (&art.indoor_doodads, Z_FOREGROUND_DOODADS - 0.5),
            46 => (&art.crate_doodads, Z_FOREGROUND_DOODADS - 0.5),
            40 => (&art.pure_evil_decor, Z_FOREGROUND_DOODADS - 0.5),
            28 => (&art.scaffolding_background, Z_FOREGROUND_DOODADS - 0.7),
            _ => continue,
        };
        if list.is_empty() {
            continue;
        }
        let piece = &list[d.variant_index(list.len())];
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        spawn_piece(commands, piece, pos, z);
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
        };
        grid.cells[0][1] = 1;
        // Fall from above the floor cell (center y=0, top y=8).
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
}
