//! Whose clips the sounds take.

use std::ops::Range;

use bevy::prelude::*;

use super::{Sfx, emit_sfx};
use crate::coop::PlayerSlot;

/// Whose voice and weapon the latest sounds are (`SoundHolder` of each bro). Those of
/// nobody take the clips of P1.
#[derive(Resource, Default, Debug)]
pub struct Voices(Vec<(Range<usize>, PlayerSlot)>);

impl Voices {
    /// The sounds from the id `from` on are those of this player's hero.
    pub fn claim(&mut self, sounds: &Messages<Sfx>, from: usize, hero: PlayerSlot) {
        let to = next_sound(sounds);
        let oldest = sounds.oldest_message_count();
        self.0.retain(|(ids, _)| ids.end > oldest);
        if from < to {
            self.0.push((from..to, hero));
        }
    }

    /// Whose sound the one with this message id is.
    pub fn of(&self, id: usize) -> PlayerSlot {
        let claimed = self.0.iter().rfind(|(ids, _)| ids.contains(&id));
        claimed.map_or(PlayerSlot::P1, |(_, hero)| *hero)
    }
}

/// The message id of the sound that comes next.
pub fn next_sound(sounds: &Messages<Sfx>) -> usize {
    sounds.oldest_message_count() + sounds.len()
}

/// Whose sounds come now, in a loop over the things of several players.
pub struct Turns {
    first: usize,
    hero: PlayerSlot,
}

impl Turns {
    pub fn start(sounds: &Option<ResMut<Messages<Sfx>>>) -> Self {
        let first = sounds.as_deref().map_or(0, next_sound);
        let hero = PlayerSlot::P1;
        Self { first, hero }
    }

    /// The things of this player come next, or all are done.
    pub fn pass(
        &mut self,
        sounds: &Option<ResMut<Messages<Sfx>>>,
        voices: &mut Option<ResMut<Voices>>,
        to: PlayerSlot,
    ) {
        let last = std::mem::replace(&mut self.hero, to);
        if let (Some(sounds), Some(voices)) = (sounds.as_deref(), voices.as_deref_mut()) {
            voices.claim(sounds, self.first, last);
            self.first = next_sound(sounds);
        }
    }
}

/// [`emit_sfx`] of this player's hero.
pub fn emit_voice(
    out: &mut Option<ResMut<Messages<Sfx>>>,
    voices: &mut Option<ResMut<Voices>>,
    hero: PlayerSlot,
    sfx: Sfx,
) {
    let from = out.as_deref().map_or(0, next_sound);
    emit_sfx(out, sfx);
    if let (Some(sounds), Some(voices)) = (out.as_deref(), voices.as_deref_mut()) {
        voices.claim(sounds, from, hero);
    }
}
