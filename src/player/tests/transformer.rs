//! The box of a telephone pole (`TelephoneTransfomerBox`, `DoodadDestroyable`).

use super::ziplines::{CITY, WITH_BOX, put, valley};
use super::*;
use crate::doodads::{EnemyBullet, Mook};
use crate::parallax::ParallaxCamera;
use crate::transformer::{Transformer, run_transformers};

/// The middle of the cell with the top of the pole, and that of the box.
const POLE: Vec2 = Vec2::new(20.0 * TILE, 12.0 * TILE);
const AT: Vec2 = Vec2::new(POLE.x - 1.0, POLE.y - 9.17);
/// Where the box lies on the ground.
const LOW: f32 = 16.0;

/// A pole with its box 160 px over the ground, and the hero far away.
fn street() -> App {
    let mut app = valley(0, CITY, WITH_BOX, &[(20, 12)]);
    app.add_systems(Update, run_transformers.before(update_bullets));
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// Which of its three looks the box has, and where it is.
fn thing(app: &mut App) -> (usize, Vec2) {
    let world = app.world_mut();
    let mut boxes = world.query_filtered::<(&Sprite, &Transform), With<Transformer>>();
    let (sprite, tf) = boxes.single(world).unwrap();
    let left = sprite.rect.unwrap().min.x;
    ((left / 32.0) as usize, tf.translation.truncate())
}

fn assert_hangs(app: &mut App, look: usize) {
    let (is, at) = thing(app);
    assert!(is == look && at.distance(AT) < 0.01, "{is} {at}");
}

/// The speeds and the places of all shots, from the left to the right.
fn shots(app: &mut App) -> Vec<(Vec2, Vec2)> {
    let world = app.world_mut();
    let mut shots = world.query::<(&Bullet, &Transform)>();
    let shots = shots.iter(world);
    let mut shots: Vec<_> = shots
        .map(|(shot, tf)| (shot.vel, tf.translation.truncate()))
        .collect();
    shots.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    shots
}

/// A shot of the hero from the left, where the box is now.
fn shoot(app: &mut App, damage: i32) {
    shoot_from(app, damage, 2.0);
    wait(app, 0.1);
}

fn shoot_from(app: &mut App, damage: i32, height: f32) {
    let def = bro_defs::ProjectileDef {
        damage,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(400.0, 0.0),
        life: 1.0,
        anim_time: 0.0,
        def,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let at = thing(app).1 + Vec2::new(-20.0, height);
    let at = Transform::from_translation(at.extend(Z_BULLET));
    app.world_mut().spawn((bullet, Sprite::default(), at));
}

fn is_alive(app: &App, mook: Entity) -> bool {
    app.world().get::<Mook>(mook).is_some_and(|mook| mook.alive)
}

fn feet(app: &mut App) -> Vec2 {
    player_state(app).0
}

/// `waitForDamageToFall`.
#[test]
fn the_box_hangs_until_the_first_blow() {
    let mut app = street();
    wait(&mut app, 1.0);
    assert_hangs(&mut app, 0);
    shoot(&mut app, 1);
    assert!(shots(&mut app).is_empty(), "the shot ends in it");
    let (look, at) = thing(&mut app);
    assert!(look == 1 && at.y == AT.y && at.x != AT.x, "{look} {at}");
    wait(&mut app, 0.4);
    let (look, at) = thing(&mut app);
    assert!(look == 1 && at.y < AT.y - 10.0, "{look} {at}");
    wait(&mut app, 2.0);
    assert_eq!(thing(&mut app), (2, Vec2::new(AT.x, LOW)));
}

/// The collider is in the layer `Ground`.
#[test]
fn a_shot_of_an_enemy_brings_it_down() {
    let mut app = street();
    let shot = EnemyBullet {
        vel: Vec2::new(300.0, 0.0),
        life: 1.0,
    };
    let at = Transform::from_xyz(AT.x - 9.0, AT.y, Z_BULLET);
    app.world_mut().spawn((shot, Sprite::default(), at));
    wait(&mut app, 0.05);
    assert_eq!(thing(&mut app).0, 1);
}

/// `shootPlasmaBoltsOnGroundImpact`: only the first time.
#[test]
fn the_fall_ends_in_six_bolts() {
    let mut app = street();
    // A block that goes away later.
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][20] = 2;
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][19] = 2;
    let top = LOW + TILE;
    shoot(&mut app, 1);
    let mut found = vec![];
    for _ in 0..180 {
        step_app(&mut app, PlayerInput::default());
        found = shots(&mut app);
        if !found.is_empty() {
            break;
        }
    }
    let speeds: Vec<f32> = found.iter().map(|(vel, _)| vel.x).collect();
    assert_eq!(speeds, [-300.0, -200.0, -100.0, 100.0, 200.0, 300.0]);
    for (vel, at) in found {
        // They may have flown for one frame.
        let way = (at.x - AT.x) * vel.x.signum() - 9.0;
        assert!((0.0..=vel.x.abs() / 59.0).contains(&way), "{way}");
        assert!(vel.y == 0.0 && at.y == top, "{vel} {at}");
    }
    wait(&mut app, 0.5);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1].fill(0);
    wait(&mut app, 0.25);
    assert_eq!(thing(&mut app).1.y, top, "it shakes again");
    for _ in 0..60 {
        step_app(&mut app, PlayerInput::default());
        assert!(shots(&mut app).is_empty());
    }
    assert_eq!(thing(&mut app).1.y, LOW);
}

/// `createSparksOnDeath`, `Land`, and the `SoundHolder Car`: a heavy shot breaks it in the
/// air, and the second one of the same frame does nothing.
#[test]
fn it_sparks_when_it_breaks_and_when_it_lands() {
    for damage in [1, 3] {
        let mut app = street();
        app.init_resource::<CameraShake>();
        let (mut sparks, mut sounds, mut shakes) = (0, 0, 0);
        for i in 0..90 {
            if i == 0 {
                shoot_from(&mut app, damage, 4.0);
                shoot_from(&mut app, damage, 0.0);
            }
            step_app(&mut app, PlayerInput::default());
            let world = app.world_mut();
            let mut events = world.resource_mut::<Messages<VfxEvent>>();
            sparks += events
                .drain()
                .filter(|event| matches!(event, VfxEvent::Dots { count: 30, .. }))
                .count();
            let mut events = world.resource_mut::<Messages<Sfx>>();
            sounds += events.drain().filter(|&sfx| sfx == Sfx::CarLand).count();
            shakes += usize::from(world.resource::<CameraShake>().trauma > 0.25);
        }
        assert_eq!((sparks, sounds), (2, 1), "{damage}");
        assert!(shakes > 0);
    }
}

/// `HitUnits`, `dontCrushOnceDestroyed`.
#[test]
fn it_crushes_those_below_unless_it_is_broken() {
    for (damage, x, survives) in [(1, 0.0, false), (1, 14.0, true), (3, 0.0, true)] {
        let mut app = street();
        let mook = spawn_mook(&mut app, Vec2::new(AT.x + x, 8.0), 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        shoot(&mut app, damage);
        // Then come the bolts.
        while thing(&mut app).1.y > LOW + 6.0 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(is_alive(&app, mook), survives, "{damage} {x}");
    }
}

/// `damageDelay`: soon after the first blow it takes no damage.
#[test]
fn it_takes_no_damage_for_a_moment() {
    let mut app = street();
    shoot(&mut app, 1);
    shoot(&mut app, 3);
    assert_eq!(thing(&mut app).0, 1);
    wait(&mut app, 0.2);
    shoot(&mut app, 1);
    assert_eq!(thing(&mut app).0, 1);
    shoot(&mut app, 1);
    let (look, at) = thing(&mut app);
    assert!(look == 2 && at.y > LOW, "{look} {at}");
}

/// `Death`: the collider goes away.
#[test]
fn a_broken_box_stops_no_shots() {
    let mut app = street();
    shoot(&mut app, 3);
    assert_eq!(thing(&mut app).0, 2);
    shoot(&mut app, 1);
    assert_eq!(shots(&mut app).len(), 1);
}

/// `StepOn`: he must come from more than 28 px above, and one of his three rays must meet
/// the box.
#[test]
fn a_hard_landing_on_the_pole_brings_it_down() {
    let cases = [
        (60.0, 0.0, 1),
        (60.0, 11.0, 1),
        (60.0, -13.0, 0),
        (10.0, 0.0, 0),
        // On the ground below it.
        (-100.0, 0.0, 0),
    ];
    for (height, x, looks) in cases {
        let mut app = street();
        put(&mut app, POLE + Vec2::new(x, height), Vec2::ZERO);
        wait(&mut app, 0.45);
        assert!(player_full(&mut app).0.grounded, "{height} {x}");
        assert_eq!(thing(&mut app).0, looks, "{height} {x}");
    }
}

/// `HitUnits` belongs to the fall.
#[test]
fn it_hurts_nobody_while_it_shakes() {
    let mut app = street();
    shoot(&mut app, 1);
    let mook = spawn_mook(&mut app, AT - Vec2::new(0.0, 14.0), 3);
    wait(&mut app, 0.05);
    assert!(is_alive(&app, mook));
}

/// The box is a little higher than the wood of the pole.
#[test]
fn the_hero_goes_down_with_the_box() {
    let mut app = street();
    put(&mut app, POLE + Vec2::new(0.0, 10.0), Vec2::ZERO);
    wait(&mut app, 0.3);
    let top = AT.y + 9.4;
    assert!((feet(&mut app).y - top).abs() < 0.01);
    shoot(&mut app, 1);
    // The pole itself holds him.
    wait(&mut app, 0.4);
    assert!((feet(&mut app).y - (POLE.y - 0.1)).abs() < 0.01);
}

/// `SortOfFollow.IsItSortOfVisible(X, Y, 160, 128)`.
#[test]
fn it_does_not_fall_far_from_the_picture() {
    let mut app = street();
    let camera = Transform::from_xyz(AT.x + 1000.0, AT.y, 0.0);
    app.world_mut().spawn((ParallaxCamera, camera));
    shoot(&mut app, 1);
    wait(&mut app, 0.6);
    assert_hangs(&mut app, 1);
}

#[test]
fn a_melee_strikes_the_box() {
    let middle = AT + Vec2::new(1.0, 2.5);
    let half = Vec2::new(6.0, 6.9);
    assert_melee_strikes(street, middle, half, |app| thing(app).0 != 0);
}
