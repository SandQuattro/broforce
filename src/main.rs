//! Broforce-like rewrite: exact Mission 1 backdrop plus playable Rambro.

mod assets;
mod level;
mod parallax;
mod player;
mod terrain;

use std::fs;

use bevy::{camera::ScalingMode, prelude::*, window::PrimaryWindow};

use assets::{L1Background, L1TerrainSprites, RambroSprites, local_assets_dir};
use level::parse_level;
use parallax::{
    ParallaxCamera, ParallaxXOffset, START_CAMERA, VIEW_HALF_WIDTH, spawn_background,
    update_parallax_layers,
};
use player::{follow_camera, spawn_player, update_bullets, update_player};
use terrain::{TerrainGrid, spawn_terrain};

const LEVEL_FILE: &str = "levels/level1a.full";

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Broforce".into(),
                        resolution: (1280, 720).into(),
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_systems(Startup, (maximize_window, setup))
        .add_systems(
            Update,
            (
                update_player,
                update_bullets,
                follow_camera,
                update_parallax_layers,
            )
                .chain(),
        )
        .run();
}

/// The original opens windowed and maximized: full screen width with a title bar.
fn maximize_window(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if let Ok(mut window) = windows.single_mut() {
        window.set_maximized(true);
    }
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let root = local_assets_dir();
    let level_text = fs::read_to_string(root.join(LEVEL_FILE))
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", root.join(LEVEL_FILE).display()));
    let level = parse_level(&level_text).expect("level1a.full must parse");
    let bg = L1Background::load(&root, &mut images);
    let terrain_art = L1TerrainSprites::load(&root, &mut images);
    let rambro = RambroSprites::load(&root, &mut images);
    let grid = TerrainGrid::from_level(&level);

    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            // CameraController.DefaultHalfWidth = 227 → 454 world units wide.
            scaling_mode: ScalingMode::FixedHorizontal {
                viewport_width: VIEW_HALF_WIDTH * 2.0,
            },
            ..OrthographicProjection::default_2d()
        }),
        ParallaxCamera,
        Transform::from_xyz(START_CAMERA.x, START_CAMERA.y, 0.0),
    ));

    spawn_background(&mut commands, &bg, &level.doodads, START_CAMERA);
    spawn_terrain(&mut commands, &terrain_art, &grid, &level);
    spawn_player(&mut commands, &rambro, &level);

    commands.insert_resource(bg);
    commands.insert_resource(terrain_art);
    commands.insert_resource(rambro);
    commands.insert_resource(grid);
    commands.insert_resource(ParallaxXOffset::default());
}
