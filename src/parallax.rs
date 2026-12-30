//! Mission 1 background reconstruction, matching the original prefabs and
//! `ParallaxFollow` / `Map.SetupBlocksCoroutine` / `Map.PlaceDoodad` rules.
//!
//! World units are the original Unity units: one map cell is 16×16 units and
//! the camera always shows 454 units horizontally (`CameraController.DefaultHalfWidth = 227`).

use std::ops::RangeInclusive;

use bevy::prelude::*;

use crate::assets::{L1Background, L1Piece};
use crate::hell_sky::{self, RainingDenizen};
use crate::level::{BiomeTheme, Doodad, LevelData};
use crate::sky_portal::SkyPortal;
use crate::weather::{SKY_SECONDS, Sky, Weather};

pub const TILE: f32 = 16.0;
/// `DoodadType.CaveParallax1`, `2`, and `3`.
pub const CAVES: RangeInclusive<u16> = 60..=62;
/// Other values of `DoodadType`.
const CAVE_FOG: u16 = 79;
const PARALLAX_DECORATION: u16 = 81;
const HELL_FOG: u16 = 83;
const FINAL_BOSS_BACKGROUND_PORTAL: u16 = 88;
const CITY_PROP: u16 = 91;
const DESERT_PARALLAX: u16 = 95;
const DESERT_FILLER: u16 = 96;
const DESERT_FOG: u16 = 102;
/// `CameraController.DefaultHalfWidth`: horizontal half extent in world units.
pub const VIEW_HALF_WIDTH: f32 = 227.0;

// Unity z values (prefab SpriteSM z + placement z) mapped to Bevy depth:
// the original draws higher z farther back, Bevy draws higher z in front.
// Original: sky 216, scatter clouds 95..98, parallax3 79..80, cloud doodads
// 75..76, parallax2 60, parallax1 55..56, foliage 51, background trees 48,
// background bushes 46.
pub const Z_SKY: f32 = -420.0;
pub const Z_CLOUD_SCATTER: f32 = -400.0;
pub const Z_PARALLAX3: f32 = -360.0;
pub const Z_CLOUDS: f32 = -340.0;
pub const Z_PARALLAX2: f32 = -310.0;
pub const Z_PARALLAX1: f32 = -290.0;
pub const Z_FOLIAGE_BG: f32 = -275.0;
pub const Z_TREES_BG: f32 = -265.0;
pub const Z_BUSHES_BG: f32 = -255.0;

/// The place of a depth of the original between the layers above.
pub fn backdrop_z(depth: f32) -> f32 {
    const LAYERS: [(f32, f32); 8] = [
        (46.0, Z_BUSHES_BG),
        (48.0, Z_TREES_BG),
        (51.0, Z_FOLIAGE_BG),
        (55.5, Z_PARALLAX1),
        (60.0, Z_PARALLAX2),
        (75.5, Z_CLOUDS),
        (79.5, Z_PARALLAX3),
        (95.0, Z_CLOUD_SCATTER),
    ];
    let next = LAYERS.partition_point(|&(layer, _)| layer <= depth);
    let next = next.clamp(1, LAYERS.len() - 1);
    let ((near, z), (far, last)) = (LAYERS[next - 1], LAYERS[next]);
    z.lerp(last, (depth - near) / (far - near))
}

/// The portal behind the last boss, between the sky and the clouds.
const Z_SKY_PORTAL: f32 = -410.0;

/// Bevy sorts 2D sprites by z only with an unstable sort; a per-sprite z
/// offset keeps overlapping parallax pieces in deterministic spawn order.
const Z_UNIQUE_STEP: f32 = 1e-4;

/// `ParallaxFollow.Start` moves what stands higher farther back.
pub const DEPTH_PER_PX: f32 = 0.0003;

/// `ParallaxController.parallaxXOffset` (negative drifts layers like wind).
#[derive(Resource, Default)]
pub struct ParallaxXOffset(pub f32);

/// Marks the follow-camera transform (the original `SortOfFollow` target).
#[derive(Component)]
pub struct ParallaxCamera;

/// A background object that reproduces `ParallaxFollow`.
///
/// `SetFollow` stores `originalPos = P + (C0 - P) * factor`; every update
/// computes `pos = originalPos + (C - C0) * factor + offset / factor.x`, which
/// simplifies to `P * (1 - factor) + C * factor + offset / factor.x`.
#[derive(Component)]
pub struct ParallaxLayer {
    /// Prefab placement position `P` (`col * 16, row * 16`).
    pub base: Vec2,
    /// `ParallaxFollow` factors `(parallaxXM, parallaxYM)`.
    pub factor: Vec2,
    /// Sprite centre relative to the prefab placement origin.
    pub center: Vec2,
    /// Bevy depth for this layer.
    pub z: f32,
}

impl ParallaxLayer {
    fn sprite_position(&self, camera: Vec2, offset_x: f32) -> Vec2 {
        let drift = if self.factor.x.abs() > f32::EPSILON {
            offset_x / self.factor.x
        } else {
            0.0
        };
        self.base * (Vec2::ONE - self.factor)
            + camera * self.factor
            + self.center
            + Vec2::new(drift, 0.0)
    }
}

/// A picture with a `ParallaxFollow`.
pub fn spawn_layer(
    commands: &mut Commands,
    piece: &L1Piece,
    base: Vec2,
    z: f32,
    camera: Vec2,
    seq: &mut u32,
) {
    let z = z + (*seq as f32) * Z_UNIQUE_STEP;
    *seq += 1;
    let layer = ParallaxLayer {
        base,
        factor: piece.parallax,
        center: piece.center,
        z,
    };
    let pos = layer.sprite_position(camera, 0.0);
    commands.spawn((
        Sprite {
            image: piece.image.clone(),
            custom_size: Some(piece.size),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, z),
        layer,
        Looks::of(piece),
    ));
}

/// `BackgroundChain` (`DoodadType.ParallaxDecoration` var 0/1): pairs matching
/// anchor doodads in `DoodadList` order and spans alternating `link1`/`link2`
/// sprites with a slight catenary sag and matching `ParallaxFollow` factor.
fn spawn_background_chains(
    commands: &mut Commands,
    bg: &L1Background,
    doodads: &[Doodad],
    camera: Vec2,
    seq: &mut u32,
) {
    const LINK_LEN: f32 = 18.0;
    let mut open: [Option<Vec2>; 2] = [None; 2];
    for d in doodads {
        if d.dtype != PARALLAX_DECORATION || !matches!(d.variation, 0 | 1) {
            continue;
        }
        let var = d.variation as usize;
        let end = Vec2::new(d.x as f32, d.y as f32) * TILE;
        let Some(start) = open[var].take() else {
            open[var] = Some(end);
            continue;
        };
        let Some((anchor_depth, anchor)) = bg.by_name.get(&format!("chain_{var}_anchor")) else {
            continue;
        };
        let Some((link_depth, link1)) = bg.by_name.get(&format!("chain_{var}_link1")) else {
            continue;
        };
        let Some((_, link2)) = bg.by_name.get(&format!("chain_{var}_link2")) else {
            continue;
        };
        for at in [start, end] {
            let z = backdrop_z(*anchor_depth + at.y * DEPTH_PER_PX);
            spawn_layer(commands, anchor, at, z, camera, seq);
        }
        let dist = start.distance(end);
        let count = ((dist / LINK_LEN).floor() as usize).max(1);
        let sag = (dist * 0.08).min(36.0);
        let point = |t: f32| start.lerp(end, t) - Vec2::Y * (sag * 4.0 * t * (1.0 - t));
        for i in 0..count {
            let t0 = i as f32 / count as f32;
            let t1 = (i + 1) as f32 / count as f32;
            let mid = point((t0 + t1) * 0.5);
            let dir = point(t1) - point(t0);
            let angle = dir.to_angle() - std::f32::consts::FRAC_PI_2;
            let piece = if i % 2 == 0 { link1 } else { link2 };
            let z = backdrop_z(*link_depth + mid.y * DEPTH_PER_PX) + (*seq as f32) * Z_UNIQUE_STEP;
            *seq += 1;
            let layer = ParallaxLayer {
                base: mid,
                factor: piece.parallax,
                center: Vec2::ZERO,
                z,
            };
            let pos = layer.sprite_position(camera, 0.0);
            commands.spawn((
                Sprite {
                    image: piece.image.clone(),
                    custom_size: Some(piece.size),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, z).with_rotation(Quat::from_rotation_z(angle)),
                layer,
                Looks::of(piece),
            ));
        }
    }
}

/// The falling sinners of a doodad of Hell; other `parallaxDecorations` are left out.
fn spawn_denizen(
    commands: &mut Commands,
    bg: &L1Background,
    doodad: &Doodad,
    base: Vec2,
    camera: Vec2,
    seq: &mut u32,
) {
    let kind = |i: usize| bg.by_name.get(&format!("denizen_{}_{i}", doodad.variation));
    let (Some((depth, one)), Some((_, other))) = (kind(0), kind(1)) else {
        return;
    };
    let Some(denizen) = RainingDenizen::of(doodad.variation, one.parallax.y) else {
        return;
    };
    let layer = ParallaxLayer {
        base,
        factor: one.parallax,
        center: Vec2::ZERO,
        z: backdrop_z(depth + base.y * DEPTH_PER_PX) + (*seq as f32) * Z_UNIQUE_STEP,
    };
    *seq += 1;
    let at = layer.sprite_position(camera, 0.0).extend(layer.z);
    commands.spawn((
        denizen,
        layer,
        Transform::from_translation(at),
        Visibility::default(),
        children![hell_sky::denizen(one), hell_sky::denizen(other)],
    ));
}

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    base: Vec2,
    z: f32,
    camera: Vec2,
    follow: bool,
    seq: &mut u32,
) {
    if follow && (piece.parallax.x != 0.0 || piece.parallax.y != 0.0) {
        spawn_layer(commands, piece, base, z, camera, seq);
    } else {
        let z = z + (*seq as f32) * Z_UNIQUE_STEP;
        *seq += 1;
        let sprite = Sprite {
            image: piece.image.clone(),
            custom_size: Some(piece.size),
            ..default()
        };
        let pos = Vec2::new(base.x + piece.center.x, base.y + piece.center.y);
        let pivot = Vec2::new(base.x, base.y - TILE * 0.5);
        commands.spawn((
            sprite,
            Transform::from_xyz(pos.x, pos.y, z),
            crate::vfx::SwayingFoliage::new(pos, pivot, z),
            Looks::of(piece),
        ));
    }
}

fn spawn_scatter_clouds(
    commands: &mut Commands,
    clouds: &[L1Piece],
    camera: Vec2,
    rng: &mut Lcg,
    seq: &mut u32,
) {
    // `Map.SetupBlocksCoroutine`, `cloudScatterType == 2` branch:
    // 5 rows × one instance of every `parallaxClouds` prefab.
    for row in 0..5 {
        for (i, piece) in clouds.iter().enumerate() {
            let c = (i + 1) as f32;
            let x = -1024.0 + row as f32 * 1024.0 + rng.unit() * 768.0;
            let y = 230.0 + c * c * 20.0 + c * 60.0 + rng.unit() * (34.0 + c * 100.0);
            spawn_piece(
                commands,
                piece,
                Vec2::new(x, y),
                Z_CLOUD_SCATTER - row as f32 * 0.1 - i as f32 * 0.01,
                camera,
                true,
                seq,
            );
        }
    }
}

/// Small LCG used for the original's `UnityEngine.Random` scatter calls.
pub struct Lcg(pub u64);

impl Lcg {
    /// Another sequence at every start, as in the original.
    pub fn from_clock() -> Self {
        Self(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x4252_4F46_4F52_4345),
        )
    }

    pub fn unit(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

pub fn spawn_background(
    commands: &mut Commands,
    bg: &L1Background,
    level: &LevelData,
    camera: Vec2,
) {
    let mut seq = 0u32;
    // Sky: instantiated at (0, 600) then `SetFollow(followCamera)` with factor (1, 1).
    if let Some(sky) = &bg.sky {
        let base = Vec2::new(0.0, 600.0);
        spawn_layer(commands, sky, base, Z_SKY, camera, &mut seq);
    }

    // Original scatters `parallaxClouds` with `UnityEngine.Random.value`,
    // which is time-seeded and reshuffles the visible clouds on every level
    // load. Seed our LCG the same way instead of pinning one layout forever.
    let mut rng = Lcg::from_clock();
    spawn_scatter_clouds(commands, &bg.parallax_clouds, camera, &mut rng, &mut seq);

    // The trees of the burning jungle stand on the layer of the ground.
    let z_trees = match level.biome_theme() {
        BiomeTheme::BurningJungle => Z_BUSHES_BG - 2.0,
        _ => Z_TREES_BG,
    };
    for d in &level.doodads {
        let base = Vec2::new(d.x as f32, d.y as f32) * TILE;
        let (list, z): (&[L1Piece], f32) = match d.dtype {
            15 => (&bg.parallax3, Z_PARALLAX3),
            16 => (&bg.parallax2, Z_PARALLAX2),
            17 => (&bg.parallax1, Z_PARALLAX1),
            18 => (&bg.clouds, Z_CLOUDS),
            19 => (&bg.trees_background, z_trees),
            20 => (&bg.tree_bushes_background, Z_BUSHES_BG),
            41 => (&bg.foliage_background, Z_FOLIAGE_BG),
            CITY_PROP if !bg.city_props.is_empty() => {
                let (depth, piece) = &bg.city_props[d.variant_index(bg.city_props.len())];
                let z = backdrop_z(depth + base.y / 5120.0);
                spawn_piece(commands, piece, base, z, camera, true, &mut seq);
                continue;
            }
            DESERT_PARALLAX if !bg.desert_parallax.is_empty() => {
                let (depth, piece) = &bg.desert_parallax[d.variant_index(bg.desert_parallax.len())];
                let z = backdrop_z(depth + base.y / 5120.0);
                spawn_piece(commands, piece, base, z, camera, true, &mut seq);
                continue;
            }
            DESERT_FILLER if !bg.desert_filler.is_empty() => {
                let (depth, piece) = &bg.desert_filler[d.variant_index(bg.desert_filler.len())];
                let z = backdrop_z(depth + base.y / 5120.0);
                spawn_piece(commands, piece, base, z, camera, true, &mut seq);
                continue;
            }
            60..=62 | CAVE_FOG | HELL_FOG | DESERT_FOG => {
                let kind = if CAVES.contains(&d.dtype) {
                    "cave"
                } else {
                    "fog"
                };
                let found = bg
                    .by_name
                    .get(&format!("{kind}_{}_{}", d.dtype, d.variation));
                if let Some((depth, piece)) = found {
                    let z = if *depth < 0.0 {
                        crate::decor::layer(*depth)
                    } else {
                        backdrop_z(depth + base.y * DEPTH_PER_PX)
                    };
                    spawn_layer(commands, piece, base, z, camera, &mut seq);
                }
                continue;
            }
            PARALLAX_DECORATION => {
                spawn_denizen(commands, bg, d, base, camera, &mut seq);
                continue;
            }
            FINAL_BOSS_BACKGROUND_PORTAL => {
                let layer = ParallaxLayer {
                    base,
                    factor: Vec2::splat(0.76),
                    center: Vec2::ZERO,
                    z: Z_SKY_PORTAL,
                };
                let at = layer.sprite_position(camera, 0.0).extend(layer.z);
                commands.spawn((SkyPortal::default(), Transform::from_translation(at), layer));
                continue;
            }
            _ => continue,
        };
        if list.is_empty() {
            continue;
        }
        let idx = d.variant_index(list.len());
        let piece = &list[idx];
        // Parallax3/2/1 and Cloud call SetFollow explicitly; foliage's prefab
        // ParallaxFollow starts from SortOfFollow; both follow the camera.
        // TreeBackground and TreeBushBackground are static prefabs.
        spawn_piece(commands, piece, base, z, camera, true, &mut seq);
    }
    spawn_background_chains(commands, bg, &level.doodads, camera, &mut seq);
}

/// Reproduces `ParallaxFollow.LateUpdate` for every following background layer.
pub fn update_parallax_layers(
    camera: Query<&Transform, (With<ParallaxCamera>, Without<ParallaxLayer>)>,
    offset: Res<ParallaxXOffset>,
    mut layers: Query<(&ParallaxLayer, &mut Transform)>,
) {
    let Ok(cam) = camera.single() else {
        return;
    };
    let camera_pos = cam.translation.truncate();
    for (layer, mut transform) in &mut layers {
        let pos = layer.sprite_position(camera_pos, offset.0);
        transform.translation.x = pos.x;
        transform.translation.y = pos.y;
        transform.translation.z = layer.z;
    }
}

/// The other pictures of a backdrop.
#[derive(Component)]
pub struct Looks {
    later: Vec<(Sky, Handle<Image>)>,
    /// `LightningObject`: the picture that is not on the sprite.
    other: Option<Handle<Image>>,
    lit: bool,
}

impl Looks {
    fn new(later: Vec<(Sky, Handle<Image>)>, other: Option<Handle<Image>>) -> Self {
        Self {
            later,
            other,
            lit: false,
        }
    }

    pub fn of(piece: &L1Piece) -> Self {
        Self::new(piece.later.clone(), piece.lit.clone())
    }

    fn under(&self, sky: Option<Sky>) -> Option<Handle<Image>> {
        let look = self.later.iter().find(|look| Some(look.0) == sky)?;
        Some(look.1.clone())
    }
}

/// The next picture of a backdrop above the present one, and how much of it is
/// there.
#[derive(Component)]
pub struct NextLook(f32);

/// `LightningObject`: a lightning lights the clouds.
pub fn light_clouds(weather: Res<Weather>, mut clouds: Query<(&mut Looks, &mut Sprite)>) {
    for (mut looks, mut sprite) in &mut clouds {
        if looks.lit == weather.lit() {
            continue;
        }
        looks.lit = !looks.lit;
        if let Some(other) = &mut looks.other {
            std::mem::swap(&mut sprite.image, other);
        }
    }
}

/// `ParallaxWeatherShifter`: the backdrops follow the sky.
pub fn change_backdrops(
    mut commands: Commands,
    time: Res<Time>,
    weather: Res<Weather>,
    mut sky: Local<Option<Sky>>,
    mut backdrops: Query<(Entity, Ref<Looks>, &mut Sprite), Without<NextLook>>,
    mut next: Query<(Entity, &mut NextLook, &ChildOf, &mut Sprite)>,
) {
    for (entity, mut look, backdrop, mut sprite) in &mut next {
        look.0 += time.delta_secs() / SKY_SECONDS;
        if look.0 < 1.0 {
            sprite.color.set_alpha(look.0);
            continue;
        }
        if let Ok((_, _, mut old)) = backdrops.get_mut(backdrop.parent()) {
            old.image = sprite.image.clone();
        }
        commands.entity(entity).despawn();
    }
    let changed = *sky != weather.sky;
    *sky = weather.sky;
    for (entity, looks, mut sprite) in &mut backdrops {
        if !changed && !looks.is_added() {
            continue;
        }
        let Some(image) = looks.under(*sky) else {
            continue;
        };
        // The terrain spawns its trees anew whenever it changes.
        if looks.is_added() {
            sprite.image = image;
            continue;
        }
        let mut next = sprite.clone();
        next.image = image;
        next.color.set_alpha(0.0);
        let above = Transform::from_xyz(0.0, 0.0, Z_UNIQUE_STEP * 0.5);
        commands.spawn((NextLook(0.0), next, above, ChildOf(entity)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LevelMeta;
    use bevy::image::ImageSampler;

    #[test]
    fn a_backdrop_changes_with_the_sky() {
        let mut images = Assets::<Image>::default();
        let [day, night, lit] = [0; 3].map(|_| images.add(Image::default()));
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(Weather::new(BiomeTheme::Forest, &LevelMeta::default()))
            .add_systems(Update, change_backdrops);
        let sprite = Sprite {
            image: day.clone(),
            custom_size: Some(Vec2::new(64.0, 32.0)),
            ..default()
        };
        let looks = Looks::new(vec![(Sky::Night, night.clone())], Some(lit));
        let place = Transform::from_xyz(0.0, 0.0, Z_SKY);
        let backdrop = app.world_mut().spawn((sprite, place, looks)).id();
        let shown = |app: &App| app.world().get::<Sprite>(backdrop).unwrap().image.clone();
        let above = |app: &mut App| {
            let mut others = app.world_mut().query_filtered::<&Sprite, With<ChildOf>>();
            let found = others.iter(app.world()).next().cloned();
            found.map(|sprite| (sprite.image, sprite.custom_size, sprite.color.alpha()))
        };
        let step = |app: &mut App| {
            let mut time = app.world_mut().resource_mut::<Time>();
            time.advance_by(std::time::Duration::from_millis(200));
            app.update();
        };
        step(&mut app);
        assert_eq!(above(&mut app), None);

        app.world_mut().resource_mut::<Weather>().switch(Sky::Night);
        step(&mut app);
        assert_eq!(shown(&app), day);
        step(&mut app);
        let (image, size, alpha) = above(&mut app).unwrap();
        assert_eq!((image, size), (night.clone(), Some(Vec2::new(64.0, 32.0))));
        assert!((0.2..0.8).contains(&alpha), "{alpha}");
        for _ in 0..4 {
            step(&mut app);
        }
        assert_eq!((shown(&app), above(&mut app)), (night.clone(), None));

        // The terrain spawns its trees anew after every hole.
        let looks = Looks::new(vec![(Sky::Night, night.clone())], None);
        let sprite = Sprite::from_image(day);
        let tree = app.world_mut().spawn((sprite, place, looks)).id();
        step(&mut app);
        assert_eq!(app.world().get::<Sprite>(tree).unwrap().image, night);
        assert_eq!(above(&mut app), None);
    }

    /// `cityBackgroundProps` between the layers of the backdrop.
    #[test]
    fn houses_and_crowds_stand_behind_the_city() {
        let level = crate::level::load_mission_level(&crate::assets::local_assets_dir(), 12);
        let mut images = Assets::<Image>::default();
        let root = crate::assets::local_assets_dir();
        let bg = L1Background::load_for_level(&root, &level, &mut images);
        let mut world = World::new();
        spawn_background(&mut world.commands(), &bg, &level, Vec2::ZERO);
        world.flush();
        let mut layers = world.query::<(&ParallaxLayer, &Sprite)>();
        let mut places = |image: &Handle<Image>| {
            let found = layers
                .iter(&world)
                .filter(|(_, sprite)| sprite.image == *image);
            let found: Vec<_> = found.map(|(layer, _)| (layer.base, layer.z)).collect();
            found
        };
        let mut total = 0;
        for (i, (depth, piece)) in bg.city_props.iter().enumerate() {
            let placed = |d: &&crate::level::Doodad| d.dtype == 91 && d.variation == i as i32;
            let wanted: Vec<_> = level.doodads.iter().filter(placed).collect();
            let found = places(&piece.image);
            assert_eq!(found.len(), wanted.len(), "prop {i}");
            total += found.len();
            for (d, (base, z)) in wanted.iter().zip(found) {
                assert_eq!(base, Vec2::new(d.x as f32, d.y as f32) * TILE);
                assert!((z - backdrop_z(*depth)).abs() < 0.5, "{z} {depth}");
            }
        }
        assert_eq!((bg.city_props.len(), total), (29, 64));
    }

    /// `Map.PlaceDoodad`: `CaveFog` and `HellFog` stand still behind the terrain.
    #[test]
    fn the_fog_stands_still_behind_the_ground() {
        let root = crate::assets::local_assets_dir();
        for (mission, wanted) in [(13, 35), (14, 5), (18, 48)] {
            let level = crate::level::load_mission_level(&root, mission);
            let mut images = Assets::<Image>::default();
            let bg = L1Background::load_for_level(&root, &level, &mut images);
            let mut world = World::new();
            spawn_background(&mut world.commands(), &bg, &level, Vec2::ZERO);
            world.flush();
            let mut layers = world
                .query_filtered::<(&ParallaxLayer, &Sprite), Without<crate::vfx::SwayingFoliage>>();
            let mut total = 0;
            for d in &level.doodads {
                if !matches!(d.dtype, 79 | 83) {
                    continue;
                }
                let base = Vec2::new(d.x as f32, d.y as f32) * TILE;
                let (depth, piece) = &bg.by_name[&format!("fog_{}_{}", d.dtype, d.variation)];
                let here = |found: &(&ParallaxLayer, &Sprite)| {
                    found.0.base == base && found.1.image == piece.image
                };
                let fog: Vec<_> = layers.iter(&world).filter(here).collect();
                // Some levels have the same piece twice in one place.
                let same = |other: &&Doodad| {
                    (other.x, other.y, other.dtype, other.variation)
                        == (d.x, d.y, d.dtype, d.variation)
                };
                let twins = level.doodads.iter().filter(same).count();
                assert_eq!(fog.len(), twins, "{mission} {base}");
                let far = Vec2::new(900.0, 300.0);
                assert_eq!(fog[0].0.sprite_position(far, 0.0), base + piece.center);
                assert!((fog[0].0.z - backdrop_z(*depth)).abs() < 1.0);
                assert_eq!(fog[0].1.custom_size, Some(piece.size));
                // Only the picture of Hell has a bilinear filter.
                let linear = ImageSampler::linear();
                let is_smooth = images.get(&piece.image).unwrap().sampler == linear;
                assert_eq!(is_smooth, mission == 14, "{mission}");
                total += 1;
            }
            assert_eq!(total, wanted, "mission {mission}");
        }
    }

    /// `ThemeHolder.caveParallax1`..`3`: the same rocks in the forest and in the jungle.
    #[test]
    fn the_caves_have_their_own_rocks() {
        let root = crate::assets::local_assets_dir();
        for (mission, wanted) in [(15, 130), (17, 14), (21, 154)] {
            let level = crate::level::load_mission_level(&root, mission);
            let mut images = Assets::<Image>::default();
            let bg = L1Background::load_for_level(&root, &level, &mut images);
            let mut world = World::new();
            spawn_background(&mut world.commands(), &bg, &level, Vec2::ZERO);
            world.flush();
            let mut layers = world.query::<(&ParallaxLayer, &Sprite)>();
            let mut total = 0;
            for d in level.doodads.iter().filter(|d| CAVES.contains(&d.dtype)) {
                let (depth, piece) = &bg.by_name[&format!("cave_{}_{}", d.dtype, d.variation)];
                let base = Vec2::new(d.x as f32, d.y as f32) * TILE;
                let here = |found: &(&ParallaxLayer, &Sprite)| {
                    found.0.base == base && found.1.image == piece.image
                };
                let (layer, sprite) = layers.iter(&world).find(here).unwrap();
                assert_eq!(sprite.custom_size, Some(piece.size));
                assert_eq!(layer.factor, piece.parallax);
                assert!((layer.z - backdrop_z(*depth)).abs() < 1.0, "{base}");
                // Behind the trees and before the forest.
                assert!(
                    layer.z < Z_TREES_BG + 1.0 && layer.z > Z_PARALLAX1,
                    "{base}"
                );
                let picture = images.get(&piece.image).unwrap();
                let pixels = picture.data.as_ref().unwrap();
                assert!(pixels.chunks(4).any(|pixel| pixel[3] > 0), "{base}");
                total += 1;
            }
            assert_eq!(total, wanted, "mission {mission}");
            let factors =
                ["cave_60_0", "cave_61_0", "cave_62_1"].map(|name| bg.by_name[name].1.parallax.x);
            assert_eq!(factors, [0.1, 0.2, 0.33]);
        }
    }

    #[test]
    fn the_depth_of_a_backdrop_keeps_the_order_of_the_original() {
        assert_eq!(backdrop_z(46.0), Z_BUSHES_BG);
        assert_eq!(backdrop_z(60.0), Z_PARALLAX2);
        // The crowds are between the bushes and the trees.
        assert_eq!(backdrop_z(47.0), -260.0);
        let depths = [47.0, 47.2, 52.8, 54.5, 57.4, 61.0, 62.0].map(backdrop_z);
        assert!(depths.is_sorted_by(|a, b| a > b), "{depths:?}");
    }

    #[test]
    fn a_lightning_lights_the_clouds() {
        let mut images = Assets::<Image>::default();
        let [dark, lit] = [0; 2].map(|_| images.add(Image::default()));
        let meta = LevelMeta {
            weather: 3,
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(Weather::new(BiomeTheme::Forest, &meta))
            .add_systems(Update, light_clouds);
        let looks = Looks::new(vec![], Some(lit.clone()));
        let sprite = Sprite::from_image(dark.clone());
        let cloud = app.world_mut().spawn((sprite, looks)).id();
        let mut shown = |strike: f32| {
            let mut weather = app.world_mut().resource_mut::<Weather>();
            weather.lightning(strike);
            app.update();
            app.world().get::<Sprite>(cloud).unwrap().image.clone()
        };
        assert_eq!(shown(0.0), dark);
        assert_eq!(shown(2.1), lit);
        assert_eq!(shown(0.01), lit);
        assert_eq!(shown(0.1), dark);
    }

    #[test]
    fn parallax_formula_matches_follow_controller_math() {
        let layer = ParallaxLayer {
            base: Vec2::new(400.0, 200.0),
            factor: Vec2::new(0.5, 0.25),
            center: Vec2::new(10.0, -5.0),
            z: 0.0,
        };
        // At the setup camera position C0, originalPos = P + (C0 - P) * factor.
        let c0 = Vec2::new(227.0, 168.0);
        let expected_at_c0 = layer.base + (c0 - layer.base) * layer.factor + layer.center;
        assert_eq!(layer.sprite_position(c0, 0.0), expected_at_c0);
        // Moving the camera by d moves the layer by d * factor.
        let c1 = c0 + Vec2::new(100.0, -40.0);
        assert_eq!(
            layer.sprite_position(c1, 0.0),
            expected_at_c0 + Vec2::new(50.0, -10.0)
        );
        // ParallaxXOffset shifts x by offset / factor.x.
        assert_eq!(
            layer.sprite_position(c0, 20.0),
            expected_at_c0 + Vec2::new(40.0, 0.0)
        );
    }

    #[test]
    fn scatter_rng_stays_in_unit_interval() {
        let mut rng = Lcg(0x4252_4F46_4F52_4345);
        for _ in 0..1000 {
            let v = rng.unit();
            assert!((0.0..1.0).contains(&v), "value {v} out of range");
        }
    }
}
