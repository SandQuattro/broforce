//! `GameModeController.LevelFinish` and what calls it.

use super::barrels::count;
use super::beefy_satan::place_hero;
use super::spikes::count_lives;
use super::*;
use crate::assets::local_assets_dir;
use crate::bosses::{
    InteractiveSprites, press_elevator, run_giant_elevator, spawn_interactive_and_bosses,
};
use crate::doodads::DoodadSprites;
use crate::enemies::{MookTank, spawn_world_hazards_and_bosses, update_tanks_and_ziplines};
use crate::extraction::{ExtractionHeli, ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::level::{CAMPAIGN_MISSIONS, CampaignState, LevelData, load_mission_level};
use crate::save::CampaignProgress;
use crate::terrain::OneWayPlatforms;
use crate::triggers::{TriggerRuntime, update_triggers};
use crate::vehicles::{Roofs, ride_roofs};
use crate::villagers::Bubble;

/// On the floor of `bro_app`.
const PLACE: Vec2 = Vec2::new(5.0 * TILE, 8.0);

/// A hero with one life in a level that nobody has finished yet.
fn mission() -> App {
    let mut app = bro_app(0);
    app.init_resource::<ExtractionState>();
    app.init_resource::<MissionFail>();
    app.init_resource::<CampaignState>();
    app.init_resource::<CampaignProgress>();
    app.insert_resource(PlayerLives(1));
    app.add_systems(Update, update_extraction.after(update_player));
    place_hero(&mut app, PLACE);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn end(app: &App) -> &ExtractionState {
    app.world().resource::<ExtractionState>()
}

fn finish(app: &mut App, delay: f32) {
    app.world_mut()
        .resource_mut::<ExtractionState>()
        .finish_in(delay);
}

fn is_completed(app: &App) -> bool {
    app.world().resource::<CampaignProgress>().is_completed(0)
}

fn life(app: &mut App) -> Mut<'_, PlayerLife> {
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap()
}

/// `winTimer`.
#[test]
fn the_victory_screen_comes_two_seconds_after_the_end_and_without_a_helicopter() {
    let mut app = mission();
    finish(&mut app, 1.0);
    wait(&mut app, 0.9);
    assert!(!end(&app).is_over());
    wait(&mut app, 0.2);
    assert!(end(&app).is_over());
    assert!(!end(&app).is_boarded() && !end(&app).heli_active());
    wait(&mut app, 1.8);
    assert!(!is_completed(&app));
    wait(&mut app, 0.2);
    assert!(is_completed(&app) && end(&app).overlay_spawned);
    assert_eq!(count::<ExtractionHeli>(&mut app), 0);
}

#[test]
fn the_first_end_counts() {
    let mut app = mission();
    finish(&mut app, 0.5);
    finish(&mut app, 5.0);
    wait(&mut app, 0.6);
    assert!(end(&app).is_over());
    wait(&mut app, 2.1);
    finish(&mut app, 0.0);
    wait(&mut app, 0.1);
    assert!(end(&app).overlay_spawned, "the screen does not come again");
}

/// He is not on a helicopter.
#[test]
fn the_hero_of_a_finished_level_walks_on() {
    let mut app = mission();
    finish(&mut app, 0.0);
    run_for(&mut app, 0.5, hold(false, false, false, true));
    let (feet, ..) = player_state(&mut app);
    assert!(feet.x > PLACE.x + 30.0, "{feet}");
}

#[test]
fn fire_leads_to_the_next_mission() {
    let mut app = mission();
    finish(&mut app, 0.0);
    wait(&mut app, 1.9);
    let fire = PlayerInput {
        fire_just_pressed: true,
        ..default()
    };
    step_app(&mut app, fire);
    assert!(!app.world().resource::<MissionFail>().restart);
    wait(&mut app, 1.2);
    step_app(&mut app, fire);
    assert!(app.world().resource::<MissionFail>().restart);
    assert_eq!(app.world().resource::<CampaignState>().index, 1);
}

/// `HeroController.Update` asks for `LevelFinished` before it fails a mission.
#[test]
fn a_death_after_the_end_fails_nothing() {
    for (delay, fails) in [(0.0, false), (60.0, true)] {
        let mut app = mission();
        count_lives(&mut app);
        app.insert_resource(PlayerLives(1));
        app.add_systems(Update, update_player_life.after(update_player));
        finish(&mut app, delay);
        wait(&mut app, 0.1);
        let mut life = life(&mut app);
        life.dead = true;
        life.timer = 0.5;
        wait(&mut app, 1.0);
        assert_eq!(app.world().resource::<PlayerLives>().0, 0);
        assert_eq!(app.world().resource::<MissionFail>().active, fails);
    }
}

/// Also below the level, where the elevator of the aliens takes him.
#[test]
fn the_abyss_does_not_kill_after_the_end() {
    for (delay, dies) in [(0.0, false), (60.0, true)] {
        let mut app = mission();
        finish(&mut app, delay);
        wait(&mut app, 0.1);
        place_hero(&mut app, Vec2::new(PLACE.x, -200.0));
        wait(&mut app, 0.1);
        assert_eq!(life(&mut app).dead, dies);
    }
}

/// `MinibossEndCheck`: `SetAllHeroesInvulnerable(30f)`.
#[test]
fn nothing_hurts_the_hero_while_a_miniboss_blows_up() {
    let mut app = mission();
    wait(&mut app, 0.1);
    assert_eq!(life(&mut app).invuln, 0.0);
    blow_up(&mut app, PLACE);
    wait(&mut app, 0.1);
    assert!(life(&mut app).invuln > 29.0);
    wait(&mut app, 2.8);
    assert!(!end(&app).is_over());
    wait(&mut app, 0.5);
    assert!(end(&app).is_over());
}

fn blow_up(app: &mut App, wreck: Vec2) {
    app.world_mut()
        .resource_mut::<ExtractionState>()
        .finish_miniboss(wreck);
}

/// It rises after the last blast.
#[test]
fn the_camera_looks_at_the_wreck_of_a_miniboss() {
    let mut app = mission();
    let sky = TerrainGrid {
        width: 100,
        height: 60,
        cells: vec![vec![0; 100]; 60],
        back: vec![vec![0; 100]; 60],
        ..default()
    };
    app.insert_resource(sky);
    app.add_systems(Update, follow_camera.after(update_extraction));
    let camera = Transform::from_xyz(800.0, 480.0, 0.0);
    let camera = app.world_mut().spawn((ParallaxCamera, camera)).id();
    let wreck = Vec2::new(1000.0, 400.0);
    for _ in 0..120 {
        blow_up(&mut app, wreck);
        wait(&mut app, 1.0 / 60.0);
    }
    let seen = |app: &App| {
        let camera = app.world().get::<Transform>(camera).unwrap();
        camera.translation.truncate()
    };
    let middle = seen(&app);
    assert!(
        middle.distance(wreck + Vec2::new(0.0, 24.0)) < 1.0,
        "{middle}"
    );
    wait(&mut app, 2.0);
    let before = seen(&app);
    wait(&mut app, 1.0);
    let after = seen(&app);
    assert!((after.y - before.y - 60.0).abs() < 4.0, "{before} {after}");
    assert!((after.x - before.x).abs() < 0.1);
}

/// The mission `id` with its events, and the hero in this cell.
fn campaign(id: &str, cell: (i32, i32)) -> Option<App> {
    let root = local_assets_dir();
    let index = CAMPAIGN_MISSIONS.iter().position(|m| m.id == id).unwrap();
    if !root.join(CAMPAIGN_MISSIONS[index].file).exists() {
        return None;
    }
    let mut app = mission();
    let level = load_mission_level(&root, index);
    let grid = TerrainGrid::from_level(&level);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(level);
    app.init_resource::<TriggerRuntime>();
    app.add_systems(Update, update_triggers.before(update_extraction));
    place_hero(
        &mut app,
        Vec2::new(cell.0 as f32, cell.1 as f32 - 0.5) * TILE,
    );
    Some(app)
}

/// `LevelEventActionType.LevelEndSuccess`.
#[test]
fn the_swamp_of_hell_ends_at_its_far_end() {
    for (col, ends) in [(208, false), (210, true)] {
        let Some(mut app) = campaign("level_hell1", (col, 40)) else {
            return;
        };
        wait(&mut app, 0.2);
        assert!(!end(&app).is_over());
        wait(&mut app, 0.3);
        assert_eq!(end(&app).is_over(), ends);
        assert!(!end(&app).heli_active());
    }
}

/// `TriggerType.Entity`: the tank with the tag of the trigger is dead.
#[test]
fn the_great_tank_ends_its_level() {
    let Some(mut app) = campaign("level_mooklauncher", (20, 20)) else {
        return;
    };
    let turn = (update_tanks_and_ziplines, crate::tanks::wreck_tanks).chain();
    app.add_systems(Update, turn.after(update_player));
    app.init_resource::<crate::enemies::ZiplineRide>();
    let level = app.world().resource::<LevelData>().clone();
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, None, &grid, &level);
    world.flush();
    wait(&mut app, 1.5);
    assert!(!end(&app).is_over());
    let world = app.world_mut();
    let mut tanks = world.query::<&mut MookTank>();
    tanks.single_mut(world).unwrap().hp = 0;
    wait(&mut app, 0.9);
    assert!(!end(&app).is_over());
    wait(&mut app, 0.2);
    assert!(end(&app).is_over());
}

/// `level_alien1`: cell (143, 29).
const LIFT: Vec2 = Vec2::new(143.0 * TILE, 29.0 * TILE);
/// `Floor` and its collider.
const LIFT_FLOOR: f32 = LIFT.y + 24.0;

/// The hero on the elevator of the aliens, this far from its middle.
fn lift(x: f32) -> Option<App> {
    let mut app = campaign("level_alien1", (20, 20))?;
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(
        Update,
        (
            press_elevator.before(update_player),
            (run_giant_elevator, ride_roofs)
                .chain()
                .after(update_player)
                .before(update_extraction),
        ),
    );
    let level = app.world().resource::<LevelData>().clone();
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let sprites = InteractiveSprites::default();
    spawn_interactive_and_bosses(&mut world.commands(), &sprites, &grid, &level);
    world.flush();
    place_hero(&mut app, Vec2::new(LIFT.x + x, LIFT_FLOOR));
    wait(&mut app, 0.5);
    Some(app)
}

fn press(app: &mut App) {
    let melee = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(app, melee);
}

fn lift_at(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    let mut lifts = world.query_filtered::<&Transform, With<Roofs>>();
    lifts.single(world).unwrap().translation.truncate()
}

/// `GiantElevator`: down to the right at 33 px/s each way, and the end after
/// 0.75 s.
#[test]
fn the_elevator_of_the_aliens_takes_the_hero_out_of_the_level() {
    let Some(mut app) = lift(0.0) else {
        return;
    };
    let place = lift_at(&mut app);
    let (feet, ..) = player_state(&mut app);
    assert_eq!(feet, Vec2::new(LIFT.x, LIFT_FLOOR));
    press(&mut app);
    wait(&mut app, 0.7);
    assert!(!end(&app).is_over());
    wait(&mut app, 0.1);
    assert!(end(&app).is_over() && !end(&app).heli_active());
    wait(&mut app, 2.2);
    let way = lift_at(&mut app) - place;
    // It gathers speed for 0.05 s.
    assert!(way.distance(Vec2::new(97.0, -97.0)) < 3.0, "{way}");
    let (feet, ..) = player_state(&mut app);
    let ridden = feet - Vec2::new(LIFT.x, LIFT_FLOOR);
    assert!(ridden.distance(way) < 0.6, "{ridden} {way}");
    wait(&mut app, 3.0);
    assert!(!life(&mut app).dead);
}

#[test]
fn the_elevator_waits_for_the_button() {
    for (x, stands) in [(0.0, true), (70.0, true), (82.0, false)] {
        let Some(mut app) = lift(x) else {
            return;
        };
        let place = lift_at(&mut app);
        run_for(&mut app, 0.3, hold(true, false, false, false));
        wait(&mut app, 1.0);
        // The floor is no platform that one can leave downwards.
        run_for(&mut app, 0.5, hold(false, true, false, false));
        if x != 0.0 {
            press(&mut app);
        }
        wait(&mut app, 1.0);
        assert_eq!(lift_at(&mut app), place);
        assert!(!end(&app).is_over());
        assert_eq!(player_state(&mut app).0.y == LIFT_FLOOR, stands, "{x}");
    }
}

/// `MobileSwitch`: the bubble shows up 20 px from the button.
#[test]
fn the_elevator_calls_the_hero_to_the_button() {
    for (x, calls) in [(18.0, true), (22.0, false)] {
        let Some(mut app) = lift(x) else {
            return;
        };
        let world = app.world_mut();
        let mut bubbles = world.query::<&Bubble>();
        assert_eq!(!bubbles.single(world).unwrap().is_hidden(), calls, "{x}");
    }
}
