mod assets;
mod constants;
mod entities;
mod game_state;
mod hud;
mod juice;
mod profile;
mod world;

use bevy::{input::InputSystems, prelude::*};
use constants::{WINDOW_HEIGHT, WINDOW_WIDTH};
use entities::bro::{ActionInput, read_action_input};
use game_state::{
    ExplosionEvent, GameProgress, GameState, LoadLevelRequest, MenuScreen, MenuState,
    StartInMainMenu, TimeSlow,
};
use profile::UserProfile;
use world::LevelWorld;
use world::levels::{MISSIONS, level_count};

fn main() {
    let loaded_profile = UserProfile::load_or_default_from_disk();
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "BROFORCE  /  Rescue Wing".into(),
                        resolution: (WINDOW_WIDTH, WINDOW_HEIGHT).into(),
                        resizable: false,
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins((GamePlugin, hud::HudPlugin))
        .insert_resource(loaded_profile)
        .insert_resource(StartInMainMenu)
        .add_systems(Startup, start_in_main_menu)
        .run();
}

fn start_in_main_menu(mut next_state: ResMut<NextState<GameState>>, mut menu: ResMut<MenuState>) {
    menu.screen = MenuScreen::Top;
    menu.cursor = 0;
    next_state.set(GameState::MainMenu);
}

struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<GameProgress>()
            .init_resource::<UserProfile>()
            .init_resource::<MenuState>()
            .init_resource::<ActionInput>()
            .init_resource::<TimeSlow>()
            .add_message::<LoadLevelRequest>()
            .add_message::<ExplosionEvent>()
            .add_systems(PreUpdate, session_input.after(InputSystems))
            .add_systems(OnEnter(GameState::Victory), record_victory_to_profile)
            .add_plugins((
                assets::AssetsPlugin,
                world::WorldPlugin,
                entities::EntitiesPlugin,
                juice::JuicePlugin,
            ));
    }
}

fn record_victory_to_profile(
    progress: Res<GameProgress>,
    level: Res<LevelWorld>,
    mut profile: ResMut<UserProfile>,
) {
    let next_id = MISSIONS
        .get(progress.current_level + 1)
        .map(|m| m.id)
        .or_else(|| MISSIONS.first().map(|m| m.id));
    profile.record_mission_complete(
        &level.level_id,
        next_id,
        progress.score,
        progress.bros_rescued,
    );
}

#[allow(clippy::too_many_arguments)]
fn session_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut input: ResMut<ActionInput>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    progress: Res<GameProgress>,
    mut profile: ResMut<UserProfile>,
    mut menu: ResMut<MenuState>,
    mut load: MessageWriter<LoadLevelRequest>,
) {
    *input = read_action_input(&keys, &mouse, &pads);

    let nav_up = keys.just_pressed(KeyCode::ArrowUp)
        || keys.just_pressed(KeyCode::KeyW)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadUp));
    let nav_down = keys.just_pressed(KeyCode::ArrowDown)
        || keys.just_pressed(KeyCode::KeyS)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadDown));
    let nav_left = keys.just_pressed(KeyCode::ArrowLeft)
        || keys.just_pressed(KeyCode::KeyA)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::DPadLeft));
    let nav_right = keys.just_pressed(KeyCode::ArrowRight)
        || keys.just_pressed(KeyCode::KeyD)
        || pads
            .iter()
            .any(|p| p.just_pressed(GamepadButton::DPadRight));
    let esc_pressed = keys.just_pressed(KeyCode::Escape);
    let pad_start = pads.iter().any(|p| p.just_pressed(GamepadButton::Start));
    let pad_back = pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    let confirm = input.confirm_just_pressed;

    match *state.get() {
        GameState::Playing => {
            if esc_pressed || pad_start {
                menu.screen = MenuScreen::Top;
                menu.cursor = 0;
                next_state.set(GameState::Paused);
                *input = ActionInput::default();
                return;
            }
            if input.restart_just_pressed {
                load.write(LoadLevelRequest {
                    level_index: 0,
                    keep_lives: false,
                });
                *input = ActionInput::default();
            }
        }
        GameState::MainMenu | GameState::Paused => {
            let is_main = *state.get() == GameState::MainMenu;
            *input = ActionInput::default();

            let item_count = match menu.screen {
                MenuScreen::Top => {
                    if is_main {
                        4
                    } else {
                        5
                    }
                }
                MenuScreen::MissionSelect => level_count() + 1,
                MenuScreen::Settings => 4,
            };

            if nav_up {
                menu.cursor = (menu.cursor + item_count - 1) % item_count;
            } else if nav_down {
                menu.cursor = (menu.cursor + 1) % item_count;
            }

            if esc_pressed || pad_back {
                if menu.screen != MenuScreen::Top {
                    menu.screen = MenuScreen::Top;
                    menu.cursor = 0;
                } else if !is_main {
                    next_state.set(GameState::Playing);
                }
                return;
            }

            match menu.screen {
                MenuScreen::Top => {
                    if !confirm {
                        return;
                    }
                    if is_main {
                        match menu.cursor {
                            // Continue saved mission (or start stage 1)
                            0 => {
                                let idx = profile
                                    .last_mission_id
                                    .as_deref()
                                    .and_then(|id| MISSIONS.iter().position(|m| m.id == id))
                                    .unwrap_or(0);
                                load.write(LoadLevelRequest {
                                    level_index: idx,
                                    keep_lives: false,
                                });
                            }
                            // New Campaign from Stage 1
                            1 => {
                                load.write(LoadLevelRequest {
                                    level_index: 0,
                                    keep_lives: false,
                                });
                            }
                            // Mission Select
                            2 => {
                                menu.screen = MenuScreen::MissionSelect;
                                menu.cursor = 0;
                            }
                            // Settings
                            _ => {
                                menu.screen = MenuScreen::Settings;
                                menu.cursor = 0;
                            }
                        }
                    } else {
                        match menu.cursor {
                            // Resume
                            0 => next_state.set(GameState::Playing),
                            // Restart Current Stage
                            1 => {
                                load.write(LoadLevelRequest {
                                    level_index: progress.current_level,
                                    keep_lives: false,
                                });
                            }
                            // Mission Select
                            2 => {
                                menu.screen = MenuScreen::MissionSelect;
                                menu.cursor = progress.current_level;
                            }
                            // Settings
                            3 => {
                                menu.screen = MenuScreen::Settings;
                                menu.cursor = 0;
                            }
                            // Main Menu
                            _ => {
                                menu.screen = MenuScreen::Top;
                                menu.cursor = 0;
                                next_state.set(GameState::MainMenu);
                            }
                        }
                    }
                }
                MenuScreen::MissionSelect => {
                    if confirm {
                        if menu.cursor < level_count() {
                            load.write(LoadLevelRequest {
                                level_index: menu.cursor,
                                keep_lives: false,
                            });
                            menu.screen = MenuScreen::Top;
                            menu.cursor = 0;
                        } else {
                            menu.screen = MenuScreen::Top;
                            menu.cursor = 0;
                        }
                    }
                }
                MenuScreen::Settings => {
                    let delta = if nav_right {
                        0.1
                    } else if nav_left {
                        -0.1
                    } else {
                        0.0
                    };
                    match menu.cursor {
                        0 if delta != 0.0 => {
                            profile.music_volume =
                                ((profile.music_volume + delta) * 10.0).round() / 10.0;
                            profile.music_volume = profile.music_volume.clamp(0.0, 1.0);
                            profile.try_save();
                        }
                        1 if delta != 0.0 => {
                            profile.sfx_volume =
                                ((profile.sfx_volume + delta) * 10.0).round() / 10.0;
                            profile.sfx_volume = profile.sfx_volume.clamp(0.0, 1.0);
                            profile.try_save();
                        }
                        2 if delta != 0.0 || confirm => {
                            profile.screen_shake = !profile.screen_shake;
                            profile.try_save();
                        }
                        3 if confirm => {
                            menu.screen = MenuScreen::Top;
                            menu.cursor = 0;
                        }
                        _ => {}
                    }
                }
            }
        }
        GameState::Victory | GameState::GameOver => {
            let advance = *state.get() == GameState::Victory
                && confirm
                && !input.restart_just_pressed
                && progress.current_level + 1 < progress.total_levels;
            if input.restart_just_pressed || confirm {
                load.write(LoadLevelRequest {
                    level_index: if advance {
                        progress.current_level + 1
                    } else {
                        0
                    },
                    keep_lives: advance,
                });
                *input = ActionInput::default();
            }
        }
        GameState::VictorySequence => {
            if input.restart_just_pressed {
                load.write(LoadLevelRequest {
                    level_index: 0,
                    keep_lives: false,
                });
                *input = ActionInput::default();
            }
        }
    }
}

#[cfg(test)]
mod tests;
