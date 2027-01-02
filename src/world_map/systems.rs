//! Per-frame world map systems: helicopter flight, mission transition fade,
//! globe/icon/general rendering, general speech, music crossfade, and cleanup.

use bevy::audio::Volume;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::world_map::TERRITORIES;
use crate::flight::Flight;
use crate::flow::{LONGEST_STEP, MissionFail};
use crate::input::PlayerInput;
use crate::level::CampaignState;
use crate::menu::{GameScreen, MenuState};
use crate::save::{CampaignProgress, GameSettings};

use super::art::{Art, MapMaterial};
use super::helicopter::{Helicopter, Phase, Watcher, feels, look_rotation};
use super::online::HostMap;
use super::panel::{General, Icon, Spot, View};
use super::progress::{Journey, music, next_mission};
use super::spawn::{THREAT, WORDS};
use super::{
    Border, Cover, ENGINE_VOLUME, Engine, FADE_IN, FADE_OUT, Globe, IconPart, InterfaceCamera,
    Layer, MUSIC_FADE, MUSIC_RISE, MUSIC_VOLUME, Model, OnMap, Part, ROTOR_SPEED, Rotor, Speaker,
    VOICE_VOLUME, Voice, ssao,
};

/// `Helicopter3D.Update` and `WorldCamera.LateUpdate`.
#[allow(clippy::too_many_arguments)]
pub(super) fn fly(
    time: Res<Time>,
    input: Res<PlayerInput>,
    keys: Res<ButtonInput<KeyCode>>,
    progress: Res<CampaignProgress>,
    mut screen: ResMut<GameScreen>,
    (mut net, host): (Option<ResMut<crate::net::NetSession>>, Res<HostMap>),
    mut globe: ResMut<Globe>,
    mut helicopter: Single<&mut Helicopter>,
    mut watcher: Single<&mut Watcher>,
    mut general: Single<&mut General>,
    mut icons: Query<&mut Icon>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    let host = host.shown.as_ref();
    if let Some(host) = host {
        **helicopter = host.helicopter.clone();
        **watcher = host.watcher.clone();
    }
    if helicopter.phase == Phase::Flying {
        if keys.just_pressed(KeyCode::Escape) {
            if let Some(n) = net.as_deref_mut()
                && n.is_online()
            {
                n.stop();
            }
            *screen = GameScreen::MainMenu;
        }
        if host.is_none() {
            helicopter.fly(Vec2::new(input.move_x, input.move_y), dt);
        }
        let below = globe.territory_below(helicopter.place);
        if below != globe.below {
            globe.below = below;
            match below {
                Some(index) => general.show(index),
                None => general.hide(),
            }
            for mut icon in &mut icons {
                if below == Some(icon.territory) {
                    icon.bounce();
                }
            }
        }
        // The keys that climb are those that jump.
        let jumps = input.jump_button_just_pressed && input.move_y <= 0.0;
        if let Some(index) = below
            && host.is_none()
            && (input.fire_just_pressed || jumps)
            && watcher.follows()
        {
            helicopter.land_at(TERRITORIES[index].landing.into());
        }
    } else if host.is_none()
        && helicopter.descend(dt)
        && let Some(index) = globe.below
    {
        globe.mission = next_mission(TERRITORIES[index].territory, &progress);
    }
    if host.is_none() {
        watcher.follow(helicopter.place, dt);
    }
}

impl Globe {
    /// Of the territories in reach the one with the nearest centre.
    fn territory_below(&self, helicopter: Vec3) -> Option<usize> {
        let up = helicopter.normalize();
        let nearness = |index: &usize| Vec3::from(TERRITORIES[*index].centre).normalize().dot(up);
        (0..TERRITORIES.len())
            .filter(|&index| self.states[index].is_open() && feels(helicopter, &self.hulls[index]))
            .max_by(|a, b| nearness(a).total_cmp(&nearness(b)))
    }
}

/// `Fader`: the map comes out of the black, and goes into it for the mission.
#[derive(SystemParam)]
pub(super) struct Mission<'w> {
    campaign: ResMut<'w, CampaignState>,
    journey: ResMut<'w, Journey>,
    menu: ResMut<'w, MenuState>,
    flight: ResMut<'w, Flight>,
    fail: ResMut<'w, MissionFail>,
    screen: ResMut<'w, GameScreen>,
}

pub(super) fn arrive(
    time: Res<Time>,
    host: Res<HostMap>,
    mut globe: ResMut<Globe>,
    mut cover: Single<&mut Sprite, With<Cover>>,
    mut next: Mission,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    globe.black = match (&host.shown, globe.mission) {
        (Some(view), _) => view.black,
        (None, None) => (globe.black - FADE_IN * dt).max(0.0),
        (None, Some(_)) => (globe.black + FADE_OUT * dt).min(1.0),
    };
    cover.color.set_alpha(globe.black);
    if let Some(mission) = globe.mission
        && globe.black >= 1.0
    {
        next.campaign.index = mission;
        next.journey.is_on = true;
        next.journey.seen = Some(globe.states);
        next.menu.selected_mission = mission;
        next.menu.keep_bro_on_restart = true;
        next.flight.is_due = true;
        next.fail.restart = true;
        *next.screen = GameScreen::Playing;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn draw_globe(
    time: Res<Time>,
    globe: Res<Globe>,
    mut art: Art,
    helicopter: Single<(&Helicopter, &mut Transform)>,
    model: Single<&mut Transform, (With<Model>, Without<Helicopter>)>,
    mut rotors: Query<(&Rotor, &mut Transform), (Without<Helicopter>, Without<Model>)>,
    camera: Single<
        (
            &Watcher,
            &Camera,
            &mut Transform,
            &mut Projection,
            &mut ssao::WorldMapSsao,
        ),
        (
            Without<Helicopter>,
            Without<Model>,
            Without<Rotor>,
            Without<ssao::DepthCamera>,
        ),
    >,
    mut depth_cams: Query<
        &mut Projection,
        (
            With<ssao::DepthCamera>,
            Without<Watcher>,
            Without<Helicopter>,
            Without<Model>,
            Without<Rotor>,
        ),
    >,
    mut borders: Query<(&Border, &mut Visibility)>,
) {
    let (helicopter, mut place) = helicopter.into_inner();
    place.translation = helicopter.place;
    place.rotation = helicopter.rotation();
    model.into_inner().rotation = helicopter.banking();
    let angle = (time.elapsed_secs_wrapped() * ROTOR_SPEED % 360.0).to_radians();
    for (rotor, mut place) in &mut rotors {
        place.rotation = match rotor {
            Rotor::Main => {
                Quat::from_rotation_y(angle) * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
            }
            Rotor::Side => Quat::from_rotation_x(angle),
        };
    }
    art.bend_trees(helicopter.place);

    let (watcher, cam, mut view, mut projection, mut ssao_params) = camera.into_inner();
    view.rotation = look_rotation(-watcher.place(), Vec3::Y);
    view.translation = watcher.place() + watcher.jolt();
    // The world is left-handed, and the camera turns the picture back.
    view.scale = Vec3::new(1.0, 1.0, -1.0);
    let fov = watcher.field_of_view().to_radians();
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = fov;
    }
    for mut depth_proj in &mut depth_cams {
        if let Projection::Perspective(lens) = &mut *depth_proj {
            lens.fov = fov;
        }
    }
    *ssao_params = ssao::WorldMapSsao::new(fov, aspect(cam));
    for (border, mut visibility) in &mut borders {
        visibility.set_if_neq(match globe.below == Some(border.0) {
            true => Visibility::Inherited,
            false => Visibility::Hidden,
        });
    }
}

/// The width of the picture of the interface in its heights.
fn aspect(camera: &Camera) -> f32 {
    let size = camera
        .logical_viewport_size()
        .unwrap_or(Vec2::new(16.0, 9.0));
    size.x / size.y
}

pub(super) fn draw_icons(
    time: Res<Time>,
    camera: Single<&Camera, With<InterfaceCamera>>,
    watcher: Single<&Watcher>,
    mut icons: Query<(&mut Icon, &mut Transform, &Children)>,
    mut parts: Query<(&IconPart, &mut Transform, &mut Visibility), Without<Icon>>,
) {
    let view = View {
        place: watcher.place(),
        field: watcher.field_of_view(),
        aspect: aspect(&camera),
    };
    for (mut icon, mut place, children) in &mut icons {
        icon.step(time.delta_secs());
        // The jolt of the camera shakes the icons with the globe.
        let spot = view.spot(Vec3::from(TERRITORIES[icon.territory].centre) - watcher.jolt());
        let (at, shown, turn) = match spot {
            Spot::Icon(at) => (at, IconPart::Face, 0.0),
            Spot::Arrow(at, turn) => (at, IconPart::Arrow, turn),
        };
        // The later territories lie over the earlier ones.
        *place = Transform::from_translation(at.extend(1.0 + 0.05 * icon.territory as f32))
            .with_scale(Vec3::new(icon.scale, icon.scale, 0.1));
        let mut parts = parts.iter_many_mut(children);
        while let Some(Ok((part, mut place, mut visibility))) = parts.fetch_next() {
            place.rotation = Quat::from_rotation_z(turn);
            visibility.set_if_neq(match *part == shown {
                true => Visibility::Inherited,
                false => Visibility::Hidden,
            });
        }
    }
}

/// `WorldMapUICamera`: what a picture narrower than 16:9 changes.
const WIDE: f32 = 1.7777;

#[allow(clippy::type_complexity)]
pub(super) fn draw_general(
    time: Res<Time>,
    camera: Single<&Camera, With<InterfaceCamera>>,
    mut general: Single<&mut General>,
    mut art: Art,
    mut parts: Query<(
        &Part,
        &mut Transform,
        Option<&mut Sprite>,
        Option<&MeshMaterial2d<MapMaterial>>,
    )>,
) {
    general.step(time.delta_secs());
    let heights = general.heights();
    let is_wide = aspect(&camera) >= WIDE;
    let aside = if is_wide { 0.0 } else { -12.0 };
    let id = TERRITORIES[general.about].id;
    for (part, mut place, sprite, material) in &mut parts {
        let place = &mut place.translation;
        match part {
            Part::Bottom => place.y = heights.bottom + 7.5,
            Part::Top => place.y = heights.top - 7.5,
            Part::Threat => place.y = heights.top - 8.9,
            Part::Body => (place.x, place.y) = (64.5 + aside, heights.general),
            Part::Head => {
                (place.x, place.y) = (66.48 + aside, heights.general + 13.92);
                if let Some(mut look) = material.and_then(|m| art.materials.get_mut(&m.0)) {
                    look.look.tiles.x = (227.0 + 60.0 * general.frame() as f32) / 1247.0;
                }
            }
            Part::Words => {
                place.x = 64.5 - 85.62 + if is_wide { 0.0 } else { 7.0 };
                place.y = heights.general - 11.47;
            }
        }
        if let Some(mut sprite) = sprite {
            let (name, size) = match part {
                Part::Threat => ("threat", Vec2::new(600.0, 48.0) / THREAT),
                Part::Words => {
                    let scale = if is_wide { 1.0 } else { 0.78 };
                    ("says", Vec2::new(1223.0, 139.0) / WORDS * scale)
                }
                _ => continue,
            };
            sprite.image = art.sprite(&format!("{name}_{id}"), true);
            sprite.custom_size = Some(size);
        }
    }
}

/// `GeneralUI.Update`: one sentence after another.
pub(super) fn speak(
    general: Single<&General>,
    voices: Query<(), With<Voice>>,
    mut speaker: Speaker,
    mut globe: ResMut<Globe>,
) {
    if general.talks() && voices.is_empty() {
        let voice = speaker.one_of("general", VOICE_VOLUME, &mut globe.seed);
        speaker.commands.entity(voice).insert(Voice);
    }
}

/// `WorldMapMusic`: one layer of the music rises and the others fall.
pub(super) fn play_music(
    time: Res<Time>,
    globe: Res<Globe>,
    settings: Res<GameSettings>,
    helicopter: Single<&Helicopter>,
    mut layers: Query<(&mut Layer, &mut AudioSink), Without<Engine>>,
    mut engine: Query<&mut AudioSink, With<Engine>>,
) {
    let loudness = settings.volume_scale();
    let wanted = globe.below.map_or("worldmap", |index| {
        music(globe.states[index], TERRITORIES[index].territory.theme())
    });
    let step = MUSIC_FADE * time.delta_secs();
    for (mut layer, mut sink) in &mut layers {
        let most = match layer.0 {
            "jungle" => MUSIC_VOLUME * 1.15,
            _ => MUSIC_VOLUME,
        };
        let change = if layer.0 == wanted {
            step * MUSIC_RISE
        } else {
            -step
        };
        layer.1 = (layer.1 + change).clamp(0.0, most);
        sink.set_volume(Volume::Linear(layer.1 * loudness));
    }
    for mut sink in &mut engine {
        sink.set_volume(Volume::Linear(ENGINE_VOLUME * loudness));
        sink.set_speed(helicopter.pitch());
    }
}

pub(super) fn close(
    mut commands: Commands,
    globe: Res<Globe>,
    mut shelf: ResMut<super::art::Shelf>,
    mut host: ResMut<HostMap>,
    things: Query<Entity, With<OnMap>>,
    mut cameras: Query<&mut Camera>,
) {
    for entity in &things {
        commands.entity(entity).try_despawn();
    }
    for sleeper in &globe.sleepers {
        if let Ok(mut camera) = cameras.get_mut(*sleeper) {
            camera.is_active = true;
        }
    }
    // Release the 3D globe textures, meshes, materials, and shadow/SSAO render
    // targets when returning to 2D gameplay so they do not stay resident in GPU RAM.
    *shelf = super::art::Shelf::default();
    host.clear();
    commands.remove_resource::<Globe>();
}
