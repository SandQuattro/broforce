//! `WorldMapFlockOfSeagulls` and `WorldMapBird`: seagulls above the globe, which
//! flee from the helicopter.

use std::f32::consts::TAU;

use bevy::prelude::*;

use super::art::Art;
use super::clips::{Dance, Limb, Take};
use super::helicopter::{Helicopter, Watcher, along_surface, look_rotation, turned_to};
use super::online::{Bird, HostMap, MapView};
use super::particles::{Cloud, spawn_cloud};
use super::{ENGINE_VOLUME, OnMap, Speaker, any_direction, solid};
use crate::assets::world_map::BLOOD;
use crate::flow::LONGEST_STEP;
use crate::vfx::next_unit;

const FLOCKS: usize = 10;
/// `flySpeed` and `turnSpeed` of the seven birds of a flock.
const BIRDS: [(f32, f32); 7] = [
    (0.46, 1.7),
    (0.46, 1.6),
    (0.44, 1.4),
    (0.46, 1.3),
    (0.46, 1.0),
    (0.42, 1.2),
    (0.46, 1.1),
];
const HEIGHT: f32 = 5.8;
/// `repelRange` and `repelM`.
const ROOM: f32 = 0.7;
const REPULSION: f32 = 3.0;
/// `avoidRange` and `avoidKillRange`.
const FEAR: f32 = 1.5;
const ROTOR: f32 = 0.2;
/// `PanicDuration`.
const PANIC: f32 = 3.0;
const CROSS_FADE: f32 = 0.1;
const JOLT: f32 = 0.3;
const DROPS: usize = 26;
const VOLUME: f32 = 0.202;
const WINGS: [&str; 2] = ["gull_wing_l", "gull_wing_r"];

/// The point that a flock follows.
#[derive(Component, Clone)]
pub struct Flock {
    place: Vec3,
    /// `targetPoint`, and the point on the way to it that leads the flock.
    goal: Vec3,
    lure: Vec3,
    age: f32,
}

/// `GetRandomTargetPoint`: neither near nor on the other side of the globe.
fn new_goal(place: Vec3, seed: &mut u32) -> Vec3 {
    let up = place.normalize();
    loop {
        let direction = any_direction(seed);
        if direction.dot(up).abs() <= 0.8 {
            return direction * HEIGHT;
        }
    }
}

fn step_to(from: Vec3, to: Vec3, length: f32) -> Vec3 {
    from + (to - from).normalize_or_zero() * length
}

impl Flock {
    fn new(seed: &mut u32) -> Self {
        let place = any_direction(seed) * HEIGHT;
        let goal = new_goal(place, seed);
        Self {
            place,
            goal,
            lure: goal,
            age: 0.0,
        }
    }

    /// `WorldMapFlockOfSeagulls.Update`, with a `flySpeed` of 1.
    fn step(&mut self, dt: f32, seed: &mut u32) {
        self.lure = step_to(self.lure, self.goal, dt);
        self.place = step_to(self.place, self.lure, dt);
        self.age += dt;
        if self.age > 4.0 || self.lure.distance_squared(self.goal) < 1.0 {
            self.age = 0.0;
            self.goal = new_goal(self.place, seed);
        }
        self.place = self.place.normalize() * HEIGHT;
    }
}

#[derive(Component, Clone)]
pub struct Gull {
    number: u8,
    /// Of its noises.
    seed: u32,
    flock: Entity,
    place: Vec3,
    ahead: Vec3,
    speed: f32,
    agility: f32,
    /// `panicExtraSpeed` and `panicEnergy`.
    panic: f32,
    strength: f32,
    /// Until it may flap loudly and squawk again.
    hoarse: [f32; 2],
}

/// What a gull does besides flying.
#[derive(Debug, Default, PartialEq)]
struct Noise {
    flaps: bool,
    squawks: bool,
    dies: bool,
}

impl Gull {
    pub fn bird(&self) -> Bird {
        Bird {
            number: self.number,
            place: self.place,
            ahead: self.ahead,
        }
    }

    fn is_fast(&self) -> bool {
        self.speed + self.panic > 0.5
    }

    /// `WorldMapBird.Update`.
    fn step(
        &mut self,
        flock: Vec3,
        others: impl Iterator<Item = Vec3>,
        helicopter: Vec3,
        dt: f32,
    ) -> Noise {
        let mut noise = Noise::default();
        let mut goal = flock;
        for way in others.map(|other| other - self.place) {
            let distance = way.length();
            if distance > 0.0 && distance < ROOM {
                goal -= way / distance * REPULSION * (1.0 - distance / ROOM).powi(2);
            }
        }
        self.hoarse = self.hoarse.map(|left| left - dt);
        let danger = helicopter - self.place;
        if danger.length() < FEAR {
            goal -= danger.normalize_or_zero() * 8.0 / danger.length_squared();
            self.strength -= dt;
            if self.strength > 0.0 {
                self.panic = (self.panic + self.speed * 5.0 * dt).min(self.speed * 3.0);
            }
            [noise.flaps, noise.squawks] = self.hoarse.map(|left| left < 0.0);
        } else {
            self.strength = (self.strength + dt).min(PANIC);
        }
        noise.dies = danger.length() < ROTOR;

        self.place += self.ahead * (self.speed + self.panic) * dt;
        self.panic *= 1.0 - dt;
        if let Some(way) = (goal - self.place).try_normalize() {
            let limit = dt * (self.agility + self.panic * 4.0);
            let ahead = turned_to(self.ahead, way, limit);
            let up = self.place.normalize();
            self.ahead = along_surface(ahead, up).unwrap_or(self.ahead);
        }
        self.place = self.place.normalize() * HEIGHT;
        noise
    }
}

/// `Gib`: the drops fly along the axes of the globe, not away from it.
fn blood(place: Vec3, helicopter: Vec3, seed: &mut u32) -> Cloud {
    let mut cloud = Cloud::new(&BLOOD, Transform::default());
    let away = (place - helicopter).normalize_or_zero() * 0.5;
    for _ in 0..DROPS {
        let around = Vec2::from_angle(next_unit(seed) * TAU) * next_unit(seed).sqrt();
        let around = around.extend(0.0);
        let velocity = around * 2.0 + Vec3::new(away.x, 1.0, away.z);
        cloud.put(place + around * 0.05, velocity, seed);
    }
    cloud
}

/// `WorldMapBirdController.Start`; half of the birds are missing.
pub fn spawn_gulls(commands: &mut Commands, art: &mut Art, seed: &mut u32, host: Option<&MapView>) {
    let feathers = art.material("worldprops_no_lightmap");
    let mut numbers = 0..;
    for _ in 0..FLOCKS {
        let flock = Flock::new(seed);
        let centre = flock.place;
        let flock = commands.spawn((OnMap, flock)).id();
        for (speed, agility) in BIRDS {
            if next_unit(seed) > 0.5 {
                continue;
            }
            let place = centre + any_direction(seed) * 0.3;
            let number = numbers.next().unwrap_or_default();
            if host.is_some_and(|host| host.bird(number).is_none()) {
                continue;
            }
            let mut take = |name: &str| Take::new(art.clip(name, 2), true);
            let dance = Dance::new(take("gull_glide"), take("gull_flap"));
            let gull = Gull {
                number,
                seed: u32::from(number),
                flock,
                place,
                ahead: place.any_orthonormal_vector(),
                speed,
                agility,
                panic: 0.0,
                strength: PANIC,
                hoarse: [0.0; 2],
            };
            let body = solid(art.mesh("gull"), feathers.clone());
            let mut bird = commands.spawn((OnMap, gull, dance, body, Transform::default()));
            for (limb, name) in WINGS.into_iter().enumerate() {
                let wing = solid(art.mesh(name), feathers.clone());
                bird.with_child((Limb(limb), wing, Transform::default()));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn move_gulls(
    time: Res<Time>,
    host: Res<HostMap>,
    helicopter: Single<&Helicopter>,
    mut watcher: Single<&mut Watcher>,
    mut art: Art,
    mut speaker: Speaker,
    mut flocks: Query<&mut Flock>,
    mut gulls: Query<(Entity, &mut Gull, &mut Dance, &mut Transform)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for mut flock in &mut flocks {
        flock.step(dt, &mut seed);
    }
    let places: Vec<(Entity, Vec3)> = gulls.iter().map(|(_, g, ..)| (g.flock, g.place)).collect();
    for (entity, mut gull, mut dance, mut place) in &mut gulls {
        let Ok(leader) = flocks.get(gull.flock).map(|flock| flock.place) else {
            continue;
        };
        let flock = gull.flock;
        let others = places.iter().filter(|other| other.0 == flock);
        let others = others.map(|other| other.1);
        let mut noise = gull.step(leader, others, helicopter.place, dt);
        if let Some(host) = &host.shown {
            let bird = host.bird(gull.number);
            noise.dies = bird.is_none();
            if let Some(bird) = bird {
                (gull.place, gull.ahead) = (bird.place, bird.ahead);
            }
        }
        let seed = &mut gull.seed;
        if noise.dies {
            speaker.one_of("gull_splat", ENGINE_VOLUME, seed);
            watcher.shake(any_direction(seed), JOLT);
            let mut seed = gull.seed;
            let blood = blood(gull.place, helicopter.place, &mut seed);
            spawn_cloud(&mut speaker.commands, &mut art, blood);
            speaker.commands.entity(entity).despawn();
            continue;
        }
        if noise.flaps {
            speaker.one_of("gull_wings", VOLUME, &mut gull.seed);
            gull.hoarse[0] = 1.2 + 0.6 * next_unit(&mut gull.seed);
        }
        if noise.squawks {
            speaker.one_of("gull_squawk", VOLUME, &mut gull.seed);
            gull.hoarse[1] = 1.0 + 0.4 * next_unit(&mut gull.seed);
        }
        dance.takes[1].speed = gull.speed + gull.panic;
        dance.step(gull.is_fast(), CROSS_FADE, dt);
        *place = Transform {
            translation: gull.place,
            rotation: look_rotation(gull.ahead, gull.place),
            ..default()
        };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bevy::app::TaskPoolPlugin;

    use super::super::art::{MapMaterial, Shelf};
    use super::super::clips::Clip;
    use super::*;
    use crate::save::GameSettings;

    const DT: f32 = 1.0 / 60.0;
    const TOP: Vec3 = Vec3::new(0.0, HEIGHT, 0.0);
    const FAR: Vec3 = Vec3::new(0.0, -5.9, 0.0);

    fn gull() -> Gull {
        Gull {
            number: 0,
            seed: 0,
            flock: Entity::PLACEHOLDER,
            place: TOP,
            ahead: Vec3::Z,
            speed: 0.46,
            agility: 1.0,
            panic: 0.0,
            strength: PANIC,
            hoarse: [0.0; 2],
        }
    }

    #[test]
    fn a_flock_flies_from_goal_to_goal() {
        let mut seed = 5;
        let mut flock = Flock::new(&mut seed);
        let mut goals = vec![flock.goal];
        for _ in 0..1800 {
            let before = flock.place;
            flock.step(DT, &mut seed);
            assert!((flock.place.length() - HEIGHT).abs() < 1e-3);
            assert!(flock.place.distance(before) <= DT * 1.01);
            if *goals.last().unwrap() != flock.goal {
                goals.push(flock.goal);
                let share = flock.goal.normalize().dot(flock.place.normalize());
                assert!(share.abs() <= 0.81, "{share}");
            }
        }
        // At once, and then every four seconds.
        assert!((8..=10).contains(&goals.len()), "{}", goals.len());
        // Or a little before the lure is there.
        flock.goal = Vec3::X * HEIGHT;
        flock.lure = flock.goal + Vec3::Y * 1.5;
        flock.age = 0.0;
        let has_new_goal = |flock: &mut Flock, seconds: f32| {
            for _ in 0..(seconds / DT) as u32 {
                flock.step(DT, &mut 0);
            }
            flock.goal != Vec3::X * HEIGHT
        };
        assert!(!has_new_goal(&mut flock, 0.4));
        assert!(has_new_goal(&mut flock, 0.2));
    }

    #[test]
    fn a_gull_turns_to_its_flock() {
        let mut gull = gull();
        let flock = Vec3::new(3.0, 5.0, 0.0);
        let noise = gull.step(flock, std::iter::empty(), FAR, DT);
        assert_eq!(noise, Noise::default());
        let turn = gull.ahead.angle_between(Vec3::Z);
        assert!(turn > 0.0 && turn <= DT * 1.01, "{turn}");
        assert!((gull.place.distance(TOP) - 0.46 * DT).abs() < 1e-4);
        for _ in 0..180 {
            gull.step(flock, std::iter::empty(), FAR, DT);
        }
        assert!(gull.place.distance(flock) < TOP.distance(flock) - 0.5);
        assert!((gull.place.length() - HEIGHT).abs() < 1e-3);
        assert!(gull.ahead.dot(gull.place).abs() < 1e-3);
        assert!(!gull.is_fast());
    }

    #[test]
    fn gulls_keep_away_from_each_other() {
        let flock = Vec3::new(0.0, 5.0, 3.0);
        let mut alone = gull();
        let mut pushed = gull();
        let other = Vec3::new(0.3, HEIGHT, 0.0);
        for _ in 0..30 {
            alone.step(flock, std::iter::empty(), FAR, DT);
            // Its own place is among the places of the flock.
            let places = [pushed.place, other];
            pushed.step(flock, places.into_iter(), FAR, DT);
        }
        assert!(alone.ahead.x.abs() < 1e-3);
        assert!(pushed.ahead.x < -0.1, "{}", pushed.ahead);
        let mut away = gull();
        away.step(flock, [Vec3::new(0.8, HEIGHT, 0.0)].into_iter(), FAR, DT);
        assert!(away.ahead.x.abs() < 1e-6);
    }

    #[test]
    fn a_gull_flees_from_the_helicopter_until_it_is_tired() {
        let mut gull = gull();
        let flock = Vec3::new(0.0, 5.0, 3.0);
        let behind = |gull: &Gull| gull.place + Vec3::new(0.1, 0.1, 0.9);
        let noise = gull.step(flock, std::iter::empty(), behind(&gull), DT);
        assert_eq!(
            (noise.flaps, noise.squawks, noise.dies),
            (true, true, false)
        );
        gull.hoarse = [1.0, 0.5];
        let mut most = 0f32;
        for i in 1..240 {
            let noise = gull.step(flock, std::iter::empty(), behind(&gull), DT);
            if i == 40 {
                assert_eq!((noise.flaps, noise.squawks), (false, true));
            }
            most = most.max(gull.panic);
        }
        assert!(gull.place.z < -1.0, "it turns round: {}", gull.place);
        assert!(most > 1.0 && most <= 0.46 * 3.0, "{most}");
        // It has no strength for more than three seconds of panic.
        assert!(gull.strength <= 0.0 && gull.panic < 0.7, "{}", gull.panic);
        for _ in 0..300 {
            gull.step(flock, std::iter::empty(), FAR, DT);
        }
        assert_eq!(gull.strength, PANIC);
        assert!(!gull.is_fast());
    }

    #[test]
    fn two_gulls_of_a_flock_part_and_flee_with_a_noise() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
            .init_asset::<AudioSource>()
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<MapMaterial>()
            .init_resource::<Shelf>()
            .init_resource::<HostMap>()
            .init_resource::<Time>()
            .init_resource::<GameSettings>()
            .add_systems(Update, move_gulls);
        let world = app.world_mut();
        let mut helicopter = Helicopter::over(None);
        helicopter.place = FAR;
        world.spawn(Watcher::new(FAR));
        let helicopter = world.spawn(helicopter).id();
        let leader = Vec3::new(0.0, 5.0, 3.0);
        let flock = Flock {
            place: leader,
            goal: leader,
            lure: leader,
            age: 0.0,
        };
        let flock = world.spawn(flock).id();
        let gulls = [-0.15, 0.15].map(|x| {
            let gull = Gull {
                flock,
                place: Vec3::new(x, HEIGHT, 0.0),
                ..gull()
            };
            let still = Take::new(Arc::new(Clip::still(2)), true);
            let other = Take::new(Arc::new(Clip::still(2)), true);
            let dance = Dance::new(still, other);
            world.spawn((gull, dance, Transform::default())).id()
        });
        let run = |app: &mut App| {
            for _ in 0..30 {
                let step = std::time::Duration::from_secs_f32(DT);
                app.world_mut().resource_mut::<Time>().advance_by(step);
                app.update();
            }
        };
        let places = |app: &App| gulls.map(|gull| app.world().get::<Gull>(gull).unwrap().place);
        run(&mut app);
        let [left, right] = places(&app);
        assert!(right.x - left.x > 0.35, "{left} {right}");
        let flaps = |app: &App| app.world().get::<Dance>(gulls[0]).unwrap().takes[1].time > 0.0;
        assert!(!flaps(&app));

        let mut pilot = app.world_mut().get_mut::<Helicopter>(helicopter).unwrap();
        pilot.place = (left + right) / 2.0 + Vec3::Z;
        run(&mut app);
        assert!(flaps(&app));
        // Each flaps loudly and squawks once in half a second.
        let mut sounds = app.world_mut().query::<&AudioPlayer>();
        assert_eq!(sounds.iter(app.world()).count(), 4);
    }

    #[test]
    fn the_rotor_kills_a_gull() {
        let above = |side: f32| Vec3::new(side, 5.9, 0.0);
        let dies = |place| gull().step(TOP, std::iter::empty(), place, DT).dies;
        assert!(dies(above(0.15)));
        assert!(!dies(above(0.2)));
    }
}
