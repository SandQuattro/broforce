//! Prefab-driven terrain tile rendering, 256-mask autotiling, and rebuilds.

mod autotile;
mod blocks;
mod spawn;

#[cfg(test)]
pub(super) use autotile::{pick_background_mask, surrounds};
#[cfg(test)]
pub(super) use blocks::Machine;
pub use blocks::turn_machines;
pub use spawn::{rebuild_terrain, spawn_terrain};

use bevy::prelude::*;

use crate::assets::L1Piece;
use crate::assets::terrain_sets::BloodStrip;
use crate::parallax::TILE;
use crate::stains::{Edge, Side};
use crate::terrain::{TerrainGrid, TerrainPiece, Z_UNIQUE_STEP};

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
