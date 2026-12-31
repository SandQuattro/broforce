//! Level spawner for Hell Temple interactive doodads: crushing walls, blood altars,
//! hanging braziers, and chandelier chain anchors.

use bevy::prelude::*;

use crate::chains::{Bouncy, Chain};
use crate::doodads::DoodadSprites;
use crate::hell_air::Emitter;
use crate::level::{BiomeTheme, LevelData};
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use super::blood_altar::BloodAltar;
use super::brazier::{Brazier, BrazierMotion, ChandelierChain};
use super::crushing_wall::CrushingWall;
use super::*;

/// Spawns `HellCrushingWall`, `BloodAltar`, `Brazier`, and `ChandelierChain` entities
/// for Hell missions.
pub fn spawn_hell_temple_doodads(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let theme = level.biome_theme();
    if !matches!(theme, BiomeTheme::Hell | BiomeTheme::Desert) {
        return;
    }
    let mut z_seq = 0u32;
    for (idx, d) in level.doodads.iter().enumerate() {
        let pos = Vec2::new(d.x as f32, d.y as f32) * TILE;
        match (theme, d.dtype, d.variation) {
            (BiomeTheme::Hell, CRUSH_WALL_TRAP, 6) => {
                let wall = CrushingWall::new(d.x, d.y);
                let z = Z_WALL + z_seq as f32 * 1e-4;
                z_seq += 1;
                commands.spawn((
                    wall,
                    Sprite {
                        image: sprites.crushing_wall.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 8.0, z),
                ));
            }
            (BiomeTheme::Hell, BLOOD_ALTAR_SWITCH, 1) => {
                let z = Z_ALTAR + z_seq as f32 * 1e-4;
                z_seq += 1;
                let skull_progress = commands
                    .spawn((
                        Sprite {
                            image: sprites.blood_altar_progress.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 64.0)),
                            custom_size: Some(Vec2::new(32.0, 64.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + 8.0, pos.y + 56.0, z - 0.01),
                    ))
                    .id();
                commands.spawn((
                    Sprite {
                        image: sprites.blood_altar_skull.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 64.0)),
                        custom_size: Some(Vec2::new(32.0, 64.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 56.0, z - 0.02),
                ));
                commands.spawn((
                    BloodAltar {
                        cell: (d.x, d.y),
                        pos,
                        hp: ALTAR_HP,
                        blood_amount: 0,
                        required: ALTAR_BLOOD_REQUIRED,
                        skull_progress,
                        base_frame: 0,
                        head_frame: 0,
                        anim_delay: 0.0,
                        ping: false,
                        triggered: false,
                        pending_anims: Vec::new(),
                    },
                    Sprite {
                        image: sprites.blood_altar_base.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 8.0, z),
                ));
            }
            (BiomeTheme::Hell, BRAZIER_DOODAD, 1) | (BiomeTheme::Desert, BRAZIER_DOODAD, 6) => {
                let foot = pos + Vec2::new(0.0, 8.0);
                let z = Z_BRAZIER + z_seq as f32 * 1e-4;
                z_seq += 1;
                let chain = if grid.raw(d.x, d.y - 1) == 0 && !grid.is_solid(d.x, d.y - 1) {
                    Chain::hang(commands, &sprites.chain, grid, foot, [z - 0.01, z - 0.02])
                } else {
                    Chain::default()
                };
                commands.spawn((
                    Brazier {
                        pos,
                        cell: (d.x, d.y),
                        hp: BRAZIER_HP,
                        lit: true,
                        motion: BrazierMotion::Hangs,
                        chain,
                        bouncy: Bouncy::default(),
                    },
                    Emitter::brazier_flame(),
                    Sprite {
                        image: sprites.corpse_cages.clone(),
                        rect: Some(Rect::new(0.0, 80.0, 16.0, 96.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_translation(pos.extend(z)),
                ));
            }
            (BiomeTheme::Hell, CHANDELIER_BOULDER, 4) => {
                let Ok(col) = usize::try_from(d.x) else {
                    continue;
                };
                let Ok(row) = usize::try_from(d.y) else {
                    continue;
                };
                let foot = pos + Vec2::new(16.0, 8.0);
                let z = Z_BRAZIER + z_seq as f32 * 1e-4;
                z_seq += 1;
                let on_ground = grid.is_solid(d.x + 1, d.y - 1);
                let chain = if !on_ground {
                    Chain::hang(commands, &sprites.chain, grid, foot, [z - 0.01, z - 0.02])
                } else {
                    Chain::default()
                };
                commands.spawn(ChandelierChain {
                    doodad: idx,
                    col,
                    row,
                    pos,
                    released: on_ground,
                    chain,
                    bouncy: Bouncy::default(),
                });
            }
            _ => {}
        }
    }
}
