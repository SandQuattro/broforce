//! A hero covered in acid (`TestVanDammeAnim.RunCoveredInAcid` and `Melt`).

use super::hanging::hall;
use super::*;
use crate::acid::{Acid, Bone, Melting, melt_heroes};
use crate::doodads::Checkpoint;

fn covered(app: &mut App) -> Entity {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    let hero = heroes.single(world).unwrap();
    world.entity_mut(hero).insert(Acid::new(0.0));
    hero
}

fn vat() -> (App, Entity) {
    let mut app = hall(0, None);
    app.add_systems(Update, melt_heroes.after(update_player));
    step_app(&mut app, PlayerInput::default());
    let hero = covered(&mut app);
    (app, hero)
}

fn is_dead(app: &App, hero: Entity) -> bool {
    app.world().get::<PlayerLife>(hero).unwrap().dead
}

/// Seconds up to his death.
fn death(app: &mut App, hero: Entity, input: PlayerInput) -> f32 {
    let frames = (1..=180).find(|_| {
        step_app(app, input);
        is_dead(app, hero)
    });
    frames.unwrap() as f32 / 60.0
}

fn run_right() -> PlayerInput {
    PlayerInput {
        move_x: 1.0,
        ..Default::default()
    }
}

/// `meltDuration`: 0.4–1 s of the second are left when he may melt.
#[test]
fn a_hero_who_stands_still_melts_early() {
    let (mut app, hero) = vat();
    let time = death(&mut app, hero, PlayerInput::default());
    assert!((0.0..=0.65).contains(&time), "{time}");
    let world = app.world_mut();
    assert_eq!(*world.get::<Visibility>(hero).unwrap(), Visibility::Hidden);
    assert_eq!(world.query::<&Melting>().iter(world).count(), 1);
    assert_eq!(world.query::<&Bone>().iter(world).count(), 6);
}

#[test]
fn a_running_hero_melts_after_a_second() {
    let (mut app, hero) = vat();
    run_for(&mut app, 0.05, run_right());
    let time = death(&mut app, hero, run_right());
    assert!((0.9..1.0).contains(&time), "{time}");
}

/// He melts on the ground only, and may not jump again.
#[test]
fn a_jump_delays_the_end() {
    let (mut app, hero) = vat();
    run_for(&mut app, 0.7, run_right());
    let jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        ..run_right()
    };
    step_app(&mut app, jump);
    let time = death(&mut app, hero, run_right());
    assert!((0.4..1.2).contains(&time), "{time}");
    let feet = player_state(&mut app).0;
    assert!((feet.y - 8.0).abs() < 0.1, "{feet}");
}

/// `CheckInput`: no fire, no special.
#[test]
fn a_covered_hero_has_no_weapons() {
    let (mut app, hero) = vat();
    let ammo = app.world().get::<Player>(hero).unwrap().special_ammo;
    let input = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        special_just_pressed: true,
        melee_just_pressed: true,
        melee_held: true,
        ..run_right()
    };
    for _ in 0..30 {
        step_app(&mut app, input);
    }
    let world = app.world_mut();
    assert_eq!(world.query::<&Bullet>().iter(world).count(), 0);
    let mut guns = world.query_filtered::<&Visibility, With<GunVisual>>();
    assert_eq!(*guns.single(world).unwrap(), Visibility::Hidden);
    let player = app.world().get::<Player>(hero).unwrap();
    assert_eq!(player.special_ammo, ammo);
    assert!(!player.using_special);
}

/// `Map.GetNearbyCheckPoint` within 26 px.
#[test]
fn a_checkpoint_washes_the_acid_off() {
    let (mut app, hero) = vat();
    let x = player_state(&mut app).0.x;
    let flag = app.world_mut().spawn_empty().id();
    app.world_mut().spawn(Checkpoint {
        cell: Vec2::new(x + 60.0, 16.0),
        is_final: false,
        activated: false,
        rise: 0.0,
        anim_time: 0.0,
        flag,
    });
    run_for(&mut app, 0.7, run_right());
    assert!(app.world().get::<Acid>(hero).is_none());
    run_for(&mut app, 1.5, PlayerInput::default());
    assert!(!is_dead(&app, hero));
}

/// `Damage` of a covered hero: his bones fly apart at once.
#[test]
fn a_hit_breaks_the_skeleton() {
    let (mut app, hero) = vat();
    let mut life = app.world_mut().get_mut::<PlayerLife>(hero).unwrap();
    (life.dead, life.timer) = (true, 1.8);
    run_for(&mut app, 0.05, PlayerInput::default());
    let world = app.world_mut();
    assert_eq!(*world.get::<Visibility>(hero).unwrap(), Visibility::Hidden);
    assert_eq!(world.query::<&Melting>().iter(world).count(), 1);
    assert_eq!(world.query::<&Bone>().iter(world).count(), 0);
    assert!(world.get::<Acid>(hero).is_none());
}

/// A bro out of a cage takes his place.
#[test]
fn the_next_bro_is_clean() {
    let (mut app, hero) = vat();
    app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[1];
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get::<Acid>(hero).is_none());
}
