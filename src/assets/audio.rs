use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;

use crate::entities::boss::ArmoredBoss;
use crate::game_state::GameState;
use crate::profile::UserProfile;

/// Resource holding all procedurally synthesized 8-bit retro WAV sound effects & music loops.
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
    pub music_action: Handle<AudioSource>,
    pub music_boss: Handle<AudioSource>,
    sfx_volume_bits: Arc<AtomicU32>,
    clock_ms: Arc<AtomicU64>,
    last_explosion_ms: Arc<AtomicU64>,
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
        // Rate-limit overlapping explosion booms (55ms window) so massive barrel chains stay punchy
        if sound == self.explosion {
            let now = self.clock_ms.load(Ordering::Relaxed);
            let prev = self.last_explosion_ms.load(Ordering::Relaxed);
            if now > 0 && now.saturating_sub(prev) < 55 {
                return;
            }
            self.last_explosion_ms.store(now, Ordering::Relaxed);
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

/// Marker for the active looping background chiptune track.
#[derive(Component)]
pub struct BgMusic {
    pub is_boss: bool,
}

/// Keeps `SoundBank` SFX volume, explosion limiter clock, and looping 8-bit combat/boss music in sync.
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

    let want_boss = *state.get() == GameState::Playing && boss_q.iter().any(|b| !b.is_dead());
    let duck = if matches!(*state.get(), GameState::Paused | GameState::MainMenu) {
        0.4
    } else {
        1.0
    };
    let effective_music = (music_vol * duck * 0.45).clamp(0.0, 1.0);

    // Respawn track when switching between action theme and boss theme, or if missing
    let mut active_matches = false;
    for (ent, track, sink) in &mut music_q {
        if track.is_boss == want_boss && effective_music > 0.005 {
            active_matches = true;
            if let Some(mut s) = sink {
                s.set_volume(Volume::Linear(effective_music));
            }
        } else {
            commands.entity(ent).despawn();
        }
    }

    if !active_matches && effective_music > 0.005 {
        let handle = if want_boss {
            sounds.music_boss.clone()
        } else {
            sounds.music_action.clone()
        };
        commands.spawn((
            BgMusic { is_boss: want_boss },
            AudioPlayer::new(handle),
            PlaybackSettings {
                mode: PlaybackMode::Loop,
                volume: Volume::Linear(effective_music),
                ..default()
            },
        ));
    }
}

pub fn generate_all_sounds(audio_assets: &mut Assets<AudioSource>) -> SoundBank {
    let mut make = |samples: Vec<f32>| -> Handle<AudioSource> {
        let wav = encode_wav_mono_i16(&samples, SAMPLE_RATE);
        audio_assets.add(AudioSource {
            bytes: Arc::from(wav),
        })
    };

    SoundBank {
        rifle: make(synth_rifle()),
        shotgun: make(synth_shotgun()),
        rocket: make(synth_rocket()),
        flame: make(synth_flame()),
        explosion: make(synth_explosion()),
        jump: make(synth_jump()),
        melee: make(synth_melee()),
        alert: make(synth_alert()),
        rescue: make(synth_rescue()),
        checkpoint: make(synth_checkpoint()),
        hurt: make(synth_hurt()),
        victory: make(synth_victory()),
        music_action: make(synth_music_loop(false)),
        music_boss: make(synth_music_loop(true)),
        sfx_volume_bits: Arc::new(AtomicU32::new(0.85_f32.to_bits())),
        clock_ms: Arc::new(AtomicU64::new(0)),
        last_explosion_ms: Arc::new(AtomicU64::new(0)),
    }
}

const SAMPLE_RATE: u32 = 22_050;

/// Simple deterministic noise generator for retro percussion/explosions.
struct Lfsr(u32);
impl Lfsr {
    fn next_f32(&mut self) -> f32 {
        let bit = ((self.0) ^ (self.0 >> 1) ^ (self.0 >> 21) ^ (self.0 >> 31)) & 1;
        self.0 = (self.0 >> 1) | (bit << 31);
        ((self.0 & 0xFFFF) as f32 / 32767.5) - 1.0
    }
}

fn square(phase: f32) -> f32 {
    if (phase % 1.0) < 0.5 { 1.0 } else { -1.0 }
}

fn synth_rifle() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.085) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0xACE1_1337);
    let mut phase = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = 420.0 * (1.0 - t * 0.72);
        phase += freq / SAMPLE_RATE as f32;
        let env = (1.0 - t).powf(2.2);
        let sample = (rng.next_f32() * 0.65 + square(phase) * 0.35) * env * 0.6;
        out.push(sample);
    }
    out
}

fn synth_shotgun() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.19) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0xDEAD_BEEF);
    let mut phase = 0.0;
    let mut lp = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = 180.0 * (1.0 - t * 0.75);
        phase += freq / SAMPLE_RATE as f32;
        let raw = rng.next_f32();
        lp = lp * 0.6 + raw * 0.4;
        let env = (1.0 - t).powf(1.5);
        let punch = if t < 0.12 { 1.25 } else { 0.8 };
        out.push(((lp * 0.75 + square(phase) * 0.35) * env * punch).clamp(-0.9, 0.9));
    }
    out
}

fn synth_rocket() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.24) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0x5150_CAFE);
    let mut lp = 0.0;
    let mut phase = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = 240.0 + 180.0 * (1.0 - t);
        phase += freq / SAMPLE_RATE as f32;
        lp = lp * 0.78 + rng.next_f32() * 0.22;
        let env = (t * 8.0).min(1.0) * (1.0 - t).powf(1.1);
        out.push((lp * 0.7 + square(phase) * 0.2) * env * 0.65);
    }
    out
}

fn synth_flame() -> Vec<f32> {
    // Short airy hiss of burning fuel
    let len = (SAMPLE_RATE as f32 * 0.13) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0xF1A2_E001);
    let mut lp = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        lp = lp * 0.82 + rng.next_f32() * 0.18;
        let env = (t * 8.0).min(1.0) * (1.0 - t);
        let flutter = square(t * 34.0) * 0.08;
        out.push((lp * 0.55 + flutter) * env);
    }
    out
}

fn synth_explosion() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.42) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0xB00B_1E55);
    let mut lp = 0.0;
    let mut sub_phase = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let cutoff = 0.88 - 0.35 * (1.0 - t);
        lp = lp * cutoff + rng.next_f32() * (1.0 - cutoff);
        let sub_freq = 95.0 * (1.0 - t * 0.75);
        sub_phase += sub_freq / SAMPLE_RATE as f32;
        let sub = (sub_phase * std::f32::consts::TAU).sin();
        let env = (1.0 - t).powf(1.4);
        out.push(((lp * 1.45 + sub * 0.55) * env * 0.85).clamp(-0.95, 0.95));
    }
    out
}

fn synth_jump() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.11) as usize;
    let mut out = Vec::with_capacity(len);
    let mut phase = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = 220.0 + 360.0 * t;
        phase += freq / SAMPLE_RATE as f32;
        let env = (1.0 - t).powf(1.2);
        out.push(square(phase) * env * 0.32);
    }
    out
}

fn synth_melee() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.09) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Lfsr(0x9988_7766);
    let mut hp_prev = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let n = rng.next_f32();
        let hp = n - hp_prev * 0.65;
        hp_prev = n;
        let env = (t * 6.0).min(1.0) * (1.0 - t).powf(1.4);
        out.push((hp * env * 0.55).clamp(-0.85, 0.85));
    }
    out
}

fn synth_alert() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.14) as usize;
    let mut out = Vec::with_capacity(len);
    let mut phase = 0.0;
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = if t < 0.45 { 680.0 } else { 980.0 };
        phase += freq / SAMPLE_RATE as f32;
        let env = (1.0 - t).powf(0.8);
        out.push(square(phase) * env * 0.28);
    }
    out
}

fn synth_rescue() -> Vec<f32> {
    // Classic 8-bit heroic arpeggio: C5 -> E5 -> G5 -> C6
    let notes = [523.25_f32, 659.25, 783.99, 1046.5];
    let note_len = (SAMPLE_RATE as f32 * 0.085) as usize;
    let mut out = Vec::with_capacity(note_len * notes.len());
    for (ni, &freq) in notes.iter().enumerate() {
        let mut phase = 0.0;
        let dur = if ni == notes.len() - 1 {
            note_len * 2
        } else {
            note_len
        };
        for i in 0..dur {
            let t = i as f32 / dur as f32;
            phase += freq / SAMPLE_RATE as f32;
            let env = (1.0 - t * 0.65).max(0.0);
            out.push(square(phase) * env * 0.35);
        }
    }
    out
}

fn synth_checkpoint() -> Vec<f32> {
    let notes = [440.0_f32, 554.37, 659.25];
    let note_len = (SAMPLE_RATE as f32 * 0.09) as usize;
    let mut out = Vec::with_capacity(note_len * notes.len());
    for &freq in &notes {
        let mut phase = 0.0;
        for i in 0..note_len {
            let t = i as f32 / note_len as f32;
            phase += freq / SAMPLE_RATE as f32;
            let env = 1.0 - t * 0.7;
            out.push(square(phase) * env * 0.32);
        }
    }
    out
}

fn synth_hurt() -> Vec<f32> {
    let len = (SAMPLE_RATE as f32 * 0.22) as usize;
    let mut out = Vec::with_capacity(len);
    let mut phase = 0.0;
    let mut rng = Lfsr(0x1234_5678);
    for i in 0..len {
        let t = i as f32 / len as f32;
        let freq = 260.0 * (1.0 - t * 0.78);
        phase += freq / SAMPLE_RATE as f32;
        let env = (1.0 - t).powf(1.3);
        out.push((square(phase) * 0.65 + rng.next_f32() * 0.35) * env * 0.45);
    }
    out
}

fn synth_victory() -> Vec<f32> {
    // Action movie brass-ish chiptune fanfare
    let notes = [
        (392.0_f32, 0.11),
        (523.25, 0.11),
        (659.25, 0.11),
        (783.99, 0.22),
        (659.25, 0.10),
        (1046.5, 0.36),
    ];
    let mut out = Vec::new();
    for (freq, secs) in notes {
        let dur = (SAMPLE_RATE as f32 * secs) as usize;
        let mut phase = 0.0;
        let mut sub_phase = 0.0;
        for i in 0..dur {
            let t = i as f32 / dur as f32;
            phase += freq / SAMPLE_RATE as f32;
            sub_phase += (freq * 0.5) / SAMPLE_RATE as f32;
            let env = (1.0 - t * 0.55).max(0.0);
            out.push((square(phase) * 0.65 + square(sub_phase) * 0.35) * env * 0.36);
        }
    }
    out
}

/// Synthesizes a seamless 8-bar 8-bit chiptune loop (driving 80s action theme or intense boss theme).
fn synth_music_loop(boss: bool) -> Vec<f32> {
    let step_secs = if boss { 0.105 } else { 0.125 }; // ~143 BPM boss / 120 BPM action 16th/8th feel
    let steps = 32usize;
    let step_len = (SAMPLE_RATE as f32 * step_secs) as usize;
    let mut out = Vec::with_capacity(step_len * steps);
    let mut rng = Lfsr(if boss { 0xB055_7777 } else { 0xAC71_0123 });

    // MIDI note -> Hz
    let hz = |midi: f32| 440.0 * 2.0_f32.powf((midi - 69.0) / 12.0);

    // Action riff (E minor heroic 80s synth) vs Boss riff (D minor pounding heavy riff)
    let bass: [f32; 32] = if boss {
        [
            38.0, 38.0, 41.0, 38.0, 43.0, 38.0, 44.0, 43.0, 38.0, 38.0, 41.0, 38.0, 45.0, 43.0,
            41.0, 40.0, 38.0, 38.0, 41.0, 38.0, 43.0, 45.0, 46.0, 45.0, 41.0, 41.0, 43.0, 43.0,
            45.0, 43.0, 41.0, 40.0,
        ]
    } else {
        [
            40.0, 40.0, 40.0, 43.0, 45.0, 45.0, 43.0, 40.0, 36.0, 36.0, 36.0, 40.0, 43.0, 43.0,
            40.0, 38.0, 40.0, 40.0, 40.0, 43.0, 45.0, 45.0, 47.0, 45.0, 43.0, 43.0, 40.0, 40.0,
            38.0, 38.0, 43.0, 42.0,
        ]
    };
    let lead: [Option<f32>; 32] = if boss {
        [
            Some(62.0),
            None,
            Some(65.0),
            Some(62.0),
            Some(68.0),
            None,
            Some(67.0),
            None,
            Some(62.0),
            Some(65.0),
            Some(69.0),
            None,
            Some(67.0),
            Some(65.0),
            Some(64.0),
            None,
            Some(62.0),
            None,
            Some(69.0),
            Some(68.0),
            Some(67.0),
            None,
            Some(65.0),
            Some(62.0),
            Some(65.0),
            None,
            Some(67.0),
            None,
            Some(69.0),
            Some(70.0),
            Some(69.0),
            Some(67.0),
        ]
    } else {
        [
            Some(64.0),
            None,
            Some(67.0),
            None,
            Some(69.0),
            Some(71.0),
            Some(69.0),
            Some(67.0),
            Some(64.0),
            None,
            Some(60.0),
            None,
            Some(67.0),
            None,
            Some(64.0),
            None,
            Some(64.0),
            Some(67.0),
            Some(71.0),
            None,
            Some(72.0),
            None,
            Some(71.0),
            Some(69.0),
            Some(67.0),
            None,
            Some(64.0),
            Some(62.0),
            Some(64.0),
            None,
            None,
            None,
        ]
    };

    let mut bass_phase = 0.0_f32;
    let mut lead_phase = 0.0_f32;
    for s in 0..steps {
        let bf = hz(bass[s]);
        let lf = lead[s].map(hz);
        let kick = s % 4 == 0;
        let snare = s % 4 == 2;
        for i in 0..step_len {
            let t = i as f32 / step_len as f32;
            bass_phase += bf / SAMPLE_RATE as f32;
            let bass_wave = square(bass_phase) * (1.0 - t * 0.45) * 0.22;

            let lead_wave = if let Some(f) = lf {
                lead_phase += f / SAMPLE_RATE as f32;
                let pulse = if (lead_phase % 1.0) < 0.25 { 1.0 } else { -1.0 };
                pulse * (1.0 - t * 0.55) * 0.16
            } else {
                0.0
            };

            let drum = if kick && t < 0.35 {
                let kf = 120.0 * (1.0 - t * 2.2).max(0.2);
                (t * kf * std::f32::consts::TAU).sin() * (1.0 - t / 0.35) * 0.25
            } else if snare && t < 0.28 {
                rng.next_f32() * (1.0 - t / 0.28) * 0.18
            } else {
                0.0
            };

            out.push((bass_wave + lead_wave + drum).clamp(-0.85, 0.85));
        }
    }
    out
}

/// Encodes normalized [-1.0, 1.0] mono PCM samples into a valid RIFF/WAVE 16-bit byte buffer.
pub fn encode_wav_mono_i16(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut buf = Vec::with_capacity((44 + data_bytes) as usize);

    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&1u16.to_le_bytes()); // Mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // Byte rate
    buf.extend_from_slice(&2u16.to_le_bytes()); // Block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());

    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let v = (clamped * i16::MAX as f32) as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_encoder_produces_valid_riff_header_and_length() {
        let samples = vec![0.0, 0.5, -0.5, 1.0, -1.0];
        let wav = encode_wav_mono_i16(&samples, SAMPLE_RATE);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + samples.len() * 2);
    }

    #[test]
    fn procedural_music_loops_generate_non_empty_valid_wav() {
        let action = synth_music_loop(false);
        let boss = synth_music_loop(true);
        assert!(action.len() > SAMPLE_RATE as usize * 3);
        assert!(boss.len() > SAMPLE_RATE as usize * 3);
        assert_ne!(action[..200], boss[..200]);
        let wav = encode_wav_mono_i16(&boss, SAMPLE_RATE);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
    }
}
