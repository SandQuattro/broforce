//! Full-level terrain spawning and dirty rebuild pass (`spawn_terrain`, `rebuild_terrain`).

use bevy::prelude::*;

use crate::alien_earth::{self, ALIEN_EARTH};
use crate::alien_flesh::ALIEN_FLESH;
use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::Bits;
use crate::assets::terrain_sets::BrickSet;
use crate::big_blocks::{BIG_BRICK, SACRED_BIG, STATUE};
use crate::decor::TREE_DEPTH;
use crate::level::{BiomeTheme, LevelData};
use crate::mouth_pipes::MOUTH_PIPE;
use crate::parallax::{Looks, TILE};
use crate::roofs::{is_roof, stand, stand_girders};
use crate::skulls::SKULLS;
use crate::terrain::crates::{BOULDERS, CONTAINERS, HELL_BOULDERS, loose_sprite};
use crate::terrain::{
    BROKEN, BROKEN_EARTH, BROKEN_HELL_BRICK, CITY_BRICK, LadderLook, Loose, PIPE, SANDBAG,
    TerrainDirty, TerrainGrid, TerrainPiece, VAULT, WINDOWS, Z_BACKWALL, Z_BROKEN_EDGE,
    Z_BROKEN_MOUTH_PIPE, Z_LOOSE, Z_MOUTH_PIPE, Z_MOUTH_PIPE_EDGE, Z_TERRAIN, Z_UNIQUE_STEP,
    Z_WIDE_CRATE, is_loose, layer, quarter_turns,
};

use super::autotile::{dirt_show_foreground, spawn_brick, spawn_edges, spawn_masked, surrounds};
use super::blocks::{
    rungs, spawn_alien_earth, spawn_alien_flesh, spawn_big_block, spawn_bridge, spawn_pipe,
    window_pieces,
};
use super::{Ground, Rng, cut, spawn_piece, spawn_random, spawn_sprite};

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
