//! Mission 1 background reconstruction, matching the original prefabs and
//! `ParallaxFollow` / `Map.SetupBlocksCoroutine` / `Map.PlaceDoodad` rules.
//!
//! World units are the original Unity units: one map cell is 16×16 units and
//! the camera always shows 454 units horizontally (`CameraController.DefaultHalfWidth = 227`).

use bevy::prelude::*;

use crate::assets::{L1Background, L1Piece};
use crate::level::Doodad;

pub const TILE: f32 = 16.0;
/// `CameraController.DefaultHalfWidth`: horizontal half extent in world units.
pub const VIEW_HALF_WIDTH: f32 = 227.0;

/// Initial follow-camera position for `Level1a`:
/// `SortOfFollow.ForcePosition(Map.FindStartLocation())` clamps x to 227 and
/// starts at the y returned by the top-surface scan (168).
pub const START_CAMERA: Vec2 = Vec2::new(VIEW_HALF_WIDTH, 168.0);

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

/// Bevy sorts 2D sprites by z only with an unstable sort; a per-sprite z
/// offset keeps overlapping parallax pieces in deterministic spawn order.
const Z_UNIQUE_STEP: f32 = 1e-4;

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

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    base: Vec2,
    z: f32,
    camera: Vec2,
    follow: bool,
    seq: &mut u32,
) {
    let z = z + (*seq as f32) * Z_UNIQUE_STEP;
    *seq += 1;
    let sprite = Sprite {
        image: piece.image.clone(),
        custom_size: Some(piece.size),
        ..default()
    };
    if follow && (piece.parallax.x != 0.0 || piece.parallax.y != 0.0) {
        let layer = ParallaxLayer {
            base,
            factor: piece.parallax,
            center: piece.center,
            z,
        };
        let pos = layer.sprite_position(camera, 0.0);
        commands.spawn((sprite, Transform::from_xyz(pos.x, pos.y, z), layer));
    } else {
        let pos = Vec2::new(base.x + piece.center.x, base.y + piece.center.y);
        let pivot = Vec2::new(base.x, base.y - TILE * 0.5);
        commands.spawn((
            sprite,
            Transform::from_xyz(pos.x, pos.y, z),
            crate::vfx::SwayingFoliage::new(pos, pivot, z),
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
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn unit(&mut self) -> f32 {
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
    doodads: &[Doodad],
    camera: Vec2,
) {
    let mut seq = 0u32;
    // Sky: instantiated at (0, 600) then `SetFollow(followCamera)` with factor (1, 1).
    if let Some(sky) = &bg.sky {
        let z = Z_SKY + (seq as f32) * Z_UNIQUE_STEP;
        seq += 1;
        let layer = ParallaxLayer {
            base: Vec2::new(0.0, 600.0),
            factor: sky.parallax,
            center: sky.center,
            z,
        };
        let pos = layer.sprite_position(camera, 0.0);
        commands.spawn((
            Sprite {
                image: sky.image.clone(),
                custom_size: Some(sky.size),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, z),
            layer,
        ));
    }

    // Original scatters `parallaxClouds` with `UnityEngine.Random.value`,
    // which is time-seeded and reshuffles the visible clouds on every level
    // load. Seed our LCG the same way instead of pinning one layout forever.
    let mut rng = Lcg::new(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x4252_4F46_4F52_4345),
    );
    spawn_scatter_clouds(commands, &bg.parallax_clouds, camera, &mut rng, &mut seq);

    for d in doodads {
        let (list, z): (&[L1Piece], f32) = match d.dtype {
            15 => (&bg.parallax3, Z_PARALLAX3),
            16 => (&bg.parallax2, Z_PARALLAX2),
            17 => (&bg.parallax1, Z_PARALLAX1),
            18 => (&bg.clouds, Z_CLOUDS),
            19 => (&bg.trees_background, Z_TREES_BG),
            20 => (&bg.tree_bushes_background, Z_BUSHES_BG),
            41 => (&bg.foliage_background, Z_FOLIAGE_BG),
            _ => continue,
        };
        if list.is_empty() {
            continue;
        }
        let idx = d.variant_index(list.len());
        let piece = &list[idx];
        let base = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        // Parallax3/2/1 and Cloud call SetFollow explicitly; foliage's prefab
        // ParallaxFollow starts from SortOfFollow; both follow the camera.
        // TreeBackground and TreeBushBackground are static prefabs.
        spawn_piece(commands, piece, base, z, camera, true, &mut seq);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut rng = Lcg::new(0x4252_4F46_4F52_4345);
        for _ in 0..1000 {
            let v = rng.unit();
            assert!((0.0..1.0).contains(&v), "value {v} out of range");
        }
    }
}
