//! `RainHolder`: the rain of the weather, one veil of drops in front of the
//! world and one behind it.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use crate::hanging::{cell_of, chance};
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

/// A `ParticleEmitter` with its animator, renderer, and collider.
struct Veil {
    z: f32,
    x: f32,
    velocity: Vec2,
    force: Vec2,
    /// `rainEmission`: drops in a second of heavy rain.
    rate: f32,
    /// `m_VelocityScale`: length of a drop for its speed.
    stretch: f32,
    /// Share of the speed that is left after a second.
    damping: f32,
    bounce: f32,
    /// Seconds of its life that a drop loses at the ground.
    loss: f32,
    color: [u8; 3],
    /// `colorAnimation` over the life of a drop.
    alphas: [f32; 5],
    /// Alpha of the material.
    cover: f32,
}

const NEAR_ALPHAS: [f32; 5] = [162.0, 124.0, 86.0, 54.0, 22.0];
const FAR_ALPHAS: [f32; 5] = [214.0, 160.0, 114.0, 64.0, 30.0];

static FRONT: Veil = Veil {
    z: Z_FRONT,
    x: 0.0,
    velocity: Vec2::new(50.0, -250.0),
    force: Vec2::new(120.0, -600.0),
    rate: 650.0,
    stretch: 0.015,
    damping: 1.0,
    bounce: 0.1,
    loss: 0.5,
    color: [123, 155, 178],
    alphas: NEAR_ALPHAS,
    cover: 0.47,
};
static BLUE: Veil = Veil {
    z: Z_BEHIND,
    damping: 0.1,
    color: [65, 88, 114],
    alphas: FAR_ALPHAS,
    ..FRONT
};
static STORM_FRONT: Veil = Veil {
    x: 120.0,
    velocity: Vec2::new(-80.0, -200.0),
    force: Vec2::new(-200.0, -500.0),
    rate: 400.0,
    stretch: 0.02,
    color: [65, 114, 108],
    ..FRONT
};
static STORM_DARK: Veil = Veil {
    z: Z_BEHIND,
    damping: 0.1,
    color: [10, 13, 12],
    alphas: FAR_ALPHAS,
    cover: 1.0,
    ..STORM_FRONT
};
static RED: Veil = Veil {
    force: Vec2::new(160.0, -600.0),
    rate: 200.0,
    damping: 0.1,
    bounce: 0.2,
    loss: 0.4,
    color: [182, 0, 0],
    alphas: [239.0, 202.0, 160.0, 128.0, 30.0],
    cover: 1.0,
    ..FRONT
};
static RED_DARK: Veil = Veil {
    z: Z_BEHIND,
    x: 120.0,
    velocity: Vec2::new(40.0, -200.0),
    force: Vec2::new(140.0, -500.0),
    rate: 200.0,
    stretch: 0.02,
    damping: 0.1,
    loss: 1.0,
    color: [214, 57, 40],
    alphas: FAR_ALPHAS,
    cover: 1.0,
    ..FRONT
};

impl Veil {
    /// Alpha of a drop after a part of its life.
    fn alpha(&self, done: f32) -> f32 {
        let at = done.clamp(0.0, 1.0) * 4.0;
        let key = (at as usize).min(3);
        let alpha = self.alphas[key].lerp(self.alphas[key + 1], at - key as f32);
        alpha / 255.0 * self.cover
    }
}

/// `WeatherController.SwitchWeather`: the veils of a sky.
fn veils(theme: BiomeTheme, sky: Option<Sky>) -> Vec<&'static Veil> {
    match (theme, sky) {
        (BiomeTheme::Hell, _) => vec![&RED, &RED_DARK],
        (BiomeTheme::Forest, Some(Sky::Night)) => vec![&STORM_FRONT, &STORM_DARK],
        (_, Some(Sky::Burning)) => vec![&FRONT],
        // No other level has a night.
        _ => vec![&FRONT, &BLUE],
    }
}

#[derive(Clone, Copy, Debug)]
struct Drop {
    pos: Vec2,
    velocity: Vec2,
    /// Seconds to the end.
    life: f32,
}

/// The drops of one veil.
#[derive(Component)]
pub struct Shower {
    veil: &'static Veil,
    drops: Vec<Drop>,
    /// Drops to come, a part of one is carried over.
    due: f32,
    fallen: u32,
}

impl Shower {
    /// The first drop comes at once: a mesh may not be empty.
    fn new(veil: &'static Veil) -> Self {
        Self {
            veil,
            drops: vec![],
            due: 1.0,
            fallen: 0,
        }
    }

    /// Lets `amount` of the full rain fall from above `camera`.
    fn step(&mut self, dt: f32, amount: f32, camera: Vec2, grid: &TerrainGrid) {
        let veil = self.veil;
        self.due += veil.rate * amount * dt;
        while self.due >= 1.0 {
            self.due -= 1.0;
            self.fallen = (self.fallen + 1) % 10_000;
            let seed = self.fallen as f32;
            let across = (chance(seed) * 2.0 - 1.0) * HALF_WIDTH;
            let uneven = (chance(seed + 0.5) * 2.0 - 1.0) * UNEVEN;
            self.drops.push(Drop {
                pos: camera + HOLDER + Vec2::new(veil.x + across, 0.0),
                velocity: veil.velocity + Vec2::new(0.0, uneven),
                life: LIFE,
            });
        }
        for drop in &mut self.drops {
            drop.life -= dt;
            drop.velocity = drop.velocity * veil.damping.powf(dt) + veil.force * dt;
            let next = drop.pos + drop.velocity * dt;
            let (from, to) = (drop.pos.map(cell), next.map(cell));
            if from == to || !grid.is_solid(to.x as i32, to.y as i32) {
                drop.pos = next;
                continue;
            }
            // `WorldParticleCollider`.
            drop.life -= veil.loss;
            let away = match from.y == to.y {
                true => Vec2::new(-1.0, 1.0),
                false => Vec2::new(1.0, -1.0),
            };
            drop.velocity *= away * veil.bounce;
        }
        self.drops.retain(|drop| drop.life > 0.0);
    }

    /// A streak for every drop, bright at its head.
    fn mesh(&self) -> Mesh {
        let veil = self.veil;
        let [red, green, blue] = veil.color;
        let color = Color::srgb_u8(red, green, blue).to_linear();
        let count = self.drops.len();
        let mut points = Vec::with_capacity(count * 4);
        let mut colors = Vec::with_capacity(count * 4);
        let mut indices = Vec::with_capacity(count * 6);
        for drop in &self.drops {
            let along = drop.velocity.normalize_or(Vec2::NEG_Y);
            let tail = along * (1.0 + drop.velocity.length() * veil.stretch);
            let side = along.perp() * 0.5;
            let head = drop.pos;
            let start = points.len() as u32;
            for corner in [
                head - side,
                head + side,
                head - tail + side,
                head - tail - side,
            ] {
                points.push([corner.x, corner.y, 0.0]);
            }
            let alpha = veil.alpha(1.0 - drop.life / LIFE);
            let [head, tail] = [alpha, 0.0].map(|a| color.with_alpha(a).to_f32_array());
            colors.extend([head, head, tail, tail]);
            indices.extend([0, 1, 2, 2, 3, 0].map(|corner| start + corner));
        }
        let usage = RenderAssetUsages::default();
        Mesh::new(PrimitiveTopology::TriangleList, usage)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
            .with_inserted_indices(Indices::U32(indices))
    }
}

fn cell(v: f32) -> f32 {
    cell_of(v) as f32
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
    let raining = match amount > 0.0 {
        true => veils(weather.theme, weather.sky),
        false => vec![],
    };
    for (entity, mut shower, mesh, mut visibility) in &mut showers {
        let falls = raining.iter().any(|veil| std::ptr::eq(*veil, shower.veil));
        let amount = if falls { amount } else { 0.0 };
        shower.step(time.delta_secs(), amount, camera, &grid);
        if shower.drops.is_empty() {
            *visibility = Visibility::Hidden;
            if !falls {
                commands.entity(entity).despawn();
            }
        } else if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
            *visibility = Visibility::Inherited;
            *mesh = shower.mesh();
        }
    }
    for veil in raining {
        if (showers.iter()).any(|(_, shower, ..)| std::ptr::eq(shower.veil, veil)) {
            continue;
        }
        let mut shower = Shower::new(veil);
        shower.step(0.0, amount, camera, &grid);
        commands.spawn((
            Mesh2d(meshes.add(shower.mesh())),
            MeshMaterial2d(materials.add(ColorMaterial::default())),
            Transform::from_xyz(0.0, 0.0, veil.z),
            Visibility::default(),
            // The drops leave the box of the first mesh.
            NoFrustumCulling,
            shower,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{LevelData, LevelMeta};
    use crate::parallax::TILE;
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
        let mut shower = Shower {
            due: 0.0,
            ..Shower::new(&FRONT)
        };
        shower.drops.push(Drop {
            pos: Vec2::new(800.0, 60.0),
            velocity: Vec2::new(50.0, -250.0),
            life: 1.0,
        });
        let mut rose = false;
        for _ in 0..60 {
            shower.step(STEP, 0.0, Vec2::ZERO, &grid);
            for drop in &shower.drops {
                assert!(drop.pos.y >= TILE * 0.5, "{drop:?} is in the ground");
                rose |= drop.velocity.y > 0.0;
            }
        }
        assert!(rose);
        assert!(shower.drops.is_empty(), "the ground takes half a second");
    }

    #[test]
    fn a_drop_is_a_streak_that_fades_towards_its_tail() {
        let mut shower = Shower {
            due: 0.0,
            ..Shower::new(&FRONT)
        };
        shower.drops.push(Drop {
            pos: Vec2::new(100.0, 50.0),
            velocity: Vec2::new(0.0, -400.0),
            life: LIFE,
        });
        let mesh = shower.mesh();
        let points = mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap();
        let points = points.as_float3().unwrap();
        assert_eq!(points.len(), 4);
        let (low, high) = points
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p[1]), b.max(p[1])));
        // `m_LengthScale` and `m_VelocityScale`.
        assert_eq!((low, high), (50.0, 57.0));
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
