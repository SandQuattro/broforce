//! `Helicopter3D.UpdateGroundParticles` and `SpriteSpawner`: what the rotor
//! stirs up below the helicopter.

use bevy::prelude::*;

use super::OnMap;
use super::art::{Art, load_hull};
use super::helicopter::Helicopter;
use super::particles::{Cloud, sources, spawn_cloud};
use crate::assets::world_map::{DOWNWASH, LEAVES, RIPPLES};
use crate::flow::LONGEST_STEP;
use crate::vfx::next_unit;

/// `SpriteSpawner`: seconds between the ripples, their height, and how much
/// both the time and the place differ.
const PAUSE: f32 = 1.0 / 14.0;
const SEA: f32 = 5.02;
const DEVIATION: f32 = 0.05;

#[derive(Component)]
pub struct Downwash {
    trees: Vec<[Vec3; 3]>,
    ground: Vec<[Vec3; 3]>,
    /// The clouds of the leaves, of the dust, and of the ripples.
    clouds: [Entity; 3],
    /// Until the next ripple.
    wait: f32,
}

/// Whether the way to the centre of the globe goes through one of the
/// triangles.
fn is_above(place: Vec3, triangles: &[[Vec3; 3]]) -> bool {
    triangles.iter().any(|&[a, b, c]| {
        let side = a.dot(b.cross(c)).signum();
        let edges = [(a, b), (b, c), (c, a)];
        edges
            .iter()
            .all(|(a, b)| place.dot(a.cross(*b)) * side > 0.0)
    })
}

pub fn spawn_downwash(commands: &mut Commands, art: &mut Art) {
    let [trees, ground] = ["trees", "ground"].map(|name| {
        load_hull(name).unwrap_or_else(|err| {
            error!(%err, "the helicopter stirs nothing up there");
            vec![]
        })
    });
    let clouds = [&LEAVES, &DOWNWASH, &RIPPLES]
        .map(|kind| spawn_cloud(commands, art, Cloud::new(kind, Transform::default())));
    commands.spawn((
        OnMap,
        Downwash {
            trees,
            ground,
            clouds,
            wait: PAUSE,
        },
    ));
}

pub fn stir_up(
    time: Res<Time>,
    helicopter: Single<&Helicopter>,
    mut downwash: Single<&mut Downwash>,
    mut clouds: Query<&mut Cloud>,
    mut seed: Local<u32>,
) {
    let place = helicopter.place;
    let Ok([mut leaves, mut dust, mut ripples]) = clouds.get_many_mut(downwash.clouds) else {
        return;
    };
    leaves.emits = is_above(place, &downwash.trees);
    dust.emits = !leaves.emits && is_above(place, &downwash.ground);
    let holder = Transform::from_translation(place).with_rotation(helicopter.rotation());
    for (mut cloud, kind) in [(leaves, &LEAVES), (dust, &DOWNWASH)] {
        cloud.source = sources(kind, holder).next().unwrap_or(holder);
    }
    downwash.wait -= time.delta_secs().min(LONGEST_STEP);
    if downwash.wait <= 0.0 {
        let mut deviation = || (next_unit(&mut seed) * 2.0 - 1.0) * DEVIATION;
        downwash.wait = PAUSE + deviation();
        let spot = place.normalize() * SEA + Vec3::new(deviation(), deviation(), 0.0);
        ripples.put(spot, Vec3::ZERO, &mut seed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_down_goes_through_a_triangle() {
        let [a, b, c] = [
            Vec3::new(-1.0, 5.0, -1.0),
            Vec3::new(1.0, 5.0, -1.0),
            Vec3::new(0.0, 5.0, 1.0),
        ];
        for triangle in [[a, b, c], [b, a, c]] {
            let is_above = |place: Vec3| super::is_above(place, &[triangle]);
            assert!(is_above(Vec3::new(0.0, 6.0, 0.0)));
            assert!(is_above(Vec3::new(0.0, 6.0, 1.1)));
            assert!(!is_above(Vec3::new(0.0, 6.0, 1.3)));
            assert!(!is_above(Vec3::new(1.0, 6.0, 0.5)));
            assert!(!is_above(Vec3::new(0.0, -6.0, 0.0)), "on the other side");
        }
    }
}
