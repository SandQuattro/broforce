//! E2E verification for Panama Mission 5 — `alien8 and cliff chase`
//! (`WM_AlienMission1(mouse)[4]` -> `level_panama_cliff`, completing Panama 6/6):
//! `193×53` Jungle push with 13 Facehuggers, 13 Xenomorphs, 8 AlienEggs, 11 boulders,
//! an alarm tower, 4 cave/hive ambush triggers, weather shift + `FadeOutMusic`, and
//! `MusicTrack::SoldierPulse` (`LevelEvent(17, 0)` / `BossPulseType.Soldier`).

use std::time::Duration;

use super::*;
use crate::alien_ai::run_climbers;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::cutscene::CutsceneState;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, Player, PlayerLives};
use crate::scenes::Order;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};

fn panama_cliff_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_cliff")
        .expect("level_panama_cliff must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn panama_cliff_loads_aliens_eggs_boulders_and_creepy_music_trigger() {
    let root = local_assets_dir();
    let idx = panama_cliff_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Panama);
    assert_eq!(mission.stage, 4);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (193, 53));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("alien8 and cliff chase has bloom");
    assert!((bloom.0 - 0.3939).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

    let alien_eggs = level
        .raw_terrain
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&&c| c == 26)
        .count();
    assert_eq!(alien_eggs, 8, "8 AlienEgg cells in the hive");

    let has_creepy_music = level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::LevelEvent {
                action_type: 17,
                cutscene: 0,
                ..
            }
        )
    });
    assert!(
        has_creepy_music,
        "Music Creepy trigger emits LevelEvent(17, 0)"
    );

    let path_orders = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| {
            matches!(
                a,
                TriggerActionDef::Orders { orders, .. }
                    if orders.iter().any(|o| matches!(o, Order::Path(_)))
            )
        })
        .count();
    assert_eq!(
        path_orders, 19,
        "19 tagged cave/hive aliens receive Order::Path"
    );

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut cmds, &sprites, None, &grid, &level);
    });
    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    let facehuggers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienFaceHugger)
        .count();
    let xenomorphs = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienXenomorph)
        .count();
    assert_eq!(facehuggers, 13);
    assert_eq!(xenomorphs, 13);
}

#[test]
fn panama_cliff_weather_and_soldier_pulse_music_triggers_work_end_to_end() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, panama_cliff_index());
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let sprites = DoodadSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(DoodadSprites::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_triggers,
            update_music,
            run_climbers,
        )
            .chain(),
    );

    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(5.0 * TILE, 18.0 * TILE)),
            Transform::from_xyz(5.0 * TILE, 18.0 * TILE, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(14.0 * TILE, 18.0 * TILE, 0.0),
    ));

    // Move hero into `Weather` trigger [105,0]..[114,28]: shifts sky to Overcast.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(110.0 * TILE, 16.0 * TILE, 0.0);
    app.update();
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));

    // Move hero into `Music Creepy` [119,12]..[125,22]: switches track to SoldierPulse.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(122.0 * TILE, 16.0 * TILE, 0.0);
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SoldierPulse,
        "LevelEvent(17, 0) switches music to BossPulseType.Soldier (Dolph)"
    );
}
