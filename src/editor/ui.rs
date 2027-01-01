//! `GameScreen::CustomCampaigns` browser (`MainMenu.TransitionToCustomCampaign`,
//! `MainMenu.LevelEditor`, `MainMenu.LoadProcGen`) and in-game HUD banners for
//! ProcGen Run and Editor Playtest.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, LocalInputSlots};
use crate::extra_modes::ExtraModeState;
use crate::flow::MissionFail;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::ParallaxCamera;
use crate::versus::VersusState;

use super::procgen::generate_procgen_level;
use super::storage;
use super::{CustomPlayMode, EditorState, THEME_NAMES};

const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;

#[derive(Component)]
pub struct CustomMenuOverlay;

#[derive(Component, Clone, Copy)]
pub(crate) enum CustomMenuVisual {
    FlagShadow(usize),
    Body,
    Status,
}

#[derive(Component)]
pub struct CustomPlayHud;

#[derive(Component, Clone, Copy)]
pub(crate) enum CustomHudText {
    Banner,
}

fn spawn_custom_menu_overlay(commands: &mut Commands, cam: Entity, assets: &MenuAssets) {
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            CustomMenuOverlay,
        ));
        for idx in 0..2 {
            p.spawn((
                Sprite {
                    image: assets.flag_shadows.clone(),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.22),
                    custom_size: Some(Vec2::new(SHADOW_TILE_W, WORLD_H * 1.16)),
                    ..default()
                },
                Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 0.0, 701.0 + idx as f32 * 0.1),
                CustomMenuOverlay,
                CustomMenuVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.62),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            CustomMenuOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.02, 0.08, 0.88),
                custom_size: Some(Vec2::new(374.0, 156.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -8.0, 704.0),
            CustomMenuOverlay,
        ));
        p.spawn((
            Text2d::new("LEVEL EDITOR & CUSTOM CAMPAIGNS"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 96.0, 710.0).with_scale(Vec3::splat(0.48)),
            CustomMenuOverlay,
        ));
        p.spawn((
            Text2d::new("BUILD LEVELS  |  PROCGEN RUN  |  CUSTOM .FULL PLAYLISTS"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.86, 0.98)),
            Transform::from_xyz(0.0, 78.0, 710.0).with_scale(Vec3::splat(0.40)),
            CustomMenuOverlay,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_xyz(0.0, 0.0, 711.0).with_scale(Vec3::splat(0.42)),
            CustomMenuOverlay,
            CustomMenuVisual::Body,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.42, 0.96, 0.56)),
            Transform::from_xyz(0.0, -72.0, 711.5).with_scale(Vec3::splat(0.38)),
            CustomMenuOverlay,
            CustomMenuVisual::Status,
        ));
        p.spawn((
            Text2d::new("ARROWS: SELECT  |  ENTER: PLAY / OPEN  |  [E] EDIT  |  [R] SEED  |  [D] DEL  |  [ESC] BACK"),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::srgb(0.74, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.36)),
            CustomMenuOverlay,
        ));
    });
}

/// Interactive `GameScreen::CustomCampaigns` browser + in-game banner for
/// ProcGen Run, Custom Campaigns, and Editor Playtest.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_custom_campaigns_menu(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<GameScreen>,
    mut editor: ResMut<EditorState>,
    (mut versus, mut extra, mut campaign, mut campaign_kind, mut fail): (
        ResMut<VersusState>,
        ResMut<ExtraModeState>,
        ResMut<CampaignState>,
        ResMut<CampaignKind>,
        ResMut<MissionFail>,
    ),
    (mut roster, mut input_slots): (Option<ResMut<CoopRoster>>, Option<ResMut<LocalInputSlots>>),
    assets: Option<Res<MenuAssets>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<CustomMenuOverlay>>,
    mut visuals: Query<(&CustomMenuVisual, &mut Transform, Option<&mut Text2d>)>,
    play_huds: Query<Entity, With<CustomPlayHud>>,
    mut hud_texts: Query<(&CustomHudText, &mut Text2d), Without<CustomMenuVisual>>,
) {
    // 1. In-game compact banner for ProcGen / Custom Campaign / Editor Playtest.
    let show_play_hud = *screen == GameScreen::Playing && editor.is_custom_play();
    if !show_play_hud {
        for e in &play_huds {
            commands.entity(e).try_despawn();
        }
    } else {
        if play_huds.is_empty()
            && let Ok(cam) = cam_q.single()
        {
            commands.entity(cam).with_children(|p| {
                p.spawn((
                    Text2d::new(""),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.96, 0.65)),
                    Transform::from_xyz(0.0, 114.0, 626.0).with_scale(Vec3::splat(0.38)),
                    CustomPlayHud,
                    CustomHudText::Banner,
                ));
            });
        }
        let banner = match editor.play_mode {
            CustomPlayMode::EditorPlaytest => {
                format!(
                    "EDITOR PLAYTEST ({}.full)  |  [F5] RETURN TO EDITOR",
                    editor.draft_name
                )
            }
            CustomPlayMode::ProcGen => {
                let biome = THEME_NAMES[editor.procgen_biome as usize % THEME_NAMES.len()];
                format!(
                    "PROCGEN STAGE {}  |  {}  |  SEED {}",
                    editor.procgen_stage, biome, editor.procgen_seed
                )
            }
            CustomPlayMode::CustomCampaign => {
                let name = editor
                    .custom_levels
                    .get(editor.custom_index)
                    .map_or("CUSTOM", |e| e.name.as_str());
                format!(
                    "CUSTOM CAMPAIGN  |  STAGE {}/{}  |  {}",
                    editor.custom_index + 1,
                    editor.custom_levels.len().max(1),
                    name.to_uppercase()
                )
            }
            CustomPlayMode::Off => String::new(),
        };
        for (_, mut text) in &mut hud_texts {
            if text.0 != banner {
                text.0 = banner.clone();
            }
        }
    }

    // 2. `GameScreen::CustomCampaigns` browser screen.
    if *screen != GameScreen::CustomCampaigns {
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        return;
    }

    if !editor.custom_loaded {
        editor.refresh_custom_levels();
    }
    if overlays.is_empty()
        && let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single())
    {
        spawn_custom_menu_overlay(&mut commands, cam, assets);
    }

    let dt = time.delta_secs().clamp(0.0, 0.05);
    editor.menu_anim_time += dt;

    // Visible rows: 0 = Level Editor, 1 = ProcGen Run, 2..2+shown = Custom Levels, last = Back.
    let shown_levels = editor.custom_levels.len().min(5);
    let total_rows = 3 + shown_levels;
    if editor.menu_selected >= total_rows {
        editor.menu_selected = 0;
    }

    // Ignore the key press that just transitioned onto this screen in the same frame.
    let allow_input = !screen.is_changed();
    let up =
        allow_input && (keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW));
    let down =
        allow_input && (keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS));
    let left =
        allow_input && (keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA));
    let right =
        allow_input && (keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD));
    let confirm = allow_input
        && (keys.just_pressed(KeyCode::Enter)
            || keys.just_pressed(KeyCode::KeyZ)
            || keys.just_pressed(KeyCode::Space));
    let esc = allow_input && keys.just_pressed(KeyCode::Escape);

    if esc {
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        *screen = GameScreen::ExtraModes;
        return;
    }
    if up {
        editor.menu_selected = (editor.menu_selected + total_rows - 1) % total_rows;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if down {
        editor.menu_selected = (editor.menu_selected + 1) % total_rows;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    }
    if editor.menu_selected == 1 {
        if left || right {
            editor.procgen_biome = if right {
                (editor.procgen_biome + 1) % 7
            } else {
                (editor.procgen_biome + 6) % 7
            };
            emit_sfx(&mut sfx, Sfx::TargetBeep);
        }
        if allow_input && keys.just_pressed(KeyCode::KeyR) {
            editor.procgen_seed = editor.procgen_seed.wrapping_add(97).max(1);
            editor.status_msg = format!("PROCGEN SEED -> {}", editor.procgen_seed);
            emit_sfx(&mut sfx, Sfx::TargetBeep);
        }
    }

    // Edit (`E`) or Delete (`D`) a selected custom level row.
    if editor.menu_selected >= 2 && editor.menu_selected < 2 + shown_levels {
        let lvl_idx = editor.menu_selected - 2;
        if allow_input
            && keys.just_pressed(KeyCode::KeyE)
            && let Some(entry) = editor.custom_levels.get(lvl_idx).cloned()
        {
            match storage::load_custom_level(&entry.path) {
                Ok(lvl) => {
                    editor.draft = lvl;
                    editor.draft_name = entry.name;
                    editor.stage_dirty = true;
                    editor.status_msg = "LOADED INTO LEVEL EDITOR".to_string();
                    *screen = GameScreen::Editor;
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                    return;
                }
                Err(err) => editor.status_msg = err,
            }
        }
        if allow_input
            && keys.just_pressed(KeyCode::KeyD)
            && let Some(entry) = editor.custom_levels.get(lvl_idx).cloned()
        {
            match storage::delete_custom_level(&entry.path) {
                Ok(()) => {
                    editor.status_msg = format!("DELETED {}.full", entry.name);
                    editor.refresh_custom_levels();
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                }
                Err(err) => editor.status_msg = err,
            }
        }
    }

    if confirm {
        emit_sfx(&mut sfx, Sfx::TargetLock);
        if editor.menu_selected == 0 {
            editor.stage_dirty = true;
            *screen = GameScreen::Editor;
            return;
        } else if editor.menu_selected == 1 {
            versus.stop();
            extra.stop();
            *campaign_kind = CampaignKind::WorldMap;
            campaign.index = 0;
            editor.procgen_stage = 1;
            editor.draft = generate_procgen_level(editor.procgen_seed, editor.procgen_biome);
            editor.play_mode = CustomPlayMode::ProcGen;
            if let Some(r) = roster.as_deref_mut() {
                *r = CoopRoster::with_players(1, 1);
            }
            if let Some(slots) = input_slots.as_deref_mut() {
                *slots = LocalInputSlots::single_player();
            }
            fail.restart = true;
            *screen = GameScreen::Playing;
            return;
        } else if editor.menu_selected < 2 + shown_levels {
            let lvl_idx = editor.menu_selected - 2;
            versus.stop();
            extra.stop();
            *campaign_kind = CampaignKind::WorldMap;
            campaign.index = 0;
            editor.custom_index = lvl_idx;
            editor.play_mode = CustomPlayMode::CustomCampaign;
            if let Some(r) = roster.as_deref_mut() {
                *r = CoopRoster::with_players(1, 1);
            }
            if let Some(slots) = input_slots.as_deref_mut() {
                *slots = LocalInputSlots::single_player();
            }
            fail.restart = true;
            *screen = GameScreen::Playing;
            return;
        } else {
            *screen = GameScreen::ExtraModes;
            return;
        }
    }

    let biome_lbl = THEME_NAMES[editor.procgen_biome as usize % THEME_NAMES.len()];
    let mut rows = vec![
        format!("OPEN LEVEL EDITOR  ({}.full)", editor.draft_name),
        format!(
            "PROCGEN RUN  < {} | SEED {} >",
            biome_lbl, editor.procgen_seed
        ),
    ];
    for entry in editor.custom_levels.iter().take(shown_levels) {
        let th = THEME_NAMES[entry.theme as usize % THEME_NAMES.len()];
        rows.push(format!(
            "PLAY CUSTOM: {}  [{}]",
            entry.name.to_uppercase(),
            th
        ));
    }
    rows.push("BACK".to_string());

    let body = rows
        .iter()
        .enumerate()
        .map(|(i, label)| {
            if i == editor.menu_selected {
                format!(">  {label}  <")
            } else {
                format!("   {label}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    let scroll = (editor.menu_anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    for (vis, mut tf, text) in &mut visuals {
        match *vis {
            CustomMenuVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            CustomMenuVisual::Body => {
                if let Some(mut t) = text
                    && t.0 != body
                {
                    t.0 = body.clone();
                }
            }
            CustomMenuVisual::Status => {
                if let Some(mut t) = text
                    && t.0 != editor.status_msg
                {
                    t.0 = editor.status_msg.clone();
                }
            }
        }
    }
}
