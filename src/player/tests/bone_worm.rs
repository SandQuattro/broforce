//! The mini-boss of Hell (`HellBoneWormMiniboss`).

use super::hanging::{furnish, hall};
use super::*;
use crate::bone_worm::{BoneWorm, bar_the_way, raise_bone_worms, strike_bone_worms};
use crate::doodads::{Mook, update_enemy_bullets};
use crate::fireballs::{Fireball, fly_fireballs};
use crate::level::Doodad;
use crate::lost_soul::{LostSoul, fly_souls};
use crate::parallax::ParallaxCamera;
use crate::player::bros::spawn_strike;

const FLOOR: f32 = 8.0;
/// `heightAboveGround`.
const TOP: f32 = FLOOR + 96.0;

/// A hall with a worm under the column `col`. The hero stands in the third.
fn lair(col: i32) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (
            fly_souls,
            raise_bone_worms,
            fly_fireballs,
            bar_the_way,
            update_enemy_bullets,
        )
            .chain()
            .after(update_bullets),
    );
    let strikes = strike_bone_worms.after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, strikes.before(update_bullets));
    let doodad = Doodad {
        x: col,
        y: 3,
        dtype: 74,
        variation: 12,
    };
    furnish(&mut app, 4, doodad);
    app
}

fn run_right() -> PlayerInput {
    PlayerInput {
        move_x: 1.0,
        ..Default::default()
    }
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// One that has come out of the ground, and is not ready to attack yet.
fn risen(col: i32) -> App {
    let mut app = lair(col);
    wait(&mut app, 2.8);
    app
}

fn worm(app: &mut App) -> Option<&BoneWorm> {
    let world = app.world_mut();
    world.query::<&BoneWorm>().iter(world).next()
}

fn head(app: &mut App) -> Vec2 {
    worm(app).unwrap().pose()[0].0
}

fn count<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&T>().iter(world).count()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn strike(app: &mut App, at: Vec2, damage: i32) {
    let commands = &mut app.world_mut().commands();
    let half = Vec2::splat(2.0);
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

fn drop_grenade(app: &mut App, class: &'static str) -> Entity {
    let at = worm(app).unwrap().throat();
    let mut def = bro_defs::BROS[0].special;
    def.class = class;
    let grenade = Grenade {
        vel: Vec2::ZERO,
        life: 0.5,
        spin: 0.0,
        def,
        stuck: false,
    };
    let tf = Transform::from_translation(at.extend(0.0));
    let world = app.world_mut();
    world.spawn((grenade, Sprite::default(), tf)).id()
}

/// `RunWormInactive` and `RunWormActivated`.
#[test]
fn it_breaks_out_of_the_ground_when_its_place_is_in_sight() {
    let mut app = lair(12);
    let camera = (ParallaxCamera, Transform::from_xyz(1000.0, 1000.0, 0.0));
    let camera = app.world_mut().spawn(camera).id();
    wait(&mut app, 1.0);
    assert_eq!(head(&mut app).y, -64.0);
    let mut tf = app.world_mut().get_mut::<Transform>(camera).unwrap();
    tf.translation = Vec3::new(100.0, 60.0, 0.0);
    wait(&mut app, 0.15);
    assert_eq!(head(&mut app).y, -64.0);
    wait(&mut app, 0.7);
    assert!(!app.world().resource::<TerrainGrid>().is_solid(12, 0));
    wait(&mut app, 1.0);
    // 168 px at 170 px/s.
    let at = head(&mut app);
    assert!((at - Vec2::new(192.0, TOP)).length() < 8.0, "{at}");
    assert!(!is_dead(&mut app));
}

/// `RunDamageTerrain`.
#[test]
fn it_crushes_whoever_stands_over_it() {
    let mut app = lair(3);
    let mut time = 0;
    while !is_dead(&mut app) && time < 60 {
        wait(&mut app, 0.0167);
        time += 1;
    }
    // Not by a fall into the hole.
    assert!((20..40).contains(&time), "{time}");
    assert!(player_state(&mut app).0.y > 0.0);
}

/// `BeginThroatBulgeFiring` and `FireProjectile`.
#[test]
fn it_spits_two_souls_at_a_far_hero() {
    let mut app = lair(12);
    wait(&mut app, 4.2);
    assert_eq!(count::<LostSoul>(&mut app), 0);
    let mut souls = vec![];
    for _ in 0..90 {
        wait(&mut app, 0.0167);
        let head = head(&mut app);
        let world = app.world_mut();
        let mut query = world.query_filtered::<(Entity, &Mook, &Transform), With<LostSoul>>();
        for (soul, mook, tf) in query.iter(world) {
            if !souls.contains(&soul) {
                souls.push(soul);
                let way = tf.translation.truncate() - head;
                assert!((mook.vel.length() - 100.0).abs() < 1.0);
                assert!(mook.vel.x < 0.0 && way.length() < 60.0, "{way}");
            }
        }
    }
    assert_eq!(souls.len(), 2);
}

/// `RunReadyToAttackLogic`: within 128 px and below the head.
#[test]
fn it_sprays_fire_at_a_near_hero() {
    let mut app = risen(9);
    assert_eq!(count::<Fireball>(&mut app), 0);
    let mut fires = std::collections::HashSet::new();
    let mut roars = 0;
    for _ in 0..(5 * 60) {
        wait(&mut app, 0.0167);
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        roars += sounds.drain().filter(|&s| s == Sfx::WormVomitRoar).count();
        let world = app.world_mut();
        let mut query = world.query_filtered::<Entity, With<Fireball>>();
        fires.extend(query.iter(world));
    }
    // 1.5 s, one in 0.033 s, without those that end at once.
    assert!((25..=46).contains(&fires.len()), "{}", fires.len());
    assert_eq!(roars, 1);
    assert!(is_dead(&mut app));
    assert_eq!(count::<LostSoul>(&mut app), 0);
}

/// `CheckForUnitToBite`.
#[test]
fn it_bites_whoever_comes_near_its_mouth() {
    let mut app = risen(9);
    let hero = {
        let world = app.world_mut();
        let mut query = world.query_filtered::<Entity, With<Player>>();
        query.single(world).unwrap()
    };
    let mut time = 0;
    while !is_dead(&mut app) && time < 60 {
        let (joint, angle) = worm(&mut app).unwrap().pose()[0];
        let at = joint + Vec2::from_angle(angle) * 30.0;
        let mut tf = app.world_mut().get_mut::<Transform>(hero).unwrap();
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
        app.world_mut().get_mut::<Player>(hero).unwrap().vel = Vec2::ZERO;
        wait(&mut app, 0.0167);
        time += 1;
    }
    // The 6th frame of `BitePlayer`: 0.24 s.
    assert!((12..20).contains(&time), "{time}");
    assert_eq!(count::<Fireball>(&mut app), 0);
}

/// `unitOnlyReceiveDamageOncePerFrame`, and `DamageType.Stun` of the head.
#[test]
fn blows_on_the_head_stun_it() {
    let mut app = risen(12);
    let neck = Vec2::new(192.0, 20.0);
    for _ in 0..2 {
        strike(&mut app, neck, 20);
    }
    wait(&mut app, 0.0167);
    assert_eq!(worm(&mut app).unwrap().hp(), 105);
    wait(&mut app, 0.1);
    strike(&mut app, neck, 40);
    wait(&mut app, 0.0167);
    let one = worm(&mut app).unwrap();
    assert!(one.hp() == 65 && !one.is_stunned());
    for blows in 1..3 {
        let at = head(&mut app);
        strike(&mut app, at, 18);
        wait(&mut app, 0.0167);
        let one = worm(&mut app).unwrap();
        assert_eq!((one.hp(), one.is_stunned()), (65 - 18 * blows, blows == 2));
    }
    wait(&mut app, 1.1);
    assert!(!worm(&mut app).unwrap().is_stunned());
}

/// `RunWormActivated` of a dead one: it hangs for 1.7 s, and falls. The freeze
/// after a big blast does not save it.
/// So that one swing of a knife hurts it once.
#[test]
fn the_hero_learns_that_his_blow_has_landed() {
    let mut app = risen(12);
    let at = head(&mut app);
    strike(&mut app, at, 4);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(app.world().resource::<StrikeHits>().hits.len(), 1);
}

#[test]
fn it_dies_and_falls_into_its_hole() {
    let mut app = risen(12);
    app.add_systems(First, crate::vfx::update_hitstop);
    app.world_mut()
        .resource_mut::<crate::vfx::HitStop>()
        .trigger(0.045);
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(192.0, 20.0),
        radius: 20.0,
        damage: 125,
        ..default()
    });
    wait(&mut app, 1.5);
    assert_eq!(worm(&mut app).unwrap().hp(), 0);
    assert!(head(&mut app).y > TOP - 20.0);
    wait(&mut app, 0.9);
    assert!(head(&mut app).y < TOP - 40.0);
    wait(&mut app, 1.5);
    assert_eq!(count::<BoneWorm>(&mut app), 0);
    assert_eq!(count::<crate::flame_worm::WormPart>(&mut app), 0);
}

/// `GrenadeSwallowTrigger` and `ExplodeWithinHead`.
#[test]
fn a_grenade_in_its_throat_kills_it() {
    for (class, hp, is_stunned) in [("Grenade", 0, true), ("FlashBang", 125, true)] {
        let mut app = risen(12);
        let grenade = drop_grenade(&mut app, class);
        wait(&mut app, 0.05);
        assert!(app.world().get_entity(grenade).is_err(), "{class}");
        assert_eq!(worm(&mut app).unwrap().hp(), 125);
        wait(&mut app, 0.5);
        let one = worm(&mut app).unwrap();
        assert_eq!((one.hp(), one.is_stunned()), (hp, is_stunned), "{class}");
    }
}

/// Its pieces lie on the layer `LargeObjects`, a part of `Map.groundLayer`.
#[test]
fn a_hero_cannot_walk_through_its_neck() {
    let mut app = risen(6);
    run_for(&mut app, 1.0, run_right());
    let x = player_state(&mut app).0.x;
    assert!((65.0..78.0).contains(&x), "{x}");
}
