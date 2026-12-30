//! Blocks that make one picture together and break together: `BrickBlockBig` and
//! `StatueBlock`.

use crate::terrain::TerrainGrid;

pub const BIG_BRICK: u8 = 8;
pub const STATUE: u8 = 34;
pub const SACRED_BIG: u8 = 67;

/// One cell of a big block or a statue.
#[derive(Debug, PartialEq)]
pub struct Part {
    /// Column and row of its picture, from the upper left one.
    pub picture: (usize, usize),
    /// `otherBigBlockPieces`.
    pub mates: Vec<(i32, i32)>,
}

/// The part in a cell, by the blocks that a level starts with
/// (`BrickBlockBig.ShowForeground`, `StatueBlock.ShowForeground`).
pub fn part(start: &TerrainGrid, x: i32, y: i32) -> Option<Part> {
    let raw = start.raw(x, y);
    if !matches!(raw, BIG_BRICK | SACRED_BIG | STATUE) {
        return None;
    }
    // How many of the same follow.
    let reach = |x: i32, dx: i32, dy: i32| {
        let same = (1..).take_while(|step| start.raw(x + dx * step, y + dy * step) == raw);
        same.count() as i32
    };
    let (left, right) = (reach(x, -1, 0), reach(x, 1, 0));
    let side = left as usize % 2;
    let mate = if side == 0 { x + 1 } else { x - 1 };
    let mut up = reach(x, 0, 1);
    if matches!(raw, BIG_BRICK | SACRED_BIG) {
        let row = up as usize % 2;
        let next = if row == 0 { y - 1 } else { y + 1 };
        return Some(Part {
            picture: (side, row),
            mates: vec![(mate, y), (x, next)],
        });
    }
    let mut down = reach(x, 0, -1);
    let cols = left + right + 1;
    if cols > 1 {
        up = up.min(reach(mate, 0, 1));
        down = down.min(reach(mate, 0, -1));
    }
    let rows = up + down + 1;
    let row = up as usize;
    let (above, below) = ((x, y + 1), (x, y - 1));
    // As odd as it is, the upper one of two often clings to what is above it.
    let next = if row.is_multiple_of(2) { above } else { below };
    let half = if (cols, rows) == (2, 2) {
        open_side(start, [x - left, x + right], [y + up, y - down])
    } else {
        None
    };
    let (picture, mates) = match (cols, rows) {
        (1, 1) => ((3, 1), vec![]),
        (1, _) => ((3, 3 + row % 2), vec![next]),
        (_, 1) => ((3 + side, 0), vec![(mate, y)]),
        _ if let Some(first) = half => {
            let mates = vec![(mate, y), (mate, next.1), next];
            ((first + side, 6 + row % 2), mates)
        }
        (_, ..=3) => match row % 3 {
            0 => ((side, 0), vec![(mate, y), above]),
            1 => ((side, 1), vec![(mate, y), below, above]),
            _ => ((side, 3), vec![(mate, y), next]),
        },
        _ => {
            let place = row % 4;
            let mut mates = vec![(mate, y)];
            mates.extend((place != 3 && down > 0).then_some(below));
            mates.extend((place != 0).then_some(above));
            ((side, place), mates)
        }
    };
    Some(Part { picture, mates })
}

/// Where the half of a face looks that has nothing on one side: the first column of
/// its picture.
fn open_side(start: &TerrainGrid, cols: [i32; 2], rows: [i32; 2]) -> Option<usize> {
    let beside = [cols[0] - 1, cols[1] + 1];
    let missing = |is_there: &dyn Fn(i32, i32) -> bool| {
        beside.map(|x| rows.iter().filter(|&&y| !is_there(x, y)).count())
    };
    match missing(&|x, y| start.is_block_solid_terrain(x, y)) {
        [..2, 2] => return Some(2),
        [2, ..2] => return Some(0),
        _ => {}
    }
    match missing(&|x, y| start.back_raw(x, y) != 0) {
        [0, 2] => Some(2),
        [2, 0] => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: u8 = 2;

    /// A map from its rows: `s` is a statue and `#` a wall.
    fn map(rows: &[&str]) -> TerrainGrid {
        let cells = rows.iter().rev().map(|row| {
            let cells = row.bytes().map(|cell| match cell {
                b's' => STATUE,
                b'#' => WALL,
                _ => 0,
            });
            cells.collect()
        });
        let cells: Vec<Vec<u8>> = cells.collect();
        TerrainGrid {
            width: cells[0].len(),
            height: cells.len(),
            back: vec![vec![0; cells[0].len()]; cells.len()],
            cells,
            ..Default::default()
        }
    }

    fn pictures(grid: &TerrainGrid) -> Vec<(usize, usize)> {
        let rows = (0..grid.height as i32).rev();
        let cells = rows.flat_map(|y| (0..grid.width as i32).map(move |x| (x, y)));
        let parts = cells.filter_map(|(x, y)| part(grid, x, y));
        parts.map(|part| part.picture).collect()
    }

    /// The rows of a map and the pictures of its statue.
    type Case<'a> = (&'a [&'a str], &'a [(usize, usize)]);

    /// `SetLowerLeftPixel` of every case.
    #[test]
    fn a_statue_shows_a_face_that_fits_its_size() {
        let cases: [Case; 8] = [
            (&["...", ".s.", "..."], &[(3, 1)]),
            (&["...", ".s.", ".s."], &[(3, 3), (3, 4)]),
            (&["....", ".ss.", "...."], &[(3, 0), (4, 0)]),
            (&[".ss.", ".ss."], &[(0, 0), (1, 0), (0, 1), (1, 1)]),
            (&[".ss#", ".ss#"], &[(0, 6), (1, 6), (0, 7), (1, 7)]),
            (&["#ss.", "#ss."], &[(2, 6), (3, 6), (2, 7), (3, 7)]),
            (
                &[".ss.", ".ss.", ".ss."],
                &[(0, 0), (1, 0), (0, 1), (1, 1), (0, 3), (1, 3)],
            ),
            (
                &["ss", "ss", "ss", "ss"],
                &[
                    (0, 0),
                    (1, 0),
                    (0, 1),
                    (1, 1),
                    (0, 2),
                    (1, 2),
                    (0, 3),
                    (1, 3),
                ],
            ),
        ];
        for (rows, expected) in cases {
            assert_eq!(pictures(&map(rows)), expected, "{rows:?}");
        }
    }

    /// `IsBackgroundBlock` decides if both sides are open, or both are not.
    #[test]
    fn the_back_wall_tells_the_open_side() {
        for (walls, first) in [(&[][..], 0), (&[0], 2), (&[3], 0), (&[0, 3], 0)] {
            let mut grid = map(&[".ss.", ".ss."]);
            for &x in walls {
                grid.back[0][x] = 7;
                grid.back[1][x] = 7;
            }
            let row = if walls.len() == 1 { 6 } else { 0 };
            assert_eq!(pictures(&grid)[0], (first, row), "{walls:?}");
        }
    }

    /// A column that is lower than its neighbour ends the face.
    #[test]
    fn a_face_is_as_high_as_the_lower_of_its_columns() {
        let grid = map(&[".s..", ".ss.", ".ss."]);
        assert_eq!(part(&grid, 1, 1).unwrap().picture, (0, 0));
        let grid = map(&["s...", "ss..", "ssss", "ssss"]);
        assert_eq!(part(&grid, 1, 1).unwrap().picture, (1, 1));
    }

    #[test]
    fn a_big_brick_is_a_quarter_of_its_square() {
        let mut grid = map(&["......"; 4]);
        for row in &mut grid.cells {
            row[1..5].fill(BIG_BRICK);
        }
        let first = part(&grid, 1, 3).unwrap();
        assert_eq!(first.picture, (0, 0));
        assert_eq!(first.mates, [(2, 3), (1, 2)]);
        let last = part(&grid, 4, 0).unwrap();
        assert_eq!(last.picture, (1, 1));
        assert_eq!(last.mates, [(3, 0), (4, 1)]);
        assert_eq!(part(&grid, 0, 0), None);
    }
}
