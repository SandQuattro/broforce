//! End-to-end tests for Panama Mission 2 (`Prelude`,
//! `WM_AlienMission1(mouse)[1]` -> `level_panama_prelude`): `205x41` Overcast
//! Jungle aftermath with 35 `"Dead"` mooks silenced via `Call::QuietDeath`,
//! Vault blocks (`FG 50`/`BG 51`), 21 boulders, 10 alien worms, zipline, Rocket
//! Tank, `"Fade Music"` (`LevelEvent(12)`), and `"Call Helicopter"` extraction
//! via `TriggerActionDef::CallHelicopter` (`LevelEventActionType.CallHelicopter`).

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::spawn_interactive_and_bosses;
use crate::cutscene::CutsceneState;
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, Mook, MookCorpse, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, TriggerActionDef, load_mission_level};
use crate::parallax::{ParallaxCamera, TILE};
use crate::scenes::Call;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::weather::{Sky, Weather};
use crate::ziplines::Ziplines;

fn panama_prelude_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_prelude")
        .expect("level_panama_prelude must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_panama_prelude_loads_overcast_aftermath_boulders_vault_and_triggers() {
    let root = local_assets_dir();
    let idx = panama_prelude_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (205, 41));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.weather, 6, "WeatherType.Overcast");
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.bloom, Some((0.5954, 1.0)));
    assert!(!level.meta.ammo_crates);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::Overcast));
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(Lut::Rainy, Lut::Rainy, 1.0, Vec3::ONE))
    );

    let grid = TerrainGrid::from_level(&level);
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 13 | 22 | 50 | 76))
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

    // Verify Start trigger has 35 QuietDeath calls and Call Helicopter trigger has CallHelicopter(172, 11).
    let quiet_deaths = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| {
            matches!(
                a,
                TriggerActionDef::Call {
                    function: Call::QuietDeath,
                    ..
                }
            )
        })
        .count();
    assert_eq!(quiet_deaths, 35, "35 tagged Dead mooks receive QuietDeath");
    assert!(level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::CallHelicopter {
                col: 172,
                row: 11,
                ..
            }
        )
    }));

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
    assert_eq!(world.query::<&Mook>().iter(world).count(), 35);
    assert_eq!(world.resource::<Ziplines>().0.len(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&PureEvil>().iter(world).count(),
        0,
        "Prelude ends via CallHelicopter trigger, not Satan"
    );
}

#[test]
fn panama_prelude_quiet_death_slays_all_35_mooks_and_call_helicopter_summons_extraction() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, panama_prelude_index());
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let weather = Weather::new(level.biome_theme(), &level.meta);

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
    app.insert_resource(time);
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
    }
    app.world_mut().flush();
    assert_eq!(
        app.world_mut().query::<&Mook>().iter(app.world()).count(),
        35
    );

    app.insert_resource(sprites);
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(weather);
    app.insert_resource(ExtractionState::default());
    app.insert_resource(level);
    app.insert_resource(TriggerRuntime::default());
    app.add_message::<LevelCue>();
    app.add_systems(Update, update_triggers);

    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(10.0 * TILE, 10.0 * TILE, 0.0),
    ));
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(10.0 * TILE, 10.0 * TILE)),
            Transform::from_xyz(10.0 * TILE, 10.0 * TILE, 0.0),
        ))
        .id();

    // 1) Trigger "Start" (OnScreen [0,0]..[61,27]) executes QuietDeath on all 35 tagged mooks.
    app.update();
    assert_eq!(
        app.world_mut().query::<&Mook>().iter(app.world()).count(),
        0,
        "all 35 Dead mooks must be silently turned into corpses"
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .count(),
        35,
        "35 silent corpses spawned on the ground"
    );
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Inactive
    );

    // 2) Trigger "Call Helicopter" (Area [172,8]..[175,13]) calls the helicopter at (172, 11).
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(173.0 * TILE, 11.0 * TILE, 0.0);
    app.update();
    let extraction = app.world().resource::<ExtractionState>();
    assert_eq!(extraction.phase, ExtractionPhase::Called);
    let order = extraction.order.expect("HeliOrder must be queued");
    assert_eq!(order.pickup, Vec2::new(172.0 * TILE, 11.0 * TILE));
}
