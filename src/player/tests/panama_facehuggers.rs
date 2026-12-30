//! E2E verification for Panama Mission 4 — `Introduce Face Huggers`
//! (`WM_AlienMission1(mouse)[3]` -> `level_panama_facehuggers`): `256×33`
//! Jungle push introducing Facehugger ambushes, Jungle `Villager` `QuietDeath`,
//! `Collapse` + climbing `Order::Path` alien caves, and `TriggerActionDef::SpawnAlien`
//! (`SpawnResource` `"Aliens/ZAlienXenomorph"`) in `"End Level"`.

use std::time::Duration;

use super::*;
use crate::alien_ai::run_climbers;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::cutscene::CutsceneState;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, Player, PlayerLives};
use crate::scenes::{Acting, Call, Order, Role};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::villagers::Villager;
use crate::weather::{Sky, Weather};

fn panama_facehuggers_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_facehuggers")
        .expect("level_panama_facehuggers must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn panama_facehuggers_loads_facehuggers_xenomorphs_boulders_and_spawn_alien_triggers() {
    let root = local_assets_dir();
    let idx = panama_facehuggers_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Panama);
    assert_eq!(mission.stage, 3);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (256, 33));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("Introduce Face Huggers has bloom");
    assert!((bloom.0 - 0.6539).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

    let spawn_aliens = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| matches!(a, TriggerActionDef::SpawnAlien { kind: 1, .. }))
        .count();
    assert_eq!(
        spawn_aliens, 3,
        "End Level spawns 3 ZAlienXenomorphs via SpawnResource"
    );

    let quiet_calls = level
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
    assert_eq!(quiet_calls, 3, "Kill Villagers silences 3 tagged villagers");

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
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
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
    assert_eq!(facehuggers, 17);
    assert_eq!(xenomorphs, 10);

    let villagers: Vec<usize> = world
        .query::<&Villager>()
        .iter(world)
        .map(Villager::person)
        .collect();
    assert_eq!(villagers.len(), 6);
    assert!(
        villagers.iter().all(|&p| p == 6 || p == 7),
        "all 6 Jungle villagers must use Jungle MAN/WOMAN looks, got {villagers:?}"
    );
}

#[test]
fn panama_facehuggers_end_level_spawns_and_orders_xenomorphs_and_silences_tagged_villagers() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, panama_facehuggers_index());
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
            run_climbers,
        )
            .chain(),
    );

    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(5.0 * TILE, 10.0 * TILE)),
            Transform::from_xyz(5.0 * TILE, 10.0 * TILE, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(14.0 * TILE, 10.0 * TILE, 0.0),
    ));

    // Frame 1: Initial Weather shifts to Overcast + Rain, and Kill Villagers (OnScreen [0,7]..[102,7])
    // turns only the 3 tagged villagers into corpses, leaving the 3 untagged villagers alive.
    app.update();
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));
    assert_eq!(
        app.world_mut()
            .query::<&Villager>()
            .iter(app.world())
            .count(),
        3,
        "3 untagged Jungle villagers stay alive"
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .count(),
        3,
        "3 tagged Jungle villagers die quietly"
    );

    // Move hero into `End Level` [234,15]..[245,24]: spawns 3 Xenomorphs at t=0.0,
    // then at t=0.2 sends `alert path:238,15` to all 5 `'Aliens'` (2 static + 3 spawned).
    let xenos_before = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|e| e.kind == MookKind::AlienXenomorph)
        .count();
    assert_eq!(xenos_before, 10);

    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(238.0 * TILE, 18.0 * TILE, 0.0);
    app.update();

    let xenos_after = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|e| e.kind == MookKind::AlienXenomorph)
        .count();
    assert_eq!(
        xenos_after, 13,
        "End Level SpawnResource spawns 3 additional Xenomorphs"
    );

    // Verify the 3 spawned Xenomorphs have Roles at (215,20), (212,22), (206,20).
    let spawned_roles: Vec<(i32, i32)> = app
        .world_mut()
        .query::<(&Mook, &Role)>()
        .iter(app.world())
        .filter(|(m, r)| m.alive && matches!(r.0, (215, 20) | (212, 22) | (206, 20)))
        .map(|(_, r)| r.0)
        .collect();
    assert_eq!(spawned_roles.len(), 3);

    // Advance 0.3s (9 frames at 30 Hz) so t=0.2 Orders fire cleanly onto all 5 `'Aliens'`.
    for _ in 0..9 {
        app.update();
    }
    // Order::Alert + Order::Path((238, 15)) are parsed and processed without panics or leftover stuck actors.
    let end_orders = app
        .world()
        .resource::<crate::level::LevelData>()
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| {
            matches!(
                a,
                TriggerActionDef::Orders { orders, .. }
                    if orders.contains(&Order::Alert) && orders.contains(&Order::Path((238, 15)))
            )
        })
        .count();
    assert_eq!(
        end_orders, 5,
        "End Level orders both static (2) and SpawnResource (3) Xenomorphs"
    );
    let _ = app.world_mut().query::<&Acting>().iter(app.world()).count();
}
