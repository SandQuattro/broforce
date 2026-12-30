//! `CheckPoint` and `SuperCheckpoint`.

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::brotality::Brotality;
use crate::decor::lay_ledges;
use crate::doodads::{
    Checkpoint, CheckpointFlag, DoodadSprites, PureEvil, spawn_doodads, update_checkpoint_flags,
    update_checkpoints,
};
use crate::exit_portal::ExitPortal;
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::level::{
    CAMPAIGN_MISSIONS, Doodad, LevelData, RestartPoint, load_mission_level, parse_level,
};
use crate::player::parachute::Parachute;
use bevy::audio::{PlaybackSettings, Volume};

const FLAG: u16 = 3;
const SATAN: u16 = 4;
const AIR_DROP: u16 = 75;
const TOWER: u16 = 33;
/// On the floor of `bro_app`.
const FLOOR: f32 = 8.0;

/// A level with a floor in row 0 and these doodads in row 1, and the hero in column
/// 3 of it.
fn road(doodads: &[(u16, i32)]) -> App {
    let mut app = bro_app(0);
    let grid = app.world().resource::<TerrainGrid>().clone();
    let mut level = LevelData::default();
    let place = |&(dtype, x)| Doodad {
        x,
        y: 1,
        dtype,
        variation: 0,
    };
    level.doodads = doodads.iter().map(place).collect();
    let sprites = DoodadSprites::default();
    let art = art();
    let world = app.world_mut();
    spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
    world.flush();
    app.init_resource::<RestartPoint>();
    app.init_resource::<ExtractionState>();
    app.add_systems(
        Update,
        (update_checkpoints, update_checkpoint_flags, lay_ledges)
            .chain()
            .after(update_player),
    );
    app
}

fn art() -> L1TerrainSprites {
    L1TerrainSprites::load(&local_assets_dir(), &mut Assets::<Image>::default())
}

fn is_reached(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<&Checkpoint>()
        .single(world)
        .unwrap()
        .activated
}

fn at(col: f32) -> Vec2 {
    Vec2::new(col * TILE, FLOOR)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// `Map.CheckCheckPoint`: 48 px.
#[test]
fn a_flag_rises_for_a_hero_who_stands_three_cells_away() {
    let mut app = road(&[(FLAG, 10)]);
    place_hero(&mut app, at(6.9));
    wait(&mut app, 0.1);
    assert!(!is_reached(&mut app));
    place_hero(&mut app, at(7.1));
    wait(&mut app, 0.1);
    assert!(is_reached(&mut app));
    let world = app.world_mut();
    let hero = world.query::<&Player>().single(world).unwrap();
    // `SetCheckPoint` and `GetCheckPointOffset`.
    assert_eq!(hero.spawn, Vec2::new(10.0 * TILE + 8.0, TILE + 16.0));
}

/// One who runs to it must come within 10 px.
#[test]
fn a_flag_waits_for_a_hero_who_runs_to_it() {
    let mut app = road(&[(FLAG, 10)]);
    place_hero(&mut app, at(6.0));
    let mut reached = None;
    for _ in 0..60 {
        step_app(&mut app, hold(false, false, false, true));
        if is_reached(&mut app) {
            reached = Some(player_state(&mut app).0.x);
            break;
        }
    }
    let gap = 10.0 * TILE - reached.expect("the flag is up");
    assert!((5.0..=10.0).contains(&gap), "{gap}");
}

/// `invisibleCheckPoint`: only its sounds tell of it.
#[test]
fn a_checkpoint_with_an_air_drop_is_unseen() {
    for (dtype, flags, sounds) in [
        (FLAG, 1, vec![Sfx::Checkpoint, Sfx::Cheer]),
        (AIR_DROP, 0, vec![Sfx::Checkpoint]),
    ] {
        let mut app = road(&[(dtype, 10), (SATAN, 13)]);
        app.add_message::<Sfx>();
        let world = app.world_mut();
        let mut pictures = world.query_filtered::<(), With<CheckpointFlag>>();
        assert_eq!(pictures.iter(world).count(), flags);
        let mut satan = world.query::<&mut PureEvil>();
        satan.single_mut(world).unwrap().alive = false;
        place_hero(&mut app, at(9.0));
        step_app(&mut app, PlayerInput::default());
        assert!(is_reached(&mut app));
        let heard: Vec<Sfx> = app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .filter(|sound| matches!(sound, Sfx::Checkpoint | Sfx::Cheer))
            .collect();
        assert_eq!(heard, sounds);
        // Such a one never ends a level.
        let heli = app.world().resource::<ExtractionState>();
        assert_eq!(heli.phase == ExtractionPhase::Inactive, flags == 0);
    }
}

/// `CheckPoint.ReactivateInternal`.
#[test]
fn he_comes_back_to_the_checkpoint_that_he_has_passed_last() {
    let mut app = road(&[(FLAG, 5), (AIR_DROP, 14)]);
    let mut last = |col: f32| {
        place_hero(&mut app, at(col));
        wait(&mut app, 0.1);
        let world = app.world_mut();
        let mut hero = world.query::<(&Player, &Parachute)>();
        let (hero, chute) = hero.single(world).unwrap();
        (hero.spawn.x, chute.drop)
    };
    let flag = (5.0 * TILE + 8.0, None);
    let sky = (14.0 * TILE + 8.0, Some(128.0));
    assert_eq!(last(5.0), flag);
    assert_eq!(last(14.0), sky);
    assert_eq!(last(9.5), sky);
    assert_eq!(last(5.0), flag);
}

/// `airDropExtraHeight` of the two prefabs.
#[test]
fn two_levels_have_checkpoints_with_an_air_drop() {
    let root = local_assets_dir();
    if !root.join(CAMPAIGN_MISSIONS[0].file).exists() {
        return;
    }
    let art = art();
    let mut drops = Vec::new();
    for (i, mission) in CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = load_mission_level(&root, i);
        let mut world = World::new();
        let grid = TerrainGrid::from_level(&level);
        let sprites = DoodadSprites::default();
        spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
        world.flush();
        let mut checkpoints = world.query::<&Checkpoint>();
        let mut heights: Vec<f32> = checkpoints.iter(&world).filter_map(|cp| cp.drop).collect();
        let places = heights.len();
        heights.dedup();
        if places > 0 {
            drops.push((mission.id, places, heights));
        }
    }
    let expected = [
        ("level_megasatan", 8, vec![128.0]),
        ("level_beefysatan", 10, vec![16.0]),
        ("level_hell_satan_taunt", 2, vec![16.0]),
        ("level_hell_worm_trap", 3, vec![16.0, 128.0]),
    ];
    assert_eq!(drops.len(), 4, "{drops:?}");
    for drop in expected {
        assert!(drops.contains(&drop), "{drops:?}");
    }
}

/// `IsBlockedByUnit`: only the evil ones do.
#[test]
fn mooks_do_not_hold_a_checkpoint() {
    let mut app = road(&[(FLAG, 10)]);
    spawn_mook(&mut app, at(10.0), 50);
    place_hero(&mut app, at(9.0));
    wait(&mut app, 0.1);
    assert!(is_reached(&mut app));
}

#[test]
fn satan_holds_the_last_checkpoint_and_its_helicopter() {
    let mut app = road(&[(FLAG, 10), (SATAN, 12)]);
    place_hero(&mut app, at(9.0));
    wait(&mut app, 0.1);
    assert!(!is_reached(&mut app));
    let world = app.world_mut();
    let mut satan = world.query::<&mut PureEvil>();
    satan.single_mut(world).unwrap().alive = false;
    wait(&mut app, 0.1);
    assert!(is_reached(&mut app));
    let heli = app.world().resource::<ExtractionState>();
    assert_ne!(heli.phase, ExtractionPhase::Inactive);
    assert!(portals(&mut app).is_empty());
}

fn portals(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut portals = world.query_filtered::<&Transform, With<ExitPortal>>();
    let places = portals.iter(world).map(|tf| tf.translation.truncate());
    places.collect()
}

/// `HeroLevelExitPortal`.
#[test]
fn a_portal_opens_at_the_last_checkpoint_of_hell() {
    let mut app = road(&[(FLAG, 10), (SATAN, 12)]);
    app.world_mut().resource_mut::<TerrainGrid>().is_hell = true;
    place_hero(&mut app, at(9.0));
    wait(&mut app, 0.1);
    assert!(portals(&mut app).is_empty());
    let world = app.world_mut();
    let mut satan = world.query::<&mut PureEvil>();
    satan.single_mut(world).unwrap().alive = false;
    wait(&mut app, 0.5);
    assert_eq!(portals(&mut app), [Vec2::new(11.0, 8.0) * TILE]);
    let heli = app.world().resource::<ExtractionState>();
    assert_eq!(heli.phase, ExtractionPhase::Inactive);

    let mut app = road(&[(FLAG, 10)]);
    app.world_mut().resource_mut::<TerrainGrid>().is_hell = true;
    place_hero(&mut app, at(9.0));
    wait(&mut app, 0.5);
    assert!(is_reached(&mut app) && portals(&mut app).is_empty());
}

/// In the city there is one Satan more long before the last checkpoint, and sixteen
/// missions end without a helicopter (including all four Congo cave missions, which
/// exit via `GiantElevator`).
#[test]
fn the_last_checkpoint_of_a_mission_is_the_one_that_satan_guards() {
    let root = local_assets_dir();
    if !root.join(CAMPAIGN_MISSIONS[0].file).exists() {
        return;
    }
    let art = art();
    let mut without_heli = 0;
    for (i, mission) in CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = load_mission_level(&root, i);
        let mut world = World::new();
        let grid = TerrainGrid::from_level(&level);
        let sprites = DoodadSprites::default();
        spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
        world.flush();
        let mut flags = world.query::<&Checkpoint>();
        let last: Vec<Vec2> = flags
            .iter(&world)
            .filter(|flag| flag.is_final)
            .map(|flag| flag.cell)
            .collect();
        let ends_on_elevator = level
            .doodads
            .iter()
            .any(|d| d.dtype == 48 && d.variation == 1);
        let ends_by_portal_event = level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
            matches!(
                a,
                crate::level::TriggerActionDef::CallHellPortal { .. }
                    | crate::level::TriggerActionDef::CallHelicopter { .. }
            )
        });
        let has_cp_near = |s: &Doodad| {
            level
                .doodads
                .iter()
                .any(|cp| matches!(cp.dtype, 3 | 33) && (cp.x - s.x).abs() + (cp.y - s.y).abs() < 4)
        };
        let is_evil =
            |d: &&Doodad| d.dtype == SATAN && !(level.meta.only_triggers_win && !has_cp_near(d));
        let Some(satan) = (!ends_on_elevator && !ends_by_portal_event)
            .then(|| level.doodads.iter().rfind(is_evil))
            .flatten()
        else {
            assert!(last.is_empty(), "{}: {last:?}", mission.id);
            without_heli += 1;
            continue;
        };
        let satan_pos = Vec2::new(satan.x as f32, satan.y as f32) * TILE;
        assert_eq!(last.len(), 1, "{}", mission.id);
        assert!(
            last[0].distance(satan_pos) < 64.0,
            "{}: {last:?}",
            mission.id
        );
    }
    assert_eq!(without_heli, 42);
}

#[test]
fn the_tower_is_built_of_its_parts_and_one_can_stand_on_it() {
    let mut app = road(&[(TOWER, 10)]);
    let world = app.world_mut();
    let mut parts = world.query::<&crate::decor::Decor>();
    let sheets: Vec<_> = parts.iter(world).map(|part| part.sheet()).collect();
    assert_eq!(sheets.len(), 7);
    let beepers = sheets.iter().filter(|sheet| sheet.contains("beeper"));
    assert_eq!(beepers.count(), 1);
    // The lower ledge is 23 px above the centre of the cell and the upper one 55.
    for (x, top) in [(-28.0, 23.0), (0.0, 55.0)] {
        place_hero(&mut app, Vec2::new(10.0 * TILE + x, TILE + top + 6.0));
        wait(&mut app, 0.5);
        let (feet, grounded, _) = player_state(&mut app);
        assert!(grounded);
        assert!((feet.y - TILE - top).abs() < 0.1, "{feet}");
    }
}

#[test]
fn the_flag_of_a_tower_rises_at_its_mast() {
    let mut app = road(&[(TOWER, 10)]);
    place_hero(&mut app, at(9.0));
    wait(&mut app, 1.0);
    let world = app.world_mut();
    let mut flags = world.query_filtered::<(&Transform, &Visibility), With<CheckpointFlag>>();
    let (tf, visibility) = flags.single(world).unwrap();
    let away = tf.translation.truncate() - Vec2::new(10.0, 1.0) * TILE;
    assert_eq!(away, Vec2::new(13.0, 99.0));
    assert_eq!(*visibility, Visibility::Inherited);
}

/// `GiveAllLifelessPlayersALife`: the body of the last bro still reaches the flag.
#[test]
fn a_dead_hero_without_lives_gets_one_at_a_tower() {
    for (dtype, left) in [(TOWER, 1), (FLAG, 0)] {
        let mut app = road(&[(dtype, 10)]);
        app.insert_resource(PlayerLives(0));
        place_hero(&mut app, at(9.0));
        let world = app.world_mut();
        let mut life = world.query::<&mut PlayerLife>().single_mut(world).unwrap();
        life.dead = true;
        life.hit_applied = true;
        life.timer = 1.0;
        wait(&mut app, 0.1);
        assert!(is_reached(&mut app));
        assert_eq!(app.world().resource::<PlayerLives>().0, left);
    }
}

#[test]
fn a_tower_does_not_add_lives_to_those_who_have_them() {
    let mut app = road(&[(TOWER, 10)]);
    app.insert_resource(PlayerLives(1));
    place_hero(&mut app, at(9.0));
    wait(&mut app, 0.1);
    assert!(is_reached(&mut app));
    assert_eq!(app.world().resource::<PlayerLives>().0, 1);
}

#[test]
fn only_a_tower_is_where_a_failed_mission_starts_again() {
    for (dtype, start) in [(TOWER, Some((10, 1))), (FLAG, None)] {
        let mut app = road(&[(dtype, 10)]);
        place_hero(&mut app, at(9.0));
        wait(&mut app, 0.1);
        assert_eq!(app.world().resource::<RestartPoint>().0, start);
    }
}

/// `NotifyCaptureCheckPoint` and `CacheStats`.
#[test]
fn a_tower_keeps_the_meter_for_the_next_try() {
    for (dtype, level) in [(TOWER, 1), (FLAG, 0)] {
        let mut app = road(&[(dtype, 10)]);
        app.init_resource::<Brotality>();
        place_hero(&mut app, at(9.0));
        wait(&mut app, 0.1);
        let from_tower = app.world().resource::<RestartPoint>().0.is_some();
        let mut meter = app.world_mut().resource_mut::<Brotality>();
        // With the 3 for the checkpoint it is above the first bar.
        meter.gain(10.0, 1.0);
        assert_eq!(meter.level(), 1);
        meter.restart(from_tower);
        meter.gain(10.0, 1.0);
        assert_eq!(meter.level(), level);
    }
}

fn outpost() -> Option<LevelData> {
    let text = std::fs::read_to_string(local_assets_dir().join("levels/level3b.full"));
    Some(parse_level(&text.ok()?).unwrap())
}

/// `SetStartFromHorizontalSuperCheckPoint`: nothing is left of the level six cells
/// before the tower, and the hero comes by helicopter.
#[test]
fn a_mission_starts_again_at_the_tower() {
    const HELICOPTER: u8 = 2;
    let Some(mut level) = outpost() else {
        return;
    };
    let tower = level.doodads.iter().find(|d| d.dtype == TOWER).unwrap();
    let cell = (tower.x, tower.y);
    level.start_from(cell);
    assert_eq!(level.meta.spawn_mode, HELICOPTER);
    assert_eq!(level.start_location(), Vec2::new(122.0, 18.0) * TILE);
    assert!(level.raw_terrain.iter().all(|row| row[..116] == [0; 116]));
    assert!(level.raw_terrain.iter().any(|row| row[116] != 0));
    let mooks = level.doodads.iter().filter(|d| d.dtype == 5);
    let first = mooks.map(|d| d.x).min().unwrap();
    assert!(first >= 116, "{first}");
    let trees = level.doodads.iter().filter(|d| d.dtype == 17);
    assert!(
        trees.map(|d| d.x).min().unwrap() < 116,
        "the background stays"
    );
    let edge = 116.0 * TILE;
    assert!(level.initial_camera().x >= edge + crate::parallax::VIEW_HALF_WIDTH);
    assert_eq!(TerrainGrid::from_level(&level).left_edge(), edge);
}

#[test]
fn the_hero_cannot_leave_the_level_to_the_left() {
    let mut app = bro_app(0);
    app.world_mut().resource_mut::<TerrainGrid>().first_col = 5;
    place_hero(&mut app, at(7.0));
    run_for(&mut app, 1.0, hold(false, false, true, false));
    let x = player_state(&mut app).0.x;
    assert!((x - 5.0 * TILE - TERRAIN_HALF.x).abs() < 0.1, "{x}");
}

/// The blocks up to 32 px away from a tower become steel instead of falling.
#[test]
fn the_ground_below_a_tower_turns_to_steel() {
    let mut level = LevelData {
        width: 12,
        height: 2,
        raw_terrain: vec![vec![1; 12], vec![0; 12]],
        raw_back: vec![vec![0; 12]; 2],
        ..default()
    };
    for (dtype, reach) in [(FLAG, 1), (TOWER, 2)] {
        level.doodads = vec![Doodad {
            x: 6,
            y: 1,
            dtype,
            variation: 0,
        }];
        let grid = TerrainGrid::from_level(&level);
        let mut cols: Vec<usize> = grid.steel_on_collapse.iter().map(|cell| cell.0).collect();
        cols.sort_unstable();
        assert_eq!(cols, (6 - reach..=6 + reach).collect::<Vec<_>>());
    }
}

/// `SpatialSound`: silent 128 px away.
#[test]
fn the_flag_that_is_up_flaps_aloud() {
    let mut app = road(&[(TOWER, 10)]);
    app.insert_resource(crate::audio::tests::silent_bank());
    app.add_systems(Update, crate::ambience::flap_flags);
    wait(&mut app, 0.1);
    let world = app.world_mut();
    let mut loops = world.query_filtered::<&PlaybackSettings, With<Checkpoint>>();
    assert_eq!(loops.iter(world).count(), 0);
    place_hero(&mut app, at(8.0));
    wait(&mut app, 0.1);
    let Volume::Linear(volume) = loops.single(app.world()).unwrap().volume else {
        panic!("a linear volume");
    };
    assert!((0.5..0.6).contains(&volume), "{volume}");
}
