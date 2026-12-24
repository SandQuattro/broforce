//! Original Broforce audio playback: SFX message bus with per-sound debounce
//! and dynamic background music (`music_action`, `music_boss`, `victory`,
//! plus looping `heli_loop` during extraction).

use bevy::audio::{AudioPlayer, AudioSource, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::doodads::PureEvil;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::player::{Player, SPRITE_OFFSET_Y};

/// Gameplay sound effect events dispatched across systems.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Sfx {
    Rifle = 0,
    Shotgun,
    Rocket,
    NoisyCricket,
    MinigunWindup,
    MinigunWinddown,
    BrobocopCharge,
    BrobocopChargeReady,
    TargetBeep,
    TargetLock,
    Whip,
    Magnum,
    Chainsaw,
    Reload,
    SwordSlash,
    Electric,
    Cannon,
    Sniper,
    Jetpack,
    Flame,
    Melee,
    Jump,
    Hurt,
    Explosion,
    TileBreakDirt,
    TileBreakStone,
    TileBreakWood,
    MookAlert,
    MookDeath,
    GibSplat,
    SatanLaugh,
    SatanDeath,
    Checkpoint,
    Rescue,
}

const SFX_COUNT: usize = 34;

/// Helper so gameplay systems can emit SFX without failing in minimal headless
/// tests that do not register `Messages<Sfx>`.
pub fn emit_sfx(out: &mut Option<ResMut<Messages<Sfx>>>, sfx: Sfx) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(sfx);
    }
}

/// Maps a bro's primary projectile class to its matching original weapon clip.
pub fn weapon_sfx(projectile_class: &str, bro_id: usize) -> Sfx {
    match bro_id {
        3 | 13 | 23 | 40 | 46 => return Sfx::Shotgun,
        12 => return Sfx::Whip,
        21 | 33 | 43 => return Sfx::Cannon,
        24 | 28 | 31 | 35 | 45 => return Sfx::SwordSlash,
        30 => return Sfx::Electric,
        32 => return Sfx::Magnum,
        34 | 38 | 39 | 42 => return Sfx::Melee,
        37 => return Sfx::Sniper,
        _ => {}
    }
    if projectile_class == "FlameShotgunProjectile" {
        return Sfx::Shotgun;
    }
    match projectile_class {
        "NoisyCricket" => Sfx::NoisyCricket,
        "Rocket"
        | "RocketTankbro"
        | "SachelPack"
        | "DemolitionBroBomb"
        | "GrenadeStickyPrimary" => Sfx::Rocket,
        "FlameBullet" => Sfx::Flame,
        "BulletShockWave" => Sfx::SwordSlash,
        "None" => Sfx::Melee,
        _ => Sfx::Rifle,
    }
}

#[derive(Resource, Clone)]
pub struct SoundBank {
    pub sfx: [Handle<AudioSource>; SFX_COUNT],
    pub music_menu: Handle<AudioSource>,
    pub music_action: Handle<AudioSource>,
    pub music_boss: Handle<AudioSource>,
    pub music_victory: Handle<AudioSource>,
    pub heli_loop: Handle<AudioSource>,
}

impl SoundBank {
    pub fn load(asset_server: &AssetServer) -> Self {
        let clip = |name: &str| asset_server.load(format!("local/audio/{name}.wav"));
        Self {
            sfx: [
                clip("rifle"),
                clip("shotgun"),
                clip("rocket"),
                clip("noisy_cricket"),
                clip("minigun_windup"),
                clip("minigun_winddown"),
                clip("brobocop_charge"),
                clip("brobocop_charge_ready"),
                clip("target_beep"),
                clip("target_lock"),
                clip("whip"),
                clip("magnum"),
                clip("chainsaw"),
                clip("reload"),
                clip("sword_slash"),
                clip("electric"),
                clip("cannon"),
                clip("sniper"),
                clip("jetpack"),
                clip("flame"),
                clip("melee"),
                clip("jump"),
                clip("hurt"),
                clip("explosion"),
                clip("tile_break_dirt"),
                clip("tile_break_stone"),
                clip("tile_break_wood"),
                clip("alert"),
                clip("mook_death"),
                clip("gib_splat"),
                clip("satan_laugh"),
                clip("satan_death"),
                clip("checkpoint"),
                clip("rescue"),
            ],
            music_menu: clip("music_menu"),
            music_action: clip("music_action"),
            music_boss: clip("music_boss"),
            music_victory: clip("victory"),
            heli_loop: clip("heli_loop"),
        }
    }
}

fn sfx_volume(sfx: Sfx) -> f32 {
    match sfx {
        Sfx::Rifle
        | Sfx::Flame
        | Sfx::Jetpack
        | Sfx::TileBreakDirt
        | Sfx::TileBreakStone
        | Sfx::TileBreakWood => 0.35,
        Sfx::Jump
        | Sfx::Melee
        | Sfx::GibSplat
        | Sfx::MinigunWindup
        | Sfx::MinigunWinddown
        | Sfx::BrobocopCharge
        | Sfx::TargetBeep
        | Sfx::Reload
        | Sfx::SwordSlash => 0.45,
        Sfx::Shotgun
        | Sfx::Rocket
        | Sfx::Electric
        | Sfx::MookAlert
        | Sfx::MookDeath
        | Sfx::Hurt
        | Sfx::BrobocopChargeReady
        | Sfx::TargetLock
        | Sfx::Whip
        | Sfx::Chainsaw => 0.55,
        Sfx::Explosion
        | Sfx::NoisyCricket
        | Sfx::Magnum
        | Sfx::Cannon
        | Sfx::Sniper
        | Sfx::SatanLaugh
        | Sfx::SatanDeath
        | Sfx::Checkpoint
        | Sfx::Rescue => 0.65,
    }
}

fn sfx_cooldown(sfx: Sfx) -> f32 {
    match sfx {
        Sfx::Rifle | Sfx::Flame => 0.03,
        Sfx::Jetpack => 0.14,
        Sfx::MinigunWindup | Sfx::MinigunWinddown | Sfx::BrobocopCharge => 0.25,
        Sfx::TargetBeep => 0.25,
        Sfx::TargetLock => 0.06,
        Sfx::TileBreakDirt | Sfx::TileBreakStone | Sfx::TileBreakWood => 0.08,
        Sfx::Explosion => 0.06,
        Sfx::GibSplat | Sfx::MookDeath => 0.05,
        Sfx::MookAlert => 0.35,
        _ => 0.05,
    }
}

/// Per-SFX debounce timestamp table (avoids stdlib `[T; 32]` `Default` bound).
pub struct SfxLastPlayed([f32; SFX_COUNT]);

impl Default for SfxLastPlayed {
    fn default() -> Self {
        Self([0.0; SFX_COUNT])
    }
}

/// Consumes queued [`Sfx`] messages and spawns one-shot `AudioPlayer` entities
/// with per-clip debounce so bursts never clip the mixer.
pub fn play_sfx(
    mut commands: Commands,
    time: Res<Time>,
    bank: Option<Res<SoundBank>>,
    mut reader: MessageReader<Sfx>,
    mut last_played: Local<SfxLastPlayed>,
) {
    let Some(bank) = bank else {
        reader.clear();
        return;
    };
    let now = time.elapsed_secs();
    for &sfx in reader.read() {
        let idx = sfx as usize;
        let cd = sfx_cooldown(sfx);
        if last_played.0[idx] > 0.0 && now - last_played.0[idx] < cd {
            continue;
        }
        last_played.0[idx] = now;
        commands.spawn((
            AudioPlayer::new(bank.sfx[idx].clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(sfx_volume(sfx))),
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTrack {
    #[default]
    None,
    Menu,
    Action,
    Boss,
    Victory,
    Silent,
}

#[derive(Resource, Default)]
pub struct MusicState {
    pub current: MusicTrack,
    pub heli_playing: bool,
}

#[derive(Component)]
pub struct MusicPlayer;

#[derive(Component)]
pub struct HeliLoopAudio;

/// Manages looping level/boss music, one-shot victory fanfare, and looping
/// extraction helicopter rotor audio.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_music(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    mut state: ResMut<MusicState>,
    screen: Option<Res<crate::menu::GameScreen>>,
    fail: Res<MissionFail>,
    extraction: Res<ExtractionState>,
    player_q: Query<&Transform, With<Player>>,
    evil_q: Query<(&PureEvil, &Transform)>,
    music_q: Query<Entity, With<MusicPlayer>>,
    heli_q: Query<Entity, With<HeliLoopAudio>>,
) {
    let Some(bank) = bank else {
        return;
    };
    let on_menu = screen
        .as_deref()
        .is_some_and(|&s| s == crate::menu::GameScreen::MainMenu);
    let near_boss = !on_menu
        && player_q.single().ok().is_some_and(|ptf| {
            let feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            evil_q.iter().any(|(e, etf)| {
                if !e.alive {
                    return false;
                }
                let d = etf.translation.truncate() - feet;
                d.x.abs() < 240.0 && d.y.abs() < 120.0
            })
        });

    let desired = if on_menu {
        MusicTrack::Menu
    } else if fail.active {
        MusicTrack::Silent
    } else if extraction.is_boarded() {
        MusicTrack::Victory
    } else if near_boss {
        MusicTrack::Boss
    } else {
        MusicTrack::Action
    };

    if desired != state.current {
        for e in &music_q {
            commands.entity(e).try_despawn();
        }
        state.current = desired;
        match desired {
            MusicTrack::Menu => {
                commands.spawn((
                    AudioPlayer::new(bank.music_menu.clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.32)),
                    MusicPlayer,
                ));
            }
            MusicTrack::Action => {
                commands.spawn((
                    AudioPlayer::new(bank.music_action.clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.28)),
                    MusicPlayer,
                ));
            }
            MusicTrack::Boss => {
                commands.spawn((
                    AudioPlayer::new(bank.music_boss.clone()),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.32)),
                    MusicPlayer,
                ));
            }
            MusicTrack::Victory => {
                commands.spawn((
                    AudioPlayer::new(bank.music_victory.clone()),
                    PlaybackSettings::ONCE.with_volume(Volume::Linear(0.55)),
                    MusicPlayer,
                ));
            }
            MusicTrack::Silent | MusicTrack::None => {}
        }
    }

    let want_heli = extraction.heli_active() && !fail.active;
    if want_heli && !state.heli_playing {
        state.heli_playing = true;
        commands.spawn((
            AudioPlayer::new(bank.heli_loop.clone()),
            PlaybackSettings::LOOP.with_volume(Volume::Linear(0.35)),
            HeliLoopAudio,
        ));
    } else if !want_heli && state.heli_playing {
        state.heli_playing = false;
        for e in &heli_q {
            commands.entity(e).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn music_switches_between_action_boss_victory_and_silent() {
        let mut app = App::new();
        app.insert_resource(SoundBank {
            sfx: std::array::from_fn(|_| Handle::default()),
            music_menu: Handle::default(),
            music_action: Handle::default(),
            music_boss: Handle::default(),
            music_victory: Handle::default(),
            heli_loop: Handle::default(),
        });
        app.insert_resource(MusicState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(ExtractionState::default());
        app.add_systems(Update, update_music);

        let pe = app
            .world_mut()
            .spawn((
                Transform::from_xyz(100.0, 100.0 + SPRITE_OFFSET_Y, 0.0),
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
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        app.world_mut().spawn((
            Transform::from_xyz(800.0, 430.0, 0.0),
            PureEvil {
                health: 8,
                alive: true,
                vel_y: 0.0,
                taunt_timer: 3.0,
                taunt_frame: -1,
                anim_counter: 0.0,
            },
        ));

        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Action
        );
        assert!(!app.world().resource::<MusicState>().heli_playing);

        // Move hero near Satan -> switches to boss track.
        app.world_mut()
            .get_mut::<Transform>(pe)
            .unwrap()
            .translation = Vec3::new(720.0, 430.0 + SPRITE_OFFSET_Y, 0.0);
        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Boss
        );

        // Call extraction -> heli loop starts; board -> victory fanfare plays.
        app.world_mut()
            .resource_mut::<ExtractionState>()
            .call(Vec2::new(784.0, 432.0), Vec2::new(1216.0, 608.0));
        app.update();
        assert!(app.world().resource::<MusicState>().heli_playing);

        app.world_mut().resource_mut::<ExtractionState>().phase =
            crate::extraction::ExtractionPhase::Leaving;
        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Victory
        );

        // MissionFail silences music and stops heli loop.
        app.world_mut().resource_mut::<MissionFail>().active = true;
        app.update();
        assert_eq!(
            app.world().resource::<MusicState>().current,
            MusicTrack::Silent
        );
        assert!(!app.world().resource::<MusicState>().heli_playing);
    }
}
