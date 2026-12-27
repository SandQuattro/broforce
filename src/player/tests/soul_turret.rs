//! The turret of Hell that spits lost souls (`WallOfGuns` with a
//! `BossBlockSoulLauncher`).

use super::hanging::{hall, set_trap};
use super::*;
use crate::doodads::Mook;
use crate::level::Doodad;
use crate::lost_soul::{LostSoul, fly_souls};
use crate::player::bros::spawn_strike;
use crate::soul_turret::{Piece, SoulTurret, run_soul_turrets, strike_soul_turrets};

const HELL: u8 = 4;
/// The feet on the ground around the pit.
const GROUND: f32 = 72.0;
const LEFT: f32 = 48.0;
const RIGHT: f32 = 240.0;

/// A turret in a pit under the columns 10 and 11, with its root in row 1.
fn battery(hero_x: f32, wall: Option<usize>) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (run_soul_turrets, fly_souls).chain().after(update_bullets),
    );
    let strikes = strike_soul_turrets.after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, strikes.before(update_bullets));
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells[1..5] {
        row.fill(1);
        row[10..12].fill(0);
    }
    for row in &mut grid.cells[5..] {
        if let Some(col) = wall {
            row[col] = 1;
        }
    }
    let turret = Doodad {
        x: 10,
        y: 1,
        dtype: 84,
        variation: 0,
    };
    set_trap(&mut app, HELL, turret);
    let world = app.world_mut();
    let mut hero = world.query_filtered::<&mut Transform, With<Player>>();
    let mut tf = hero.single_mut(world).unwrap();
    (tf.translation.x, tf.translation.y) = (hero_x, GROUND + SPRITE_OFFSET_Y);
    wait(&mut app, 0.05);
    assert_eq!(turret_of(&mut app).height, 0.0);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn turret_of(app: &mut App) -> &SoulTurret {
    let world = app.world_mut();
    let mut turrets = world.query::<&SoulTurret>();
    turrets.single(world).unwrap()
}

/// How many whole ones and how many ruins of it are left.
fn count(app: &mut App, piece: Piece) -> (usize, usize) {
    turret_of(app).count(piece)
}

fn souls(app: &mut App) -> Vec<(Vec2, Vec2)> {
    let world = app.world_mut();
    let mut souls = world.query_filtered::<(&Transform, &Mook), With<LostSoul>>();
    let state = |(tf, mook): (&Transform, &Mook)| (tf.translation.truncate(), mook.vel);
    souls.iter(world).map(state).collect()
}

/// The solid rows in a column from the floor of the pit upwards.
fn solid(app: &App, col: i32) -> Vec<i32> {
    let grid = app.world().resource::<TerrainGrid>();
    (1..9).filter(|&row| grid.is_solid(col, row)).collect()
}

fn strike(app: &mut App, at: Vec2, damage: i32) {
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, Vec2::splat(1.0), damage, 9, Vec2::ZERO);
}

/// The middle of the motor of a risen turret, and of its lower battery.
const MOTOR: Vec2 = Vec2::new(168.0, 56.0);
const BATTERY: Vec2 = Vec2::new(155.0, 80.0);
const SKULL: Vec2 = Vec2::new(168.0, 96.0);

#[test]
fn a_turret_waits_in_its_pit() {
    let mut app = battery(RIGHT, None);
    wait(&mut app, 3.0);
    assert_eq!(turret_of(&mut app).height, 0.0);
    assert_eq!(solid(&app, 10), [1, 2, 3, 4]);
    assert_eq!(solid(&app, 11), [1, 2, 3, 4]);
    assert_eq!(count(&mut app, Piece::Launcher), (1, 0));
}

/// `lookForPlayerXDirection`: it thinks once a second and shakes 0.3 s.
#[test]
fn it_rises_for_a_hero_on_its_left() {
    let mut app = battery(LEFT, None);
    wait(&mut app, 1.1);
    assert_eq!(turret_of(&mut app).height, 0.0);
    wait(&mut app, 0.5);
    assert_eq!(turret_of(&mut app).height, 32.0);
    assert_eq!(solid(&app, 10), [3, 4, 5, 6]);
    assert_eq!(solid(&app, 11), [3, 4, 5, 6]);
}

#[test]
fn it_opens_its_mouth_and_spits_lost_souls() {
    let mut app = battery(LEFT, None);
    wait(&mut app, 2.3);
    assert!(souls(&mut app).is_empty());
    assert!(turret_of(&mut app).skull > 1.0);
    wait(&mut app, 0.45);
    let spat = souls(&mut app);
    assert_eq!(spat.len(), 1);
    let (at, vel) = spat[0];
    assert!((120.0..147.0).contains(&at.x), "{at}");
    assert_eq!(vel, Vec2::new(-100.0, 0.0));
    // The mouth stands open between the batteries.
    wait(&mut app, 0.4);
    assert_eq!(souls(&mut app)[0].1, vel);
    wait(&mut app, 1.0);
    assert_eq!(turret_of(&mut app).skull, 16.0);
    assert_eq!(solid(&app, 10), [3, 4, 5, 7]);
    assert_eq!(solid(&app, 11), [3, 4, 5, 6, 7]);
}

/// `HeroController.CanSeePlayer`.
#[test]
fn it_does_not_shoot_through_a_wall() {
    let mut app = battery(LEFT, Some(6));
    wait(&mut app, 4.0);
    assert_eq!(turret_of(&mut app).height, 32.0);
    assert_eq!(turret_of(&mut app).skull, 0.0);
    assert!(souls(&mut app).is_empty());
}

/// `IsVitalComponentDestroyed`, `connectedPieces` and `brokenState`.
#[test]
fn it_drops_without_its_motor() {
    let mut app = battery(LEFT, Some(6));
    wait(&mut app, 2.0);
    strike(&mut app, MOTOR, 24);
    wait(&mut app, 0.2);
    assert_eq!(count(&mut app, Piece::Motor), (1, 0));
    strike(&mut app, MOTOR, 1);
    wait(&mut app, 0.1);
    assert_eq!(count(&mut app, Piece::Motor), (0, 4));
    assert_eq!(count(&mut app, Piece::Launcher), (1, 0));
    // `openSpeed` still drives it upwards.
    wait(&mut app, 0.1);
    assert!(turret_of(&mut app).height > 50.0);
    wait(&mut app, 0.6);
    assert_eq!(turret_of(&mut app).height, 0.0);
    assert_eq!(count(&mut app, Piece::Launcher), (0, 2));
    assert_eq!(count(&mut app, Piece::Bottom), (1, 0));
    assert_eq!(solid(&app, 10), [1, 2, 3]);
    assert_eq!(solid(&app, 11), [1, 2, 3, 4]);
}

/// `BossBlockSoulLauncher.Death` breaks the skull too.
#[test]
fn a_broken_battery_blows_up_the_launcher() {
    let mut app = battery(LEFT, Some(6));
    wait(&mut app, 2.0);
    strike(&mut app, BATTERY, 25);
    wait(&mut app, 0.1);
    assert_eq!(count(&mut app, Piece::Bottom), (0, 3));
    assert_eq!(count(&mut app, Piece::Top), (1, 0));
    wait(&mut app, 0.3);
    assert_eq!(count(&mut app, Piece::Launcher), (0, 2));
    assert_eq!(count(&mut app, Piece::Top), (0, 1));
    wait(&mut app, 0.4);
    assert_eq!(count(&mut app, Piece::Top), (0, 0));
    assert_eq!(count(&mut app, Piece::Motor), (1, 0));
    assert_eq!(turret_of(&mut app).height, 32.0);
}

/// A bullet has a size, and its end must not touch the block first.
#[test]
fn every_bullet_strikes_the_battery() {
    for step in 0..5 {
        let mut app = battery(LEFT, None);
        wait(&mut app, 2.0);
        let shot = Bullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def: bro_defs::ProjectileDef {
                damage: 25,
                ..bro_defs::BROS[0].projectile
            },
            pierce_left: 1,
            hit_cooldown: 0.0,
        };
        let at = Transform::from_xyz(110.0 + step as f32, BATTERY.y, 0.0);
        app.world_mut().spawn((shot, Sprite::default(), at));
        wait(&mut app, 0.25);
        assert_eq!(count(&mut app, Piece::Bottom), (0, 3), "{step}");
    }
}

#[test]
fn the_ruins_fall_apart_together() {
    let mut app = battery(LEFT, Some(6));
    wait(&mut app, 2.0);
    strike(&mut app, BATTERY, 25);
    wait(&mut app, 0.1);
    strike(&mut app, BATTERY, 15);
    wait(&mut app, 0.1);
    assert_eq!(count(&mut app, Piece::Bottom), (0, 2));
    wait(&mut app, 0.35);
    assert_eq!(count(&mut app, Piece::Bottom), (0, 0));
}

#[test]
fn a_dead_turret_does_not_shoot() {
    let mut app = battery(LEFT, None);
    wait(&mut app, 1.7);
    strike(&mut app, SKULL, 25);
    wait(&mut app, 3.0);
    assert_eq!(count(&mut app, Piece::Launcher), (0, 2));
    assert!(souls(&mut app).is_empty());
}

#[test]
fn it_lifts_the_hero_on_its_top() {
    let mut app = battery(156.0, None);
    wait(&mut app, 1.7);
    assert_eq!(turret_of(&mut app).height, 32.0);
    let (feet, grounded, _) = player_state(&mut app);
    assert!((feet.y - GROUND - 32.0).abs() < 0.2, "{feet}");
    assert!((feet.x - 156.0).abs() < 1.0, "{feet}");
    assert!(grounded);
}
