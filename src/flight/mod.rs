//! `MissionScreenController`: a helicopter takes the heroes to another territory
//! before its first level.

mod land;
mod systems;
#[cfg(test)]
mod tests;

use std::time::Duration;

use bevy::prelude::*;

use crate::level::{BiomeTheme, Territory};
use crate::menu::GameScreen;
use crate::parallax::VIEW_HALF_WIDTH;

pub use systems::{fly, take_off};

/// The camera of the helicopter sees 100 units up, the one of the land 128.
const CLOSER: f32 = 1.28;
/// The left upper corner of its picture, and a little farther.
const START: Vec2 = Vec2::new(-VIEW_HALF_WIDTH / CLOSER - 8.0, 124.0);
/// `helicopterRestingTarget`.
const REST: Vec2 = Vec2::new(-55.0, -1.0);
/// `maxXSpeed`.
const TOP_SPEED: f32 = 180.0;
/// Four fifths of the picture.
const GONE_X: f32 = 0.6 * VIEW_HALF_WIDTH / CLOSER;
/// Between the world and the front.
const Z_HELICOPTER: f32 = -100.0;

/// `setParallaxXSpeed`.
const WIND: f32 = 13.0;
/// A key ends the flight after this time.
const SKIP_AFTER: f32 = 0.3;
/// `horizontalSwipeSpeed`.
const SWIPE_SPEED: f32 = 1000.0;
const CURTAIN: Vec2 = Vec2::new(800.0, 600.0);

const MUSIC_AFTER: f32 = 0.6;
/// `musicStartTime`.
const MUSIC_FROM: Duration = Duration::from_millis(35_550);
const MUSIC_VOLUME: f32 = 0.3;
const ENGINE_VOLUME: f32 = 0.102;
/// `Main Camera` (`AudioListener`) Z distance in `BuildPlayer-MissionScreen*`.
const LISTENER_Z: f32 = 200.0;
/// `AudioSource.MaxDistance` on `Helicopter Mission huey`.
const ENGINE_MAX_DISTANCE: f32 = 400.0;

/// Exact Unity `AudioSource` `rolloffCustomCurve` of `Helicopter Mission huey`
/// (`BuildPlayer-MissionScreen*`, `MinDistance = 200`, `MaxDistance = 400`,
/// `AudioListener` at `(0, 0, -200)`).
pub fn flight_engine_rolloff(place: Vec2) -> f32 {
    const T0: f32 = 0.516_993_1;
    const T1: f32 = 1.0;
    const M0: f32 = -4.425_287_7;
    const M1: f32 = -0.241_860_45;

    let dist = place.extend(LISTENER_Z).length();
    let t = (dist / ENGINE_MAX_DISTANCE).clamp(0.0, 1.0);
    if t <= T0 {
        return 1.0;
    }
    if t >= T1 {
        return 0.0;
    }
    let dt = T1 - T0;
    let u = (t - T0) / dt;
    let u2 = u * u;
    let u3 = u2 * u;
    let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
    let h10 = u3 - 2.0 * u2 + u;
    let h11 = u3 - u2;
    (h00 + h10 * dt * M0 + h11 * dt * M1).clamp(0.0, 1.0)
}

/// Whether the next level lies in another territory.
#[derive(Resource, Default)]
pub struct Flight {
    pub is_due: bool,
}

impl Flight {
    /// Debug hook: `BF_FLIGHT=1` starts with the flight to the level.
    pub fn at_start() -> Self {
        Self {
            is_due: std::env::var_os("BF_FLIGHT").is_some(),
        }
    }
}

pub fn is_flying(screen: Res<GameScreen>) -> bool {
    *screen == GameScreen::Flight
}

/// `MissionScreenHelicopter`, in the units of its camera, and the screen itself.
#[derive(Component)]
pub struct Helicopter {
    place: Vec2,
    speed: Vec2,
    /// In degrees.
    tilt: f32,
    age: f32,
    /// `leaveCounter` at the start.
    stay: f32,
    /// The right edge of the black that covers the picture in the end.
    black_to: Option<f32>,
}

impl Helicopter {
    fn new(to: Territory) -> Self {
        Self {
            place: START,
            speed: Vec2::new(6.0, -12.0),
            tilt: 0.0,
            age: 0.0,
            stay: match to.theme() {
                BiomeTheme::Hell => 7.0,
                _ => 3.0,
            },
            black_to: None,
        }
    }

    fn advance(&mut self, dt: f32) {
        self.age += dt;
        if self.age < self.stay {
            self.speed += (REST - self.place) * 15.0 * dt;
            self.speed.x *= 1.0 - 9.0 * dt;
        } else {
            self.speed.x = self.speed.x.lerp(TOP_SPEED, 1.5 * dt);
        }
        self.speed.y *= 1.0 - 4.0 * dt;
        self.place += self.speed * dt;
        self.tilt = self.tilt.lerp(-15.0 * self.speed.x / TOP_SPEED, 15.0 * dt);
    }

    /// Whether the black covers the whole picture.
    fn swipe(&mut self, is_skipped: bool, dt: f32) -> bool {
        if let Some(edge) = &mut self.black_to {
            *edge += SWIPE_SPEED * dt;
            return *edge > VIEW_HALF_WIDTH + 18.0;
        }
        let is_gone = self.age >= self.stay && self.place.x > GONE_X;
        if is_gone || is_skipped && self.age > SKIP_AFTER {
            self.black_to = Some(-VIEW_HALF_WIDTH - 1.0);
        }
        false
    }

    fn transform(&self) -> Transform {
        Transform::from_translation((self.place * CLOSER).extend(Z_HELICOPTER))
            .with_rotation(Quat::from_rotation_z(self.tilt.to_radians()))
            .with_scale(Vec3::splat(CLOSER))
    }
}

/// What turns on the helicopter.
#[derive(Component)]
pub enum Blades {
    Main,
    Tail,
}

#[derive(Component)]
pub struct Curtain;
