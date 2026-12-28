//! Big blocks and statues break together (`BrickBlockBig`, `StatueBlock`).

use super::barrels::{count, grid, wait_until};
use super::pipes::{hit, works};
use super::*;
use crate::terrain::FallingBlock;

const EARTH: u8 = 1;
const PLANK: u8 = 4;
const BIG_BRICK: u8 = 8;
const SLAB: u8 = 12;
const STATUE: u8 = 34;
const COL: usize = 10;

/// Two columns of a block from row 1 up.
fn tower(raw: u8, rows: usize, more: &[(usize, usize, u8)]) -> App {
    let cells = (1..=rows).flat_map(|y| [(COL, y, raw), (COL + 1, y, raw)]);
    let cells: Vec<_> = cells.chain(more.iter().copied()).collect();
    let mut app = works(&cells);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.join_blocks();
    app
}

/// The rows of the two columns with something in them.
fn rows(app: &App) -> [Vec<usize>; 2] {
    [COL, COL + 1].map(|x| (1..9).filter(|&y| grid(app).cells[y][x] != 0).collect())
}

/// `otherBigBlockPieces`: 0.2 s for those beside, above and below, and as much for the
/// last one.
#[test]
fn a_big_block_breaks_whole_and_alone() {
    for cell in [(COL, 1), (COL + 1, 1), (COL, 2), (COL + 1, 2)] {
        let mut app = tower(BIG_BRICK, 4, &[]);
        hit(&mut app, cell, 9);
        run_for(&mut app, 0.15, PlayerInput::default());
        assert_eq!(rows(&app).concat().len(), 7, "{cell:?}");
        run_for(&mut app, 0.1, PlayerInput::default());
        assert_eq!(rows(&app).concat().len(), 5, "{cell:?}");
        run_for(&mut app, 2.0, PlayerInput::default());
        assert_eq!(rows(&app), [[3, 4], [3, 4]], "{cell:?}");
    }
}

/// `collapseChance` 0.001 for the block above, but a bridge always goes.
#[test]
fn a_big_block_takes_a_bridge_but_no_earth_above() {
    let mut app = tower(BIG_BRICK, 2, &[(COL, 3, PLANK), (COL + 1, 3, EARTH)]);
    hit(&mut app, (COL, 1), 9);
    run_for(&mut app, 2.0, PlayerInput::default());
    assert_eq!(rows(&app), [vec![], vec![3]]);
}

/// Four rows of a statue go one after another, and nothing else.
#[test]
fn a_statue_breaks_whole() {
    let mut app = tower(STATUE, 4, &[(COL, 5, EARTH), (COL + 1, 5, EARTH)]);
    hit(&mut app, (COL, 4), 9);
    wait_until(&mut app, "all of it breaks", |app| rows(app) == [[5], [5]]);
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(rows(&app), [[5], [5]]);
    assert_eq!(grid(&app).destroyed, 8);
}

/// The pieces of a small one are not only its own: those of the upper row are the
/// blocks above it, and those of the lower row the ones below as well.
#[test]
fn a_small_statue_takes_what_is_above_and_below() {
    for (row, left, floor) in [(2, vec![1], 2), (1, vec![], 0)] {
        let mut app = tower(STATUE, 2, &[(COL, 3, EARTH), (COL + 1, 3, EARTH)]);
        hit(&mut app, (COL, row), 9);
        run_for(&mut app, 2.0, PlayerInput::default());
        assert_eq!(rows(&app), [left.clone(), left], "from row {row}");
        assert_eq!(grid(&app).cells[0][COL..=COL + 1], [floor; 2]);
    }
}

/// `Block.Collapse` of a loose one lets it fall.
#[test]
fn a_slab_on_a_small_statue_falls() {
    let mut app = tower(STATUE, 2, &[(COL, 3, SLAB)]);
    hit(&mut app, (COL, 2), 9);
    wait_until(&mut app, "it falls", |app| count::<FallingBlock>(app) == 1);
}
