//! `TerrorMeter`: how much of the world the enemies hold.

use bevy::prelude::*;

use super::art::Art;
use super::panel::{HALF_HEIGHT, curve};
use super::{InterfaceCamera, OnMap, image, picture};

/// Seconds for which it is seen after a change.
const SHOWN: f32 = 5.0;
/// Length of the clips `show` and `hide`.
const SLIDE: f32 = 0.333;
/// The terror that fills it.
const FULL: f32 = 1000.0;
/// `TerrorMeterHolder`, `leftPadding` in pixels.
const TOP: f32 = 43.7;
const LEFT: f32 = -60.0;
/// The size of the picture of a title.
const TITLE: Vec2 = Vec2::new(48.0, 4.8);

/// `TerrorMeter.State`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Terror,
    Infestation,
    Doom,
}

impl Kind {
    pub fn of_turn(turn: u32) -> Self {
        match turn {
            ..11 => Self::Terror,
            11..14 => Self::Infestation,
            _ => Self::Doom,
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Terror => 1.0,
            Self::Infestation => 1.2,
            Self::Doom => 1.5,
        }
    }

    fn colour(self) -> Color {
        match self {
            Self::Terror => Color::srgb(1.0, 0.18, 0.0),
            Self::Infestation => Color::srgb(0.78, 0.0, 1.0),
            Self::Doom => Color::srgb(1.0, 0.0, 0.0),
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Terror => "meter_terror",
            Self::Infestation => "meter_infestation",
            Self::Doom => "meter_doom",
        }
    }
}

fn share(terror: u32) -> f32 {
    (terror as f32 / FULL).min(1.0)
}

#[derive(Component, Debug, Clone)]
pub struct Meter {
    kind: Kind,
    /// `actualTerror`.
    pub terror: u32,
    /// The drawn terror and the drawn width.
    fill: f32,
    width: f32,
    /// Seconds since the last change, and since the clip began.
    quiet: f32,
    age: f32,
    is_shown: bool,
}

impl Meter {
    pub fn new(kind: Kind, terror: u32) -> Self {
        Self {
            kind,
            terror,
            fill: share(terror),
            width: kind.width(),
            quiet: 0.0,
            age: 0.0,
            is_shown: true,
        }
    }

    /// `AddTerror`.
    pub fn add(&mut self, terror: u32) {
        self.terror += terror;
        self.quiet = 0.0;
    }

    /// `SetState`.
    pub fn turn_into(&mut self, kind: Kind) {
        self.kind = kind;
        self.quiet = 0.0;
    }

    fn step(&mut self, dt: f32) {
        self.quiet += dt;
        self.age += dt;
        if !self.is_shown && self.quiet < SHOWN {
            (self.is_shown, self.age) = (true, 0.0);
        } else if self.is_shown && self.age >= SLIDE {
            if self.quiet > SHOWN {
                (self.is_shown, self.age) = (false, 0.0);
            }
            let ease = (dt * 10.0).min(1.0);
            self.fill = self.fill.lerp(share(self.terror), ease);
            self.width = self.width.lerp(self.kind.width(), ease);
        }
    }

    /// How far it is above its place.
    fn height(&self) -> f32 {
        match self.is_shown {
            true => curve(self.age, SLIDE, (10.269, -66.19), (0.0, 0.0)),
            false => curve(self.age, SLIDE, (0.0, 64.16), (10.269, 0.0)),
        }
    }
}

#[derive(Component, Clone, Copy)]
pub enum MeterPart {
    Title,
    Bar,
    Fill,
}

pub fn spawn_meter(commands: &mut Commands, meter: Meter) {
    commands.spawn((OnMap, meter));
    let mut part = |part: MeterPart, sprite: Sprite, z: f32| {
        commands.spawn((
            OnMap,
            part,
            picture(sprite),
            Transform::from_xyz(0.0, 0.0, z),
        ));
    };
    part(MeterPart::Title, image(Handle::default(), TITLE), 5.2);
    part(
        MeterPart::Bar,
        Sprite::from_color(Color::WHITE, Vec2::ZERO),
        5.0,
    );
    part(
        MeterPart::Fill,
        Sprite::from_color(Color::WHITE, Vec2::ZERO),
        5.1,
    );
}

pub fn draw_meter(
    time: Res<Time>,
    camera: Single<&Camera, With<InterfaceCamera>>,
    mut meter: Single<&mut Meter>,
    mut art: Art,
    mut parts: Query<(&MeterPart, &mut Transform, &mut Sprite)>,
) {
    meter.step(time.delta_secs());
    let screen = camera
        .logical_viewport_size()
        .unwrap_or(Vec2::new(1600.0, 900.0));
    // `UpdateUIPosition`.
    let pixels = (TOP + HALF_HEIGHT) / (2.0 * HALF_HEIGHT) * screen.y / TOP;
    let left = -TOP * screen.x / screen.y + LEFT / pixels;
    let corner = Vec2::new(left, TOP + meter.height());
    for (part, mut place, mut sprite) in &mut parts {
        let (offset, size) = match part {
            MeterPart::Title => {
                sprite.image = art.sprite(meter.kind.title(), true);
                (Vec2::new(0.0, 0.8 + TITLE.y / 2.0), TITLE)
            }
            MeterPart::Bar => (Vec2::new(0.0, -1.2), Vec2::new(35.0 * meter.width, 2.5)),
            MeterPart::Fill => {
                sprite.color = meter.kind.colour();
                let size = Vec2::new(34.2 * meter.width * meter.fill, 1.8);
                (Vec2::new(0.32 * meter.width, -1.55), size)
            }
        };
        sprite.custom_size = Some(size);
        let middle = corner + offset + size * Vec2::new(0.5, -0.5);
        place.translation = middle.extend(place.translation.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn wait(meter: &mut Meter, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            meter.step(DT);
        }
    }

    #[test]
    fn the_enemies_change_with_the_turns() {
        let kinds = [10, 11, 13, 14].map(Kind::of_turn);
        use Kind::*;
        assert_eq!(kinds, [Terror, Infestation, Infestation, Doom]);
    }

    #[test]
    fn it_slides_in_for_five_seconds_after_a_change() {
        let mut meter = Meter::new(Kind::Terror, 100);
        assert!((meter.height() - 10.269).abs() < 1e-3);
        wait(&mut meter, 0.2);
        assert!((meter.height() - 1.5).abs() < 0.1, "{}", meter.height());
        wait(&mut meter, 4.7);
        assert_eq!(meter.height(), 0.0);
        wait(&mut meter, 0.5);
        assert!((meter.height() - 10.269).abs() < 1e-3);
        meter.add(150);
        wait(&mut meter, 0.4);
        assert_eq!(meter.height(), 0.0);
        wait(&mut meter, 4.5);
        assert_eq!(meter.height(), 0.0);
        wait(&mut meter, 0.5);
        assert!(meter.height() > 10.0);
    }

    #[test]
    fn it_fills_with_the_terror() {
        let mut meter = Meter::new(Kind::Terror, 100);
        assert_eq!((meter.fill, meter.width), (0.1, 1.0));
        meter.add(350);
        // Not while it slides in.
        wait(&mut meter, 0.3);
        assert_eq!(meter.fill, 0.1);
        wait(&mut meter, 0.1);
        assert!(meter.fill > 0.12 && meter.fill < 0.45, "{}", meter.fill);
        wait(&mut meter, 1.5);
        assert!((meter.fill - 0.45).abs() < 1e-3);
        meter.add(9001);
        meter.turn_into(Kind::Doom);
        wait(&mut meter, 2.0);
        assert!((meter.fill - 1.0).abs() < 1e-3);
        assert!((meter.width - 1.5).abs() < 1e-3);
        assert_eq!(Meter::new(Kind::Doom, 9001).fill, 1.0);
    }
}
