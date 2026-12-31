//! 256-mask autotiling, dirt/brick foreground borders, and broken-background helpers.

use bevy::prelude::*;

use crate::assets::L1Piece;
use crate::assets::terrain_mask::background_piece;
use crate::assets::terrain_sets::{BackgroundSet, ForegroundSet};
use crate::parallax::TILE;
use crate::stains::Side;
use crate::terrain::{Z_BRICK_EDGE, Z_CURB, Z_GRASS, Z_TERRAIN, Z_TILE_OVERLAY};

use super::{Ground, Rng, show_edge, spawn_piece, spawn_random};

#[allow(clippy::too_many_arguments)]
/// Exact `DirtBlock.ShowForeground(first, second, third)`. `third` is `arg3`:
/// false for earth/cave blocks, true for the brick/brick-big surface overlays.
/// Only edges appear later, where a neighbour is lost (`ShowTopEdge`).
pub(super) fn dirt_show_foreground(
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
pub(in crate::terrain) fn pick_background_mask<'a>(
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
pub(in crate::terrain) fn surrounds(
    x: usize,
    y: usize,
    is_of_kind: impl Fn(i32, i32) -> bool,
) -> u8 {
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
pub(super) fn spawn_edges(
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
pub(super) fn spawn_masked(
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
pub(super) fn spawn_brick(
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
