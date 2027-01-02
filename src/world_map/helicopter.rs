//! `Helicopter3D` and `WorldCamera`: the flight around the globe.

use bevy::prelude::*;
use platformer_core::net::{WireReader, WireWriter};

use super::online::{read_point, write_point};

/// `heightOffGround`.
const HEIGHT: f32 = 5.9;
/// `angularMoveSpeed`.
const SPEED: f32 = 25f32.to_radians();
/// `MinHeightAngle` and `MaxHeightAngle`, as latitudes.
const NORTH: f32 = 45f32.to_radians();
const SOUTH: f32 = -55f32.to_radians();
/// `LandingOffset`.
const SKIDS: f32 = 0.15;
const LANDING_TIME: f32 = 3.0;
/// `bankDegrees` and `bankingSideSpeed`.
const BANK: f32 = 40f32.to_radians();
const BANK_SPEED: f32 = 5.0;
/// The radius of the sphere that feels for the territory below.
const FEELER: f32 = 0.25;

/// Where the campaign begins.
const HOME: Vec3 = Vec3::new(-5.765, -1.021, -0.734);
/// The right side of the helicopter in the scene.
const HOME_RIGHT: Vec3 = Vec3::new(0.126, 0.0, -0.992);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Flying,
    /// `travelling`: above the ground to the landing point.
    Travelling(Vec3),
    Landing(Vec3, f32),
    /// `liftingOff`, while the picture goes black.
    Rising(Vec3, f32),
}

/// The flight of the helicopter in the space of the globe.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Helicopter {
    pub place: Vec3,
    pub ahead: Vec3,
    pub phase: Phase,
    bank: f32,
    lean: f32,
    /// `trickBankSpeed`.
    trick: f32,
}

/// `Vector3.RotateTowards` for directions.
pub fn turned_to(from: Vec3, to: Vec3, limit: f32) -> Vec3 {
    let angle = from.angle_between(to);
    if angle <= limit {
        return to.normalize();
    }
    // Opposite directions share every plane; any axis will do.
    let axis = from.cross(to);
    let axis = axis
        .try_normalize()
        .unwrap_or_else(|| from.any_orthonormal_vector());
    Quat::from_axis_angle(axis, limit) * from
}

/// The way along the surface.
pub fn along_surface(way: Vec3, up: Vec3) -> Option<Vec3> {
    way.reject_from_normalized(up).try_normalize()
}

/// `Quaternion.LookRotation` in the left-handed space of the original.
pub fn look_rotation(ahead: Vec3, up: Vec3) -> Quat {
    let ahead = ahead.normalize();
    let right = up.cross(ahead).normalize();
    Quat::from_mat3(&Mat3::from_cols(right, ahead.cross(right), ahead))
}

fn latitude(place: Vec3) -> f32 {
    place.normalize().y.asin()
}

impl Helicopter {
    /// Above a territory, or above the ocean before the first one.
    pub fn over(landing: Option<Vec3>) -> Self {
        let place = landing.unwrap_or(HOME).normalize() * HEIGHT;
        Self {
            place,
            ahead: HOME_RIGHT.cross(place).normalize(),
            phase: Phase::Flying,
            bank: 0.0,
            lean: 0.0,
            trick: 0.0,
        }
    }

    pub fn write(&self, out: &mut WireWriter) {
        write_point(out, self.place);
        write_point(out, self.ahead);
        let (phase, landing, age) = match self.phase {
            Phase::Flying => (0, Vec3::ZERO, 0.0),
            Phase::Travelling(landing) => (1, landing, 0.0),
            Phase::Landing(landing, age) => (2, landing, age),
            Phase::Rising(landing, low) => (3, landing, low),
        };
        out.write_u8(phase);
        write_point(out, landing);
        for value in [age, self.bank, self.lean, self.trick] {
            out.write_f32(value);
        }
    }

    pub fn read(from: &mut WireReader) -> Option<Self> {
        let (place, ahead) = (read_point(from)?, read_point(from)?);
        let (phase, landing, age) = (from.read_u8()?, read_point(from)?, from.read_f32()?);
        Some(Self {
            place,
            ahead,
            phase: match phase {
                0 => Phase::Flying,
                1 => Phase::Travelling(landing),
                2 => Phase::Landing(landing, age),
                _ => Phase::Rising(landing, age),
            },
            bank: from.read_f32()?,
            lean: from.read_f32()?,
            trick: from.read_f32()?,
        })
    }

    /// On the way to where it is a tick later.
    pub fn towards(&self, next: &Self, share: f32) -> Self {
        Self {
            place: self.place.lerp(next.place, share),
            ahead: self.ahead.lerp(next.ahead, share),
            bank: self.bank.lerp(next.bank, share),
            lean: self.lean.lerp(next.lean, share),
            ..*self
        }
    }

    pub fn up(&self) -> Vec3 {
        self.place.normalize()
    }

    pub fn rotation(&self) -> Quat {
        look_rotation(self.ahead, self.up())
    }

    /// The model leans into its turns.
    pub fn banking(&self) -> Quat {
        match self.phase {
            Phase::Flying => {
                Quat::from_rotation_x(self.lean * BANK * 0.4)
                    * Quat::from_rotation_z(self.bank * BANK)
            }
            _ => Quat::IDENTITY,
        }
    }

    pub fn land_at(&mut self, landing: Vec3) {
        self.phase = Phase::Travelling(landing);
    }

    /// `RunInput`; `steer` points to the east and to the north.
    pub fn fly(&mut self, steer: Vec2, dt: f32) {
        let old = self.place;
        let steer = steer.normalize_or_zero();
        let north = latitude(self.place);
        let climb = match steer.y {
            y if y > 0.0 && north < NORTH || y < 0.0 && north > SOUTH => y,
            _ => 0.0,
        };
        let right = Vec3::Y.cross(self.up()).normalize();
        let turn = Quat::from_rotation_y(-steer.x * SPEED * dt)
            * Quat::from_axis_angle(right, -climb * SPEED * dt);
        self.place = turn * self.place;
        self.ahead = turn * self.ahead;
        let up = self.up();
        let way = along_surface(self.place - old, up);
        if let Some(way) = way {
            let agility = 2.0 + self.bank.abs() * 6.0 + self.trick * 6.0;
            let ahead = turned_to(self.ahead, way, dt * agility);
            self.ahead = along_surface(ahead, up).unwrap_or(way);
        }
        self.lean_into(way.unwrap_or(self.ahead), steer != Vec2::ZERO, dt);
    }

    /// `DoBanking`.
    fn lean_into(&mut self, way: Vec3, is_steered: bool, dt: f32) {
        let ease = |value: f32, to: f32, speed: f32| value.lerp(to, (dt * speed).min(1.0));
        if self.ahead.angle_between(way) > 5f32.to_radians() {
            let side = match self.ahead.cross(way).dot(self.place) {
                turn if turn > 0.0 => -1.0,
                _ => 1.0,
            };
            self.bank = ease(self.bank, side, BANK_SPEED);
            self.lean = ease(self.lean, 0.5, 3.0);
            self.trick = ease(self.trick, 1.0, 0.5);
        } else {
            self.bank = ease(self.bank, 0.0, 7.0);
            self.lean = ease(self.lean, if is_steered { 1.0 } else { 0.0 }, 3.0);
            self.trick = ease(self.trick, 0.0, 5.0);
        }
    }

    /// The way down; true at the moment of the arrival.
    pub fn descend(&mut self, dt: f32) -> bool {
        match &mut self.phase {
            Phase::Flying => false,
            Phase::Travelling(landing) => {
                let landing = *landing;
                let above = landing.normalize() * HEIGHT;
                let arc = Quat::from_rotation_arc(self.up(), above.normalize());
                let next = Quat::IDENTITY.slerp(arc, (dt * 3.0).min(1.0)) * self.place;
                if let Some(way) = along_surface(next - self.place, next.normalize()) {
                    self.ahead = way;
                }
                if self.place.distance_squared(above) < 1e-4 {
                    self.phase = Phase::Landing(landing, 0.0);
                }
                self.place = next;
                false
            }
            Phase::Landing(landing, age) => {
                *age += dt;
                let (landing, age) = (*landing, *age);
                self.stand(landing, (age * 0.5).min(1.0), dt);
                if age > LANDING_TIME {
                    self.phase = Phase::Rising(landing, 1.0);
                }
                age > LANDING_TIME
            }
            Phase::Rising(landing, low) => {
                *low = (*low - dt * 0.6).max(0.0);
                let (landing, low) = (*landing, *low);
                self.stand(landing, low, dt);
                false
            }
        }
    }

    /// Above the landing point, with the nose to the north.
    fn stand(&mut self, landing: Vec3, low: f32, dt: f32) {
        let up = landing.normalize();
        let north = along_surface(Vec3::Y, up).unwrap_or(self.ahead);
        let ahead = turned_to(self.ahead, north, dt * 5.0);
        self.ahead = along_surface(ahead, up).unwrap_or(north);
        self.place = (up * HEIGHT).lerp(landing + up * SKIDS, low);
    }

    /// The speed of the engine's sound.
    pub fn pitch(&self) -> f32 {
        match self.phase {
            Phase::Landing(_, age) => 1f32.lerp(0.7, (age * 0.5).min(1.0)),
            _ => 1.0,
        }
    }
}

/// `Physics.SphereCastAll` towards the centre: whether the feeler touches the
/// collision of a territory.
pub fn feels(place: Vec3, triangles: &[[Vec3; 3]]) -> bool {
    let up = place.normalize();
    let (right, ahead) = up.any_orthonormal_pair();
    triangles.iter().any(|triangle| {
        if triangle.iter().all(|corner| corner.dot(up) <= 0.0) {
            return false;
        }
        // Seen from above, the feeler is a circle around the origin.
        let [a, b, c] = triangle.map(|p| Vec2::new(p.dot(right), p.dot(ahead)));
        let sides = [(a, b), (b, c), (c, a)];
        let turns = sides.map(|(a, b)| a.perp_dot(b));
        let is_inside = turns.iter().all(|&t| t >= 0.0) || turns.iter().all(|&t| t <= 0.0);
        is_inside
            || sides.iter().any(|&(a, b)| {
                let side = b - a;
                let t = (-a).dot(side) / side.length_squared().max(1e-12);
                (a + side * t.clamp(0.0, 1.0)).length_squared() <= FEELER * FEELER
            })
    })
}

/// `CameraHeight`.
const CAMERA_HEIGHT: f32 = 16.68;
/// `ZoomOut` and `ZoomIn`.
const FAR: f32 = 30.0;
const NEAR: f32 = 18.0;
/// `zoomStartDistance`.
const ZOOM_DISTANCE: f32 = 5.0;
/// `transitionTime` of the way to a territory and of that back.
const WAY_THERE: f32 = 1.5;
const WAY_BACK: f32 = 1.0;
/// How long a jolt lasts, always the same in the original.
const JOLT_TIME: f32 = 0.3;
/// `shakeFrequency`.
const JOLT_SPEED: f32 = 100.0;

/// `CameraState` other than `FollowHelicopter`: a way over the globe.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Way {
    from: Vec3,
    /// The territory, or the helicopter.
    to: Option<Vec3>,
    age: f32,
}

/// `WorldCamera` above the helicopter, or above a territory with news.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Watcher {
    /// `currentZoom`; its sine is the share of the way in.
    zoom: f32,
    is_closing_in: bool,
    /// Where the helicopter began to move.
    start: Option<Vec3>,
    seen: Vec3,
    way: Option<Way>,
    /// `isZooming` of a territory: closes in faster.
    is_hasty: bool,
    /// The direction and the strength of the jolt, and what is left of it.
    jolt: (Vec3, f32),
}

impl Watcher {
    pub fn new(helicopter: Vec3) -> Self {
        Self {
            zoom: 0.0,
            is_closing_in: true,
            start: None,
            seen: helicopter,
            way: None,
            is_hasty: false,
            jolt: (Vec3::ZERO, 0.0),
        }
    }

    /// Without what only moves it on.
    pub fn write(&self, out: &mut WireWriter) {
        out.write_f32(self.zoom);
        write_point(out, self.seen);
        write_point(out, self.jolt.0);
        out.write_f32(self.jolt.1);
        out.write_bool(self.way.is_some());
        if let Some(way) = self.way {
            write_point(out, way.from);
            out.write_f32(way.age);
            out.write_bool(way.to.is_some());
            write_point(out, way.to.unwrap_or_default());
        }
    }

    pub fn read(from: &mut WireReader) -> Option<Self> {
        let zoom = from.read_f32()?;
        let mut watcher = Self {
            zoom,
            ..Self::new(read_point(from)?)
        };
        watcher.jolt = (read_point(from)?, from.read_f32()?);
        if from.read_bool()? {
            let (start, age, has_goal) = (read_point(from)?, from.read_f32()?, from.read_bool()?);
            let goal = read_point(from)?;
            watcher.way = Some(Way {
                from: start,
                to: has_goal.then_some(goal),
                age,
            });
        }
        Some(watcher)
    }

    /// On the way to where it is a tick later.
    pub fn towards(&self, next: &Self, share: f32) -> Self {
        let mut watcher = self.clone();
        watcher.zoom = self.zoom.lerp(next.zoom, share);
        watcher.seen = self.seen.lerp(next.seen, share);
        watcher.jolt.1 = self.jolt.1.lerp(next.jolt.1, share);
        if let (Some(way), Some(next)) = (&mut watcher.way, next.way)
            && (way.from, way.to) == (next.from, next.to)
        {
            way.age = way.age.lerp(next.age, share);
        }
        watcher
    }

    /// `MoveToMapPoint`.
    pub fn go_to(&mut self, territory: Vec3) {
        self.way = Some(Way {
            from: self.place(),
            to: Some(territory.normalize() * CAMERA_HEIGHT),
            age: 0.0,
        });
    }

    /// `FocusCamera`.
    pub fn focus_on(&mut self, territory: Vec3) {
        self.go_to(territory);
        self.is_hasty = true;
    }

    /// `MoveToHelicopter`, if the camera is not there already.
    pub fn return_to_helicopter(&mut self) {
        if self.way.is_some_and(|way| way.to.is_some()) {
            self.way = Some(Way {
                from: self.place(),
                to: None,
                age: 0.0,
            });
        }
    }

    pub fn follows(&self) -> bool {
        self.way.is_none()
    }

    pub fn shake(&mut self, direction: Vec3, strength: f32) {
        self.jolt = (direction * strength, JOLT_TIME);
    }

    /// How far a jolt moves the camera.
    pub fn jolt(&self) -> Vec3 {
        let (direction, left) = self.jolt;
        direction * ((left * JOLT_SPEED).sin() * left.max(0.0))
    }

    /// `RecalculateZoom` and `RunZoom`: close when the helicopter hovers, far
    /// on a long way.
    pub fn follow(&mut self, helicopter: Vec3, dt: f32) {
        if self.seen == helicopter {
            self.start = None;
            self.is_closing_in = true;
        } else {
            let start = *self.start.get_or_insert(self.seen);
            self.is_closing_in &= start.distance(helicopter) <= ZOOM_DISTANCE;
        }
        self.seen = helicopter;
        let limit = std::f32::consts::FRAC_PI_2;
        let mut change = if self.is_closing_in { dt * 0.5 } else { -dt };
        self.is_hasty &= self.zoom < limit && self.way.is_some_and(|way| way.to.is_some());
        if self.is_hasty {
            change += dt * 2.0;
        }
        if let Some(way) = &mut self.way {
            way.age += dt;
            change += dt * 0.5;
        }
        self.way
            .take_if(|way| way.to.is_none() && way.age >= WAY_BACK);
        self.zoom = (self.zoom + change).clamp(-limit, limit);
        self.jolt.1 -= dt;
    }

    /// The vertical field of view in degrees.
    pub fn field_of_view(&self) -> f32 {
        FAR.lerp(NEAR, self.zoom.sin().max(0.0))
    }

    pub fn place(&self) -> Vec3 {
        let Some(way) = self.way else {
            return self.above_helicopter();
        };
        let (to, time) = match way.to {
            Some(territory) => (territory, WAY_THERE),
            None => (self.above_helicopter(), WAY_BACK),
        };
        // `EaseOutExpo`.
        let share = 1.0 - 2f32.powf(-10.0 * way.age / time);
        let arc = Quat::from_rotation_arc(way.from.normalize(), to.normalize());
        Quat::IDENTITY.slerp(arc, share) * way.from
    }

    /// `GetHelicopterPosition`: from afar the camera keeps to the equator.
    fn above_helicopter(&self) -> Vec3 {
        let aside = 0f32.lerp(0.5, (self.field_of_view() - NEAR) / (FAR - NEAR));
        let north = latitude(self.seen) * (1.0 - aside);
        let east = self.seen.x.atan2(self.seen.z);
        let flat = north.cos();
        CAMERA_HEIGHT * Vec3::new(flat * east.sin(), north.sin(), flat * east.cos())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn hover(place: Vec3) -> Helicopter {
        Helicopter::over(Some(place))
    }

    fn longitude(place: Vec3) -> f32 {
        place.x.atan2(place.z).to_degrees()
    }

    fn fly(helicopter: &mut Helicopter, steer: Vec2, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            helicopter.fly(steer, DT);
        }
    }

    #[test]
    fn it_flies_25_degrees_per_second() {
        let mut helicopter = hover(Vec3::NEG_Z);
        fly(&mut helicopter, Vec2::X, 1.0);
        // East of the southern sight, seen from outside, is the way to +x.
        assert!((longitude(helicopter.place) - 155.0).abs() < 0.1);
        assert!((helicopter.place.length() - 5.9).abs() < 1e-3);
        fly(&mut helicopter, Vec2::Y, 1.0);
        assert!((latitude(helicopter.place).to_degrees() - 25.0).abs() < 0.1);
        // A diagonal is not faster.
        let mut helicopter = hover(Vec3::NEG_Z);
        fly(&mut helicopter, Vec2::ONE, 1.0);
        let way = helicopter.place.angle_between(Vec3::NEG_Z).to_degrees();
        assert!((way - 25.0).abs() < 0.5, "{way}");
    }

    #[test]
    fn the_poles_are_out_of_reach() {
        let mut helicopter = hover(Vec3::NEG_Z);
        fly(&mut helicopter, Vec2::Y, 4.0);
        assert!((latitude(helicopter.place).to_degrees() - 45.0).abs() < 0.5);
        fly(&mut helicopter, Vec2::NEG_Y, 8.0);
        assert!((latitude(helicopter.place).to_degrees() + 55.0).abs() < 0.5);
    }

    #[test]
    fn a_look_along_a_long_way_only_turns() {
        let look = look_rotation(Vec3::new(0.0, 0.0, 16.0), Vec3::Y);
        assert!(look.abs_diff_eq(Quat::IDENTITY, 1e-6), "{look}");
        let look = look_rotation(Vec3::new(-7.0, 0.0, 0.0), Vec3::Y);
        assert!((look * Vec3::Z).abs_diff_eq(Vec3::NEG_X, 1e-6));
        assert!((look * Vec3::X).abs_diff_eq(Vec3::Z, 1e-6));
    }

    #[test]
    fn it_turns_to_its_way_and_leans() {
        let mut helicopter = hover(Vec3::NEG_Z);
        assert!(helicopter.ahead.dot(Vec3::Y) > 0.99, "looks to the north");
        fly(&mut helicopter, Vec2::X, 0.2);
        assert!(helicopter.bank.abs() > 0.3, "{}", helicopter.bank);
        let turn = helicopter.bank;
        fly(&mut helicopter, Vec2::X, 1.5);
        let east = helicopter.up().cross(Vec3::Y);
        assert!(helicopter.ahead.dot(east) > 0.99, "{}", helicopter.ahead);
        assert!(helicopter.bank.abs() < 0.05);
        assert!(helicopter.lean > 0.9);
        assert!(helicopter.ahead.dot(helicopter.up()).abs() < 1e-3);
        let mut other = hover(Vec3::NEG_Z);
        fly(&mut other, Vec2::NEG_X, 0.2);
        assert!(other.bank * turn < 0.0, "to the other side");
        fly(&mut helicopter, Vec2::ZERO, 2.0);
        assert!(helicopter.lean < 0.05);
    }

    #[test]
    fn it_lands_three_seconds_after_the_arrival_above() {
        let ground = Vec3::new(1.0, 1.0, -4.8);
        let mut helicopter = hover(Vec3::NEG_Z);
        helicopter.land_at(ground);
        let mut above = 0.0;
        while matches!(helicopter.phase, Phase::Travelling(_)) {
            assert!(!helicopter.descend(DT));
            assert!((helicopter.place.length() - 5.9).abs() < 1e-3);
            above += DT;
            assert!(above < 3.0);
        }
        assert!(above > 0.5, "{above}");
        assert_eq!(helicopter.banking(), Quat::IDENTITY);
        let mut down = 0.0;
        while !helicopter.descend(DT) {
            down += DT;
            assert!(down < 4.0);
            let pitch = 1.0 - 0.3 * (down / 2.0).min(1.0);
            assert!((helicopter.pitch() - pitch).abs() < 0.01);
        }
        assert!((down - 3.0).abs() < 0.05, "{down}");
        let height = helicopter.place.length() - ground.length();
        assert!((height - 0.15).abs() < 1e-3, "{height}");
        let north = along_surface(Vec3::Y, helicopter.up()).unwrap();
        assert!(helicopter.ahead.angle_between(north) < 0.01);
        for _ in 0..30 {
            assert!(!helicopter.descend(DT), "it arrives once");
        }
        let height = helicopter.place.length() - ground.length();
        // 0.6 of the height per second.
        assert!((height - 0.374).abs() < 0.01, "it rises again: {height}");
    }

    #[test]
    fn the_feeler_reaches_a_quarter_of_a_unit() {
        // A roof of the globe with its edge at x = 0.
        let [a, b, c] = [(0.0, -2.0), (0.0, 2.0), (3.0, 0.0)].map(|(x, y)| Vec3::new(x, y, -5.0));
        let roof = [[a, b, c]];
        let at = |x: f32| Vec3::new(x, 0.0, -5.0);
        assert!(feels(at(1.0), &roof));
        assert!(feels(at(-0.2), &roof));
        assert!(!feels(at(-0.3), &roof));
        assert!(!feels(Vec3::Z * 5.0, &roof), "the other side of the globe");
    }

    #[test]
    fn the_camera_closes_in_when_the_helicopter_hovers() {
        let mut watcher = Watcher::new(Vec3::NEG_Z * HEIGHT);
        assert_eq!(watcher.field_of_view(), 30.0);
        for _ in 0..240 {
            watcher.follow(Vec3::NEG_Z * HEIGHT, DT);
        }
        assert!((watcher.field_of_view() - 18.0).abs() < 0.01);
        // A short way changes nothing, a long one zooms out.
        let mut helicopter = hover(Vec3::NEG_Z);
        let mut fly = |watcher: &mut Watcher, seconds: f32| {
            for _ in 0..(seconds / DT).round() as usize {
                helicopter.fly(Vec2::X, DT);
                watcher.follow(helicopter.place, DT);
            }
        };
        fly(&mut watcher, 1.5);
        assert!((watcher.field_of_view() - 18.0).abs() < 0.01);
        fly(&mut watcher, 2.5);
        assert!(watcher.field_of_view() > 22.0);
    }

    #[test]
    fn the_camera_stays_nearer_to_the_equator_from_afar() {
        let place = Vec3::new(0.0, 0.5, -0.866) * HEIGHT;
        let mut watcher = Watcher::new(place);
        assert!((latitude(watcher.place()).to_degrees() - 15.0).abs() < 0.1);
        assert!((watcher.place().length() - 16.68).abs() < 1e-3);
        for _ in 0..240 {
            watcher.follow(place, DT);
        }
        assert!((latitude(watcher.place()).to_degrees() - 30.0).abs() < 0.1);
    }

    #[test]
    fn the_camera_visits_a_territory_and_returns() {
        let helicopter = Vec3::NEG_Z * HEIGHT;
        let mut watcher = Watcher::new(helicopter);
        let wait = |watcher: &mut Watcher, seconds: f32| {
            for _ in 0..(seconds / DT).round() as usize {
                watcher.follow(helicopter, DT);
            }
        };
        let far_from = |watcher: &Watcher, place: Vec3| {
            assert!((watcher.place().length() - 16.68).abs() < 1e-2);
            watcher.place().angle_between(place).to_degrees()
        };
        watcher.return_to_helicopter();
        assert!(watcher.follows(), "it is there");

        let territory = Vec3::X * 5.0;
        watcher.go_to(territory);
        assert!(!watcher.follows());
        assert!(far_from(&watcher, Vec3::NEG_Z) < 0.1);
        // Half of the way after a tenth of the time.
        wait(&mut watcher, 0.15);
        assert!((far_from(&watcher, Vec3::X) - 45.0).abs() < 1.0);
        wait(&mut watcher, 3.0);
        assert!(far_from(&watcher, Vec3::X) < 0.1);
        assert!(!watcher.follows(), "it stays");

        watcher.return_to_helicopter();
        wait(&mut watcher, 0.1);
        assert!((far_from(&watcher, Vec3::NEG_Z) - 45.0).abs() < 1.0);
        // The way back is not begun again.
        watcher.return_to_helicopter();
        wait(&mut watcher, 0.8);
        assert!(!watcher.follows());
        wait(&mut watcher, 0.15);
        assert!(watcher.follows());
        assert!(far_from(&watcher, Vec3::NEG_Z) < 0.1);
    }

    #[test]
    fn the_camera_closes_in_faster_on_news() {
        let helicopter = Vec3::NEG_Z * HEIGHT;
        let zoom_after = |send: fn(&mut Watcher, Vec3)| {
            let mut watcher = Watcher::new(helicopter);
            send(&mut watcher, Vec3::X);
            (0..30).for_each(|_| watcher.follow(helicopter, DT));
            watcher.zoom
        };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(zoom_after(|_, _| {}), 0.25));
        assert!(near(zoom_after(Watcher::go_to), 0.5));
        assert!(near(zoom_after(Watcher::focus_on), 1.5));
        // The haste ends with the visit.
        let mut watcher = Watcher::new(helicopter);
        watcher.focus_on(Vec3::X);
        watcher.return_to_helicopter();
        (0..30).for_each(|_| watcher.follow(helicopter, DT));
        assert!(near(watcher.zoom, 0.5));
    }

    #[test]
    fn a_jolt_shakes_the_camera_for_a_moment() {
        let mut watcher = Watcher::new(Vec3::NEG_Z * HEIGHT);
        assert_eq!(watcher.jolt(), Vec3::ZERO);
        watcher.shake(Vec3::Y, 1.2);
        let mut most = 0f32;
        let (mut ups, mut downs) = (0, 0);
        for _ in 0..18 {
            watcher.follow(Vec3::NEG_Z * HEIGHT, DT);
            let jolt = watcher.jolt();
            assert_eq!((jolt.x, jolt.z), (0.0, 0.0));
            most = most.max(jolt.y.abs());
            ups += u32::from(jolt.y > 0.0);
            downs += u32::from(jolt.y < 0.0);
        }
        assert!(most > 0.15 && most < 0.36, "{most}");
        assert!(ups > 3 && downs > 3);
        watcher.follow(Vec3::NEG_Z * HEIGHT, DT);
        assert_eq!(watcher.jolt(), Vec3::ZERO);
    }
}
