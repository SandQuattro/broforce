use std::sync::Arc;

use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;

/// Resource holding all procedurally synthesized 8-bit retro WAV sound effects.
#[derive(Resource, Clone)]
pub struct SoundBank {
    pub rifle: Handle<AudioSource>,
    #[expect(
        dead_code,
        reason = "used by Brodell Walker, added in the next roster commit"
    )]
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
}

impl SoundBank {
    pub fn play(&self, commands: &mut Commands, sound: Handle<AudioSource>, volume: f32) {
        commands.spawn((
            AudioPlayer::new(sound),
            PlaybackSettings {
                mode: PlaybackMode::Despawn,
                volume: Volume::Linear(volume),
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
}
