//! End-to-end tests for South Korea Mission 4 (`Quiet City`,
//! `WM_City2(mouse)[3]` -> `level_quiet_city`): `160x88` DampCave City mission
//! with silent start ambience, Scout scripted `Look` scene, ziplines, captives,
//! vehicles, `FadeOutMusic` + `Weather(Ambience::City)` transition, and the
//! `Fade` exit trigger (`Walk` + `FadeToBlack(1.9s)` + `LevelEndSuccessSilent`).

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::MusicState;
use crate::bosses::spawn_interactive_and_bosses;
use crate::cutscene::CutsceneState;
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{LevelFade, leave_level};
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::grade::{Grade, Lut};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, CampaignState, TriggerActionDef, load_mission_level,
};
use crate::menu::{GameScreen, MenuState};
use crate::parallax::{ParallaxCamera, TILE};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Role};
use crate::scout::Scout;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::villagers::Captive;
use crate::weather::{Ambience, Weather};
use crate::world_map::progress::Journey;
use crate::ziplines::Ziplines;

fn quiet_city_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_quiet_city")
        .expect("level_quiet_city must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_quiet_city_loads_metadata_decor_and_entities_with_no_pure_evil() {
    let root = local_assets_dir();
    let idx = quiet_city_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (160, 88));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.ambience, 1, "silent start ambience");
    assert_eq!(level.meta.spawn_mode, 0, "HeroSpawnMode::Default");
    assert_eq!(level.spawn_tile, (5, 21));
    assert_eq!(level.meta.bloom, Some((0.4952, 1.0)));
    assert!(level.meta.ammo_crates);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::DampCaveCity,
            Lut::DampCaveCity,
            1.0,
            Vec3::ONE
        ))
    );
    assert_eq!(weather.ambience, None, "Quiet City starts without ambience");

    let grid = TerrainGrid::from_level(&level);
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 22 | 28 | 40 | 76 | 77 | 85 | 92))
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
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::SuicideBig)
            .count(),
        2,
        "2 MookSuicideBig bruisers"
    );
    assert_eq!(
        world
            .query_filtered::<(&Role, &MookExtra), With<Scout>>()
            .iter(world)
            .filter(|(role, ex)| role.0 == (23, 21) && ex.kind == MookKind::Scout)
            .count(),
        1,
        "Tagged Scout at (23, 21)"
    );
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3, "3 cages");
    assert_eq!(
        world.query::<&Captive>().iter(world).count(),
        4,
        "4 captured villagers"
    );
    assert!(
        world.resource::<Ziplines>().0.len() >= 5,
        "ziplines spawned"
    );
    assert_eq!(
        world.query::<&PureEvil>().iter(world).count(),
        0,
        "Quiet City ends via the Fade trigger, not Satan"
    );
}

#[test]
fn quiet_city_triggers_drive_scout_look_ambience_switch_and_fade_to_black_exit() {
    let root = local_assets_dir();
    let idx = quiet_city_index();
    let level = load_mission_level(&root, idx);
    let skyfortress = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_skyfortress")
        .unwrap();

    // Verify the three named triggers exist in the parsed level.
    assert!(level.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 27,
                    cutscene: 1900,
                    ..
                }
            )
        }) && tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 7,
                    cutscene: 1,
                    ..
                }
            )
        }) && tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::Walk {
                    col: 159,
                    row: 15,
                    ..
                }
            )
        })
    }));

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
    app.insert_resource(MissionFail::default());
    let mut progress = CampaignProgress::default();
    for id in [
        "level_korea_ziplines",
        "level_big_suicide",
        "level_grenadier_pit",
    ] {
        let i = CAMPAIGN_MISSIONS.iter().position(|m| m.id == id).unwrap();
        progress.mark_completed(i);
    }
    app.insert_resource(progress);
    app.insert_resource(CampaignState { index: idx });
    app.insert_resource(MenuState::default());
    app.insert_resource(Flight::default());
    app.insert_resource(Journey {
        is_on: true,
        ..default()
    });
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(MusicState::default());
    app.add_message::<LevelCue>();
    app.add_systems(Update, (update_triggers, leave_level).chain());

    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(5.0 * TILE, 21.0 * TILE, 0.0),
    ));
    let scout = app
        .world_mut()
        .spawn((Role((23, 21)), Transform::default()))
        .id();
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(5.0 * TILE, 21.0 * TILE)),
            Transform::from_xyz(5.0 * TILE, 21.0 * TILE, 0.0),
        ))
        .id();

    // 1) Trigger "Look" at [3,13]..[12,29]: assigns Acting orders to Scout at (23, 21).
    app.update();
    assert!(
        app.world().entity(scout).contains::<Acting>(),
        "Look trigger must assign Acting orders to Scout at (23, 21)"
    );

    // 2) Trigger "Ambience" at [132,7]..[134,38]: switches ambience to City and emits FadeOutMusic (12).
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(133.0 * TILE, 20.0 * TILE, 0.0);
    app.update();
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::City),
        "Ambience trigger must switch from silence to City ambience"
    );

    // 3) Trigger "Fade" at [148,0]..[149,29]: starts FadeToBlack(1.9s) and completes silently at t=2.0s.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(148.5 * TILE, 15.0 * TILE, 0.0);
    // Advance 60 frames (~1.0s): screen should be mid-fade (~0.52) and mission NOT finished yet.
    for _ in 0..60 {
        app.update();
    }
    let alpha_mid = {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Sprite, With<LevelFade>>();
        q.single(world)
            .expect("LevelFade must be spawned")
            .color
            .alpha()
    };
    assert!(
        (0.45..0.60).contains(&alpha_mid),
        "FadeToBlack(1.9s) should be roughly halfway after 1s, got {alpha_mid}"
    );
    assert!(
        !app.world().resource::<MissionFail>().restart,
        "Mission must not finish before LevelEndSuccessSilent at t=2.0s"
    );

    // Advance another 65 frames (total > 2.0s): FadeToBlack reaches 1.0, then LevelEndSuccessSilent
    // completes Quiet City and advances South Korea straight to Sky Fortress (stage 4)!
    for _ in 0..65 {
        app.update();
    }
    let world = app.world();
    assert!(
        world.resource::<MissionFail>().restart,
        "LevelEndSuccessSilent must advance silently at t=2.0s"
    );
    assert!(world.resource::<CampaignProgress>().is_completed(idx));
    assert_eq!(world.resource::<CampaignState>().index, skyfortress);
}
