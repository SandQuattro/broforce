//! `RainHolder`: the rain of the weather, one veil of drops in front of the
//! world and one behind it. Built on [`platformer_core::rain`].

use bevy::prelude::*;
use platformer_core::rain::{RainShower as Shower, RainVeil, sync_rain_showers};

use crate::hanging::cell_of;
use crate::level::BiomeTheme;
use crate::parallax::{ParallaxCamera, Z_FOLIAGE_BG};
use crate::terrain::TerrainGrid;
use crate::weather::{Sky, Weather};

/// Behind the bullets and in front of the world.
const Z_FRONT: f32 = -85.4;
/// Between the backdrops and the clumps of trees.
const Z_BEHIND: f32 = Z_FOLIAGE_BG - 5.0;
/// `RainHolder` from the middle of the picture.
const HOLDER: Vec2 = Vec2::new(-94.0, 200.0);
/// `m_Ellipsoid`, half of the width of a veil.
const HALF_WIDTH: f32 = 400.0;
/// `rndVelocity`.
const UNEVEN: f32 = 90.0;
/// `maxEnergy`: seconds that a drop falls.
const LIFE: f32 = 2.0;

const NEAR_ALPHAS: [f32; 5] = [162.0, 124.0, 86.0, 54.0, 22.0];
const FAR_ALPHAS: [f32; 5] = [214.0, 160.0, 114.0, 64.0, 30.0];

static FRONT: RainVeil = RainVeil {
    z: Z_FRONT,
    x_offset: 0.0,
    emitter_offset: HOLDER,
    half_width: HALF_WIDTH,
    velocity: Vec2::new(50.0, -250.0),
    random_vy: UNEVEN,
    force: Vec2::new(120.0, -600.0),
    life: LIFE,
    rate: 650.0,
    stretch: 0.015,
    damping: 1.0,
    bounce: 0.1,
    hit_life_loss: 0.5,
    color: [123, 155, 178],
    alphas: NEAR_ALPHAS,
    cover: 0.47,
};
static BLUE: RainVeil = RainVeil {
    z: Z_BEHIND,
    damping: 0.1,
    color: [65, 88, 114],
    alphas: FAR_ALPHAS,
    ..FRONT
};
static STORM_FRONT: RainVeil = RainVeil {
    x_offset: 120.0,
    velocity: Vec2::new(-80.0, -200.0),
    force: Vec2::new(-200.0, -500.0),
    rate: 400.0,
    stretch: 0.02,
    color: [65, 114, 108],
    ..FRONT
};
static STORM_DARK: RainVeil = RainVeil {
    z: Z_BEHIND,
    damping: 0.1,
    color: [10, 13, 12],
    alphas: FAR_ALPHAS,
    cover: 1.0,
    ..STORM_FRONT
};
static RED: RainVeil = RainVeil {
    force: Vec2::new(160.0, -600.0),
    rate: 200.0,
    damping: 0.1,
    bounce: 0.2,
    hit_life_loss: 0.4,
    color: [182, 0, 0],
    alphas: [239.0, 202.0, 160.0, 128.0, 30.0],
    cover: 1.0,
    ..FRONT
};
static RED_DARK: RainVeil = RainVeil {
    z: Z_BEHIND,
    x_offset: 120.0,
    velocity: Vec2::new(40.0, -200.0),
    force: Vec2::new(140.0, -500.0),
    rate: 200.0,
    stretch: 0.02,
    damping: 0.1,
    hit_life_loss: 1.0,
    color: [214, 57, 40],
    alphas: FAR_ALPHAS,
    cover: 1.0,
    ..FRONT
};

/// `WeatherController.SwitchWeather`: the veils of a sky.
fn veils(theme: BiomeTheme, sky: Option<Sky>) -> Vec<&'static RainVeil> {
    match (theme, sky) {
        (BiomeTheme::Hell, _) => vec![&RED, &RED_DARK],
        (BiomeTheme::Forest, Some(Sky::Night)) => vec![&STORM_FRONT, &STORM_DARK],
        (_, Some(Sky::Burning)) => vec![&FRONT],
        // No other level has a night.
        _ => vec![&FRONT, &BLUE],
    }
}

/// Moves the drops of every veil and starts those that the weather asks for.
#[allow(clippy::too_many_arguments)]
pub fn fall_rain(
    mut commands: Commands,
    time: Res<Time>,
    weather: Res<Weather>,
    grid: Res<TerrainGrid>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    camera: Query<&Transform, With<ParallaxCamera>>,
    mut showers: Query<(Entity, &mut Shower, &Mesh2d, &mut Visibility)>,
) {
    let Ok(camera) = camera.single() else {
        return;
    };
    let camera = camera.translation.truncate();
    let amount = weather.rain_amount();
    let active = if amount > 0.0 {
        veils(weather.theme, weather.sky)
    } else {
        Vec::new()
    };
    sync_rain_showers(
        &mut commands,
        time.delta_secs(),
        amount,
        camera,
        &active,
        |p| (cell_of(p.x), cell_of(p.y)),
        |col, row| grid.is_solid(col, row),
        &mut meshes,
        &mut materials,
        &mut showers,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LevelData, LevelMeta};
    use crate::parallax::TILE;
    use platformer_core::rain::RainDrop;
    use std::time::Duration;

    const STEP: f32 = 1.0 / 60.0;

    /// Sky above a floor of solid earth in the lowest row.
    fn field() -> TerrainGrid {
        let mut cells = vec![vec![0; 100]; 40];
        cells[0].fill(2);
        TerrainGrid::from_level(&LevelData {
            width: 100,
            height: 40,
            spawn_tile: (5, 1),
            meta: LevelMeta::default(),
            fg_lines: vec![],
            bg_lines: vec![],
            raw_back: vec![vec![0; 100]; 40],
            raw_terrain: cells,
            doodads: vec![],
            triggers: vec![],
            ..default()
        })
    }

    #[test]
    fn every_sky_has_its_rain() {
        use BiomeTheme::*;
        for (theme, sky, wanted) in [
            (Jungle, None, vec![&FRONT, &BLUE]),
            (Forest, Some(Sky::Day), vec![&FRONT, &BLUE]),
            (Forest, Some(Sky::Overcast), vec![&FRONT, &BLUE]),
            (Forest, Some(Sky::Night), vec![&STORM_FRONT, &STORM_DARK]),
            (BurningJungle, Some(Sky::Burning), vec![&FRONT]),
            (Hell, Some(Sky::Night), vec![&RED, &RED_DARK]),
            (Hell, Some(Sky::Overcast), vec![&RED, &RED_DARK]),
        ] {
            let veils = veils(theme, sky);
            let same = veils.iter().zip(&wanted).all(|(a, b)| std::ptr::eq(*a, *b));
            assert!(veils.len() == wanted.len() && same, "{theme:?} {sky:?}");
        }
    }

    #[test]
    fn a_drop_bounces_off_the_ground_and_ends() {
        let grid = field();
        let mut shower = Shower::new(&FRONT);
        shower.due = 0.0;
        shower.drops.push(RainDrop {
            pos: Vec2::new(800.0, 60.0),
            velocity: Vec2::new(50.0, -250.0),
            life: 1.0,
        });
        let mut rose = false;
        for _ in 0..60 {
            shower.step_with(
                STEP,
                0.0,
                Vec2::ZERO,
                |p| (cell_of(p.x), cell_of(p.y)),
                |col, row| grid.is_solid(col, row),
            );
            for drop in &shower.drops {
                assert!(drop.pos.y >= TILE * 0.5, "{drop:?} is in the ground");
                rose |= drop.velocity.y > 0.0;
            }
        }
        assert!(rose);
        assert!(shower.drops.is_empty(), "the ground takes half a second");
    }

    fn app(weather: Weather) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .insert_resource(field())
            .insert_resource(weather)
            .add_systems(Update, fall_rain);
        let view = Transform::from_xyz(800.0, 140.0, 0.0);
        app.world_mut().spawn((ParallaxCamera, view));
        app
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds / STEP) as usize {
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(Duration::from_secs_f32(STEP));
            app.world_mut().resource_mut::<Weather>().advance(STEP);
            app.update();
        }
    }

    #[test]
    fn a_drizzle_comes_to_the_forest_and_goes() {
        let meta = LevelMeta {
            weather: 6,
            ..default()
        };
        let mut app = app(Weather::new(BiomeTheme::Forest, &meta));
        let mut showers = app.world_mut().query::<(&Shower, &Transform)>();
        run(&mut app, 1.0);
        assert_eq!(showers.iter(app.world()).count(), 0);

        app.world_mut().resource_mut::<Weather>().change(1, 3, 0);
        run(&mut app, 5.0);
        let mut depths = vec![];
        for (shower, place) in showers.iter(app.world()) {
            depths.push(place.translation.z);
            // 0.15 of 650 in a second, and each falls for a second or two.
            let drops = shower.drops.len();
            assert!((60..200).contains(&drops), "{drops}");
            for drop in &shower.drops {
                assert!((TILE * 0.5..=340.0).contains(&drop.pos.y), "{drop:?}");
            }
        }
        depths.sort_by(f32::total_cmp);
        assert_eq!(depths, [Z_BEHIND, Z_FRONT]);

        app.world_mut().resource_mut::<Weather>().change(1, 4, 0);
        run(&mut app, 4.5);
        assert_eq!(showers.iter(app.world()).count(), 0);
    }
}
