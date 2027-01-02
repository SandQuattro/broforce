//! Original Broforce audio playback: per-bro `SoundHolder` + `SoundHolderVoice`
//! multi-variant SFX banks, `SoundHolderAnnouncer` voiceovers for all 48 bros
//! and mission events, pitch variation, debounce, and dynamic background music
//! (`music_menu`, `music_action`, `music_boss`, `victory`).

mod catalog;
mod music;
mod playback;
mod sfx;
#[cfg(test)]
pub(crate) mod tests;
mod voices;

#[cfg(test)]
pub(crate) use catalog::variant_slice;
#[cfg(test)]
pub use music::MusicTrack;
pub use music::{HeliLoopAudio, MusicPlayer, MusicState, update_music};
pub use playback::{ClipSfx, SfxAt, camera_sound_falloff, emit_sfx_at, play_clips, play_sfx};
pub use sfx::{Sfx, SoundBank, emit_sfx, weapon_sfx};
pub use voices::{Turns, Voices, emit_voice, next_sound};
