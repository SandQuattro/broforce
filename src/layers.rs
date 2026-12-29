//! The cameras of the original draw the picture in turn, each its own layers:
//! the sky with the parallax, the world, the effects, and the interface. The
//! weather colours only the world, and the glow does not touch the interface.
//!
//! `ParallaxCamera` is the camera of the effects; the others are its children
//! and draw into the same picture.

use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{CameraOutputMode, RenderTarget};
use bevy::prelude::*;
use bevy::transform::TransformSystems;

use crate::parallax::Z_BUSHES_BG;

/// Everything below `Z_BUSHES_BG` and its neighbours is behind the world.
const Z_WORLD: f32 = Z_BUSHES_BG - 5.0;
/// The bullets, puffs, and flames.
pub const Z_FRONT: f32 = -85.5;
/// The interface and all that covers the picture lie from here on.
pub const Z_OVERLAY: f32 = 500.0;

/// The order of the cameras and the numbers of their layers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// Without `RenderLayers` everything belongs here.
    World,
    Backdrop,
    Front,
    Overlay,
}

impl Layer {
    fn at(z: f32) -> Self {
        match z {
            z if z < Z_WORLD => Self::Backdrop,
            z if z < Z_FRONT => Self::World,
            z if z < Z_OVERLAY => Self::Front,
            _ => Self::Overlay,
        }
    }

    pub fn mask(self) -> RenderLayers {
        RenderLayers::layer(self as usize)
    }

    /// Only the last camera writes the finished picture.
    pub fn camera(self) -> Camera {
        let order = match self {
            Self::Backdrop => 0,
            Self::World => 1,
            Self::Front => 2,
            Self::Overlay => 3,
        };
        Camera {
            order,
            clear_color: match self {
                Self::Backdrop => ClearColorConfig::Default,
                _ => ClearColorConfig::None,
            },
            output_mode: match self {
                Self::Overlay => CameraOutputMode::default(),
                _ => CameraOutputMode::Skip,
            },
            ..default()
        }
    }
}

/// The camera whose picture the weather colours.
#[derive(Component)]
pub struct WorldCamera;

/// The camera of the interface and of the cutscene cards.
#[derive(Component)]
pub struct OverlayCamera;

/// A picture of the world map, which has cameras and layers of its own.
#[derive(Component)]
pub struct OffStage;

/// The cameras around `front`, the one of the effects.
pub fn spawn_other_cameras(
    commands: &mut Commands,
    front: Entity,
    projection: &Projection,
    target: Option<&RenderTarget>,
) {
    let mut spawn = |layer: Layer| {
        let look = (Camera2d, layer.camera(), layer.mask(), Msaa::Off);
        let mut camera = commands.spawn((look, projection.clone(), ChildOf(front)));
        if let Some(target) = target {
            camera.insert(target.clone());
        }
        camera.id()
    };
    spawn(Layer::Backdrop);
    let (world, overlay) = (spawn(Layer::World), spawn(Layer::Overlay));
    commands.entity(world).insert(WorldCamera);
    commands.entity(overlay).insert(OverlayCamera);
}

pub struct LayersPlugin;

impl Plugin for LayersPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            sort_into_layers
                .after(TransformSystems::Propagate)
                .before(VisibilitySystems::CheckVisibility),
        );
    }
}

/// Gives every picture to the camera of its depth.
#[allow(clippy::type_complexity)]
fn sort_into_layers(
    mut commands: Commands,
    drawn: Query<
        (Entity, &GlobalTransform, Option<&RenderLayers>),
        (
            Or<(With<Sprite>, With<Mesh2d>, With<Text2d>)>,
            Changed<GlobalTransform>,
            Without<OffStage>,
        ),
    >,
) {
    for (entity, place, current) in &drawn {
        let mask = Layer::at(place.translation().z).mask();
        if *current.unwrap_or(&Layer::World.mask()) != mask {
            commands.entity(entity).try_insert(mask);
        }
    }
}

#[cfg(test)]
mod tests {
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
    }

    #[test]
    fn the_cameras_draw_one_picture_in_turn() {
        let mut app = App::new();
        let front = app.world_mut().spawn(Layer::Front.camera()).id();
        let projection = Projection::Orthographic(OrthographicProjection::default_2d());
        spawn_other_cameras(&mut app.world_mut().commands(), front, &projection, None);
        app.world_mut().flush();
        let mut cameras = app.world_mut().query::<(Entity, &Camera)>();
        let mut cameras: Vec<_> = cameras.iter(app.world()).collect();
        cameras.sort_by_key(|(_, camera)| camera.order);
        let world = app.world();
        assert_eq!(cameras.len(), 4);
        assert!(world.get::<WorldCamera>(cameras[1].0).is_some());
        assert_eq!(cameras[2].0, front);
        assert!(world.get::<OverlayCamera>(cameras[3].0).is_some());
        let skips = |camera: &Camera| matches!(camera.output_mode, CameraOutputMode::Skip);
        assert!(cameras[..3].iter().all(|(_, camera)| skips(camera)));
        assert!(!skips(cameras[3].1));
    }
}
