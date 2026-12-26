use bevy::prelude::*;
use platformer_core::PlatformerCorePlugin;
use platformer_core::assets::PngAssetCache;
use platformer_core::camera::CameraShake;
use platformer_core::tilemap::TileMapDirty;

#[test]
fn plugin_updates_headless_app_without_a_map() {
    let mut app = App::new();
    app.add_plugins(PlatformerCorePlugin);

    app.update();
    app.update();

    let world = app.world();
    assert!(world.contains_resource::<Time>());
    assert!(world.contains_resource::<TileMapDirty>());
    assert!(world.contains_resource::<CameraShake>());
    assert!(world.contains_resource::<PngAssetCache>());
}
