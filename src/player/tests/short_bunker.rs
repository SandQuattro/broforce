//! End-to-end tests for Ukraine Mission 1 (`Short Bunker`,
//! `WM_KazakhstanRainy(mouse)[0]` -> `level_short_bunker`): `117x75` Forest
//! mission transitioning from `Day` (`Lut::Chernobyl`) to `Overcast` + `Drizzle`
//! (`Lut::Rainy`), with 2 `WallOfGuns` turrets (including reversed variation 9),
//! 2 `MookDoor`s, a `MookTruck`, zipline, 3 scouts, 3 cages, and hilltop Satan.

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::{WallOfGunsTurret, spawn_interactive_and_bosses};
use crate::cutscene::CutsceneState;
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory, load_mission_level};
use crate::mook_doors::MookDoor;
use crate::parallax::{ParallaxCamera, TILE};
use crate::save::CampaignProgress;
use crate::scout::Scout;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::weather::{Sky, Weather};
use crate::world_map::progress::next_mission;
use crate::ziplines::Ziplines;

fn short_bunker_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_short_bunker")
        .expect("level_short_bunker must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_short_bunker_loads_forest_bunker_turrets_zipline_and_entities() {
    let root = local_assets_dir();
    let idx = short_bunker_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (117, 75));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.weather, 2, "WeatherType.Day");
    assert_eq!(level.meta.ambience, 1, "silent start ambience");
    assert_eq!(level.meta.spawn_mode, 0, "HeroSpawnMode::Default");
    assert_eq!(level.meta.bloom, Some((0.2046, 1.325)));
    assert!(level.meta.ammo_crates);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::Day));
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::Chernobyl,
            Lut::Chernobyl,
            1.0,
            Vec3::ONE
        ))
    );
    assert_eq!(
        Sky::later(&level),
        vec![Sky::Overcast],
        "Weather trigger shifts Forest Day -> Overcast"
    );

    let grid = TerrainGrid::from_level(&level);
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 13 | 22 | 40))
    {
        let (list, _) = prefabs(d.dtype, &grid).unwrap();
        assert!(
            d.variation < list.len() as i32,
            "decor {} {} at ({}, {}) exceeds table len {}",
            d.dtype,
            d.variation,
            d.x,
            d.y,
            list.len()
        );
    }

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::load(&root, &mut images);
    let mut app = App::new();
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
        spawn_interactive_and_bosses(&mut commands, &interactive, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    let turrets: Vec<bool> = world
        .query_filtered::<&Sprite, With<WallOfGunsTurret>>()
        .iter(world)
        .map(|s| s.flip_x)
        .collect();
    assert_eq!(
        turrets,
        vec![false, true],
        "WallOfGuns var 0 (normal) + var 9 (reversed)"
    );
    assert_eq!(world.query::<&MookDoor>().iter(world).count(), 2);
    assert_eq!(world.query::<&Scout>().iter(world).count(), 3);
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Bazooka)
            .count(),
        1
    );
    assert_eq!(world.resource::<Ziplines>().0.len(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
}

#[test]
fn short_bunker_weather_trigger_switches_forest_to_overcast_drizzle() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, short_bunker_index());
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let weather = Weather::new(level.biome_theme(), &level.meta);

    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
    app.insert_resource(time);
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(weather);
    app.insert_resource(level);
    app.insert_resource(TriggerRuntime::default());
    app.add_message::<LevelCue>();
    app.add_systems(Update, update_triggers);

    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(60.0 * TILE, 20.0 * TILE, 0.0),
    ));
    app.world_mut().spawn((
        Player::standing(Vec2::new(60.0 * TILE, 20.0 * TILE)),
        Transform::from_xyz(60.0 * TILE, 20.0 * TILE, 0.0),
    ));

    app.update();
    assert_eq!(
        app.world().resource::<Weather>().sky,
        Some(Sky::Overcast),
        "Area trigger [59,4]..[61,40] must shift sky to Overcast"
    );
}

#[test]
fn ukraine_world_map_plays_short_bunker_before_turrets_and_goliath() {
    let short_bunker = short_bunker_index();
    let bunker_islands = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_bunker_islands")
        .unwrap();
    let turrets = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_turrets")
        .unwrap();
    let goliath = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_goliath")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(
        next_mission(Territory::Ukraine, &progress),
        Some(short_bunker)
    );
    progress.mark_completed(short_bunker);
    assert_eq!(
        next_mission(Territory::Ukraine, &progress),
        Some(bunker_islands)
    );
    progress.mark_completed(bunker_islands);
    assert_eq!(next_mission(Territory::Ukraine, &progress), Some(turrets));
    progress.mark_completed(turrets);
    assert_eq!(next_mission(Territory::Ukraine, &progress), Some(goliath));
    progress.mark_completed(goliath);
    assert_eq!(next_mission(Territory::Ukraine, &progress), None);
}
