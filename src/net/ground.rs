//! The ground around a hero: as much of the level as his player at another machine must
//! know to move him before the host answers.

use bevy::prelude::*;
use platformer_core::net::{WireReader, WireWriter};

use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

/// Cells to each side: farther than anybody falls until the next answer.
const REACH: i32 = 8;
const SIDE: usize = 2 * REACH as usize + 1;
const CELLS: usize = SIDE * SIDE;
/// Each cell takes two bits.
const BYTES: usize = CELLS.div_ceil(4);

/// Nobody has a level as large as that.
const MOST_CELLS: usize = 1 << 20;

/// What a cell is for the feet.
const AIR: u8 = 0;
const LADDER: u8 = 1;
const SOLID: u8 = 2;
/// The stored blocks that stand for them: steel always stays what it is.
const BLOCKS: [u8; 3] = [0, 6, 13];

#[derive(Debug, Clone, PartialEq)]
pub struct Ground {
    /// The width and the height of the level, and its first column.
    size: [u16; 3],
    /// The lower left cell.
    corner: [i16; 2],
    cells: [u8; BYTES],
}

impl Ground {
    pub fn around(grid: &TerrainGrid, feet: Vec2) -> Self {
        let middle = (feet / TILE).round().as_ivec2();
        let corner = middle - REACH;
        let mut cells = [0; BYTES];
        for i in 0..CELLS {
            let (x, y) = cell(corner, i);
            let kind = if grid.is_solid(x, y) {
                SOLID
            } else if grid.is_ladder(x, y) {
                LADDER
            } else {
                AIR
            };
            cells[i / 4] |= kind << (i % 4 * 2);
        }
        Self {
            size: [grid.width, grid.height, grid.first_col].map(|cells| cells as u16),
            corner: corner.to_array().map(|cell| cell as i16),
            cells,
        }
    }

    /// Puts these cells into the grid of the client.
    pub fn lay(&self, grid: &mut TerrainGrid) {
        let [width, height, first_col] = self.size.map(usize::from);
        if (grid.width, grid.height) != (width, height) {
            *grid = TerrainGrid {
                width,
                height,
                cells: vec![vec![0; width]; height],
                back: vec![vec![0; width]; height],
                ..default()
            };
        }
        grid.first_col = first_col;
        let corner = IVec2::from_array(self.corner.map(i32::from));
        for i in 0..CELLS {
            let (x, y) = cell(corner, i);
            let row = usize::try_from(y).ok().and_then(|y| grid.cells.get_mut(y));
            let place = row.and_then(|row| row.get_mut(usize::try_from(x).ok()?));
            let kind = self.cells[i / 4] >> (i % 4 * 2) & 3;
            if let (Some(place), Some(&block)) = (place, BLOCKS.get(usize::from(kind))) {
                *place = block;
            }
        }
    }

    pub fn write(&self, out: &mut WireWriter) {
        for cells in self.size {
            out.write_u16(cells);
        }
        for cell in self.corner {
            out.write_i16(cell);
        }
        out.write_raw(&self.cells);
    }

    pub fn read(from: &mut WireReader) -> Option<Self> {
        let size = [from.read_u16()?, from.read_u16()?, from.read_u16()?];
        if usize::from(size[0]) * usize::from(size[1]) > MOST_CELLS {
            return None;
        }
        let corner = [from.read_i16()?, from.read_i16()?];
        let mut cells = [0; BYTES];
        for cell in &mut cells {
            *cell = from.read_u8()?;
        }
        Some(Self {
            size,
            corner,
            cells,
        })
    }
}

fn cell(corner: IVec2, i: usize) -> (i32, i32) {
    let (x, y) = (i % SIDE, i / SIDE);
    (corner.x + x as i32, corner.y + y as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::local_assets_dir;
    use crate::level::{CampaignKind, load_campaign_level};

    /// The client is told everything that the feet of a hero meet.
    #[test]
    fn the_client_gets_the_ground_around_his_hero() {
        let level = load_campaign_level(&local_assets_dir(), CampaignKind::WorldMap, 0);
        let host = TerrainGrid::load(&level);
        let mut client = TerrainGrid::default();
        let mut ladders = 0;
        let steps = |cells: usize| (0..cells as i32).step_by(SIDE);
        for middle in steps(host.height + SIDE)
            .flat_map(|y| steps(host.width + SIDE).map(move |x| IVec2::new(x, y)))
        {
            let ground = Ground::around(&host, middle.as_vec2() * TILE);
            let mut bytes = WireWriter::new();
            ground.write(&mut bytes);
            let bytes = bytes.into_bytes();
            let arrived = Ground::read(&mut WireReader::new(&bytes));
            assert_eq!(arrived.as_ref(), Some(&ground));
            ground.lay(&mut client);
        }
        for (x, y) in
            (0..host.height as i32).flat_map(|y| (0..host.width as i32).map(move |x| (x, y)))
        {
            assert_eq!(client.is_solid(x, y), host.is_solid(x, y), "{x}:{y}");
            let is_ladder = !host.is_solid(x, y) && host.is_ladder(x, y);
            assert_eq!(client.is_ladder(x, y), is_ladder, "{x}:{y}");
            ladders += u32::from(is_ladder);
        }
        assert!(ladders > 0);
        assert_eq!(client.left_edge(), host.left_edge());
    }
}
