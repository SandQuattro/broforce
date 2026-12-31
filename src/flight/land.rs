use bevy::prelude::*;

use crate::assets::{L1Background, L1Piece};
use crate::heat_haze::Haze;
use crate::level::BiomeTheme;
use crate::parallax::{DEPTH_PER_PX, Lcg, Z_SKY, backdrop_z, spawn_layer};

use super::CLOSER;

/// A loop of `ParallaxGenerator.Awake`.
pub(super) struct Row {
    pub(super) list: fn(&L1Background) -> &[L1Piece],
    /// Their numbers in the list, with the depths of their prefabs.
    pub(super) pieces: &'static [(usize, f32)],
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
    pub(super) fn lay(&self, rng: &mut Lcg) -> Vec<(usize, f32, Vec2)> {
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
pub(super) fn land_of(theme: BiomeTheme) -> (&'static [Row], &'static [f32]) {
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
pub(super) fn spawn_land(
    commands: &mut Commands,
    theme: BiomeTheme,
    land: &L1Background,
    rng: &mut Lcg,
) {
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
