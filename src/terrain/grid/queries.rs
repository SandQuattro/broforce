//! Read-only terrain cell, solid/ladder/wall collision, and autotile compatibility
//! queries on [`TerrainGrid`].

use bevy::prelude::*;

use super::super::collapse::is_bridge;
use super::super::collision::is_solid_gt;
use super::super::health::{block_health, collapse_point};
use super::super::*;
use super::TerrainGrid;
use crate::assets::terrain_compat::is_terrain_compatible;
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::TILE;

impl TerrainGrid {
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
    pub(in crate::terrain) fn solid_part(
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

    pub(in crate::terrain) fn is_support(&self, x: i32, y: i32) -> bool {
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
    pub(in crate::terrain) fn hides_edge(&self, x: i32, y: i32) -> bool {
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
