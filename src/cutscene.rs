//! Per-bro `BroIntroRoot` cutscene shown the first time a rescued bro joins.
//!
//! `cutscenes.assetbundle` holds `Intro_Bro_*` data (`heading`, `spriteTexture`,
//! `bark`, 1.0 s `animClip`) and the shared `flagUS` background. The original
//! plays it from `Player.SpawnHero` when a bro is in
//! `PlayerProgress.yetToBePlayedUnlockedHeroes` (delay 0.2 s).

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings};
use bevy::prelude::*;

use crate::assets::{HudSprites, bro_intros, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::parallax::ParallaxCamera;

const CUTSCENE_TIME: f32 = 1.0;
const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;

#[derive(Resource, Default)]
pub struct CutsceneQueue(pub Option<usize>);

#[derive(Resource, Default)]
pub struct CutsceneState {
    pub active: bool,
    pub timer: f32,
}

#[derive(Resource)]
pub struct SeenIntros(pub [bool; 48]);

impl Default for SeenIntros {
    fn default() -> Self {
        Self([false; 48])
    }
}

#[derive(Component)]
pub struct CutsceneOverlay;

fn load_image(path: &std::path::Path, images: &mut Assets<Image>) -> Option<Handle<Image>> {
    let (w, h, px) = read_rgba_file(path).ok()?;
    Some(images.add(rgba_to_image(w, h, px, false)))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn start_cutscene(
    mut commands: Commands,
    mut queue: ResMut<CutsceneQueue>,
    mut state: ResMut<CutsceneState>,
    mut images: ResMut<Assets<Image>>,
    hud: Option<Res<HudSprites>>,
    asset_server: Res<AssetServer>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    existing: Query<Entity, With<CutsceneOverlay>>,
) {
    let Some(id) = queue.0.take() else {
        return;
    };
    let Some(intro) = bro_intros::by_id(id) else {
        return;
    };
    let Ok(cam) = cam_q.single() else {
        return;
    };
    let root = local_assets_dir();
    let (Some(figure), Some(title)) = (
        load_image(&root.join(intro.figure), &mut images),
        load_image(&root.join(intro.title), &mut images),
    ) else {
        return;
    };
    for e in &existing {
        commands.entity(e).try_despawn();
    }
    let flag = bro_intros::CUTSCENE_FLAG.and_then(|p| load_image(&root.join(p), &mut images));
    let subtitle =
        bro_intros::CUTSCENE_SUBTITLE.and_then(|p| load_image(&root.join(p), &mut images));
    let white = hud
        .map(|h| h.white.clone())
        .unwrap_or_else(|| images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)));

    commands.entity(cam).with_children(|p| {
        // Flag background (z 575..590 stays strictly below FailOverlay 600..601).
        if let Some(flag) = flag.clone() {
            p.spawn((
                Sprite {
                    image: flag,
                    custom_size: Some(Vec2::new(WORLD_W, WORLD_H)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 575.0),
                CutsceneOverlay,
            ));
        }
        // Huge comic figure on the left.
        p.spawn((
            Sprite {
                image: figure,
                custom_size: Some(Vec2::splat(214.0)),
                ..default()
            },
            Transform::from_xyz(-90.0, 14.0, 577.0),
            CutsceneOverlay,
        ));
        // Red 3D title + blue "JOINS THE BATTLE!" subtitle on the right.
        let title_w = 190.0;
        p.spawn((
            Sprite {
                image: title.clone(),
                color: Color::srgb(0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(title_w, 48.0)),
                ..default()
            },
            Transform::from_xyz(87.0, 27.0, 578.0),
            CutsceneOverlay,
        ));
        p.spawn((
            Sprite {
                image: title,
                color: Color::srgba(0.925, 0.016, 0.082, 1.0),
                custom_size: Some(Vec2::new(title_w, 48.0)),
                ..default()
            },
            Transform::from_xyz(90.0, 30.0, 579.0),
            CutsceneOverlay,
        ));
        if let Some(subtitle) = subtitle {
            p.spawn((
                Sprite {
                    image: subtitle.clone(),
                    color: Color::srgb(0.0, 0.0, 0.0),
                    custom_size: Some(Vec2::new(190.0, 27.0)),
                    ..default()
                },
                Transform::from_xyz(92.0, -8.0, 578.0),
                CutsceneOverlay,
            ));
            p.spawn((
                Sprite {
                    image: subtitle,
                    color: Color::srgb(0.15, 0.4, 0.95),
                    custom_size: Some(Vec2::new(190.0, 27.0)),
                    ..default()
                },
                Transform::from_xyz(95.0, -5.0, 579.0),
                CutsceneOverlay,
            ));
        }
        // Letterboxing bars extending outward so taller aspect ratios never peek.
        let bar_h = 160.0;
        let top_inner = WORLD_H * 0.5 - 28.0;
        let bot_inner = -WORLD_H * 0.5 + 44.0;
        for (y, h) in [
            (top_inner + bar_h * 0.5, bar_h),
            (bot_inner - bar_h * 0.5, bar_h),
        ] {
            p.spawn((
                Sprite {
                    image: white.clone(),
                    color: Color::srgb(0.0, 0.0, 0.0),
                    custom_size: Some(Vec2::new(WORLD_W + 64.0, h)),
                    ..default()
                },
                Transform::from_xyz(0.0, y, 590.0),
                CutsceneOverlay,
            ));
        }
    });

    if let Some(bark) = intro.bark {
        let handle: Handle<AudioSource> = asset_server.load(format!("local/{bark}"));
        commands.spawn((AudioPlayer::new(handle), PlaybackSettings::DESPAWN));
    }
    state.active = true;
    state.timer = 0.0;
}

pub fn update_cutscene(
    time: Res<Time>,
    mut commands: Commands,
    mut state: ResMut<CutsceneState>,
    overlays: Query<Entity, With<CutsceneOverlay>>,
) {
    if !state.active {
        return;
    }
    state.timer += time.delta_secs();
    if state.timer >= CUTSCENE_TIME {
        state.active = false;
        state.timer = 0.0;
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
    }
}
