use bevy::prelude::*;

use crate::entities::bro::BroType;

/// Original 2-layer 32×32 Broforce animation set loaded from `assets/local/`:
/// - Body layer: `idle`, 4-frame `run` stride cycle, `jump`, `climb`
/// - Weapon overlay layer (`*_gun_anim`): `gun_idle` + 3-frame `gun_fire` recoil / muzzle-flash / slash arc
#[derive(Clone)]
pub struct CharacterFrames {
    pub idle: Handle<Image>,
    pub run: [Handle<Image>; 4],
    pub jump: Handle<Image>,
    pub climb: Handle<Image>,
    pub gun_idle: Handle<Image>,
    pub gun_fire: [Handle<Image>; 3],
}

impl CharacterFrames {
    /// Selects a 4-frame run cycle sprite from `phase`.
    pub fn run_frame(&self, phase: usize) -> Handle<Image> {
        self.run[phase % 4].clone()
    }

    /// Selects the weapon overlay sprite (`*_gun_anim`) from remaining fire animation time.
    pub fn gun_frame(&self, fire_timer: f32, duration: f32) -> Handle<Image> {
        if fire_timer <= 0.0 || duration <= 0.0 {
            return self.gun_idle.clone();
        }
        let progress = (1.0 - (fire_timer / duration).clamp(0.0, 1.0)) * 3.0;
        let idx = (progress as usize).min(2);
        self.gun_fire[idx].clone()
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
