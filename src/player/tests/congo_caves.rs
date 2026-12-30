//! E2E verification for Congo Mission 3 — `Back To Back`
//! (`WM_AlienMission2(mouse)[2]` -> `level_congo_backtoback`, `156x32`) and
//! Congo Mission 4 — `Brute & Spikes`
//! (`WM_AlienMission2(mouse)[3]` -> `level_congo_brute`, `184x32`):
//! `GiantElevator` completion without Satan, `AlienLadder` (`FG 39`),
//! `SpawnPoint(1)` instant start, `AlienCage` (`Doodad69`), `CaveParallax1(16)`,
//! `TrapAlien`, `AlienGiantSandWorm`, `AlienXenomorph` sequential `Order::Path` +
//! `Order::Alert`, and `AlienBrute` `Acting` (`Order::Face`, `Order::Look`).

use std::time::Duration;

use super::beefy_satan::place_hero;
use super::*;
use crate::alien_ai::{Climber, run_climbers};
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::bone_trap::BoneTrap;
use crate::bosses::{
    AlienSandwormBoss, InteractiveSprites, press_elevator, run_giant_elevator,
    spawn_interactive_and_bosses,
};
use crate::cutscene::CutsceneState;
use crate::doodads::{
    Checkpoint, DoodadSprites, Mook, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads,
    update_brute_charges, update_mooks,
};
use crate::drips::Drip;
use crate::extraction::{ExtractionState, update_extraction};
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, Player, PlayerLife, PlayerLives};
use crate::scenes::{Acting, Order, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::{Roofs, ride_roofs};
use crate::vfx::VfxEvent;
use crate::weather::Weather;

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn cave_app(level: LevelData) -> App {
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let sprites = DoodadSprites::default();
    let interactive = InteractiveSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&local_assets_dir(), &mut images);

    let mut app = bro_app(0);
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<crate::flow::MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(DoodadSprites::default());
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let world = app.world_mut();
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_interactive_and_bosses(&mut world.commands(), &interactive, &grid, &level);
        let cam_pos = level.initial_camera();
        world.spawn((
            ParallaxCamera,
            Transform::from_xyz(cam_pos.x, cam_pos.y, 0.0),
        ));
        world.flush();
    }

    app.add_systems(
        Update,
        (
            press_elevator.before(update_player),
            (
                update_triggers,
                run_climbers,
                update_mooks,
                update_brute_charges,
                run_giant_elevator,
                ride_roofs,
                update_extraction,
            )
                .chain()
                .after(update_player),
        ),
    );
    app
}

fn step_with(app: &mut App, input: PlayerInput, frames: usize) {
    for _ in 0..frames {
        step_app(app, input);
    }
}

#[test]
fn congo_back_to_back_loads_with_cave_props_sandworm_ladder_and_giant_elevator() {
    let root = local_assets_dir();
    let idx = mission_index("level_congo_backtoback");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Congo);
    assert_eq!(mission.stage, 2);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (156, 32));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("Back To Back has bloom");
    assert!((bloom.0 - 1.0948).abs() < 0.001);
    assert!((bloom.1 - 1.2026).abs() < 0.001);

    // SpawnPoint var 1 at (11, 7) gives instant start without transport.
    assert_eq!(level.spawn_point(), Some(Vec2::new(11.0, 7.0) * TILE));
    assert_eq!(level.start_location(), Vec2::new(11.0, 7.0) * TILE);

    // CaveParallax1 var 16 (28 instances) and all other cave parallax assets must load.
    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    assert!(
        bg.by_name.contains_key("cave_60_16"),
        "CaveParallax1 var 16 must load from caves manifest"
    );
    for d in level
        .doodads
        .iter()
        .filter(|d| (60..=62).contains(&d.dtype))
    {
        let key = format!("cave_{}_{}", d.dtype, d.variation);
        assert!(
            bg.by_name.contains_key(&key),
            "missing cave parallax asset {key}"
        );
    }

    // FG 39 (AlienLadder) shaft at col 113, rows 6..=14 is climbable and indestructible.
    let grid = TerrainGrid::from_level(&level);
    let mut health = TerrainHealth::from_grid(&grid);
    for row in 6..=14 {
        assert_eq!(grid.raw(113, row), 39, "expected FG 39 at (113, {row})");
        assert!(grid.is_ladder(113, row), "FG 39 must be climbable ladder");
        let mut g = grid.clone();
        crate::terrain::damage_terrain_cell(&mut g, &mut health, 113, row as usize, 999);
        assert_eq!(g.raw(113, row), 39, "AlienLadder must be indestructible");
    }

    // Verify spawned entities.
    let mut app = cave_app(level);
    let world = app.world_mut();
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 0);
    assert_eq!(world.query::<&AlienSandwormBoss>().iter(world).count(), 1);
    assert_eq!(world.query::<&Checkpoint>().iter(world).count(), 3);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    assert_eq!(world.query::<&BoneTrap>().iter(world).count(), 4);
    assert!(
        world.query::<&Drip>().iter(world).count() > 0,
        "Doodad71 var 0 must spawn ceiling water drips"
    );
    let xenos = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::AlienXenomorph)
        .count();
    assert_eq!(xenos, 28);
    let lift = world
        .query_filtered::<&Transform, With<Roofs>>()
        .single(world)
        .expect("Back To Back ends via GiantElevator")
        .translation
        .truncate();
    assert_eq!(lift, Vec2::new(141.0, 9.0) * TILE);
}

#[test]
fn congo_back_to_back_alien_swarm_paths_sequentially_alerts_and_giant_elevator_completes_level() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_congo_backtoback"));
    let mut app = cave_app(level);

    // Step hero into `Alien Swarm` trigger [55, 2]..[66, 11].
    place_hero(&mut app, Vec2::new(60.0 * TILE, 5.0 * TILE - 8.0));
    // Advance 0.35s (21 frames at 60 Hz): delay=0.2 (`Alien4_2`) and delay=0.3 (`Alien2`) fire.
    step_with(&mut app, PlayerInput::default(), 21);

    // `Alien4_2` at (93, 10) has `[Path(79, 5), Path(73, 5), Alert]`.
    // After receiving orders it must be climbing toward its FIRST waypoint (`is_coming`)
    // while keeping `[Path(73, 5), Alert]` queued (not skipped on frame 2).
    let (has_second_path, is_coming) = {
        let world = app.world_mut();
        let mut q = world.query::<(&Role, Option<&Acting>, &Climber)>();
        q.iter(world)
            .find(|(role, _, _)| role.0 == (93, 10))
            .map(|(_, acting, climber)| {
                let queued = acting.and_then(Acting::front) == Some(Order::Path((73, 5)));
                (queued, climber.is_coming())
            })
            .expect("Alien4_2 at (93, 10) must exist")
    };
    assert!(
        is_coming,
        "Alien4_2 must start climbing via Mind::Comes on its first Order::Path"
    );
    assert!(
        has_second_path,
        "Alien4_2 must keep its second Order::Path((73, 5)) queued until the first finishes"
    );

    // Direct test of `Order::Alert` on a calm Climber: enters hunting state immediately.
    let test_xeno = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &Role, &Climber)>();
        let (ent, _, climber) = q
            .iter(world)
            .find(|(_, role, _)| role.0 == (75, 22))
            .expect("Alien3 at (75, 22) must exist");
        assert!(!climber.is_hunting());
        ent
    };
    app.world_mut()
        .entity_mut(test_xeno)
        .insert(Acting::new(vec![Order::Alert]));
    step_with(&mut app, PlayerInput::default(), 2);
    let xeno_hunting = app
        .world()
        .get::<Climber>(test_xeno)
        .expect("Climber")
        .is_hunting();
    assert!(
        xeno_hunting,
        "Order::Alert must transition Climber into hunting (BecomeAlert)"
    );
    assert!(
        app.world().get::<Acting>(test_xeno).is_none(),
        "Acting must be removed once Order::Alert finishes"
    );

    // Step hero into `Worm` trigger [109, 5]..[115, 15] -> starts scripted CameraMove.
    assert!(
        app.world()
            .resource::<TriggerRuntime>()
            .camera_target()
            .is_none()
    );
    place_hero(&mut app, Vec2::new(111.0 * TILE, 6.0 * TILE - 8.0));
    step_with(&mut app, PlayerInput::default(), 2);
    assert!(
        app.world()
            .resource::<TriggerRuntime>()
            .camera_target()
            .is_some(),
        "Worm trigger must start a scripted CameraMove"
    );

    // Place hero on the GiantElevator at (141, 9), activate its switch, and confirm completion!
    let lift_floor = 9.0 * TILE + 24.0;
    place_hero(&mut app, Vec2::new(141.0 * TILE, lift_floor));
    step_with(&mut app, PlayerInput::default(), 5);
    assert!(!app.world().resource::<ExtractionState>().is_over());
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..default()
        },
    );
    // Advance 0.85s (51 frames at 60 Hz > 0.75s victoryDelay).
    step_with(&mut app, PlayerInput::default(), 51);
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "GiantElevator at (141, 9) must complete Back To Back without Satan"
    );
}

#[test]
fn congo_brute_and_spikes_loads_with_bone_traps_boulders_brute_and_giant_elevator() {
    let root = local_assets_dir();
    let idx = mission_index("level_congo_brute");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Congo);
    assert_eq!(mission.stage, 3);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (184, 32));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("Brute & Spikes has bloom");
    assert!((bloom.0 - 0.3115).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

    // SpawnPoint var 1 at (7, 13) gives instant start.
    assert_eq!(level.spawn_point(), Some(Vec2::new(7.0, 13.0) * TILE));
    assert_eq!(level.start_location(), Vec2::new(7.0, 13.0) * TILE);

    // Confirm triggers: Brute (Face + Look) and Bloom (1.3047, 1.1992).
    let has_brute_orders = level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::Orders {
                cell: (111, 8),
                orders,
                ..
            } if orders == &[Order::Face(122, 0.2), Order::Look]
        )
    });
    assert!(
        has_brute_orders,
        "Brute trigger must target (111, 8) with [Face(122, 0.2), Look]"
    );

    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    for d in level
        .doodads
        .iter()
        .filter(|d| (60..=62).contains(&d.dtype))
    {
        let key = format!("cave_{}_{}", d.dtype, d.variation);
        assert!(
            bg.by_name.contains_key(&key),
            "missing cave parallax asset {key}"
        );
    }

    let mut app = cave_app(level);
    let world = app.world_mut();
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 0);
    assert_eq!(world.query::<&Checkpoint>().iter(world).count(), 4);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    assert_eq!(world.query::<&BoneTrap>().iter(world).count(), 87);

    let brutes: Vec<(i32, i32)> = world
        .query::<(&MookExtra, &Role)>()
        .iter(world)
        .filter(|(ex, _)| ex.kind == MookKind::AlienBrute)
        .map(|(_, role)| role.0)
        .collect();
    assert_eq!(brutes, vec![(111, 8)]);

    let lift = world
        .query_filtered::<&Transform, With<Roofs>>()
        .single(world)
        .expect("Brute & Spikes ends via GiantElevator")
        .translation
        .truncate();
    assert_eq!(lift, Vec2::new(165.0, 7.0) * TILE);
}

#[test]
fn congo_brute_and_spikes_brute_acting_bloom_trigger_and_giant_elevator_completion() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_congo_brute"));
    let mut app = cave_app(level);

    // 1) Entering `Bloom` trigger [41, 0]..[47, 26] updates Weather glow to (1.3047, 1.1992).
    let before_glow = app
        .world()
        .resource::<Weather>()
        .glow
        .expect("initial bloom");
    place_hero(&mut app, Vec2::new(44.0 * TILE, 12.0 * TILE - 8.0));
    step_with(&mut app, PlayerInput::default(), 2);
    app.world_mut().resource_mut::<Weather>().advance(2.0);
    let after_glow = app
        .world()
        .resource::<Weather>()
        .glow
        .expect("updated bloom");
    assert!(
        after_glow.intensity > before_glow.intensity * 3.0,
        "Bloom trigger must boost intensity from 0.3115x to 1.3047x ({before_glow:?} -> {after_glow:?})"
    );

    // 2) Ensure the AlienBrute at (111, 8) starts facing LEFT (-1.0) so we prove
    //    `Acting([Order::Face(122, 0.2), Order::Look])` turns him RIGHT (+1.0) and alerts him!
    let brute = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &mut Mook, &MookExtra, &Role)>();
        let (ent, mut mook, ex, _) = q
            .iter_mut(world)
            .find(|(_, _, ex, role)| ex.kind == MookKind::AlienBrute && role.0 == (111, 8))
            .expect("AlienBrute at (111, 8)");
        mook.facing = -1.0;
        assert!(!ex.brute.on);
        ent
    };

    // Move camera near the Brute arena and step hero into trigger [115, 7]..[122, 11].
    {
        let world = app.world_mut();
        let mut cam = world
            .query_filtered::<&mut Transform, With<ParallaxCamera>>()
            .single_mut(world)
            .unwrap();
        cam.translation.x = 116.0 * TILE;
        cam.translation.y = 10.0 * TILE;
    }
    place_hero(&mut app, Vec2::new(118.0 * TILE, 8.0 * TILE - 8.0));
    step_with(&mut app, PlayerInput::default(), 1);
    assert!(
        app.world().get::<Acting>(brute).is_some(),
        "Brute trigger must assign Acting orders to AlienBrute at (111, 8)"
    );

    // Advance 0.5s (30 frames at 60 Hz): Face(122, 0.2) completes after 0.25s, Look finishes,
    // Acting clears, and AlienBrute faces right (+1.0) and enters alert hunting mode!
    step_with(&mut app, PlayerInput::default(), 30);
    let (facing, hunting, still_acting) = {
        let world = app.world();
        let mook = world.get::<Mook>(brute).expect("Brute alive");
        let ex = world.get::<MookExtra>(brute).expect("Brute extra");
        (
            mook.facing,
            ex.brute.on,
            world.get::<Acting>(brute).is_some(),
        )
    };
    assert_eq!(facing, 1.0, "Order::Face(122, 0.2) must turn Brute right");
    assert!(!still_acting, "Acting must complete after Face + Look");
    assert!(
        hunting,
        "AlienBrute must spot the hero and start hunting after Face + Look"
    );

    // 3) Place hero on GiantElevator at (165, 7), press switch, verify completion!
    // Reset hero alive state in case the Brute already reached him.
    {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&mut PlayerLife, With<Player>>();
        q.single_mut(world).unwrap().dead = false;
    }
    let lift_floor = 7.0 * TILE + 24.0;
    place_hero(&mut app, Vec2::new(165.0 * TILE, lift_floor));
    step_with(&mut app, PlayerInput::default(), 5);
    assert!(!app.world().resource::<ExtractionState>().is_over());
    step_app(
        &mut app,
        PlayerInput {
            melee_just_pressed: true,
            ..default()
        },
    );
    let mut t = Duration::ZERO;
    for _ in 0..51 {
        step_app(&mut app, PlayerInput::default());
        t += Duration::from_secs_f64(1.0 / 60.0);
    }
    assert!(
        t.as_secs_f32() > 0.75 && app.world().resource::<ExtractionState>().is_over(),
        "GiantElevator at (165, 7) must complete Brute & Spikes without Satan"
    );
}
