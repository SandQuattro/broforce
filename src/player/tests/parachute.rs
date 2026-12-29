//! The hero who comes back from the sky after a checkpoint with an air drop.

use super::spikes::count_lives;
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{DoodadSprites, EnemyBullet, spawn_doodads, update_checkpoints};
use crate::extraction::ExtractionState;
use crate::force_field::{ForceField, grow_fields, raise_field};
use crate::level::{Doodad, LevelData, RestartPoint};
use crate::parallax::ParallaxCamera;
use crate::player::parachute::{HeroCanopy, Parachute, run_parachute};
use crate::player::tests::beefy_satan::place_hero;
use crate::triggers::view_half;

const FLAG: u16 = 3;
const AIR_DROP: u16 = 75;
const HIGH: i32 = 0;
const LOW: i32 = 1;
/// Where the hero comes back: 24 px beside the checkpoint of column 10.
const SIDE: f32 = 10.0 * TILE + 24.0;
/// The middle of the picture.
const EYE: f32 = 200.0;

/// The hero dies next to a checkpoint in column 10. `row` is that of the checkpoint.
fn dies_at(dtype: u16, variation: i32, row: i32, shape: impl Fn(&mut TerrainGrid)) -> App {
    let mut grid = TerrainGrid {
        width: 40,
        height: 60,
        cells: vec![vec![0; 40]; 60],
        back: vec![vec![0; 40]; 60],
        ..default()
    };
    grid.cells[0].fill(2);
    shape(&mut grid);
    let checkpoint = Doodad {
        x: 10,
        y: row,
        dtype,
        variation,
    };
    let level = LevelData {
        doodads: vec![checkpoint],
        ..default()
    };
    let mut app = app_with_grid(grid.clone(), Vec2::new(48.0, 8.0));
    count_lives(&mut app);
    let world = app.world_mut();
    let mut hero = world.query_filtered::<Entity, With<Player>>();
    let hero = hero.single(world).unwrap();
    world.entity_mut(hero).insert(PlayerLife::default());
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut Assets::<Image>::default());
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
    world.spawn((ParallaxCamera, Transform::from_xyz(SIDE, EYE, 0.0)));
    let gun = (GunVisual, Sprite::default(), Transform::default());
    world.spawn((gun, Visibility::Inherited));
    world.flush();
    app.insert_resource(sprites);
    app.init_resource::<RestartPoint>();
    app.init_resource::<ExtractionState>();
    app.add_systems(
        Update,
        (
            update_checkpoints,
            update_player_life,
            run_parachute,
            follow_camera,
        )
            .chain()
            .after(update_player),
    );
    // The next bro takes the place of the dead one.
    app.init_resource::<Assets<Image>>();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
    app.add_systems(Update, apply_bro_switch.before(update_player));
    place_hero(&mut app, Vec2::new(10.0, row as f32) * TILE);
    step_app(&mut app, PlayerInput::default());
    let mut life = life(&mut app);
    life.dead = true;
    life.hit_applied = true;
    step_app(&mut app, PlayerInput::default());
    app
}

fn life(app: &mut App) -> Mut<'_, PlayerLife> {
    let world = app.world_mut();
    world.query::<&mut PlayerLife>().single_mut(world).unwrap()
}

fn chute(app: &mut App) -> &Parachute {
    let world = app.world_mut();
    world.query::<&Parachute>().single(world).unwrap()
}

fn speed(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    world.query::<&Player>().single(world).unwrap().vel
}

fn camera(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&Transform, With<ParallaxCamera>>();
    cameras.single(world).unwrap().translation.truncate()
}

fn canopies(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut canopies = world.query_filtered::<(), With<HeroCanopy>>();
    canopies.iter(world).count()
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// A hero under his canopy in the middle of the picture.
fn hangs() -> App {
    let mut app = dies_at(AIR_DROP, LOW, 1, |_| ());
    wait(&mut app, 0.5);
    place_hero(&mut app, Vec2::new(SIDE, EYE));
    wait(&mut app, 0.1);
    assert_eq!(canopies(&mut app), 1);
    app
}

/// `HeroController.GetCheckPointPosition`.
#[test]
fn he_comes_back_from_above_the_picture_or_the_checkpoint() {
    for (variation, row, extra) in [
        (HIGH, 1, 128.0),
        (LOW, 1, 16.0),
        (HIGH, 20, 128.0),
        (LOW, 20, 16.0),
    ] {
        let mut app = dies_at(AIR_DROP, variation, row, |_| ());
        let feet = player_state(&mut app).0;
        let picture = chute(&mut app).view(feet.y) + view_half(&Transform::default()).y;
        let checkpoint = row as f32 * TILE + 16.0 + 128.0;
        assert_eq!(picture > checkpoint, row == 1);
        let height = picture.max(checkpoint) + extra;
        assert!(feet.distance(Vec2::new(SIDE, height)) < 0.01, "{feet}");
        let world = app.world_mut();
        let mut guns = world.query_filtered::<&Transform, With<GunVisual>>();
        let gun = guns.single(world).unwrap().translation.truncate();
        assert_eq!(gun - Vec2::new(0.0, SPRITE_OFFSET_Y), feet);
        wait(&mut app, 0.05);
        let feet = player_state(&mut app).0;
        assert!((height - 4.0..height).contains(&feet.y), "{feet}");
    }
}

#[test]
fn after_a_flag_he_comes_back_on_foot() {
    let mut app = dies_at(FLAG, 0, 1, |_| ());
    let feet = player_state(&mut app).0;
    assert_eq!(feet, Vec2::new(10.0 * TILE + 8.0, TILE + 16.0));
    wait(&mut app, 0.5);
    assert_eq!(canopies(&mut app), 0);
}

/// `parachuteDelay`, `maxFallSpeed` and `Land`.
#[test]
fn his_parachute_opens_late_and_carries_him_to_the_ground() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    wait(&mut app, 0.1);
    assert_eq!(canopies(&mut app), 0);
    assert!(speed(&mut app).y < -50.0);
    wait(&mut app, 0.1);
    assert_eq!(canopies(&mut app), 1);
    let before = player_state(&mut app).0.y;
    wait(&mut app, 1.0);
    let fall = before - player_state(&mut app).0.y;
    assert!((49.0..51.0).contains(&fall), "{fall}");
    for _ in 0..600 {
        wait(&mut app, 1.0 / 60.0);
        if player_state(&mut app).1 {
            break;
        }
        assert_eq!(canopies(&mut app), 1);
    }
    assert!(player_state(&mut app).1);
    let safe = life(&mut app).invuln;
    assert!((0.3..=0.33).contains(&safe), "{safe}");
    wait(&mut app, 0.1);
    assert_eq!(canopies(&mut app), 0);
}

/// `ApplyFallingGravity`, and `AddSpeedRight` with half of its push.
#[test]
fn he_steers_slowly_under_the_canopy() {
    let mut app = hangs();
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    hero.vel = Vec2::ZERO;
    step_app(&mut app, hold(false, false, false, true));
    let t = 1.0 / 60.0;
    let push = 25.0 + (RUN_ACCEL + RUN_REVERSE_ACCEL) * t * 0.5;
    let vel = speed(&mut app);
    assert!((vel.x - push * (1.0 - t)).abs() < 0.01, "{vel}");
    assert!((vel.y + GRAVITY * 0.17 * t).abs() < 0.01, "{vel}");
}

/// `CheckForParachute`: `xI *= 0.5`.
#[test]
fn the_opening_canopy_halves_his_speed() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    wait(&mut app, 0.05);
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    hero.vel.x = 80.0;
    wait(&mut app, 0.05);
    assert_eq!(speed(&mut app).x, 80.0);
    wait(&mut app, 0.1);
    let vel = speed(&mut app).x;
    assert!((37.0..=40.0).contains(&vel), "{vel}");
}

/// A bro with a jet rises under his canopy.
#[test]
fn he_rises_under_the_canopy_against_a_third_of_the_gravity() {
    let mut app = hangs();
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    hero.vel.y = 100.0;
    step_app(&mut app, PlayerInput::default());
    let vel = speed(&mut app).y;
    assert!((100.0 - vel - GRAVITY * 0.33 / 60.0).abs() < 0.01, "{vel}");
    assert_eq!(canopies(&mut app), 1);
}

/// `Knock` with an upward force.
#[test]
fn a_push_upwards_tears_the_canopy_off() {
    let blast = |app: &mut App, feet: Vec2| {
        app.add_message::<Explosion>();
        app.add_systems(Update, crate::doodads::throw_heroes_up);
        let pos = feet - Vec2::new(0.0, 10.0);
        let blast = Explosion {
            pos,
            radius: 40.0,
            damage: 5,
            units: UnitBlast::new(40.0, 40.0, 400.0, 300.0),
            ..default()
        };
        app.world_mut().write_message(blast);
    };
    let field = |app: &mut App, feet: Vec2| {
        app.add_systems(Update, grow_fields);
        let at = feet - Vec2::new(0.0, 10.0);
        let commands = &mut app.world_mut().commands();
        raise_field(commands, None, at, ForceField::shield());
        app.world_mut().flush();
    };
    for push in [blast as fn(&mut App, Vec2), field] {
        let mut app = hangs();
        life(&mut app).invuln = 0.0;
        let feet = player_state(&mut app).0;
        push(&mut app, feet);
        wait(&mut app, 0.2);
        assert_eq!(canopies(&mut app), 0);
        assert!(!life(&mut app).dead);
    }
}

#[test]
fn the_abyss_takes_him_with_his_canopy() {
    let mut app = hangs();
    place_hero(&mut app, Vec2::new(SIDE, -60.0));
    wait(&mut app, 0.1);
    assert!(life(&mut app).dead);
    assert_eq!(canopies(&mut app), 0);
}

#[test]
fn the_parachute_waits_for_the_end_of_a_card() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    app.insert_resource(CutsceneState {
        active: true,
        ..default()
    });
    wait(&mut app, 1.0);
    assert_eq!(canopies(&mut app), 0);
    app.insert_resource(CutsceneState::default());
    wait(&mut app, 0.2);
    assert_eq!(canopies(&mut app), 1);
}

/// `CheckInput`: `down && !wasDown`.
#[test]
fn down_throws_the_canopy_off() {
    let mut app = hangs();
    step_app(&mut app, hold(false, true, false, false));
    step_app(&mut app, hold(false, true, false, false));
    assert_eq!(canopies(&mut app), 0);
    let safe = life(&mut app).invuln;
    assert!((1.25..=1.33).contains(&safe), "{safe}");
    wait(&mut app, 0.2);
    assert!(speed(&mut app).y < -200.0);
}

#[test]
fn who_holds_down_already_keeps_the_canopy() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    run_for(&mut app, 0.5, hold(false, true, false, false));
    assert_eq!(canopies(&mut app), 1);
}

/// `ConstrainToWalls`.
#[test]
fn a_wall_takes_the_canopy() {
    let wall = |grid: &mut TerrainGrid| {
        for row in &mut grid.cells {
            row[13] = 2;
        }
    };
    let mut app = dies_at(AIR_DROP, LOW, 1, wall);
    wait(&mut app, 0.5);
    assert_eq!(canopies(&mut app), 1);
    run_for(&mut app, 1.0, hold(false, false, false, true));
    assert_eq!(canopies(&mut app), 0);
    assert!(!player_state(&mut app).1);
}

/// `TestVanDammeAnim.Damage`.
#[test]
fn the_canopy_takes_the_first_blow() {
    let mut app = hangs();
    let lives = app.world().resource::<PlayerLives>().0;
    let blow = |app: &mut App| {
        let mut life = life(app);
        life.dead = true;
        life.hit_applied = false;
        life.timer = 1.8;
        wait(app, 1.0 / 30.0);
    };
    blow(&mut app);
    let hero = life(&mut app);
    assert!(!hero.dead);
    assert!((1.25..=1.33).contains(&hero.invuln), "{}", hero.invuln);
    assert_eq!(canopies(&mut app), 0);
    assert_eq!(app.world().resource::<PlayerLives>().0, lives);
    blow(&mut app);
    assert!(life(&mut app).dead);
    assert_eq!(app.world().resource::<PlayerLives>().0, lives - 1);
}

/// `Parachute.Damage`: its collider is 32 x 16.
#[test]
fn a_shot_through_the_canopy_drops_him() {
    for (height, left) in [(12.0 + 23.0, 1), (23.0, 0)] {
        let mut app = hangs();
        app.add_systems(Update, crate::doodads::update_enemy_bullets);
        life(&mut app).invuln = 0.0;
        let feet = player_state(&mut app).0;
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::new(-300.0, 0.0),
                life: 1.0,
            },
            Sprite::default(),
            Transform::from_xyz(feet.x + 30.0, feet.y + height, 0.0),
        ));
        wait(&mut app, 0.2);
        assert_eq!(canopies(&mut app), left, "{height}");
        assert!(!life(&mut app).dead);
        let world = app.world_mut();
        let bullets = world.query::<&EnemyBullet>().iter(world).count();
        assert_eq!(bullets, left);
    }
}

/// `Y > groundHeight + 32`.
#[test]
fn close_to_the_ground_no_parachute_opens() {
    let rock = |grid: &mut TerrainGrid| {
        for row in &mut grid.cells[..=20] {
            row[11..=12].fill(2);
        }
    };
    let mut app = dies_at(AIR_DROP, LOW, 1, rock);
    for _ in 0..60 {
        wait(&mut app, 1.0 / 60.0);
        assert_eq!(canopies(&mut app), 0);
    }
    assert!(player_state(&mut app).1);
}

/// `parachuteTemporyPositionY`.
#[test]
fn the_camera_climbs_to_him() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    let height = |app: &mut App| {
        let feet = player_state(app).0.y;
        (chute(app).view(feet), feet)
    };
    let start = height(&mut app).0;
    assert!((camera(&mut app).y - start).abs() < 1.0);
    wait(&mut app, 0.65);
    let (eye, feet) = height(&mut app);
    assert!((eye - start - 0.5 * 250.0).abs() < 10.0, "{eye}");
    assert!(eye < feet);
    let seen = camera(&mut app).y;
    assert!((eye - 40.0..eye).contains(&seen), "{seen} {eye}");
    wait(&mut app, 1.0);
    let (eye, feet) = height(&mut app);
    assert!((eye - feet).abs() < 5.0, "{eye} {feet}");
}

/// `IsItSortOfVisible`.
#[test]
fn nothing_hurts_him_above_the_picture() {
    let mut app = dies_at(AIR_DROP, HIGH, 1, |_| ());
    wait(&mut app, 0.5);
    life(&mut app).invuln = 0.0;
    wait(&mut app, 0.1);
    assert_eq!(life(&mut app).invuln, 1.0);
    place_hero(&mut app, Vec2::new(SIDE, EYE));
    wait(&mut app, 0.5);
    assert!(life(&mut app).invuln < 0.55);
}
