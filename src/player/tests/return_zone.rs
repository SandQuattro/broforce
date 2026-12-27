//! The zone of Mr. Anderbro that stops the shots of the enemies
//! (`ProjectileReturnZone`, `Projectile.ReverseProjectile`).

use super::bros::press_special;
use super::hanging::hall;
use super::*;
use crate::doodads::{EnemyBullet, Mook, MookExtra, update_enemy_bullets};
use crate::enemies::{EnemyRocket, update_rockets_and_ziplines};
use crate::fireballs::{FireKind, Fireball, fly_fireballs, throw};
use crate::player::bros::return_zone::{Returned, run_return_zones, turn_shots};
use crate::vfx::AnimatedVfx;

const ANDERBRO: usize = 14;

fn zone_app() -> App {
    let mut app = hall(ANDERBRO, None);
    app.add_systems(
        Update,
        (run_return_zones, turn_shots)
            .chain()
            .after(update_special_buffs)
            .before(crate::doodads::resolve_doodad_hits),
    );
    app.add_systems(
        Update,
        (
            update_rockets_and_ziplines,
            update_enemy_bullets,
            fly_fireballs,
        )
            .chain()
            .after(update_bullets),
    );
    app
}

fn special(held: bool) -> PlayerInput {
    PlayerInput {
        special_held: held,
        ..default()
    }
}

/// Presses the button and waits for the zone.
fn open(app: &mut App) {
    let press = PlayerInput {
        special_held: true,
        ..press_special()
    };
    step_app(app, press);
    run_for(app, 0.1, special(true));
}

/// Time left to each zone.
fn lives(app: &App) -> Vec<f32> {
    buffs(app).return_zones.iter().map(|z| z.life).collect()
}

fn spawn_bullet(app: &mut App, offset: Vec2, vel: Vec2) -> Entity {
    let at = player_state(app).0 + offset;
    let bullet = EnemyBullet { vel, life: 2.0 };
    let tf = Transform::from_translation(at.extend(Z_BULLET));
    app.world_mut().spawn((bullet, Sprite::default(), tf)).id()
}

fn vel(app: &App, shot: Entity) -> Vec2 {
    app.world().get::<Bullet>(shot).unwrap().vel
}

fn is_there(app: &App, entity: Entity) -> bool {
    app.world().get_entity(entity).is_ok()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn wait_for_the_end_of_life(app: &mut App) {
    while lives(app).iter().any(|&life| life > 0.0) {
        step_app(app, special(true));
    }
}

#[test]
fn the_gesture_opens_the_zone_in_its_third_frame() {
    // `Nebro.AnimateSpecial`: 16..=20 of the first row.
    let mut app = zone_app();
    let ammo = hero(&mut app).special_ammo;
    step_app(&mut app, press_special());
    let mut cells = vec![];
    while hero(&mut app).using_special {
        let world = app.world_mut();
        let mut body = world.query_filtered::<&Sprite, With<Player>>();
        cells.push(body.single(world).unwrap().rect.unwrap().min / 32.0);
        let opened = !lives(&app).is_empty();
        assert_eq!(opened, hero(&mut app).frame >= 2);
        step_app(&mut app, special(false));
    }
    assert_eq!(cells[0], Vec2::new(16.0, 0.0));
    assert!(cells.iter().all(|c| c.y == 0.0 && c.x <= 20.0));
    assert_eq!(hero(&mut app).special_ammo, ammo - 1);

    // `RunGun`: the open palm up to the end of the zone.
    let palm = Some(Rect::new(0.0, 96.0, 32.0, 128.0));
    let gun = |app: &mut App| {
        let world = app.world_mut();
        let mut gun = world.query_filtered::<&Sprite, With<GunVisual>>();
        gun.single(world).unwrap().rect
    };
    run_for(&mut app, 3.5, special(false));
    assert_eq!(gun(&mut app), palm);
    run_for(&mut app, 0.5, special(false));
    assert_ne!(gun(&mut app), palm);
    assert!(buffs(&app).return_zones.is_empty());
}

fn hero(app: &mut App) -> Player {
    let world = app.world_mut();
    world.query::<&Player>().single(world).unwrap().clone()
}

#[test]
fn letting_the_button_go_takes_a_second_off() {
    let mut app = zone_app();
    open(&mut app);
    run_for(&mut app, 0.2, special(true));
    let before = lives(&app)[0];
    assert!((1.3..1.75).contains(&before), "{before}");
    step_app(&mut app, special(false));
    let after = lives(&app)[0];
    assert!((before - after - 1.0 - 1.0 / 60.0).abs() < 1e-3, "{after}");
    // Not below zero.
    step_app(&mut app, special(true));
    step_app(&mut app, special(false));
    step_app(&mut app, special(false));
    assert_eq!(lives(&app), [0.0]);
}

#[test]
fn a_second_zone_waits_for_the_end_of_the_first() {
    let mut app = zone_app();
    let world = app.world_mut();
    let mut heroes = world.query::<&mut Player>();
    heroes.single_mut(world).unwrap().special_ammo = 3;
    open(&mut app);
    run_for(&mut app, 0.2, special(true));
    open(&mut app);
    assert_eq!((lives(&app).len(), hero(&mut app).special_ammo), (1, 2));
    wait_for_the_end_of_life(&mut app);
    run_for(&mut app, 0.2, special(true));
    open(&mut app);
    // The red rings of the first are still there.
    assert_eq!((lives(&app).len(), hero(&mut app).special_ammo), (2, 1));
}

#[test]
fn bullets_hang_in_the_zone_and_fly_back() {
    let mut app = zone_app();
    open(&mut app);
    let shot = spawn_bullet(&mut app, Vec2::new(70.0, 10.0), Vec2::new(-240.0, 0.0));
    let feet = player_state(&mut app).0;
    let near = spawn_mook(&mut app, feet + Vec2::new(24.0, 0.0), 20);
    let far = spawn_mook(&mut app, feet + Vec2::new(90.0, 0.0), 20);
    for mook in [near, far] {
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    }
    let health = |app: &App, mook: Entity| app.world().get::<MookExtra>(mook).unwrap().hp;
    run_for(&mut app, 1.0, special(true));
    assert!(vel(&app, shot).length() < 5.0);
    assert_eq!(health(&app, near), 20, "a hanging bullet hurts nobody");
    app.world_mut().despawn(near);

    wait_for_the_end_of_life(&mut app);
    let mut top: f32 = 0.0;
    for _ in 0..60 {
        step_app(&mut app, special(true));
        if is_there(&app, shot) {
            top = top.max(vel(&app, shot).x);
        }
    }
    assert!((150.0..=240.0).contains(&top), "{top}");
    // `damageInternal += 12 + damageInternal`.
    assert_eq!(health(&app, far), 20 - 14);
    assert!(!is_dead(&mut app));
}

#[test]
fn the_zone_is_a_square_and_goes_along() {
    let mut app = zone_app();
    open(&mut app);
    // 10 px before the hero and 7 px above his feet.
    let middle = Vec2::new(10.0, 7.0);
    let still = |app: &mut App, way: Vec2| spawn_bullet(app, middle + way, Vec2::ZERO);
    let inside = [Vec2::new(31.0, 31.0), Vec2::new(-31.0, 31.0)];
    let outside = [Vec2::new(33.0, 0.0), Vec2::new(0.0, 33.0)];
    let caught = inside.map(|way| still(&mut app, way));
    let free = outside.map(|way| still(&mut app, way));
    step_app(&mut app, special(true));
    let is_caught = |app: &App, shot: &Entity| app.world().get::<Returned>(*shot).is_some();
    assert!(caught.iter().all(|shot| is_caught(&app, shot)));
    assert!(!free.iter().any(|shot| is_caught(&app, shot)));

    let mut left = special(true);
    left.move_x = -1.0;
    step_app(&mut app, left);
    let feet = player_state(&mut app).0;
    let zone = buffs(&app).return_zones[0].at;
    assert_eq!(zone, feet + Vec2::new(-10.0, 7.0));
}

/// Tint, size, and cell of the rings that are there.
fn rings(app: &mut App) -> Vec<(LinearRgba, Vec2, Vec2)> {
    let world = app.world_mut();
    let mut rings = world.query::<(&AnimatedVfx, &Sprite)>();
    let rings = rings.iter(world).filter(|(vfx, _)| vfx.frames == 17);
    let look = |(_, sprite): (&AnimatedVfx, &Sprite)| {
        let cell = sprite.rect.unwrap().size();
        (sprite.color.to_linear(), sprite.custom_size.unwrap(), cell)
    };
    rings.map(look).collect()
}

#[test]
fn green_rings_turn_red_with_the_end_of_life() {
    // `puffRate` of 0.15 s, and cells of 80 px.
    let mut app = zone_app();
    open(&mut app);
    run_for(&mut app, 0.5, special(true));
    let green = rings(&mut app);
    assert!((4..=5).contains(&green.len()), "{}", green.len());
    for (color, size, cell) in green {
        assert!(color.green > 0.0 && color.red == 0.0);
        assert_eq!((size, cell), (Vec2::splat(80.0), Vec2::splat(80.0)));
    }
    wait_for_the_end_of_life(&mut app);
    run_for(&mut app, 0.3, special(true));
    let mut red = rings(&mut app);
    red.retain(|(color, ..)| color.red > 0.0 && color.green == 0.0);
    assert_eq!(red.len(), 2);
}

#[test]
fn a_missile_comes_back_as_one_of_the_hero() {
    let way = Vec2::new(-150.0, 0.0);
    for (missile, range) in [
        (EnemyRocket::new(way, 3.0), 30.0),
        (EnemyRocket::shell(way), 60.0),
    ] {
        let mut app = zone_app();
        for row in &mut app.world_mut().resource_mut::<TerrainGrid>().cells {
            *row.last_mut().unwrap() = 13;
        }
        open(&mut app);
        let at = player_state(&mut app).0 + Vec2::new(70.0, 10.0);
        let tf = Transform::from_translation(at.extend(Z_BULLET));
        let missile = app.world_mut().spawn((missile, Sprite::default(), tf)).id();
        run_for(&mut app, 1.0, special(true));
        assert!(vel(&app, missile).length() < 5.0);
        let mut blasts = vec![];
        for _ in 0..240 {
            step_app(&mut app, special(true));
            let world = app.world_mut();
            let mut own = world.resource_mut::<Messages<Explosion>>();
            blasts.extend(own.drain().map(|blast| blast.radius));
            let theirs = world.resource_mut::<Messages<EnemyExplosion>>();
            assert!(theirs.is_empty(), "it must not hurt the hero");
        }
        assert_eq!(blasts, [range]);
        assert!(!is_there(&app, missile) && !is_dead(&mut app));
    }
}

#[test]
fn a_seeking_missile_flies_on_and_turns_away() {
    // `RocketSeeking.ReverseProjectile` only moves its target: the missile
    // regains its speed on the old way.
    let mut app = zone_app();
    open(&mut app);
    let at = player_state(&mut app).0 + Vec2::new(60.0, 60.0);
    let tf = Transform::from_translation(at.extend(Z_BULLET));
    let missile = EnemyRocket::seeking(Vec2::new(-90.0, 0.0), 0.0);
    let missile = app.world_mut().spawn((missile, Sprite::default(), tf)).id();
    while app.world().get::<Returned>(missile).is_none() {
        let mut tf = app.world_mut().get_mut::<Transform>(missile).unwrap();
        tf.translation.y -= 1.0;
        step_app(&mut app, special(true));
    }
    run_for(&mut app, 0.8, special(true));
    assert!(vel(&app, missile).length() < 5.0);
    wait_for_the_end_of_life(&mut app);
    run_for(&mut app, 0.5, special(true));
    let on = vel(&app, missile);
    assert!(on.x < 0.0 && on.length() > 60.0, "{on}");
}

#[test]
fn fire_comes_back_too() {
    let mut app = zone_app();
    open(&mut app);
    let feet = player_state(&mut app).0;
    let mook = spawn_mook(&mut app, feet + Vec2::new(90.0, 0.0), 60);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    let (at, way) = (feet + Vec2::new(80.0, 10.0), Vec2::new(-170.0, 0.0));
    throw(
        &mut app.world_mut().commands(),
        None,
        FireKind::Ball,
        at,
        way,
    );
    app.world_mut().flush();
    run_for(&mut app, 1.0, special(true));
    let world = app.world_mut();
    assert_eq!(world.query::<&Fireball>().iter(world).count(), 0);
    let shot = world.query_filtered::<Entity, With<Returned>>();
    let shot = { shot }.single(app.world()).unwrap();
    assert!(vel(&app, shot).length() < 5.0);
    run_for(&mut app, 2.0, special(true));
    // 15 of `damageInternal` twice and 12 more, and the blast of 9.
    let hp = app.world().get::<MookExtra>(mook).unwrap().hp;
    assert_eq!(hp, 60 - 42 - 9);
    assert!(!is_dead(&mut app));
}

#[test]
fn the_zone_dies_with_its_hero() {
    let mut app = zone_app();
    open(&mut app);
    let shot = spawn_bullet(&mut app, Vec2::new(30.0, 10.0), Vec2::new(-240.0, 0.0));
    run_for(&mut app, 0.2, special(true));
    let world = app.world_mut();
    let mut lives_of = world.query::<&mut PlayerLife>();
    let mut life = lives_of.single_mut(world).unwrap();
    (life.dead, life.timer) = (true, 1.8);
    step_app(&mut app, special(true));
    assert_eq!(lives(&app), [0.0]);
    run_for(&mut app, 0.4, special(true));
    assert!(vel(&app, shot).x > 100.0, "nothing holds the bullet");
    assert_eq!(lives(&app).len(), 1);
    run_for(&mut app, 0.7, special(true));
    assert!(lives(&app).is_empty());
}
