//! `GameScreen::ExtraModes` menu (Explosion Run, Suicide Horde, Film Mode)
//! and compact in-game HUD overlays for all three extra modes.

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, LocalInputSlots};
use crate::flow::MissionFail;
use crate::level::{CampaignKind, CampaignState, RACE_COURSES, VERSUS_ARENAS};
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::ParallaxCamera;
use crate::versus::VersusState;

use super::{ExtraModeKind, ExtraModeState, FilmModeState};

const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;

#[derive(Component)]
pub struct ExtraModesOverlay;

#[derive(Component, Clone, Copy)]
pub(crate) enum ExtraMenuVisual {
    FlagShadow(usize),
    Body,
}

#[derive(Component)]
pub struct ExtraModeHud;

#[derive(Component, Clone, Copy)]
pub(crate) enum ExtraHudVisual {
    Banner,
    SubBanner,
}

fn spawn_extra_modes_overlay(commands: &mut Commands, cam: Entity, assets: &MenuAssets) {
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            ExtraModesOverlay,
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
                ExtraModesOverlay,
                ExtraMenuVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.56),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            ExtraModesOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.02, 0.08, 0.86),
                custom_size: Some(Vec2::new(360.0, 150.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -8.0, 704.0),
            ExtraModesOverlay,
        ));
        p.spawn((
            Text2d::new("EXTRA MODES"),
            TextFont {
                font_size: FontSize::Px(36.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.86, 0.20)),
            Transform::from_xyz(0.0, 96.0, 710.0).with_scale(Vec3::splat(0.54)),
            ExtraModesOverlay,
        ));
        p.spawn((
            Text2d::new("EXPLOSION RUN | SUICIDE HORDE | FILM MODE | LEVEL EDITOR"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.86, 0.98)),
            Transform::from_xyz(0.0, 76.0, 710.0).with_scale(Vec3::splat(0.40)),
            ExtraModesOverlay,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(20.0),
                ..default()
            },
            TextColor(Color::WHITE),
            Transform::from_xyz(0.0, -6.0, 711.0).with_scale(Vec3::splat(0.44)),
            ExtraModesOverlay,
            ExtraMenuVisual::Body,
        ));
        p.spawn((
            Text2d::new("ARROWS: SELECT / CHANGE COURSE   |   ENTER / Z: PLAY   |   [ESC] BACK"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.74, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.38)),
            ExtraModesOverlay,
        ));
    });
}

/// Interactive `GameScreen::ExtraModes` menu for launching Explosion Run,
/// Suicide Horde, or Film Mode.
#[allow(clippy::too_many_arguments)]
pub fn update_extra_modes_menu(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<GameScreen>,
    mut extra: ResMut<ExtraModeState>,
    mut film: ResMut<FilmModeState>,
    mut versus: ResMut<VersusState>,
    mut campaign: ResMut<CampaignState>,
    mut campaign_kind: ResMut<CampaignKind>,
    mut fail: ResMut<MissionFail>,
    (mut roster, mut input_slots): (Option<ResMut<CoopRoster>>, Option<ResMut<LocalInputSlots>>),
    assets: Option<Res<MenuAssets>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<ExtraModesOverlay>>,
    mut visuals: Query<(&ExtraMenuVisual, &mut Transform, Option<&mut Text2d>)>,
) {
    if *screen != GameScreen::ExtraModes {
        if !overlays.is_empty() {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }

    if overlays.is_empty()
        && let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single())
    {
        spawn_extra_modes_overlay(&mut commands, cam, assets);
    }

    let dt = time.delta_secs().clamp(0.0, 0.05);
    extra.menu_anim_time += dt;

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
        *screen = GameScreen::MainMenu;
        return;
    }
    if up {
        extra.menu_selected = (extra.menu_selected + 4) % 5;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if down {
        extra.menu_selected = (extra.menu_selected + 1) % 5;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    }
    if extra.menu_selected == 0 && (left || right) {
        let n = RACE_COURSES.len().max(1);
        extra.explosion_pick = if right {
            (extra.explosion_pick + 1) % n
        } else {
            (extra.explosion_pick + n - 1) % n
        };
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if extra.menu_selected == 1 && (left || right) {
        let n = VERSUS_ARENAS.len().max(1);
        extra.horde_pick = if right {
            (extra.horde_pick + 1) % n
        } else {
            (extra.horde_pick + n - 1) % n
        };
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    }

    if confirm {
        emit_sfx(&mut sfx, Sfx::TargetLock);
        match extra.menu_selected {
            0 => {
                versus.stop();
                film.exit();
                let pick = extra.explosion_pick;
                extra.start_explosion_run(pick);
                if let Some(r) = roster.as_deref_mut() {
                    *r = CoopRoster::with_players(1, 1);
                }
                if let Some(slots) = input_slots.as_deref_mut() {
                    *slots = LocalInputSlots::single_player();
                }
                fail.restart = true;
                *screen = GameScreen::Playing;
                return;
            }
            1 => {
                versus.stop();
                film.exit();
                let pick = extra.horde_pick;
                extra.start_suicide_horde(pick);
                if let Some(r) = roster.as_deref_mut() {
                    *r = CoopRoster::with_players(1, 1);
                }
                if let Some(slots) = input_slots.as_deref_mut() {
                    *slots = LocalInputSlots::single_player();
                }
                fail.restart = true;
                *screen = GameScreen::Playing;
                return;
            }
            2 => {
                versus.stop();
                extra.stop();
                *campaign_kind = CampaignKind::WorldMap;
                campaign.index = 0;
                film.enter();
                if let Some(r) = roster.as_deref_mut() {
                    *r = CoopRoster::with_players(1, 1);
                }
                fail.restart = true;
                *screen = GameScreen::Playing;
                return;
            }
            3 => {
                *screen = GameScreen::CustomCampaigns;
                return;
            }
            _ => {
                *screen = GameScreen::MainMenu;
                return;
            }
        }
    }

    let rows = [
        format!(
            "EXPLOSION RUN  < COURSE {}/{} >",
            extra.explosion_pick + 1,
            RACE_COURSES.len().max(1)
        ),
        format!(
            "SUICIDE HORDE  < ARENA {}/{} >",
            extra.horde_pick + 1,
            VERSUS_ARENAS.len().max(1)
        ),
        "FILM MODE  (CINEMA CAMERA / F9 ANYTIME)".to_string(),
        "LEVEL EDITOR / CUSTOM CAMPAIGNS / PROCGEN".to_string(),
        "BACK".to_string(),
    ];
    let mut lines = Vec::with_capacity(8);
    for (i, label) in rows.iter().enumerate() {
        if i == extra.menu_selected {
            lines.push(format!(">  {label}  <"));
        } else {
            lines.push(format!("   {label}"));
        }
    }
    lines.push(String::new());
    let desc = match extra.menu_selected {
        0 => "OUTRUN THE TRAILING BLAST WALL TO THE HELICOPTER!",
        1 => "SURVIVE ESCALATING WAVES OF SUICIDE BOMBERS!",
        2 => "[C] FREE CAM  [ / ] ZOOM  [0-3] SPEED  [H] HUD  [L] BARS",
        3 => "BUILD LEVELS, PLAY CUSTOM .FULL MAPS, OR RUN PROCGEN!",
        _ => "RETURN TO MAIN MENU",
    };
    lines.push(desc.to_string());
    let body = lines.join("\n");

    let scroll = (extra.menu_anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    for (vis, mut tf, text) in &mut visuals {
        match *vis {
            ExtraMenuVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            ExtraMenuVisual::Body => {
                if let Some(mut t) = text
                    && t.0 != body
                {
                    t.0 = body.clone();
                }
            }
        }
    }
}

/// Renders compact top HUD status banners for Explosion Run, Suicide Horde,
/// and Film Mode while playing.
#[allow(clippy::too_many_arguments)]
pub fn update_extra_mode_hud(
    mut commands: Commands,
    screen: Res<GameScreen>,
    extra: Res<ExtraModeState>,
    film: Res<FilmModeState>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    huds: Query<Entity, With<ExtraModeHud>>,
    mut visuals: Query<(&ExtraHudVisual, &mut Text2d, &mut TextColor)>,
) {
    let show_film_hint = film.active && (film.hint_timer > 0.0 || !film.hide_hud);
    let show = *screen == GameScreen::Playing && (extra.is_active() || show_film_hint);
    if !show {
        if !huds.is_empty() {
            for e in &huds {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }

    if huds.is_empty()
        && let Ok(cam) = cam_q.single()
    {
        commands.entity(cam).with_children(|p| {
            p.spawn((
                Text2d::new(""),
                TextFont {
                    font_size: FontSize::Px(18.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.85, 0.25)),
                Transform::from_xyz(0.0, 114.0, 625.0).with_scale(Vec3::splat(0.42)),
                ExtraModeHud,
                ExtraHudVisual::Banner,
            ));
            p.spawn((
                Text2d::new(""),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.96, 1.0)),
                Transform::from_xyz(0.0, 96.0, 625.2).with_scale(Vec3::splat(0.36)),
                ExtraModeHud,
                ExtraHudVisual::SubBanner,
            ));
        });
    }

    let (banner, sub, color) = if film.active {
        let speed_lbl = match film.speed_index {
            0 => "FREEZE 0.0X",
            1 => "SLOW 0.25X",
            2 => "SLOW 0.5X",
            _ => "1.0X",
        };
        let cam_lbl = if film.free_cam { "FREE CAM" } else { "FOLLOW" };
        (
            format!(
                "FILM MODE  |  {}  |  ZOOM {:.2}X  |  {}",
                cam_lbl,
                1.0 / film.zoom.max(0.1),
                speed_lbl
            ),
            "[F9] EXIT   [C] CAM   [ [ / ] ] ZOOM   [0-3] SPEED   [H] HUD   [L] BARS".to_string(),
            Color::srgb(0.98, 0.88, 0.35),
        )
    } else {
        match extra.kind {
            ExtraModeKind::ExplosionRun => (
                format!(
                    "EXPLOSION RUN  |  COURSE {}/{}  |  STREAK: {}",
                    extra.course_index + 1,
                    RACE_COURSES.len().max(1),
                    extra.wins_in_a_row
                ),
                if extra.explosion_counter < 0.0 {
                    format!(
                        "BLAST WALL IN {:.1}S — RUN RIGHT!",
                        -extra.explosion_counter
                    )
                } else {
                    "OUTRUN THE EXPLOSIONS!".to_string()
                },
                Color::srgb(1.0, 0.52, 0.22),
            ),
            ExtraModeKind::SuicideHorde => {
                if extra.horde_over {
                    let mins = (extra.horde_time / 60.0).floor() as u32;
                    let secs = extra.horde_time - mins as f32 * 60.0;
                    (
                        format!(
                            "HORDE OVER — WAVE {}  |  KILLS: {}  |  TIME {:02}:{:04.1}",
                            extra.wave, extra.horde_kills, mins, secs
                        ),
                        format!(
                            "BEST WAVE: {}   |   [ENTER] RETRY   |   [ESC] MENU",
                            extra.best_wave
                        ),
                        Color::srgb(1.0, 0.32, 0.28),
                    )
                } else {
                    let sub = if extra.wave == 0 {
                        "GET READY — BOMBERS INCOMING!".to_string()
                    } else if extra.wave_to_spawn == 0 && extra.prev_alive_mooks == 0 {
                        format!(
                            "WAVE {} CLEARED! NEXT WAVE IN {:.1}S",
                            extra.wave, extra.between_waves_timer
                        )
                    } else {
                        format!(
                            "REMAINING: {}   |   BEST WAVE: {}",
                            extra.wave_to_spawn as usize + extra.prev_alive_mooks,
                            extra.best_wave
                        )
                    };
                    (
                        format!(
                            "SUICIDE HORDE  |  WAVE {}  |  KILLS: {}",
                            extra.wave.max(1),
                            extra.horde_kills
                        ),
                        sub,
                        Color::srgb(1.0, 0.42, 0.30),
                    )
                }
            }
            ExtraModeKind::Off => (String::new(), String::new(), Color::WHITE),
        }
    };

    for (vis, mut text, mut col) in &mut visuals {
        match *vis {
            ExtraHudVisual::Banner => {
                if text.0 != banner {
                    text.0 = banner.clone();
                }
                if col.0 != color {
                    col.0 = color;
                }
            }
            ExtraHudVisual::SubBanner => {
                if text.0 != sub {
                    text.0 = sub.clone();
                }
            }
        }
    }
}
