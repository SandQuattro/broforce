//! `ParticleSystem`: the clouds of particles on the globe. Each has a mesh of
//! its own in the space of the globe, which is made anew each frame.

use std::f32::consts::TAU;
use std::ptr;

use bevy::prelude::*;

use super::art::{Art, CORNERS, nothing, quads};
use super::helicopter::{Watcher, look_rotation};
use super::{OnMap, any_direction, thing};
use crate::assets::world_map::{Blend, Emitter, Form, Shape};
use crate::flow::LONGEST_STEP;
use crate::vfx::next_unit;

/// `maxNumParticles`.
const MOST: usize = 1000;

fn between([low, high]: [f32; 2], seed: &mut u32) -> f32 {
    low.lerp(high, next_unit(seed))
}

fn vector(pairs: [[f32; 2]; 3], seed: &mut u32) -> Vec3 {
    pairs.map(|pair| between(pair, seed)).into()
}

/// The value of a curve that is given at even steps.
fn value_at(steps: &[f32], share: f32) -> f32 {
    let step = share * (steps.len() - 1) as f32;
    let at = |step: usize| steps[step.min(steps.len() - 1)];
    at(step as usize).lerp(at(step as usize + 1), step.fract())
}

/// A place in the shape and the direction from there.
fn throw(shape: Shape, seed: &mut u32) -> (Vec3, Vec3) {
    let (angle, radius, reach) = match shape {
        Shape::Cone(angle, radius) => (angle, radius, next_unit(seed).sqrt()),
        Shape::Rim(angle, radius) => (angle, radius, 1.0),
        Shape::Volume(angle, radius, length) => {
            let (place, direction) = throw(Shape::Cone(angle, radius), seed);
            return (place + direction * length * next_unit(seed), direction);
        }
        Shape::Ball(radius) => {
            let direction = any_direction(seed);
            return (direction * radius * next_unit(seed).cbrt(), direction);
        }
        Shape::Dome(radius) => {
            let (place, direction) = throw(Shape::Ball(radius), seed);
            let front = |v: Vec3| v.with_z(v.z.abs());
            return (front(place), front(direction));
        }
    };
    let spot = Vec2::from_angle(next_unit(seed) * TAU) * reach;
    let (sin, cos) = angle.to_radians().sin_cos();
    let direction = (spot * sin).extend(cos).normalize();
    ((spot * radius).extend(0.0), direction)
}

/// The places of an emitter, if its holder is there.
pub fn sources(kind: &'static Emitter, holder: Transform) -> impl Iterator<Item = Transform> {
    kind.places
        .iter()
        .map(move |&(place, turn, scale)| Transform {
            translation: holder.transform_point(place.into()),
            rotation: holder.rotation * Quat::from_array(turn),
            scale: Vec3::splat(scale),
        })
}

pub struct Particle {
    kind: &'static Emitter,
    pub place: Vec3,
    velocity: Vec3,
    wind: Vec3,
    force: Vec3,
    age: f32,
    life: f32,
    size: f32,
    turn: f32,
    tint: Vec4,
    row: u32,
}

impl Particle {
    fn new(kind: &'static Emitter, place: Vec3, velocity: Vec3, seed: &mut u32) -> Self {
        let [first, second] = kind.tints.map(Vec4::from);
        Self {
            kind,
            place,
            velocity,
            wind: vector(kind.wind, seed),
            force: vector(kind.force, seed),
            age: 0.0,
            life: between(kind.life, seed),
            size: between(kind.size, seed),
            turn: between(kind.turn, seed),
            tint: first.lerp(second, next_unit(seed)),
            row: (next_unit(seed) * kind.tiles[1] as f32) as u32,
        }
    }

    /// The wind and the force have the axes of the source.
    fn step(&mut self, axes: Quat, dt: f32, seed: &mut u32) {
        self.age += dt;
        if self.kind.is_gusty {
            self.force = vector(self.kind.force, seed);
        }
        self.velocity += axes * self.force * dt;
        self.velocity *= self.kind.keeps.powf(dt);
        self.size *= self.kind.grows.powf(dt);
        self.place += (self.velocity + axes * self.wind) * dt;
    }

    /// The share of its life that is over.
    fn share(&self) -> f32 {
        (self.age / self.life).min(1.0)
    }

    fn width(&self) -> f32 {
        self.size * value_at(&self.kind.sizes, self.share())
    }

    fn colour(&self) -> Vec4 {
        let (share, fades) = (self.share(), self.kind.fades);
        let next = fades.partition_point(|fade| fade.0 < share);
        let [a, b] = [next.saturating_sub(1), next.min(fades.len() - 1)].map(|i| fades[i]);
        let part = match b.0 - a.0 {
            0.0 => 0.0,
            width => (share - a.0) / width,
        };
        let colour = Vec4::from(a.1).lerp(b.1.into(), part) * self.tint;
        match self.kind.blend {
            Blend::Premultiplied => colour * colour.w,
            Blend::Over | Blend::Added => colour,
        }
    }

    /// The corners of its tile, which Unity counts from below.
    fn uv(&self) -> [Vec2; 4] {
        let [columns, rows] = self.kind.tiles;
        let frame = |count: u32| (self.share() * 0.9999 * count as f32) as u32;
        let (column, row) = if self.kind.takes_a_row {
            (frame(columns), self.row)
        } else {
            let frame = frame(columns * rows);
            (frame % columns, frame / columns)
        };
        let sheet = Vec2::new(columns as f32, rows as f32);
        let corner = Vec2::new(column as f32, (rows - 1 - row) as f32);
        CORNERS.map(|side| (corner + side) / sheet)
    }

    /// The corners of the particle as a camera sees it.
    fn quad(&self, eye: &Transform) -> [Vec3; 4] {
        let width = self.width();
        let axes = match self.kind.form {
            Form::Facing => eye.rotation,
            Form::Lying => look_rotation(-self.place, Vec3::Y),
            Form::Streak(sizes, seconds) => {
                let way = self.velocity.normalize_or_zero() * width * sizes;
                let tail = self.place - way - self.velocity * seconds;
                let across = (self.place - eye.translation).cross(tail - eye.translation);
                let across = across.reject_from_normalized(eye.rotation * Vec3::Z);
                let side = across.normalize_or_zero() * width * 0.5;
                return [
                    self.place - side,
                    self.place + side,
                    tail + side,
                    tail - side,
                ];
            }
        };
        let turn = Vec2::from_angle(self.turn);
        CORNERS.map(|side| {
            let corner = turn.rotate(side - 0.5) * width;
            self.place + axes * corner.extend(0.0)
        })
    }
}

#[derive(Component)]
pub struct Cloud {
    pub kind: &'static Emitter,
    /// What a particle of the cloud bursts into at its end.
    pub sparks: Option<&'static Emitter>,
    pub source: Transform,
    pub emits: bool,
    /// See [`super::art::MapMaterial::order`].
    pub order: f32,
    age: f32,
    /// Particles that are still to come.
    due: f32,
    pub particles: Vec<Particle>,
}

impl Cloud {
    pub fn new(kind: &'static Emitter, source: Transform) -> Self {
        Self {
            kind,
            sparks: None,
            source,
            emits: true,
            order: 10.0,
            age: -kind.delay,
            due: 0.0,
            particles: vec![],
        }
    }

    /// `prewarm`: as if it had been there for one round.
    pub fn going_on(mut self, seed: &mut u32) -> Self {
        for _ in 0..(self.kind.length / LONGEST_STEP) as u32 {
            self.step(LONGEST_STEP, seed);
        }
        self
    }

    /// `Emit`: one more particle.
    pub fn put(&mut self, place: Vec3, velocity: Vec3, seed: &mut u32) {
        self.particles
            .push(Particle::new(self.kind, place, velocity, seed));
    }

    /// They fly out of the shape of the emitter.
    fn add(&mut self, kind: &'static Emitter, source: Transform, count: usize, seed: &mut u32) {
        let others = self.particles.iter().filter(|p| ptr::eq(p.kind, kind));
        for _ in 0..count.min(MOST - others.count()) {
            let (place, direction) = throw(kind.shape, seed);
            let velocity = source.rotation * direction * between(kind.speed, seed);
            let place = source.transform_point(place);
            self.particles
                .push(Particle::new(kind, place, velocity, seed));
        }
    }

    /// Particles in a second at this moment.
    fn rate(&self) -> f32 {
        let Emitter { length, rates, .. } = *self.kind;
        match rates {
            _ if self.age < 0.0 || !self.kind.loops && self.age > length => 0.0,
            [rate] => *rate,
            rates => value_at(rates, self.age / length % 1.0),
        }
    }

    fn step(&mut self, dt: f32, seed: &mut u32) {
        for particle in &mut self.particles {
            particle.step(self.source.rotation, dt, seed);
        }
        let ended = self.particles.extract_if(.., |p| p.age >= p.life);
        let ended = ended.filter(|p| ptr::eq(p.kind, self.kind));
        let ends: Vec<Vec3> = ended.map(|p| p.place).collect();
        if let Some(sparks) = self.sparks {
            let count = sparks.bursts.iter().map(|burst| burst.1).sum();
            for end in ends {
                self.add(sparks, self.source.with_translation(end), count, seed);
            }
        }
        if self.emits {
            let now = self.age..self.age + dt;
            let bursts = self.kind.bursts.iter();
            let bursts = bursts.filter(|burst| now.contains(&burst.0));
            let count: usize = bursts.map(|burst| burst.1).sum();
            self.due += self.rate() * dt;
            self.add(self.kind, self.source, count + self.due as usize, seed);
            self.due = self.due.fract();
        }
        self.age += dt;
    }

    fn is_over(&self) -> bool {
        !self.kind.loops && self.age > self.kind.length && self.particles.is_empty()
    }

    /// The later particles lie over the earlier ones, or under them.
    fn mesh(&self, eye: &Transform) -> Mesh {
        if self.particles.is_empty() {
            return nothing();
        }
        let mut particles: Vec<&Particle> = self.particles.iter().collect();
        if self.kind.puts_oldest_first {
            particles.reverse();
        }
        quads(
            particles.iter().flat_map(|p| p.quad(eye)).collect(),
            particles.iter().flat_map(|p| p.uv()).collect(),
            particles.iter().flat_map(|p| [p.colour(); 4]).collect(),
        )
    }
}

pub fn spawn_cloud(commands: &mut Commands, art: &mut Art, cloud: Cloud) -> Entity {
    let look = thing(art.quad(Vec2::ZERO), art.specks(cloud.kind, cloud.order));
    commands
        .spawn((OnMap, look, Transform::default(), cloud))
        .id()
}

pub fn move_clouds(
    time: Res<Time>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    eye: Single<&Transform, With<Watcher>>,
    mut clouds: Query<(Entity, &mut Cloud, &Mesh2d)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs().min(LONGEST_STEP);
    for (entity, mut cloud, mesh) in &mut clouds {
        let was_empty = cloud.particles.is_empty();
        cloud.step(dt, &mut seed);
        if cloud.is_over() {
            commands.entity(entity).despawn();
        } else if !(was_empty && cloud.particles.is_empty())
            && let Err(err) = meshes.insert(&mesh.0, cloud.mesh(&eye))
        {
            error!(%err, "a cloud of particles is lost");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::world_map::SIZES;

    const DT: f32 = 1.0 / 64.0;

    static PLAIN: Emitter = Emitter {
        places: &[],
        length: 1.0,
        loops: false,
        delay: 0.0,
        rates: &[0.0],
        bursts: &[],
        shape: Shape::Ball(0.0),
        life: [1.0, 1.0],
        speed: [0.0, 0.0],
        size: [1.0, 1.0],
        turn: [0.0, 0.0],
        tints: [[1.0; 4]; 2],
        wind: [[0.0; 2]; 3],
        force: [[0.0; 2]; 3],
        is_gusty: false,
        keeps: 1.0,
        grows: 1.0,
        sizes: [1.0; SIZES],
        fades: &[(0.0, [1.0; 4])],
        picture: "white",
        tiles: [1, 1],
        takes_a_row: false,
        form: Form::Facing,
        blend: Blend::Over,
        puts_oldest_first: false,
    };

    fn cloud(kind: &'static Emitter) -> Cloud {
        Cloud::new(kind, Transform::default())
    }

    fn run(cloud: &mut Cloud, seconds: f32) {
        for _ in 0..(seconds / DT) as u32 {
            cloud.step(DT, &mut 7);
        }
    }

    fn particle(kind: &'static Emitter, age: f32) -> Particle {
        let mut particle = Particle::new(kind, Vec3::ZERO, Vec3::ZERO, &mut 0);
        particle.age = age;
        particle
    }

    #[test]
    fn a_cloud_gives_bursts_and_so_many_particles_in_a_second() {
        static KIND: Emitter = Emitter {
            rates: &[8.0],
            bursts: &[(0.0, 5), (0.5, 3)],
            life: [10.0, 10.0],
            ..PLAIN
        };
        let mut cloud = cloud(&KIND);
        run(&mut cloud, DT);
        assert_eq!(cloud.particles.len(), 5);
        run(&mut cloud, 0.5 - DT);
        assert_eq!(cloud.particles.len(), 5 + 4);
        run(&mut cloud, 0.5);
        assert_eq!(cloud.particles.len(), 5 + 3 + 8);
        cloud.emits = false;
        run(&mut cloud, 1.0);
        assert_eq!(cloud.particles.len(), 16);
    }

    #[test]
    fn the_stream_waits_and_follows_its_curve() {
        static ONCE: Emitter = Emitter {
            delay: 0.5,
            length: 2.0,
            rates: &[0.0, 16.0],
            life: [10.0, 10.0],
            ..PLAIN
        };
        static AGAIN: Emitter = Emitter {
            delay: 0.0,
            loops: true,
            ..ONCE
        };
        let [mut once, mut again] = [&ONCE, &AGAIN].map(cloud);
        run(&mut once, 0.5);
        assert!(once.particles.is_empty() && !once.is_over());
        // A quarter comes in the first half of the time.
        for (seconds, [first, second]) in [(1.0, [3, 3]), (1.0, [15, 15]), (2.0, [15, 31])] {
            run(&mut once, seconds);
            run(&mut again, seconds);
            for (cloud, count) in [(&once, first), (&again, second)] {
                let come = cloud.particles.len();
                assert!((count..count + 2).contains(&come), "{come} of {count}");
            }
        }
    }

    #[test]
    fn a_cloud_is_over_when_its_last_particle_is_gone() {
        static KIND: Emitter = Emitter {
            bursts: &[(0.0, 1)],
            life: [2.0, 2.0],
            ..PLAIN
        };
        static ENDLESS: Emitter = Emitter {
            loops: true,
            ..PLAIN
        };
        static LATE: Emitter = Emitter {
            bursts: &[(0.5, 1)],
            ..PLAIN
        };
        let [mut endless, mut late] = [&ENDLESS, &LATE].map(cloud);
        let mut cloud = cloud(&KIND);
        run(&mut cloud, 1.9);
        assert!(!cloud.is_over());
        run(&mut cloud, 0.2);
        assert!(cloud.is_over() && cloud.particles.is_empty());
        run(&mut endless, 2.0);
        assert!(!endless.is_over());
        run(&mut late, 0.3);
        assert!(!late.is_over(), "its particle is still to come");
    }

    #[test]
    fn a_firework_ends_in_sparks() {
        static ROCKETS: Emitter = Emitter {
            bursts: &[(0.0, 2)],
            speed: [3.0, 3.0],
            life: [0.5, 0.5],
            ..PLAIN
        };
        static SPARKS: Emitter = Emitter {
            bursts: &[(0.0, 600)],
            life: [0.25, 0.25],
            ..PLAIN
        };
        let mut cloud = cloud(&ROCKETS);
        cloud.sparks = Some(&SPARKS);
        run(&mut cloud, 0.45);
        assert_eq!(cloud.particles.len(), 2);
        run(&mut cloud, 0.1);
        assert_eq!(cloud.particles.len(), MOST);
        for spark in &cloud.particles {
            assert!((spark.place.length() - 1.5).abs() < 0.1);
        }
        // The sparks have none.
        run(&mut cloud, 0.3);
        assert!(cloud.particles.is_empty());
    }

    #[test]
    fn particles_fly_out_of_their_shape() {
        let seed = &mut 3;
        let mut widest = 0f32;
        // Those in the inner half of the disc and of the ball.
        let mut inner = [0, 0];
        for _ in 0..200 {
            let (place, way) = throw(Shape::Cone(30.0, 2.0), seed);
            inner[0] += usize::from(place.length() < 1.0);
            assert!(place.z == 0.0 && place.length() <= 2.0);
            let angle = way.angle_between(Vec3::Z).to_degrees();
            assert!(angle <= 30.01);
            // The farther from the middle the more it flies outwards.
            assert!((angle.to_radians().tan() - place.length() / 2.0 * 0.5774).abs() < 0.01);
            widest = widest.max(angle);

            let (place, way) = throw(Shape::Rim(60.0, 2.0), seed);
            assert!((place.length() - 2.0).abs() < 1e-3);
            assert!((way.angle_between(Vec3::Z).to_degrees() - 60.0).abs() < 0.01);
            assert!(way.dot(place) > 0.0);

            let (place, way) = throw(Shape::Ball(2.0), seed);
            assert!(place.length() <= 2.0 && way.is_normalized());
            assert!(place.normalize().distance(way) < 1e-3);
            inner[1] += usize::from(place.length() < 1.0);
        }
        assert!(widest > 25.0);
        let (mut farthest, mut lowest) = (0f32, f32::MAX);
        for _ in 0..200 {
            let (place, way) = throw(Shape::Volume(30.0, 2.0, 5.0), seed);
            // Back along its way it is in the disc.
            let start = place - way * place.z / way.z;
            assert!(start.length() <= 2.001 && place.distance(start) <= 5.001);
            assert!(
                (way.angle_between(Vec3::Z).tan() - start.length() / 2.0 * 0.5774).abs() < 0.01
            );
            farthest = farthest.max(place.distance(start));

            let (place, way) = throw(Shape::Dome(2.0), seed);
            assert!(place.z >= 0.0 && place.length() <= 2.0);
            assert!(place.normalize().distance(way) < 1e-3);
            lowest = lowest.min(way.z);
        }
        assert!(farthest > 4.5 && lowest < 0.1);
        // They fill it evenly: a quarter and an eighth.
        assert!((35..65).contains(&inner[0]), "{inner:?}");
        assert!((12..38).contains(&inner[1]), "{inner:?}");
    }

    #[test]
    fn the_shape_follows_the_source_and_its_scale() {
        static KIND: Emitter = Emitter {
            places: &[([0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 0.0], 0.5)],
            bursts: &[(0.0, 50)],
            shape: Shape::Rim(0.0, 2.0),
            speed: [3.0, 4.0],
            ..PLAIN
        };
        let holder = Transform::from_xyz(5.0, 0.0, 0.0)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        let source = sources(&KIND, holder).next().unwrap();
        let mut cloud = Cloud::new(&KIND, source);
        run(&mut cloud, DT);
        for particle in &cloud.particles {
            let way = particle.place - Vec3::new(4.0, 0.0, 0.0);
            assert!((way.length() - 1.0).abs() < 1e-3, "{way}");
            let velocity = particle.velocity;
            assert!(velocity.normalize().distance(Vec3::NEG_Z) < 1e-3);
            assert!((3.0..=4.0).contains(&velocity.length()));
        }
        assert_eq!(cloud.particles.len(), 50);
    }

    #[test]
    fn wind_force_and_drag_move_a_particle() {
        static KIND: Emitter = Emitter {
            wind: [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
            force: [[0.0, 0.0], [2.0, 2.0], [0.0, 0.0]],
            ..PLAIN
        };
        static SLOW: Emitter = Emitter {
            keeps: 0.25,
            grows: 0.5,
            ..PLAIN
        };
        // `x` of the source is `y` of the globe, and its `y` is `-x`.
        let axes = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let mut blown = particle(&KIND, 0.0);
        let mut slow = particle(&SLOW, 0.0);
        slow.velocity = Vec3::X;
        for _ in 0..64 {
            blown.step(axes, DT, &mut 0);
            slow.step(axes, DT, &mut 0);
        }
        assert!(blown.velocity.distance(Vec3::new(-2.0, 0.0, 0.0)) < 1e-3);
        assert!(blown.place.distance(Vec3::new(-1.0, 1.0, 0.0)) < 0.03);
        assert!((slow.velocity.x - 0.25).abs() < 1e-3);
        assert!((slow.width() - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_gusty_force_changes_each_frame() {
        static GUSTY: Emitter = Emitter {
            force: [[-1.0, 1.0]; 3],
            is_gusty: true,
            ..PLAIN
        };
        static STEADY: Emitter = Emitter {
            is_gusty: false,
            ..GUSTY
        };
        for (kind, changes) in [(&GUSTY, true), (&STEADY, false)] {
            let mut particle = particle(kind, 0.0);
            let before = particle.force;
            assert!(before.abs().max_element() <= 1.0 && before.x != before.y);
            particle.step(Quat::IDENTITY, DT, &mut 5);
            assert_eq!(particle.force != before, changes);
        }
    }

    #[test]
    fn the_life_of_a_particle_changes_its_look() {
        static KIND: Emitter = Emitter {
            sizes: [
                0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0,
                15.0, 16.0,
            ],
            size: [2.0, 2.0],
            tints: [[0.5, 1.0, 1.0, 1.0]; 2],
            fades: &[
                (0.0, [0.0, 0.0, 0.0, 1.0]),
                (0.5, [1.0, 1.0, 1.0, 1.0]),
                (1.0, [1.0, 1.0, 1.0, 0.0]),
            ],
            ..PLAIN
        };
        static BRIGHT: Emitter = Emitter {
            blend: Blend::Premultiplied,
            ..KIND
        };
        let colour = |kind, age| particle(kind, age).colour();
        assert_eq!(colour(&KIND, 0.0), Vec4::new(0.0, 0.0, 0.0, 1.0));
        assert_eq!(colour(&KIND, 0.25), Vec4::new(0.25, 0.5, 0.5, 1.0));
        assert_eq!(colour(&KIND, 0.5), Vec4::new(0.5, 1.0, 1.0, 1.0));
        assert_eq!(colour(&KIND, 0.75), Vec4::new(0.5, 1.0, 1.0, 0.5));
        assert_eq!(colour(&BRIGHT, 0.75), Vec4::new(0.25, 0.5, 0.5, 0.25));
        assert_eq!(colour(&PLAIN, 0.3), Vec4::ONE);
        assert_eq!(particle(&KIND, 0.25).width(), 8.0);
        assert_eq!(particle(&KIND, 2.5 / 16.0).width(), 5.0);
        assert_eq!(particle(&KIND, 1.0).width(), 32.0);
    }

    #[test]
    fn a_particle_plays_its_sheet_from_the_top() {
        static SHEET: Emitter = Emitter {
            tiles: [4, 2],
            ..PLAIN
        };
        static ROW: Emitter = Emitter {
            takes_a_row: true,
            ..SHEET
        };
        let corners = |left: f32, bottom: f32| {
            CORNERS.map(|corner| Vec2::new(left, bottom) + corner * Vec2::new(0.25, 0.5))
        };
        assert_eq!(particle(&SHEET, 0.0).uv(), corners(0.0, 0.5));
        assert_eq!(particle(&SHEET, 0.3).uv(), corners(0.5, 0.5));
        assert_eq!(particle(&SHEET, 1.0).uv(), corners(0.75, 0.0));
        let mut runner = particle(&ROW, 0.3);
        runner.row = 1;
        assert_eq!(runner.uv(), corners(0.25, 0.0));
        let rows = (0..50).map(|mut seed| {
            seed += 1;
            Particle::new(&ROW, Vec3::ZERO, Vec3::ZERO, &mut seed).row
        });
        let rows: std::collections::HashSet<u32> = rows.collect();
        assert_eq!(rows, [0, 1].into());
    }

    fn close(quad: [Vec3; 4], expected: [[f32; 3]; 4]) {
        for (corner, expected) in quad.into_iter().zip(expected) {
            assert!(corner.distance(expected.into()) < 1e-3, "{quad:?}");
        }
    }

    /// The eye stands before the particles and looks along `z`.
    #[test]
    fn particles_face_the_camera_or_trail_or_lie() {
        static STREAK: Emitter = Emitter {
            form: Form::Streak(3.0, 0.5),
            size: [0.5, 0.5],
            ..PLAIN
        };
        static LYING: Emitter = Emitter {
            form: Form::Lying,
            ..PLAIN
        };
        let mut eye = Transform::from_xyz(0.0, 0.0, -10.0);
        close(
            particle(&PLAIN, 0.0).quad(&eye),
            [
                [-0.5, -0.5, 0.0],
                [-0.5, 0.5, 0.0],
                [0.5, 0.5, 0.0],
                [0.5, -0.5, 0.0],
            ],
        );
        let mut turned = particle(&PLAIN, 0.0);
        turned.turn = std::f32::consts::FRAC_PI_2;
        close(
            turned.quad(&eye),
            [
                [0.5, -0.5, 0.0],
                [-0.5, -0.5, 0.0],
                [-0.5, 0.5, 0.0],
                [0.5, 0.5, 0.0],
            ],
        );
        // Three sizes and half a second of the way behind it.
        let mut comet = particle(&STREAK, 0.0);
        comet.velocity = Vec3::NEG_X * 2.0;
        close(
            comet.quad(&eye),
            [
                [0.0, -0.25, 0.0],
                [0.0, 0.25, 0.0],
                [2.5, 0.25, 0.0],
                [2.5, -0.25, 0.0],
            ],
        );
        let mut flat = particle(&LYING, 0.0);
        flat.place = Vec3::X * 5.0;
        for corner in flat.quad(&eye) {
            assert!((corner.x - 5.0).abs() < 1e-3);
        }
        eye.rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        for corner in particle(&PLAIN, 0.0).quad(&eye) {
            assert!(corner.x.abs() < 1e-3 && corner.length() > 0.7);
        }
    }

    #[test]
    fn the_last_particle_of_a_mesh_is_in_front() {
        static KIND: Emitter = Emitter {
            puts_oldest_first: true,
            ..PLAIN
        };
        for (kind, first) in [(&PLAIN, 1.0), (&KIND, 2.0)] {
            let mut cloud = cloud(kind);
            for x in [1.0, 2.0] {
                cloud.put(Vec3::X * x, Vec3::ZERO, &mut 0);
            }
            let mesh = cloud.mesh(&Transform::default());
            let places = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
            let places = places.as_float3().unwrap();
            assert_eq!(places.len(), 8);
            assert_eq!(places[0][0], first - 0.5);
        }
        // Bevy complains about a mesh without vertices.
        let empty = cloud(&PLAIN).mesh(&Transform::default());
        assert!(empty.count_vertices() > 0);
    }
}
