//! `Torture cross X`: a captive of Hell and the seagulls on his cross.

use super::hanging::{furnish, furnish_all, hall};
use super::*;
use crate::cross::{Cross, Gull, fly_gulls, update_crosses};
use crate::decor::layer;
use crate::doodads::EnemyBullet;
use crate::level::{Doodad, load_mission_level};
use crate::maggots::Maggot;
use crate::vfx::Breakable;
use crate::villagers::{
    Captive, Head, Villager, arm_villagers, run_bubbles, run_villagers, strike_villagers,
};

const HELL: u8 = 4;
/// Where the cross in the row 1 stands.
const SPOT: Vec2 = Vec2::new(160.0, 16.0);

/// A hall with a doodad of Hell in the column 10.
fn place(row: i32, variation: i32) -> App {
    let mut app = hall(0, None);
    app.add_systems(Update, arm_villagers.before(update_player));
    let systems = (
        strike_villagers,
        update_crosses,
        fly_gulls,
        run_villagers,
        run_bubbles,
    );
    let systems = systems.chain().after(update_player);
    app.add_systems(Update, systems.before(update_bullets));
    let doodad = Doodad {
        x: 10,
        y: row,
        dtype: 80,
        variation,
    };
    furnish(&mut app, HELL, doodad);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn all<C: Component>(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut found = world.query_filtered::<&Transform, With<C>>();
    let places = found.iter(world).map(|tf| tf.translation.truncate());
    places.collect()
}

fn armed(app: &mut App) -> Vec<bool> {
    let world = app.world_mut();
    let mut villagers = world.query::<&Villager>();
    villagers.iter(world).map(Villager::is_armed).collect()
}

fn move_hero(app: &mut App, x: f32) {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.x = x;
}

#[test]
fn the_button_frees_the_captive_with_a_gun_and_the_cross_stays() {
    let mut app = place(1, 6);
    assert_eq!(all::<Captive>(&mut app), [SPOT + Vec2::new(0.0, 14.5)]);
    move_hero(&mut app, SPOT.x - 12.0);
    let press = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(&mut app, press);
    wait(&mut app, 0.3);
    assert_eq!(armed(&mut app), [true]);
    assert_eq!(all::<Captive>(&mut app), []);
    assert_eq!(all::<Cross>(&mut app), [SPOT + Vec2::new(0.0, 12.0)]);
}

/// `LookAtPLayer`: five cells for 160 px.
#[test]
fn the_captive_looks_at_the_hero() {
    let mut app = place(1, 6);
    for (dx, cell) in [
        (-90.0, 0.0),
        (-30.0, 1.0),
        (0.0, 2.0),
        (30.0, 3.0),
        (70.0, 4.0),
    ] {
        move_hero(&mut app, SPOT.x + dx);
        wait(&mut app, 0.05);
        let world = app.world_mut();
        let mut heads = world.query_filtered::<&Sprite, With<Head>>();
        let rect = heads.single(world).unwrap().rect.unwrap();
        assert_eq!(rect.min.x / 8.0, cell, "the hero at {dx}");
    }
}

/// `isDamageable` is false.
#[test]
fn shots_pass_the_cross() {
    let mut app = place(1, 6);
    let vel = Vec2::new(-300.0, 0.0);
    let at = SPOT + Vec2::new(30.0, 12.0);
    app.world_mut().spawn((
        EnemyBullet { vel, life: 1.0 },
        Sprite::default(),
        Transform::from_xyz(at.x, at.y, 0.0),
    ));
    wait(&mut app, 0.5);
    assert_eq!(all::<Captive>(&mut app).len(), 1);
    assert!(armed(&mut app).is_empty());
}

/// `DoodadDestroyable`: it shakes for 0.3 s, falls, and breaks on the ground.
#[test]
fn a_cross_without_its_floor_falls_and_frees_the_captive() {
    let mut app = place(3, 6);
    app.world_mut().resource_mut::<TerrainGrid>().cells[2][10] = 0;
    wait(&mut app, 0.25);
    let high = all::<Cross>(&mut app)[0].y;
    assert_eq!(high, 48.0 + 12.0);
    wait(&mut app, 0.2);
    let (cross, captive) = (all::<Cross>(&mut app)[0], all::<Captive>(&mut app)[0]);
    assert!(cross.y < high - 5.0, "{cross}");
    assert!((captive - cross - Vec2::new(0.0, 2.5)).length() < 0.01);
    let mut parts = 0;
    for _ in 0..60 {
        wait(&mut app, 1.0 / 60.0);
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        parts += events
            .drain()
            .filter(|event| {
                matches!(
                    event,
                    VfxEvent::DoodadGibs {
                        doodad: Breakable::Cross,
                        ..
                    }
                )
            })
            .count();
    }
    assert_eq!(parts, 1);
    assert_eq!(all::<Cross>(&mut app), []);
    assert_eq!(all::<Captive>(&mut app), []);
    assert_eq!(armed(&mut app), [false]);
}

/// The hero shoots beside the gulls, who sat there.
fn scare(app: &mut App) -> Vec<Vec2> {
    let sit = all::<Gull>(app);
    move_hero(app, SPOT.x - 60.0);
    let fire = PlayerInput {
        fire_held: true,
        ..default()
    };
    run_for(app, 0.2, fire);
    sit
}

#[test]
fn a_shot_scares_the_gulls_away() {
    let mut app = place(1, 6);
    wait(&mut app, 2.0);
    let sit = scare(&mut app);
    // `chanceToSpawn` of the two.
    assert!((1..=2).contains(&sit.len()), "{sit:?}");
    assert!(sit.iter().all(|at| (at.y - 16.0 - 37.5).abs() < 1.0));
    wait(&mut app, 2.0);
    let fly = all::<Gull>(&mut app);
    for (sit, fly) in sit.iter().zip(&fly) {
        assert!(fly.y > sit.y + 60.0 && fly.x > sit.x, "{sit} to {fly}");
    }
    wait(&mut app, 60.0);
    assert_eq!(all::<Gull>(&mut app), []);
}

/// `Map.DisturbWildLife` of a scream.
#[test]
fn a_scream_scares_the_gulls_away() {
    let mut app = place(1, 6);
    wait(&mut app, 2.0);
    let sit = all::<Gull>(&mut app);
    let (at, range) = (sit[0] - Vec2::X * 40.0, 70.0);
    app.world_mut().write_message(Whisper::Cry { at, range });
    wait(&mut app, 2.0);
    let fly = all::<Gull>(&mut app);
    assert!(fly[0].y > sit[0].y + 60.0, "{sit:?} to {fly:?}");
}

#[test]
fn gulls_stay_while_it_is_quiet() {
    let mut app = place(1, 6);
    let sit = all::<Gull>(&mut app);
    move_hero(&mut app, SPOT.x);
    wait(&mut app, 25.0);
    assert_eq!(all::<Gull>(&mut app), sit);
}

/// `HurtWildLife`: only one in the air.
#[test]
fn a_shot_kills_a_gull_in_the_air() {
    for flies in [false, true] {
        let mut app = place(1, 6);
        let before = all::<Gull>(&mut app).len();
        if flies {
            scare(&mut app);
            wait(&mut app, 0.5);
        }
        // Nobody hears it there.
        let far = Transform::from_xyz(SPOT.x - 100.0, SPOT.y, 0.0);
        let vel = Vec2::ZERO;
        let shot = app.world_mut().spawn((EnemyBullet { vel, life: 1.0 }, far));
        let shot = shot.id();
        wait(&mut app, 0.05);
        let at = all::<Gull>(&mut app)[0];
        let place = Transform::from_translation(at.extend(0.0));
        app.world_mut().entity_mut(shot).insert(place);
        wait(&mut app, 1.0 / 60.0);
        let left = all::<Gull>(&mut app).len();
        assert_eq!(left < before, flies);
    }
}

#[test]
fn hell_has_maggots_of_two_sizes() {
    for variation in [1, 2] {
        let mut app = place(1, variation);
        assert_eq!(all::<Maggot>(&mut app), [SPOT]);
    }
}

/// `JungleSeagullSmart` (`DoodadType.Animal`) of `level_turrets`.
#[test]
fn gulls_of_a_level_peck_on_the_ground() {
    let level = load_mission_level(&local_assets_dir(), 19);
    let is_gull = |d: &Doodad| (d.dtype, d.variation) == (8, 1);
    let gulls: Vec<_> = level.doodads.into_iter().filter(is_gull).collect();
    let spots = Vec::from_iter(gulls.iter().map(|d| {
        let row = d.y as f32;
        Vec2::new(d.x as f32, row) * TILE - Vec2::Y * 4.0
    }));
    let mut app = hall(0, None);
    app.add_systems(Update, fly_gulls.after(update_player));
    furnish_all(&mut app, 3, gulls);
    let sit = all::<Gull>(&mut app);
    assert!((7..15).contains(&sit.len()), "{} of 15", sit.len());
    assert!(sit.iter().all(|at| spots.contains(at)), "{sit:?}");

    let looks = |app: &mut App| -> Vec<(bool, f32)> {
        let world = app.world_mut();
        let mut gulls = world.query_filtered::<(&Transform, &Sprite), With<Gull>>();
        let look = |(tf, sprite): (&Transform, &Sprite)| {
            assert_eq!(tf.translation.z, layer(-6.0), "before the units");
            (sprite.flip_x, sprite.rect.unwrap().min.x)
        };
        gulls.iter(world).map(look).collect()
    };
    let first = looks(&mut app);
    assert!(first.iter().any(|gull| gull.0) && first.iter().any(|gull| !gull.0));
    let mut peck = vec![false; sit.len()];
    for _ in 0..250 {
        wait(&mut app, 0.1);
        for (pecks, (_, left)) in peck.iter_mut().zip(looks(&mut app)) {
            *pecks |= left > 0.0;
        }
    }
    assert!(peck.iter().all(|&pecks| pecks), "{peck:?}");
    assert_eq!(all::<Gull>(&mut app), sit);
}
