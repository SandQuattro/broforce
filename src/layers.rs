//! Broforce camera layer setup backed by [`platformer_core::layers`].
//!
//! Splits rendering into `Backdrop`, `World`, `Front`, and `Overlay` cameras so
//! weather color grading affects only the world and bloom never touches HUD
//! overlays.

use bevy::camera::RenderTarget;
use bevy::prelude::*;
pub use platformer_core::layers::{Layer, LayerDepths, OffStage, OverlayCamera, WorldCamera};
use platformer_core::layers::{LayersPlugin as CoreLayersPlugin, spawn_layer_cameras};

use crate::parallax::Z_BUSHES_BG;

/// Everything below `Z_BUSHES_BG` and its neighbours is behind the world.
const Z_WORLD: f32 = Z_BUSHES_BG - 5.0;
/// The bullets, puffs, and flames.
pub const Z_FRONT: f32 = -85.5;
/// The interface and all that covers the picture lie from here on.
pub const Z_OVERLAY: f32 = 500.0;

pub const BROFORCE_LAYER_DEPTHS: LayerDepths = LayerDepths {
    world: Z_WORLD,
    front: Z_FRONT,
    overlay: Z_OVERLAY,
};

/// The cameras around `front`, the one of the effects.
pub fn spawn_other_cameras(
    commands: &mut Commands,
    front: Entity,
    projection: &Projection,
    target: Option<&RenderTarget>,
) {
    spawn_layer_cameras(commands, front, projection, target);
}

pub struct LayersPlugin;

impl Plugin for LayersPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(CoreLayersPlugin::new(BROFORCE_LAYER_DEPTHS));
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::visibility::RenderLayers;

    use super::*;
    use crate::doodads::Z_ENEMY_BULLET;
    use crate::parallax::{Z_SKY, Z_TREES_BG};
    use crate::player::{Z_BULLET, Z_PLAYER};
    use crate::terrain::{Z_BACKWALL, Z_TERRAIN};
    use crate::vfx::Z_VFX;

    #[test]
    fn every_picture_goes_to_the_camera_of_its_depth() {
        let mut app = App::new();
        app.add_plugins((TransformPlugin, LayersPlugin));
        let spawn = |app: &mut App, z: f32| {
            let place = Transform::from_xyz(0.0, 0.0, z);
            app.world_mut().spawn((Sprite::default(), place)).id()
        };
        let wanted = [
            (Z_SKY, Layer::Backdrop),
            (Z_TREES_BG, Layer::Backdrop),
            (Z_BUSHES_BG, Layer::World),
            (Z_BACKWALL, Layer::World),
            (Z_TERRAIN, Layer::World),
            (Z_PLAYER, Layer::World),
            (Z_BULLET, Layer::Front),
            (Z_ENEMY_BULLET, Layer::Front),
            (Z_VFX, Layer::Front),
            (Z_OVERLAY, Layer::Overlay),
        ];
        let sprites = wanted.map(|(z, _)| spawn(&mut app, z));
        app.update();
        let mask = |app: &App, sprite: Entity| {
            let mask = app.world().get::<RenderLayers>(sprite).cloned();
            mask.unwrap_or_default()
        };
        for (sprite, (z, layer)) in sprites.into_iter().zip(wanted) {
            assert_eq!(mask(&app, sprite), layer.mask(), "z {z}");
        }

        // A picture may change its depth.
        let moved = sprites[0];
        let mut place = app.world_mut().get_mut::<Transform>(moved).unwrap();
        place.translation.z = Z_PLAYER;
        app.update();
        assert_eq!(mask(&app, moved), Layer::World.mask());

        // What is off stage is left alone.
        let off = app
            .world_mut()
            .spawn((Sprite::default(), Transform::from_xyz(0.0, 0.0, Z_SKY)))
            .insert(OffStage)
            .id();
        app.update();
        assert_eq!(mask(&app, off), Layer::World.mask());
    }
}
