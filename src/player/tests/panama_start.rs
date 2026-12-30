//! End-to-end tests for Panama Mission 1 (`Start`,
//! `WM_AlienMission1(mouse)[0]` -> `level_panama_start`): `179x76` Jungle
//! village with `HutScaffolding`/`ThatchRoof`, 2 Jungle villagers (`MAN`/`WOMAN`),
//! 2 pigs, 3 crucifixes (2 live `Torture DoodadCrucifix` + 1 skeleton), `Overcast`
//! and `Drizzle` weather trigger, and the `"Zoom Crucifix"` cutscene
//! (`SatanCaptor` laughing via `Order::Special` and `DestroyCharacter` cleanup).

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::spawn_interactive_and_bosses;
use crate::cross::Cross;
use crate::cutscene::CutsceneState;
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerActionDef, load_mission_level,
};
use crate::parallax::{ParallaxCamera, TILE};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Call, Order, Role};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::villagers::{Captive, Villager};
use crate::weather::{Sky, Weather};
use crate::world_map::progress::next_mission;

fn panama_start_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_start")
        .expect("level_panama_start must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_panama_start_loads_village_crucifixes_pigs_and_cutscene_triggers() {
    let root = local_assets_dir();
    let idx = panama_start_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (179, 76));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.weather, 1);
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.bloom, Some((0.5014, 1.0)));
    assert!(level.meta.ammo_crates);

    assert_eq!(
        Sky::later(&level),
        vec![Sky::Overcast],
        "Weather trigger shifts Jungle to Overcast"
    );

    let grid = TerrainGrid::from_level(&level);
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 13 | 22 | 50 | 51))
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

    // Verify `"Zoom Crucifix"` extracted Satan's `special:2.0` laugh order and
    // all three `DestroyCharacter` calls.
    let zoom = &level.triggers[0];
    assert!(zoom.actions.iter().any(|a| {
        matches!(
            a,
            TriggerActionDef::Orders { cell: (126, 15), orders, .. }
                if orders.contains(&Order::Special(2.0))
        )
    }));
    let destroy_calls = zoom
        .actions
        .iter()
        .filter(|a| {
            matches!(
                a,
                TriggerActionDef::Call {
                    function: Call::DestroyUnit,
                    ..
                }
            )
        })
        .count();
    assert_eq!(
        destroy_calls, 3,
        "SatanCaptor + MookCaptor1 + MookCaptor2 DestroyCharacter calls"
    );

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
    assert_eq!(
        world.query::<&Cross>().iter(world).count(),
        3,
        "2 live crucifixes + 1 skeleton crucifix"
    );
    assert_eq!(
        world.query::<&Captive>().iter(world).count(),
        2,
        "2 live crucified villagers"
    );
    assert_eq!(
        world.query::<&Villager>().iter(world).count(),
        2,
        "2 free Jungle villagers"
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Pig)
            .count(),
        2,
        "2 Jungle pigs"
    );
    assert_eq!(
        world.query::<&PureEvil>().iter(world).count(),
        2,
        "SatanCaptor + finale Satan"
    );
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 2);
}

#[test]
fn panama_start_zoom_crucifix_orders_and_destroys_captors_and_switches_weather() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, panama_start_index());
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let weather = Weather::new(level.biome_theme(), &level.meta);

    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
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
        Transform::from_xyz(80.0 * TILE, 15.0 * TILE, 0.0),
    ));
    let satan = app
        .world_mut()
        .spawn((Role((126, 15)), Transform::default()))
        .id();
    let mook1 = app
        .world_mut()
        .spawn((Role((127, 15)), Transform::default()))
        .id();
    let mook2 = app
        .world_mut()
        .spawn((Role((131, 15)), Transform::default()))
        .id();
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(80.0 * TILE, 15.0 * TILE)),
            Transform::from_xyz(80.0 * TILE, 15.0 * TILE, 0.0),
        ))
        .id();

    // 1) Weather trigger at [79,8]..[82,23] shifts sky to Overcast.
    app.update();
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));

    // 2) Zoom Crucifix trigger at [95,9]..[100,25] orders Satan & mooks, then despawns them at t=8.8s.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(97.0 * TILE, 15.0 * TILE, 0.0);
    app.update();
    assert!(app.world().entity(satan).contains::<Acting>());
    assert!(app.world().entity(mook2).contains::<Acting>());

    // After 0.6s (18 frames at 30 Hz), MookCaptor1 gets its delayed orders (t=0.5s).
    for _ in 0..18 {
        app.update();
    }
    assert!(app.world().entity(mook1).contains::<Acting>());

    // After 9.0s total (270 frames > 8.8s), DestroyCharacter despawns all three captors.
    for _ in 0..270 {
        app.update();
    }
    assert!(app.world().get_entity(satan).is_err());
    assert!(app.world().get_entity(mook1).is_err());
    assert!(app.world().get_entity(mook2).is_err());
}

#[test]
fn panama_world_map_plays_start_before_sandworm_boss() {
    let start = panama_start_index();
    let prelude = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_prelude")
        .unwrap();
    let aliens = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_aliens")
        .unwrap();
    let facehuggers = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_facehuggers")
        .unwrap();
    let cliff = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_cliff")
        .unwrap();
    let sandworm = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_sandworm")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(next_mission(Territory::Panama, &progress), Some(start));
    progress.mark_completed(start);
    assert_eq!(next_mission(Territory::Panama, &progress), Some(prelude));
    progress.mark_completed(prelude);
    assert_eq!(next_mission(Territory::Panama, &progress), Some(aliens));
    progress.mark_completed(aliens);
    assert_eq!(
        next_mission(Territory::Panama, &progress),
        Some(facehuggers)
    );
    progress.mark_completed(facehuggers);
    assert_eq!(next_mission(Territory::Panama, &progress), Some(cliff));
    progress.mark_completed(cliff);
    assert_eq!(next_mission(Territory::Panama, &progress), Some(sandworm));
    progress.mark_completed(sandworm);
    assert_eq!(next_mission(Territory::Panama, &progress), None);
}
