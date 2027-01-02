//! `WorldMap3D`: the globe on which the player flies to the next territory.
//!
//! The map has two cameras of its own, one for the globe and one for its
//! interface; those of the game sleep. The original draws in gamma space, and
//! so do these cameras.

mod art;
mod clips;
mod downwash;
mod events;
mod figures;
mod gulls;
mod helicopter;
mod meter;
pub mod online;
mod panel;
mod particles;
mod portal;
pub mod progress;
mod shadows;
mod spawn;
mod ssao;
mod systems;
#[cfg(test)]
mod tests;

use std::f32::consts::TAU;

use bevy::audio::Volume;
use bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite_render::Material2dPlugin;
use platformer_core::remote_assets::assets_ready;

use crate::assets::load_local_audio;
use crate::assets::world_map::VARIANTS;
use crate::flight::take_off;
use crate::input::read_player_input;
use crate::menu::{GameScreen, update_menu_and_pause};
use crate::save::GameSettings;
use crate::vfx::next_unit;
use art::{MapMaterial, Shelf};
use clips::move_limbs;
use downwash::stir_up;
use events::{Change, News, change_lands, drop_flags, tell_news};
use figures::move_enemies;
use gulls::move_gulls;
use meter::draw_meter;
use online::{HostMap, Plan, knows_the_map, show_clients, watch_host};
use particles::move_clouds;
use portal::{Swirl, bend_picture, open_portal};
use progress::{Journey, States};
use spawn::{image, open, picture, solid, spawn_flag, spawn_icon, thing};
use systems::{arrive, close, draw_general, draw_globe, draw_icons, fly, play_music, speak};

/// The layers after those of [`crate::layers::Layer`].
const GLOBE: usize = 4;
const INTERFACE: usize = 5;

/// `Fader`: a second takes so many times the black.
const FADE_IN: f32 = 3.0;
const FADE_OUT: f32 = 2.0;
/// Degrees of the rotors in a second.
const ROTOR_SPEED: f32 = 1000.0;
const ENGINE_VOLUME: f32 = 0.222;
const VOICE_VOLUME: f32 = 0.6;
const MUSIC_VOLUME: f32 = 0.33;
/// `musicFadeSpeed`; a layer rises a fifth faster than it falls.
const MUSIC_FADE: f32 = 0.2;
const MUSIC_RISE: f32 = 1.2;

pub struct WorldMapPlugin;

impl Plugin for WorldMapPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<MapMaterial>::default())
            .add_plugins(FullscreenMaterialPlugin::<Swirl>::default())
            .add_plugins(ssao::SsaoPlugin)
            .init_resource::<Shelf>()
            .init_resource::<Journey>()
            .init_resource::<HostMap>()
            .add_systems(
                Update,
                (
                    (
                        watch_host,
                        open.run_if(not(resource_exists::<Globe>).and_then(knows_the_map)),
                        (
                            read_player_input,
                            tell_news,
                            fly,
                            arrive,
                            (drop_flags, change_lands, move_enemies, move_gulls),
                            (open_portal, move_limbs, stir_up),
                            (draw_globe, draw_icons, draw_general, draw_meter),
                            bend_picture,
                            (move_clouds, speak, play_music, show_clients),
                        )
                            .chain()
                            .run_if(resource_exists::<Globe>),
                    )
                        .chain()
                        .run_if(is_shown),
                    close.run_if(resource_exists::<Globe>.and_then(not(is_shown))),
                )
                    .chain()
                    .run_if(assets_ready)
                    .after(update_menu_and_pause)
                    .before(take_off),
            );
    }
}

fn is_shown(screen: Res<GameScreen>) -> bool {
    *screen == GameScreen::Map
}

/// The state of the open map.
#[derive(Resource)]
struct Globe {
    plan: Plan,
    /// `previousProperties`: what the player knew when the map opened.
    seen: States,
    states: States,
    news: News,
    changes: Vec<Change>,
    hulls: Vec<Vec<[Vec3; 3]>>,
    /// The territory under the helicopter, if it may land there.
    below: Option<usize>,
    /// The mission to which it has flown.
    mission: Option<usize>,
    /// The share of the black over the picture.
    black: f32,
    /// Of the voice of the general.
    seed: u32,
    /// The cameras of the game, which sleep.
    sleepers: Vec<Entity>,
}

/// Everything that lives only while the map is open.
#[derive(Component)]
struct OnMap;

/// The part of the helicopter that leans.
#[derive(Component)]
struct Model;

#[derive(Component, Clone, Copy)]
enum Rotor {
    Main,
    Side,
}

/// `Outline`: the borders of a territory.
#[derive(Component)]
struct Border(usize);

#[derive(Component)]
struct InterfaceCamera;

/// The parts of an icon.
#[derive(Component, PartialEq)]
enum IconPart {
    Face,
    Arrow,
}

/// The parts of the general's appearance.
#[derive(Component, Clone, Copy)]
enum Part {
    Bottom,
    Top,
    Threat,
    Body,
    Head,
    Words,
}

/// The black over the picture.
#[derive(Component)]
struct Cover;

/// A layer of the music with its volume.
#[derive(Component)]
struct Layer(&'static str, f32);

#[derive(Component)]
struct Engine;

/// The general speaks.
#[derive(Component)]
struct Voice;

/// Plays the sounds of the events.
#[derive(SystemParam)]
struct Speaker<'w, 's> {
    commands: Commands<'w, 's>,
    files: Res<'w, AssetServer>,
    settings: Res<'w, GameSettings>,
}

impl Speaker<'_, '_> {
    fn play(&mut self, name: &str, volume: f32) -> Entity {
        let loudness = Volume::Linear(volume * self.settings.volume_scale());
        let clip = load_local_audio(&self.files, &format!("map/{name}.wav"));
        let once = PlaybackSettings::DESPAWN.with_volume(loudness);
        self.commands
            .spawn((OnMap, AudioPlayer::new(clip), once))
            .id()
    }

    /// How a sound that has just begun is played.
    fn change(
        &mut self,
        sound: Entity,
        how: impl FnOnce(&mut PlaybackSettings) + Send + Sync + 'static,
    ) {
        let mut sound = self.commands.entity(sound);
        sound
            .entry::<PlaybackSettings>()
            .and_modify(move |mut settings| how(&mut settings));
    }

    /// One of the variants of a sound.
    fn one_of(&mut self, name: &str, volume: f32, seed: &mut u32) -> Entity {
        let count = VARIANTS.iter().find(|variants| variants.0 == name);
        let count = count.map_or(1, |variants| variants.1);
        let variant = (next_unit(seed) * count as f32) as u32;
        self.play(&format!("{name}_{variant}"), volume)
    }
}

/// `Random.onUnitSphere`.
fn any_direction(seed: &mut u32) -> Vec3 {
    let y = next_unit(seed) * 2.0 - 1.0;
    let around = Vec2::from_angle(next_unit(seed) * TAU) * (1.0 - y * y).sqrt();
    Vec3::new(around.x, y, around.y)
}
