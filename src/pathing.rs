//! Broforce adapter for [`platformer_core::pathing`]: implements [`PathGrid`]
//! for [`TerrainGrid`] and defines original `PathAgentCapabilities` presets.

use bevy::prelude::*;
pub use platformer_core::pathing::{
    Cell, Keys, Node, PathAgent, PathGrid, Place, STEP_COST, Skills, find_path,
};

use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

pub const VILLAGER: Skills = Skills::wall_climber(3);
pub const MOOK: Skills = Skills::walker(3, 4);
pub const BOMBER: Skills = Skills::walker(4, 5);
pub const SCOUT: Skills = Skills::walker(4, 3);
/// The facehugger and the melter.
pub const HUGGER: Skills = Skills::ceiling_climber(2, 3);
pub const XENOMORPH: Skills = Skills::ceiling_climber(3, STEP_COST);

impl PathGrid for TerrainGrid {
    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn tile_size(&self) -> f32 {
        TILE
    }

    fn is_solid(&self, col: i32, row: i32) -> bool {
        TerrainGrid::is_solid(self, col, row)
    }

    fn is_ladder(&self, col: i32, row: i32) -> bool {
        TerrainGrid::is_ladder(self, col, row)
    }

    fn cell_center(&self, (col, row): Cell) -> Vec2 {
        Vec2::new(col as f32, row as f32) * TILE
    }

    fn cell_at_feet(&self, feet: Vec2) -> Cell {
        cell_at(feet)
    }
}

/// The cell of one who stands at `feet`.
pub fn cell_at(feet: Vec2) -> Cell {
    (cell_of(feet.x), cell_of(feet.y + 1.0))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use platformer_core::pathing::Mode;

    /// `#` is a block, `o` a ladder; the last row is row 0.
    pub(crate) fn map(rows: &[&str]) -> TerrainGrid {
        let cells: Vec<Vec<u8>> = rows
            .iter()
            .rev()
            .map(|row| {
                let cell = |c| match c {
                    '#' => 1,
                    'o' => 63,
                    _ => 0,
                };
                row.chars().map(cell).collect()
            })
            .collect();
        TerrainGrid {
            width: cells[0].len(),
            height: cells.len(),
            back: vec![vec![0; cells[0].len()]; cells.len()],
            cells,
            ..default()
        }
    }

    /// Where `mark` stands.
    pub(crate) fn spot(rows: &[&str], mark: char) -> Cell {
        let found = rows.iter().rev().enumerate().find_map(|(row, line)| {
            let col = line.chars().position(|c| c == mark)?;
            Some((col as i32, row as i32))
        });
        found.unwrap()
    }

    #[test]
    fn terrain_grid_pathing_handles_ladders_walls_and_ceilings() {
        let ladder = [
            "..........",
            "..........",
            "......b...",
            "###o######",
            "...o......",
            "...o......",
            ".a.o......",
            "##########",
        ];
        let way = find_path(
            &map(&ladder),
            spot(&ladder, 'a'),
            spot(&ladder, 'b'),
            VILLAGER,
        )
        .unwrap();
        assert_eq!(way.last().unwrap().cell, spot(&ladder, 'b'));
        assert!(way.iter().all(|n| n.mode == Mode::Normal));

        let hall = ["##########", "........b.", ".a........", "##########"];
        let hugger = find_path(&map(&hall), spot(&hall, 'a'), spot(&hall, 'b'), HUGGER).unwrap();
        assert!(hugger.iter().any(|n| n.mode == Mode::Roof));
        let xeno = find_path(&map(&hall), spot(&hall, 'a'), spot(&hall, 'b'), XENOMORPH).unwrap();
        assert!(!xeno.iter().any(|n| n.mode == Mode::Roof));
    }
}
