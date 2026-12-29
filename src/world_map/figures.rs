//! `WorldMapTerroristMapPiece` and `WorldMapMook`: the soldiers and the aliens
//! on the ground of a territory, who throw themselves down before the
//! helicopter.

use std::f32::consts::FRAC_1_SQRT_2;

use bevy::prelude::*;

use super::art::Art;
use super::clips::{Dance, Limb, Take};
use super::helicopter::{Helicopter, look_rotation};
use super::{Globe, OnMap, Speaker, thing};
use crate::assets::world_map::TERRITORIES;
use crate::flow::LONGEST_STEP;
use crate::vfx::next_unit;

/// `fallDistance`.
const FEAR: f32 = 1.2;
const CROSS_FADE: f32 = 0.2;
/// Seconds in which they grow out of the ground, and the size at the start.
const GROWTH: f32 = 1.0;
const SMALL: f32 = 0.8;
/// `AnimatePivot`: the models stand on their feet and look ahead.
const SOLDIER_STANDS: Quat = Quat::from_xyzw(-FRAC_1_SQRT_2, 0.0, 0.0, FRAC_1_SQRT_2);
const ALIEN_STANDS: Quat = Quat::from_xyzw(0.0, FRAC_1_SQRT_2, FRAC_1_SQRT_2, 0.0);

#[derive(Component)]
pub struct Enemy {
    territory: usize,
    spot: Vec3,
    ahead: Vec3,
    /// Seconds since the enemies hold the territory.
    age: f32,
    has_fallen: bool,
    /// `refreshTicker`: how long the helicopter must be away.
    fright: f32,
}

impl Enemy {
    /// How much of its size it has; it grows from the middle of the globe.
    fn size(&self) -> f32 {
        SMALL.lerp(1.0, (self.age / GROWTH).min(1.0))
    }

    /// `WorldMapMook.Update`; whether it cries out.
    fn step(&mut self, helicopter: Vec3, dt: f32, seed: &mut u32) -> bool {
        let way = helicopter - self.spot * self.size();
        let level = way.reject_from(self.spot).try_normalize();
        let is_near = way.length() < FEAR;
        let falls = !self.has_fallen && is_near;
        if !self.has_fallen {
            self.ahead = level.unwrap_or(self.ahead);
        }
        if falls {
            self.ahead = -self.ahead;
            self.has_fallen = true;
            self.fright = 1.5 + next_unit(seed) * 1.5;
        } else if self.fright > 0.0 && !is_near {
            self.fright -= dt;
        } else if self.fright <= 0.0 {
            self.has_fallen = false;
        }
        falls
    }
}

pub fn spawn_enemies(commands: &mut Commands, art: &mut Art, seed: &mut u32) {
    for (territory, def) in TERRITORIES.iter().enumerate() {
        let (mesh, material, parts) = match def.is_infested {
            true => ("xeno", "worldpropsalien_no_lightmap", 2),
            false => ("mook", "worldprops_no_lightmap", 1),
        };
        for &spot in def.enemies {
            let mut clip = |name: &str| art.clip(&format!("{mesh}_{name}"), parts);
            let mut bounce = Take::new(clip("bounce"), true);
            let dive = Take::new(clip("dive"), false);
            // `AnimationSpeedRandomizer`.
            bounce.speed = 0.8 + 0.4 * next_unit(seed);
            bounce.time = 0.1 * next_unit(seed);
            let spot = Vec3::from(spot);
            let enemy = Enemy {
                territory,
                spot,
                ahead: spot.any_orthonormal_vector(),
                age: 0.0,
                has_fallen: false,
                fright: 0.0,
            };
            let mut part = |name: &str, part: usize| {
                let look = thing(art.mesh(name), art.material(material));
                (Limb(part), look, Transform::default())
            };
            let body = part(mesh, 0);
            let tail = def.is_infested.then(|| part("xeno_tail", 1));
            let mut figure = commands.spawn((
                OnMap,
                enemy,
                Dance::new(bounce, dive),
                Transform::default(),
                Visibility::Hidden,
            ));
            figure.with_children(|figure| {
                let mut body = figure.spawn(body);
                if let Some(tail) = tail {
                    body.with_child(tail);
                }
            });
        }
    }
}

pub fn move_enemies(
    time: Res<Time>,
    globe: Res<Globe>,
    helicopter: Single<&Helicopter>,
    mut speaker: Speaker,
    mut enemies: Query<(&mut Enemy, &mut Dance, &mut Transform, &mut Visibility)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for (mut enemy, mut dance, mut place, mut visibility) in &mut enemies {
        if !globe.states[enemy.territory].is_open() {
            continue;
        }
        visibility.set_if_neq(Visibility::Inherited);
        enemy.age += dt;
        let is_alien = TERRITORIES[enemy.territory].is_infested;
        if enemy.step(helicopter.place, dt, &mut seed) {
            let (cry, volume) = match is_alien {
                true => ("xeno_huh", 0.15),
                false => ("mook_huh", 0.2),
            };
            speaker.one_of(cry, volume, &mut seed);
        }
        dance.step(enemy.has_fallen, CROSS_FADE, dt);
        let stands = if is_alien {
            ALIEN_STANDS
        } else {
            SOLDIER_STANDS
        };
        *place = Transform {
            translation: enemy.spot * enemy.size(),
            rotation: look_rotation(enemy.ahead, enemy.spot) * stands,
            scale: Vec3::splat(enemy.size()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    const SPOT: Vec3 = Vec3::new(0.0, 5.0, 0.0);

    fn soldier() -> Enemy {
        Enemy {
            territory: 0,
            spot: SPOT,
            ahead: Vec3::Z,
            age: GROWTH,
            has_fallen: false,
            fright: 0.0,
        }
    }

    #[test]
    fn he_throws_himself_away_from_the_helicopter() {
        let (mut soldier, mut seed) = (soldier(), 0);
        assert!(!soldier.step(Vec3::new(1.0, 5.9, 0.0), DT, &mut seed));
        assert_eq!(soldier.ahead, Vec3::X, "he looks at it");
        assert!(soldier.step(Vec3::new(0.7, 5.9, 0.0), DT, &mut seed));
        assert_eq!(soldier.ahead, Vec3::NEG_X);
        // He lies there as long as it is near.
        for _ in 0..600 {
            assert!(!soldier.step(Vec3::new(0.0, 5.9, 0.7), DT, &mut seed));
        }
        assert!(soldier.has_fallen);
        assert_eq!(soldier.ahead, Vec3::NEG_X, "and does not turn");
        let far = Vec3::new(0.0, 5.9, 2.0);
        let mut lies = 0;
        while soldier.has_fallen {
            assert!(!soldier.step(far, DT, &mut seed));
            lies += 1;
        }
        assert!((90..=182).contains(&lies), "{lies}");
        assert!(!soldier.step(far, DT, &mut seed));
        assert_eq!(soldier.ahead, Vec3::Z);
        // Right below it he keeps his direction.
        soldier.fright = 1.0;
        soldier.step(Vec3::Y * 8.0, DT, &mut seed);
        assert_eq!(soldier.ahead, Vec3::Z);
    }

    #[test]
    fn they_grow_out_of_the_ground() {
        let size = |age: f32| Enemy { age, ..soldier() }.size();
        assert_eq!(size(0.0), 0.8);
        assert!((size(0.5) - 0.9).abs() < 1e-6);
        assert_eq!(size(5.0), 1.0);
        // At first he stands lower, too far from the helicopter to fear it.
        let mut small = Enemy {
            age: 0.0,
            ..soldier()
        };
        assert!(!small.step(Vec3::Y * 5.5, DT, &mut 0));
        assert!(soldier().step(Vec3::Y * 5.5, DT, &mut 0));
    }
}
