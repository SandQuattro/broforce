use bevy::prelude::*;

use crate::entities::bro::BroType;

/// 5-frame pixel-art animation set extracted from Broforce spritesheets (`assets/local/`).
#[derive(Clone)]
pub struct CharacterFrames {
    pub idle: Handle<Image>,
    pub run_a: Handle<Image>,
    pub run_b: Handle<Image>,
    pub jump: Handle<Image>,
    pub climb: Handle<Image>,
}

impl CharacterFrames {
    /// Selects a 4-beat run cycle frame from `phase` (`0..4`).
    pub fn run_frame(&self, phase: usize) -> Handle<Image> {
        match phase % 4 {
            0 => self.run_a.clone(),
            2 => self.run_b.clone(),
            _ => self.idle.clone(),
        }
    }
}

/// Complete animation frame bank for all 48 playable bros and all 6 enemy archetypes.
#[derive(Clone)]
pub struct AnimationBank {
    pub bros: [CharacterFrames; 48],
    pub enemy_grunt: CharacterFrames,
    pub enemy_bomber: CharacterFrames,
    pub enemy_heavy: CharacterFrames,
    pub enemy_grenadier: CharacterFrames,
    pub enemy_spotter: CharacterFrames,
    pub enemy_turret: CharacterFrames,
}

impl AnimationBank {
    pub fn bro_frames(&self, bro: BroType) -> &CharacterFrames {
        &self.bros[bro as usize]
    }
}
