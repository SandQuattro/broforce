pub mod explosions;
pub mod levels;
pub mod physics;
pub mod tilemap;

use std::collections::HashMap;

use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{TILE_SIZE, Z_BG_FAR, Z_BG_MID, Z_BG_NEAR, Z_TILES};
use crate::entities::bro::spawn_player;
use crate::entities::enemy::spawn_enemy;
use crate::entities::props::{spawn_barrel, spawn_bro_cage, spawn_checkpoint, spawn_helicopter};
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity, LoadLevelRequest};
use crate::juice::{Hitstop, ScreenShake, spawn_explosion_fx, spawn_tile_debris};
use crate::world::levels::build_level;
use crate::world::tilemap::{TileKind, TileMap};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LevelWorld>()
            .add_systems(Startup, trigger_initial_level)
            .add_systems(
                PreUpdate,
                handle_load_level_requests.after(crate::session_input),
            )
            .add_systems(
                Update,
                (
                    apply_tile_explosions.after(crate::entities::Simulation),
                    sync_dirty_tile_visuals,
                )
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                update_parallax_backdrop
                    .after(crate::juice::follow_player)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// Bevy resource holding the active destructible `TileMap` and tile-entity lookup table.
#[derive(Resource)]
pub struct LevelWorld {
    pub level_name: String,
    pub map: TileMap,
    pub tile_entities: HashMap<(usize, usize), Entity>,
    pub helicopter_pos: Vec2,
}

impl Default for LevelWorld {
    fn default() -> Self {
        Self {
            level_name: String::new(),
            map: TileMap::new(1, 1),
            tile_entities: HashMap::new(),
            helicopter_pos: Vec2::ZERO,
        }
    }
}

#[derive(Component)]
struct TileVisual;

#[derive(Component)]
pub struct ParallaxLayer {
    pub factor: f32,
    pub base_x: f32,
}

fn trigger_initial_level(mut load_writer: MessageWriter<LoadLevelRequest>) {
    load_writer.write(LoadLevelRequest {
        level_index: 0,
        keep_lives: false,
    });
}

fn handle_load_level_requests(
    mut commands: Commands,
    mut requests: MessageReader<LoadLevelRequest>,
    existing: Query<Entity, With<LevelEntity>>,
    mut level_world: ResMut<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    mut next_state: ResMut<NextState<GameState>>,
    sprites: Res<GameSprites>,
) {
    // Only process the latest request if multiple arrived in one frame
    let Some(req) = requests.read().last().copied() else {
        return;
    };

    // Despawn entire previous level cleanly
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    level_world.tile_entities.clear();

    let spawn_data = build_level(req.level_index);
    progress.reset_for_level(req.level_index, req.keep_lives);
    progress.checkpoint_pos = spawn_data.player_spawn;
    next_state.set(GameState::Playing);

    level_world.level_name = spawn_data.name.to_string();
    level_world.helicopter_pos = spawn_data.helicopter;

    // Spawn tile sprites
    for y in 0..spawn_data.map.height {
        for x in 0..spawn_data.map.width {
            let cell = spawn_data.map.get(x as i32, y as i32);
            if cell.kind == TileKind::Empty {
                continue;
            }
            if let Some(tex) = tile_texture(&sprites, cell.kind, cell.is_damaged()) {
                let pos = TileMap::tile_to_world(x, y);
                let entity = commands
                    .spawn((
                        LevelEntity,
                        TileVisual,
                        Sprite {
                            image: tex,
                            custom_size: Some(Vec2::splat(TILE_SIZE)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, Z_TILES),
                    ))
                    .id();
                level_world.tile_entities.insert((x, y), entity);
            }
        }
    }

    // Spawn layered pixel-art parallax backdrop
    let world_w = spawn_data.map.world_bounds().x;
    spawn_parallax_backdrop(&mut commands, &sprites, world_w, req.level_index);

    // Spawn props: barrels, cages, checkpoint, helicopter
    for &bpos in &spawn_data.barrels {
        spawn_barrel(&mut commands, &sprites, bpos);
    }
    for &cpos in &spawn_data.cages {
        spawn_bro_cage(&mut commands, &sprites, cpos);
    }
    if let Some(fpos) = spawn_data.checkpoint {
        spawn_checkpoint(&mut commands, &sprites, fpos);
    }
    spawn_helicopter(&mut commands, &sprites, spawn_data.helicopter);

    // Spawn enemies
    for &(epos, kind) in &spawn_data.enemies {
        spawn_enemy(&mut commands, &sprites, epos, kind);
    }

    // Spawn player
    spawn_player(
        &mut commands,
        &sprites,
        spawn_data.player_spawn,
        progress.current_bro,
    );

    level_world.map = spawn_data.map;
}

fn spawn_parallax_backdrop(
    commands: &mut Commands,
    sprites: &GameSprites,
    world_w: f32,
    level_idx: usize,
) {
    // Sunset / twilight sky gradient strip tiled wide
    let sky_tint = if level_idx == 0 {
        Color::WHITE
    } else {
        Color::srgb(0.85, 0.72, 0.92)
    };
    let strip_w = 512.0;
    let count = ((world_w / strip_w).ceil() as i32) + 2;
    for i in -1..count {
        let bx = i as f32 * strip_w + strip_w * 0.5;
        commands.spawn((
            LevelEntity,
            ParallaxLayer {
                factor: 0.12,
                base_x: bx,
            },
            Sprite {
                image: sprites.bg_sky.clone(),
                color: sky_tint,
                custom_size: Some(Vec2::new(strip_w, 512.0)),
                ..default()
            },
            Transform::from_xyz(bx, 224.0, Z_BG_FAR),
        ));

        // Distant mountains silhouette
        commands.spawn((
            LevelEntity,
            ParallaxLayer {
                factor: 0.28,
                base_x: bx,
            },
            Sprite {
                image: sprites.bg_mountains.clone(),
                color: if level_idx == 0 {
                    Color::srgb(0.95, 0.95, 1.0)
                } else {
                    Color::srgb(0.85, 0.75, 0.85)
                },
                custom_size: Some(Vec2::new(strip_w, 256.0)),
                ..default()
            },
            Transform::from_xyz(bx, 112.0, Z_BG_MID),
        ));

        // Midground jungle/ruin silhouettes
        commands.spawn((
            LevelEntity,
            ParallaxLayer {
                factor: 0.5,
                base_x: bx,
            },
            Sprite {
                image: sprites.bg_trees.clone(),
                custom_size: Some(Vec2::new(strip_w, 192.0)),
                ..default()
            },
            Transform::from_xyz(bx, 80.0, Z_BG_NEAR),
        ));
    }
}

fn update_parallax_backdrop(
    cam_q: Query<&Transform, (With<Camera2d>, Without<ParallaxLayer>)>,
    mut layer_q: Query<(&ParallaxLayer, &mut Transform)>,
) {
    let Ok(cam_tf) = cam_q.single() else {
        return;
    };
    let cx = cam_tf.translation.x;
    for (layer, mut tf) in &mut layer_q {
        tf.translation.x = (layer.base_x + cx * (1.0 - layer.factor)).round();
    }
}

/// Applies tile destruction, explosion VFX, debris, hitstop, screen shake & SFX for every `ExplosionEvent`.
#[allow(clippy::too_many_arguments)]
fn apply_tile_explosions(
    mut commands: Commands,
    mut events: MessageReader<ExplosionEvent>,
    mut level_world: ResMut<LevelWorld>,
    mut shake: ResMut<ScreenShake>,
    mut hitstop: ResMut<Hitstop>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
) {
    for ev in events.read() {
        let results = level_world
            .map
            .apply_explosion(ev.center, ev.radius, ev.damage);

        // Spawn debris chunks for destroyed tiles
        for res in results {
            if res.destroyed {
                let pos = TileMap::tile_to_world(res.x, res.y);
                spawn_tile_debris(&mut commands, &sprites, &mut progress, pos, res.old_kind, 4);
            }
        }

        // Visual blast fireball + shockwave + sparks/smoke
        spawn_explosion_fx(&mut commands, &sprites, &mut progress, ev.center, ev.radius);

        // Trauma shake & brief hitstop
        shake.add_trauma(ev.shake_intensity);
        if ev.radius >= 34.0 {
            hitstop.trigger(0.032);
        }

        // Boom SFX
        sounds.play(&mut commands, sounds.explosion.clone(), 0.55);
    }
}

/// Syncs any tiles damaged or destroyed in `LevelWorld::map` to their Bevy sprite entities.
fn sync_dirty_tile_visuals(
    mut commands: Commands,
    mut level_world: ResMut<LevelWorld>,
    mut sprite_q: Query<&mut Sprite, With<TileVisual>>,
    sprites: Res<GameSprites>,
) {
    let dirty = level_world.map.take_dirty_tiles();
    if dirty.is_empty() {
        return;
    }

    for (x, y) in dirty {
        let cell = level_world.map.get(x as i32, y as i32);
        if cell.kind == TileKind::Empty {
            if let Some(entity) = level_world.tile_entities.remove(&(x, y)) {
                commands.entity(entity).despawn();
            }
        } else if let Some(&entity) = level_world.tile_entities.get(&(x, y))
            && let Ok(mut sprite) = sprite_q.get_mut(entity)
            && let Some(tex) = tile_texture(&sprites, cell.kind, cell.is_damaged())
        {
            sprite.image = tex;
        } else {
            // A brand-new tile (the cryo ice wall) still needs its sprite entity.
            if let Some(tex) = tile_texture(&sprites, cell.kind, false) {
                let pos = TileMap::tile_to_world(x, y);
                let entity = commands
                    .spawn((
                        LevelEntity,
                        TileVisual,
                        Sprite {
                            image: tex,
                            custom_size: Some(Vec2::splat(TILE_SIZE)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y, Z_TILES),
                    ))
                    .id();
                level_world.tile_entities.insert((x, y), entity);
            }
        }
    }
}

pub fn tile_texture(sprites: &GameSprites, kind: TileKind, damaged: bool) -> Option<Handle<Image>> {
    match (kind, damaged) {
        (TileKind::Empty, _) => None,
        (TileKind::GrassDirt, false) => Some(sprites.tile_grass_dirt.clone()),
        (TileKind::GrassDirt, true) => Some(sprites.tile_dirt_cracked.clone()),
        (TileKind::Dirt, false) => Some(sprites.tile_dirt.clone()),
        (TileKind::Dirt, true) => Some(sprites.tile_dirt_cracked.clone()),
        (TileKind::Stone, false) => Some(sprites.tile_stone.clone()),
        (TileKind::Stone, true) => Some(sprites.tile_stone_cracked.clone()),
        (TileKind::Bedrock, _) => Some(sprites.tile_bedrock.clone()),
        (TileKind::Wood, false) => Some(sprites.tile_wood.clone()),
        (TileKind::Wood, true) => Some(sprites.tile_wood_cracked.clone()),
        (TileKind::Ladder, _) => Some(sprites.tile_ladder.clone()),
        (TileKind::Ice, _) => Some(sprites.tile_ice.clone()),
        (TileKind::Spikes, _) => Some(sprites.tile_spikes.clone()),
    }
}
