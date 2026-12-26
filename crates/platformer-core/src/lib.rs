//! Reusable 2D platformer building blocks on top of Bevy.

pub mod assets;
pub mod camera;
pub mod curve;
pub mod json;
pub mod ldtk;
pub mod tiled;
pub mod tilemap;

use bevy::prelude::*;

use crate::assets::PngAssetCache;
use crate::camera::CameraShake;
use crate::tilemap::TileMapDirty;

/// System sets shared by the platformer systems.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CoreSystemSet {
    HotReload,
    Input,
    Interact,
    Cutscene,
    Physics,
    Camera,
}

/// Registers the core resources. Runs without render or audio plugins.
pub struct PlatformerCorePlugin;

impl Plugin for PlatformerCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Time>()
            .init_resource::<TileMapDirty>()
            .init_resource::<CameraShake>()
            .init_resource::<PngAssetCache>();
    }
}
