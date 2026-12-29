//! `FlashBangExplosion`: a cloud that floods the cells around it step by step.

use std::collections::HashSet;

use bevy::math::Vec2;

use crate::decor::{Cell, center};
use crate::doors::door_on_way;
use crate::terrain::TerrainGrid;

/// `randomExtraGrow`.
const LEAPS: f32 = 0.2;

/// `FlashBangPoint`: a cell, and the way into it.
#[derive(Clone, Copy)]
pub struct Point {
    pub cell: Cell,
    pub way: Cell,
}

/// What the prefabs differ in.
pub struct Spread {
    /// `totalExplosions`.
    pub cells: usize,
    /// `explosionRate`.
    pub step: f32,
    /// `canMoveIntoAir` is off: it creeps along the blocks.
    pub needs_ground: bool,
}

pub struct Flood {
    spread: Spread,
    points: Vec<Point>,
    used: HashSet<Cell>,
    clock: f32,
    age: f32,
}

impl Flood {
    pub fn from(cell: Cell, spread: Spread) -> Self {
        Self {
            points: vec![Point { cell, way: (0, 0) }],
            used: HashSet::new(),
            clock: spread.step,
            age: 0.0,
            spread,
        }
    }

    /// `Update`: the cells that it takes now.
    pub fn run(&mut self, grid: &TerrainGrid, roll: &mut impl FnMut() -> f32, dt: f32) -> &[Point] {
        self.clock += dt;
        self.age += dt;
        if self.clock < self.spread.step {
            return &[];
        }
        self.clock -= self.spread.step;
        self.run_points(grid, roll);
        &self.points
    }

    pub fn is_over(&self) -> bool {
        self.used.len() >= self.spread.cells
            || self.age > self.spread.cells as f32 * self.spread.step
    }

    fn run_points(&mut self, grid: &TerrainGrid, roll: &mut impl FnMut() -> f32) {
        let is_inside = |(col, row): Cell| {
            (0..grid.width as i32).contains(&col) && (0..grid.height as i32).contains(&row)
        };
        let is_free = |cell: Cell| is_inside(cell) && !grid.is_solid(cell.0, cell.1);
        let has_door = |cell: Cell| {
            let middle = center(cell);
            let reach = Vec2::X * 7.0;
            door_on_way(grid, middle - reach, middle + reach).is_some()
        };
        let mut taken = vec![];
        for Point { cell, way } in std::mem::take(&mut self.points) {
            let ways = [
                ((-1, 0), way.0 <= 0),
                ((1, 0), way.0 >= 0),
                ((0, -1), way.1 <= 0),
                ((0, 1), way.1 >= 0),
            ];
            for (side, _) in ways.into_iter().filter(|(_, may)| *may) {
                let next = |by: i32| (cell.0 + side.0 * by, cell.1 + side.1 * by);
                let is_open = !self.spread.needs_ground
                    || is_by_block(grid, next(1))
                    || match side {
                        (0, 1) => false,
                        (0, _) => is_by_block(grid, next(2)),
                        _ => is_by_block(grid, cell),
                    };
                if !is_open || has_door(next(1)) || !is_free(next(1)) || !self.used.insert(next(1))
                {
                    continue;
                }
                taken.push(Point {
                    cell: next(1),
                    way: side,
                });
                if roll() < LEAPS && is_free(next(2)) && self.used.insert(next(2)) {
                    taken.push(Point {
                        cell: next(2),
                        way: side,
                    });
                }
            }
        }
        self.points = taken;
    }
}

/// `CanMoveIntoAir`.
fn is_by_block(grid: &TerrainGrid, (col, row): Cell) -> bool {
    let sides = [(0, -1), (1, -1), (-1, -1), (-1, 0), (1, 0), (0, 1)];
    (sides.iter()).any(|(right, up)| grid.is_solid(col + right, row + up))
}

#[cfg(test)]
mod tests {
    use bevy::math::Rect;

    use super::*;
    use crate::pathing::tests::{map, spot};

    const STEP: f32 = 0.1;

    /// It starts from `s`.
    fn flood(rows: &[&str], needs_ground: bool) -> Flood {
        let spread = Spread {
            cells: 100,
            step: STEP,
            needs_ground,
        };
        Flood::from(spot(rows, 's'), spread)
    }

    /// All cells with this `mark`.
    fn marked(rows: &[&str], mark: char) -> HashSet<Cell> {
        let lines = rows.iter().rev().enumerate();
        let cells = lines.flat_map(|(row, line)| {
            let cols = line.chars().enumerate().filter(|(_, c)| *c == mark);
            cols.map(move |(col, _)| (col as i32, row as i32))
        });
        cells.collect()
    }

    /// The cells with a `*` are all that it takes. `|` is a door.
    fn check(rows: &[&str], needs_ground: bool) {
        let mut grid = map(rows);
        let doors = marked(rows, '|').into_iter();
        let doors = doors.map(|cell| Rect::from_center_size(center(cell), Vec2::new(4.0, 16.0)));
        grid.barriers = doors.collect();
        let mut flood = flood(rows, needs_ground);
        let mut taken = HashSet::new();
        for _ in 0..50 {
            taken.extend(flood.run(&grid, &mut || 1.0, STEP).iter().map(|at| at.cell));
        }
        assert_eq!(taken, marked(rows, '*'));
    }

    /// `CanMoveIntoAir`: from a block it goes one cell into the air to a side.
    #[test]
    fn it_flows_down_from_a_ledge() {
        let ledge = [
            "..........",
            "***s***...",
            "#####**...",
            "#####**...",
            "#####**...",
        ];
        check(&ledge, true);
    }

    #[test]
    fn it_climbs_the_walls_and_the_ceiling() {
        let room = [
            "##########",
            "#********#",
            "#**....**#",
            "#**....**#",
            "#**s*****#",
            "##########",
        ];
        check(&room, true);
    }

    /// `HasDoor`.
    #[test]
    fn a_door_stops_it() {
        let rooms = [
            "############",
            "#..|******|#",
            "#..|**s***|#",
            "############",
        ];
        check(&rooms, false);
        check(&rooms, true);
    }

    /// `randomExtraGrow`: a cell more to the same side, unless a block is there.
    #[test]
    fn it_leaps_every_fifth_time() {
        let field = [
            "..........",
            "..........",
            "..s.#.....",
            "..........",
            "..........",
        ];
        let grid = map(&field);
        for (roll, cells) in [(0.19, 7), (0.2, 4)] {
            let mut flood = flood(&field, false);
            assert_eq!(flood.run(&grid, &mut || roll, 0.0).len(), cells, "{roll}");
        }
    }
}
