//! `MissionScreenController`: a helicopter takes the heroes to another territory
//! before its first level.

use std::f32::consts::TAU;
use std::time::Duration;

use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::prelude::*;

use crate::assets::{L1Background, L1Piece, local_assets_dir};
use crate::audio::{HeliLoopAudio, MusicPlayer, SoundBank};
use crate::extraction::ExtractionSprites;
use crate::flow::{LONGEST_STEP, MissionFail, Remains, Reveal};
use crate::heat_haze::Haze;
use crate::input::sample_input_with_bindings;
use crate::level::{BiomeTheme, CampaignState, Territory};
use crate::menu::GameScreen;
use crate::parallax::{
    DEPTH_PER_PX, Lcg, ParallaxCamera, ParallaxXOffset, VIEW_HALF_WIDTH, Z_SKY, backdrop_z,
    spawn_layer,
};
use crate::save::GameSettings;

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

/// Clears the stage for a flight that is due.
#[allow(clippy::too_many_arguments)]
pub fn take_off(
    mut commands: Commands,
    mut flight: ResMut<Flight>,
    campaign: Res<CampaignState>,
    mut screen: ResMut<GameScreen>,
    mut images: ResMut<Assets<Image>>,
    sprites: Res<ExtractionSprites>,
    mut remains: Remains,
    mut cameras: Query<(Entity, &mut Transform), With<ParallaxCamera>>,
) {
    if !std::mem::take(&mut flight.is_due) {
        return;
    }
    let Ok((camera, mut view)) = cameras.single_mut() else {
        return;
    };
    *screen = GameScreen::Flight;
    remains.clear(&mut commands);
    *view = Transform::from_translation(Vec2::ZERO.extend(view.translation.z));

    let to = campaign.territory();
    let land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
    spawn_land(&mut commands, to.theme(), &land, &mut Lcg::from_clock());
    let helicopter = Helicopter::new(to);
    commands.spawn((
        helicopter.transform(),
        helicopter,
        Visibility::Inherited,
        parts(&sprites),
    ));
    commands.spawn((
        Curtain,
        Sprite::from_color(Color::BLACK, CURTAIN),
        Transform::from_xyz(-CURTAIN.x, 0.0, 600.0),
        ChildOf(camera),
    ));
    Reveal::spawn(&mut commands, camera);
}

fn parts(sprites: &ExtractionSprites) -> impl Bundle + use<> {
    let part = |image: &Handle<Image>, size: Vec2| Sprite {
        image: image.clone(),
        rect: Some(Rect::from_corners(Vec2::ZERO, size)),
        ..default()
    };
    let rotor = Sprite {
        flip_x: true,
        ..part(&sprites.rotor, ROTOR)
    };
    children![
        (
            part(&sprites.body, Vec2::new(96.0, 64.0)),
            Transform::from_xyz(0.0, 34.0, 0.0),
        ),
        (Blades::Main, rotor, Transform::from_xyz(0.0, 41.0, 0.2)),
        (
            Blades::Tail,
            part(&sprites.tail_blade, Vec2::splat(32.0)),
            Transform::from_xyz(-34.0, 30.0, 0.25),
        ),
    ]
}

/// One of the four pictures of the rotor.
const ROTOR: Vec2 = Vec2::new(96.0, 16.0);

/// The flight itself. It ends with the start of the level.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    settings: Option<Res<GameSettings>>,
    bank: Res<SoundBank>,
    mut wind: ResMut<ParallaxXOffset>,
    mut fail: ResMut<MissionFail>,
    mut screen: ResMut<GameScreen>,
    mut helicopters: Query<(&mut Helicopter, &mut Transform)>,
    mut blades: Query<(&Blades, &mut Transform, &mut Sprite), Without<Helicopter>>,
    mut curtains: Query<&mut Transform, (With<Curtain>, Without<Helicopter>, Without<Blades>)>,
    mut engine_sinks: Query<&mut AudioSink, With<HeliLoopAudio>>,
) {
    let Ok((mut helicopter, mut place)) = helicopters.single_mut() else {
        return;
    };
    let loudness = settings.as_ref().map_or(1.0, |s| s.volume_scale());
    let sound = |clip: &Handle<AudioSource>, volume: f32| {
        let volume = Volume::Linear(volume * loudness);
        let settings = PlaybackSettings::LOOP.with_volume(volume);
        (AudioPlayer::new(clip.clone()), settings)
    };
    if helicopter.age == 0.0 {
        let start_vol = ENGINE_VOLUME * flight_engine_rolloff(helicopter.place);
        commands.spawn((sound(&bank.flight_engine, start_vol), HeliLoopAudio));
    }
    let dt = time.delta_secs().min(LONGEST_STEP);
    let before = helicopter.age;
    helicopter.advance(dt);
    let engine_vol =
        Volume::Linear(ENGINE_VOLUME * flight_engine_rolloff(helicopter.place) * loudness);
    for mut sink in &mut engine_sinks {
        sink.set_volume(engine_vol);
    }
    if (before..helicopter.age).contains(&MUSIC_AFTER) {
        let (clip, settings) = sound(&bank.music_flight, MUSIC_VOLUME);
        let settings = settings.with_start_position(MUSIC_FROM);
        commands.spawn((clip, settings, MusicPlayer));
    }
    wind.0 -= WIND * dt;
    *place = helicopter.transform();
    for (blades, mut place, mut sprite) in &mut blades {
        match blades {
            Blades::Main => {
                let frame = (helicopter.age / 0.0167) as u32 % 4;
                let corner = Vec2::new(frame as f32 * ROTOR.x, 0.0);
                sprite.rect = Some(Rect::from_corners(corner, corner + ROTOR));
            }
            Blades::Tail => {
                let turned = helicopter.age * 3000_f32.to_radians();
                place.rotation = Quat::from_rotation_z(turned % TAU);
            }
        }
    }

    let bindings = settings.map(|s| s.keys).unwrap_or_default();
    let input = sample_input_with_bindings(&keys, &mouse, pads, &bindings);
    // `InputReader.SkipPressed`.
    let is_skipped = input.fire_just_pressed
        || input.jump_button_just_pressed
        || input.special_just_pressed
        || keys.any_just_pressed([KeyCode::Escape, KeyCode::Enter])
        || pads
            .iter()
            .any(|pad| pad.just_pressed(GamepadButton::Start));
    if helicopter.swipe(is_skipped, dt) {
        fail.restart = true;
        *screen = GameScreen::Playing;
    }
    if let (Some(edge), Ok(mut curtain)) = (helicopter.black_to, curtains.single_mut()) {
        curtain.translation.x = edge - CURTAIN.x * 0.5;
    }
}

/// A loop of `ParallaxGenerator.Awake`.
struct Row {
    list: fn(&L1Background) -> &[L1Piece],
    /// Their numbers in the list, with the depths of their prefabs.
    pieces: &'static [(usize, f32)],
    /// One after another instead of any.
    in_turn: bool,
    from: f32,
    to: f32,
    /// The least step and what may come to it.
    step: (f32, f32),
    /// The same for the height.
    y: (f32, f32),
    /// `Random.Range` counts in such steps.
    grid: Option<f32>,
    /// `n % 3` of them come to a step.
    gap: f32,
}

impl Row {
    const fn new(
        list: fn(&L1Background) -> &[L1Piece],
        pieces: &'static [(usize, f32)],
        follow: f32,
        step: (f32, f32),
        y: (f32, f32),
    ) -> Self {
        Self {
            list,
            pieces,
            in_turn: false,
            from: -1024.0 / follow,
            to: 10_000.0,
            step: (step.0 * follow, step.1 * follow),
            y,
            grid: None,
            gap: 0.0,
        }
    }

    /// Those of `pieces` that stand in the row, with their places.
    fn lay(&self, rng: &mut Lcg) -> Vec<(usize, f32, Vec2)> {
        let count = self.pieces.len();
        let mut row = vec![];
        let mut x = self.from;
        let any = |rng: &mut Lcg| (rng.unit() * count as f32) as usize;
        let first = any(rng);
        while x < self.to {
            let mut some = |(least, more): (f32, f32)| match self.grid {
                Some(grid) => least + (rng.unit() * (more / grid + 1.0)).floor() * grid,
                None => least + rng.unit() * more,
            };
            x += some(self.step) + (row.len() % 3) as f32 * self.gap;
            let y = some(self.y);
            let next = match self.in_turn {
                true => (first + row.len()) % count,
                false => any(rng),
            };
            let (number, depth) = self.pieces[next];
            row.push((number, depth, Vec2::new(x, y)));
        }
        row
    }
}

const FAR: fn(&L1Background) -> &[L1Piece] = |land| &land.parallax3;
const MIDDLE: fn(&L1Background) -> &[L1Piece] = |land| &land.parallax2;
const NEAR: fn(&L1Background) -> &[L1Piece] = |land| &land.parallax1;
const LEAVES: fn(&L1Background) -> &[L1Piece] = |land| &land.foliage_background;

static JUNGLE: [Row; 3] = [
    Row::new(
        FAR,
        &[(0, 75.0), (1, 74.0), (2, 74.0)],
        0.64,
        (256.0, 128.0),
        (-75.0, 50.0),
    ),
    Row::new(
        NEAR,
        &[(0, 50.0), (1, 51.0), (2, 50.0)],
        0.3,
        (256.0, 128.0),
        (-50.0, 50.0),
    ),
    Row::new(
        LEAVES,
        &[(0, 46.0), (1, 46.1), (2, 46.2)],
        0.2,
        (384.0, 128.0),
        (-170.0, 50.0),
    ),
];

static BURNING_JUNGLE: [Row; 6] = [
    Row::new(
        FAR,
        &[(0, 75.0), (1, 74.0), (2, 74.0)],
        0.64,
        (256.0, 128.0),
        (0.0, 90.0),
    ),
    Row::new(
        MIDDLE,
        &[(0, 55.0), (1, 55.0)],
        0.4,
        (512.0, 128.0),
        (0.0, 50.0),
    ),
    Row::new(
        NEAR,
        &[(0, 50.0), (1, 51.0), (2, 50.0)],
        0.3,
        (256.0, 64.0),
        (-50.0, 50.0),
    ),
    Row::new(
        NEAR,
        &[(3, 50.0), (4, 50.0), (5, 50.0)],
        0.3,
        (512.0, 512.0),
        (50.0, 50.0),
    ),
    Row::new(
        LEAVES,
        &[(3, 46.2), (4, 46.2), (5, 46.2)],
        0.2,
        (384.0, 128.0),
        (-220.0, 50.0),
    ),
    Row {
        gap: 600.0 * 0.2,
        ..Row::new(
            LEAVES,
            &[(6, 48.0), (7, 48.0)],
            0.2,
            (768.0, 128.0),
            (-120.0, 50.0),
        )
    },
];

static FOREST: [Row; 4] = [
    Row {
        to: 2048.0,
        ..Row::new(
            FAR,
            &[(0, 75.0), (1, 75.0)],
            0.64,
            (768.0, 256.0),
            (-75.0, 50.0),
        )
    },
    Row {
        to: 2048.0,
        ..Row::new(
            MIDDLE,
            &[(0, 55.0), (1, 55.0), (2, 55.0), (3, 55.0), (4, 55.0)],
            0.3,
            (384.0, 128.0),
            (-120.0, 50.0),
        )
    },
    Row {
        to: 2048.0,
        ..Row::new(
            NEAR,
            &[(0, 51.0), (1, 51.0), (2, 51.0)],
            0.2,
            (580.0, 128.0),
            (-200.0, 50.0),
        )
    },
    Row {
        to: 2048.0,
        ..Row::new(
            NEAR,
            &[(3, 53.0), (4, 53.0)],
            1.0,
            (128.0, 256.0),
            (-80.0, 50.0),
        )
    },
];

static HELL: [Row; 6] = [
    Row::new(
        FAR,
        &[(0, 76.0), (1, 76.0), (2, 77.0)],
        0.7,
        (1024.0, 256.0),
        (-75.0, 50.0),
    ),
    Row {
        in_turn: true,
        ..Row::new(
            FAR,
            &[
                (4, 77.0),
                (5, 75.0),
                (6, 75.0),
                (7, 75.0),
                (8, 75.0),
                (9, 75.0),
                (10, 75.0),
            ],
            0.7,
            (400.0, 256.0),
            (-110.0, 50.0),
        )
    },
    Row::new(
        NEAR,
        &[(5, 50.0), (1, 51.0), (2, 51.0), (6, 51.0), (4, 50.8)],
        0.28,
        (512.0, 128.0),
        (-50.0, 50.0),
    ),
    Row::new(
        MIDDLE,
        &[(0, 56.0), (1, 56.0), (2, 56.0)],
        0.45,
        (512.0, 128.0),
        (-150.0, 80.0),
    ),
    Row {
        in_turn: true,
        ..Row::new(
            MIDDLE,
            &[
                (3, 56.0),
                (4, 56.0),
                (5, 56.0),
                (6, 56.0),
                (7, 56.0),
                (8, 56.0),
                (9, 56.0),
            ],
            0.45,
            (1024.0, 1024.0),
            (-100.0, 50.0),
        )
    },
    Row::new(
        LEAVES,
        &[(3, 46.0), (6, 46.0)],
        0.2,
        (300.0, 128.0),
        (-150.0, 20.0),
    ),
];

static CITY: [Row; 2] = [
    Row {
        from: -512.0 / 0.55,
        to: 2048.0,
        ..Row::new(FAR, &[(1, 55.0)], 0.55, (1024.0, 1024.0), (-256.0, 128.0))
    },
    Row {
        from: -512.0 / 0.2,
        to: 2048.0,
        grid: Some(16.0),
        ..Row::new(
            NEAR,
            &[
                (0, 50.0),
                (1, 50.0),
                (2, 50.0),
                (3, 47.0),
                (4, 50.0),
                (5, 47.0),
                (6, 52.0),
                (7, 52.0),
                (8, 52.0),
                (9, 52.0),
            ],
            1.0,
            (96.0, 32.0),
            (-288.0, 32.0),
        )
    },
];

static DESERT: [Row; 4] = [
    Row::new(
        FAR,
        &[(0, 75.0), (1, 75.0), (2, 75.0)],
        0.6,
        (768.0, 256.0),
        (45.0, 50.0),
    ),
    Row::new(
        NEAR,
        &[(0, 50.0), (1, 50.0), (2, 50.0), (3, 50.0), (4, 50.0)],
        0.3,
        (512.0, 128.0),
        (-130.0, 50.0),
    ),
    Row::new(
        MIDDLE,
        &[(0, 60.0), (1, 60.0), (2, 60.0)],
        0.4,
        (256.0, 128.0),
        (-100.0, 80.0),
    ),
    Row {
        in_turn: true,
        ..Row::new(
            LEAVES,
            &[
                (10, 45.0),
                (11, 45.0),
                (12, 45.0),
                (13, 45.0),
                (14, 45.0),
                (15, 45.0),
                (16, 45.0),
                (17, 45.0),
                (18, 45.0),
                (19, 45.0),
            ],
            0.2,
            (300.0, 128.0),
            (-150.0, 20.0),
        )
    },
];

static AMERICA: [Row; 2] = [
    Row {
        from: -512.0 / 0.55,
        to: 2048.0,
        ..Row::new(
            MIDDLE,
            &[(0, 55.0), (1, 55.0)],
            0.55,
            (128.0, 128.0),
            (-460.0, 100.0),
        )
    },
    Row {
        from: -512.0 / 0.2,
        to: 2048.0,
        grid: Some(16.0),
        ..Row::new(
            NEAR,
            &[(0, 50.0), (1, 50.0), (2, 50.0)],
            1.0,
            (112.0, 64.0),
            (-300.0, 32.0),
        )
    },
];

/// Its rows and the depths of its clouds.
fn land_of(theme: BiomeTheme) -> (&'static [Row], &'static [f32]) {
    match theme {
        BiomeTheme::Jungle => (&JUNGLE, &[87.0, 88.0, 90.0]),
        BiomeTheme::Desert => (&DESERT, &[87.0, 88.0, 90.0]),
        BiomeTheme::BurningJungle => (&BURNING_JUNGLE, &[56.0, 57.0]),
        BiomeTheme::Forest => (&FOREST, &[87.0, 88.0, 90.0]),
        BiomeTheme::Hell => (&HELL, &[88.0, 90.0]),
        BiomeTheme::City => (&CITY, &[80.0, 81.0, 82.0, 83.0, 84.0]),
        BiomeTheme::America => (&AMERICA, &[80.0, 81.0, 82.0, 83.0, 84.0]),
    }
}

/// The backdrops of `ThemeHolder` as `ParallaxGenerator` puts them.
fn spawn_land(commands: &mut Commands, theme: BiomeTheme, land: &L1Background, rng: &mut Lcg) {
    let (rows, clouds) = land_of(theme);
    let mut count = 0;
    let mut spawn = |piece: Option<&L1Piece>, depth: f32, at: Vec2| {
        if let Some(piece) = piece {
            // In a level they stand at 5.
            let z = backdrop_z(5.0 + depth + at.y * DEPTH_PER_PX);
            spawn_layer(commands, piece, at, z, Vec2::ZERO, &mut count);
        }
    };
    for round in 0..15 {
        for (i, depth) in clouds.iter().enumerate() {
            let n = (i + 1) as f32;
            let x = -1000.0 + round as f32 * 1024.0 + rng.unit() * 768.0;
            let y = 25.0 + n * n * 20.0 + n * 60.0 + rng.unit() * (34.0 + n * 100.0);
            spawn(land.parallax_clouds.get(i), *depth, Vec2::new(x, y));
        }
    }
    for row in rows {
        for (number, depth, at) in row.lay(rng) {
            spawn((row.list)(land).get(number), depth, at);
        }
    }
    match theme {
        BiomeTheme::City => {
            let x = -384.0 * rng.unit();
            for x in [x, x + 768.0] {
                let y = -256.0 + 50.0 * rng.unit();
                spawn(land.parallax3.first(), 60.0, Vec2::new(x, y));
            }
        }
        BiomeTheme::America => {
            let x = -384.0 * rng.unit();
            for x in [x, x + 768.0] {
                let y = -80.0 + 50.0 * rng.unit();
                spawn(land.parallax3.first(), 60.0, Vec2::new(x, y));
            }
        }
        // The only thing of the scene itself that comes into the picture.
        BiomeTheme::Jungle => spawn(land.parallax3.get(1), 74.0, Vec2::new(-468.0, -34.0)),
        _ => {}
    }
    if let Some(sky) = &land.sky {
        let at = Vec2::new(0.0, 88.17);
        spawn_layer(commands, sky, at, Z_SKY, Vec2::ZERO, &mut 0);
    }
    if theme == BiomeTheme::BurningJungle {
        for x in [-319.4, 122.55] {
            let half = Vec2::new(222.1, 194.5) * CLOSER;
            commands.spawn((
                Haze::new(half.x, half.y, 0.01, 0.6667),
                Transform::from_xyz(x * CLOSER, -37.8 * CLOSER, 0.0),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::MusicState;
    use crate::audio::tests::silent_bank;
    use crate::extraction::{ExtractionPhase, ExtractionState};
    use crate::flow::reveal;
    use crate::level::{CAMPAIGN_MISSIONS, LevelMeta};
    use crate::parallax::update_parallax_layers;
    use crate::vfx::DistortionWaves;
    use crate::weather::Weather;

    const FRAME: f32 = 1.0 / 60.0;

    fn mission(id: &str) -> usize {
        CAMPAIGN_MISSIONS.iter().position(|m| m.id == id).unwrap()
    }

    /// On the way to a mission, after its level was asked for.
    fn flight_to(id: &str) -> App {
        let mut images = Assets::<Image>::default();
        let sprites = ExtractionSprites::load(&local_assets_dir(), &mut images);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<ExtractionState>()
            .init_resource::<MusicState>()
            .init_resource::<ParallaxXOffset>()
            .init_resource::<DistortionWaves>()
            .insert_resource(Flight { is_due: true })
            .insert_resource(CampaignState { index: mission(id) })
            .insert_resource(GameScreen::Playing)
            .insert_resource(MissionFail {
                restart: true,
                ..default()
            })
            .insert_resource(Weather::new(
                BiomeTheme::Hell,
                &LevelMeta {
                    ambience: 11,
                    ..default()
                },
            ))
            .insert_resource(images)
            .insert_resource(sprites)
            .insert_resource(silent_bank())
            .add_systems(
                Update,
                (
                    take_off,
                    reveal,
                    (fly, update_parallax_layers).chain().run_if(is_flying),
                )
                    .chain(),
            );
        let world = app.world_mut();
        world.spawn((ParallaxCamera, Transform::from_xyz(700.0, 300.0, 5.0)));
        app
    }

    fn frames(app: &mut App, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as u32 {
            let step = Duration::from_secs_f32(FRAME);
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
        }
    }

    fn helicopter(app: &mut App) -> (Vec2, f32) {
        let mut helicopters = app.world_mut().query::<&Helicopter>();
        let helicopter = helicopters.single(app.world()).unwrap();
        (helicopter.place, helicopter.tilt)
    }

    fn starts_level(app: &App) -> bool {
        let is_asked = app.world().resource::<MissionFail>().restart;
        is_asked && *app.world().resource::<GameScreen>() == GameScreen::Playing
    }

    /// Seconds until the level starts.
    fn duration(app: &mut App) -> f32 {
        let mut seconds = 0.0;
        loop {
            frames(app, FRAME);
            seconds += FRAME;
            if starts_level(app) {
                return seconds;
            }
            assert!(seconds < 20.0);
        }
    }

    #[test]
    fn a_flight_takes_the_place_of_the_level() {
        let mut app = flight_to("level1a");
        let soldier = app.world_mut().spawn(Transform::default()).id();
        let song = app.world_mut().spawn(MusicPlayer).id();
        // What is left of the last level.
        let world = app.world_mut();
        world.resource_mut::<ExtractionState>().phase = ExtractionPhase::Won;
        let mut waves = world.resource_mut::<DistortionWaves>();
        waves.spawn_noisy_wobble(Vec2::ZERO);
        frames(&mut app, FRAME);
        let world = app.world_mut();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Flight);
        assert!(!world.resource::<MissionFail>().restart);
        assert!(!world.resource::<Flight>().is_due);
        assert_eq!(world.resource::<Weather>().ambience, None);
        assert!(world.get_entity(soldier).is_err() && world.get_entity(song).is_err());
        let mut views = world.query_filtered::<&Transform, With<ParallaxCamera>>();
        let view = views.single(world).unwrap().translation;
        assert_eq!(view, Vec3::new(0.0, 0.0, 5.0));
        let phase = world.resource::<ExtractionState>().phase;
        assert_eq!(phase, ExtractionPhase::Inactive);
        assert!(world.resource::<DistortionWaves>().waves.is_empty());
        let mut covers = world.query::<&Reveal>();
        assert_eq!(covers.iter(world).count(), 1);

        // The start of the level follows, and not another flight.
        duration(&mut app);
        frames(&mut app, FRAME);
        assert!(starts_level(&app));
    }

    #[test]
    fn he_waits_in_the_air_and_leaves_to_the_right() {
        let mut app = flight_to("level1a");
        frames(&mut app, FRAME);
        let (corner, _) = helicopter(&mut app);
        assert!(corner.distance(START) < 5.0, "{corner}");
        frames(&mut app, 0.4);
        assert!(helicopter(&mut app).1 < -2.0, "leans forward");
        frames(&mut app, 2.5);
        let (place, tilt) = helicopter(&mut app);
        assert!(place.distance(REST) < 5.0, "{place}");
        assert!(tilt.abs() < 0.5, "{tilt}");
        frames(&mut app, 1.0);
        let (place, tilt) = helicopter(&mut app);
        assert!(place.x > 0.0 && tilt < -8.0, "{place} {tilt}");
        assert!(!starts_level(&app));
    }

    #[test]
    fn the_flight_to_hell_is_the_longest() {
        let city = duration(&mut flight_to("level_city1"));
        assert!((4.7..5.2).contains(&city), "{city}");
        let hell = duration(&mut flight_to("level_hell1"));
        assert!((hell - city - 4.0).abs() < 0.1, "{hell}");
    }

    #[test]
    fn a_key_ends_the_flight_but_not_its_first_moment() {
        for (key, ends) in [
            (KeyCode::Escape, true),
            (KeyCode::KeyZ, true),
            (KeyCode::ArrowLeft, false),
        ] {
            let mut app = flight_to("level1a");
            let press = |app: &mut App| {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.press(key);
                frames(app, FRAME);
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.reset_all();
            };
            frames(&mut app, 0.2);
            press(&mut app);
            frames(&mut app, 0.6);
            assert!(!starts_level(&app));
            press(&mut app);
            frames(&mut app, 0.6);
            assert_eq!(starts_level(&app), ends, "{key:?}");
        }
    }

    #[test]
    fn the_black_comes_from_the_left_and_covers_all() {
        let mut app = flight_to("level1a");
        let black = |app: &mut App| {
            let mut curtains = app
                .world_mut()
                .query_filtered::<(&Transform, &Sprite), With<Curtain>>();
            let (place, sprite) = curtains.single(app.world()).unwrap();
            let half = sprite.custom_size.unwrap().x * 0.5;
            (place.translation.x - half, place.translation.x + half)
        };
        frames(&mut app, 4.0);
        assert!(black(&mut app).1 < -VIEW_HALF_WIDTH);
        let mut edges = vec![];
        while !starts_level(&app) {
            assert!(edges.len() < 120);
            frames(&mut app, FRAME);
            edges.push(black(&mut app).1);
        }
        assert!(edges.is_sorted());
        assert!(edges.iter().any(|edge| edge.abs() < 20.0));
        let (left, right) = black(&mut app);
        assert!(left < -VIEW_HALF_WIDTH && right > VIEW_HALF_WIDTH);
    }

    #[test]
    fn the_engine_is_heard_at_once_and_the_music_a_little_later() {
        let mut app = flight_to("level1a");
        for clip in ["flight_engine", "music_flight"] {
            let file = local_assets_dir().join(format!("audio/{clip}.wav"));
            assert!(file.exists(), "{clip}");
        }
        let sounds = |app: &mut App| {
            let world = app.world_mut();
            let mut engines = world.query_filtered::<&PlaybackSettings, With<HeliLoopAudio>>();
            let engines = engines.iter(world).count();
            let mut songs = world.query_filtered::<&PlaybackSettings, With<MusicPlayer>>();
            let songs = songs.iter(world).map(|song| song.start_position);
            (engines, songs.collect::<Vec<_>>())
        };
        frames(&mut app, 0.5);
        assert_eq!(sounds(&mut app), (1, vec![]));
        frames(&mut app, 0.2);
        let song = Some(Duration::from_millis(35_550));
        assert_eq!(sounds(&mut app), (1, vec![song]));
        frames(&mut app, 1.0);
        assert_eq!(sounds(&mut app), (1, vec![song]));
    }

    #[test]
    fn the_rotor_and_the_tail_turn() {
        let mut app = flight_to("level1a");
        let looks = |app: &mut App| {
            let mut blades = app.world_mut().query::<(&Blades, &Transform, &Sprite)>();
            let mut looks = (0.0, Vec2::ZERO);
            for (blades, place, sprite) in blades.iter(app.world()) {
                match blades {
                    Blades::Tail => looks.0 = place.rotation.to_euler(EulerRot::ZYX).0,
                    Blades::Main => looks.1 = sprite.rect.unwrap().min,
                }
            }
            looks
        };
        frames(&mut app, FRAME);
        let mut seen = vec![];
        for _ in 0..8 {
            let old = looks(&mut app);
            frames(&mut app, FRAME);
            let new = looks(&mut app);
            assert!((new.0 - old.0).abs() > 0.5);
            seen.push(new.1.x);
        }
        seen.sort_by(f32::total_cmp);
        seen.dedup();
        assert_eq!(seen, [0.0, 96.0, 192.0, 288.0]);
    }

    fn rows(theme: BiomeTheme) -> &'static [Row] {
        land_of(theme).0
    }

    #[test]
    fn the_rows_use_the_pictures_of_their_land() {
        let mut images = Assets::<Image>::default();
        for mission in CAMPAIGN_MISSIONS {
            let to = mission.territory;
            let land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
            let (rows, clouds) = land_of(to.theme());
            assert!(land.sky.is_some(), "{to:?}");
            assert_eq!(land.parallax_clouds.len(), clouds.len(), "{to:?}");
            for (i, row) in rows.iter().enumerate() {
                let count = (row.list)(&land).len();
                let known = row.pieces.iter().all(|&(number, _)| number < count);
                assert!(known, "{to:?} {i}");
            }
        }
    }

    #[test]
    fn a_row_keeps_its_distances() {
        let mut rng = Lcg(7);
        let row = rows(BiomeTheme::Jungle)[1].lay(&mut rng);
        assert!(row[0].2.x > -1024.0 / 0.3 && row.last().unwrap().2.x >= 10_000.0);
        for pair in row.windows(2) {
            let step = pair[1].2.x - pair[0].2.x;
            assert!((76.7..115.3).contains(&step), "{step}");
        }
        assert!(row.iter().all(|(.., at)| (-50.0..0.0).contains(&at.y)));
        let numbers = |n| row.iter().filter(|(number, ..)| *number == n).count();
        assert!((0..3).all(|n| numbers(n) > row.len() / 6));

        // The houses of a city stand on a grid.
        let row = rows(BiomeTheme::City)[1].lay(&mut rng);
        for pair in row.windows(2) {
            let step = pair[1].2.x - pair[0].2.x;
            assert!([96.0, 112.0, 128.0].contains(&step), "{step}");
        }
        let on_grid = |y: f32| [-288.0, -272.0, -256.0].contains(&y);
        assert!(row.iter().all(|(.., at)| on_grid(at.y)));

        // The ruins of Hell come in turn.
        let row = rows(BiomeTheme::Hell)[1].lay(&mut rng);
        for pair in row.windows(2) {
            assert_eq!((pair[1].0 - 4), (pair[0].0 - 4 + 1) % 7);
        }

        // Every third step in the burning jungle is as long as three.
        let row = rows(BiomeTheme::BurningJungle)[5].lay(&mut rng);
        for (i, pair) in row.windows(2).enumerate() {
            let step = pair[1].2.x - pair[0].2.x;
            let least = 153.6 + ((i + 1) % 3) as f32 * 120.0;
            assert!((least - 0.1..least + 25.7).contains(&step), "{i} {step}");
        }
    }

    #[test]
    fn the_land_never_ends_during_a_flight() {
        for (id, near) in [("level1a", 4), ("level_hell1", 4), ("level_turrets", 2)] {
            let mut app = flight_to(id);
            frames(&mut app, FRAME);
            let mut before = None;
            while !starts_level(&app) {
                assert!(before.is_none_or(|wind| wind > -200.0));
                frames(&mut app, 0.5);
                let world = app.world_mut();
                let mut pieces = world.query::<(&crate::parallax::ParallaxLayer, &Transform)>();
                let low = pieces.iter(world).filter(|(layer, place)| {
                    layer.factor.x < 0.35 && place.translation.x.abs() < VIEW_HALF_WIDTH
                });
                let count = low.count();
                assert!(count >= near, "{id}: {count}");
                let wind = world.resource::<ParallaxXOffset>().0;
                assert!(before.is_none_or(|old| wind < old));
                before = Some(wind);
            }
        }
    }

    #[test]
    fn hell_is_overcast_on_the_way_to_it() {
        let root = local_assets_dir();
        let mut images = Assets::<Image>::default();
        let land = L1Background::load_for_flight(&root, Territory::America, &mut images);
        let file = root.join("weather/hell/overcast/sky_0.rgba");
        let (_, _, pixels) = crate::assets::read_rgba_file(&file).unwrap();
        let sky = images.get(&land.sky.unwrap().image).unwrap();
        assert_eq!(sky.data.as_ref(), Some(&pixels));
    }

    #[test]
    fn the_far_city_stands_low_behind_the_near_one() {
        let mut images = Assets::<Image>::default();
        let to = Territory::HongKong;
        let mut land = L1Background::load_for_flight(&local_assets_dir(), to, &mut images);
        let far = land.parallax3.remove(0);
        // Only the far city is left.
        (land.parallax1, land.parallax2) = default();
        land.parallax_clouds.clear();
        land.parallax3 = vec![far];
        land.sky = None;
        let mut world = World::new();
        spawn_land(&mut world.commands(), to.theme(), &land, &mut Lcg(7));
        world.flush();
        let mut layers = world.query::<&crate::parallax::ParallaxLayer>();
        let mut places: Vec<Vec2> = layers.iter(&world).map(|layer| layer.base).collect();
        places.sort_by(|a, b| a.x.total_cmp(&b.x));
        let [left, right] = places[..] else {
            panic!("{places:?}");
        };
        assert!((-384.0..=0.0).contains(&left.x) && right.x - left.x == 768.0);
        assert!(
            [left, right]
                .iter()
                .all(|at| (-256.0..=-206.0).contains(&at.y))
        );
    }

    #[test]
    fn desert_and_america_flights_use_their_own_parallax_layouts() {
        assert_eq!(Territory::MuscleTemple4.theme(), BiomeTheme::Desert);
        assert_eq!(Territory::CovertMacBrover.sky(), crate::weather::Sky::Night);
        for id in ["level_temple4_dig", "level_whitehouse"] {
            let mut app = flight_to(id);
            frames(&mut app, 0.5);
            let world = app.world_mut();
            let count = world
                .query::<&crate::parallax::ParallaxLayer>()
                .iter(world)
                .count();
            assert!(
                count >= 20,
                "{id}: expected populated flight layers, got {count}"
            );
        }
    }

    #[test]
    fn flight_engine_rolloff_fades_with_distance_from_listener() {
        let at_start = flight_engine_rolloff(START);
        let at_rest = flight_engine_rolloff(REST);
        let far_right = flight_engine_rolloff(Vec2::new(360.0, 0.0));
        assert!(at_rest > 0.95 && at_rest <= 1.0, "rest={at_rest}");
        assert!(at_start > 0.0 && at_start < at_rest, "start={at_start}");
        assert_eq!(far_right, 0.0, "far_right={far_right}");
    }
}
