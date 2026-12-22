pub mod collapse;
pub mod explosions;
pub mod fire;
pub mod levels;
pub mod physics;
pub mod tilemap;

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

use crate::assets::environment::{MASK_E, MASK_N, MASK_S, MASK_W};
use crate::assets::l1::{L1Piece, L1Sprites};
use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    TILE_SIZE, Z_BACKWALL, Z_BG_FAR, Z_BG_MID, Z_BG_NEAR, Z_DECOR_BG, Z_OVERHANG, Z_TILES,
};
use crate::entities::boss::{spawn_air_boss, spawn_boss};
use crate::entities::bro::spawn_player;
use crate::entities::enemy::spawn_enemy;
use crate::entities::props::{
    DestructibleProp, spawn_barrel, spawn_bro_cage, spawn_checkpoint, spawn_generator,
    spawn_helicopter, spawn_pure_evil,
};
use crate::game_state::{
    ExplosionEvent, GameProgress, GameState, LevelEntity, LoadLevelRequest, StartInMainMenu,
};
use crate::juice::{Hitstop, ScreenShake, spawn_explosion_fx, spawn_tile_debris};
use crate::world::collapse::WorldDynamics;
use crate::world::levels::{
    Biome, DecorKind, DecorPlacement, DoodadPlacement, Scenery, SceneryPlacement, build_level,
    validate_all_missions,
};
use crate::world::tilemap::{TileKind, TileMap};

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LevelWorld>()
            .init_resource::<WorldDynamics>()
            .init_resource::<DelayedBlasts>()
            .add_systems(Startup, trigger_initial_level)
            .add_systems(
                PreUpdate,
                handle_load_level_requests.after(crate::session_input),
            )
            .add_systems(
                Update,
                (
                    step_delayed_blasts.before(apply_tile_explosions),
                    apply_tile_explosions.after(crate::entities::Simulation),
                    collapse::detect_and_step_collapses,
                    collapse::update_falling_blocks,
                    fire::step_tile_fires,
                    sync_dirty_tile_visuals,
                )
                    .chain()
                    .run_if(not(in_state(GameState::Paused)))
                    .run_if(not(in_state(GameState::MainMenu))),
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
    pub level_id: String,
    pub level_name: String,
    pub map: TileMap,
    pub tile_entities: HashMap<(usize, usize), Entity>,
    pub helicopter_pos: Vec2,
}

impl Default for LevelWorld {
    fn default() -> Self {
        Self {
            level_id: String::new(),
            level_name: String::new(),
            map: TileMap::new(1, 1),
            tile_entities: HashMap::new(),
            helicopter_pos: Vec2::ZERO,
        }
    }
}

/// Queued secondary micro-blasts triggered by major explosions so fortifications shatter
/// in rolling multi-beat Broforce cascades rather than one flat single-frame circle.
#[derive(Clone, Copy)]
pub struct DelayedBlast {
    pub timer: f32,
    pub center: Vec2,
    pub radius: f32,
    pub damage: i32,
}

#[derive(Resource, Default)]
pub struct DelayedBlasts(pub Vec<DelayedBlast>);

fn step_delayed_blasts(
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    mut delayed: ResMut<DelayedBlasts>,
    mut explosions: MessageWriter<ExplosionEvent>,
) {
    if hitstop.is_active() || delayed.0.is_empty() {
        return;
    }
    let dt = time.delta_secs().min(0.05);
    let mut idx = 0;
    while idx < delayed.0.len() {
        delayed.0[idx].timer -= dt;
        if delayed.0[idx].timer <= 0.0 {
            let b = delayed.0.swap_remove(idx);
            explosions.write(ExplosionEvent {
                center: b.center,
                radius: b.radius,
                damage: b.damage,
                damages_actors: false,
                stun: 0.0,
                shake_intensity: 0.22,
            });
        } else {
            idx += 1;
        }
    }
}

#[derive(Component)]
struct TileVisual;

#[derive(Component)]
pub struct ParallaxLayer {
    factor: Vec2,
    base: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackwallKind {
    None,
    Earth,
    Bunker,
    BunkerWindow,
}

fn trigger_initial_level(mut load_writer: MessageWriter<LoadLevelRequest>) {
    validate_all_missions().expect("all built-in campaign missions must validate on startup");
    load_writer.write(LoadLevelRequest {
        level_index: 0,
        keep_lives: false,
    });
}

#[allow(clippy::too_many_arguments)]
fn handle_load_level_requests(
    mut commands: Commands,
    mut requests: MessageReader<LoadLevelRequest>,
    existing: Query<Entity, With<LevelEntity>>,
    mut level_world: ResMut<LevelWorld>,
    mut dynamics: ResMut<WorldDynamics>,
    mut delayed_blasts: ResMut<DelayedBlasts>,
    mut progress: ResMut<GameProgress>,
    mut next_state: ResMut<NextState<GameState>>,
    start_in_menu: Option<Res<StartInMainMenu>>,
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
    dynamics.clear();
    delayed_blasts.0.clear();

    let spawn_data = build_level(req.level_index);
    progress.reset_for_level(req.level_index, req.keep_lives);
    progress.spawn_pos = spawn_data.player_spawn;
    progress.checkpoint_pos = spawn_data.player_spawn;
    if start_in_menu.is_some() {
        commands.remove_resource::<StartInMainMenu>();
        next_state.set(GameState::MainMenu);
    } else {
        next_state.set(GameState::Playing);
    }

    level_world.level_id = spawn_data.id.to_string();
    level_world.level_name = spawn_data.name.to_string();
    level_world.helicopter_pos = spawn_data.helicopter;

    // 1. Recessed interior backwalls (exact map backwalls when provided, else computed)
    let backwalls = spawn_data
        .explicit_backwalls
        .unwrap_or_else(|| compute_backwalls(&spawn_data.map));
    spawn_backwalls(&mut commands, &sprites, &spawn_data.map, &backwalls);

    // 2. Foreground terrain sprites (exact prefab pieces for Level1a)
    for y in 0..spawn_data.map.height {
        for x in 0..spawn_data.map.width {
            if let Some(entity) = spawn_tile_visual(&mut commands, &sprites, &spawn_data.map, x, y)
            {
                level_world.tile_entities.insert((x, y), entity);
            }
        }
    }

    // 3. Tropical jungle & fortress decor props (exact prefab doodads for Level1a)
    if !spawn_data.doodads.is_empty() {
        spawn_l1_doodads(&mut commands, &sprites, &spawn_data.doodads);
    }
    if let Some(decor_list) = &spawn_data.explicit_decor {
        spawn_explicit_decor(
            &mut commands,
            &sprites,
            &spawn_data.map,
            &level_world.tile_entities,
            decor_list,
        );
    } else if spawn_data.doodads.is_empty() {
        spawn_environment_decor(
            &mut commands,
            &sprites,
            &spawn_data.map,
            &backwalls,
            spawn_data.player_spawn,
            spawn_data.helicopter,
        );
    }

    // 4. Layered pixel-art parallax backdrop tinted per mission biome (tall enough for tower climbs!)
    let bounds = spawn_data.map.world_bounds();
    spawn_parallax_backdrop(
        &mut commands,
        &sprites,
        bounds.x,
        bounds.y,
        spawn_data.biome,
        &spawn_data.scenery,
        spawn_data.doodads.is_empty(),
    );

    // 5. Gameplay props: barrels, generators, cages, checkpoint, helicopter, initial fires
    for &bpos in &spawn_data.barrels {
        spawn_barrel(&mut commands, &sprites, bpos);
    }
    for &gpos in &spawn_data.generators {
        spawn_generator(&mut commands, &sprites, gpos);
    }
    for &cpos in &spawn_data.cages {
        spawn_bro_cage(&mut commands, &sprites, cpos);
    }
    for &fpos in spawn_data
        .checkpoint
        .iter()
        .chain(&spawn_data.extra_checkpoints)
    {
        spawn_checkpoint(&mut commands, &sprites, &spawn_data.map, fpos);
    }
    spawn_helicopter(&mut commands, &sprites, spawn_data.helicopter);
    if let Some(evil_pos) = spawn_data.pure_evil {
        spawn_pure_evil(&mut commands, &sprites, evil_pos);
    }
    for &(fx, fy) in &spawn_data.ignited_tiles {
        fire::ignite_tile(
            &mut commands,
            &sprites,
            &mut dynamics,
            &spawn_data.map,
            fx as i32,
            fy as i32,
        );
    }

    // 6. Enemies, Bosses & Player
    for &(epos, kind) in &spawn_data.enemies {
        spawn_enemy(&mut commands, &sprites, epos, kind);
    }
    if let Some(boss_pos) = spawn_data.boss_spawn {
        spawn_boss(&mut commands, &sprites, boss_pos);
    }
    if let Some(air_boss_pos) = spawn_data.air_boss_spawn {
        spawn_air_boss(&mut commands, &sprites, air_boss_pos);
    }
    spawn_player(
        &mut commands,
        &sprites,
        spawn_data.player_spawn,
        progress.current_bro,
    );

    level_world.map = spawn_data.map;
}

/// Computes recessed background wall types behind terrain masses and inside bunker/tower rooms.
pub fn compute_backwalls(map: &TileMap) -> Vec<BackwallKind> {
    let mut grid = vec![BackwallKind::None; map.width * map.height];

    for y in 0..map.height {
        for x in 0..map.width {
            let ix = x as i32;
            let iy = y as i32;
            let kind = map.get_kind(ix, iy);
            let idx = y * map.width + x;

            // Behind solid earth/bedrock that is embedded inside a landmass (so craters reveal dark earth)
            if matches!(kind, TileKind::Dirt | TileKind::Bedrock) {
                let has_support = map.get_kind(ix, iy - 1).is_solid()
                    || (map.get_kind(ix - 1, iy).is_solid() && map.get_kind(ix + 1, iy).is_solid());
                if has_support {
                    grid[idx] = BackwallKind::Earth;
                }
                continue;
            }
            if kind == TileKind::GrassDirt {
                // Keep earth backwall behind wide cliffs (not thin floating ledges)
                if map.get_kind(ix, iy - 1).is_solid()
                    && (map.get_kind(ix - 1, iy).is_solid() || map.get_kind(ix + 1, iy).is_solid())
                {
                    grid[idx] = BackwallKind::Earth;
                }
                continue;
            }
            if kind == TileKind::Stone {
                grid[idx] = BackwallKind::Bunker;
                continue;
            }

            // Detect interior bunker / cavern / spike-alcove rooms:
            // Needs a solid roof above AND solid floor below AND walls/ladders framing both sides.
            if matches!(kind, TileKind::Empty | TileKind::Ladder | TileKind::Spikes) {
                let mut roof = false;
                let mut dirt_roof = false;
                for dy in 1..=5 {
                    let k = map.get_kind(ix, iy + dy);
                    if k.is_solid() {
                        roof = true;
                        dirt_roof = matches!(k, TileKind::Dirt | TileKind::GrassDirt);
                        break;
                    }
                }
                if !roof {
                    continue;
                }

                let mut floor = false;
                for dy in 1..=5 {
                    if map.get_kind(ix, iy - dy).is_solid() {
                        floor = true;
                        break;
                    }
                }
                if !floor {
                    continue;
                }

                let mut wall_left = false;
                for dx in 1..=9 {
                    let k = map.get_kind(ix - dx, iy);
                    if k.is_solid() || k == TileKind::Ladder {
                        wall_left = true;
                        break;
                    }
                }
                let mut wall_right = false;
                for dx in 1..=9 {
                    let k = map.get_kind(ix + dx, iy);
                    if k.is_solid() || k == TileKind::Ladder {
                        wall_right = true;
                        break;
                    }
                }

                if wall_left && wall_right {
                    if kind == TileKind::Spikes && dirt_roof {
                        grid[idx] = BackwallKind::Earth;
                    } else {
                        let is_window = kind == TileKind::Empty
                            && map.get_kind(ix, iy - 1) == TileKind::Empty
                            && map.get_kind(ix, iy + 1) == TileKind::Empty
                            && (x + y * 3) % 5 == 0;
                        grid[idx] = if is_window {
                            BackwallKind::BunkerWindow
                        } else {
                            BackwallKind::Bunker
                        };
                    }
                }
            }
        }
    }

    grid
}

fn spawn_backwalls(
    commands: &mut Commands,
    sprites: &GameSprites,
    map: &TileMap,
    backwalls: &[BackwallKind],
) {
    for y in 0..map.height {
        for x in 0..map.width {
            let bw = backwalls[y * map.width + x];
            let tex = match bw {
                BackwallKind::None => continue,
                BackwallKind::Earth => sprites.env.backwall_earth[(x * 3 + y * 7) % 2].clone(),
                BackwallKind::Bunker => sprites.env.backwall_bunker[(x + y) % 2].clone(),
                BackwallKind::BunkerWindow => sprites.env.backwall_window.clone(),
            };
            let pos = TileMap::tile_to_world(x, y);
            commands.spawn((
                LevelEntity,
                Sprite {
                    image: tex,
                    custom_size: Some(Vec2::splat(TILE_SIZE)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_BACKWALL),
            ));
        }
    }
}

/// Spawns exact level-authored props (palms, bushes, indoor drums/crates, rooftop banners,
/// spawn transport truck, and overhanging ceiling vines) for 1-to-1 maps like `Level1a`.
fn spawn_explicit_decor(
    commands: &mut Commands,
    sprites: &GameSprites,
    map: &TileMap,
    tile_entities: &HashMap<(usize, usize), Entity>,
    decor: &[DecorPlacement],
) {
    for &item in decor {
        let world_pos = TileMap::tile_to_world(item.tile_x, item.tile_y);
        let floor_y = world_pos.y - TILE_SIZE * 0.5;
        let (tex, size, y_center, z) = match item.kind {
            DecorKind::PalmTall => {
                let s = Vec2::new(48.0, if item.flip_x { 99.0 } else { 94.0 });
                (
                    sprites.env.palm_tall.clone(),
                    s,
                    floor_y + s.y * 0.5 - 2.0,
                    Z_DECOR_BG + 0.1,
                )
            }
            DecorKind::PalmShort => {
                let s = Vec2::new(39.0, 76.0);
                (
                    sprites.env.palm_short.clone(),
                    s,
                    floor_y + s.y * 0.5 - 2.0,
                    Z_DECOR_BG - 0.5,
                )
            }
            DecorKind::Bush => {
                let s = Vec2::new(18.0, 14.0);
                (
                    sprites.env.bush.clone(),
                    s,
                    floor_y + s.y * 0.5 - 1.0,
                    Z_DECOR_BG + 0.5,
                )
            }
            DecorKind::BgDrums => {
                let s = Vec2::splat(16.0);
                (
                    sprites.env.bg_drums.clone(),
                    s,
                    world_pos.y,
                    Z_DECOR_BG + 0.3,
                )
            }
            DecorKind::BgCrate => {
                let s = Vec2::splat(16.0);
                (
                    sprites.env.bg_crate.clone(),
                    s,
                    world_pos.y,
                    Z_DECOR_BG + 0.2,
                )
            }
            DecorKind::OutpostBanner => {
                let s = Vec2::new(20.0, 26.0);
                (
                    sprites.env.outpost_banner.clone(),
                    s,
                    floor_y + s.y * 0.5 - 1.0,
                    Z_DECOR_BG + 0.3,
                )
            }
            DecorKind::SignPost => {
                let s = Vec2::new(11.0, 16.0);
                (
                    sprites.env.sign_post.clone(),
                    s,
                    floor_y + s.y * 0.5 - 1.0,
                    Z_DECOR_BG + 0.45,
                )
            }
            DecorKind::SkullSpike => {
                let s = Vec2::new(14.0, 22.0);
                (
                    sprites.env.skull_spike.clone(),
                    s,
                    floor_y + s.y * 0.5 - 1.0,
                    Z_DECOR_BG + 0.45,
                )
            }
            DecorKind::SpawnTruck => {
                let s = Vec2::new(91.0, 53.0);
                (
                    sprites.env.spawn_truck.clone(),
                    s,
                    floor_y + s.y * 0.5 - 1.0,
                    Z_DECOR_BG + 0.4,
                )
            }
        };
        let rect = match item.kind {
            // Trim the curved roots of the distant palms for a straighter silhouette.
            DecorKind::PalmShort => Some(Rect::new(0.0, 0.0, 41.0, 76.0)),
            DecorKind::Bush => Some(Rect::new(0.0, 0.0, 18.0, 16.0)),
            _ => None,
        };
        commands.spawn((
            LevelEntity,
            DestructibleProp::new(item.kind),
            Sprite {
                image: tex,
                flip_x: item.flip_x,
                rect,
                custom_size: Some(size),
                ..default()
            },
            Transform::from_xyz(world_pos.x, y_center, z),
        ));
    }

    // Attach hanging green jungle vines as children of their parent TileVisual so they vanish
    // cleanly if the tile gets blown up (never floating in mid-air over craters!).
    for y in 1..map.height.saturating_sub(1) {
        for x in 1..map.width.saturating_sub(1) {
            let Some(&tile_ent) = tile_entities.get(&(x, y)) else {
                continue;
            };
            let kind = map.get_kind(x as i32, y as i32);
            let below = map.get_kind(x as i32, y as i32 - 1);
            let noise = terrain_noise(x, y);
            if kind == TileKind::GrassDirt && below.is_solid() {
                let at_edge = [-1, 1].iter().any(|dx| {
                    !matches!(
                        map.get_kind(x as i32 + dx, y as i32),
                        TileKind::Dirt | TileKind::GrassDirt
                    )
                });
                if !at_edge && !(noise >> 6).is_multiple_of(4) {
                    continue;
                }
                let is_u_loop = (noise >> 4).is_multiple_of(3);
                let (tex, size, dy) = if is_u_loop {
                    (sprites.env.vine_short.clone(), Vec2::new(20.0, 12.0), 2.0)
                } else {
                    (sprites.env.vine_long.clone(), Vec2::new(16.0, 16.0), 0.0)
                };
                commands.entity(tile_ent).with_children(|p| {
                    p.spawn((
                        Sprite {
                            image: tex,
                            flip_x: noise & 0x100 != 0,
                            custom_size: Some(size),
                            ..default()
                        },
                        Transform::from_xyz(0.0, dy, 0.18),
                    ));
                });
            } else if matches!(kind, TileKind::GrassDirt | TileKind::Dirt | TileKind::Stone)
                && below == TileKind::Empty
                && noise.is_multiple_of(3)
            {
                let long = (x + y) % 2 == 0;
                let (tex, h) = if long {
                    (sprites.env.vine_long.clone(), 14.0)
                } else {
                    (sprites.env.vine_short.clone(), 9.0)
                };
                commands.entity(tile_ent).with_children(|p| {
                    p.spawn((
                        Sprite {
                            image: tex,
                            flip_x: x % 2 == 1,
                            custom_size: Some(Vec2::new(16.0, h)),
                            ..default()
                        },
                        Transform::from_xyz(0.0, -TILE_SIZE * 0.5 - h * 0.5 + 1.0, 0.25),
                    ));
                });
            }
        }
    }
}

/// Places purely decorative tropical palms, bushes, hanging vines, background drums/crates,
/// and rooftop outpost banners based on the level geometry.
fn spawn_environment_decor(
    commands: &mut Commands,
    sprites: &GameSprites,
    map: &TileMap,
    backwalls: &[BackwallKind],
    player_spawn: Vec2,
    helicopter_pos: Vec2,
) {
    let mut placed_palm_xs: Vec<i32> = Vec::new();

    for y in 1..map.height.saturating_sub(3) {
        for x in 1..map.width.saturating_sub(1) {
            let ix = x as i32;
            let iy = y as i32;
            let kind = map.get_kind(ix, iy);
            let above = map.get_kind(ix, iy + 1);
            let below = map.get_kind(ix, iy - 1);
            let hash = (x * 37 + y * 53 + x * y * 11) % 100;
            let world_pos = TileMap::tile_to_world(x, y);

            // 1. Lush tropical palm trees, ferns & grey drum stacks on open sunlit GrassDirt turf
            if kind == TileKind::GrassDirt
                && above == TileKind::Empty
                && backwalls[(y + 1) * map.width + x] == BackwallKind::None
            {
                let clear_sky = map.get_kind(ix, iy + 2) == TileKind::Empty
                    && map.get_kind(ix, iy + 3) == TileKind::Empty
                    && map.get_kind(ix, iy + 4) == TileKind::Empty;
                let away_from_lz = (world_pos.x - helicopter_pos.x).abs() > 36.0;
                let spaced_from_palms = placed_palm_xs.iter().all(|&px| (ix - px).abs() >= 4);

                if clear_sky && away_from_lz && spaced_from_palms && hash < 68 {
                    placed_palm_xs.push(ix);
                    let tall = (x + y) % 2 == 0;
                    let (tex, size) = if tall {
                        (sprites.env.palm_tall.clone(), Vec2::new(58.0, 86.0))
                    } else {
                        (sprites.env.palm_short.clone(), Vec2::new(48.0, 68.0))
                    };
                    commands.spawn((
                        LevelEntity,
                        Sprite {
                            image: tex,
                            flip_x: (x + y) % 3 == 0,
                            custom_size: Some(size),
                            ..default()
                        },
                        Transform::from_xyz(
                            world_pos.x,
                            world_pos.y + TILE_SIZE * 0.5 + size.y * 0.5 - 2.0,
                            Z_DECOR_BG,
                        ),
                    ));
                } else if (world_pos.x - player_spawn.x).abs() > 14.0 && (68..86).contains(&hash) {
                    commands.spawn((
                        LevelEntity,
                        Sprite {
                            image: sprites.env.bush.clone(),
                            flip_x: x % 2 == 0,
                            custom_size: Some(Vec2::new(24.0, 16.0)),
                            ..default()
                        },
                        Transform::from_xyz(
                            world_pos.x,
                            world_pos.y + TILE_SIZE * 0.5 + 7.0,
                            Z_DECOR_BG + 0.5,
                        ),
                    ));
                } else if (world_pos.x - player_spawn.x).abs() > 28.0
                    && away_from_lz
                    && (86..96).contains(&hash)
                {
                    // Iconic Broforce grey steel drum stack along cliff ledges (matches ref_max.jpg!)
                    commands.spawn((
                        LevelEntity,
                        Sprite {
                            image: sprites.env.bg_drums.clone(),
                            flip_x: x % 2 == 0,
                            custom_size: Some(Vec2::splat(16.0)),
                            ..default()
                        },
                        Transform::from_xyz(world_pos.x, world_pos.y + TILE_SIZE, Z_DECOR_BG + 0.4),
                    ));
                }
            }

            // 2. Hanging mossy vines under exposed ceilings / overhangs
            if matches!(kind, TileKind::GrassDirt | TileKind::Dirt | TileKind::Stone)
                && below == TileKind::Empty
                && hash % 3 == 0
            {
                let long = hash % 2 == 0;
                let (tex, h) = if long {
                    (sprites.env.vine_long.clone(), 14.0)
                } else {
                    (sprites.env.vine_short.clone(), 9.0)
                };
                commands.spawn((
                    LevelEntity,
                    Sprite {
                        image: tex,
                        flip_x: x % 2 == 1,
                        custom_size: Some(Vec2::new(16.0, h)),
                        ..default()
                    },
                    Transform::from_xyz(
                        world_pos.x,
                        world_pos.y - TILE_SIZE * 0.5 - h * 0.5 + 1.0,
                        Z_OVERHANG,
                    ),
                ));
            }

            // 3. Background bunker props (grey industrial drums & warm wooden supply crates)
            if kind == TileKind::Empty
                && below.is_solid()
                && matches!(
                    backwalls[y * map.width + x],
                    BackwallKind::Bunker | BackwallKind::BunkerWindow
                )
                && hash % 3 == 0
            {
                let tex = if hash % 2 == 0 {
                    sprites.env.bg_drums.clone()
                } else {
                    sprites.env.bg_crate.clone()
                };
                commands.spawn((
                    LevelEntity,
                    Sprite {
                        image: tex,
                        flip_x: x % 2 == 0,
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_xyz(world_pos.x, world_pos.y, Z_DECOR_BG),
                ));
            }

            // 4. Outpost rooftop banners on exposed stone battlements
            if kind == TileKind::Stone
                && above == TileKind::Empty
                && map.get_kind(ix, iy + 2) == TileKind::Empty
                && backwalls[(y + 1) * map.width + x] == BackwallKind::None
                && (world_pos.x - helicopter_pos.x).abs() > 36.0
                && (!map.get_kind(ix - 1, iy).is_solid() || !map.get_kind(ix + 1, iy).is_solid())
            {
                commands.spawn((
                    LevelEntity,
                    Sprite {
                        image: sprites.env.outpost_banner.clone(),
                        custom_size: Some(Vec2::new(20.0, 26.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        world_pos.x,
                        world_pos.y + TILE_SIZE * 0.5 + 12.0,
                        Z_DECOR_BG,
                    ),
                ));
            }
        }
    }
}

fn spawn_parallax_backdrop(
    commands: &mut Commands,
    sprites: &GameSprites,
    world_w: f32,
    world_h: f32,
    biome: Biome,
    scenery: &[SceneryPlacement],
    exact_doodads: bool,
) {
    // Distinct atmospheric palette per campaign biome while preserving crisp sky-vs-terrain contrast
    let (sky_tint, mtn_tint, tree_tint) = match biome {
        Biome::TropicalDay => (Color::WHITE, Color::WHITE, Color::WHITE),
        Biome::FortressDusk => (
            Color::srgb(0.96, 0.8, 0.84),
            Color::srgb(0.86, 0.72, 0.84),
            Color::srgb(0.78, 0.68, 0.8),
        ),
        Biome::SawmillAmber => (
            Color::srgb(1.0, 0.9, 0.72),
            Color::srgb(0.92, 0.82, 0.68),
            Color::srgb(0.78, 0.72, 0.56),
        ),
        Biome::QuarryCanyon => (
            Color::srgb(1.0, 0.84, 0.74),
            Color::srgb(0.96, 0.68, 0.58),
            Color::srgb(0.84, 0.58, 0.5),
        ),
        Biome::NightOps => (
            Color::srgb(0.32, 0.42, 0.66),
            Color::srgb(0.28, 0.36, 0.58),
            Color::srgb(0.22, 0.3, 0.48),
        ),
        Biome::SunsetDocks => (
            Color::srgb(1.0, 0.72, 0.58),
            Color::srgb(0.88, 0.58, 0.62),
            Color::srgb(0.68, 0.48, 0.58),
        ),
        Biome::VolcanicPass => (
            Color::srgb(1.0, 0.56, 0.36),
            Color::srgb(0.82, 0.38, 0.32),
            Color::srgb(0.54, 0.28, 0.26),
        ),
        Biome::PowerGrid => (
            Color::srgb(0.38, 0.64, 0.78),
            Color::srgb(0.28, 0.48, 0.64),
            Color::srgb(0.2, 0.36, 0.5),
        ),
        Biome::FortifiedHarbor => (
            Color::srgb(0.64, 0.72, 0.86),
            Color::srgb(0.5, 0.58, 0.74),
            Color::srgb(0.38, 0.46, 0.6),
        ),
        Biome::SkyCitadel => (
            Color::srgb(0.96, 0.88, 1.0),
            Color::srgb(0.76, 0.72, 0.94),
            Color::srgb(0.58, 0.6, 0.84),
        ),
    };

    let sky_h = (world_h + 360.0).max(768.0);
    if !scenery.is_empty() {
        spawn_jungle_scenery(commands, sprites, scenery, world_w, sky_h);
        return;
    }
    let strip_w = 512.0;
    let count = ((world_w / strip_w).ceil() as i32) + 2;
    let sky_z = if exact_doodads {
        Z_BG_FAR - 50.0
    } else {
        Z_BG_FAR
    };
    for i in -1..count {
        let bx = i as f32 * strip_w + strip_w * 0.5;
        let mut layers = vec![(
            &sprites.bg_sky,
            sky_tint,
            sky_h,
            sky_h * 0.5 - 64.0,
            0.1,
            sky_z,
        )];
        if !exact_doodads {
            layers.push((&sprites.bg_mountains, mtn_tint, 300.0, 222.0, 0.2, Z_BG_MID));
            layers.push((&sprites.bg_trees, tree_tint, 288.0, 152.0, 0.4, Z_BG_NEAR));
        }
        for (tex, color, height, y, speed, z) in layers {
            let base = Vec2::new(bx, y);
            commands.spawn((
                LevelEntity,
                ParallaxLayer {
                    factor: Vec2::new(speed, 1.0),
                    base,
                },
                Sprite {
                    image: tex.clone(),
                    color,
                    custom_size: Some(Vec2::new(strip_w, height)),
                    ..default()
                },
                Transform::from_translation(base.extend(z)),
            ));
        }
    }
}

// Place independent silhouettes at the map anchors instead of tiling an opaque
// treeline across the entire gorge. The sky and the lower valley cover the gaps.
fn spawn_jungle_scenery(
    commands: &mut Commands,
    sprites: &GameSprites,
    scenery: &[SceneryPlacement],
    world_w: f32,
    sky_h: f32,
) {
    let sky = Color::srgb_u8(114, 210, 242);
    commands.spawn((
        LevelEntity,
        Sprite::from_color(sky, Vec2::new(world_w + 4.0 * TILE_SIZE, sky_h)),
        Transform::from_xyz(world_w * 0.5, sky_h * 0.5 - 64.0, Z_BG_FAR),
    ));
    for &SceneryPlacement { pos, kind, variant } in scenery {
        let mut sprite = Sprite {
            flip_x: variant == 1,
            ..default()
        };
        let (speed, offset, z) = match kind {
            Scenery::Cloud => {
                sprite.image = sprites.bg_sky.clone();
                sprite.rect = Some(Rect::new(20.0, 173.0, 134.0, 207.0));
                sprite.custom_size = Some(Vec2::new(114.0, 34.0));
                (
                    0.25,
                    Vec2::new(-world_w * 0.125, if variant == 1 { 86.0 } else { 60.0 }),
                    Z_BG_FAR + 1.0,
                )
            }
            Scenery::DistantTrees => {
                let sx = if variant == 1 { 136.0 } else { 0.0 };
                sprite.image = sprites.bg_mountains.clone();
                sprite.rect = Some(Rect::new(sx, 0.0, sx + 110.0, 118.0));
                sprite.custom_size = Some(Vec2::new(132.0, 142.0));
                (0.35, Vec2::new(-34.0, -4.0), Z_BG_MID - 2.0)
            }
            Scenery::Hill => {
                let sx = if pos.x < world_w * 0.25 { 256.0 } else { 0.0 };
                sprite.image = sprites.bg_hills.clone();
                sprite.rect = Some(Rect::new(sx, 116.0, sx + 250.0, 300.0));
                sprite.custom_size = Some(Vec2::new(262.0, 224.0));
                (0.62, Vec2::new(-20.0, -50.0), Z_BG_MID)
            }
            Scenery::Canopy => {
                let sx = if variant == 1 { 0.0 } else { 252.0 };
                sprite.image = sprites.bg_trees.clone();
                sprite.rect = Some(Rect::new(sx, 0.0, sx + 124.0, 140.0));
                sprite.custom_size = Some(Vec2::new(134.0, 145.0));
                (
                    0.82,
                    Vec2::new(0.0, if variant == 1 { -19.0 } else { -35.0 }),
                    Z_BG_NEAR,
                )
            }
            Scenery::Fern => {
                sprite.image = sprites.env.bush.clone();
                sprite.custom_size = Some(Vec2::new(26.0, 15.0));
                sprite.color = Color::srgb(0.66, 0.80, 0.90);
                (1.0, Vec2::ZERO, Z_DECOR_BG - 1.0)
            }
        };
        let factor = Vec2::splat(speed);
        let base = pos * factor + offset;
        commands.spawn((
            LevelEntity,
            ParallaxLayer { factor, base },
            sprite,
            Transform::from_translation(base.extend(z)),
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
    let camera = cam_tf.translation.truncate();
    for (layer, mut tf) in &mut layer_q {
        let pos = (layer.base + camera * (Vec2::ONE - layer.factor)).round();
        if pos != tf.translation.truncate() {
            tf.translation = pos.extend(tf.translation.z);
        }
    }
}

/// Applies tile destruction, explosion VFX, debris, hitstop, screen shake & SFX for every `ExplosionEvent`.
#[allow(clippy::too_many_arguments)]
fn apply_tile_explosions(
    mut commands: Commands,
    mut events: MessageReader<ExplosionEvent>,
    mut level_world: ResMut<LevelWorld>,
    mut dynamics: ResMut<WorldDynamics>,
    mut delayed_blasts: ResMut<DelayedBlasts>,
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

        // Spawn colliding shrapnel and play material-matched original tile-break SFX
        let mut broke_kind: Option<TileKind> = None;
        for res in results {
            if res.destroyed {
                let pos = TileMap::tile_to_world(res.x, res.y);
                spawn_tile_debris(&mut commands, &sprites, &mut progress, pos, res.old_kind, 4);
                if broke_kind.is_none() || matches!(res.old_kind, TileKind::Wood | TileKind::Stone)
                {
                    broke_kind = Some(res.old_kind);
                }
            }
        }
        if let Some(kind) = broke_kind {
            let clip = match kind {
                TileKind::Wood => sounds.tile_break_wood.clone(),
                TileKind::Stone => sounds.tile_break_stone.clone(),
                _ => sounds.tile_break_dirt.clone(),
            };
            sounds.play(&mut commands, clip, 0.35);
        }

        // Ignite surviving flammable wood/grass at the rim of destructive explosions
        if ev.damages_actors && ev.damage > 0 {
            fire::ignite_tiles_in_radius(
                &mut commands,
                &sprites,
                &mut dynamics,
                &level_world.map,
                ev.center,
                ev.radius + 10.0,
            );
            // Queue 2 staggered rim micro-blasts on major explosions for rolling Broforce cascades!
            if ev.radius >= 34.0 && delayed_blasts.0.len() < 12 {
                for step in 0..2 {
                    let angle = progress.range_f32(0.0, std::f32::consts::TAU);
                    let offset = Vec2::from_angle(angle) * (ev.radius * 0.58);
                    delayed_blasts.0.push(DelayedBlast {
                        timer: 0.055 + step as f32 * 0.055,
                        center: ev.center + offset,
                        radius: (ev.radius * 0.52).clamp(16.0, 24.0),
                        damage: (ev.damage / 3).max(18),
                    });
                }
            }
        }

        // Visual blast fireball + shockwave + sparks/smoke
        spawn_explosion_fx(&mut commands, &sprites, &mut progress, ev.center, ev.radius);

        // Trauma shake, directional camera punch & brief hitstop
        shake.add_trauma(ev.shake_intensity);
        let punch_dir = Vec2::from_angle(progress.range_f32(0.0, std::f32::consts::TAU));
        shake.add_kick(punch_dir * (ev.shake_intensity * 6.5));
        if ev.radius >= 34.0 {
            hitstop.trigger(0.032);
        }

        // Boom SFX
        sounds.play(&mut commands, sounds.explosion.clone(), 0.55);
    }
}

/// Syncs any tiles damaged or destroyed in `LevelWorld::map` AND updates their 4 orthogonal
/// neighbors so newly exposed crater edges automatically switch to crisp auto-tiled borders.
fn sync_dirty_tile_visuals(
    mut commands: Commands,
    mut level_world: ResMut<LevelWorld>,
    mut sprite_q: Query<(&mut Sprite, &mut Transform), With<TileVisual>>,
    children_q: Query<&Children>,
    sprites: Res<GameSprites>,
) {
    let dirty = level_world.map.take_dirty_tiles();
    if dirty.is_empty() {
        return;
    }

    let mut to_refresh: HashSet<(usize, usize)> = HashSet::with_capacity(dirty.len() * 5);
    for (x, y) in dirty {
        to_refresh.insert((x, y));
        for (dx, dy) in [(0i32, 1), (1, 0), (0, -1), (-1, 0)] {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if level_world.map.in_bounds(nx, ny) {
                to_refresh.insert((nx as usize, ny as usize));
            }
        }
        // Terrain pieces depend on 2-cell vertical chains (EarthTop/Middle/Earth).
        if level_world.map.in_bounds(x as i32, y as i32 + 2) {
            to_refresh.insert((x, y + 2));
        }
    }

    for (x, y) in to_refresh {
        let spec = tile_visual_spec(&sprites, &level_world.map, x, y);
        let existing = level_world.tile_entities.get(&(x, y)).copied();
        match (spec, existing) {
            (Some(spec), Some(entity)) => {
                if let Ok((mut sprite, mut tf)) = sprite_q.get_mut(entity) {
                    *sprite = spec.base.clone();
                    let pos = TileMap::tile_to_world(x, y) + spec.base_offset;
                    tf.translation = Vec3::new(pos.x, pos.y, spec.base_z);
                } else {
                    continue;
                }
                if let Ok(children) = children_q.get(entity) {
                    for child in children.iter() {
                        commands.entity(child).despawn();
                    }
                }
                attach_tile_extras(&mut commands, entity, &spec);
            }
            (Some(spec), None) => {
                let pos = TileMap::tile_to_world(x, y) + spec.base_offset;
                let entity = commands
                    .spawn((
                        LevelEntity,
                        TileVisual,
                        spec.base.clone(),
                        Transform::from_xyz(pos.x, pos.y, spec.base_z),
                    ))
                    .id();
                attach_tile_extras(&mut commands, entity, &spec);
                level_world.tile_entities.insert((x, y), entity);
            }
            (None, Some(entity)) => {
                commands.entity(entity).despawn();
                level_world.tile_entities.remove(&(x, y));
            }
            (None, None) => {}
        }
    }
}

struct TileVisualSpec {
    base: Sprite,
    base_offset: Vec2,
    base_z: f32,
    extras: Vec<(Handle<Image>, Vec2, f32)>,
}

fn spawn_tile_visual(
    commands: &mut Commands,
    sprites: &GameSprites,
    map: &TileMap,
    x: usize,
    y: usize,
) -> Option<Entity> {
    let spec = tile_visual_spec(sprites, map, x, y)?;
    let pos = TileMap::tile_to_world(x, y) + spec.base_offset;
    let entity = commands
        .spawn((
            LevelEntity,
            TileVisual,
            spec.base.clone(),
            Transform::from_xyz(pos.x, pos.y, spec.base_z),
        ))
        .id();
    attach_tile_extras(commands, entity, &spec);
    Some(entity)
}

fn attach_tile_extras(commands: &mut Commands, entity: Entity, spec: &TileVisualSpec) {
    if spec.extras.is_empty() {
        return;
    }
    let base_offset = spec.base_offset;
    let base_z = spec.base_z;
    commands.entity(entity).with_children(|p| {
        for (image, offset, z) in &spec.extras {
            p.spawn((
                Sprite::from_image(image.clone()),
                Transform::from_xyz(
                    offset.x - base_offset.x,
                    offset.y - base_offset.y,
                    z - base_z,
                ),
            ));
        }
    });
}

fn pale_piece(p: &L1Piece) -> TileVisualSpec {
    TileVisualSpec {
        base: Sprite::from_image(p.image.clone()),
        base_offset: p.offset,
        base_z: Z_TILES,
        extras: Vec::new(),
    }
}

fn tile_visual_spec(
    sprites: &GameSprites,
    map: &TileMap,
    x: usize,
    y: usize,
) -> Option<TileVisualSpec> {
    let cell = map.get(x as i32, y as i32);
    let raw = cell.terrain;
    if !cell.is_damaged() {
        if raw == 1 && !sprites.l1.dirt_solid_deeps.is_empty() {
            return earth_visual_spec(sprites, map, x, y);
        }
        if raw == 4
            && let Some(bridge) = &sprites.l1.bridge
        {
            return Some(pale_piece(bridge));
        }
        if raw == 6 && !sprites.l1.ladders.is_empty() {
            let idx = (x * y) % sprites.l1.ladders.len();
            return Some(pale_piece(&sprites.l1.ladders[idx]));
        }
    }
    let (sprite, z) = tile_visual(sprites, map, x, y)?;
    Some(TileVisualSpec {
        base: sprite,
        base_offset: Vec2::ZERO,
        base_z: z,
        extras: Vec::new(),
    })
}

fn ground_type(map: &TileMap, x: i32, y: i32) -> u8 {
    match map.terrain_at(x, y) {
        1 => match ground_type(map, x, y + 1) {
            0 | 5 | 7 | 10 | 11 => 1,
            1 | 2 => 2,
            _ => 0,
        },
        2 => {
            let above = ground_type(map, x, y + 1);
            if above == 5 {
                6
            } else if above == 6 || above == 7 {
                7
            } else {
                5
            }
        }
        4 => 12,
        6 => 16,
        7 => 3,
        8 => 18,
        9 => 8,
        16 => 26,
        18 => 33,
        21 => 42,
        43 => 69,
        _ => 4,
    }
}

fn is_solid_gt(gt: u8) -> bool {
    !matches!(gt, 3 | 4 | 8 | 16)
}

fn pseudo_random(x: usize, y: usize, seed: u32) -> f32 {
    let value = ((x as i64 * y as i64).abs() % (seed as i64 + 1)) as f32;
    value / seed as f32
}

fn pick_variant(list: &[L1Piece], x: usize, y: usize, salt: u32) -> Option<L1Piece> {
    if list.is_empty() {
        return None;
    }
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ salt.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    Some(list[(h as usize) % list.len()].clone())
}

/// Exact `DirtBlock.ShowForeground(true, false, false)` piece selection from REA.
fn earth_visual_spec(
    sprites: &GameSprites,
    map: &TileMap,
    x: usize,
    y: usize,
) -> Option<TileVisualSpec> {
    let l1 = &sprites.l1;
    let (ix, iy) = (x as i32, y as i32);
    let gt = ground_type(map, ix, iy);
    let g_above = ground_type(map, ix, iy + 1);
    let solid_above = is_solid_gt(g_above);
    let solid_below = is_solid_gt(ground_type(map, ix, iy - 1));
    let solid_left = is_solid_gt(ground_type(map, ix - 1, iy));
    let solid_right = is_solid_gt(ground_type(map, ix + 1, iy));

    let mut extras: Vec<(Handle<Image>, Vec2, f32)> = Vec::new();
    if !solid_above {
        if let Some(p) = pick_variant(&l1.dirt_top_edges_open, x, y, 11) {
            extras.push((p.image, p.offset, Z_TILES + 0.12));
        }
        if !solid_right && let Some(p) = pick_variant(&l1.dirt_right_edges_open, x, y, 12) {
            extras.push((p.image, p.offset, Z_TILES + 0.10));
        }
        if !solid_left && let Some(p) = pick_variant(&l1.dirt_left_edges_open, x, y, 13) {
            extras.push((p.image, p.offset, Z_TILES + 0.10));
        }
        if pseudo_random(x, y, 87) > 0.7 && !l1.dirt_top_decorations.is_empty() {
            let use_large = g_above == gt
                && pseudo_random(x, y, 73) > 0.5
                && !l1.dirt_top_decorations_large.is_empty();
            let list = if use_large {
                &l1.dirt_top_decorations_large
            } else {
                &l1.dirt_top_decorations
            };
            if let Some(p) = pick_variant(list, x, y, 14) {
                extras.push((p.image, p.offset, Z_TILES + 0.11));
            }
        }
    }
    if !solid_below
        && pseudo_random(x, y, 61) > 0.6
        && let Some(p) = pick_variant(&l1.dirt_bottom_decorations, x, y, 15)
    {
        extras.push((p.image, p.offset, Z_TILES + 0.05));
    }
    let centre = if !solid_above {
        pick_variant(&l1.dirt_solid_shallows, x, y, 21)
            .or_else(|| pick_variant(&l1.dirt_solid_deeps, x, y, 23))
    } else if pseudo_random(x, y, 92) > 0.93 {
        pick_variant(&l1.dirt_solid_deep_decorations, x, y, 22)
            .or_else(|| pick_variant(&l1.dirt_solid_deeps, x, y, 23))
    } else {
        pick_variant(&l1.dirt_solid_deeps, x, y, 23)
    }?;
    Some(TileVisualSpec {
        base: Sprite::from_image(centre.image),
        base_offset: centre.offset,
        base_z: Z_TILES,
        extras,
    })
}

fn spawn_l1_doodads(commands: &mut Commands, sprites: &GameSprites, doodads: &[DoodadPlacement]) {
    let l1 = &sprites.l1;
    for d in doodads {
        let placement = Vec2::new(
            d.x as f32 * TILE_SIZE + TILE_SIZE * 0.5,
            d.y as f32 * TILE_SIZE + TILE_SIZE * 0.5,
        );
        let (list, z): (&[L1Piece], f32) = match d.dtype {
            14 => (&l1.trees, Z_TILES - 0.6),
            13 => (&l1.tree_bushes, Z_TILES - 0.5),
            11 => (&l1.outdoor_doodads, Z_TILES - 0.5),
            12 => (&l1.indoor_doodads, Z_TILES - 0.5),
            46 => (&l1.crate_doodads, Z_TILES - 0.5),
            40 => (&l1.pure_evil_decor, Z_TILES - 0.5),
            28 => (&l1.scaffolding_background, Z_TILES - 0.7),
            19 => (&l1.trees_background, -30.0),
            20 => (&l1.tree_bushes_background, -30.0),
            41 => (&l1.foliage_background, -32.0),
            15 => (&l1.parallax3, -44.0),
            16 => (&l1.parallax2, -42.0),
            17 => (&l1.parallax1, -40.0),
            18 => (&l1.clouds, -46.0),
            _ => continue,
        };
        if let Some(p) = L1Sprites::variant(list, d.x, d.y, d.dtype, d.variation) {
            commands.spawn((
                LevelEntity,
                Sprite::from_image(p.image.clone()),
                Transform::from_xyz(placement.x + p.offset.x, placement.y + p.offset.y, z),
            ));
        }
    }
}

fn terrain_noise(x: usize, y: usize) -> u32 {
    let key = (x as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32).wrapping_mul(0x85eb_ca6b);
    let mixed = (key ^ (key >> 16)).wrapping_mul(0x7feb_352d);
    mixed ^ (mixed >> 15)
}

/// 4-way solid neighbor bitmask (N=1, E=2, S=4, W=8) for terrain auto-tiling.
pub fn tile_neighbor_mask(map: &TileMap, x: usize, y: usize) -> u8 {
    let ix = x as i32;
    let iy = y as i32;
    let mut mask = 0u8;
    if map.get_kind(ix, iy + 1).is_solid() {
        mask |= MASK_N;
    }
    if map.get_kind(ix + 1, iy).is_solid() {
        mask |= MASK_E;
    }
    if map.get_kind(ix, iy - 1).is_solid() {
        mask |= MASK_S;
    }
    if map.get_kind(ix - 1, iy).is_solid() {
        mask |= MASK_W;
    }
    mask
}

fn tile_visual(sprites: &GameSprites, map: &TileMap, x: usize, y: usize) -> Option<(Sprite, f32)> {
    let cell = map.get(x as i32, y as i32);
    let kind = cell.kind;
    if kind == TileKind::Empty {
        return None;
    }
    let damaged = cell.is_damaged();
    let mut mask = tile_neighbor_mask(map, x, y);
    let earth = matches!(kind, TileKind::Dirt | TileKind::GrassDirt);
    if earth {
        // A bridge supports the player, but leaves the cliff face exposed.
        for (dx, side) in [(-1, MASK_W), (1, MASK_E)] {
            if map.get_kind(x as i32 + dx, y as i32) == TileKind::Wood {
                mask &= !side;
            }
        }
    }

    let noise = terrain_noise(x, y);
    let env = &sprites.env;
    let mut sprite = Sprite::default();
    // A lone stone inside soil shows a rocky rim. Restore masonry as soon as
    // a neighbouring tile is destroyed, without changing collision or HP.
    let embedded = kind == TileKind::Stone
        && !damaged
        && mask == 15
        && [(0, 1), (1, 0), (0, -1), (-1, 0)]
            .into_iter()
            .all(|(dx, dy)| {
                matches!(
                    map.get_kind(x as i32 + dx, y as i32 + dy),
                    TileKind::Dirt | TileKind::GrassDirt
                )
            });
    let image = match (kind, damaged) {
        (TileKind::Empty, _) => unreachable!(),
        (TileKind::GrassDirt | TileKind::Dirt, true) => &env.dirt_cracked,
        (TileKind::GrassDirt, false) => &env.grass_tiles[mask as usize],
        (TileKind::Dirt, false) if mask == 15 => {
            // Prefer quiet soil, reserving fossil clusters for occasional deep cells.
            let index = match noise % 32 {
                0 if map.get_kind(x as i32, y as i32 + 1) == TileKind::Dirt => {
                    9 + ((noise >> 8) & 1) as usize
                }
                1..=10 => 3,
                11..=18 => 11,
                19..=23 => 0,
                _ => ((noise >> 8) % 9) as usize,
            };
            &env.dirt_inner[index]
        }
        (TileKind::Dirt, false) => &env.dirt_tiles[mask as usize],
        (TileKind::Stone, false) if embedded => {
            sprite.rect = Some(Rect::new(2.0, 2.0, 18.0, 18.0));
            &env.dirt_tiles[0]
        }
        (TileKind::Stone, false) => &env.stone_tiles[mask as usize],
        (TileKind::Stone, true) => &env.stone_cracked,
        (TileKind::Bedrock, _) => &env.bedrock,
        (TileKind::Wood, _) if mask & MASK_S == 0 => {
            sprite.flip_x = x.is_multiple_of(2);
            if damaged {
                sprite.color = Color::srgb(0.72, 0.72, 0.72);
            }
            &env.wood_bridge
        }
        (TileKind::Wood, false) => &env.wood_crate,
        (TileKind::Wood, true) => &env.wood_cracked,
        (TileKind::Ladder, _) => &env.ladder,
        (TileKind::Ice, _) => &sprites.tile_ice,
        (TileKind::Spikes, _) => &sprites.tile_spikes,
    };
    let exposed = earth && !damaged && (kind == TileKind::GrassDirt || mask != 15);
    let (size, z) = if embedded {
        (TILE_SIZE + 6.0, Z_TILES + 0.1)
    } else if exposed {
        (TILE_SIZE + 4.0, Z_TILES + 0.12)
    } else {
        (TILE_SIZE, Z_TILES)
    };
    sprite.image = image.clone();
    sprite.custom_size = Some(Vec2::splat(size));
    if earth {
        sprite.flip_x = mask & (MASK_W | MASK_E) == MASK_W | MASK_E && noise & 0x1000 != 0;
        sprite.flip_y = kind == TileKind::Dirt
            && mask != 15
            && mask & (MASK_N | MASK_S) == MASK_N | MASK_S
            && noise & 0x2000 != 0;
    }
    Some((sprite, z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_terrain_reproduces_original_ground_type_chain() {
        let mut map = TileMap::new(5, 8);
        for y in 0..5 {
            map.set_raw(2, y, TileKind::Dirt, 1);
        }
        // Surface -> EarthTop(0), next row -> EarthMiddle(1), deep rows -> Earth(2).
        assert_eq!(ground_type(&map, 2, 4), 0);
        assert_eq!(ground_type(&map, 2, 3), 1);
        assert_eq!(ground_type(&map, 2, 2), 2);
        assert_eq!(ground_type(&map, 2, 0), 2);
        // Stone maps to BrickTop/Middle/Brick (5/6/7).
        for y in 5..8 {
            map.set_raw(3, y, TileKind::Stone, 2);
        }
        assert_eq!(ground_type(&map, 3, 7), 5);
        assert_eq!(ground_type(&map, 3, 6), 6);
        assert_eq!(ground_type(&map, 3, 5), 7);
        // Out-of-bounds is empty and non-solid; ladder and background earth are non-solid.
        assert_eq!(ground_type(&map, 9, 9), 4);
        assert!(!is_solid_gt(16));
        assert!(!is_solid_gt(3));
        assert!(is_solid_gt(0));
    }

    #[test]
    fn doodad_variant_uses_explicit_index_or_stays_in_range() {
        let list: Vec<L1Piece> = (0..3)
            .map(|_| L1Piece {
                image: Handle::default(),
                offset: Vec2::ZERO,
            })
            .collect();
        let chosen = L1Sprites::variant(&list, 4, 7, 14, 2).unwrap();
        assert!(std::ptr::eq(chosen, &list[2]));
        // -1 (random) and out-of-range variations resolve inside the prefab array.
        for x in 0..12 {
            for y in 0..12 {
                let idx = L1Sprites::variant(&list, x, y, 14, -1).unwrap();
                assert!(list.iter().any(|p| std::ptr::eq(p, idx)));
                let idx = L1Sprites::variant(&list, x, y, 14, 99).unwrap();
                assert!(list.iter().any(|p| std::ptr::eq(p, idx)));
            }
        }
        assert!(L1Sprites::variant(&[], 0, 0, 14, 0).is_none());
    }

    #[test]
    fn neighbor_mask_detects_cardinal_solids() {
        let mut map = TileMap::new(5, 5);
        map.set(2, 2, TileKind::Dirt);
        assert_eq!(tile_neighbor_mask(&map, 2, 2), 0);

        map.set(2, 3, TileKind::Dirt);
        map.set(3, 2, TileKind::Stone);
        assert_eq!(tile_neighbor_mask(&map, 2, 2), MASK_N | MASK_E);

        map.set(2, 1, TileKind::Bedrock);
        map.set(1, 2, TileKind::Wood);
        assert_eq!(tile_neighbor_mask(&map, 2, 2), 15);
    }

    #[test]
    fn backwalls_fill_bunker_interiors_and_leave_open_sky_clear() {
        let lvl = build_level(0);
        let bw = compute_backwalls(&lvl.map);

        // Open sky at top row stays clear
        let top_y = lvl.map.height - 1;
        assert_eq!(bw[top_y * lvl.map.width + 5], BackwallKind::None);

        // Level 1 contains both recessed earth and bunker interior rooms
        let earth_count = bw.iter().filter(|&&b| b == BackwallKind::Earth).count();
        let bunker_count = bw
            .iter()
            .filter(|&&b| matches!(b, BackwallKind::Bunker | BackwallKind::BunkerWindow))
            .count();
        assert!(earth_count > 50, "expected earth backwalls behind cliffs");
        assert!(
            bunker_count > 20,
            "expected bunker backwalls inside guardhouses/towers"
        );
    }
}
