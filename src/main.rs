mod assets;
mod constants;
mod entities;
mod game_state;
mod hud;
mod juice;
mod world;

use bevy::{input::InputSystems, prelude::*};
use constants::{WINDOW_HEIGHT, WINDOW_WIDTH};
use entities::bro::{ActionInput, read_action_input};
use game_state::{ExplosionEvent, GameProgress, GameState, LoadLevelRequest, TimeSlow};

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "SKYBREAK  /  Rescue Wing".into(),
                        resolution: (WINDOW_WIDTH, WINDOW_HEIGHT).into(),
                        resizable: false,
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins((GamePlugin, hud::HudPlugin))
        .run();
}

struct GamePlugin;

impl Plugin for GamePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<GameProgress>()
            .init_resource::<ActionInput>()
            .init_resource::<TimeSlow>()
            .add_message::<LoadLevelRequest>()
            .add_message::<ExplosionEvent>()
            .add_systems(PreUpdate, session_input.after(InputSystems))
            .add_plugins((
                assets::AssetsPlugin,
                world::WorldPlugin,
                entities::EntitiesPlugin,
                juice::JuicePlugin,
            ));
    }
}

fn session_input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut input: ResMut<ActionInput>,
    state: Res<State<GameState>>,
    progress: Res<GameProgress>,
    mut load: MessageWriter<LoadLevelRequest>,
) {
    *input = read_action_input(&keys, &mouse, &pads);
    let advance = *state.get() == GameState::Victory
        && input.confirm_just_pressed
        && !input.restart_just_pressed
        && progress.current_level + 1 < progress.total_levels;
    if input.restart_just_pressed
        || (input.confirm_just_pressed
            && matches!(state.get(), GameState::Victory | GameState::GameOver))
    {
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

#[cfg(test)]
mod tests;
