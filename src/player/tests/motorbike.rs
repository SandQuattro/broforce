//! Motorbikes with a driver and a bomber (`MookMotorBike`).

use super::blast_throws::wrecks;
use super::trucks::{FLOOR, empty_road};
use super::*;
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookExtra, MookKind, spawn_mook_entity, update_enemy_bullets,
};
use crate::vehicles::motorbike::{MotorBike, ride_motorbikes, spawn_motorbike, strike_motorbikes};
use crate::vehicles::wreck_at;

const BIKE: f32 = 640.0;

/// The hero at `hero`, a bike at [`BIKE`] and a camera at `camera`.
fn ride(hero: f32, camera: f32) -> (App, Entity) {
    let mut app = empty_road(hero, camera);
    app.add_systems(
        Update,
        (strike_motorbikes, ride_motorbikes)
            .chain()
            .before(update_bullets),
    );
    let feet = Vec2::new(BIKE, FLOOR);
    let world = app.world_mut();
    let bike = spawn_motorbike(&mut world.commands(), &DoodadSprites::default(), feet, 0.0);
    world.flush();
    (app, bike)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn bike_of(app: &App, bike: Entity) -> &MotorBike {
    app.world().get::<MotorBike>(bike).unwrap()
}

/// The kind, the speed, and whether he burns.
fn riders(app: &mut App) -> Vec<(MookKind, Vec2, bool)> {
    let world = app.world_mut();
    let mut mooks = world.query::<(&Mook, &MookExtra)>();
    let mut all: Vec<_> = mooks
        .iter(world)
        .map(|(mook, ex)| (ex.kind, mook.vel, ex.burning > 0.0))
        .collect();
    all.sort_by_key(|(kind, ..)| *kind == MookKind::Suicide);
    all
}

fn block(app: &mut App, col: usize, row: usize) {
    app.world_mut().resource_mut::<TerrainGrid>().cells[row][col] = 2;
}

#[test]
fn a_bike_looks_around_and_races_to_the_left_for_ever() {
    let (mut app, bike) = ride(48.0, 600.0);
    wait(&mut app, 0.35);
    assert_eq!(bike_of(&app, bike).feet, Vec2::new(BIKE, FLOOR));
    wait(&mut app, 0.05 + 2.0);
    let x = bike_of(&app, bike).feet.x;
    assert!((x - (BIKE - 300.0)).abs() < 5.0, "150 px/s: {x}");
}

/// `LookForEnemy` and `DisableWhenOffCamera`.
#[test]
fn a_bike_starts_near_the_picture_and_stops_far_from_it() {
    // The picture ends 227 px from the camera.
    for (gap, rides) in [(40.0, true), (60.0, false)] {
        let (mut app, bike) = ride(48.0, BIKE - 227.0 - gap);
        wait(&mut app, 1.0);
        let moved = bike_of(&app, bike).feet.x < BIKE;
        assert_eq!(moved, rides, "{gap} px beyond the picture");
    }
    let (mut app, bike) = ride(48.0, 700.0);
    wait(&mut app, 3.5);
    let x = bike_of(&app, bike).feet.x;
    assert!((x - (700.0 - 427.0)).abs() < 5.0, "200 px beyond it: {x}");
}

#[test]
fn a_bike_blows_up_at_a_wall_and_throws_its_riders_off() {
    let (mut app, bike) = ride(48.0, 600.0);
    block(&mut app, 30, 1);
    // The wall ends at x = 488, and the bike is 14 px long.
    wait(&mut app, 0.4 + (BIKE - 488.0 - 14.0) / 150.0 - 0.05);
    assert!(!bike_of(&app, bike).is_wreck());
    wait(&mut app, 0.1);
    assert!(bike_of(&app, bike).is_wreck());
    let riders = riders(&mut app);
    assert_eq!(riders.len(), 2);
    let (driver, bomber) = (riders[0], riders[1]);
    assert_eq!(driver.0, MookKind::Regular);
    assert!(driver.1.x == -66.0 && driver.1.y > 150.0 && !driver.2);
    assert_eq!(bomber.0, MookKind::Suicide);
    assert!(bomber.1.x == -110.0 && bomber.1.y > 200.0 && bomber.2);
    // It bounces twice.
    wait(&mut app, 1.5);
    let wreck = bike_of(&app, bike);
    assert_eq!(wreck.feet.y, FLOOR, "it lies there");
    assert_eq!(wreck.vel, Vec2::ZERO);
}

/// `Tank.MakeEffectsDeath`: the driver and the bomber are not among the units yet.
#[test]
fn a_bike_blows_up_and_does_not_hurt_its_riders() {
    let (mut app, bike) = ride(48.0, 600.0);
    let near = Vec2::new(BIKE + 20.0, FLOOR);
    let kind = MookKind::Regular;
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    spawn_mook_entity(&mut world.commands(), &sprites, near, kind, false, false);
    world.flush();
    wait(&mut app, 0.1);
    app.world_mut().get_mut::<MotorBike>(bike).unwrap().armor.hp = 0;
    let feet = bike_of(&app, bike).feet;
    assert_eq!(wrecks(&mut app, 0.1), [wreck_at(feet)]);
    let kinds: Vec<_> = riders(&mut app).iter().map(|rider| rider.0).collect();
    assert_eq!(kinds, [MookKind::Regular, MookKind::Suicide]);
}

/// `IsPlayerNearby(X - 16, Y, 56, 32)`.
#[test]
fn the_bomber_jumps_off_next_to_the_hero() {
    let (mut app, bike) = ride(400.0, 600.0);
    let near = 400.0 + 16.0 + 56.0;
    wait(&mut app, 0.4 + (BIKE - near) / 150.0 - 0.05);
    assert!(riders(&mut app).is_empty());
    wait(&mut app, 0.1);
    let riders = riders(&mut app);
    assert_eq!(riders.len(), 1);
    assert_eq!(riders[0].0, MookKind::Suicide);
    assert!(riders[0].1.x == -40.0 && riders[0].1.y > 200.0 && !riders[0].2);
    assert!(!bike_of(&app, bike).is_wreck(), "the driver rides on");
}

/// `HitUnits`: friend and foe.
#[test]
fn a_bike_runs_everybody_over() {
    let (mut app, _) = ride(48.0, 600.0);
    let world = app.world_mut();
    let at = Vec2::new(560.0, FLOOR);
    let kind = MookKind::Regular;
    let sprites = DoodadSprites::default();
    spawn_mook_entity(&mut world.commands(), &sprites, at, kind, false, false);
    world.flush();
    wait(&mut app, 1.2);
    assert!(riders(&mut app).is_empty(), "the trooper is dead");

    let (mut app, _) = ride(560.0, 600.0);
    app.add_systems(Update, update_enemy_bullets.after(update_bullets));
    wait(&mut app, 1.2);
    let world = app.world_mut();
    let life = world.query::<&PlayerLife>().single(world).unwrap();
    assert!(life.dead);
}

#[test]
fn a_bike_bounces_after_a_fall() {
    let (mut app, bike) = ride(48.0, 600.0);
    app.world_mut().get_mut::<MotorBike>(bike).unwrap().feet.y = FLOOR + 40.0;
    // It takes 0.32 s, and the bike comes down with 253 px/s.
    wait(&mut app, 0.35);
    let fallen = bike_of(&app, bike);
    assert!(fallen.vel.y > 80.0, "{}", fallen.vel.y);
    assert_eq!(fallen.armor.hp, 6);
    let (mut app, bike) = ride(48.0, 600.0);
    app.world_mut().get_mut::<MotorBike>(bike).unwrap().feet.y = FLOOR + 90.0;
    wait(&mut app, 0.6);
    assert_eq!(bike_of(&app, bike).armor.hp, 3, "a fall with 379 px/s");
}

#[test]
fn shots_of_the_hero_wreck_a_bike_but_not_those_of_the_enemies() {
    let (mut app, bike) = ride(48.0, 600.0);
    let at = Transform::from_xyz(BIKE - 40.0, FLOOR + 9.0, 0.0);
    let vel = Vec2::new(300.0, 0.0);
    app.world_mut().spawn((EnemyBullet { vel, life: 1.0 }, at));
    wait(&mut app, 0.2);
    assert_eq!(bike_of(&app, bike).armor.hp, 6);
    let shot = Bullet {
        vel,
        life: 1.0,
        anim_time: 0.0,
        def: bro_defs::ProjectileDef {
            damage: 6,
            ..bro_defs::BROS[0].projectile
        },
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    app.world_mut().spawn((shot, Sprite::default(), at));
    wait(&mut app, 0.2);
    assert!(bike_of(&app, bike).is_wreck());
}
