//! The portal in the sky behind the last boss (`HellBackgroundPortal`): a spiral of
//! clouds that grows at night (`GrowOnVisible`), and its lightnings
//! (`HellPortalLightning`).

use std::ops::Range;

use bevy::image::ImageFilterMode;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use platformer_core::remote_assets::AssetState;

use crate::assets::{LoadGameArt, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::force_field::{raw_tiles, read_mesh};
use crate::net::mirror::shapes::{self, Look, Shapes};
use crate::parallax::ParallaxCamera;
use crate::vehicles::is_near;
use crate::vfx::next_unit;
use crate::weather::{Sky, Weather};

/// `sightBuffer`, `delay`, and `growSpeed`.
const SIGHT: Vec2 = Vec2::splat(96.0);
const DELAY: f32 = 1.8;
const GROWTH: f32 = 0.1;
/// `_LightAmount` before the first lightning.
const CALM_LIGHT: f32 = 0.118;
/// `minTimeBetweenStrikes` and `maxTimeBetweenStrikes`.
const PAUSE: Range<f32> = 0.2..2.0;
/// `minSkyLightAdd`, `maxSkyLightAdd`, and `skyFadeFactor`.
const FLASH: Range<f32> = 0.2..0.8;
const FADE: f32 = 3.0;

/// The places of the parts.
const SPIRAL_AT: Vec2 = Vec2::new(0.0, 61.0);
const GLOW_AT: Vec2 = Vec2::new(-2.6, 47.0);
const GLOW_SIZE: Vec2 = Vec2::new(555.64, 303.07);
const BOLTS_AT: Vec3 = Vec3::new(0.0, 52.5, 1.0);
/// The box where the lightnings appear.
const BOLTS_BOX: Vec2 = Vec2::new(84.87, 43.15);
const BOLT_SIZE: Range<f32> = 40.0..80.0;
/// `startRotation` is clockwise.
const BOLT_TURN: Range<f32> = -0.698..2.094;
const BOLT_LIFE: f32 = 0.3;
const BOLT_CELL: f32 = 128.0;

#[derive(Component)]
#[require(Transform, Visibility::Hidden)]
pub struct SkyPortal {
    is_seen: bool,
    delay: f32,
    opacity: f32,
    /// Seconds up to the next lightning.
    pause: f32,
    light: f32,
}

impl Default for SkyPortal {
    fn default() -> Self {
        Self {
            is_seen: false,
            delay: DELAY,
            opacity: 0.0,
            pause: 0.0,
            light: CALM_LIGHT,
        }
    }
}

/// A particle of `HellBackgroundLightning`.
#[derive(Component)]
pub struct Bolt {
    age: f32,
    life: f32,
    /// Its row on the sheet.
    row: f32,
}

impl Bolt {
    pub fn strike(image: Handle<Image>, life: f32, size: f32, seed: &mut u32) -> (Self, Sprite) {
        let bolt = Self {
            age: 0.0,
            life,
            row: (next_unit(seed) * 4.0).floor(),
        };
        let sprite = Sprite {
            image,
            rect: Some(bolt.rect()),
            custom_size: Some(Vec2::splat(size)),
            ..default()
        };
        (bolt, sprite)
    }

    /// Four frames.
    fn rect(&self) -> Rect {
        let frame = (self.age / self.life * 4.0).floor().min(3.0);
        let corner = Vec2::new(frame, self.row) * BOLT_CELL;
        Rect::from_corners(corner, corner + BOLT_CELL)
    }
}

pub fn within(range: Range<f32>, seed: &mut u32) -> f32 {
    range.start + (range.end - range.start) * next_unit(seed)
}

/// `GrowOnVisible.Update` and `HellPortalLightning.Update`.
pub fn grow_sky_portal(
    mut commands: Commands,
    time: Res<Time>,
    weather: Res<Weather>,
    art: Option<Res<SkyPortalArt>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut portals: Query<(Entity, &mut SkyPortal, &Transform, &mut Visibility)>,
    mut seed: Local<u32>,
) {
    let dt = time.delta_secs();
    for (entity, mut portal, tf, mut visibility) in &mut portals {
        if !portal.is_seen {
            let at = tf.translation.truncate();
            let is_night = weather.sky == Some(Sky::Night);
            portal.is_seen = is_night && cameras.iter().any(|view| is_near(view, at, SIGHT));
        } else if portal.delay > 0.0 {
            portal.delay -= dt;
            if portal.delay <= 0.0 {
                *visibility = Visibility::Inherited;
            }
        } else if portal.opacity < 1.0 {
            portal.opacity += (1.0 - portal.opacity) * (dt * GROWTH).min(1.0);
            if portal.opacity > 0.995 {
                portal.opacity = 1.0;
                portal.light = 0.0;
                portal.pause = within(PAUSE, &mut seed);
            }
        } else {
            portal.pause -= dt;
            portal.light = (portal.light - dt * FADE).max(0.0);
            if portal.pause >= 0.0 {
                continue;
            }
            portal.pause = within(PAUSE, &mut seed);
            portal.light = (portal.light + within(FLASH, &mut seed)).min(1.0);
            let image = art.as_deref().map(SkyPortalArt::bolts).unwrap_or_default();
            for _ in 0..if next_unit(&mut seed) < 0.1 { 2 } else { 1 } {
                let size = within(BOLT_SIZE, &mut seed);
                let (bolt, sprite) = Bolt::strike(image.clone(), BOLT_LIFE, size, &mut seed);
                let place = Vec2::new(next_unit(&mut seed), next_unit(&mut seed)) - 0.5;
                let at = BOLTS_AT + (place * BOLTS_BOX).extend(0.0);
                let turn = Quat::from_rotation_z(within(BOLT_TURN, &mut seed));
                let tf = Transform::from_translation(at).with_rotation(turn);
                commands.entity(entity).with_child((bolt, sprite, tf));
            }
        }
    }
}

/// Gives a new portal its pictures and shows its state.
pub fn draw_sky_portal(
    mut commands: Commands,
    time: Res<Time>,
    art: Option<Res<SkyPortalArt>>,
    materials: Option<ResMut<Assets<SpiralMaterial>>>,
    portals: Query<(Entity, Ref<SkyPortal>, &Transform)>,
    mut bolts: Query<(Entity, &mut Bolt, &mut Sprite)>,
) {
    for (entity, mut bolt, mut sprite) in &mut bolts {
        bolt.age += time.delta_secs();
        if bolt.age >= bolt.life {
            commands.entity(entity).try_despawn();
        }
        sprite.rect = Some(bolt.rect());
    }
    let (Some(art), Some(mut materials)) = (art, materials) else {
        return;
    };
    for (entity, portal, tf) in &portals {
        if portal.is_added() {
            commands.entity(entity).with_child((
                Mesh2d(art.spiral.clone()),
                MeshMaterial2d(art.material.clone()),
                Transform::from_translation(SPIRAL_AT.extend(0.0)),
            ));
        }
        if let Some(mut material) = materials.get_mut(&art.material) {
            let glow = tf.translation.truncate() + GLOW_AT;
            material.state = SpiralState {
                look: Vec4::new(time.elapsed_secs(), portal.light, portal.opacity, 0.0),
                glow: glow.extend(GLOW_SIZE.x).extend(GLOW_SIZE.y),
            };
        }
    }
}

#[derive(ShaderType, Debug, Clone, Default)]
struct SpiralState {
    /// Seconds, light, and opacity.
    look: Vec4,
    /// The middle of the glow in the world, and its size.
    glow: Vec4,
}

/// `Custom/CloudTendrils` with `HellBackgroundGlow` before it.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct SpiralMaterial {
    #[uniform(0)]
    state: SpiralState,
    #[texture(1)]
    #[sampler(6)]
    clouds: Handle<Image>,
    #[texture(2)]
    lights: Handle<Image>,
    #[texture(3)]
    #[sampler(7)]
    bumps: Handle<Image>,
    #[texture(4)]
    mask: Handle<Image>,
    #[texture(5)]
    glow: Handle<Image>,
}

impl Material2d for SpiralMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/sky_spiral.wgsl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

impl Look for SpiralMaterial {
    fn numbers(&self) -> Vec<f32> {
        let SpiralState { look, glow } = &self.state;
        [look.to_array(), glow.to_array()].concat()
    }

    fn set(&mut self, numbers: &[f32]) {
        let (look, glow) = numbers.split_at(4);
        self.state = SpiralState {
            look: Vec4::from_slice(look),
            glow: Vec4::from_slice(glow),
        };
    }
}

#[derive(Resource)]
pub struct SkyPortalArt {
    spiral: Handle<Mesh>,
    material: Handle<SpiralMaterial>,
    bolts: Handle<Image>,
}

impl SkyPortalArt {
    pub fn bolts(&self) -> Handle<Image> {
        self.bolts.clone()
    }
}

/// Like `raw_tiles`, but without a filter.
fn pixel_tiles(image: Image) -> Image {
    let mut image = raw_tiles(image);
    let sampler = image.sampler.get_or_init_descriptor();
    sampler.set_filter(ImageFilterMode::Nearest);
    image
}

fn load_sky_portal(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SpiralMaterial>>,
    mut shapes: ResMut<Shapes>,
) {
    let root = local_assets_dir().join("biomes/portal");
    let load = |name: &str| {
        let (w, h, pixels) = read_rgba_file(&root.join(format!("{name}.rgba")))?;
        Ok::<_, String>(rgba_to_image(w, h, pixels, false))
    };
    let mut read = || -> Result<SkyPortalArt, String> {
        let bytes = crate::assets::vfs::read_bytes(&root.join("sky_spiral.mesh"))?;
        let material = SpiralMaterial {
            state: SpiralState::default(),
            clouds: images.add(pixel_tiles(load("sky_spiral")?)),
            lights: images.add(pixel_tiles(load("sky_light")?)),
            bumps: images.add(raw_tiles(load("exit_bumps")?)),
            mask: images.add(raw_tiles(load("sky_mask")?)),
            glow: images.add(raw_tiles(load("sky_glow")?)),
        };
        Ok(SkyPortalArt {
            spiral: meshes.add(read_mesh(&bytes).ok_or("sky_spiral.mesh is broken")?),
            material: materials.add(material),
            bolts: images.add(load("sky_bolts")?),
        })
    };
    match read() {
        Ok(art) => {
            shapes.add(shapes::SPIRAL, &art.spiral, &art.material);
            commands.insert_resource(art);
        }
        Err(err) => error!(%err, "the portal behind the last boss cannot be drawn"),
    }
}

pub struct SkyPortalPlugin;

impl Plugin for SkyPortalPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<SpiralMaterial>::default())
            .add_systems(
                OnEnter(AssetState::Ready),
                load_sky_portal.in_set(LoadGameArt),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::L1Background;
    use crate::parallax::{ParallaxXOffset, spawn_background, update_parallax_layers};
    use std::time::Duration;

    /// The camera at the place where the night falls.
    const CAMERA: Vec2 = Vec2::new(125.0 * 16.0, 40.0 * 16.0);

    fn level_of_mega_satan() -> App {
        let root = local_assets_dir();
        let level = crate::level::load_mission_level(&root, 23);
        let mut images = Assets::<Image>::default();
        let bg = L1Background::load_for_level(&root, &level, &mut images);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ParallaxXOffset>()
            .init_resource::<Shapes>()
            .init_resource::<Assets<SpiralMaterial>>()
            .insert_resource(images)
            .insert_resource(Assets::<Mesh>::default())
            .insert_resource(Weather::new(level.biome_theme(), &level.meta))
            .add_systems(Startup, load_sky_portal)
            .add_systems(
                Update,
                (update_parallax_layers, grow_sky_portal, draw_sky_portal).chain(),
            );
        let view = Transform::from_translation(CAMERA.extend(0.0));
        app.world_mut().spawn((ParallaxCamera, view));
        spawn_background(&mut app.world_mut().commands(), &bg, &level, CAMERA);
        app.update();
        app
    }

    fn run(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 30.0).round() as i32 {
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            app.update();
        }
    }

    /// Whether the portal is shown, and its opacity.
    fn state(app: &mut App) -> (bool, f32) {
        let mut portals = app.world_mut().query::<(&SkyPortal, &Visibility)>();
        let (portal, visibility) = portals.single(app.world()).unwrap();
        let (is_shown, opacity) = (*visibility != Visibility::Hidden, portal.opacity);
        let mut spirals = app.world_mut().query::<&MeshMaterial2d<SpiralMaterial>>();
        let spiral = spirals.single(app.world()).unwrap();
        let materials = app.world().resource::<Assets<SpiralMaterial>>();
        assert_eq!(materials.get(spiral).unwrap().state.look.z, opacity);
        (is_shown, opacity)
    }

    #[test]
    fn the_portal_grows_when_the_night_falls() {
        let mut app = level_of_mega_satan();
        run(&mut app, 3.0);
        assert_eq!(state(&mut app), (false, 0.0));

        app.world_mut().resource_mut::<Weather>().switch(Sky::Night);
        run(&mut app, 1.7);
        assert!(!state(&mut app).0);
        run(&mut app, 0.2);
        assert!(state(&mut app).0);
        run(&mut app, 9.95);
        let opacity = state(&mut app).1;
        // 1 - 1 / e.
        assert!((opacity - 0.632).abs() < 0.01, "{opacity}");
        // 10 s * ln 200.
        run(&mut app, 42.0);
        assert!(state(&mut app).1 < 1.0);
        run(&mut app, 2.0);
        assert_eq!(state(&mut app).1, 1.0);
    }

    #[test]
    fn a_portal_far_from_the_view_waits() {
        let mut app = level_of_mega_satan();
        let mut views = app
            .world_mut()
            .query_filtered::<&mut Transform, With<ParallaxCamera>>();
        views.single_mut(app.world_mut()).unwrap().translation.x = 40.0 * 16.0;
        run(&mut app, 0.1);
        app.world_mut().resource_mut::<Weather>().switch(Sky::Night);
        run(&mut app, 4.0);
        assert!(!state(&mut app).0);
    }

    #[test]
    fn lightnings_strike_from_the_grown_portal() {
        let mut app = level_of_mega_satan();
        let mut portals = app.world_mut().query::<(&mut SkyPortal, &mut Visibility)>();
        let (mut portal, _) = portals.single_mut(app.world_mut()).unwrap();
        (portal.is_seen, portal.delay, portal.opacity) = (true, 0.0, 0.995);
        run(&mut app, 0.1);
        let light = |app: &mut App| {
            let mut portals = app.world_mut().query::<&SkyPortal>();
            portals.single(app.world()).unwrap().light
        };
        assert_eq!(light(&mut app), 0.0);

        let (mut pauses, mut calm, mut brightest) = (vec![], 0.0_f32, 0.0_f32);
        let (mut ages, mut rows, mut frames) = (0, vec![], vec![]);
        // Two minutes with about 110 strikes.
        for _ in 0..3600 {
            let before = light(&mut app);
            run(&mut app, 1.0 / 30.0);
            calm += 1.0 / 30.0;
            let now = light(&mut app);
            if now > before {
                pauses.push(std::mem::take(&mut calm));
                brightest = brightest.max(now);
            } else {
                assert!((before - 0.1).max(0.0) - now < 1e-3, "{before} {now}");
            }
            let mut bolts = app.world_mut().query::<(&Bolt, &Sprite, &Transform)>();
            for (bolt, sprite, tf) in bolts.iter(app.world()) {
                let rect = sprite.rect.unwrap();
                assert_eq!(rect.size(), Vec2::splat(BOLT_CELL));
                let cell = (rect.min / BOLT_CELL).as_ivec2();
                for (seen, cell) in [(&mut rows, cell.y), (&mut frames, cell.x)] {
                    if !seen.contains(&cell) {
                        seen.push(cell);
                    }
                }
                let size = sprite.custom_size.unwrap().x;
                assert!(BOLT_SIZE.contains(&size), "{size}");
                let away = (tf.translation - BOLTS_AT).truncate().abs();
                assert!(away.cmple(BOLTS_BOX * 0.5).all(), "{away}");
                ages += i32::from(bolt.age > 0.0);
            }
        }
        rows.sort();
        frames.sort();
        assert_eq!((rows, frames), (vec![0, 1, 2, 3], vec![0, 1, 2, 3]));
        assert!((0.6..=1.0).contains(&brightest), "{brightest}");
        let (min, max) = pauses[1..]
            .iter()
            .fold((9.0_f32, 0.0_f32), |(min, max), &p| {
                (min.min(p), max.max(p))
            });
        assert!(min > 0.19 && min < 0.5, "{min}");
        assert!(max > 1.6 && max < 2.1, "{max}");
        // Each of them lives for 0.3 s, and one in ten strikes comes with two.
        let strikes = ages as f32 / 9.0 / pauses.len() as f32;
        assert!((0.95..1.35).contains(&strikes), "{strikes}");
    }
}
