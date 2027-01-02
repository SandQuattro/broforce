//! One-shot SFX playback (`play_sfx`), direct clip playback (`play_clips`),
//! debounce state, and camera-distance sound attenuation (`camera_sound_falloff`).

use std::time::Duration;

use bevy::audio::{AudioPlayer, PlaybackSettings, Volume};
use bevy::prelude::*;

use crate::bone_worm::VOMIT_TIME;
use crate::coop::{Bros, PlayerSlot};
use crate::parallax::ParallaxCamera;
use crate::player::Explosion;
use crate::save::GameSettings;
use crate::vfx::next_unit;

use super::Voices;
use super::catalog::{sfx_cooldown, sfx_pitch, sfx_volume, variant_slice};
use super::sfx::{BASE_SFX_COUNT, SFX_COUNT, Sfx, SoundBank, is_announcer};

/// Per-SFX debounce timestamp table + LCG seed for variant & pitch picking.
pub struct SfxPlaybackState {
    last_played: [f32; SFX_COUNT],
    last_announcer: f32,
    rng: u32,
}

impl Default for SfxPlaybackState {
    fn default() -> Self {
        Self {
            last_played: [0.0; SFX_COUNT],
            last_announcer: -10.0,
            rng: 0xA0D1_042F,
        }
    }
}

impl SfxPlaybackState {
    fn next_u32(&mut self) -> u32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.rng
    }

    /// Subtle `0.95..=1.05` pitch variation (`Sound.PlaySoundEffect`).
    fn next_pitch(&mut self) -> f32 {
        let u = ((self.next_u32() >> 8) as f32) / ((1u32 << 24) as f32);
        0.95 + u * 0.10
    }
}

/// `SortOfFollow` camera Z offset in Unity gameplay scenes (`Main Camera`).
pub const CAMERA_AUDIO_Z: f32 = 70.359_88;

/// `Sound.PlayAudioClip` (`Sound.cs:1414-1425`): linear distance falloff from the
/// active gameplay camera, clamped to `[0.1, 1.0]`.
pub fn camera_sound_falloff(pos: Vec2, camera: Vec2) -> f32 {
    let dist = (pos - camera).extend(CAMERA_AUDIO_Z).length();
    (1.0 - (dist - 64.0) / 286.0).clamp(0.1, 1.0)
}

/// Positioned gameplay sound effect (`Sound.PlaySoundEffectAt`).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct SfxAt {
    pub sfx: Sfx,
    pub at: Vec2,
}

/// Helper to emit a positioned [`SfxAt`] when the message bus is registered.
#[allow(dead_code)]
pub fn emit_sfx_at(out: &mut Option<ResMut<Messages<SfxAt>>>, sfx: Sfx, at: Vec2) {
    if let Some(writer) = out.as_deref_mut() {
        writer.write(SfxAt { sfx, at });
    }
}

/// Consumes queued [`Sfx`] and [`SfxAt`] messages and spawns one-shot `AudioPlayer`
/// entities with per-bro `SoundHolder` variant picking, subtle pitch variation,
/// camera-distance attenuation, and debounce so bursts never clip the mixer.
#[allow(clippy::too_many_arguments)]
pub fn play_sfx(
    mut commands: Commands,
    time: Res<Time>,
    bank: Option<Res<SoundBank>>,
    (bros, voices): (Bros, Option<Res<Voices>>),
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut reader: MessageReader<Sfx>,
    mut spatial: Option<MessageReader<SfxAt>>,
    mut explosions: Option<MessageReader<Explosion>>,
    mut state: Local<SfxPlaybackState>,
) {
    let Some(bank) = bank else {
        reader.clear();
        if let Some(spatial) = spatial.as_mut() {
            spatial.clear();
        }
        if let Some(explosions) = explosions.as_mut() {
            explosions.clear();
        }
        return;
    };
    let vol_scale = settings.as_deref().map(|s| s.volume_scale()).unwrap_or(1.0);
    let bro_of = |hero| bros.def(hero).map_or(0, |def| def.id);
    let now = time.elapsed_secs();
    let cam = cameras.iter().next().map(|tf| tf.translation.truncate());
    // Nearest explosion on this frame provides world position for `Sfx::Explosion`
    // callers that only emit bare `Sfx`.
    let blast_falloff = explosions.as_mut().and_then(|reader| {
        let cam = cam?;
        reader
            .read()
            .map(|boom| camera_sound_falloff(boom.pos, cam))
            .reduce(f32::max)
    });
    let mut queued: Vec<(Sfx, Option<Vec2>, PlayerSlot)> = reader
        .read_with_id()
        .map(|(&sfx, id)| {
            let hero = voices.as_deref().map(|voices| voices.of(id.id));
            (sfx, None, hero.unwrap_or_default())
        })
        .collect();
    if let Some(spatial) = spatial.as_mut() {
        queued.extend((spatial.read()).map(|ev| (ev.sfx, Some(ev.at), PlayerSlot::P1)));
    }
    for (sfx, at, hero) in queued {
        let idx = sfx as usize;
        let cd = sfx_cooldown(sfx);
        if state.last_played[idx] > 0.0 && now - state.last_played[idx] < cd {
            continue;
        }
        let announcer = is_announcer(sfx);
        if announcer && now - state.last_announcer < 0.55 {
            continue;
        }
        let variants = variant_slice(sfx, bro_of(hero));
        let handle = if sfx == Sfx::HeartBeat {
            Some(bank.named_clip("heart_beat"))
        } else if !variants.is_empty() {
            let pick = (state.next_u32() as usize) % variants.len();
            let clip_idx = variants[pick] as usize;
            bank.clip(clip_idx)
        } else if idx < BASE_SFX_COUNT {
            Some(bank.sfx[idx].clone())
        } else {
            None
        };
        let Some(handle) = handle else {
            continue;
        };
        state.last_played[idx] = now;
        if announcer {
            state.last_announcer = now;
        }
        let falloff = if announcer {
            1.0
        } else if let (Some(pos), Some(cam)) = (at, cam) {
            camera_sound_falloff(pos, cam)
        } else if sfx == Sfx::Explosion {
            blast_falloff.unwrap_or(1.0)
        } else {
            1.0
        };
        let vol = sfx_volume(sfx) * falloff;
        if vol <= 0.0001 {
            continue;
        }
        let volume = Volume::Linear(vol * vol_scale);
        let mut settings = PlaybackSettings::DESPAWN.with_volume(volume);
        if !announcer {
            settings = settings.with_speed(state.next_pitch() * sfx_pitch(sfx));
        }
        if sfx == Sfx::WormVomitRoar {
            // A loop that ends with the vomit. The length is that before the pitch.
            let length = VOMIT_TIME * sfx_pitch(sfx);
            settings = settings.with_duration(Duration::from_secs_f32(length));
        }
        commands.spawn((AudioPlayer::new(handle), settings));
    }
}

/// One of these clips of the bank, exactly this loud and at this pitch
/// (`Sound.PlaySoundEffectAt`).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ClipSfx {
    pub clips: &'static [u16],
    pub volume: f32,
    pub pitch: f32,
    /// World position for `Sound.PlayAudioClip` camera-distance attenuation.
    pub at: Option<Vec2>,
}

pub fn play_clips(
    mut commands: Commands,
    bank: Option<Res<SoundBank>>,
    settings: Option<Res<GameSettings>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut sounds: MessageReader<ClipSfx>,
    mut rng: Local<u32>,
) {
    let Some(bank) = bank else {
        sounds.clear();
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    let cam = cameras.iter().next().map(|tf| tf.translation.truncate());
    for sound in sounds.read() {
        let pick = (next_unit(&mut rng) * sound.clips.len() as f32) as usize;
        let Some(&clip) = sound.clips.get(pick) else {
            continue;
        };
        let falloff = match (sound.at, cam) {
            (Some(pos), Some(cam)) => camera_sound_falloff(pos, cam),
            _ => 1.0,
        };
        let playback = PlaybackSettings::DESPAWN
            .with_volume(Volume::Linear(sound.volume * scale * falloff))
            .with_speed(sound.pitch);
        let Some(handle) = bank.clip(usize::from(clip)) else {
            continue;
        };
        commands.spawn((AudioPlayer::new(handle), playback));
    }
}
