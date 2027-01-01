//! Versus end-of-round scoreboard (`ScoreScreen.cs` + `GameModeController.cs:827-865`):
//! announces the round winner (or `"DRAW — BRODOWN!"`), lists per-player kills,
//! suicides, net score (`kills - suicides`), and cumulative round wins, then
//! transitions to `GameScreen::HeroSelect` for the next arena or launches the
//! sudden-death **BroDown** tie-breaker.

use bevy::prelude::*;
use bevy::text::FontSize;
use platformer_core::coop::DEFAULT_COOP_COLORS;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, MAX_LOCAL_PLAYERS};
use crate::flow::MissionFail;
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::ParallaxCamera;

use super::{VersusKind, VersusState};

const SCORE_SKIP_DELAY: f32 = 1.2;
const CARD_XS: [f32; MAX_LOCAL_PLAYERS] = [-150.0, -50.0, 50.0, 150.0];

#[derive(Component)]
pub struct ScoreOverlay;

fn spawn_score_overlay(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    versus: &VersusState,
) {
    let has_brodown_tie = versus.is_draw && versus.brodown_tied.iter().any(|&t| t);
    let hide_kills_box = versus.kind == VersusKind::Race;
    let (heading, heading_color) = if versus.is_draw {
        let label = if versus.kind == VersusKind::BroDown {
            "BRODOWN DRAW!"
        } else if has_brodown_tie {
            if versus.kind == VersusKind::Race {
                "TIED! BRODOWN TIME!"
            } else {
                "DRAW! BRODOWN TIME!"
            }
        } else {
            "TIED!"
        };
        (label.to_string(), Color::srgb(1.0, 0.88, 0.22))
    } else if let Some(w) = versus.winner {
        let title = if versus.kind == VersusKind::Race {
            format!("{} WINS THE RACE!", VersusState::color_name(w))
        } else {
            format!("{} WINS!", VersusState::color_name(w))
        };
        (title, DEFAULT_COOP_COLORS[w as usize])
    } else {
        ("ROUND OVER".to_string(), Color::WHITE)
    };

    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.78),
                custom_size: Some(Vec2::new(540.0, 340.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 620.0),
            ScoreOverlay,
        ));
        p.spawn((
            Text2d::new(heading),
            TextFont {
                font_size: FontSize::Px(38.0),
                ..default()
            },
            TextColor(heading_color),
            Transform::from_xyz(0.0, 84.0, 622.0).with_scale(Vec3::splat(0.60)),
            ScoreOverlay,
        ));

        for (slot, &cx) in CARD_XS.iter().enumerate() {
            let active = versus.participants[slot];
            let border_col = if versus.winner == Some(slot as u8) {
                Color::srgb(1.0, 0.88, 0.22)
            } else if active {
                DEFAULT_COOP_COLORS[slot]
            } else {
                Color::srgb(0.30, 0.32, 0.38)
            };
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: border_col,
                    custom_size: Some(Vec2::new(88.0, 108.0)),
                    ..default()
                },
                Transform::from_xyz(cx, -2.0, 621.0),
                ScoreOverlay,
            ));
            p.spawn((
                Sprite {
                    image: assets.white.clone(),
                    color: Color::srgba(0.04, 0.06, 0.14, 0.94),
                    custom_size: Some(Vec2::new(84.0, 104.0)),
                    ..default()
                },
                Transform::from_xyz(cx, -2.0, 621.1),
                ScoreOverlay,
            ));
            p.spawn((
                Text2d::new(format!("P{}", slot + 1)),
                TextFont {
                    font_size: FontSize::Px(28.0),
                    ..default()
                },
                TextColor(if active {
                    DEFAULT_COOP_COLORS[slot]
                } else {
                    Color::srgb(0.40, 0.42, 0.48)
                }),
                Transform::from_xyz(cx, 34.0, 622.0).with_scale(Vec3::splat(0.56)),
                ScoreOverlay,
            ));
            if active {
                if !hide_kills_box {
                    p.spawn((
                        Text2d::new(format!("KILLS: {}", versus.kills[slot])),
                        TextFont {
                            font_size: FontSize::Px(15.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.92, 0.95, 1.0)),
                        Transform::from_xyz(cx, 10.0, 622.2).with_scale(Vec3::splat(0.42)),
                        ScoreOverlay,
                    ));
                    p.spawn((
                        Text2d::new(format!("SUICIDES: {}", versus.suicides[slot])),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.95, 0.55, 0.55)),
                        Transform::from_xyz(cx, -6.0, 622.2).with_scale(Vec3::splat(0.40)),
                        ScoreOverlay,
                    ));
                    p.spawn((
                        Text2d::new(format!("SCORE: {}", versus.net_score(slot))),
                        TextFont {
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.90, 0.25)),
                        Transform::from_xyz(cx, -24.0, 622.3).with_scale(Vec3::splat(0.44)),
                        ScoreOverlay,
                    ));
                }
                let wins_y = if hide_kills_box { -8.0 } else { -42.0 };
                p.spawn((
                    Text2d::new(format!("WINS: {}", versus.round_wins[slot])),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.45, 0.95, 0.55)),
                    Transform::from_xyz(cx, wins_y, 622.4).with_scale(Vec3::splat(0.44)),
                    ScoreOverlay,
                ));
            } else {
                p.spawn((
                    Text2d::new("---"),
                    TextFont {
                        font_size: FontSize::Px(22.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.40, 0.42, 0.48)),
                    Transform::from_xyz(cx, -6.0, 622.2).with_scale(Vec3::splat(0.50)),
                    ScoreOverlay,
                ));
            }
        }

        let prompt = if has_brodown_tie {
            "[FIRE / ENTER] START BRODOWN   |   [ESC] MAIN MENU"
        } else if versus.is_draw && versus.kind == VersusKind::Race {
            "[FIRE / ENTER] RETRY COURSE   |   [ESC] MAIN MENU"
        } else {
            "[FIRE / ENTER] NEXT ROUND   |   [ESC] MAIN MENU"
        };
        p.spawn((
            Text2d::new(prompt),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.84, 0.90, 0.98)),
            Transform::from_xyz(0.0, -96.0, 622.5).with_scale(Vec3::splat(0.44)),
            ScoreOverlay,
        ));
    });
}

/// Spawns and handles input on the end-of-round Versus [`ScoreOverlay`].
#[allow(clippy::too_many_arguments)]
pub fn update_versus_score_screen(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut screen: ResMut<GameScreen>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    mut net: Option<ResMut<crate::net::NetSession>>,
    mut roster: Option<ResMut<CoopRoster>>,
    assets: Option<Res<MenuAssets>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<ScoreOverlay>>,
) {
    if !versus.is_active() || !versus.round_over {
        if versus.score_spawned {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
            versus.score_spawned = false;
        }
        return;
    }

    if !versus.score_spawned {
        if let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single()) {
            spawn_score_overlay(&mut commands, cam, assets, &versus);
        }
        versus.score_spawned = true;
    }

    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    if keys.just_pressed(KeyCode::Escape) && (is_client || versus.round_timer >= SCORE_SKIP_DELAY) {
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        if let Some(n) = net.as_deref_mut()
            && n.is_online()
        {
            n.stop();
        }
        versus.stop();
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        *screen = GameScreen::MainMenu;
        return;
    }

    if is_client || versus.round_timer < SCORE_SKIP_DELAY {
        return;
    }

    let pad_continue = gamepads.iter().any(|g| {
        g.just_pressed(GamepadButton::South)
            || g.just_pressed(GamepadButton::West)
            || g.just_pressed(GamepadButton::Start)
    });
    let continue_pressed = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyZ)
        || keys.just_pressed(KeyCode::KeyT)
        || pad_continue;

    if !continue_pressed {
        return;
    }

    for e in &overlays {
        commands.entity(e).try_despawn();
    }
    versus.score_spawned = false;
    emit_sfx(&mut sfx, Sfx::TargetLock);

    let has_brodown_tie = versus.is_draw && versus.brodown_tied.iter().any(|&t| t);
    if has_brodown_tie && matches!(versus.kind, VersusKind::Deathmatch | VersusKind::Race) {
        // Tie -> launch BroDown sudden-death tie-breaker (`GameModeController.cs:846-863, 1134-1152`).
        let tied = versus.brodown_tied;
        versus.reset_round(VersusKind::BroDown, tied);
        if let Some(r) = roster.as_deref_mut() {
            for (slot, &in_brodown) in tied.iter().enumerate() {
                if in_brodown {
                    r.set_lives(slot as u8, versus.starting_lives());
                    r.mark_alive(slot as u8);
                } else if r.is_joined(slot as u8) {
                    r.set_lives(slot as u8, 0);
                }
            }
        }
        fail.restart = true;
        *screen = GameScreen::Playing;
    } else if versus.is_draw && versus.kind == VersusKind::Race {
        // All racers died simultaneously -> replay current Race course (`GameModeController.cs:1076-1079`).
        let parts = versus.participants;
        versus.reset_round(VersusKind::Race, parts);
        if let Some(r) = roster.as_deref_mut() {
            for (slot, &active) in parts.iter().enumerate() {
                if active {
                    r.set_lives(slot as u8, versus.starting_lives());
                    r.mark_alive(slot as u8);
                }
            }
        }
        fail.restart = true;
        *screen = GameScreen::Playing;
    } else {
        // Advance to next arena/course and open HeroSelect (`GameModeController.cs:829, 1094, 1166`).
        let next_kind = if versus.kind == VersusKind::BroDown {
            versus.pre_brodown_kind
        } else {
            versus.kind
        };
        versus.kind = next_kind;
        versus.advance_arena();
        versus.round_over = false;
        versus.round_timer = 0.0;
        *screen = GameScreen::HeroSelect;
    }
}
