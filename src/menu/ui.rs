//! Overlay spawning and label formatting for Main, Pause, and Controls menus.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::save::{ControlAction, GameSettings, key_display_label};

use super::{MenuAssets, MenuOverlay, MenuState, MenuVisual, SHADOW_TILE_W, WORLD_H, WORLD_W};

fn spawn_menu_item_scaled(
    parent: &mut ChildSpawnerCommands,
    idx: usize,
    label: String,
    y: f32,
    selected: bool,
    scale: f32,
) {
    let color = if selected {
        Color::srgb(1.0, 0.88, 0.22)
    } else {
        Color::srgb(0.92, 0.94, 0.98)
    };
    let text = if selected {
        format!(">  {label}  <")
    } else {
        label
    };
    parent.spawn((
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(22.0),
            ..default()
        },
        TextColor(color),
        Transform::from_xyz(0.0, y, 710.0 + idx as f32 * 0.05).with_scale(Vec3::splat(scale)),
        MenuOverlay,
        MenuVisual::Item(idx),
    ));
}

fn spawn_menu_item(
    parent: &mut ChildSpawnerCommands,
    idx: usize,
    label: String,
    y: f32,
    selected: bool,
) {
    spawn_menu_item_scaled(parent, idx, label, y, selected, 0.50);
}

pub(super) fn control_row_label(
    idx: usize,
    settings: GameSettings,
    rebinding: Option<usize>,
) -> String {
    if let Some(&action) = ControlAction::ALL.get(idx) {
        if rebinding == Some(idx) {
            format!("{} :  [ PRESS KEY ... ]", action.label())
        } else {
            format!(
                "{} :  [ {} ]",
                action.label(),
                key_display_label(settings.keys.get(action))
            )
        }
    } else if idx == ControlAction::ALL.len() {
        "RESET DEFAULTS".to_string()
    } else {
        "BACK".to_string()
    }
}

pub(super) fn reset_label(state: &MenuState) -> String {
    let label = if state.asks_to_reset {
        "RESET PROGRESS: PRESS AGAIN"
    } else {
        "RESET PROGRESS"
    };
    label.to_string()
}

pub(super) fn spawn_main_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
) {
    commands.entity(cam).with_children(|p| {
        // Waving patriotic US flag backdrop + dark cinema vignette.
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            MenuOverlay,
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
                MenuOverlay,
                MenuVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.52),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        // Official BROFORCE logo (`MenuLogoAnimation` final frame).
        p.spawn((
            Sprite {
                image: assets.logo.clone(),
                custom_size: Some(Vec2::new(192.0, 100.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 66.0, 705.0),
            MenuOverlay,
            MenuVisual::Logo,
        ));
        // Dark arcade menu box behind options.
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.02, 0.08, 0.82),
                custom_size: Some(Vec2::new(290.0, 118.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -43.0, 706.0),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "PLAY CAMPAIGN".into(), 2.5, state.selected == 0);
        spawn_menu_item(
            p,
            1,
            "VERSUS (DEATHMATCH)".into(),
            -10.5,
            state.selected == 1,
        );
        spawn_menu_item(p, 2, "VERSUS (RACE)".into(), -23.5, state.selected == 2);
        spawn_menu_item(
            p,
            3,
            format!("MODE: < {} >", settings.mode.label()),
            -36.5,
            state.selected == 3,
        );
        spawn_menu_item(
            p,
            4,
            format!("VOLUME: < {}% >", settings.volume_pct),
            -49.5,
            state.selected == 4,
        );
        spawn_menu_item(p, 5, "CONTROLS".into(), -62.5, state.selected == 5);
        spawn_menu_item(p, 6, reset_label(state), -75.5, state.selected == 6);
        spawn_menu_item(p, 7, "QUIT".into(), -88.5, state.selected == 7);

        p.spawn((
            Text2d::new("ARROWS / WASD: SELECT   |   ENTER / Z / SPACE: CONFIRM"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.40)),
            MenuOverlay,
        ));
    });
}

pub(super) fn spawn_pause_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
    is_from_map: bool,
) {
    let mut last = vec!["RESTART MISSION", "MAIN MENU"];
    if is_from_map {
        last.insert(1, "RETURN TO MAP");
    }
    let height = 118.0 + 20.0 * last.len() as f32;
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.0, 0.04, 0.68),
                custom_size: Some(Vec2::new(WORLD_W + 160.0, WORLD_H + 160.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.05, 0.14, 0.92),
                custom_size: Some(Vec2::new(244.0, height)),
                ..default()
            },
            Transform::from_xyz(0.0, 75.0 - height / 2.0, 704.0),
            MenuOverlay,
        ));
        p.spawn((
            Text2d::new("PAUSED"),
            TextFont {
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 52.0, 709.0).with_scale(Vec3::splat(0.66)),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "RESUME".into(), 20.0, state.selected == 0);
        spawn_menu_item(
            p,
            1,
            format!("VOLUME: < {}% >", settings.volume_pct),
            0.0,
            state.selected == 1,
        );
        spawn_menu_item(p, 2, "CONTROLS".into(), -20.0, state.selected == 2);
        for (idx, label) in (3..).zip(last) {
            let y = 20.0 - 20.0 * idx as f32;
            spawn_menu_item(p, idx, label.into(), y, state.selected == idx);
        }
    });
}

pub(super) fn spawn_controls_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
    from_main_menu: bool,
) {
    commands.entity(cam).with_children(|p| {
        if from_main_menu {
            p.spawn((
                Sprite {
                    image: assets.flag.clone(),
                    custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 700.0),
                MenuOverlay,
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
                    MenuOverlay,
                    MenuVisual::FlagShadow(idx),
                ));
            }
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.02, 0.06, 0.72),
                custom_size: Some(Vec2::new(WORLD_W + 160.0, WORLD_H + 160.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.05, 0.14, 0.94),
                custom_size: Some(Vec2::new(310.0, 214.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 704.0),
            MenuOverlay,
        ));
        p.spawn((
            Text2d::new("CONTROLS"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 88.0, 709.0).with_scale(Vec3::splat(0.62)),
            MenuOverlay,
        ));
        for idx in 0..11 {
            let y = 64.0 - idx as f32 * 14.5;
            spawn_menu_item_scaled(
                p,
                idx,
                control_row_label(idx, settings, state.rebinding),
                y,
                state.selected == idx,
                0.45,
            );
        }
        p.spawn((
            Text2d::new("ENTER / SPACE: REBIND KEY   |   ESC: CANCEL / BACK"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.82, 0.92)),
            Transform::from_xyz(0.0, -98.0, 712.0).with_scale(Vec3::splat(0.38)),
            MenuOverlay,
        ));
    });
}
