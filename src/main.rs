//! Broforce-like rewrite: exact Mission 1 backdrop plus playable Rambro.

mod assets;
mod level;
mod parallax;
mod player;
mod terrain;

use std::fs;

use bevy::{
    camera::{ImageRenderTarget, RenderTarget, ScalingMode},
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PrimaryWindow,
};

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
                auto_screenshot,
            )
                .chain(),
        )
        .run();
}

/// Offscreen render target used when `BF_SCREENSHOT` is set: lets visual
/// parity checks work even while the macOS session screen is locked.
#[derive(Resource)]
struct OffscreenShot {
    handle: Handle<Image>,
    path: String,
}

fn auto_screenshot(
    mut commands: Commands,
    mut frames: Local<u32>,
    offscreen: Option<Res<OffscreenShot>>,
) {
    *frames += 1;
    if *frames != 30 {
        return;
    }
    if let Some(off) = offscreen {
        commands
            .spawn(Screenshot::image(off.handle.clone()))
            .observe(save_to_disk(off.path.clone()));
    } else if let Ok(path) = std::env::var("BF_SCREENSHOT") {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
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

    let offscreen = std::env::var("BF_SCREENSHOT").ok().map(|path| {
        let (w, h) = (1728u32, 990u32);
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        let target = RenderTarget::Image(ImageRenderTarget {
            handle: handle.clone(),
            scale_factor: 1.0,
        });
        commands.insert_resource(OffscreenShot { handle, path });
        target
    });

    let mut cam_cmd = commands.spawn((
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
    if let Some(target) = offscreen {
        cam_cmd.insert(target);
    }

    spawn_background(&mut commands, &bg, &level.doodads, START_CAMERA);
    spawn_terrain(&mut commands, &terrain_art, &grid, &level);
    spawn_player(&mut commands, &rambro, &level);
    info!(
        "DEBUG setup complete: level {}x{}, doodads {}",
        level.width,
        level.height,
        level.doodads.len()
    );

    commands.insert_resource(bg);
    commands.insert_resource(terrain_art);
    commands.insert_resource(rambro);
    commands.insert_resource(grid);
    commands.insert_resource(ParallaxXOffset::default());
}
