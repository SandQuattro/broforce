//! Specialized block renderers: pipes & machines, bridges, windows, big blocks/statues,
//! alien earth, and alien flesh.

use bevy::prelude::*;

use crate::alien_earth;
use crate::alien_flesh::Skin;
use crate::assets::terrain_sets::{BackgroundSet, PipeSet};
use crate::assets::{BridgeSprites, L1Piece, L1TerrainSprites};
use crate::big_blocks::{self, SACRED_BIG, STATUE};
use crate::parallax::TILE;
use crate::stains::Side;
use crate::terrain::{
    PIPE, TerrainGrid, WINDOWS, Z_GRASS, Z_MACHINE, Z_ON_ALIEN_EARTH, Z_ON_PIPE, Z_PIPE, Z_RAILING,
    Z_TERRAIN, Z_TILE_OVERLAY, quarter_turns,
};

use super::autotile::{dirt_show_foreground, pick_background_mask, spawn_masked, surrounds};
use super::{Ground, Rng, cut, show_edge, spawn_piece, spawn_random, spawn_sprite};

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
pub(super) fn spawn_pipe(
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
pub(super) fn spawn_bridge(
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

pub(super) fn rungs(pieces: &[L1Piece], place: usize) -> Option<&L1Piece> {
    pieces.get(place.checked_rem(pieces.len())?)
}

/// The piece of a wide window that belongs to a cell of [`WINDOWS`], among solid
/// walls (`Map.FindLargeBlockDimensions` and `useLargeWindowPieces`).
pub(super) fn window_pieces<'a>(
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
pub(super) fn spawn_big_block(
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
pub(super) fn spawn_alien_earth(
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
pub(super) fn spawn_alien_flesh(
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
