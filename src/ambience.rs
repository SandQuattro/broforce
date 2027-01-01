//! `Sound.LateUpdate`: the background sound of a level and the single sounds
//! above it. [`Weather`] says which one plays.

use bevy::audio::{AudioPlayer, AudioSink, AudioSinkPlayback, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::SoundBank;
use crate::doodads::Checkpoint;
use crate::hanging::chance;
use crate::menu::GameScreen;
use crate::player::Player;
use crate::save::GameSettings;
use crate::weather::{Ambience, Weather};

/// `ambienceVolume`.
const LOOP_VOLUME: f32 = 0.6;
const RISE: f32 = 0.15;
const FALL: f32 = 1.5;
/// `ambientEffects.volume`.
const EFFECT_VOLUME: f32 = 0.75;

/// The background sound that plays now.
#[derive(Component)]
pub struct AmbientLoop {
    kind: Ambience,
    volume: f32,
}

/// One of the single sounds of a background.
#[derive(Component)]
pub struct AmbientEffect;

/// `CheckPoint.SpatialSound` of the flags that are up.
#[allow(clippy::type_complexity)]
pub fn flap_flags(
    mut commands: Commands,
    bank: Res<SoundBank>,
    settings: Option<Res<GameSettings>>,
    heroes: Query<&Transform, (With<Player>, Without<Checkpoint>)>,
    mut flags: Query<(
        Entity,
        &Checkpoint,
        Option<&mut AudioSink>,
        Has<AudioPlayer>,
    )>,
) {
    const REACH: f32 = 128.0;
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let hero_positions: Vec<Vec2> = heroes.iter().map(|h| h.translation.truncate()).collect();
    if hero_positions.is_empty() {
        return;
    }
    for (entity, flag, sink, is_playing) in &mut flags {
        if !flag.activated {
            continue;
        }
        let loudest = if flag.is_super { 0.7 } else { 0.25 };
        let away = hero_positions
            .iter()
            .map(|p| p.distance(flag.cell))
            .fold(f32::INFINITY, f32::min);
        let volume = Volume::Linear((1.0 - away / REACH).max(0.0) * loudest * scale);
        if let Some(mut sink) = sink {
            sink.set_volume(volume);
        } else if !is_playing {
            let clip = bank.bank.get(bro_audio::WORLD_FLAG_FLAP[0] as usize);
            commands.entity(entity).insert((
                AudioPlayer::new(clip.cloned().unwrap_or_default()),
                PlaybackSettings::LOOP.with_volume(volume),
            ));
        }
    }
}

/// The clips of a background: the loop first, then the single sounds.
fn clips(kind: Ambience) -> &'static [u16] {
    match kind {
        Ambience::Jungle => bro_audio::AMBIENCE_JUNGLE,
        Ambience::City => bro_audio::AMBIENCE_CITY,
        Ambience::BurningJungle => bro_audio::AMBIENCE_BURNING_JUNGLE,
        Ambience::AlienCave => bro_audio::AMBIENCE_ALIEN_CAVE,
        Ambience::Hell => bro_audio::AMBIENCE_HELL,
        Ambience::HellFire => bro_audio::AMBIENCE_HELL_FIRE,
        Ambience::Rain => bro_audio::AMBIENCE_RAIN,
        Ambience::HeavyRain => bro_audio::AMBIENCE_HEAVY_RAIN,
        Ambience::Desert => bro_audio::AMBIENCE_DESERT,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn play_ambience(
    mut commands: Commands,
    time: Res<Time>,
    bank: Res<SoundBank>,
    weather: Res<Weather>,
    settings: Option<Res<GameSettings>>,
    screen: Option<Res<GameScreen>>,
    mut loops: Query<(Entity, &mut AmbientLoop, Option<&mut AudioSink>)>,
    effects: Query<(), With<AmbientEffect>>,
    mut pause: Local<f32>,
) {
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let on_menu = screen.is_some_and(|screen| {
        matches!(
            *screen,
            GameScreen::MainMenu
                | GameScreen::Join
                | GameScreen::HeroSelect
                | GameScreen::Online
                | GameScreen::ExtraModes
                | GameScreen::CustomCampaigns
                | GameScreen::Editor
        )
    });
    let wanted = weather.ambience.filter(|_| !on_menu);
    let dt = time.delta_secs();
    let mut first_volume = 0.0;
    let mut plays = false;
    for (entity, mut sound, sink) in &mut loops {
        match wanted {
            Some(kind) if kind == sound.kind => {
                plays = true;
                sound.volume = (sound.volume + RISE * dt).min(LOOP_VOLUME);
            }
            Some(kind) => {
                // `PlayAutomaticAmbient` after the rain begins from silence.
                if kind.is_rain() || !sound.kind.is_rain() {
                    first_volume = sound.volume;
                }
                sound.volume = 0.0;
            }
            None => sound.volume -= FALL * dt,
        }
        if sound.volume <= 0.0 && !plays {
            commands.entity(entity).despawn();
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(sound.volume * scale));
        }
    }
    let Some(kind) = wanted else {
        return;
    };
    let clip = |index: usize| {
        let clip = bank.bank.get(clips(kind)[index] as usize);
        AudioPlayer::new(clip.cloned().unwrap_or_default())
    };
    if !plays {
        let volume = Volume::Linear(first_volume * scale);
        let settings = PlaybackSettings::LOOP.with_volume(volume);
        let sound = AmbientLoop {
            kind,
            volume: first_volume,
        };
        commands.spawn((clip(0), settings, sound));
    }
    let single = clips(kind).len() - 1;
    if single == 0 || !effects.is_empty() {
        return;
    }
    *pause -= dt;
    if *pause < 0.0 {
        let luck = chance(time.elapsed_secs());
        *pause = 1.0 + chance(luck * 100.0) * 4.0;
        let volume = Volume::Linear(EFFECT_VOLUME * scale);
        let settings = PlaybackSettings::DESPAWN.with_volume(volume);
        let index = 1 + (luck * single as f32) as usize;
        commands.spawn((clip(index.min(single)), settings, AmbientEffect));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::tests::silent_bank;
    use crate::level::{BiomeTheme, LevelMeta};
    use std::time::Duration;

    fn app() -> App {
        let meta = LevelMeta {
            weather: 6,
            ambience: 1,
            ..default()
        };
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(silent_bank())
            .insert_resource(Weather::new(BiomeTheme::Forest, &meta))
            .add_systems(Update, play_ambience);
        app
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 20.0) as usize {
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(Duration::from_millis(50));
            app.update();
        }
    }

    fn background(app: &mut App) -> Option<(Ambience, f32)> {
        let mut loops = app.world_mut().query::<&AmbientLoop>();
        assert!(loops.iter(app.world()).count() < 2);
        let sound = loops.iter(app.world()).next()?;
        Some((sound.kind, sound.volume))
    }

    fn change(app: &mut App, rain: u8, ambience: u8) {
        let mut weather = app.world_mut().resource_mut::<Weather>();
        weather.change(1, rain, ambience);
    }

    #[test]
    fn the_background_rises_slowly_and_falls_fast() {
        let mut app = app();
        run(&mut app, 1.0);
        assert_eq!(background(&mut app), None);

        change(&mut app, 1, 7);
        run(&mut app, 2.0);
        let (kind, volume) = background(&mut app).unwrap();
        assert_eq!(kind, Ambience::AlienCave);
        assert!((0.28..0.31).contains(&volume), "{volume}");
        run(&mut app, 5.0);
        assert_eq!(background(&mut app).unwrap().1, LOOP_VOLUME);

        change(&mut app, 1, 1);
        run(&mut app, 0.2);
        let (_, volume) = background(&mut app).unwrap();
        assert!((0.25..0.35).contains(&volume), "{volume}");
        run(&mut app, 0.3);
        assert_eq!(background(&mut app), None);
    }

    #[test]
    fn rain_takes_over_the_volume_but_the_sound_after_it_does_not() {
        let mut app = app();
        change(&mut app, 1, 4);
        run(&mut app, 5.0);
        change(&mut app, 3, 0);
        run(&mut app, 0.1);
        assert_eq!(background(&mut app), Some((Ambience::Rain, LOOP_VOLUME)));
        change(&mut app, 4, 0);
        run(&mut app, 0.1);
        let (kind, volume) = background(&mut app).unwrap();
        assert_eq!(kind, Ambience::Jungle);
        assert!(volume < 0.05, "{volume}");
    }

    #[test]
    fn single_sounds_follow_one_another_with_a_pause() {
        let mut app = app();
        let effect = |app: &mut App| {
            let mut effects = app
                .world_mut()
                .query_filtered::<Entity, With<AmbientEffect>>();
            assert!(effects.iter(app.world()).count() < 2);
            effects.iter(app.world()).next()
        };
        // The jungle has none.
        change(&mut app, 1, 3);
        run(&mut app, 8.0);
        assert_eq!(effect(&mut app), None);

        change(&mut app, 1, 7);
        run(&mut app, 0.1);
        let first = effect(&mut app).expect("the first comes at once");
        run(&mut app, 8.0);
        assert_eq!(effect(&mut app), Some(first), "it still plays");
        app.world_mut().despawn(first);
        run(&mut app, 0.9);
        assert_eq!(effect(&mut app), None);
        run(&mut app, 4.3);
        assert!(effect(&mut app).is_some());
    }

    #[test]
    fn the_main_menu_is_quiet() {
        let mut app = app();
        change(&mut app, 1, 7);
        run(&mut app, 1.0);
        app.insert_resource(GameScreen::MainMenu);
        run(&mut app, 1.0);
        assert_eq!(background(&mut app), None);
    }
}
