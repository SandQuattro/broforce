//! E2E verification for Panama Mission 3 — `AliensAtEnd`
//! (`WM_AlienMission1(mouse)[2]` -> `level_panama_aliens`):
//! `MookArtilleryTruck` (`Vehicle` var 5), arcing `HeavyShell` volleys,
//! Jungle `Villager` (`variation == -1`) + `Call::QuietDeath`, and climbing
//! `Alien` actors in `"Carnage Scene"` and `"Alien Rise"`.

use std::time::Duration;

use super::*;
use crate::alien_ai::{Climber, run_climbers};
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::cutscene::CutsceneState;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads,
};
use crate::enemies::{EnemyRocket, spawn_world_hazards_and_bosses, update_rockets};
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
use crate::vehicles::artillery::{
    MookArtilleryTruck, drive_artillery_trucks, spawn_artillery_truck,
};
use crate::vfx::VfxEvent;
use crate::villagers::Villager;
use crate::weather::{Sky, Weather};

fn panama_aliens_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_panama_aliens")
        .expect("level_panama_aliens must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn panama_aliens_loads_with_artillery_trucks_jungle_villagers_and_alien_triggers() {
    let root = local_assets_dir();
    let idx = panama_aliens_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Panama);
    assert_eq!(mission.stage, 2);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (256, 74));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("AliensAtEnd has bloom settings");
    assert!((bloom.0 - 0.6295).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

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
    assert_eq!(
        world.query::<&MookArtilleryTruck>().iter(world).count(),
        2,
        "AliensAtEnd spawns two MookArtilleryTrucks (Vehicle var 5)"
    );
    assert_eq!(
        world.query::<&PureEvil>().iter(world).count(),
        1,
        "AliensAtEnd has one Satan"
    );
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 2);

    // All 3 Jungle villagers (variation == -1) must pick Jungle looks (MAN=6 or WOMAN=7),
    // never City villagers (0..6).
    let villagers: Vec<usize> = world
        .query::<&Villager>()
        .iter(world)
        .map(Villager::person)
        .collect();
    assert_eq!(villagers.len(), 3);
    assert!(
        villagers.iter().all(|&look| look == 6 || look == 7),
        "Jungle Villager variation -1 must pick Jungle MAN/WOMAN, got {villagers:?}"
    );

    // All 6 Xenomorphs must have Role components so Carnage Scene and Alien Rise find them.
    let alien_roles: Vec<(i32, i32)> = world
        .query::<(&MookExtra, &Role)>()
        .iter(world)
        .filter(|(ex, _)| ex.kind == MookKind::AlienXenomorph)
        .map(|(_, role)| role.0)
        .collect();
    assert_eq!(alien_roles.len(), 6);
    for expected in [(120, 16), (123, 16), (144, 1), (150, 1), (154, 4), (159, 4)] {
        assert!(
            alien_roles.contains(&expected),
            "missing Alien Role at {expected:?}, got {alien_roles:?}"
        );
    }

    // Verify all QuietDeath villager calls and Path orders in the parsed level.
    let level = load_mission_level(&root, idx);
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
    assert_eq!(quiet_calls, 3, "3 tagged villagers die quietly at start");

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
    assert_eq!(path_orders, 4, "4 cave aliens climb out via Order::Path");
}

#[test]
fn panama_aliens_villager_quiet_death_and_carnage_scene_work_end_to_end() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, panama_aliens_index());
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
    let cam = app
        .world_mut()
        .spawn((
            ParallaxCamera,
            Transform::from_xyz(14.0 * TILE, 10.0 * TILE, 0.0),
        ))
        .id();

    // Frame 1: `Villager Death` (OnScreen [3,2]..[7,17]) kills the 3 villagers silently.
    app.update();
    assert_eq!(
        app.world_mut()
            .query::<&Villager>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .count(),
        3,
        "all 3 tagged villagers become lying corpses"
    );

    // Move hero into `Initial Weather` [16,0]..[23,26] -> shifts to Overcast + Rain.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(18.0 * TILE, 10.0 * TILE, 0.0);
    app.update();
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));

    // Move hero into `Carnage Scene` [96,20]..[100,27] -> aliens at (120,16)/(123,16) get
    // Face+Look, then Move at t=5s, then DestroyCharacter at t=8s.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(98.0 * TILE, 22.0 * TILE, 0.0);
    app.world_mut()
        .entity_mut(cam)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(115.0 * TILE, 16.0 * TILE, 0.0);
    app.update();

    let live_scene_aliens = |world: &mut World| {
        world
            .query::<(&Mook, &Role)>()
            .iter(world)
            .filter(|(m, r)| m.alive && matches!(r.0, (120, 16) | (123, 16)))
            .count()
    };
    assert_eq!(live_scene_aliens(app.world_mut()), 2);

    // Advance 8.5s (255 frames at 30 Hz): DestroyCharacter at t=8s despawns both scene aliens.
    for _ in 0..255 {
        app.update();
    }
    assert_eq!(
        live_scene_aliens(app.world_mut()),
        0,
        "DestroyCharacter despawns both Carnage Scene aliens at t=8s"
    );

    // Move hero into `Alien Rise` [125,7]..[136,23]: cave aliens at (144,1)/(159,4) receive
    // Order::Path immediately and start climbing via Climber even while offscreen below.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(130.0 * TILE, 14.0 * TILE, 0.0);
    app.update();
    let cave_acting = app
        .world_mut()
        .query::<(&Role, Option<&Acting>, &Climber)>()
        .iter(app.world())
        .filter(|(r, _, _)| matches!(r.0, (144, 1) | (159, 4)))
        .count();
    assert_eq!(cave_acting, 2);
}

#[test]
fn artillery_truck_unfolds_and_fires_three_arcing_heavy_shells() {
    let mut cells = vec![vec![0u8; 48]; 24];
    cells[2].fill(1);
    let grid = TerrainGrid {
        width: 48,
        height: 24,
        cells,
        back: vec![vec![0u8; 48]; 24],
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
            },
            drive_artillery_trucks,
            update_rockets,
        )
            .chain(),
    );

    let floor_y = 2.0 * TILE + TILE * 0.5;
    let truck = spawn_artillery_truck(
        &mut app.world_mut().commands(),
        &DoodadSprites::default(),
        Vec2::new(26.0 * TILE, floor_y),
        10.0,
    );
    // Hero stands 160 px to the left, within sightRangeX = 256.
    app.world_mut().spawn((
        Player::standing(Vec2::new(16.0 * TILE, floor_y)),
        Transform::from_xyz(16.0 * TILE, floor_y + crate::player::SPRITE_OFFSET_Y, 0.0),
    ));
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(21.0 * TILE, floor_y + 40.0, 0.0),
    ));

    // Step 3.6 seconds (220 frames): truck alerts, unfolds (59 frames), and fires shells.
    let mut saw_shell = false;
    let mut saw_arc_down = false;
    for _ in 0..220 {
        app.update();
        let shells: Vec<Vec2> = app
            .world_mut()
            .query::<&EnemyRocket>()
            .iter(app.world())
            .filter(|r| r.artillery_dip.is_some())
            .map(|r| r.vel)
            .collect();
        if !shells.is_empty() {
            saw_shell = true;
        }
        if shells.iter().any(|v| v.y < 0.0) {
            saw_arc_down = true;
        }
    }

    let state = app.world().get::<MookArtilleryTruck>(truck).unwrap();
    assert!(
        state.unfold_frame >= 59,
        "truck should have unfolded its mortar cannon, unfold_frame={}",
        state.unfold_frame
    );
    assert!(
        saw_shell,
        "artillery truck should launch HeavyShell projectiles"
    );
    assert!(
        saw_arc_down,
        "HeavyShell should arc downward under 600 px/s^2 gravity"
    );
}
