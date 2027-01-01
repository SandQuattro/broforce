use std::f32::consts::TAU;

use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::prelude::*;

use crate::assets::{L1Background, local_assets_dir};
use crate::audio::{HeliLoopAudio, MusicPlayer, SoundBank};
use crate::extraction::ExtractionSprites;
use crate::flow::{LONGEST_STEP, MissionFail, Remains, Reveal};
use crate::input::sample_input_with_bindings;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::GameScreen;
use crate::parallax::{Lcg, ParallaxCamera, ParallaxXOffset};
use crate::save::GameSettings;

use super::land::spawn_land;
use super::{
    Blades, CURTAIN, Curtain, ENGINE_VOLUME, Flight, Helicopter, MUSIC_AFTER, MUSIC_FROM,
    MUSIC_VOLUME, WIND, flight_engine_rolloff,
};

/// One of the four pictures of the rotor.
const ROTOR: Vec2 = Vec2::new(96.0, 16.0);

/// Clears the stage for a flight that is due.
#[allow(clippy::too_many_arguments)]
pub fn take_off(
    mut commands: Commands,
    mut flight: ResMut<Flight>,
    campaign: Res<CampaignState>,
    campaign_kind: Option<Res<CampaignKind>>,
    mut screen: ResMut<GameScreen>,
    mut images: ResMut<Assets<Image>>,
    sprites: Res<ExtractionSprites>,
    mut remains: Remains,
    mut cameras: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
) {
    if !std::mem::take(&mut flight.is_due) {
        return;
    }
    let Ok((camera, mut view)) = cameras.single_mut() else {
        return;
    };
    *screen = GameScreen::Flight;
    remains.clear(&mut commands);
    *view = Transform::from_translation(Vec2::ZERO.extend(view.translation.z));

    let kind = campaign_kind
        .as_deref()
        .copied()
        .unwrap_or(CampaignKind::WorldMap);
    let to = campaign.territory_for(kind);
    let land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
    spawn_land(&mut commands, to.theme(), &land, &mut Lcg::from_clock());
    let helicopter = Helicopter::new(to);
    commands.spawn((
        helicopter.transform(),
        helicopter,
        Visibility::Inherited,
        parts(&sprites),
    ));
    commands.spawn((
        Curtain,
        Sprite::from_color(Color::BLACK, CURTAIN),
        Transform::from_xyz(-CURTAIN.x, 0.0, 600.0),
        ChildOf(camera),
    ));
    Reveal::spawn(&mut commands, camera);
}

fn parts(sprites: &ExtractionSprites) -> impl Bundle + use<> {
    let part = |image: &Handle<Image>, size: Vec2| Sprite {
        image: image.clone(),
        rect: Some(Rect::from_corners(Vec2::ZERO, size)),
        ..default()
    };
    let rotor = Sprite {
        flip_x: true,
        ..part(&sprites.rotor, ROTOR)
    };
    children![
        (
            part(&sprites.body, Vec2::new(96.0, 64.0)),
            Transform::from_xyz(0.0, 34.0, 0.0),
        ),
        (Blades::Main, rotor, Transform::from_xyz(0.0, 41.0, 0.2)),
        (
            Blades::Tail,
            part(&sprites.tail_blade, Vec2::splat(32.0)),
            Transform::from_xyz(-34.0, 30.0, 0.25),
        ),
    ]
}

/// The flight itself. It ends with the start of the level.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    settings: Option<Res<GameSettings>>,
    bank: Res<SoundBank>,
    mut wind: ResMut<ParallaxXOffset>,
    mut fail: ResMut<MissionFail>,
    mut screen: ResMut<GameScreen>,
    stage: crate::flow::Stage,
    mut net: Option<ResMut<crate::net::NetSession>>,
    mut helicopters: Query<(&mut Helicopter, &mut Transform)>,
    mut blades: Query<(&Blades, &mut Transform, &mut Sprite), Without<Helicopter>>,
    mut curtains: Query<&mut Transform, (With<Curtain>, Without<Helicopter>, Without<Blades>)>,
    mut engine_sinks: Query<&mut AudioSink, With<HeliLoopAudio>>,
) {
    let Ok((mut helicopter, mut place)) = helicopters.single_mut() else {
        return;
    };
    let loudness = settings.as_ref().map_or(1.0, |s| s.volume_scale());
    let sound = |clip: &Handle<AudioSource>, volume: f32| {
        let volume = Volume::Linear(volume * loudness);
        let settings = PlaybackSettings::LOOP.with_volume(volume);
        (AudioPlayer::new(clip.clone()), settings)
    };
    if helicopter.age == 0.0 {
        let start_vol = ENGINE_VOLUME * flight_engine_rolloff(helicopter.place);
        let engine_clip = bank.named_clip("flight_engine");
        commands.spawn((sound(&engine_clip, start_vol), HeliLoopAudio));
    }
    let dt = time.delta_secs().min(LONGEST_STEP);
    let before = helicopter.age;
    helicopter.advance(dt);
    let engine_vol =
        Volume::Linear(ENGINE_VOLUME * flight_engine_rolloff(helicopter.place) * loudness);
    for mut sink in &mut engine_sinks {
        sink.set_volume(engine_vol);
    }
    if (before..helicopter.age).contains(&MUSIC_AFTER) {
        let flight_clip = bank.named_clip("music_flight");
        let (clip, settings) = sound(&flight_clip, MUSIC_VOLUME);
        let settings = settings.with_start_position(MUSIC_FROM);
        commands.spawn((clip, settings, MusicPlayer));
    }
    wind.0 -= WIND * dt;
    *place = helicopter.transform();
    for (blades, mut place, mut sprite) in &mut blades {
        match blades {
            Blades::Main => {
                let frame = (helicopter.age / 0.0167) as u32 % 4;
                let corner = Vec2::new(frame as f32 * ROTOR.x, 0.0);
                sprite.rect = Some(Rect::from_corners(corner, corner + ROTOR));
            }
            Blades::Tail => {
                let turned = helicopter.age * 3000_f32.to_radians();
                place.rotation = Quat::from_rotation_z(turned % TAU);
            }
        }
    }

    let is_client = net.as_deref().is_some_and(|n| n.is_client());
    if is_client {
        // Online Clients wait for Host's `SceneStart` rather than locally reloading
        // the mission; pressing Escape cleanly disconnects and clears Flight entities/audio.
        if keys.just_pressed(KeyCode::Escape) {
            if let Some(n) = net.as_deref_mut() {
                n.stop();
            }
            stage.clear(&mut commands);
            *fail = MissionFail::default();
            *wind = ParallaxXOffset::default();
            *screen = GameScreen::MainMenu;
        }
        return;
    }
    let bindings = settings.map(|s| s.keys).unwrap_or_default();
    let input = sample_input_with_bindings(&keys, &mouse, pads, &bindings);
    // `InputReader.SkipPressed`.
    let is_skipped = input.fire_just_pressed
        || input.jump_button_just_pressed
        || input.special_just_pressed
        || keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter])
        || pads
            .iter()
            .any(|pad| pad.just_pressed(GamepadButton::Start));
    if helicopter.swipe(is_skipped, dt) {
        fail.restart = true;
        *screen = GameScreen::Playing;
    }
    if let (Some(edge), Ok(mut curtain)) = (helicopter.black_to, curtains.single_mut()) {
        curtain.translation.x = edge - CURTAIN.x * 0.5;
    }
}
