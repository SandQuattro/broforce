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
pub const Z_SKY: f32 = -320.0;
pub const Z_CLOUD_SCATTER: f32 = -300.0;
pub const Z_PARALLAX3: f32 = -260.0;
pub const Z_CLOUDS: f32 = -240.0;
pub const Z_PARALLAX2: f32 = -210.0;
pub const Z_PARALLAX1: f32 = -190.0;
pub const Z_FOLIAGE_BG: f32 = -175.0;
pub const Z_TREES_BG: f32 = -165.0;
pub const Z_BUSHES_BG: f32 = -155.0;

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
        let drift = offset_x / self.factor.x.max(f32::EPSILON);
        self.base * (Vec2::ONE - self.factor)
            + camera * self.factor
            + self.center
            + Vec2::new(drift, 0.0)
    }
}

/// Deterministic stand-in for Unity `Random.Range` when a doodad variation is
/// `-1` or out of range. The original picks randomly per load; layout and
/// distributions match.
fn variation_index(d: &Doodad, len: usize) -> usize {
    if len <= 1 {
        return 0;
    }
    if d.variation >= 0 && (d.variation as usize) < len {
        return d.variation as usize;
    }
    let mut h = (d.x as u32).wrapping_mul(374_761_393)
        ^ (d.y as u32).wrapping_mul(668_265_263)
        ^ (d.dtype as u32).wrapping_mul(2_246_822_519);
    h ^= h >> 13;
    h = h.wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as usize) % len
}

fn spawn_piece(
    commands: &mut Commands,
    piece: &L1Piece,
    base: Vec2,
    z: f32,
    camera: Vec2,
    follow: bool,
) {
    let sprite = Sprite {
        image: piece.image.clone(),
        custom_size: Some(piece.size),
        ..default()
    };
    if follow && piece.parallax.x != 0.0 {
        let layer = ParallaxLayer {
            base,
            factor: piece.parallax,
            center: piece.center,
            z,
        };
        let pos = layer.sprite_position(camera, 0.0);
        commands.spawn((sprite, Transform::from_xyz(pos.x, pos.y, z), layer));
    } else {
        commands.spawn((
            sprite,
            Transform::from_xyz(base.x + piece.center.x, base.y + piece.center.y, z),
        ));
    }
}

fn spawn_scatter_clouds(commands: &mut Commands, clouds: &[L1Piece], camera: Vec2, rng: &mut Lcg) {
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
    // Sky: instantiated at (0, 600) then `SetFollow(followCamera)` with factor (1, 1).
    if let Some(sky) = &bg.sky {
        let layer = ParallaxLayer {
            base: Vec2::new(0.0, 600.0),
            factor: sky.parallax,
            center: sky.center,
            z: Z_SKY,
        };
        let pos = layer.sprite_position(camera, 0.0);
        commands.spawn((
            Sprite {
                image: sky.image.clone(),
                custom_size: Some(sky.size),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_SKY),
            layer,
        ));
    }

    let mut rng = Lcg::new(0x4252_4F46_4F52_4345);
    spawn_scatter_clouds(commands, &bg.parallax_clouds, camera, &mut rng);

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
        let idx = variation_index(d, list.len());
        let piece = &list[idx];
        let base = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        // Parallax3/2/1 and Cloud call SetFollow explicitly; foliage's prefab
        // ParallaxFollow starts from SortOfFollow; both follow the camera.
        // TreeBackground and TreeBushBackground are static prefabs.
        spawn_piece(commands, piece, base, z, camera, true);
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

/// Temporary debug camera pan for visual comparison against the original.
pub fn debug_move_camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut camera: Query<&mut Transform, With<ParallaxCamera>>,
) {
    let Ok(mut cam) = camera.single_mut() else {
        return;
    };
    let mut dir = Vec2::ZERO;
    if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA) {
        dir.x -= 1.0;
    }
    if keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD) {
        dir.x += 1.0;
    }
    if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        dir.y -= 1.0;
    }
    if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        dir.y += 1.0;
    }
    if dir != Vec2::ZERO {
        let dt = time.delta_secs().min(0.05);
        let pos = cam.translation.truncate() + dir.normalize() * 200.0 * dt;
        // Keep the debug view within the original Level1a bounds.
        let max_x = 76.0 * TILE - VIEW_HALF_WIDTH;
        let max_y = 38.0 * TILE - 100.0;
        cam.translation.x = pos.x.clamp(VIEW_HALF_WIDTH, max_x);
        cam.translation.y = pos.y.clamp(100.0, max_y);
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
    fn variation_uses_explicit_index_when_in_range() {
        let list = 3;
        let a = Doodad {
            x: 4,
            y: 7,
            dtype: 14,
            variation: 2,
        };
        assert_eq!(variation_index(&a, list), 2);
        let random = Doodad { variation: -1, ..a };
        assert!(variation_index(&random, list) < list);
        let out_of_range = Doodad { variation: 99, ..a };
        assert!(variation_index(&out_of_range, list) < list);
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
