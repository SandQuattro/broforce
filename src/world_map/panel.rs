//! `WMIcon` and `GeneralUI`: the icons of the territories and the general who
//! tells about them. The camera of the interface sees 48 units up and down.

use bevy::prelude::*;

use super::helicopter::look_rotation;

/// `orthographicSize`.
pub const HALF_HEIGHT: f32 = 48.0;
/// `ArrowBorderDistance`.
const MARGIN: f32 = 3.5;
/// `ArrowDistanceFactor`, and that of the closest camera.
const ARROW_FAR: f32 = 1.3;
const ARROW_NEAR: f32 = 3.2;
/// A longer frame would break the spring.
const LONGEST_STEP: f32 = 0.0334;

/// `WMIcon`: it jumps up on a spring.
#[derive(Component, Debug, Clone)]
pub struct Icon {
    pub territory: usize,
    pub scale: f32,
    growth: f32,
}

impl Icon {
    pub fn new(territory: usize) -> Self {
        Self {
            territory,
            scale: 0.1,
            growth: 1.0,
        }
    }

    pub fn bounce(&mut self) {
        self.growth = 5.0;
        self.scale *= 0.8;
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.min(LONGEST_STEP);
        self.scale += dt * self.growth;
        self.growth += (1.0 - self.scale) * dt * 120.0;
        self.growth *= 1.0 - dt * 7.0;
    }
}

/// The camera of the globe, which looks at its centre.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub place: Vec3,
    /// In degrees.
    pub field: f32,
    pub aspect: f32,
}

/// Where the icon of a territory is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Icon(Vec2),
    /// The territory is behind the globe; the arrow points at it.
    Arrow(Vec2, f32),
}

impl View {
    /// `WorldToViewportPoint`, from -1 to 1.
    fn see(&self, point: Vec3) -> Vec2 {
        let turn = look_rotation(-self.place.normalize(), Vec3::Y);
        let local = turn.inverse() * (point - self.place);
        let reach = local.z * (self.field.to_radians() / 2.0).tan();
        Vec2::new(local.x / (reach * self.aspect), local.y / reach)
    }

    pub fn spot(&self, centre: Vec3) -> Spot {
        let edge = Vec2::new(HALF_HEIGHT * self.aspect, HALF_HEIGHT) - MARGIN;
        let seen = self.see(centre);
        if self.place.normalize().dot(centre.normalize()) > 0.3 {
            let place = seen * HALF_HEIGHT * Vec2::new(self.aspect, 1.0);
            return Spot::Icon(place.clamp(-edge, edge));
        }
        let near = 2.5 - self.field / 12.0;
        let distance = ARROW_FAR.lerp(ARROW_NEAR, (near * near).min(1.0));
        let y = Vec2::new(seen.x * self.aspect, seen.y)
            .normalize_or_zero()
            .y;
        let way = Vec2::new(1f32.copysign(seen.x) * (1.0 - y * y).sqrt(), y);
        let place = (way * HALF_HEIGHT * distance).clamp(-edge, edge);
        Spot::Arrow(place, place.to_angle() + std::f32::consts::FRAC_PI_2)
    }
}

/// A cubic between two keys of an `AnimationClip`: the values and the slopes.
pub fn curve(age: f32, time: f32, from: (f32, f32), to: (f32, f32)) -> f32 {
    let t = (age / time).clamp(0.0, 1.0);
    let (t2, t3) = (t * t, t * t * t);
    from.0 * (2.0 * t3 - 3.0 * t2 + 1.0)
        + from.1 * time * (t3 - 2.0 * t2 + t)
        + to.0 * (3.0 * t2 - 2.0 * t3)
        + to.1 * time * (t3 - t2)
}

/// The heights of the bars and of the general.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heights {
    pub bottom: f32,
    pub top: f32,
    pub general: f32,
}

/// `GeneralUI`.
#[derive(Component, Debug, Clone)]
pub struct General {
    /// The territory that he tells about, also while he leaves.
    pub about: usize,
    is_shown: bool,
    age: f32,
    /// `talkingTime`.
    talk: f32,
}

impl Default for General {
    fn default() -> Self {
        Self {
            about: 0,
            is_shown: false,
            age: f32::MAX,
            talk: 0.0,
        }
    }
}

impl General {
    pub fn show(&mut self, territory: usize) {
        *self = Self {
            about: territory,
            is_shown: true,
            age: 0.0,
            talk: 1.7,
        };
    }

    pub fn hide(&mut self) {
        if self.is_shown {
            self.is_shown = false;
            self.age = 0.0;
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.age += dt;
        self.talk -= dt;
    }

    /// Whether he begins the next sentence when he has ended one.
    pub fn talks(&self) -> bool {
        self.talk > 0.0
    }

    /// The frame of his head, which stops after one round.
    pub fn frame(&self) -> usize {
        match self.is_shown {
            true => (self.age / 0.12).min(16.0) as usize,
            false => 16,
        }
    }

    /// The clips `generalShow` and `generalHide`.
    pub fn heights(&self) -> Heights {
        let t = self.age;
        match self.is_shown {
            true => Heights {
                bottom: curve(t, 0.167, (-72.3, 326.37), (-49.3, 0.0)),
                top: curve(t, 0.167, (69.8, -348.13), (49.2, 0.0)),
                general: curve(t, 0.167, (-72.1, 501.67), (-29.9, 0.0)),
            },
            false => Heights {
                bottom: curve(t, 0.167, (-49.3, -138.0), (-72.3, -138.0)),
                top: curve(t, 0.167, (49.2, 123.6), (69.8, 123.6)),
                general: curve(t, 0.25, (-29.9, -168.8), (-72.1, 0.0)),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: View = View {
        place: Vec3::new(0.0, 0.0, -16.68),
        field: 18.0,
        aspect: 16.0 / 9.0,
    };

    #[test]
    fn an_icon_lies_over_its_territory() {
        let Spot::Icon(middle) = VIEW.spot(Vec3::NEG_Z * 5.0) else {
            panic!("it is in front");
        };
        assert!(middle.length() < 1e-3);
        // To the right and up, 12 units away from the camera.
        let Spot::Icon(place) = VIEW.spot(Vec3::new(2.0, 1.0, -4.68)) else {
            panic!("it is in front");
        };
        let expected = Vec2::new(2.0, 1.0) * 48.0 / (12.0 * 9f32.to_radians().tan());
        assert!(place.distance(expected) < 0.01, "{place} {expected}");
        // The edge of the picture stops it.
        let Spot::Icon(place) = VIEW.spot(Vec3::new(4.0, 0.0, -3.0)) else {
            panic!("it is in front");
        };
        assert!((place.x - (48.0 * 16.0 / 9.0 - 3.5)).abs() < 1e-3);
    }

    #[test]
    fn an_arrow_points_to_the_other_side() {
        let Spot::Arrow(place, turn) = VIEW.spot(Vec3::new(3.0, 0.0, 4.0)) else {
            panic!("it is behind");
        };
        assert!((place.x - (48.0 * 16.0 / 9.0 - 3.5)).abs() < 1e-3);
        assert!(place.y.abs() < 1e-3);
        // Its picture points down.
        assert!((turn - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        let Spot::Arrow(place, turn) = VIEW.spot(Vec3::new(-0.01, -3.0, 4.0)) else {
            panic!("it is behind");
        };
        assert!((place.y + 44.5).abs() < 1e-3, "{place}");
        assert!(turn.abs() < 0.05, "{turn}");
        // From afar the arrows form a circle.
        let far = View {
            field: 30.0,
            ..VIEW
        };
        let Spot::Arrow(place, _) = far.spot(Vec3::new(3.0, 0.0, 4.0)) else {
            panic!("it is behind");
        };
        assert!((place.x - 62.4).abs() < 1e-3, "{place}");
    }

    #[test]
    fn an_icon_springs_to_its_size() {
        let mut icon = Icon::new(0);
        let mut most = 0f32;
        for _ in 0..120 {
            icon.step(1.0 / 60.0);
            most = most.max(icon.scale);
        }
        assert!((icon.scale - 1.0).abs() < 0.02, "{}", icon.scale);
        assert!(most > 1.1, "{most}");
        icon.bounce();
        assert!((icon.scale - 0.8).abs() < 0.02);
    }

    #[test]
    fn the_general_comes_and_goes_with_his_bars() {
        let mut general = General::default();
        let hidden = general.heights();
        assert_eq!((hidden.bottom, hidden.top), (-72.3, 69.8));
        general.hide();
        assert_eq!(general.heights(), hidden, "he was not there");
        assert!(!general.talks());
        general.show(3);
        assert_eq!((general.about, general.frame()), (3, 0));
        assert!(general.talks());
        general.step(0.084);
        let half = general.heights().general;
        assert!(half > -51.0 && half < -29.9, "{half}");
        general.step(0.5);
        let shown = general.heights();
        assert_eq!(shown.general, -29.9);
        assert!((shown.bottom, shown.top) == (-49.3, 49.2));
        assert_eq!(general.frame(), 4);
        general.step(1.1);
        assert!(general.talks());
        general.step(0.1);
        assert!(!general.talks());
        general.step(9.0);
        assert_eq!(general.frame(), 16);
        general.hide();
        assert_eq!(general.heights(), shown);
        general.step(0.3);
        assert_eq!(general.heights(), hidden);
        assert_eq!(general.about, 3);
    }
}
