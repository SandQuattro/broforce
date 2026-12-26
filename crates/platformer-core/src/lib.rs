//! Reusable 2D platformer building blocks on top of Bevy.

pub mod assets;
pub mod camera;
pub mod curve;
pub mod cutscene;
pub mod hot_reload;
pub mod interact;
pub mod json;
pub mod ldtk;
pub mod physics;
pub mod tiled;
pub mod tilemap;

use bevy::prelude::*;

use crate::assets::PngAssetCache;
use crate::camera::{CameraRig, CameraShake, update_platformer_camera};
use crate::cutscene::{
    CutsceneDirector, CutsceneFinishedEvent, CutsceneInput, CutsceneLibrary, PlayCutsceneEvent,
    start_cutscene_director, update_cutscene_director,
};
use crate::hot_reload::{HotReloadWatcher, ReloadEvent, poll_hot_reload};
use crate::interact::{
    DoorLockedEvent, EntitySpriteRegistry, Inventory, PendingSceneActions, PickupEvent,
    SceneActionEvent, clear_interact_inputs, dispatch_scene_actions, update_interactables,
    update_pickups, update_trigger_volumes,
};
use crate::physics::{
    MovingPlatforms, PhysicsClock, PhysicsConfig, step_fixed_simulation, sync_tilemap_visuals,
};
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

/// Registers the core resources, messages and systems. Runs without render or
/// audio plugins.
///
/// `Update` runs the [`CoreSystemSet`]s from `HotReload` to `Camera` in order;
/// games write their input in `Input`. Gameplay interactions, elevators and
/// bodies are paused while a cutscene plays. Files are reloaded only once a game
/// watches them through [`HotReloadWatcher`].
pub struct PlatformerCorePlugin;

impl Plugin for PlatformerCorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Time>()
            .init_resource::<TileMapDirty>()
            .init_resource::<CameraShake>()
            .init_resource::<CameraRig>()
            .init_resource::<PngAssetCache>()
            .init_resource::<PhysicsConfig>()
            .init_resource::<PhysicsClock>()
            .init_resource::<MovingPlatforms>()
            .init_resource::<EntitySpriteRegistry>()
            .init_resource::<Inventory>()
            .init_resource::<PendingSceneActions>()
            .init_resource::<CutsceneLibrary>()
            .init_resource::<CutsceneDirector>()
            .init_resource::<CutsceneInput>()
            .init_resource::<HotReloadWatcher>()
            .add_message::<ReloadEvent>()
            .add_message::<PickupEvent>()
            .add_message::<DoorLockedEvent>()
            .add_message::<PlayCutsceneEvent>()
            .add_message::<CutsceneFinishedEvent>()
            .add_message::<SceneActionEvent>()
            .configure_sets(
                Update,
                (
                    CoreSystemSet::HotReload,
                    CoreSystemSet::Input,
                    CoreSystemSet::Interact,
                    CoreSystemSet::Cutscene,
                    CoreSystemSet::Physics,
                    CoreSystemSet::Camera,
                )
                    .chain(),
            )
            .add_systems(Update, poll_hot_reload.in_set(CoreSystemSet::HotReload))
            .add_systems(
                Update,
                (
                    (
                        update_pickups,
                        update_interactables,
                        update_trigger_volumes,
                        dispatch_scene_actions,
                    )
                        .chain()
                        .run_if(no_cutscene_playing),
                    // Also during a cutscene, so that no press is queued.
                    clear_interact_inputs.after(dispatch_scene_actions),
                )
                    .in_set(CoreSystemSet::Interact),
            )
            .add_systems(
                Update,
                (
                    (start_cutscene_director, update_cutscene_director)
                        .chain()
                        .in_set(CoreSystemSet::Cutscene),
                    (step_fixed_simulation, sync_tilemap_visuals)
                        .chain()
                        .in_set(CoreSystemSet::Physics),
                    update_platformer_camera.in_set(CoreSystemSet::Camera),
                ),
            );
    }
}

fn no_cutscene_playing(director: Option<Res<CutsceneDirector>>) -> bool {
    !director.is_some_and(|director| director.is_active())
}
