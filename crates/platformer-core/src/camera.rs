//! Camera effects shared between games.

use bevy::prelude::*;

/// Trauma-based screen shake, applied on top of a camera follow system.
#[derive(Resource, Default, Debug, Clone)]
pub struct CameraShake {
    pub trauma: f32,
    pub timer: f32,
    pub last_offset: Vec2,
}

impl CameraShake {
    /// Adds trauma, keeping the total within `[0.0, 1.35]`.
    pub fn add(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).clamp(0.0, 1.35);
    }

    /// Advances the shake by `dt` seconds and returns this frame's camera offset.
    pub fn step(&mut self, dt: f32) -> Vec2 {
        if self.trauma <= 0.001 {
            self.trauma = 0.0;
            self.last_offset = Vec2::ZERO;
            return Vec2::ZERO;
        }
        self.timer += dt;
        let mag = (self.trauma * self.trauma) * 7.5;
        let ox = (self.timer * 73.0).sin() * mag;
        let oy = (self.timer * 97.0 + 1.3).cos() * mag;
        self.trauma = (self.trauma - 2.6 * dt).max(0.0);
        self.last_offset = Vec2::new(ox, oy);
        self.last_offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A binary fraction, so timer and trauma arithmetic stay exact in `f32`.
    const DT: f32 = 1.0 / 64.0;

    fn assert_offset(actual: Vec2, expected: Vec2) {
        assert!(
            actual.abs_diff_eq(expected, 1e-4),
            "offset {actual:?}, expected {expected:?}"
        );
    }

    #[test]
    fn add_clamps_trauma_to_range() {
        let mut shake = CameraShake::default();
        shake.add(0.5);
        shake.add(0.25);
        assert_eq!(shake.trauma, 0.75);
        shake.add(5.0);
        assert_eq!(shake.trauma, 1.35);
        shake.add(-10.0);
        assert_eq!(shake.trauma, 0.0);
    }

    #[test]
    fn step_matches_broforce_offsets_and_decay() {
        let mut shake = CameraShake::default();
        shake.add(0.8);

        let first = shake.step(DT);
        assert_offset(first, Vec2::new(4.362_693, -4.547_238));
        assert_eq!(shake.last_offset, first);
        assert_eq!(shake.timer, 0.015_625);
        assert!((shake.trauma - 0.759_375).abs() < 1e-6);

        let second = shake.step(DT);
        assert_offset(second, Vec2::new(3.278_543, -1.608_759));
        assert_eq!(shake.timer, 0.031_25);
        assert!((shake.trauma - 0.718_75).abs() < 1e-6);
    }

    #[test]
    fn step_floors_decaying_trauma_at_zero() {
        let mut shake = CameraShake::default();
        shake.add(0.01);
        shake.step(DT);
        assert_eq!(shake.trauma, 0.0);
    }

    #[test]
    fn step_zeroes_negligible_trauma_without_advancing_time() {
        let mut shake = CameraShake {
            trauma: 0.001,
            timer: 2.0,
            last_offset: Vec2::new(3.0, -4.0),
        };
        assert_eq!(shake.step(DT), Vec2::ZERO);
        assert_eq!(shake.trauma, 0.0);
        assert_eq!(shake.last_offset, Vec2::ZERO);
        assert_eq!(shake.timer, 2.0);
    }
}
