//! E2E verification for Amazon Mission 3 (`Mosquitoes Intro` ->
//! `level_amazon_mosquitoes`, `189×37`, `stage: 2`) and Amazon Mission 4
//! (`alien3 Mosquitoes` -> `level_amazon_survival`, `188×35`, `stage: 3`), plus
//! shared Amazon systems:
//! - `ExecuteFunction("GoDown")` on both `GiantElevator` (`var=1`) and `Elevator` (`var=0`)
//! - `DoodadType.BackgroundPiecesAlien` (`78`) rendering & `HideTerrain`
//! - `DoodadType.AlienDoor` (`68`, all 4 variations: Xenomorph, Melter, Mosquito
//!   Normal, Mosquito Eternal) wobble, collapse, and spawning
//! - `alien3 Mosquitoes` `Silence` (`FadeOutMusic`) and 30-second survival holdout
//!   finale (`Variable` Set/DecrementOverTime, `TextDisplayContinuous` `"%timer SECONDS LEFT"`,
//!   `StopTriggerAction`, `CameraMove` with `lock_x` + `lock_y` + `lock_zoom`,
//!   `AlienSpawn` with `mosquitoes: true` + `Way::Down`, 5x `Collapse`, and
//!   `CallHelicopter` at `t=32 s`).

use std::time::Duration;

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::bosses::{
    Elevator, GiantElevator, InteractiveSprites, run_elevators, run_giant_elevator,
    spawn_interactive_and_bosses,
};
use crate::cutscene::CutsceneState;
use crate::decor::{Decor, windows};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, Rescue, spawn_doodads};
use crate::drips::Drip;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::hud::{HudTopText, update_top_text};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Doodad, Territory, load_mission_level};
use crate::menu::GameScreen;
use crate::mook_doors::{AlienDoor, FromDoor, run_alien_doors, spawn_alien_door};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    EnemyExplosion, Explosion, Player, PlayerLives, SPRITE_OFFSET_Y, follow_camera,
};
use crate::scenes::{Call, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::ride_roofs;
use crate::vfx::{CameraShake, VfxEvent};
use crate::weather::{Ambience, Sky, Weather};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

#[test]
fn amazon_missions_load_metadata_doodads_and_background_pieces() {
    let root = local_assets_dir();
    let idx_m3 = mission_index("level_amazon_mosquitoes");
    let idx_m4 = mission_index("level_amazon_survival");
    let m2 = CAMPAIGN_MISSIONS
        .iter()
        .find(|m| m.id == "level_alien1")
        .expect("level_alien1 must exist");
    let m3 = &CAMPAIGN_MISSIONS[idx_m3];
    let m4 = &CAMPAIGN_MISSIONS[idx_m4];
    assert_eq!(m3.territory, Territory::Amazon);
    assert_eq!(m4.territory, Territory::Amazon);
    assert_eq!((m2.stage, m3.stage, m4.stage), (1, 2, 3));

    let lvl3 = load_mission_level(&root, idx_m3);
    assert_eq!((lvl3.width, lvl3.height), (189, 37));
    assert_eq!(lvl3.biome_theme(), BiomeTheme::Forest);
    assert_eq!(lvl3.meta.music, 6);
    assert_eq!(lvl3.meta.weather, 1);
    assert_eq!(lvl3.meta.ambience, 1);
    assert!(lvl3.meta.bloom.is_some());
    assert_eq!(
        lvl3.doodads.iter().filter(|d| d.dtype == 78).count(),
        2,
        "Mosquitoes Intro has 2 BackgroundPiecesAlien doodads"
    );

    let lvl4 = load_mission_level(&root, idx_m4);
    assert_eq!((lvl4.width, lvl4.height), (188, 35));
    assert_eq!(lvl4.biome_theme(), BiomeTheme::Forest);
    assert_eq!(lvl4.meta.music, 6);
    assert_eq!(lvl4.meta.weather, 2);
    assert_eq!(lvl4.meta.ambience, 1);
    assert!(lvl4.meta.bloom.is_some());
    assert_eq!(
        lvl4.doodads.iter().filter(|d| d.dtype == 78).count(),
        25,
        "alien3 Mosquitoes has 25 BackgroundPiecesAlien doodads"
    );
    assert_eq!(
        lvl4.doodads.iter().filter(|d| d.dtype == 68).count(),
        4,
        "alien3 Mosquitoes has 4 normal-mode AlienDoor doodads"
    );

    // Verify HideTerrain masks backwall cells behind BackgroundPiecesAlien (78).
    let grid4 = TerrainGrid::from_level(&lvl4);
    let hidden = windows(&grid4, &lvl4.doodads);
    assert!(
        hidden.contains(&(109, 21)),
        "BackgroundPiecesAlien(0) at (109, 21) hides backwall cells via HideTerrain"
    );

    // Spawn all entities on level_amazon_survival and verify counts.
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let g_spawn = grid4.clone();
    let l_spawn = lvl4.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &g_spawn, &l_spawn);
        spawn_world_hazards_and_bosses(&mut cmds, &sprites, None, &g_spawn, &l_spawn);
        spawn_interactive_and_bosses(&mut cmds, &interactive, &g_spawn, &l_spawn);
    });
    app.update();

    let world = app.world_mut();
    let alien_piece_count = world
        .query::<&Decor>()
        .iter(world)
        .filter(|d| d.sheet() == "decor/alienearthbackgroundprops.rgba")
        .count();
    assert_eq!(
        alien_piece_count, 25,
        "all 25 BackgroundPiecesAlien doodads must render with alienearthbackgroundprops.rgba"
    );
    assert_eq!(world.query::<&AlienDoor>().iter(world).count(), 4);
    assert_eq!(world.query::<&GiantElevator>().iter(world).count(), 1);
    assert_eq!(world.query::<&Elevator>().iter(world).count(), 1);
    // 2 standard Cage + 2 AlienCage = 4 Rescue captives.
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
    assert!(world.query::<&Drip>().iter(world).count() >= 10);
}

#[test]
fn amazon_mosquitoes_start_elevator_godown_and_ambush_triggers() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_amazon_mosquitoes"));
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let interactive = InteractiveSprites::default();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(ExtractionSprites::default());
    app.insert_resource(OneWayPlatforms::default());
    app.insert_resource(CameraShake::default());
    app.insert_resource(DoodadSprites::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    let g_spawn = grid.clone();
    let l_spawn = level.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_interactive_and_bosses(&mut cmds, &interactive, &g_spawn, &l_spawn);
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_triggers,
            run_giant_elevator,
            run_elevators,
            ride_roofs,
            update_extraction,
        )
            .chain(),
    );

    // Spawn hero on the starting GiantElevator deck at (2, 29).
    let start_feet = Vec2::new(2.0 * TILE, 27.0 * TILE + 24.0);
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(start_feet),
            Transform::from_xyz(start_feet.x, start_feet.y + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(14.0 * TILE, 27.0 * TILE, 0.0),
    ));

    // Tick past the 0.02 s delay of Start Elevator -> Call::GoDown on (1, 27).
    for _ in 0..4 {
        app.update();
    }
    assert!(
        app.world().resource::<TriggerRuntime>().fired[0],
        "Start Elevator Area trigger must fire when hero stands on start elevator"
    );

    let (start_moving, exit_moving, start_y) = {
        let world = app.world_mut();
        let mut start_m = false;
        let mut exit_m = false;
        let mut sy = 0.0;
        for (e, role, tf) in world
            .query::<(&GiantElevator, &Role, &Transform)>()
            .iter(world)
        {
            if role.0 == (1, 27) {
                start_m = e.is_moving();
                sy = tf.translation.y;
            } else if role.0 == (180, 16) {
                exit_m = e.is_moving();
            }
        }
        (start_m, exit_m, sy)
    };
    assert!(
        start_moving,
        "start GiantElevator at (1, 27) must descend via GoDown"
    );
    assert!(
        start_y < 27.0 * TILE,
        "start GiantElevator must have descended"
    );
    assert!(
        !exit_moving,
        "untagged exit GiantElevator at (180, 16) must NOT move on start trigger"
    );
    assert!(
        !app.world().resource::<ExtractionState>().is_over(),
        "start elevator descent must not finish the level"
    );

    // Move hero into Bridge Collapse [39,0]..[52,17] and Melters From right [48,2]..[53,14].
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(49.0 * TILE, 10.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    {
        let world = app.world_mut();
        let mut cam_q = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
        cam_q.single_mut(world).unwrap().translation = Vec3::new(50.0 * TILE, 12.0 * TILE, 0.0);
    }
    for _ in 0..90 {
        app.update();
    }
    let grid_now = app.world().resource::<TerrainGrid>();
    for (c, r) in [(43, 6), (52, 6), (49, 6)] {
        assert_eq!(
            grid_now.cells[r][c], 0,
            "bridge cell ({c}, {r}) must collapse"
        );
    }
    let melters = {
        let world = app.world_mut();
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|e| e.kind == MookKind::AlienMelter)
            .count()
    };
    assert!(
        melters >= 2,
        "Melters From right AlienSpawn(Way::Left) must spawn 2 AlienMelters, got {melters}"
    );
}

#[test]
fn elevator_var0_supports_godown_trigger_call() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_amazon_survival"));
    let grid = TerrainGrid::from_level(&level);
    let interactive = InteractiveSprites::default();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(grid.clone());
    app.insert_resource(CameraShake::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let g_spawn = grid.clone();
    let l_spawn = level.clone();
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        spawn_interactive_and_bosses(&mut cmds, &interactive, &g_spawn, &l_spawn);
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(1.0 / 30.0)),
            run_elevators,
        )
            .chain(),
    );
    app.update();

    let start_y = {
        let world = app.world_mut();
        let (mut elev, tf) = world
            .query::<(&mut Elevator, &Transform)>()
            .single_mut(world)
            .expect("alien3 Mosquitoes has one var=0 Elevator at (43, 20)");
        assert_eq!(Call::parse("GoDown"), Some(Call::GoDown));
        elev.send_down();
        tf.translation.y
    };
    for _ in 0..30 {
        app.update();
    }
    let end_y = {
        let world = app.world_mut();
        world
            .query_filtered::<&Transform, With<Elevator>>()
            .single(world)
            .unwrap()
            .translation
            .y
    };
    assert!(
        end_y < start_y - 16.0,
        "Elevator(var=0) at (43, 20) must descend on GoDown: start={start_y}, end={end_y}"
    );
}

#[test]
fn alien_door_all_four_variations_wobble_collapse_and_spawn() {
    let mut grid = TerrainGrid {
        width: 40,
        height: 20,
        cells: vec![vec![0; 40]; 20],
        back: vec![vec![0; 40]; 20],
        ..default()
    };
    grid.cells[4].fill(14);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(MissionFail::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let sprites = DoodadSprites::default();
    let doors_spec = [
        (6, 5, 0),  // Xenomorph
        (12, 5, 1), // Melter
        (18, 5, 2), // Mosquito Normal
        (24, 5, 3), // Mosquito Eternal
    ];
    app.world_mut().commands().queue(move |world: &mut World| {
        let mut cmds = world.commands();
        for (x, y, variation) in doors_spec {
            spawn_alien_door(
                &mut cmds,
                &sprites,
                &Doodad {
                    x,
                    y,
                    dtype: 68,
                    variation,
                },
            );
        }
    });
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(1.0 / 30.0)),
            run_alien_doors,
        )
            .chain(),
    );

    // Camera centered over all 4 doors; hero initially far away.
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(15.0 * TILE, 6.0 * TILE, 0.0),
    ));
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(1.0 * TILE, 5.0 * TILE)),
            Transform::from_xyz(1.0 * TILE, 5.0 * TILE + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.update();

    {
        let world = app.world_mut();
        let all: Vec<_> = world.query::<&AlienDoor>().iter(world).collect();
        assert_eq!(all.len(), 4);
        assert!(all.iter().all(|d| !d.is_destroyed() && !d.is_spawning()));
    }

    // Approach within 40 px of the Mosquito Normal door at x=18 (288 px) -> wobbles!
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(18.0 * TILE - 40.0, 5.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    for _ in 0..10 {
        app.update();
    }
    {
        let world = app.world_mut();
        let normal = world
            .query::<&AlienDoor>()
            .iter(world)
            .find(|d| d.def().kind == 2 && d.def().max_after_collapse == 0)
            .unwrap();
        assert!(
            normal.nearby_counter() > 0.0 && !normal.is_destroyed(),
            "approaching within 48 px builds nearby_counter and wobbles before burst"
        );
    }

    // Walk close (< 24 px) to every door so all 4 burst open and spawn their species.
    for (x, _, _) in doors_spec {
        app.world_mut()
            .entity_mut(hero)
            .get_mut::<Transform>()
            .unwrap()
            .translation = Vec3::new(x as f32 * TILE, 5.0 * TILE + SPRITE_OFFSET_Y, 0.0);
        for _ in 0..6 {
            app.update();
        }
    }
    // Advance 4.0 seconds so collapse animations finish and destroyed_delay expires.
    for _ in 0..120 {
        app.update();
    }

    let (xenos, melters, mosquitoes, normal_spawning, eternal_spawning, eternal_entity) = {
        let world = app.world_mut();
        let mut normal_s = true;
        let mut eternal_s = false;
        let mut eternal_e = None;
        for (e, d) in world.query::<(Entity, &AlienDoor)>().iter(world) {
            assert!(d.is_destroyed(), "all 4 doors must have collapsed");
            assert_eq!(
                d.collapse_frame(),
                9,
                "collapse animation must finish at frame 9"
            );
            if d.def().kind == 2 && d.def().max_after_collapse == 0 {
                normal_s = d.is_spawning();
            }
            if d.def().kind == 2 && d.def().max_after_collapse == 1 {
                eternal_s = d.is_spawning();
                eternal_e = Some(e);
            }
        }
        let mut x = 0;
        let mut m = 0;
        let mut mosq = 0;
        for ex in world.query::<&MookExtra>().iter(world) {
            match ex.kind {
                MookKind::AlienXenomorph => x += 1,
                MookKind::AlienMelter => m += 1,
                MookKind::AlienMosquito => mosq += 1,
                _ => {}
            }
        }
        (x, m, mosq, normal_s, eternal_s, eternal_e.unwrap())
    };
    assert!(xenos >= 1, "AlienDoor[0] must spawn AlienXenomorph");
    assert!(melters >= 1, "AlienDoor[1] must spawn AlienMelter");
    assert!(mosquitoes >= 2, "AlienDoor[2,3] must spawn AlienMosquitoes");
    assert!(
        !normal_spawning,
        "Mosquito Normal stops spawning after collapse delay"
    );
    assert!(eternal_spawning, "Mosquito Eternal keeps spawning forever");

    // Kill the Eternal door's living mosquito and verify it respawns a replacement!
    let doomed: Vec<Entity> = {
        let world = app.world_mut();
        world
            .query_filtered::<(Entity, &FromDoor), With<Mook>>()
            .iter(world)
            .filter_map(|(e, f)| (f.0 == eternal_entity).then_some(e))
            .collect()
    };
    assert_eq!(doomed.len(), 1);
    for e in doomed {
        app.world_mut().entity_mut(e).despawn();
    }
    for _ in 0..45 {
        app.update();
    }
    let respawned = {
        let world = app.world_mut();
        world
            .query_filtered::<&FromDoor, With<Mook>>()
            .iter(world)
            .filter(|f| f.0 == eternal_entity)
            .count()
    };
    assert_eq!(
        respawned, 1,
        "Mosquito Eternal must respawn a replacement mosquito once its previous one dies"
    );
}

#[test]
fn amazon_survival_silence_and_30s_holdout_finale_end_to_end() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_amazon_survival"));
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(ExtractionSprites::default());
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(1.0 / 30.0)),
            update_triggers,
            update_music,
            update_top_text,
            follow_camera,
            update_extraction,
        )
            .chain(),
    );

    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(149.0 * TILE, 20.0 * TILE)),
            Transform::from_xyz(149.0 * TILE, 20.0 * TILE + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(149.0 * TILE, 20.0 * TILE, 0.0),
    ));

    // 1) Silence trigger [148,5]..[150,30] fades out MusicTrack::Alien.
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien
    );
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "Silence trigger LevelEvent(12) must fade out Alien music"
    );
    for _ in 0..75 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().hush() > 0.99,
        "Alien music fully faded to silence before holdout arena"
    );

    // 2) Enter `success` Area [170,23]..[175,27] to start the 30-second holdout.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(172.0 * TILE, 24.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    app.update();
    assert!(app.world().resource::<TriggerRuntime>().fired[0]);
    assert_eq!(
        app.world().resource::<TriggerRuntime>().variable("timer"),
        Some(30.0)
    );
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Overcast));
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::Rain)
    );

    // At t = 1.2 s: TimerDisplay shows "30 SECONDS LEFT".
    for _ in 0..36 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<TriggerRuntime>().top_text.as_deref(),
        Some("30 SECONDS LEFT")
    );
    {
        let world = app.world_mut();
        let (txt, vis) = world
            .query_filtered::<(&Text2d, &Visibility), With<HudTopText>>()
            .single(world)
            .expect("HudTopText must spawn for TextDisplayContinuous");
        assert_eq!(txt.0, "30 SECONDS LEFT");
        assert_eq!(*vis, Visibility::Inherited);
    }

    // At t = 4.0 s: CameraMove finished & locked X + Y + zoom; timer decremented;
    // all 5 Collapse cells destroyed; Xenomorphs spawned.
    for _ in 0..84 {
        app.update();
    }
    {
        let rt = app.world().resource::<TriggerRuntime>();
        assert!(rt.view.lock_x.is_some(), "holdout camera locks X");
        assert!(rt.view.lock_y.is_some(), "holdout camera locks Y");
        assert!(
            (rt.view.size - 1.33).abs() < 0.02,
            "holdout zoom locked at 1.33"
        );
        let t_val = rt.variable("timer").unwrap();
        assert!(
            (27.5..28.5).contains(&t_val),
            "timer after 4s (2s decrement): {t_val}"
        );
        assert_eq!(rt.top_text.as_deref(), Some("28 SECONDS LEFT"));
    }
    let grid_now = app.world().resource::<TerrainGrid>();
    for (c, r) in [(164, 12), (164, 10), (158, 11), (158, 13), (164, 14)] {
        assert_eq!(grid_now.cells[r][c], 0, "holdout collapse ({c}, {r})");
    }

    // Advance to t = 22.0 s (+18 s = 540 ticks): mosquitoes must have spawned via Way::Down!
    for _ in 0..540 {
        app.update();
    }
    let (xenos, mosquitoes) = {
        let world = app.world_mut();
        let x = world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|e| e.kind == MookKind::AlienXenomorph)
            .count();
        let m = world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|e| e.kind == MookKind::AlienMosquito)
            .count();
        (x, m)
    };
    assert!(
        xenos >= 4,
        "holdout must spawn Xenomorphs from below, got {xenos}"
    );
    assert!(
        mosquitoes >= 3,
        "holdout must spawn AlienMosquitoes from top via Way::Down, got {mosquitoes}"
    );
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Inactive,
        "helicopter must not arrive before t = 32 s"
    );

    // Advance to t = 31.4 s (+9.4 s = 282 ticks): StopTriggerAction("TimerDisplay") hides HUD text.
    for _ in 0..282 {
        app.update();
    }
    assert_eq!(
        app.world().resource::<TriggerRuntime>().top_text,
        None,
        "StopTriggerAction('TimerDisplay') must clear top text after 0.25 s vanishDelay"
    );
    {
        let world = app.world_mut();
        let vis = world
            .query_filtered::<&Visibility, With<HudTopText>>()
            .single(world)
            .unwrap();
        assert_eq!(*vis, Visibility::Hidden);
    }

    // Advance to t = 32.5 s (+1.1 s = 33 ticks): CallHelicopter arrives at (171, 23)!
    for _ in 0..33 {
        app.update();
    }
    let ext = app.world().resource::<ExtractionState>();
    assert_eq!(
        ext.phase,
        ExtractionPhase::Called,
        "CallHelicopter must summon extraction helicopter at t = 32 s"
    );
    assert_eq!(
        ext.order.map(|o| o.pickup),
        Some(Vec2::new(171.0 * TILE, 23.0 * TILE)),
        "CallHelicopter must target (171, 23)"
    );
}
