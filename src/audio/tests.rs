use std::time::Duration;

use bevy::audio::{AudioPlayer, PlaybackSettings};
use bevy::prelude::*;

use crate::assets::bro_audio::{self, ALL_CLIPS, BRO_AUDIO};
use crate::assets::local_assets_dir;
use crate::doodads::PureEvil;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::{Explosion, Player};
use crate::triggers::LevelCue;

use super::catalog::sfx_volume;
use super::*;

pub(crate) fn silent_bank() -> SoundBank {
    SoundBank {
        sfx: std::array::from_fn(|_| Handle::default()),
        bank: vec![Handle::default(); ALL_CLIPS.len()],
        music_menu: Handle::default(),
        music_action: Handle::default(),
        music_boss: Handle::default(),
        music_satan: Handle::default(),
        music_satan_chant: Handle::default(),
        music_hell_pulse: Handle::default(),
        music_hell_chase: Handle::default(),
        music_mech_pulse: Handle::default(),
        music_soldier_pulse: Handle::default(),
        music_alien: Handle::default(),
        music_alien_creepy: Handle::default(),
        music_alien_pulse: Handle::default(),
        music_alien_boss: Handle::default(),
        music_swiss_army_pulse: Handle::default(),
        music_forest_boss: Handle::default(),
        music_star_spangled: Handle::default(),
        music_war_pulse: Handle::default(),
        music_desert: Handle::default(),
        music_muscle_temple_pulse: Handle::default(),
        music_desert_boss: Handle::default(),
        heart_beat: Handle::default(),
        music_victory: Handle::default(),
        music_flight: Handle::default(),
        flight_engine: Handle::default(),
    }
}

#[test]
fn weapon_sfx_maps_projectile_classes_to_expected_clips() {
    assert_eq!(weapon_sfx("BulletRambro", 0), Sfx::Rifle);
    assert_eq!(weapon_sfx("Rocket", 1), Sfx::Rocket);
    assert_eq!(weapon_sfx("NoisyCricket", 8), Sfx::NoisyCricket);
    assert_eq!(weapon_sfx("FlameBullet", 2), Sfx::Flame);
    assert_eq!(weapon_sfx("FlameShotgunProjectile", 46), Sfx::Shotgun);
    assert_eq!(weapon_sfx("BulletRambro", 46), Sfx::Shotgun);
    assert_eq!(weapon_sfx("None", 35), Sfx::SwordSlash);
    assert_eq!(weapon_sfx("BulletShockWave", 31), Sfx::SwordSlash);
    assert_eq!(weapon_sfx("Projectile", 3), Sfx::Shotgun);
    assert_eq!(weapon_sfx("Projectile", 21), Sfx::Cannon);
    assert_eq!(weapon_sfx("BulletSnakeBroskin", 12), Sfx::Whip);
    assert_eq!(weapon_sfx("Projectile", 30), Sfx::Electric);
    assert_eq!(weapon_sfx("BulletSnakeBroskin", 32), Sfx::Magnum);
    assert_eq!(weapon_sfx("RocketTankbro", 33), Sfx::Cannon);
    assert_eq!(weapon_sfx("BulletSnakeBroskin", 37), Sfx::Sniper);
}

#[test]
fn emit_sfx_writes_when_message_bus_is_registered() {
    let mut msgs = Messages::<Sfx>::default();
    let mut app = App::new();
    app.insert_resource(msgs);
    app.world_mut()
        .resource_mut::<Messages<Sfx>>()
        .write(Sfx::Jump);
    msgs = app.world_mut().remove_resource::<Messages<Sfx>>().unwrap();
    let drained: Vec<Sfx> = msgs.drain().collect();
    assert_eq!(drained, vec![Sfx::Jump]);
}

#[test]
fn all_48_bros_have_authentic_sound_banks_and_extracted_wavs() {
    assert_eq!(BRO_AUDIO.len(), 48);
    assert!(!bro_audio::ANNOUNCER_BROFORCE.is_empty());
    assert!(!bro_audio::ANNOUNCER_MISSION_FAILED.is_empty());
    assert!(!bro_audio::ANNOUNCER_CELEBRATION.is_empty());
    assert!(!bro_audio::ANNOUNCER_ENCOURAGEMENT.is_empty());
    assert!(!bro_audio::WORLD_EXPLOSION.is_empty());
    for (id, def) in BRO_AUDIO.iter().enumerate() {
        assert!(!def.attack.is_empty(), "bro {id} missing attackSounds");
        assert!(!def.death.is_empty(), "bro {id} missing death voice");
        assert!(!def.melee.is_empty(), "bro {id} missing melee sounds");
        assert!(!def.yeah.is_empty(), "bro {id} missing yeah cheer");
        assert!(!def.announcer.is_empty(), "bro {id} missing announcer clip");
        assert!(!variant_slice(Sfx::BroPrimary, id).is_empty());
        assert!(!variant_slice(Sfx::AnnouncerBro, id).is_empty());
    }
    // Verify extracted WAV files exist on disk when local cache is present.
    let root = local_assets_dir();
    if !root.join("audio/bank").exists() {
        return;
    }
    for rel in ALL_CLIPS {
        let trimmed = rel.strip_prefix("local/").unwrap_or(rel);
        let p = root.join(trimmed);
        assert!(
            p.exists() && p.metadata().map(|m| m.len() > 44).unwrap_or(false),
            "missing or empty extracted WAV: {}",
            p.display()
        );
    }
}

/// The table of the last starts has a place for every sound.
#[test]
fn the_announcer_is_heard() {
    for phrase in [
        Sfx::AnnouncerBroforce,
        Sfx::AnnouncerChooseBro,
        Sfx::AnnouncerMissionFailed,
        Sfx::AnnouncerMissionFailedDesperate,
        Sfx::AnnouncerCelebration,
        Sfx::AnnouncerEncouragement,
        Sfx::AnnouncerSatanLaugh,
        Sfx::AnnouncerBro,
    ] {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_message::<Sfx>();
        app.insert_resource(silent_bank());
        app.add_systems(Update, play_sfx);
        app.world_mut().write_message(phrase);
        app.update();
        let world = app.world_mut();
        let players = world.query::<&AudioPlayer>().iter(world).count();
        assert_eq!(players, 1, "{phrase:?}");
    }
}

#[test]
fn music_switches_between_action_boss_victory_and_silent() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_message::<LevelCue>();
    app.insert_resource(MusicState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(silent_bank());
    app.world_mut().spawn((
        Player {
            spawn: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: true,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: crate::player::Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: 0.0667,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 0,
            using_special: false,
            special_thrown: false,
        },
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
    app.world_mut().spawn((
        PureEvil {
            health: 20,
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        },
        Transform::from_xyz(500.0, 0.0, 0.0),
    ));
    app.add_systems(Update, update_music);

    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Action
    );

    // Move Satan into boss range -> boss music.
    {
        let mut q = app
            .world_mut()
            .query_filtered::<&mut Transform, With<PureEvil>>();
        q.single_mut(app.world_mut()).unwrap().translation.x = 120.0;
    }
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Boss
    );

    // Boarding the helicopter -> victory fanfare.
    app.world_mut().resource_mut::<ExtractionState>().phase =
        crate::extraction::ExtractionPhase::Leaving;
    app.update();
    let st = app.world().resource::<MusicState>();
    assert_eq!(st.current, MusicTrack::Victory);

    // Mission fail -> silent music.
    app.world_mut().resource_mut::<MissionFail>().active = true;
    app.update();
    let st = app.world().resource::<MusicState>();
    assert_eq!(st.current, MusicTrack::Silent);

    // The map and the flight to the next territory have their own music.
    app.insert_resource(MissionFail::default());
    app.insert_resource(ExtractionState::default());
    app.update();
    let track = |app: &App| app.world().resource::<MusicState>().current;
    assert_eq!(track(&app), MusicTrack::Boss);
    for screen in [GameScreen::Flight, GameScreen::Playing, GameScreen::Map] {
        app.insert_resource(screen);
        app.update();
        let is_silent = track(&app) == MusicTrack::Silent;
        assert_eq!(is_silent, screen != GameScreen::Playing, "{screen:?}");
    }
}

/// `SwitchToBossMusic`, `SwitchToOminousMusic`, and `FadeOutMusic`.
#[test]
fn events_lead_the_music_of_satans_level() {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.1));
    app.insert_resource(time);
    app.init_resource::<MusicState>();
    app.init_resource::<MissionFail>();
    app.init_resource::<ExtractionState>();
    app.insert_resource(silent_bank());
    app.add_message::<LevelCue>();
    app.add_systems(Update, update_music);
    let after = |app: &mut App, kind: i32, arg: i32, frames: usize| {
        app.world_mut().write_message(LevelCue { kind, arg });
        for _ in 0..frames {
            app.update();
        }
        let music = app.world().resource::<MusicState>();
        (music.current, (music.fade.hush * 10.0).round() as i32)
    };
    use MusicTrack::*;
    // Other bosses have no tracks yet.
    assert_eq!(after(&mut app, 3, 20, 1), (Action, 0));
    assert_eq!(after(&mut app, 12, 0, 5), (Action, 0));

    let commands = &mut app.world_mut().commands();
    crate::beefy_satan::spawn_satan(commands, Handle::default(), Vec2::ZERO);
    app.world_mut().flush();
    assert_eq!(after(&mut app, 12, 0, 10), (Action, 5));
    assert_eq!(after(&mut app, 0, 0, 20), (Action, 10));
    // `fadeSpeed` of 0.02 to 0.66 of the volume of 0.3.
    assert_eq!(after(&mut app, 17, 10, 50), (SatanChant, 5));
    assert_eq!(after(&mut app, 0, 0, 60), (SatanChant, 0));
    assert_eq!(after(&mut app, 3, 20, 1), (Satan, 0));
    assert_eq!(after(&mut app, 12, 0, 30), (Satan, 10));
    assert_eq!(after(&mut app, 17, 13, 1), (HellChase, 0));
    app.world_mut().resource_mut::<MissionFail>().active = true;
    assert_eq!(after(&mut app, 0, 0, 1).0, Silent);
}

#[test]
fn camera_sound_falloff_matches_sound_play_audio_clip() {
    // Directly under camera: dz = 70.35988 -> 1 - (70.35988 - 64)/286 ≈ 0.9778
    let center = camera_sound_falloff(Vec2::ZERO, Vec2::ZERO);
    assert!((center - 0.97776).abs() < 0.001, "center={center}");
    // Screen edge (~227 px): dist ≈ 237.65 -> ≈ 0.3928
    let edge = camera_sound_falloff(Vec2::new(227.0, 0.0), Vec2::ZERO);
    assert!((edge - 0.3928).abs() < 0.002, "edge={edge}");
    // Far offscreen clamps to 0.1 floor.
    let far = camera_sound_falloff(Vec2::new(500.0, 0.0), Vec2::ZERO);
    assert!((far - 0.1).abs() < 1e-5, "far={far}");
}

#[test]
fn play_sfx_attenuates_spatial_and_explosion_sounds_but_not_announcer() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_message::<Sfx>();
    app.add_message::<SfxAt>();
    app.add_message::<Explosion>();
    app.insert_resource(silent_bank());
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
    app.add_systems(Update, play_sfx);

    // Far positioned SFX clamps to 0.1x base volume.
    app.world_mut().write_message(SfxAt {
        sfx: Sfx::MookDeath,
        at: Vec2::new(500.0, 0.0),
    });
    // Far explosion attenuates bare Sfx::Explosion on the same frame.
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(500.0, 0.0),
        radius: 32.0,
        damage: 10,
        ..default()
    });
    app.world_mut().write_message(Sfx::Explosion);
    // Announcer is never attenuated even via SfxAt.
    app.world_mut().write_message(SfxAt {
        sfx: Sfx::AnnouncerBroforce,
        at: Vec2::new(500.0, 0.0),
    });
    app.update();

    let world = app.world_mut();
    let mut vols: Vec<f32> = world
        .query::<&PlaybackSettings>()
        .iter(world)
        .map(|p| p.volume.to_linear())
        .collect();
    vols.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(vols.len(), 3, "{vols:?}");
    assert!(
        (vols[0] - sfx_volume(Sfx::MookDeath) * 0.1).abs() < 0.001,
        "{vols:?}"
    );
    assert!(
        (vols[1] - sfx_volume(Sfx::Explosion) * 0.1).abs() < 0.001,
        "{vols:?}"
    );
    assert!(
        (vols[2] - sfx_volume(Sfx::AnnouncerBroforce)).abs() < 0.001,
        "{vols:?}"
    );
}
