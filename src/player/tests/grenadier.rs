//! `MookGrenadier`: the grenades that he throws and those that he drops.

use super::barrels::{count, wait_until};
use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, cell, feet, idle, long_hall, mook, sounds};
use super::dogs::{kennel, put_corpse, put_mook};
use super::soldiers::{extra, has_gun};
use super::*;
use crate::doodads::{
    DoodadSprites, EvilGrenade, Mook, MookCorpse, MookExtra, MookKind, PureEvil, ThrownMook,
    run_evil_grenades, throw_heroes_up, update_enemy_bullets,
};
use crate::gore::burst_bodies;
use crate::hearing::side_of;
use crate::parallax::ParallaxCamera;
use crate::scenes::{Acting, Order};
use crate::vfx::BeamFade;

/// Where the grenades of the tests are.
const SPOT: Vec2 = Vec2::new(320.0, 40.0);

/// A hall without a hero nearby and a grenadier who looks to the right. The grenades stay
/// where they appear.
fn hall(height: usize, kind: MookKind, soldier: i32) -> (App, Entity) {
    let mut app = long_hall(height, at(3, 1));
    let soldier = enemy(&mut app, kind, at(soldier, 1), false);
    app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = 1.0;
    (app, soldier)
}

/// The same hall where grenades fly and go off.
pub(super) fn range() -> App {
    let mut app = long_hall(14, at(3, 1));
    let flight = (run_evil_grenades, update_enemy_bullets, throw_heroes_up).chain();
    app.add_systems(
        Update,
        (
            flight
                .after(update_grenades)
                .before(crate::doodads::apply_explosions),
            burst_bodies.after(crate::doodads::apply_explosions),
        ),
    );
    app
}

fn orders(app: &mut App, soldier: Entity, orders: Vec<Order>) {
    let mut soldier = app.world_mut().entity_mut(soldier);
    soldier.insert(Acting::new(orders));
}

/// The only grenade: its place, its speed, and its life.
fn grenade(app: &mut App) -> (Vec2, Vec2, f32) {
    let world = app.world_mut();
    let mut grenades = world.query_filtered::<(&Transform, &Grenade), With<EvilGrenade>>();
    let (tf, g) = grenades.single(world).unwrap();
    (tf.translation.truncate(), g.vel, g.life)
}

/// A grenade in the air, thrown long ago.
fn put(app: &mut App, place: Vec2, speed: Vec2, left: f32) -> Entity {
    let soldier = enemy(app, MookKind::Grenadier, at(20, 1), false);
    orders(app, soldier, vec![Order::Fire(0.1)]);
    wait_until(app, "he throws", |app| count::<EvilGrenade>(app) > 0);
    let world = app.world_mut();
    world.entity_mut(soldier).despawn();
    let mut grenades =
        world.query_filtered::<(Entity, &mut Transform, &mut Grenade), With<EvilGrenade>>();
    let (grenade, mut tf, mut g) = grenades.single_mut(world).unwrap();
    (tf.translation.x, tf.translation.y) = (place.x, place.y);
    (g.vel, g.life) = (speed, left);
    grenade
}

pub(super) fn blow_up(app: &mut App, place: Vec2) {
    put(app, place, Vec2::ZERO, 0.0);
    step_app(app, idle());
    assert_eq!(count::<EvilGrenade>(app), 0);
}

/// `RunFiring` and `AnimateThrowingHeldObject`.
#[test]
fn he_winds_up_and_throws() {
    for facing in [1.0, -1.0] {
        let (mut app, soldier) = hall(8, MookKind::Grenadier, 20);
        app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = facing;
        orders(
            &mut app,
            soldier,
            vec![Order::Fire(0.1), Order::Move((20 + 10 * facing as i32, 1))],
        );
        let from = feet(&app, soldier);
        let (mut cells, mut thrown) = (vec![], None);
        for frame in 0..60 {
            step_app(&mut app, idle());
            let (col, row) = cell(&app, soldier);
            if row == 4 && col >= 17 {
                cells.push(col);
                assert!(!has_gun(&app, soldier));
                assert_eq!(feet(&app, soldier), from);
            }
            if thrown.is_none() && count::<EvilGrenade>(&mut app) > 0 {
                thrown = Some((frame, col));
                assert_eq!(sounds(&app, Sfx::GrenadierThrow), 1);
            }
        }
        let begun = cells.len();
        cells.dedup();
        assert_eq!(cells, Vec::from_iter(17..=24));
        // 8 frames of 0.045 s.
        assert!((20..=23).contains(&begun), "{begun}");
        let (frame, col) = thrown.expect("a throw");
        assert!(
            (13..=17).contains(&frame) && (21..=22).contains(&col),
            "{frame} {col}"
        );
        assert_eq!(count::<EvilGrenade>(&mut app), 1);
        // Nobody is there: the least strong throw without a part of chance.
        let (place, speed, life) = grenade(&mut app);
        assert_eq!(place, from + Vec2::new(8.0 * facing, 24.0));
        assert_eq!(speed, Vec2::new(130.0 * facing, 130.0));
        assert!((2.4..=3.6).contains(&life), "{life}");
        let way = (feet(&app, soldier).x - from.x) * facing;
        assert!(way > 10.0, "he goes on: {way}");
    }
}

/// `usingGrenade` ends in the air, but not in a panic.
#[test]
fn only_a_jump_stops_the_throw() {
    type Harm = fn(&mut Mook, &mut MookExtra);
    let cases: [(Harm, usize); 4] = [
        (|mook, _| (mook.vel.y, mook.grounded) = (120.0, false), 0),
        (|_, ex| (ex.panic, ex.panic_dir) = (1.0, 1.0), 1),
        (|mook, _| mook.stun = 1.0, 1),
        (|_, ex| ex.headless = Some(9.0), 1),
    ];
    for (case, (harm, thrown)) in cases.into_iter().enumerate() {
        let (mut app, soldier) = hall(8, MookKind::Grenadier, 20);
        orders(&mut app, soldier, vec![Order::Fire(0.1)]);
        wait_until(&mut app, "he winds up", |app| cell(app, soldier) == (18, 4));
        let world = app.world_mut();
        let mut bodies = world.query::<(&mut Mook, &mut MookExtra)>();
        let (mut mook, mut ex) = bodies.get_mut(world, soldier).unwrap();
        harm(&mut mook, &mut ex);
        run_for(&mut app, 0.1, idle());
        let (col, row) = cell(&app, soldier);
        assert_eq!(row == 4 && col >= 19, thrown == 1, "{case}: {col} {row}");
        run_for(&mut app, 0.5, idle());
        assert_eq!(count::<EvilGrenade>(&mut app), thrown, "{case}");
    }
}

/// `GetPlayerRange`, and the `SphereCast` for a ceiling.
#[test]
fn he_throws_farther_at_a_hero_who_is_farther_away() {
    for (height, hero, least) in [
        // (70 + 0.9 x + 0.4 y) * 0.0046, from 0.5 to 1.5.
        (8, at(18, 1), 0.5),
        (8, at(10, 1), 0.984_4),
        (8, at(10, 5), 1.102_16),
        (3, at(10, 1), 0.984_4),
        (8, at(2, 1), 1.5),
        (2, at(10, 1), 0.984_4),
    ] {
        let (mut app, soldier) = hall(height, MookKind::Grenadier, 20);
        place_hero(&mut app, hero);
        let mut body = app.world_mut().get_mut::<Mook>(soldier).unwrap();
        body.facing = side_of(hero.x, at(20, 1).x);
        let brother = app.world().get::<Mook>(soldier).unwrap().facing;
        assert_eq!(brother, -1.0);
        alert_soldier(&mut app, soldier);
        wait_until(&mut app, "he throws", |app| {
            place_hero(app, hero);
            count::<EvilGrenade>(app) > 0
        });
        let (_, speed, _) = grenade(&mut app);
        let case = format!("{height} {hero}: {speed}");
        let way = if height == 2 {
            Vec2::new(-1.4, 0.4)
        } else {
            Vec2::new(-1.0, 1.0)
        };
        let strength = speed / way / 130.0;
        assert!((strength.x - strength.y).abs() < 1e-3, "{case}");
        let least = least * 0.85;
        let range = least - 1e-3..=least + 0.3 + 1e-3;
        assert!(range.contains(&strength.x), "{case}: {strength} {least}");
    }
}

/// `Shrapnel.RunMovement` and `Grenade.Bounce`.
#[test]
fn a_grenade_falls_and_bounces() {
    let mut app = range();
    let grenade_e = put(&mut app, SPOT, Vec2::new(60.0, 100.0), 9.0);
    step_app(&mut app, idle());
    let (place, speed, _) = grenade(&mut app);
    assert!((speed - Vec2::new(60.0, 93.75)).length() < 0.01, "{speed}");
    assert!((place - SPOT - speed / 60.0).length() < 0.01, "{place}");
    // `CustomLineRenderer`: from its last place to this one.
    let world = app.world_mut();
    let mut trail = world.query_filtered::<(&Transform, &Sprite), With<BeamFade>>();
    let (middle, length) = (SPOT.midpoint(place), speed.length() / 60.0 + 1.0);
    assert!(trail.iter(world).any(|(tf, sprite)| {
        let gap = tf.translation.truncate() - middle - Vec2::Y * 2.5;
        gap.length() < 0.01 && (sprite.custom_size.unwrap().x - length).abs() < 0.01
    }));

    // The floor: `frictionM` and 0.4 of the fall.
    put_at(
        &mut app,
        grenade_e,
        Vec2::new(300.0, 14.0),
        Vec2::new(60.0, -100.0),
    );
    step_app(&mut app, idle());
    let (place, speed, _) = grenade(&mut app);
    assert!((place.y - 13.0).abs() < 0.1, "a radius of 5 px: {place}");
    assert!((speed.x - 60.0 * 0.8 * 0.44).abs() < 0.01, "{speed}");
    assert!((speed.y - 106.25 * 0.4).abs() < 0.01, "{speed}");
    assert_eq!(sounds(&app, Sfx::GrenadeBounce), 1);
    // It rolls on: `angularFrictionM` of 5 degrees for a pixel.
    assert!((spin(&app, grenade_e) + speed.x * 5.0).abs() < 0.01);

    // The ceiling.
    let top = 15.0 * TILE - 8.0;
    put_at(
        &mut app,
        grenade_e,
        Vec2::new(300.0, top - 5.5),
        Vec2::new(60.0, 100.0),
    );
    step_app(&mut app, idle());
    let (_, speed, _) = grenade(&mut app);
    assert!((speed - Vec2::new(48.0, -37.5)).length() < 0.01, "{speed}");
    assert!((spin(&app, grenade_e) - 48.0 * 5.0).abs() < 0.01);

    // The wall.
    let wall = 39.0 * TILE - 8.0;
    put_at(
        &mut app,
        grenade_e,
        Vec2::new(wall - 5.5, 80.0),
        Vec2::new(60.0, 100.0),
    );
    step_app(&mut app, idle());
    let (place, speed, _) = grenade(&mut app);
    assert!((place.x - wall + 5.0).abs() < 0.1, "{place}");
    assert!((speed - Vec2::new(-36.0, 75.0)).length() < 0.01, "{speed}");
    assert!((spin(&app, grenade_e) + 75.0 * 5.0).abs() < 0.01);

    // A slow one makes no sound.
    put_at(
        &mut app,
        grenade_e,
        Vec2::new(300.0, 13.2),
        Vec2::new(0.0, -40.0),
    );
    step_app(&mut app, idle());
    assert_eq!(sounds(&app, Sfx::GrenadeBounce), 0);
}

/// `Grenade.Launch` beside a wall.
#[test]
fn a_grenade_does_not_start_in_a_wall() {
    let mut app = range();
    let wall = 39.0 * TILE - 8.0;
    let feet = Vec2::new(wall - 7.0, 8.0);
    let soldier = enemy(&mut app, MookKind::Grenadier, feet, false);
    app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = 1.0;
    let way = vec![Order::Fire(0.1), Order::Move((39, 1))];
    orders(&mut app, soldier, way);
    wait_until(&mut app, "he throws", |app| count::<EvilGrenade>(app) > 0);
    for _ in 0..5 {
        step_app(&mut app, idle());
        let (place, speed, _) = grenade(&mut app);
        assert!(place.x < wall - 4.9, "{place}");
        // It is turned around twice: 130 * 0.6 * 0.6.
        assert!(speed.x.abs() < 47.0, "{speed}");
    }
}

/// In degrees per second.
fn spin(app: &App, grenade: Entity) -> f32 {
    let grenade = app.world().get::<Grenade>(grenade).unwrap();
    grenade.spin.to_degrees()
}

fn put_at(app: &mut App, grenade: Entity, place: Vec2, speed: Vec2) {
    let mut body = app.world_mut().entity_mut(grenade);
    let mut tf = body.get_mut::<Transform>().unwrap();
    (tf.translation.x, tf.translation.y) = (place.x, place.y);
    body.get_mut::<Grenade>().unwrap().vel = speed;
}

/// `RunWarnings`.
#[test]
fn a_grenade_warns_before_it_goes_off() {
    let mut app = range();
    let mut images = Assets::<Image>::default();
    let looks = [(); 2].map(|()| images.add(Image::default()));
    app.world_mut().resource_mut::<DoodadSprites>().evil_grenade = looks.clone();
    let grenade = put(&mut app, SPOT, Vec2::ZERO, 1.25);
    let mut diamonds = app
        .world()
        .resource::<Messages<VfxEvent>>()
        .get_cursor_current();
    let mut pulses = app
        .world()
        .resource::<Messages<PanicPulse>>()
        .get_cursor_current();
    let (mut glows, mut reds, mut panics) = (vec![], vec![], vec![]);
    for frame in 1..75 {
        let left = 1.25 - frame as f32 / 60.0;
        step_app(&mut app, idle());
        let is_bright = app.world().get::<EvilGrenade>(grenade).unwrap().glows;
        let look = &app.world().get::<Sprite>(grenade).unwrap().image;
        assert_eq!(*look, looks[usize::from(is_bright)]);
        if glows.last().is_none_or(|&(was, _)| was != is_bright) {
            glows.push((is_bright, left));
        }
        let vfx = app.world().resource::<Messages<VfxEvent>>();
        let red = |event: &&VfxEvent| matches!(event, VfxEvent::RedWarningDiamond { .. });
        reds.extend(diamonds.read(vfx).filter(red).map(|_| left));
        let panic = app.world().resource::<Messages<PanicPulse>>();
        panics.extend(pulses.read(panic).map(|_| left));
    }
    assert!((panics[0] - 0.5).abs() < 0.02, "{panics:?}");
    let first = glows[1].1;
    assert!((0.84..0.89).contains(&first), "{glows:?}");
    // 0.133 s, and twice as often from half a second on.
    let gaps: Vec<_> = glows[1..]
        .windows(2)
        .map(|w| (w[0].1 - w[1].1, w[1].1))
        .collect();
    for (gap, left) in gaps {
        if (0.4..0.5).contains(&left) {
            continue;
        }
        let rate = if left < 0.5 { 0.0667 } else { 0.133 };
        assert!((gap - rate).abs() < 0.035, "{gap} {left}");
    }
    let bright: Vec<_> = glows
        .iter()
        .filter(|glow| glow.0)
        .map(|glow| glow.1)
        .collect();
    let every_other: Vec<_> = bright.iter().step_by(2).copied().collect();
    assert_eq!(reds, every_other);
}

/// The two `Map.ExplodeUnits` of `Grenade.Death` and the hero.
#[test]
fn a_blast_kills_the_hero_nearby_and_throws_up_one_farther_away() {
    for (away, dies, flies) in [
        (41.0, true, false),
        (43.0, false, true),
        (62.0, false, true),
        (64.0, false, false),
    ] {
        let mut app = range();
        let hero = at(25, 1);
        place_hero(&mut app, hero);
        blow_up(&mut app, hero + Vec2::new(-away, 3.0));
        assert_eq!(is_dead(&mut app), dies, "{away}");
        if dies {
            continue;
        }
        let speed = {
            let world = app.world_mut();
            world.query::<&Player>().single(world).unwrap().vel.y
        };
        let push = app.world().resource::<ActiveSpecialBuffs>().blast_x;
        let is_up = (250.0..=300.0).contains(&speed);
        assert_eq!(is_up, flies, "{away}: {speed}");
        // 50 px/s, of which at least 65 px of a way get the whole.
        let share = if flies { 25.0 * away / 65.0 } else { 0.0 };
        assert!((push - share).abs() < 1.5, "{away}: {push}");
    }
}

pub(super) fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// `invulnerable` in `Map.ExplodeUnits`, and a hero in a tank.
#[test]
fn a_blast_does_not_move_a_hero_who_cannot_be_hurt() {
    for in_tank in [false, true] {
        let mut app = range();
        let hero = at(25, 1);
        place_hero(&mut app, hero);
        put(&mut app, hero + Vec2::new(-50.0, 3.0), Vec2::ZERO, 0.0);
        let world = app.world_mut();
        if in_tank {
            let tank = world.spawn_empty().id();
            let mut buffs = world.resource_mut::<ActiveSpecialBuffs>();
            buffs.tank_bro.piloting = Some(tank);
        } else {
            let mut lives = world.query::<&mut PlayerLife>();
            lives.single_mut(world).unwrap().invuln = 1.0;
        }
        step_app(&mut app, idle());
        assert_eq!(count::<EvilGrenade>(&mut app), 0);
        let world = app.world_mut();
        let hero = world.query::<&Player>().single(world).unwrap();
        assert!(hero.vel.y < 1.0, "{in_tank}: {}", hero.vel);
    }
}

/// `playerNum` -1 and 5: an enemy takes both of the blasts.
#[test]
fn a_blast_hurts_the_enemies_twice_nearby() {
    for (away, harm, flies) in [
        (41.0, 20, true),
        (43.0, 10, true),
        (55.0, 10, true),
        (57.0, 0, true),
        (62.0, 0, true),
        (64.0, 0, false),
    ] {
        let mut app = range();
        let kind = MookKind::Skinless;
        let soldier = enemy(&mut app, kind, at(28, 1), false);
        app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp = 40;
        step_app(&mut app, idle());
        let middle = feet(&app, soldier) + Vec2::Y * kind.unit_size().y * 0.5;
        blow_up(&mut app, middle - Vec2::X * away);
        assert_eq!(40 - extra(&app, soldier).hp, harm, "{away}");
        assert_eq!(
            app.world().get::<ThrownMook>(soldier).is_some(),
            flies,
            "{away}"
        );
        if harm == 0 && flies {
            let speed = mook(&app, soldier).vel;
            assert!(
                speed.y > 380.0 && (40.0..60.0).contains(&speed.x),
                "{speed}"
            );
        }
    }
}

/// Both of the blasts tear a body apart, and one of them does not.
#[test]
fn a_blast_tears_the_bodies_nearby() {
    for (away, is_whole) in [(41.0, false), (50.0, true)] {
        let mut app = range();
        let body = put_corpse(&mut app, 448.0, MookKind::Regular);
        blow_up(&mut app, Vec2::new(448.0 - away, 8.0 + 8.0));
        assert_eq!(app.world().get_entity(body).is_ok(), is_whole, "{away}");
    }
}

#[test]
fn a_blast_hurts_a_satan_twice_nearby() {
    for (away, health) in [(41.0, 10), (50.0, 20), (60.0, 30)] {
        let mut app = range();
        let satan = PureEvil {
            health: 30,
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        };
        let place = Transform::from_translation(SPOT.extend(0.0));
        let satan = app.world_mut().spawn((satan, place)).id();
        blow_up(&mut app, SPOT - Vec2::X * away);
        let left = app.world().get::<PureEvil>(satan).unwrap().health;
        assert_eq!(left, health, "{away}");
    }
}

/// `MookRiotShield.Damage` saves him from one blast only.
#[test]
fn a_shield_saves_from_a_blast_farther_away() {
    for (away, lives) in [(41.0, false), (50.0, true)] {
        let mut app = range();
        let soldier = enemy(&mut app, MookKind::RiotShield, at(28, 1), false);
        app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = -1.0;
        step_app(&mut app, idle());
        app.world_mut().get_mut::<Mook>(soldier).unwrap().facing = -1.0;
        let middle = feet(&app, soldier) + Vec2::Y * 8.0;
        blow_up(&mut app, middle - Vec2::X * away);
        assert_eq!(app.world().get::<Mook>(soldier).is_some(), lives, "{away}");
        if lives {
            assert!(!extra(&app, soldier).has_shield);
        }
    }
}

/// `deathSounds` instead of the common bang, and `MapController.DamageGround`.
#[test]
fn a_blast_digs_the_ground() {
    let mut app = range();
    app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(1);
    let health = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(health);
    blow_up(&mut app, Vec2::new(25.0 * TILE, 13.0));
    assert_eq!(sounds(&app, Sfx::GrenadeBlast), 1);
    assert_eq!(sounds(&app, Sfx::Explosion), 0);
    let grid = app.world().resource::<TerrainGrid>();
    let holes = (0..40).filter(|&col| !grid.is_solid(col, 0));
    assert_eq!(Vec::from_iter(holes), [24, 25, 26]);
}

/// `SortOfFollow.IsItSortOfVisible(..., 48, 48)`.
#[test]
fn a_grenade_far_outside_the_picture_goes_off() {
    for (gap, lasts) in [(47.0, true), (49.0, false)] {
        let mut app = range();
        let edge = crate::triggers::view_half(&Transform::IDENTITY).x;
        let eye = Vec3::new(SPOT.x - edge - gap, 100.0, 0.0);
        let grenade = put(&mut app, SPOT, Vec2::ZERO, 9.0);
        let camera = (ParallaxCamera, Transform::from_translation(eye));
        app.world_mut().spawn(camera);
        step_app(&mut app, idle());
        assert_eq!(app.world().get_entity(grenade).is_ok(), lasts, "{gap}");
    }
}

/// `ThrowBackGrenade` of a hero, and the grenade hurts its own master.
#[test]
fn a_hero_throws_the_grenade_back() {
    let mut app = range();
    let hero = player_state(&mut app).0;
    let grenade_e = put(&mut app, hero + Vec2::new(10.0, 8.0), Vec2::ZERO, 0.6);
    let input = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(&mut app, input);
    assert!(app.world().get_entity(grenade_e).is_ok());
    let (_, speed, life) = grenade(&mut app);
    assert!(speed.x > 150.0 && speed.y > 100.0, "{speed}");
    assert!(life > 0.6, "{life}");
}

/// The speed of the grenades that lie near `feet`, from the first to the last one.
fn dropped(app: &mut App) -> Vec<(Vec2, Vec2)> {
    let world = app.world_mut();
    let mut grenades = world.query_filtered::<(&Transform, &Grenade), With<EvilGrenade>>();
    let grenades = grenades.iter(world);
    grenades
        .map(|(tf, g)| {
            assert!(
                (1.4..=2.1).contains(&g.life) && g.def.damage == 8,
                "{}",
                g.life
            );
            (tf.translation.truncate(), g.vel)
        })
        .collect()
}

/// `DropDeathGrenade`: with a part of the speed of the body.
#[test]
fn a_dead_one_drops_a_grenade() {
    for (kind, hp, speed) in [
        (MookKind::Grenadier, 0, Some(Vec2::new(30.0, 135.0))),
        (MookKind::Grenadier, -10, Some(Vec2::new(30.0, 135.0))),
        // `Gib` comes before the blow.
        (MookKind::Grenadier, -11, Some(Vec2::new(0.0, 110.0))),
        (MookKind::Regular, 0, None),
    ] {
        let mut app = long_hall(8, at(3, 1));
        app.add_systems(Update, burst_bodies);
        let (feet, blow) = (at(20, 3), Vec2::new(200.0, 100.0));
        let sprites = DoodadSprites::default();
        let place = feet + Vec2::Y * kind.frame_dims().2;
        let world = app.world_mut();
        let commands = &mut world.commands();
        let left = Some(hp);
        crate::doodads::spawn_mook_corpse(commands, Some(&sprites), place, blow, 1.0, kind, left);
        world.flush();
        let grenades = dropped(&mut app);
        let speeds = grenades.iter().map(|grenade| grenade.1.round());
        assert_eq!(Vec::from_iter(speeds), Vec::from_iter(speed), "{hp}");
        let is_low = |place: Vec2| place == feet + Vec2::Y * 4.0;
        assert!(grenades.iter().all(|grenade| is_low(grenade.0)));
        step_app(&mut app, idle());
        let is_whole = count::<MookCorpse>(&mut app) > 0;
        assert_eq!(is_whole, hp >= -10);
        assert_eq!(
            dropped(&mut app).len(),
            usize::from(speed.is_some()),
            "{hp}"
        );
    }
}

/// `Gib` under a falling block.
#[test]
fn a_crushed_one_drops_a_grenade() {
    let (mut app, _) = hall(8, MookKind::Grenadier, 20);
    app.add_systems(Update, crate::doodads::update_falling_blocks);
    let block = crate::terrain::FallingBlock {
        vel_y: -40.0,
        raw: 18,
        variant: 0,
        home: (20, 3),
    };
    let place = at(20, 1) + Vec2::Y * 40.0;
    app.world_mut()
        .spawn((block, Transform::from_translation(place.extend(0.0))));
    wait_until(&mut app, "he is crushed", |app| count::<Mook>(app) == 0);
    let grenades = dropped(&mut app);
    let [(place, speed)] = grenades[..] else {
        panic!("{grenades:?}");
    };
    assert_eq!((place.y, speed), (12.0, Vec2::Y * 110.0));
    assert!((place.x - 320.0).abs() < 4.0, "{place}");
}

/// `CreateGibEffects` of a body that has dropped one already.
#[test]
fn a_body_that_bursts_later_or_elsewhere_drops_another_grenade() {
    for (wait, way, grenades) in [(0.8, 0.0, 1), (1.1, 0.0, 2), (0.2, 15.0, 1), (0.2, 17.0, 2)] {
        let mut app = long_hall(8, at(3, 1));
        app.add_systems(Update, burst_bodies);
        let body = put_corpse(&mut app, 320.0, MookKind::Grenadier);
        run_for(&mut app, wait, idle());
        app.world_mut()
            .get_mut::<Transform>(body)
            .unwrap()
            .translation
            .x += way;
        app.world_mut().get_mut::<MookCorpse>(body).unwrap().hp = -11;
        step_app(&mut app, idle());
        assert!(app.world().get_entity(body).is_err());
        let places = dropped(&mut app);
        assert_eq!(places.len(), grenades, "{wait} {way}");
        if grenades == 2 {
            assert!((places[1].0.x - 320.0 - way).abs() < 0.1, "{places:?}");
        }
    }
}

/// A dog who has eaten a body lets it burst.
#[test]
fn a_dog_finds_another_grenade_in_his_meal() {
    let mut app = kennel();
    let meal = put_corpse(&mut app, 208.0, MookKind::Grenadier);
    let world = app.world_mut();
    let mut grenades = world.query_filtered::<Entity, With<EvilGrenade>>();
    let first = grenades.single(world).unwrap();
    world.despawn(first);
    put_mook(&mut app, 208.0, MookKind::Dog);
    run_for(&mut app, 8.0, idle());
    assert!(app.world().get_entity(meal).is_err(), "he eats it");
    assert_eq!(dropped(&mut app).len(), 1);
}
