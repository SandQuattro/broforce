use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;

use crate::entities::boss::ArmoredBoss;
use crate::game_state::GameState;
use crate::profile::UserProfile;

/// Resource holding all original Broforce SFX and music WAV tracks loaded from `assets/local/audio/`.
#[derive(Resource, Clone)]
pub struct SoundBank {
    pub rifle: Handle<AudioSource>,
    pub shotgun: Handle<AudioSource>,
    pub rocket: Handle<AudioSource>,
    pub flame: Handle<AudioSource>,
    pub explosion: Handle<AudioSource>,
    pub jump: Handle<AudioSource>,
    pub melee: Handle<AudioSource>,
    pub alert: Handle<AudioSource>,
    pub rescue: Handle<AudioSource>,
    pub checkpoint: Handle<AudioSource>,
    pub hurt: Handle<AudioSource>,
    pub victory: Handle<AudioSource>,
    pub mook_death: Handle<AudioSource>,
    pub gib_splat: Handle<AudioSource>,
    pub tile_break_dirt: Handle<AudioSource>,
    pub tile_break_wood: Handle<AudioSource>,
    pub tile_break_stone: Handle<AudioSource>,
    pub satan_laugh: Handle<AudioSource>,
    pub satan_death: Handle<AudioSource>,
    pub heli_loop: Handle<AudioSource>,
    pub music_menu: Handle<AudioSource>,
    pub music_action: Handle<AudioSource>,
    pub music_boss: Handle<AudioSource>,
    sfx_volume_bits: Arc<AtomicU32>,
    clock_ms: Arc<AtomicU64>,
    last_explosion_ms: Arc<AtomicU64>,
    last_tile_break_ms: Arc<AtomicU64>,
    last_death_ms: Arc<AtomicU64>,
}

impl SoundBank {
    pub fn set_sfx_volume(&self, vol: f32) {
        self.sfx_volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn sfx_volume(&self) -> f32 {
        f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed))
    }

    pub fn update_clock_ms(&self, ms: u64) {
        self.clock_ms.store(ms, Ordering::Relaxed);
    }

    pub fn play(&self, commands: &mut Commands, sound: Handle<AudioSource>, volume: f32) {
        let master = self.sfx_volume();
        if master <= 0.005 {
            return;
        }
        // Rate-limit overlapping explosion, tile-break, and death clips so big chains stay punchy
        let now = self.clock_ms.load(Ordering::Relaxed);
        if sound == self.explosion {
            let prev = self.last_explosion_ms.load(Ordering::Relaxed);
            if now > 0 && now.saturating_sub(prev) < 55 {
                return;
            }
            self.last_explosion_ms.store(now, Ordering::Relaxed);
        } else if sound == self.tile_break_dirt
            || sound == self.tile_break_wood
            || sound == self.tile_break_stone
        {
            let prev = self.last_tile_break_ms.load(Ordering::Relaxed);
            if now > 0 && now.saturating_sub(prev) < 50 {
                return;
            }
            self.last_tile_break_ms.store(now, Ordering::Relaxed);
        } else if sound == self.mook_death || sound == self.gib_splat {
            let prev = self.last_death_ms.load(Ordering::Relaxed);
            if now > 0 && now.saturating_sub(prev) < 40 {
                return;
            }
            self.last_death_ms.store(now, Ordering::Relaxed);
        }
        commands.spawn((
            AudioPlayer::new(sound),
            PlaybackSettings {
                mode: PlaybackMode::Despawn,
                volume: Volume::Linear((volume * master).clamp(0.0, 1.0)),
                ..default()
            },
        ));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicTrack {
    Menu,
    Action,
    Boss,
}

/// Marker for the active looping background Broforce music track.
#[derive(Component)]
pub struct BgMusic {
    pub track: MusicTrack,
}

/// Keeps `SoundBank` SFX volume, explosion limiter clock, and looping Broforce music in sync.
pub fn sync_audio_and_music(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    profile: Option<Res<UserProfile>>,
    sounds: Res<SoundBank>,
    boss_q: Query<&ArmoredBoss>,
    mut music_q: Query<(Entity, &BgMusic, Option<&mut AudioSink>)>,
) {
    sounds.update_clock_ms((time.elapsed_secs() * 1000.0) as u64);
    let (sfx_vol, music_vol) = profile
        .as_deref()
        .map(|p| (p.sfx_volume, p.music_volume))
        .unwrap_or((0.85, 0.35));
    sounds.set_sfx_volume(sfx_vol);

    let desired_track = match *state.get() {
        GameState::MainMenu => Some(MusicTrack::Menu),
        // Let the original `End Level Sting` victory fanfare ring out cleanly without clashing
        GameState::VictorySequence | GameState::Victory => None,
        GameState::Playing | GameState::Paused | GameState::GameOver => {
            if boss_q.iter().any(|b| !b.is_dead()) {
                Some(MusicTrack::Boss)
            } else {
                Some(MusicTrack::Action)
            }
        }
    };

    let duck = if *state.get() == GameState::Paused {
        0.35
    } else {
        1.0
    };
    let effective_music = (music_vol * duck * 0.55).clamp(0.0, 1.0);

    let mut active_matches = false;
    for (ent, bg, sink) in &mut music_q {
        if Some(bg.track) == desired_track && effective_music > 0.005 {
            active_matches = true;
            if let Some(mut s) = sink {
                s.set_volume(Volume::Linear(effective_music));
            }
        } else {
            commands.entity(ent).despawn();
        }
    }

    if !active_matches
        && effective_music > 0.005
        && let Some(track) = desired_track
    {
        let handle = match track {
            MusicTrack::Menu => sounds.music_menu.clone(),
            MusicTrack::Action => sounds.music_action.clone(),
            MusicTrack::Boss => sounds.music_boss.clone(),
        };
        commands.spawn((
            BgMusic { track },
            AudioPlayer::new(handle),
            PlaybackSettings {
                mode: PlaybackMode::Loop,
                volume: Volume::Linear(effective_music),
                ..default()
            },
        ));
    }
}

/// All 23 extracted original Broforce WAV files expected under `assets/local/`.
#[cfg(test)]
pub const REQUIRED_AUDIO_FILES: &[&str] = &[
    "audio/rifle.wav",
    "audio/shotgun.wav",
    "audio/rocket.wav",
    "audio/flame.wav",
    "audio/explosion.wav",
    "audio/jump.wav",
    "audio/melee.wav",
    "audio/alert.wav",
    "audio/rescue.wav",
    "audio/checkpoint.wav",
    "audio/hurt.wav",
    "audio/victory.wav",
    "audio/mook_death.wav",
    "audio/gib_splat.wav",
    "audio/tile_break_dirt.wav",
    "audio/tile_break_wood.wav",
    "audio/tile_break_stone.wav",
    "audio/satan_laugh.wav",
    "audio/satan_death.wav",
    "audio/heli_loop.wav",
    "audio/music_menu.wav",
    "audio/music_action.wav",
    "audio/music_boss.wav",
];

/// Validates that a byte slice starts with a valid RIFF/WAVE header.
pub fn is_valid_wav(bytes: &[u8]) -> bool {
    bytes.len() >= 44 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE"
}

#[cfg(test)]
fn silent_test_wav() -> Vec<u8> {
    // Minimal 46-byte valid PCM RIFF/WAVE so 100+ headless unit tests never read 60MB of music WAVs.
    let mut buf = Vec::with_capacity(46);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&38u32.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&22050u32.to_le_bytes());
    buf.extend_from_slice(&44100u32.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&2u32.to_le_bytes());
    buf.extend_from_slice(&0i16.to_le_bytes());
    buf
}

fn load_wav_handle(
    root: &Path,
    rel: &str,
    audio_assets: &mut Assets<AudioSource>,
) -> Handle<AudioSource> {
    #[cfg(test)]
    {
        let _ = (root, rel);
        audio_assets.add(AudioSource {
            bytes: Arc::from(silent_test_wav()),
        })
    }
    #[cfg(not(test))]
    {
        let path = root.join(rel);
        let bytes = fs::read(&path).unwrap_or_else(|err| {
            panic!(
                "Missing extracted Broforce audio at {}: {}\n\
                 Please install Broforce.app in /Applications and run:\n\
                 \n    make extract-assets\n",
                path.display(),
                err
            )
        });
        assert!(
            is_valid_wav(&bytes),
            "Invalid WAV file at {} (re-run `make extract-assets`)",
            path.display()
        );
        audio_assets.add(AudioSource {
            bytes: Arc::from(bytes),
        })
    }
}

/// Loads all original Broforce SFX and music WAV tracks from `assets/local/audio/`.
pub fn load_all_sounds(root: &Path, audio_assets: &mut Assets<AudioSource>) -> SoundBank {
    SoundBank {
        rifle: load_wav_handle(root, "audio/rifle.wav", audio_assets),
        shotgun: load_wav_handle(root, "audio/shotgun.wav", audio_assets),
        rocket: load_wav_handle(root, "audio/rocket.wav", audio_assets),
        flame: load_wav_handle(root, "audio/flame.wav", audio_assets),
        explosion: load_wav_handle(root, "audio/explosion.wav", audio_assets),
        jump: load_wav_handle(root, "audio/jump.wav", audio_assets),
        melee: load_wav_handle(root, "audio/melee.wav", audio_assets),
        alert: load_wav_handle(root, "audio/alert.wav", audio_assets),
        rescue: load_wav_handle(root, "audio/rescue.wav", audio_assets),
        checkpoint: load_wav_handle(root, "audio/checkpoint.wav", audio_assets),
        hurt: load_wav_handle(root, "audio/hurt.wav", audio_assets),
        victory: load_wav_handle(root, "audio/victory.wav", audio_assets),
        mook_death: load_wav_handle(root, "audio/mook_death.wav", audio_assets),
        gib_splat: load_wav_handle(root, "audio/gib_splat.wav", audio_assets),
        tile_break_dirt: load_wav_handle(root, "audio/tile_break_dirt.wav", audio_assets),
        tile_break_wood: load_wav_handle(root, "audio/tile_break_wood.wav", audio_assets),
        tile_break_stone: load_wav_handle(root, "audio/tile_break_stone.wav", audio_assets),
        satan_laugh: load_wav_handle(root, "audio/satan_laugh.wav", audio_assets),
        satan_death: load_wav_handle(root, "audio/satan_death.wav", audio_assets),
        heli_loop: load_wav_handle(root, "audio/heli_loop.wav", audio_assets),
        music_menu: load_wav_handle(root, "audio/music_menu.wav", audio_assets),
        music_action: load_wav_handle(root, "audio/music_action.wav", audio_assets),
        music_boss: load_wav_handle(root, "audio/music_boss.wav", audio_assets),
        sfx_volume_bits: Arc::new(AtomicU32::new(0.85_f32.to_bits())),
        clock_ms: Arc::new(AtomicU64::new(0)),
        last_explosion_ms: Arc::new(AtomicU64::new(0)),
        last_tile_break_ms: Arc::new(AtomicU64::new(0)),
        last_death_ms: Arc::new(AtomicU64::new(0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::sprites::local_assets_dir;

    #[test]
    fn silent_test_wav_is_valid_riff_wave() {
        let wav = silent_test_wav();
        assert!(is_valid_wav(&wav));
        assert_eq!(&wav[36..40], b"data");
    }

    #[test]
    fn extracted_broforce_audio_wavs_are_valid_when_present() {
        let root = local_assets_dir();
        if !root.join("audio/music_action.wav").exists() {
            // Headless CI without Broforce.app extracted assets skips cleanly.
            return;
        }
        for &rel in REQUIRED_AUDIO_FILES {
            let path = root.join(rel);
            let bytes = fs::read(&path)
                .unwrap_or_else(|e| panic!("expected extracted audio {}: {e}", path.display()));
            assert!(
                is_valid_wav(&bytes),
                "extracted file {} is not a valid RIFF/WAVE",
                path.display()
            );
            assert!(
                bytes.len() > 2000,
                "extracted file {} is unexpectedly small ({} bytes)",
                path.display(),
                bytes.len()
            );
        }
    }
}
