//! Prefab-driven terrain tile rendering, 256-mask autotiling, and rebuilds.

use bevy::prelude::*;

use super::crates::{BOULDERS, CONTAINERS, HELL_BOULDERS, loose_sprite};
use super::*;
use crate::alien_earth::{self, ALIEN_EARTH};
use crate::alien_flesh::{ALIEN_FLESH, Skin};
use crate::assets::decor_prefabs::Bits;
use crate::assets::terrain_mask::background_piece;
use crate::assets::terrain_sets::{BackgroundSet, BloodStrip, BrickSet, ForegroundSet, PipeSet};
use crate::assets::{BridgeSprites, L1Piece, L1TerrainSprites};
use crate::big_blocks::{self, BIG_BRICK, SACRED_BIG, STATUE};
use crate::decor::TREE_DEPTH;
use crate::level::{BiomeTheme, LevelData};
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::{Looks, TILE};
use crate::roofs::{is_roof, stand, stand_girders};
use crate::skulls::SKULLS;
use crate::stains::{Edge, Side};

/// Deterministic stand-in for Unity's `UnityEngine.Random` / `GameState.randomSeed`.
pub struct Rng(u64, i64);

impl Rng {
    /// Per-cell deterministic PRNG so destroying one tile during
    /// `rebuild_terrain` never reshuffles textures of unrelated tiles.
    pub fn for_cell(x: usize, y: usize, layer: u64) -> Self {
        let mut s = 0x4252_4F46_4F52_4345u64
            ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ layer.wrapping_mul(0x94D0_49BB_1331_11EB);
        s ^= s >> 30;
        s = s.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        s ^= s >> 27;
        Self(s, 1)
    }

    fn next_unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn range(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        ((self.next_unit() * len as f32) as usize).min(len - 1)
    }

    fn pick<'a>(&mut self, list: &'a [L1Piece]) -> Option<&'a L1Piece> {
        if list.is_empty() {
            None
        } else {
            Some(&list[self.range(list.len())])
        }
    }

    /// `Block.PsuedoRandomValue`.
    fn pseudo(&self, x: usize, y: usize, seed: u32) -> f32 {
        let value = ((x as i64 * y as i64 * (self.1.abs() + 1)) % (seed as i64 + 1)) as f32;
        value / seed as f32
    }
}

fn spawn_sprite(
    commands: &mut Commands,
    sprite: Sprite,
    pos: Vec2,
    z: f32,
    seq: &mut u32,
) -> Entity {
    let z = z + (*seq as f32) * Z_UNIQUE_STEP;
    *seq += 1;
    let place = Transform::from_translation(pos.extend(z));
    commands.spawn((sprite, place, TerrainPiece)).id()
}

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    pos: Vec2,
    z: f32,
    seq: &mut u32,
) -> Entity {
    let sprite = Sprite {
        image: piece.image.clone(),
        custom_size: Some(piece.size),
        ..default()
    };
    spawn_sprite(commands, sprite, pos + piece.center, z, seq)
}

/// One picture of a cell from a sheet of them.
pub(super) fn cut(sheet: &Handle<Image>, column: usize, row: usize) -> Sprite {
    let corner = Vec2::new(column as f32, row as f32) * TILE;
    Sprite {
        image: sheet.clone(),
        rect: Some(Rect::from_corners(corner, corner + TILE)),
        custom_size: Some(Vec2::splat(TILE)),
        ..default()
    }
}

fn spawn_random(
    commands: &mut Commands,
    list: &[L1Piece],
    cell: Vec2,
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) -> bool {
    if let Some(piece) = rng.pick(list) {
        spawn_piece(commands, piece, cell, z, seq);
        true
    } else {
        false
    }
}

/// `DirtBlock.ShowTopEdge` / `ShowLeftEdge` / `ShowRightEdge` / `ShowBottomEdge`
/// for intact blocks: instantiate a random border piece from the foreground set,
/// together with the blood that fits it.
fn show_edge(
    commands: &mut Commands,
    (list, blood): (&[L1Piece], &[BloodStrip]),
    side: Side,
    cell: Vec2,
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) -> Option<Entity> {
    let index = rng.range(list.len());
    let piece = list.get(index)?;
    let entity = spawn_piece(commands, piece, cell, z, seq);
    if let Some(blood) = blood.get(index) {
        commands.entity(entity).insert(Edge {
            cell: (cell / TILE).round().as_ivec2().into(),
            side,
            blood: blood.clone(),
        });
    }
    Some(entity)
}

/// The blocks as they stand, and as the level began.
struct Ground<'a> {
    grid: &'a TerrainGrid,
    start: &'a TerrainGrid,
}

#[allow(clippy::too_many_arguments)]
/// Exact `DirtBlock.ShowForeground(first, second, third)`. `third` is `arg3`:
/// false for earth/cave blocks, true for the brick/brick-big surface overlays.
/// Only edges appear later, where a neighbour is lost (`ShowTopEdge`).
fn dirt_show_foreground(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    set: &ForegroundSet,
    x: usize,
    y: usize,
    gt_self: u8,
    third: bool,
    add_decorations: bool,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);

    let local0 = grid.is_block_compatible(gt_self, ix, iy + 1);
    let local1 = grid.is_block_compatible(gt_self, ix, iy - 1);
    let local2 = grid.is_block_compatible(gt_self, ix - 1, iy);
    let local3 = grid.is_block_compatible(gt_self, ix + 1, iy);
    let local4 = !start.hides_edge(ix, iy + 1);
    let local5 = !start.hides_edge(ix, iy - 1);
    let local6 = !grid.hides_edge(ix - 1, iy);
    let local7 = !grid.hides_edge(ix + 1, iy);

    // Before the edges, or a new edge would change it.
    let centre = if third {
        None
    } else if local4 {
        rng.pick(&set.solid_shallows)
    } else if rng.pseudo(x, y, 92) > 0.93 {
        rng.pick(&set.solid_deep_decorations)
            .or_else(|| rng.pick(&set.solid_deeps))
    } else {
        rng.pick(&set.solid_deeps)
    };

    let mut effective_gt = gt_self;
    let (blood, z) = (
        &set.blood,
        if third { Z_BRICK_EDGE } else { Z_TILE_OVERLAY },
    );

    if third {
        if !grid.hides_edge(ix, iy + 1) {
            show_edge(
                commands,
                (&set.top_edges, &blood.top),
                Side::Top,
                cell,
                z,
                rng,
                seq,
            );
        }
        if local6 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if local7 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !grid.hides_edge(ix, iy - 1) {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    } else if local4 {
        // Top is open: grass/rim decoration and optional surface dressing.
        if effective_gt == 2 {
            effective_gt = 0;
        }
        show_edge(
            commands,
            (&set.top_edges_open, &blood.top_open),
            Side::Top,
            cell,
            if grid.is_city { Z_CURB } else { Z_GRASS },
            rng,
            seq,
        );
        if add_decorations {
            if local7 && !set.right_edges_open.is_empty() {
                spawn_random(commands, &set.right_edges_open, cell, Z_GRASS, rng, seq);
            }
            if local6 && !set.left_edges_open.is_empty() {
                spawn_random(commands, &set.left_edges_open, cell, Z_GRASS, rng, seq);
            }
            if rng.pseudo(x, y, 87) > 0.7 && !set.top_decorations.is_empty() {
                let right_block_gt = if grid.raw(ix + 1, iy) != 0 {
                    Some(grid.block_ground_type(ix + 1, iy))
                } else {
                    None
                };
                let use_large = !grid.is_block_solid_terrain(ix + 1, iy + 1)
                    && right_block_gt == Some(effective_gt)
                    && rng.pseudo(x, y, 73) > 0.5
                    && !set.top_decorations_large.is_empty();
                let list = if use_large {
                    &set.top_decorations_large
                } else {
                    &set.top_decorations
                };
                spawn_random(commands, list, cell, Z_GRASS, rng, seq);
            }
        }
        // Side/bottom border edges use compatibility (local2/3/1).
        if !local2 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local3 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local1 {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    } else {
        if !local0 {
            show_edge(
                commands,
                (&set.top_edges, &blood.top),
                Side::Top,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local2 {
            show_edge(
                commands,
                (&set.left_edges, &blood.left),
                Side::Left,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local3 {
            show_edge(
                commands,
                (&set.right_edges, &blood.right),
                Side::Right,
                cell,
                z,
                rng,
                seq,
            );
        }
        if !local1 {
            show_edge(
                commands,
                (&set.bottom_edges, &blood.bottom),
                Side::Bottom,
                cell,
                z,
                rng,
                seq,
            );
        }
    }

    // Bottom decorations: local5 (bottom open) && addDecorations && pseudo(61) > 0.6.
    if local5 && add_decorations && rng.pseudo(x, y, 61) > 0.6 && !set.bottom_decorations.is_empty()
    {
        show_edge(
            commands,
            (&set.bottom_decorations, &blood.vines),
            Side::Bottom,
            cell,
            Z_TERRAIN + 10.0,
            rng,
            seq,
        );
    }

    if let Some(piece) = centre {
        spawn_piece(commands, piece, cell, Z_TERRAIN, seq);
    }
}

/// Some specialized junction/single-corner arrays are empty in some sets, so
/// fall back to the cardinal-only mask (`mask | 0xf0`) and then solid pieces so
/// carved walls never leave blank holes.
pub(super) fn pick_background_mask<'a>(
    set: &'a BackgroundSet,
    mask: u8,
    x: usize,
    y: usize,
    rng: &mut Rng,
) -> Option<&'a L1Piece> {
    let pick_solid = |rng: &mut Rng| {
        let list = if rng.pseudo(x, y, 67) > 0.9 && !set.solid_decorations.is_empty() {
            &set.solid_decorations
        } else {
            &set.solid_shallows
        };
        rng.pick(list).or_else(|| rng.pick(&set.solid_deeps))
    };
    if mask == 0xff {
        return pick_solid(rng);
    }
    if let Some(piece) = rng.pick(background_piece(set, mask)) {
        return Some(piece);
    }
    let cardinal = mask | 0xf0;
    if cardinal == 0xff {
        return pick_solid(rng);
    }
    rng.pick(background_piece(set, cardinal))
        .or_else(|| pick_solid(rng))
}

/// The mask of [`background_piece`]: which of the 8 cells around are of the kind.
pub(super) fn surrounds(x: usize, y: usize, is_of_kind: impl Fn(i32, i32) -> bool) -> u8 {
    const AROUND: [(i32, i32); 8] = [
        (0, 1),
        (0, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (-1, -1),
        (1, 1),
        (1, -1),
    ];
    let bits = AROUND.iter().enumerate();
    bits.filter(|(_, (dx, dy))| is_of_kind(x as i32 + dx, y as i32 + dy))
        .fold(0, |mask, (bit, _)| mask | 1 << bit)
}

/// The edges on the sides that are not in the `mask`.
fn spawn_edges(
    commands: &mut Commands,
    set: &ForegroundSet,
    (cell, mask): (Vec2, u8),
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let sides = [
        &set.top_edges,
        &set.bottom_edges,
        &set.left_edges,
        &set.right_edges,
    ];
    for (bit, edges) in sides.into_iter().enumerate() {
        if mask & 1 << bit == 0 {
            spawn_random(commands, edges, cell, z, rng, seq);
        }
    }
}

/// `DirtBlock.ShowBrokenBackground`.
fn spawn_masked(
    commands: &mut Commands,
    set: &BackgroundSet,
    (x, y, mask): (usize, usize, u8),
    z: f32,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
    if let Some(piece) = pick_background_mask(set, mask, x, y, rng) {
        spawn_piece(commands, piece, cell, z, seq);
    }
}

/// `BrickBlock.ShowForeground`: the body stays as it was at the start.
fn spawn_brick(
    commands: &mut Commands,
    ground: &Ground,
    (body, edges): (&BackgroundSet, &ForegroundSet),
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let mask = surrounds(x, y, |x, y| ground.start.is_block_solid_terrain(x, y));
    spawn_masked(commands, body, (x, y, mask), Z_TERRAIN, rng, seq);
    let gt = ground.grid.block_ground_type(x as i32, y as i32);
    dirt_show_foreground(commands, ground, edges, x, y, gt, true, true, rng, seq);
}

/// The pictures of a machine on a pipe, 30 a second.
#[derive(Component)]
pub struct Machine;

pub fn turn_machines(
    time: Res<Time>,
    images: Res<Assets<Image>>,
    mut machines: Query<&mut Sprite, With<Machine>>,
) {
    for mut sprite in &mut machines {
        let Some(strip) = images.get(&sprite.image) else {
            continue;
        };
        let pictures = strip.width() as f32 / TILE;
        let left = (time.elapsed_secs() * 30.0).floor() % pictures * TILE;
        sprite.rect = Some(Rect::new(left, 0.0, left + TILE, TILE));
    }
}

/// `PipeBlock.ShowForeground`.
fn spawn_pipe(
    commands: &mut Commands,
    start: &TerrainGrid,
    set: &PipeSet,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    /// The bits of [`surrounds`]: two sides and the cell between them.
    const CORNERS: [(u8, u8); 4] = [
        (0b1001, 0x40),
        (0b0101, 0x10),
        (0b0110, 0x20),
        (0b1010, 0x80),
    ];
    let mask = surrounds(x, y, |x, y| start.raw(x, y) == PIPE);
    spawn_masked(commands, &set.body, (x, y, mask), Z_PIPE, rng, seq);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    if !start.is_solid(x as i32, y as i32 + 1) && rng.pseudo(x, y, 89) > 0.85 {
        spawn_random(commands, &set.tops, cell, Z_ON_PIPE, rng, seq);
    }
    let is_corner = CORNERS
        .iter()
        .any(|&(sides, between)| mask & 0b1111 == sides && mask & between != 0);
    if is_corner
        && rng.pseudo(x, y, 83) > 0.25
        && let Some(machine) = rng.pick(&set.machines)
    {
        let machine = spawn_piece(commands, machine, cell, Z_MACHINE, seq);
        commands.entity(machine).insert(Machine);
    }
}

/// `BridgeWithGirders.FirstFrame`, `OffsetSprite` and `BridgeUnderPiece`.
fn spawn_bridge(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    bridge: &BridgeSprites,
    tint: Color,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let has_left = start.raw(ix - 1, iy) != 0;
    let has_right = start.raw(ix + 1, iy) != 0;
    if grid.is_support(ix, iy) {
        let (row, column) = match (has_left, has_right) {
            (false, _) => (3, 0),
            (_, false) => (4, 0),
            _ if grid.raw(ix - 1, iy) == 0 => (1, 1),
            _ if grid.raw(ix + 1, iy) == 0 => (2, 1),
            _ => (0, 1),
        };
        let column = column * (1 + x % 2 + 2 * rng.range(3) + y % 2) % 6;
        if let Some(support) = bridge.support.get(row * 6 + column) {
            spawn_piece(commands, support, cell, Z_TERRAIN + 4.8, seq);
        }
        return;
    }
    let row = match (has_left, has_right) {
        (false, _) => 1,
        (_, false) => 2,
        _ => 0,
    };
    if let Some(deck) = bridge.deck.get(row * 2 + (x + 1) % 2) {
        let sprite = Sprite {
            image: deck.image.clone(),
            color: tint,
            custom_size: Some(deck.size),
            ..default()
        };
        spawn_sprite(commands, sprite, cell + deck.center, Z_TERRAIN + 5.0, seq);
    }
    for hanging in &bridge.hanging {
        spawn_piece(commands, hanging, cell, Z_TERRAIN + 4.9, seq);
    }
    // `OffsetSprite.modulateColumns` of those with a left end.
    let railing = if bridge.left_end.is_empty() {
        rng.range(bridge.railing.len())
    } else {
        x % 6
    };
    if let Some(railing) = bridge.railing.get(railing) {
        spawn_piece(commands, railing, cell, Z_RAILING, seq);
    }
    if matches!(start.raw(ix, iy + 1), 0 | 6 | 16 | 18 | 39 | 53 | 63..=65) {
        let is_end = |side| start.raw(side, iy) == 0 || start.block_ground_type(side, iy) != 12;
        for (side, end) in [(ix + 1, &bridge.right_end), (ix - 1, &bridge.left_end)] {
            for end in end.iter().filter(|_| is_end(side)) {
                spawn_piece(commands, end, cell, Z_RAILING, seq);
            }
        }
    }
}

fn rungs(pieces: &[L1Piece], place: usize) -> Option<&L1Piece> {
    pieces.get(place.checked_rem(pieces.len())?)
}

/// The piece of a wide window that belongs to a cell of [`WINDOWS`], among solid
/// walls (`Map.FindLargeBlockDimensions` and `useLargeWindowPieces`).
fn window_pieces<'a>(
    start: &TerrainGrid,
    set: &'a BackgroundSet,
    (x, y): (i32, i32),
) -> &'a [L1Piece] {
    let is_window = |x, y| start.back_raw(x, y) == WINDOWS;
    let reach = |dx, dy| {
        let along = (1..).take_while(|step| is_window(x + dx * step, y + dy * step));
        along.count() as i32
    };
    let (left, down) = (reach(-1, 0), reach(0, -1));
    let (right, up) = (reach(1, 0), reach(0, 1));
    if left + right == 0 || down + up == 0 || !is_window(x + right, y + up) {
        &set.error_pieces
    } else if left % 2 == 0 && down % 2 == 0 {
        &set.solid_two_by_twos
    } else {
        &[]
    }
}

/// `BrickBlockBig.ShowForeground` and `StatueBlock.ShowForeground`: a part of the whole
/// picture with the edges of bricks.
fn spawn_big_block(
    commands: &mut Commands,
    ground: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    is_hell: bool,
    rng: &mut Rng,
    seq: &mut u32,
) {
    let (ix, iy) = (x as i32, y as i32);
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let Some(big_blocks::Part { picture, .. }) = big_blocks::part(ground.start, ix, iy) else {
        return;
    };
    let raw = ground.grid.raw(ix, iy);
    if raw == STATUE {
        let sheet = if is_hell {
            &art.statue_hell
        } else {
            &art.statue
        };
        spawn_sprite(
            commands,
            cut(sheet, picture.0, picture.1),
            cell,
            Z_TERRAIN,
            seq,
        );
    } else {
        let set = if raw == SACRED_BIG {
            &art.sets.sacred_big_body
        } else {
            &art.sets.big_body
        };
        let list = match picture {
            (0, 0) => &set.top_left_corner,
            (0, _) => &set.bottom_left_corner,
            (_, 0) => &set.top_right_corner,
            _ => &set.bottom_right_corner,
        };
        spawn_random(commands, list, cell, Z_TERRAIN, rng, seq);
    }
    let gt = ground.grid.block_ground_type(ix, iy);
    let edges = if raw == SACRED_BIG {
        &art.sets.sacred_temple.edges
    } else {
        &art.sets.brick_surf
    };
    dirt_show_foreground(commands, ground, edges, x, y, gt, true, true, rng, seq);
}

/// `BrickBlock.ShowForeground` and `AlienEarthBlock.ShowForeground`. The edges appear
/// only where a neighbour is lost (`AlienEarthBlock.ShowTopEdge`).
fn spawn_alien_earth(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    bones: &[alien_earth::Bone],
    rng: &mut Rng,
    seq: &mut u32,
) {
    /// The neighbour, and the edge on its side in `alien_broken`.
    const EDGES: [((i32, i32), [f32; 4]); 4] = [
        ((0, 1), [7.0, 0.0, 23.0, 7.0]),
        ((0, -1), [7.0, 23.0, 23.0, 30.0]),
        ((-1, 0), [0.0, 7.0, 7.0, 23.0]),
        ((1, 0), [23.0, 7.0, 30.0, 23.0]),
    ];
    let cell = Vec2::new(x as f32, y as f32) * TILE;
    let set = &art.sets.alien_earth;
    let mask = surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
    match pick_background_mask(set, mask, x, y, rng) {
        Some(edge) if !set.is_inside(edge) => {
            spawn_piece(commands, edge, cell, Z_TERRAIN, seq);
        }
        _ => {
            let centre = cut(&art.alien_centre, x % 10, y % 6);
            spawn_sprite(commands, centre, cell, Z_TERRAIN, seq);
        }
    }
    for ((dx, dy), [left, top, right, bottom]) in EDGES {
        let beside = (x as i32 + dx, y as i32 + dy);
        if start.raw(beside.0, beside.1) != 0 && grid.raw(beside.0, beside.1) == 0 {
            let edge = Sprite {
                image: art.alien_broken.clone(),
                rect: Some(Rect::new(left, top, right, bottom)),
                ..default()
            };
            let at = cell + Vec2::new(dx as f32, dy as f32) * 6.5;
            spawn_sprite(commands, edge, at, Z_ON_ALIEN_EARTH, seq);
        }
    }
    for bone in bones {
        let sprite = Sprite {
            image: art.alien_bones.clone(),
            rect: Some(bone.picture),
            ..default()
        };
        let turn = quarter_turns(bone.turns);
        let drawn = spawn_sprite(commands, sprite, cell + bone.at, Z_ON_ALIEN_EARTH, seq);
        let mut drawn = commands.entity(drawn);
        let mut place = drawn.entry::<Transform>();
        place.and_modify(move |mut place| place.rotation = turn);
    }
}

/// `DirtBlock.ShowForeground` of an `AlienFleshBlock`, whose edges come and go frame by
/// frame.
fn spawn_alien_flesh(
    commands: &mut Commands,
    &Ground { grid, start }: &Ground,
    art: &L1TerrainSprites,
    (x, y): (usize, usize),
    rng: &mut Rng,
    seq: &mut u32,
) {
    let set = &art.sets.alien_flesh;
    let cell = (x as i32, y as i32);
    let at = Vec2::new(x as f32, y as f32) * TILE;
    let is_deep = start.hides_edge(cell.0, cell.1 + 1);
    let gt = grid.block_ground_type(cell.0, cell.1);
    let centre = if !is_deep {
        rng.pick(&set.solid_shallows)
    } else if rng.pseudo(x, y, 92) > 0.93 {
        rng.pick(&set.solid_deep_decorations)
    } else {
        rng.pick(&set.solid_deeps)
    };
    let mut pieces: Vec<_> = centre
        .map(|piece| spawn_piece(commands, piece, at, Z_TERRAIN, seq))
        .into_iter()
        .collect();
    for side in Side::ALL {
        let beside = side.beside(cell);
        let is_rim = side == Side::Top && !is_deep;
        if !is_rim && grid.is_block_compatible(gt, beside.0, beside.1)
            || grid.flesh.is_fading_in(cell, side)
        {
            continue;
        }
        let blood = &set.blood;
        let (edges, strips, z) = match side {
            Side::Top if is_rim => (&set.top_edges_open, &blood.top_open, Z_GRASS),
            Side::Top => (&set.top_edges, &blood.top, Z_TILE_OVERLAY),
            Side::Bottom => (&set.bottom_edges, &blood.bottom, Z_TILE_OVERLAY),
            Side::Left => (&set.left_edges, &blood.left, Z_TILE_OVERLAY),
            Side::Right => (&set.right_edges, &blood.right, Z_TILE_OVERLAY),
        };
        pieces.extend(show_edge(commands, (edges, strips), side, at, z, rng, seq));
    }
    for piece in pieces {
        commands.entity(piece).insert(Skin(cell));
    }
}

/// Re-renders all terrain after blocks came or went.
#[allow(clippy::too_many_arguments)]
pub fn rebuild_terrain(
    mut commands: Commands,
    mut dirty: ResMut<TerrainDirty>,
    art: Res<L1TerrainSprites>,
    mut grid: ResMut<TerrainGrid>,
    level: Res<LevelData>,
    mut sfx: Option<ResMut<Messages<crate::audio::Sfx>>>,
    mut vfx: Option<ResMut<Messages<crate::vfx::VfxEvent>>>,
    pieces: Query<Entity, With<TerrainPiece>>,
) {
    if !dirty.0 {
        return;
    }
    dirty.0 = false;
    for (pos, look) in grid.crate_debris.drain(..) {
        let (sound, bits) = match look {
            ..CONTAINERS => {
                crate::audio::emit_sfx(&mut sfx, crate::audio::Sfx::TileBreakWood);
                crate::vfx::emit_vfx(&mut vfx, crate::vfx::VfxEvent::WoodDebris { pos });
                continue;
            }
            CONTAINERS..BOULDERS => {
                let is_blue = look == CONTAINERS;
                let bits = if is_blue {
                    Bits::BlueMetal
                } else {
                    Bits::RedMetal
                };
                (crate::audio::Sfx::TurretBreak, bits)
            }
            BOULDERS..HELL_BOULDERS => (crate::audio::Sfx::TileBreakStone, Bits::Rubble),
            _ => (crate::audio::Sfx::TileBreakStone, Bits::HellRubble),
        };
        crate::audio::emit_sfx(&mut sfx, sound);
        // `DoodadCrate.EffectsDestroyed`, and the force of `Block.EffectsDestroyed`.
        let (spread, force, up) = if look < BOULDERS {
            (12.0, 150.0, 120.0)
        } else {
            (8.0, 100.0, 40.0)
        };
        let debris = crate::vfx::VfxEvent::Bits {
            bits,
            pos,
            spread,
            force,
            vel: Vec2::new(0.0, up),
        };
        crate::vfx::emit_vfx(&mut vfx, debris);
    }
    for e in &pieces {
        commands.entity(e).try_despawn();
    }
    spawn_terrain(&mut commands, &art, &grid, &level);
}

/// Draws a part of a roof or a hut in its cell. Returns the lift of the next one.
fn stand_loose(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    is_city: bool,
    look: (u8, usize),
    cell: (usize, usize),
    is_behind: bool,
    lift: f32,
) -> f32 {
    let at = Vec2::new(cell.0 as f32, cell.1 as f32) * TILE;
    let block = stand(commands, Some(art), is_city, look, at, lift);
    let loose = Loose {
        cell,
        home: at.x,
        is_behind,
    };
    commands.entity(block).insert((TerrainPiece, loose));
    lift + Z_UNIQUE_STEP
}

pub fn spawn_terrain(
    commands: &mut Commands,
    art: &L1TerrainSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut seq = 0u32;
    let sets = &art.sets;
    let bt = &art.biome_tiles;
    let theme = level.biome_theme();
    let is_city = matches!(theme, BiomeTheme::City | BiomeTheme::America);
    let is_hell = theme == BiomeTheme::Hell;
    let start = TerrainGrid {
        width: level.width,
        height: level.height,
        cells: level.raw_terrain.clone(),
        back: level.raw_back.clone(),
        is_city,
        is_hell,
        ..default()
    };
    let ground = Ground {
        grid,
        start: &start,
    };

    let spawn_tile_img = |commands: &mut Commands,
                          image: &Handle<Image>,
                          cell: Vec2,
                          z: f32,
                          color: Color,
                          size: Vec2,
                          seq: &mut u32| {
        let sprite = Sprite {
            image: image.clone(),
            color,
            custom_size: Some(size),
            ..default()
        };
        spawn_sprite(commands, sprite, cell, z, seq);
    };

    let windows = crate::decor::windows(grid, &level.doodads);
    // Background walls first (behind every foreground tile).
    for y in 0..grid.height {
        for x in 0..grid.width {
            let back = grid.back_raw(x as i32, y as i32);
            if back == 0 || windows.contains(&(x as i32, y as i32)) {
                continue;
            }
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            let mut rng = Rng::for_cell(x, y, 0);
            // `RandomLowerLeftPixel`: one of 8 pictures in a row.
            let strip = match back {
                11 if is_city => Some(&art.city_vent),
                24 => Some(&art.city_bathroom),
                25 => Some(&art.shaft),
                49 => Some(&art.city_vent),
                _ => None,
            };
            if let Some(strip) = strip {
                let picture = cut(strip, rng.range(8), 0);
                spawn_sprite(commands, picture, cell, Z_BACKWALL, &mut seq);
                continue;
            }
            let earth = surrounds(x, y, |x, y| grid.was_block_earth(x, y));
            let solid = || surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
            const BROKEN_SEWER: u8 = BROKEN | 3;
            const BROKEN_PIPE: u8 = BROKEN | PIPE;
            const BROKEN_MOUTH_PIPE: u8 = BROKEN | MOUTH_PIPE;
            const BROKEN_VAULT: u8 = BROKEN | VAULT;
            const BROKEN_CITY_BRICK: u8 = BROKEN | CITY_BRICK;
            const BROKEN_SACRED_TEMPLE: u8 = BROKEN | 58;
            const BROKEN_DESERT_BRICK: u8 = BROKEN | 60;
            const BROKEN_OIL_PIPE: u8 = BROKEN | 77;
            const BROKEN_SACRED_GOLD: u8 = BROKEN | 84;
            const BROKEN_METAL: u8 = BROKEN | 85;
            let (set, mask) = match back {
                7 if is_city => (&sets.city_earth_back, earth),
                7 if is_hell => (&sets.hell_earth_back, earth),
                7 | BROKEN_EARTH => (&sets.earth_back, earth),
                9 | WINDOWS if is_city => (&sets.sewer_back, earth),
                9 | WINDOWS if is_hell => (&sets.hell_brick_back, earth),
                9 | WINDOWS => (&sets.brick_back, earth),
                10 => (&sets.factory_back, earth),
                11 | 69 => (&sets.sewer_back, earth),
                41 => (&sets.alien_earth_back, earth),
                51 => (&sets.vault_back, earth),
                66 => (&sets.desert_earth_back, earth),
                68 => (&sets.desert_brick_back, earth),
                BROKEN_SEWER => (&sets.sewer.broken, earth),
                BROKEN_CITY_BRICK => (&sets.city_brick.broken, earth),
                BROKEN_SACRED_TEMPLE => (&sets.sacred_temple.broken, earth),
                BROKEN_DESERT_BRICK => (&sets.desert_brick.broken, earth),
                BROKEN_SACRED_GOLD => (&sets.sacred_temple_gold.broken, earth),
                BROKEN_METAL => (&sets.metal.broken, earth),
                // `rememberOriginalSurrounds`.
                BROKEN_VAULT => (&sets.vault.broken, solid()),
                BROKEN_MOUTH_PIPE => (&sets.mouth_pipe.broken, solid()),
                BROKEN_HELL_BRICK => (&sets.hell_brick.broken, solid()),
                BROKEN_PIPE => {
                    let pipes = surrounds(x, y, |x, y| start.raw(x, y) == PIPE);
                    (&sets.pipe.broken, pipes)
                }
                BROKEN_OIL_PIPE => {
                    let pipes = surrounds(x, y, |x, y| start.raw(x, y) == 77);
                    (&sets.oil_pipe.broken, pipes)
                }
                _ => continue,
            };
            if back == BROKEN_HELL_BRICK {
                let dark = &sets.hell_brick_dark;
                let sides = (cell, mask);
                spawn_edges(commands, dark, sides, Z_BROKEN_EDGE, &mut rng, &mut seq);
            }
            if back == WINDOWS && mask == 0xff {
                let pieces = window_pieces(&start, set, (x as i32, y as i32));
                spawn_random(commands, pieces, cell, Z_BACKWALL, &mut rng, &mut seq);
            } else {
                let z = if back == BROKEN_MOUTH_PIPE {
                    Z_BROKEN_MOUTH_PIPE
                } else {
                    Z_BACKWALL
                };
                spawn_masked(commands, set, (x, y, mask), z, &mut rng, &mut seq);
            }
        }
    }

    // The boards and the posts of the huts.
    let mut lift = 0.0;
    for (&(x, y), piece) in &grid.roofs.behind {
        let look = (grid.back[y][x], piece.look);
        lift = stand_loose(commands, art, is_city, look, (x, y), true, lift);
    }
    stand_girders(commands, art, grid);

    let bones = alien_earth::bones(&start);
    // Foreground terrain blocks.
    for y in 0..grid.height {
        for x in 0..grid.width {
            let raw = grid.raw(x as i32, y as i32);
            if raw == 0 {
                continue;
            }
            let mut rng = Rng::for_cell(x, y, 1);
            let cell = Vec2::new(x as f32 * TILE, y as f32 * TILE);
            let gt = grid.block_ground_type(x as i32, y as i32);
            if is_roof(raw) {
                let look = (raw, grid.rolled.get(&(x, y)).map_or(0, |r| r.variant));
                lift = stand_loose(commands, art, is_city, look, (x, y), false, lift);
                continue;
            }
            if is_loose(raw) {
                // A wide crate has a picture of its own.
                if grid.crate_at(x, y).is_none() {
                    let rolled = grid.rolled.get(&(x, y)).copied().unwrap_or_default();
                    let is_low = matches!(raw, 12 | SANDBAG);
                    let z = if is_low { Z_TERRAIN } else { Z_LOOSE };
                    let z = z + seq as f32 * Z_UNIQUE_STEP;
                    seq += 1;
                    commands.spawn((
                        loose_sprite(art, is_hell, raw, rolled.variant),
                        Transform::from_xyz(cell.x, cell.y, z)
                            .with_rotation(quarter_turns(rolled.turns)),
                        TerrainPiece,
                        Loose {
                            cell: (x, y),
                            home: cell.x,
                            is_behind: false,
                        },
                    ));
                }
                continue;
            }
            // Earth and rock with borders, and whether they have decorations.
            let earth = match raw {
                1 if !is_city => Some((&sets.earth_fg, true)),
                1 | 57 => Some((&sets.city_earth, true)),
                27 => Some((&sets.earth_fg, false)),
                21 if theme == BiomeTheme::America => Some((&sets.america_road, true)),
                21 if !is_city => Some((&sets.cave_rock_fg, false)),
                21 | 78 => Some((&sets.city_road, true)),
                43 if !is_hell => Some((&sets.cave_earth_fg, false)),
                43 | 45..=47 => Some((&sets.hell_earth, true)),
                SKULLS => Some((&sets.skulls, true)),
                48 => Some((&sets.hell_rock, false)),
                56 => Some((&sets.desert_earth, true)),
                75 => Some((&sets.desert_sand, true)),
                76 => Some((&sets.quicksand, false)),
                _ => None,
            };
            if let Some((set, is_decorated)) = earth {
                dirt_show_foreground(
                    commands,
                    &ground,
                    set,
                    x,
                    y,
                    gt,
                    false,
                    is_decorated,
                    &mut rng,
                    &mut seq,
                );
                continue;
            }
            let brick = match raw {
                2 if is_city => Some(&sets.city_brick),
                2 if is_hell => Some(&sets.hell_brick),
                3 => Some(&sets.sewer),
                VAULT => Some(&sets.vault),
                CITY_BRICK => Some(&sets.city_brick),
                58 => Some(&sets.sacred_temple),
                60 => Some(&sets.desert_brick),
                84 => Some(&sets.sacred_temple_gold),
                85 => Some(&sets.metal),
                _ => None,
            };
            if let Some(BrickSet { body, edges, .. }) = brick {
                let look = (body, edges);
                spawn_brick(commands, &ground, look, (x, y), &mut rng, &mut seq);
                continue;
            }
            match raw {
                2 => {
                    let look = (&sets.brick_body, &sets.brick_surf);
                    spawn_brick(commands, &ground, look, (x, y), &mut rng, &mut seq);
                }
                4 | 5 | 40 | 61 => {
                    let bridge = match (raw, theme) {
                        (61, _) | (4, BiomeTheme::City) => &art.metal_bridge,
                        (5, BiomeTheme::Forest) => &art.forest_bridge,
                        (5, BiomeTheme::Hell) => &art.stone_bridge,
                        (5, _) | (4, BiomeTheme::Forest | BiomeTheme::Hell) => &art.plank_bridge,
                        _ => &art.rope_bridge,
                    };
                    let tint = match raw {
                        40 => Color::srgb(0.58, 0.85, 0.52), // AlienBridge
                        _ => Color::WHITE,
                    };
                    let cell = (x, y);
                    spawn_bridge(commands, &ground, bridge, tint, cell, &mut rng, &mut seq);
                }
                39 => spawn_tile_img(
                    commands,
                    &bt.alien_ladder,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                6 | 63 | 64 | 65 => {
                    let look = grid.ladder_look(x as i32, y as i32);
                    let piece = match (raw, look) {
                        (63, LadderLook::Rungs) => rungs(&sets.metal_ladder, x * y),
                        (63, LadderLook::Ledge) => sets.metal_ladder_top_middle.first(),
                        (63, LadderLook::End) => sets.metal_ladder_top_alone.first(),
                        (65, LadderLook::Rungs) => rungs(&sets.desert_ladder, x * y),
                        (65, LadderLook::Ledge) => sets.desert_ladder_top_middle.first(),
                        (65, LadderLook::End) => sets.desert_ladder_top_alone.first(),
                        (64, _) => sets.city_ladder.first(),
                        (_, _) if is_city && raw == 6 => sets.city_ladder.first(),
                        (_, LadderLook::Rungs) if is_hell => rungs(&sets.hell_ladder, x * y),
                        (_, _) if is_hell => sets.hell_ladder_top.first(),
                        (_, LadderLook::Rungs) => rungs(&art.ladders, x * y),
                        (_, LadderLook::Ledge) => sets.ladder_top_middle.first(),
                        (_, LadderLook::End) => sets.ladder_top_alone.first(),
                    };
                    if let Some(piece) = piece {
                        spawn_piece(commands, piece, cell, Z_TERRAIN, &mut seq);
                    }
                }
                BIG_BRICK | SACRED_BIG | STATUE => {
                    spawn_big_block(commands, &ground, art, (x, y), is_hell, &mut rng, &mut seq);
                }
                13 => {
                    // Indestructible riveted steel block (`Steel.png`, `blockPrefabSteel`).
                    spawn_tile_img(
                        commands,
                        &art.steel_block,
                        cell,
                        Z_TERRAIN,
                        Color::WHITE,
                        Vec2::splat(TILE),
                        &mut seq,
                    );
                }
                ALIEN_EARTH => {
                    let bones = bones.get(&(x as i32, y as i32));
                    let bones = bones.map_or(&[][..], Vec::as_slice);
                    spawn_alien_earth(commands, &ground, art, (x, y), bones, &mut rng, &mut seq);
                }
                // [`eggs::spawn_eggs`].
                26 | 42 => {}
                PIPE => spawn_pipe(commands, &start, &sets.pipe, (x, y), &mut rng, &mut seq),
                77 => spawn_pipe(commands, &start, &sets.oil_pipe, (x, y), &mut rng, &mut seq),
                MOUTH_PIPE => {
                    let solid = surrounds(x, y, |x, y| start.is_block_solid_terrain(x, y));
                    let set = &sets.mouth_pipe;
                    let body = (x, y, solid);
                    spawn_masked(commands, &set.body, body, Z_MOUTH_PIPE, &mut rng, &mut seq);
                    let hidden = surrounds(x, y, |x, y| grid.hides_edge(x, y));
                    let sides = (cell, hidden);
                    let z = Z_MOUTH_PIPE_EDGE;
                    spawn_edges(commands, &set.edges, sides, z, &mut rng, &mut seq);
                }
                ALIEN_FLESH => {
                    spawn_alien_flesh(commands, &ground, art, (x, y), &mut rng, &mut seq);
                }
                37 => spawn_tile_img(
                    commands,
                    &bt.alien_flesh,
                    cell,
                    Z_TERRAIN,
                    Color::srgb(0.65, 1.0, 0.50),
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                52 => spawn_tile_img(
                    commands,
                    &bt.alien_dirt,
                    cell,
                    Z_TERRAIN,
                    Color::WHITE,
                    Vec2::splat(TILE),
                    &mut seq,
                ),
                _ => {}
            }
        }
    }

    let biome_trees = match theme {
        crate::level::BiomeTheme::BurningJungle if !art.burning_trees.is_empty() => {
            &art.burning_trees
        }
        crate::level::BiomeTheme::Hell if !art.hell_trees.is_empty() => &art.hell_trees,
        crate::level::BiomeTheme::Desert if !art.desert_trees.is_empty() => &art.desert_trees,
        _ => &art.trees,
    };

    for wide in &grid.crates {
        let at = Vec2::new(wide.col as f32, wide.row as f32) * TILE;
        let z = Z_WIDE_CRATE + seq as f32 * Z_UNIQUE_STEP;
        seq += 1;
        let flashing = grid.is_explosive_crate_flashing(wide.doodad);
        commands.spawn((
            wide.sprite_for(Some(art), flashing),
            Transform::from_translation(at.extend(z)).with_rotation(quarter_turns(wide.turns)),
            TerrainPiece,
            Loose {
                cell: (wide.col, wide.row),
                home: at.x,
                is_behind: false,
            },
        ));
    }

    // The trees placed by Map.PlaceDoodad.
    // Thousands of steps would bring them before the back wall.
    let mut seq = 0;
    for d in level.doodads.iter().filter(|d| d.dtype == 14) {
        if biome_trees.is_empty() {
            break;
        }
        let z = layer(TREE_DEPTH);
        let piece = &biome_trees[d.variant_index(biome_trees.len())];
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        let ent = spawn_piece(commands, piece, pos, z, &mut seq);
        let sprite_pos = Vec2::new(pos.x + piece.center.x, pos.y + piece.center.y);
        let canopy = Vec2::new(sprite_pos.x, sprite_pos.y + piece.size.y * 0.18);
        let max_leaves = if theme == BiomeTheme::Hell { 0 } else { 30 };
        let final_z = z + ((seq - 1) as f32) * Z_UNIQUE_STEP;
        commands
            .entity(ent)
            .insert(crate::vfx::SwayingFoliage::with_canopy(
                sprite_pos,
                Vec2::new(pos.x, pos.y - TILE * 0.5),
                final_z,
                canopy,
                max_leaves,
                theme,
            ));
        commands.entity(ent).insert(Looks::of(piece));
    }
}
