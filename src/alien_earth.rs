//! The earth of the aliens (`AlienEarthBlock`): its bones and its green blood.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use crate::assets::decor_prefabs::Bits;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::MookKind;
use crate::gore::RED;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{SLIME, VfxEvent, emit_vfx, next_unit};

pub const ALIEN_EARTH: u8 = 14;

/// A picture of the sheet of bones on a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub picture: Rect,
    /// From the centre of the block.
    pub at: Vec2,
    /// Quarter turns to the left.
    pub turns: i32,
}

/// What grows on the blocks that a level starts with, block by block
/// (`AlienEarthBlock.ShowForeground`, `BoneDressing.Awake`).
pub fn bones(start: &TerrainGrid) -> HashMap<(i32, i32), Vec<Bone>> {
    let (width, height) = (start.width as i32, start.height as i32);
    let is_same = |x, y| start.raw(x, y) == ALIEN_EARTH;
    let is_empty = |x, y| start.raw(x, y) == 0;
    // `Block.IsEdgeBlock`, with the wrong side of the level for the left and the right.
    let is_edge = |x: i32, y: i32| {
        is_empty(x - 1, y) && x < width - 1
            || is_empty(x + 1, y) && x > 0
            || is_empty(x, y + 1) && y < height - 1
            || is_empty(x, y - 1) && y > 0
    };
    // `Block.PsuedoRandomNumber`.
    let random = |x: i32, y: i32, max: i32| (x * y * 2 + 1) % (max + 1);
    let mut bones: HashMap<_, Vec<_>> = HashMap::new();
    let mut taken = HashSet::new();
    let cells = (0..width).flat_map(|x| (0..height).map(move |y| (x, y)));
    for (x, y) in cells.filter(|&(x, y)| is_same(x, y)) {
        // The row of the sheet, always an odd one, and how many of its pictures
        // belong together.
        let lying = (!taken.contains(&(x, y, false))
            && !is_empty(x + 1, y)
            && !is_empty(x + 2, y)
            && y < height - 1
            && (x..x + 3).all(|x| is_empty(x, y + 1)))
        .then(|| match random(x, y, 47) % 6 {
            5 => (5, 3),
            row => (row, 2),
        });
        let has_place = if is_empty(x, y - 1) {
            is_empty(x + 1, y) || is_empty(x + 1, y - 1)
        } else {
            !is_same(x, y - 1) && is_same(x - 1, y) && is_same(x + 1, y)
        };
        let is_chosen = (x * y * 2 % 48) as f32 / 47.0 < 0.5;
        // The other row that the original has comes with an even number only.
        let hanging = (!taken.contains(&(x, y, true)) && has_place && is_chosen && is_edge(x, y))
            .then_some((7, 3));
        for (dressing, is_hanging) in [(lying, false), (hanging, true)] {
            let (row, count) = dressing.unwrap_or_default();
            for column in 0..count {
                let x = x + column;
                // Even one that has no place there keeps others away.
                if !is_same(x, y) || !taken.insert((x, y, is_hanging)) {
                    continue;
                }
                let fits = !is_hanging || is_edge(x, y);
                if fits && is_same(x - 1, y) && is_same(x + 1, y) {
                    let corner = Vec2::new(column as f32, row as f32) * TILE;
                    let side = if is_hanging { -0.5 } else { 0.5 };
                    bones.entry((x, y)).or_default().push(Bone {
                        picture: Rect::from_corners(corner, corner + TILE),
                        at: Vec2::new(0.0, side * TILE),
                        turns: 0,
                    });
                }
            }
        }
        let corner = Vec2::new(4.0, (1 + random(x, y, 77) % 10) as f32) * TILE;
        for (turns, is_open) in [
            (1_i32, is_empty(x - 1, y)),
            (-1, is_empty(x + 1, y)),
            (0, is_empty(x, y + 1) && y < height - 1),
        ] {
            if is_open {
                bones.entry((x, y)).or_default().push(Bone {
                    picture: Rect::from_corners(corner, corner + Vec2::new(TILE, 4.0)),
                    at: Vec2::new(-4.0 * turns as f32, 4.0 * f32::from(turns == 0)),
                    turns,
                });
            }
        }
    }
    bones
}

/// A blow that alien earth has taken.
#[derive(Clone, Copy, Debug)]
pub struct Wound {
    pub cell: (usize, usize),
    /// 1 if the blow came from the left, and -1 if from the right.
    pub way: f32,
    pub is_broken: bool,
    /// It is not in the earth but in the upper left cell of an alien cage.
    is_in_cage: bool,
}

impl Wound {
    /// The blow comes from the side without a neighbour.
    pub fn of(grid: &TerrainGrid, cell: (usize, usize), is_broken: bool) -> Self {
        let (x, y) = (cell.0 as i32, cell.1 as i32);
        let is_from_right = grid.raw(x - 1, y) != 0 && grid.raw(x + 1, y) == 0;
        Self {
            cell,
            way: if is_from_right { -1.0 } else { 1.0 },
            is_broken,
            is_in_cage: false,
        }
    }

    /// `cell` is the lower left one of the cage.
    pub fn of_cage(cell: (i32, i32), is_from_right: bool) -> Self {
        Self {
            cell: (cell.0 as usize, cell.1 as usize + 1),
            way: if is_from_right { -1.0 } else { 1.0 },
            is_broken: false,
            is_in_cage: true,
        }
    }

    /// `Block.Damage` of a block with `IsAlien`.
    pub fn bleed(
        &self,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
        vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
        rng: &mut u32,
    ) {
        /// The speed of a bullet.
        const BLOW: f32 = 300.0;
        let pos = Vec2::new(self.cell.0 as f32, self.cell.1 as f32) * TILE;
        gush(vfx, BLOOD, pos, Vec2::new(self.way * BLOW, 0.0));
        if self.is_broken {
            burst(sfx, vfx, pos, rng);
        }
        if self.is_in_cage {
            emit_sfx(sfx, Sfx::CageHit);
        }
    }
}

/// Green blood is that of the aliens.
pub const BLOOD: MookKind = MookKind::AlienFaceHugger;

/// `CreateBloodGushEffect` with slime.
fn gush(vfx: &mut Option<ResMut<Messages<VfxEvent>>>, kind: MookKind, pos: Vec2, vel: Vec2) {
    let gush = VfxEvent::BloodGush {
        kind,
        pos,
        vel,
        is_wound: false,
    };
    emit_vfx(vfx, gush);
    let back = Vec2::new(vel.x * -0.1, vel.y * 0.5 + 64.0);
    slime(vfx, kind, pos, 90.0, back);
}

/// `EffectsController.CreateSlimeParticles` with a few of them: always 2.
fn slime(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    kind: MookKind,
    pos: Vec2,
    force: f32,
    vel: Vec2,
) {
    let slime = VfxEvent::Dots {
        color: if kind.has_green_blood() { SLIME } else { RED },
        pos,
        spread: Vec2::splat(0.05),
        force,
        vel,
        count: 2,
    };
    emit_vfx(vfx, slime);
}

/// `Block.MakeAlienBlockCollapseEffects`, and the sound of a broken stone.
pub fn burst(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    pos: Vec2,
    rng: &mut u32,
) {
    splatter(vfx, BLOOD, pos, rng);
    let dots = VfxEvent::Bits {
        bits: Bits::AlienDirt,
        pos,
        spread: 5.0,
        force: 28.0,
        vel: Vec2::ZERO,
    };
    emit_vfx(vfx, dots);
    emit_sfx(sfx, Sfx::TileBreakStone);
}

/// The jets of a block that goes to pieces, with the blood of this kind.
pub fn splatter(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    kind: MookKind,
    pos: Vec2,
    rng: &mut u32,
) {
    for speed in [-50.0, 30.0] {
        let aside = Vec2::new(next_unit(rng), next_unit(rng)) * 4.0 - 2.0;
        // The event wants the speed of a blow: 0.2 of it, and a half with 24 more.
        let up = 40.0 * next_unit(rng) - 20.0;
        let vel = Vec2::new(speed / 0.2, (up - 24.0) / 0.5);
        gush(vfx, kind, pos + aside, vel);
    }
    for (i, side) in [1.0, -1.0, 1.0, -1.0, 1.0].into_iter().enumerate() {
        let (force, vel) = if i < 2 {
            (30.0, Vec2::new(30.0, 25.0))
        } else {
            let (aside, up) = (next_unit(rng), next_unit(rng));
            (35.0, Vec2::new(30.0 + 20.0 * aside, 25.0 + 200.0 * up))
        };
        let vel = vel * Vec2::new(side, 1.0);
        slime(vfx, kind, pos + Vec2::new(0.0, 6.0), force, vel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 12;
    const HEIGHT: usize = 9;

    /// Alien earth in these rows and columns, and stones in some cells.
    fn grid(
        rows: std::ops::Range<usize>,
        cols: std::ops::Range<usize>,
        stones: &[(usize, usize)],
    ) -> TerrainGrid {
        let mut cells = vec![vec![0; WIDTH]; HEIGHT];
        for row in &mut cells[rows] {
            row[cols.clone()].fill(ALIEN_EARTH);
        }
        for &(x, y) in stones {
            cells[y][x] = 2;
        }
        TerrainGrid {
            width: WIDTH,
            height: HEIGHT,
            cells,
            back: vec![vec![0; WIDTH]; HEIGHT],
            ..default()
        }
    }

    /// The column, and the column and the row of the picture, of every dressing of a row.
    fn dressings(grid: &TerrainGrid, y: i32, side: f32) -> Vec<(i32, [f32; 2])> {
        let bones = bones(grid);
        let mut found = vec![];
        for x in 0..WIDTH as i32 {
            for bone in bones.get(&(x, y)).into_iter().flatten() {
                if bone.at == Vec2::new(0.0, side) {
                    assert_eq!((bone.picture.size(), bone.turns), (Vec2::splat(16.0), 0));
                    found.push((x, (bone.picture.min / 16.0).to_array()));
                }
            }
        }
        found
    }

    /// The first block has nothing on its left, and the last one has no next one.
    #[test]
    fn bones_of_two_or_three_blocks_lie_on_the_ground() {
        let flat = dressings(&grid(0..5, 0..WIDTH, &[]), 4, 8.0);
        let mut known = vec![(1, [1.0, 1.0])];
        for x in 2..11 {
            known.push((x, [((x - 2) % 3) as f32, 5.0]));
        }
        assert_eq!(flat, known);

        // A stone on the ground is in their way.
        let with_stone = dressings(&grid(0..5, 0..WIDTH, &[(6, 5)]), 4, 8.0);
        let known = [
            (1, [1.0, 1.0]),
            (2, [0.0, 5.0]),
            (3, [1.0, 5.0]),
            (4, [2.0, 5.0]),
            (7, [0.0, 3.0]),
            (8, [1.0, 3.0]),
            (9, [0.0, 1.0]),
            (10, [1.0, 1.0]),
        ];
        assert_eq!(with_stone, known);

        // Two blocks are too few for the next bones.
        let short = grid(5..6, 2..6, &[]);
        assert_eq!(dressings(&short, 5, 8.0), [(3, [1.0, 3.0])]);

        // The top row of a level has none.
        let top = grid(0..HEIGHT, 0..WIDTH, &[]);
        assert_eq!(dressings(&top, HEIGHT as i32 - 1, 8.0), []);
    }

    #[test]
    fn bones_hang_from_a_ledge() {
        let known = [
            (3, [1.0, 7.0]),
            (4, [2.0, 7.0]),
            (5, [0.0, 7.0]),
            (6, [1.0, 7.0]),
            (7, [2.0, 7.0]),
        ];
        assert_eq!(dressings(&grid(5..7, 2..10, &[]), 5, -8.0), known);
        // The third of them has no place where a stone holds the ledge.
        let held = grid(5..7, 2..10, &[(7, 4)]);
        assert_eq!(dressings(&held, 5, -8.0), known[..4]);
        // Not beside a stone under the ledge, but before one between two blocks.
        let stones = [(3, 4), (5, 4), (6, 4)];
        let single = grid(5..6, 2..10, &stones);
        assert_eq!(dressings(&single, 5, -8.0), known[2..]);
        // A block with a neighbour on each side has no place for them.
        let shut = grid(5..7, 2..10, &stones);
        assert_eq!(
            dressings(&shut, 5, -8.0),
            [(7, [0.0, 7.0]), (8, [1.0, 7.0])]
        );
    }

    /// `AddSurfaceBone`.
    #[test]
    fn every_open_side_has_a_bone_of_its_own() {
        let sides = |rows, cols, cell: (i32, i32)| {
            let bones = bones(&grid(rows, cols, &[]));
            let bones = bones.get(&cell).cloned().unwrap_or_default();
            let small = bones.into_iter().filter(|b| b.picture.height() == 4.0);
            small.collect::<Vec<_>>()
        };
        let picture = Rect::new(64.0, 32.0, 80.0, 36.0);
        let bone = |x, y, turns| Bone {
            picture,
            at: Vec2::new(x, y),
            turns,
        };
        let (left, right, top) = (bone(-4.0, 0.0, 1), bone(4.0, 0.0, -1), bone(0.0, 4.0, 0));
        assert_eq!(sides(5..6, 6..7, (6, 5)), [left, right, top]);
        assert_eq!(sides(5..6, 6..8, (6, 5)), [left, top]);
        assert_eq!(sides(5..7, 6..7, (6, 5)), [left, right]);
        assert_eq!(sides(5..6, 5..8, (7, 5)).len(), 2);
        let last = HEIGHT as i32 - 1;
        assert_eq!(sides(8..9, 6..7, (6, last)).len(), 2);
    }
}
