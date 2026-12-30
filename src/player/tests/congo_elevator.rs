//! E2E verification for Congo Mission 1 — `Cave Elevator`
//! (`WM_AlienMission2(mouse)[0]` -> `level_congo_elevator`):
//! `175×53` Jungle/Alien cave mission with `weather=6` (`Overcast`),
//! `ambience=9` (`Rain`), `music=6` (`Alien`), 32 AlienEggs, 31 boulders,
//! 15 `DoodadType.Effects` ceiling water-drip emitters, 2 `GiantElevator`s
//! (cave shaft elevator at `(40, 41)` stopping on solid floor at `y=128`,
//! exit elevator at `(161, 7)` triggering victory after `0.75 s`), and all 4
//! level triggers including multi-target `TriggerKind::Entity` (`MusicCave`
//! watching the 4 `VictimMook` units).

use std::time::Duration;

use super::*;
use crate::alien_ai::run_climbers;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::bosses::{
    GiantElevator, InteractiveSprites, press_elevator, run_giant_elevator,
    spawn_interactive_and_bosses,
};
use crate::cutscene::CutsceneState;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads, update_mooks,
};
use crate::drips::Drip;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionSprites, ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, Player, PlayerLives, SPRITE_OFFSET_Y};
use crate::scenes::{Order, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::ride_roofs;
use crate::vfx::{CameraShake, VfxEvent};
use crate::weather::{Ambience, Sky, Weather};

fn congo_elevator_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_congo_elevator")
        .expect("level_congo_elevator must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn congo_elevator_loads_metadata_blocks_drips_elevators_and_triggers() {
    let root = local_assets_dir();
    let idx = congo_elevator_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(idx, 40);
    assert_eq!(mission.territory, Territory::Congo);
    assert_eq!(mission.stage, 0);

    // Stage ordering: Cave Elevator (stage 0) precedes Alien Queen Boss (stage 4).
    let queen_stage = CAMPAIGN_MISSIONS
        .iter()
        .find(|m| m.id == "level_alienqueen")
        .map(|m| m.stage);
    assert_eq!(queen_stage, Some(4));

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (175, 53));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 9);
    assert_eq!(level.meta.music, 6);
    assert!(level.meta.ammo_crates);
    assert_eq!(level.meta.bloom, None);

    // 32 AlienEggs and rotated propane tank at (142, 11) via TerrainRotators(1).
    let alien_eggs = level
        .raw_terrain
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&&c| c == 26)
        .count();
    assert_eq!(alien_eggs, 32);

    let grid = TerrainGrid::from_level(&level);
    assert_eq!(grid.raw(142, 11), 17);
    assert_eq!(
        grid.rolled.get(&(142, 11)).map(|r| r.turns),
        Some(-1),
        "TerrainRotators(1) rotates propane tank at (142, 11)"
    );

    // 15 DoodadType.Effects (71, var 0) water-drip emitters.
    let effects_count = level
        .doodads
        .iter()
        .filter(|d| d.dtype == 71 && d.variation == 0)
        .count();
    assert_eq!(effects_count, 15);

    // Entity trigger `MusicCave` watches all 4 `VictimMook` doodad cells.
    let entity_trigger = level
        .triggers
        .iter()
        .find(|t| matches!(&t.kind, TriggerKind::Entity(_)))
        .expect("MusicCave Entity trigger must be present");
    assert_eq!(
        entity_trigger.kind,
        TriggerKind::Entity(vec![(103, 11), (101, 10), (123, 25), (149, 23)])
    );
    assert!(entity_trigger.actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::LevelEvent {
            action_type: 11,
            ..
        }
    )));

    // 3 AlienSwarm xenomorphs receive `Order::Path((149, 11))`.
    let swarm_orders = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| {
            matches!(
                a,
                TriggerActionDef::Orders { orders, .. }
                    if orders.iter().any(|o| matches!(o, Order::Path((149, 11))))
            )
        })
        .count();
    assert_eq!(swarm_orders, 3);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::default();
    let interactive = InteractiveSprites::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let grid_spawn = grid.clone();
    let level_spawn = level.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid_spawn, &level_spawn);
        spawn_world_hazards_and_bosses(&mut cmds, &sprites, None, &grid_spawn, &level_spawn);
        spawn_interactive_and_bosses(&mut cmds, &interactive, &grid_spawn, &level_spawn);
    });
    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 2);
    assert!(
        world.query::<&Drip>().iter(world).count() >= 15,
        "15 Effects doodads must wet cave ceilings with Drip spawners"
    );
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
    assert_eq!(facehuggers, 4);
    assert_eq!(xenomorphs, 4);

    // Verify the two GiantElevators: cave elevator stops at y=128 (non-exit),
    // bottom-right elevator is an exit (floorY = -128 < 0).
    let mut lifts: Vec<(Vec2, bool, f32)> = world
        .query::<(&GiantElevator, &Transform)>()
        .iter(world)
        .map(|(e, tf)| (tf.translation.truncate(), e.is_exit(), e.target_y()))
        .collect();
    lifts.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    assert_eq!(lifts.len(), 2);
    assert_eq!(lifts[0].0, Vec2::new(40.0 * TILE, 41.0 * TILE));
    assert!(!lifts[0].1, "cave elevator at (40, 41) must NOT end level");
    assert!((lifts[0].2 - 128.0).abs() < 0.1, "got {}", lifts[0].2);
    assert_eq!(lifts[1].0, Vec2::new(161.0 * TILE, 7.0 * TILE));
    assert!(lifts[1].1, "exit elevator at (161, 7) must end level");
}

#[test]
fn congo_elevator_cave_lift_descends_and_stops_while_exit_lift_wins() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, congo_elevator_index());
    let grid = TerrainGrid::from_level(&level);
    let interactive = InteractiveSprites::default();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(PlayerSprites {
        body: Handle::default(),
        gun: Handle::default(),
        alt_body: None,
        alt_gun: None,
        extra: Vec::new(),
        projectile: None,
        special: None,
        alt_special: None,
        indicator: Handle::default(),
        grenade: Handle::default(),
    });
    app.insert_resource(grid.clone());
    app.insert_resource(OneWayPlatforms::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(ExtractionSprites::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<Explosion>();
    app.add_message::<crate::triggers::LevelCue>();

    let grid_spawn = grid.clone();
    let level_spawn = level.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_interactive_and_bosses(&mut cmds, &interactive, &grid_spawn, &level_spawn);
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            press_elevator,
            update_player,
            run_giant_elevator,
            ride_roofs,
            update_extraction,
        )
            .chain(),
    );

    // Place hero right at the cave elevator switch at (40, 41) floor top (y = 656 + 24 = 680).
    let cave_start = Vec2::new(40.0 * TILE, 41.0 * TILE);
    let hero = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Player::standing(Vec2::new(cave_start.x, cave_start.y + 24.0)),
            Transform::from_xyz(cave_start.x, cave_start.y + 24.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.update();

    // Press the cave elevator button.
    app.insert_resource(PlayerInput {
        melee_just_pressed: true,
        ..default()
    });
    app.update();
    app.insert_resource(PlayerInput::default());

    // Ride all the way down (~16.5 s at 33 px/s for 528 px).
    for _ in 0..550 {
        app.update();
    }
    assert!(
        !app.world().resource::<ExtractionState>().is_over(),
        "riding the cave elevator into the cave must NOT trigger level victory"
    );

    let world = app.world_mut();
    let mut lifts: Vec<(Vec2, bool, bool)> = world
        .query::<(&GiantElevator, &Transform)>()
        .iter(world)
        .map(|(e, tf)| (tf.translation.truncate(), e.is_exit(), e.is_moving()))
        .collect();
    lifts.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let (cave_end, is_exit, moving) = lifts[0];
    assert!(!is_exit);
    assert!(!moving, "cave elevator must stop at targetY=128");
    assert!(
        (cave_end - Vec2::new(1168.0, 128.0)).length() < 1.5,
        "cave elevator stopped at {cave_end:?}, expected (1168, 128)"
    );

    // Hero rode the elevator down to the cave floor ledge (y = 152).
    let hero_feet = world.entity(hero).get::<Transform>().unwrap().translation.y - SPRITE_OFFSET_Y;
    assert!(
        (hero_feet - 152.0).abs() < 2.0,
        "hero must land at cave ledge y=152, got {hero_feet}"
    );

    // Now place hero on the exit elevator at (161, 7) and press its switch.
    let exit_start = Vec2::new(161.0 * TILE, 7.0 * TILE);
    world
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(exit_start.x, exit_start.y + 24.0 + SPRITE_OFFSET_Y, 0.0);
    app.update();
    app.insert_resource(PlayerInput {
        melee_just_pressed: true,
        ..default()
    });
    app.update();
    app.insert_resource(PlayerInput::default());

    for _ in 0..20 {
        app.update();
    }
    assert!(
        !app.world().resource::<ExtractionState>().is_over(),
        "exit elevator victory waits 0.75 s"
    );
    for _ in 0..5 {
        app.update();
    }
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "exit elevator at (161, 7) finishes the level after 0.75 s"
    );
}

#[test]
fn congo_elevator_triggers_weather_music_cave_entity_and_alien_swarm_end_to_end() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, congo_elevator_index());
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

    let grid_spawn = grid.clone();
    let level_spawn = level.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid_spawn, &level_spawn);
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_triggers,
            update_music,
            update_mooks,
            run_climbers,
        )
            .chain(),
    );

    // Initial weather & ambience from META (`weather=6` Overcast, `ambience=9` Rain).
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::Rain)
    );

    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(5.0 * TILE, 37.0 * TILE)),
            Transform::from_xyz(5.0 * TILE, 37.0 * TILE + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(14.0 * TILE, 37.0 * TILE, 0.0),
    ));

    // Frame 1: `Weather drizzle` OnScreen [3,29]..[13,43] fires `FadeOutMusic` (LevelEvent 12).
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien
    );
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "Weather drizzle trigger fades out music via LevelEvent(12)"
    );
    assert!(
        !app.world().resource::<TriggerRuntime>().fired[3],
        "MusicCave Entity trigger must stay unfired while all 4 VictimMook entities live"
    );

    // Let music fade out over 2.5 s.
    for _ in 0..75 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().hush() > 0.99,
        "music fully faded out before entering the cave"
    );

    // Enter `Weather Fine` Area [41,23]..[47,50]: switches sky to DampCave & AlienCave after 0.8 s.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(44.0 * TILE, 35.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    app.update();
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::DampCave));
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::AlienCave)
    );

    // Kill one of the 4 `VictimMook` entities (e.g. `(101, 10)`) -> fires `MusicCave` Entity trigger!
    let victim = {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &Role), With<Mook>>()
            .iter(world)
            .find_map(|(e, r)| (r.0 == (101, 10)).then_some(e))
            .expect("VictimMook at (101, 10) must be spawned with Role")
    };
    app.world_mut().entity_mut(victim).despawn();
    app.update();
    assert!(
        app.world().resource::<TriggerRuntime>().fired[3],
        "despawning a VictimMook must fire the MusicCave Entity trigger"
    );
    assert!(
        !app.world().resource::<MusicState>().is_fading(),
        "MusicCave LevelEvent(11) fades music back in"
    );
    for _ in 0..40 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().hush() < 0.01,
        "music faded back to full volume after MusicCave"
    );
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        None,
        "MusicCave clears AlienCave ambience after 1.0 s"
    );

    // Enter `AlienSwarm` Area [145,15]..[159,20]: orders 3 tagged Xenomorphs to path to (149, 11).
    let swarm_before: Vec<(Entity, Vec2)> = {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &Role, &Transform), With<Mook>>()
            .iter(world)
            .filter(|(_, r, _)| matches!(r.0, (145, 3) | (142, 3) | (139, 2)))
            .map(|(e, _, tf)| (e, tf.translation.truncate()))
            .collect()
    };
    assert_eq!(swarm_before.len(), 3);
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(150.0 * TILE, 17.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    {
        let world = app.world_mut();
        let mut cam_q = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
        cam_q.single_mut(world).unwrap().translation = Vec3::new(146.0 * TILE, 11.0 * TILE, 0.0);
    }
    app.update();
    assert!(
        app.world().resource::<TriggerRuntime>().fired[2],
        "AlienSwarm Area trigger must fire when hero enters [145,15]..[159,20]"
    );
    // Run `run_climbers` so the 3 ordered Xenomorphs actively move toward (149, 11).
    for _ in 0..30 {
        app.update();
    }
    let moved_swarm = swarm_before
        .iter()
        .filter(|&&(e, before)| {
            app.world()
                .entity(e)
                .get::<Transform>()
                .is_some_and(|tf| tf.translation.truncate().distance(before) > 8.0)
        })
        .count();
    assert_eq!(
        moved_swarm, 3,
        "all 3 AlienSwarm xenomorphs must actively move after receiving Order::Path((149, 11))"
    );
}
