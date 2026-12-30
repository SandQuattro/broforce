//! Roofs, huts and their boards (`RoofBlock`, `ThatchRoofBlock`,
//! `HutScaffoldingBlock`, `WoodenBackgroundBlock`), and what holds them.

use std::collections::{BTreeMap, HashSet};

use bevy::prelude::*;

use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::Bits;
use crate::audio::{Sfx, emit_sfx};
use crate::decor::layer;
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::terrain::{Rng, Rolled, SANDBAG, SMALL_CAGE, TYRE, TerrainGrid, is_barrel_supported};
use crate::vfx::{VfxEvent, emit_vfx};

pub type Cell = (usize, usize);

/// `DoodadType.Pole`.
pub const POLE: u16 = 23;
const TILES: u8 = 20;
/// The floor of a hut in the blocks, and its posts in the back wall.
pub const HUT: u8 = 30;
const TIN: u8 = 31;
const THATCH: u8 = 32;
/// `TerrainType.DesertRoof` and `DesertRoofRed`.
const DESERT_ROOF: u8 = 71;
const DESERT_ROOF_RED: u8 = 81;
/// Of the back wall.
pub const BOARDS: u8 = 33;

/// `RoofBlock.IsSupported`: the block itself and two beside it.
const REACH: i32 = 3;

/// A look is the column of a sheet, eight times its row, and these.
const ROW: usize = 8;
/// Of the boards: below others, beside earth, and over something.
const LOWER: usize = ROW;
const EARTH_LEFT: usize = 16;
const EARTH_RIGHT: usize = 32;
const TALL: usize = 64;
/// Of a post whose floor is gone, times the picture of its top and one.
const TORN: usize = 128;
const TORN_TOPS: usize = 4;
/// Of the grass on a roof.
const GRASSES: usize = 6;
/// Enough to choose from every list of [`HutPieces`].
const PICKS: usize = 10;

/// The pieces of a hut: the left end of a floor, its middle, the right end, a
/// post, and the foot of a post.
pub type HutPieces = [Vec<crate::assets::L1Piece>; 5];

pub fn is_roof(raw: u8) -> bool {
    matches!(
        raw,
        TILES | HUT | TIN | THATCH | DESERT_ROOF | DESERT_ROOF_RED
    )
}

/// A board or a post of a hut.
#[derive(Debug, Clone, Default)]
pub struct Behind {
    pub look: usize,
    /// It came down on the block right below, and is a block like the others now
    /// (`Map.AssignBlock`).
    pub is_settled: bool,
}

/// What the roofs hang on, and what stands behind them.
#[derive(Debug, Clone, Default)]
pub struct Roofs {
    /// `Block.supportedBy`: the blocks on the poles.
    pub held: HashSet<Cell>,
    /// Those without health: they hold nothing, not even themselves.
    pub spent: HashSet<Cell>,
    /// The boards and the posts, which stop nobody. [`TerrainGrid::back`] has them
    /// too.
    pub behind: BTreeMap<Cell, Behind>,
    /// Which of them are about to fall, and when.
    pub shaking: BTreeMap<Cell, f32>,
    /// `RoofScaffolding`: the girders below the factory roofs, with the column and
    /// the row of their picture. They stay for ever.
    pub girders: Vec<(Cell, [usize; 2])>,
    /// The roofs that have just been shot to pieces.
    pub debris: Vec<(Cell, u8)>,
}

impl TerrainGrid {
    /// Looks at the roofs and the huts of a new level (`FirstFrame` of the blocks).
    pub fn settle_roofs(&mut self, doodads: &[Doodad]) {
        let cells = (0..self.height).flat_map(|y| (0..self.width).map(move |x| (x, y)));
        let mut roofs = Roofs::default();
        let mut posts = vec![];
        for cell in cells {
            let (x, y) = cell;
            let (col, row) = (x as i32, y as i32);
            let raw = self.cells[y][x];
            if is_roof(raw) {
                let look = self.look_of(cell);
                // `HutScaffoldingBlock`: without a neighbour it is a post.
                if raw == HUT && self.raw(col - 1, row) != HUT && self.raw(col + 1, row) != HUT {
                    posts.push((cell, look));
                } else {
                    let rolled = Rolled {
                        variant: look,
                        turns: 0,
                    };
                    self.rolled.insert(cell, rolled);
                }
            }
            if raw == TIN {
                roofs.girders.push((cell, self.girder(col, row)));
            }
            if self.back_raw(col, row) == BOARDS {
                let board = Behind {
                    look: self.look_of_board(cell),
                    is_settled: false,
                };
                roofs.behind.insert(cell, board);
            }
        }
        for ((x, y), look) in posts {
            self.cells[y][x] = 0;
            self.back[y][x] = HUT;
            let post = Behind {
                look,
                is_settled: false,
            };
            roofs.behind.insert((x, y), post);
        }
        let poles = doodads.iter().filter(|d| d.dtype == POLE);
        let tops = poles.map(|d| (d.x, d.y + 2));
        let held = tops.filter(|&(x, y)| self.raw(x, y) != 0);
        roofs.held = held.map(|(x, y)| (x as usize, y as usize)).collect();
        self.roofs = roofs;
    }

    fn look_of(&self, (x, y): Cell) -> usize {
        let (col, row) = (x as i32, y as i32);
        let mut rng = Rng::for_cell(x, y, 2);
        let raw = self.cells[y][x];
        let is_same = |col, row| match raw {
            HUT => self.raw(col, row) == HUT,
            _ => matches!(
                self.raw(col, row),
                TIN | THATCH | DESERT_ROOF | DESERT_ROOF_RED
            ),
        };
        let (left, right) = (is_same(col - 1, row), is_same(col + 1, row));
        if raw == TILES {
            return rng.range(GRASSES);
        }
        if raw == HUT {
            let shape = match (left, right) {
                (false, true) => 0,
                (true, true) => 1,
                (true, false) => 2,
                (false, false) if is_same(col, row - 1) => 3,
                (false, false) => 4,
            };
            return shape + ROW * rng.range(PICKS);
        }
        let from_end = (0..col).rev().take_while(|&col| is_same(col, row)).count();
        let sheet_col = match (left, right) {
            (false, false) => 1,
            (false, true) => 0,
            (true, false) => 5,
            (true, true) => 1 + (from_end + rng.range(19)) % 4,
        };
        let sheet_row = match raw {
            _ if !is_same(col, row + 1) => 0,
            TIN => 1 + rng.range(3),
            _ => 1,
        };
        sheet_col + ROW * sheet_row
    }

    /// `WoodenBackgroundBlock.ShowForeground`.
    fn look_of_board(&self, (x, y): Cell) -> usize {
        let (col, row) = (x as i32, y as i32);
        let is_board = |col, row| self.back_raw(col, row) == BOARDS;
        let (left, right) = (is_board(col - 1, row), is_board(col + 1, row));
        let earth_left = self.was_block_earth(col - 1, row);
        let earth_right = self.was_block_earth(col + 1, row);
        let sheet_col = match (left, right) {
            (false, false) => 1,
            (false, true) if !earth_left => 0,
            (true, false) if !earth_right => 5,
            _ => 1 + (x + Rng::for_cell(x, y, 2).range(19)) % 4,
        };
        let is_lower = is_board(col, row + 1) || self.is_solid(col, row + 1);
        let flags = [
            (is_lower, LOWER),
            (earth_left, EARTH_LEFT),
            (earth_right, EARTH_RIGHT),
            (self.was_solid(col, row - 1), TALL),
        ];
        let flags = flags.into_iter().filter(|(is_on, _)| *is_on);
        sheet_col + flags.map(|(_, flag)| flag).sum::<usize>()
    }

    /// `RoofScaffolding.Start`.
    fn girder(&self, col: i32, row: i32) -> [usize; 2] {
        let is_free = |col, row| self.raw(col, row) == 0;
        let sheet_col = match () {
            () if is_free(col - 1, row) => 0,
            () if is_free(col + 1, row) => 5,
            () => 2 + col as usize % 2,
        };
        let sheet_row = match () {
            () if is_free(col, row + 1) => 0,
            () if is_free(col, row + 2) => 2,
            () if is_free(col, row - 1) => 6,
            () => 4,
        };
        [sheet_col, sheet_row]
    }

    /// `RoofBlock.IsSupported`: a pole on either side, or firm ground on the right.
    pub fn is_hung(&self, x: i32, y: i32) -> bool {
        let is_whole = |&col: &i32| {
            self.raw(col, y) != 0 && !self.roofs.spent.contains(&(col as usize, y as usize))
        };
        let is_held = |col: i32| self.roofs.held.contains(&(col as usize, y as usize));
        let mut right = (x..x + REACH).take_while(is_whole);
        let mut left = (x - REACH + 1..=x).rev().take_while(is_whole);
        right.any(|col| is_held(col) || self.is_firm(col, y)) || left.any(is_held)
    }

    /// `Disturb` of a board or a post.
    pub fn loosen(&mut self, x: i32, y: i32) {
        let is_held = match self.back_raw(x, y) {
            HUT => is_barrel_supported(self, x as usize, y as usize),
            // `isInvulnerable`: those of the city are of metal.
            BOARDS => self.is_city || self.is_hung(x, y),
            _ => true,
        };
        if is_held {
            return;
        }
        let cell = (x as usize, y as usize);
        if self.roofs.behind.get(&cell).is_some_and(|b| !b.is_settled) {
            let time = shake_time(self.back_raw(x, y));
            self.roofs.shaking.entry(cell).or_insert(time);
        }
    }

    /// `RoofBlock.CrumbleBridge` of boards that came to rest: nothing holds them, so
    /// neighbours wake each other in turn until they have ground down the blocks
    /// below them.
    pub fn wake_board(&mut self, cell: Cell) {
        if self.roofs.behind.get(&cell).is_some_and(|b| b.is_settled) {
            self.roofs.shaking.entry(cell).or_insert(SETTLED_SHAKE);
        }
    }

    /// `SetCollapsedAboveVisuals` of what was below a lost roof or floor.
    pub fn tear_below(&mut self, (x, y): Cell, raw: u8) {
        if !matches!(raw, HUT | TIN | THATCH) || y == 0 {
            return;
        }
        let is_among_boards = self.back[y][x] == BOARDS;
        let Some(below) = self.roofs.behind.get_mut(&(x, y - 1)) else {
            return;
        };
        match self.back[y - 1][x] {
            HUT if raw == HUT && below.look < TORN => {
                below.look += TORN * (1 + Rng::for_cell(x, y, 2).range(TORN_TOPS));
            }
            BOARDS if is_among_boards => below.look &= !LOWER,
            _ => {}
        }
    }
}

/// The same of boards that `FallingBlock.Land` has laid down.
const SETTLED_SHAKE: f32 = 0.1 * 0.7;

/// `FallingBlock.shakeTime` after `Disturb`.
pub fn shake_time(raw: u8) -> f32 {
    let time = match raw {
        TILES | HUT | BOARDS => 0.15,
        TIN | THATCH => 0.33,
        _ => 0.5,
    };
    time * 0.7
}

/// `RoofBlock.shakeAmount`: how the ground shakes under what has fallen.
pub fn weight(raw: u8) -> f32 {
    match raw {
        HUT => 0.33,
        TIN | THATCH => 0.14,
        _ => 0.0,
    }
}

/// `RoofBlock.MakeEffects`, and those of a sandbag, a small cage, and a tyre.
pub fn break_up(
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    raw: u8,
    pos: Vec2,
) {
    if raw == SANDBAG {
        // `Block.EffectsDestroyed` with `particleColor1` and `particleColor2`.
        for color in [Color::srgb(0.80, 0.72, 0.44), Color::srgb(0.71, 0.62, 0.34)] {
            let sand = VfxEvent::Dots {
                color,
                pos,
                spread: Vec2::splat(5.0),
                force: 100.0,
                vel: Vec2::new(0.0, 40.0),
                count: 13,
            };
            emit_vfx(vfx, sand);
        }
        emit_sfx(sfx, Sfx::TileBreakWood);
        return;
    }
    if matches!(raw, SMALL_CAGE | TYRE) {
        let metal = VfxEvent::Bits {
            bits: Bits::Metal,
            pos,
            spread: 8.0,
            force: 150.0,
            vel: Vec2::new(0.0, 120.0),
        };
        emit_vfx(vfx, metal);
        emit_sfx(sfx, Sfx::TileBreakWood);
        return;
    }
    let bits = match raw {
        TILES => Bits::Tiles,
        TIN => Bits::Tin,
        THATCH => Bits::Thatch,
        _ => Bits::Planks,
    };
    // `explodeYForce`.
    let up = if raw == HUT { 120.0 } else { 0.0 };
    let event = VfxEvent::Bits {
        bits,
        pos,
        spread: 2.0,
        force: 150.0,
        vel: Vec2::new(0.0, up),
    };
    emit_vfx(vfx, event);
    let sound = match raw {
        HUT | THATCH => Sfx::TileBreakWood,
        _ => Sfx::PotBreak,
    };
    emit_sfx(sfx, sound);
}

/// One picture of a block: where it is, and its depth in the original.
struct Picture {
    sprite: Sprite,
    at: Vec2,
    depth: f32,
}

fn part(image: &Handle<Image>, [left, top, w, h]: [usize; 4], at: Vec2, depth: f32) -> Picture {
    let corner = Vec2::new(left as f32, top as f32);
    let rect = Rect::from_corners(corner, corner + Vec2::new(w as f32, h as f32));
    let sprite = Sprite {
        image: image.clone(),
        rect: Some(rect),
        ..default()
    };
    Picture { sprite, at, depth }
}

fn pictures(art: &L1TerrainSprites, is_city: bool, raw: u8, look: usize) -> Vec<Picture> {
    let (col, row) = (look % ROW, look / ROW);
    match raw {
        TILES => {
            let grass = [col * 16, 0, 16, 32];
            vec![
                part(&art.roof_block, [0, 0, 16, 16], Vec2::ZERO, 4.0),
                part(&art.roof_grass, grass, Vec2::new(0.0, -8.0), -10.0),
            ]
        }
        TIN | THATCH | DESERT_ROOF | DESERT_ROOF_RED => {
            let sheet = match raw {
                TIN => &art.roof_factory,
                DESERT_ROOF => &art.roof_desert,
                DESERT_ROOF_RED => &art.roof_desert_red,
                _ => &art.roof_thatch,
            };
            let rect = [col * 16, row * 32, 16, 24];
            vec![part(sheet, rect, Vec2::new(0.0, -4.0), -8.0)]
        }
        HUT => {
            const DEPTH: f32 = 7.0;
            let pieces = &art.sets.hut[col];
            let piece = pieces.get(look % TORN / ROW % pieces.len().max(1));
            let piece = piece.map(|piece| Picture {
                sprite: Sprite {
                    image: piece.image.clone(),
                    custom_size: Some(piece.size),
                    ..default()
                },
                at: piece.center,
                depth: DEPTH,
            });
            let top = (look / TORN).checked_sub(1).map(|top| {
                let rect = [top * 16, 0, 16, 16];
                part(&art.hut_broken_top, rect, Vec2::new(0.0, TILE), DEPTH)
            });
            piece.into_iter().chain(top).collect()
        }
        BOARDS => {
            let sheet = if is_city {
                &art.boards_metal
            } else {
                &art.boards_wood
            };
            let has = |flag| look & flag != 0;
            let (left, right) = (has(EARTH_LEFT), has(EARTH_RIGHT));
            let width = if left || right { 24 } else { 16 };
            let (height, down) = if has(TALL) { (32, 8.0) } else { (16, 0.0) };
            let rect = [
                col * 16 - if left { 8 } else { 0 },
                if has(LOWER) { 48 } else { 0 },
                width,
                height,
            ];
            let side = f32::from(u8::from(right)) - f32::from(u8::from(left));
            vec![part(sheet, rect, Vec2::new(side * 4.0, -down), 22.0)]
        }
        _ => vec![],
    }
}

/// Draws a roof, a board or a post around `at`. `lift` tells it from the others of
/// its depth.
pub fn stand(
    commands: &mut Commands,
    art: Option<&L1TerrainSprites>,
    is_city: bool,
    (raw, look): (u8, usize),
    at: Vec2,
    lift: f32,
) -> Entity {
    let place = Transform::from_translation(at.extend(0.0));
    let mut block = commands.spawn((place, Visibility::default()));
    let pictures = art.map(|art| pictures(art, is_city, raw, look));
    block.with_children(|parent| {
        for Picture { sprite, at, depth } in pictures.into_iter().flatten() {
            let at = Transform::from_translation(at.extend(layer(depth) + lift));
            parent.spawn((sprite, at));
        }
    });
    block.id()
}

/// The girders below the factory roofs.
pub fn stand_girders(commands: &mut Commands, art: &L1TerrainSprites, grid: &TerrainGrid) {
    for (i, &((x, y), [col, row])) in grid.roofs.girders.iter().enumerate() {
        let rect = [col * 16, 128 + row * 16, 16, 32];
        let girder = part(&art.roof_factory, rect, Vec2::new(0.0, -8.0), 4.9);
        let at = Vec2::new(x as f32, y as f32) * TILE + girder.at;
        let z = layer(girder.depth) + i as f32 * crate::terrain::Z_UNIQUE_STEP;
        let place = Transform::from_translation(at.extend(z));
        commands.spawn((girder.sprite, place, crate::terrain::TerrainPiece));
    }
}
