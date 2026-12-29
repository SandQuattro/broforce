//! The balls of fire (`FireBall` and `FireballBombardment`).

use super::hanging::hall;
use super::*;
use crate::doodads::update_enemy_bullets;
use crate::fireballs::{FallCross, FallLine, FireKind, Fireball, fly_fireballs, mark_falls, throw};

const FLOOR: f32 = 8.0;
const DOWN: Vec2 = Vec2::new(0.0, -170.0);

/// A hall with a ball. The hero stands at 48.
fn thrown(kind: FireKind, at: Vec2, vel: Vec2) -> App {
    let mut app = hall(0, None);
    let fly = (fly_fireballs, mark_falls, update_enemy_bullets)
        .chain()
        .after(update_bullets);
    app.add_systems(Update, fly);
    throw(&mut app.world_mut().commands(), None, kind, at, vel);
    app.world_mut().flush();
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn count<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&T>().iter(world).count()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn is_solid(app: &App, col: i32) -> bool {
    app.world().resource::<TerrainGrid>().is_solid(col, 0)
}

/// `explodeAtDeath` with an `explosionRange` of 32.
#[test]
fn a_ball_of_satan_blows_up_at_the_ground() {
    let mut app = thrown(FireKind::Ball, Vec2::new(78.0, 40.0), DOWN);
    wait(&mut app, 0.1);
    assert_eq!(count::<Fireball>(&mut app), 1);
    assert!(is_solid(&app, 5) && !is_dead(&mut app));
    wait(&mut app, 0.3);
    assert_eq!(count::<Fireball>(&mut app), 0);
    // `DamageGround` reaches 16 px.
    assert!(!is_solid(&app, 5) && is_solid(&app, 7));
    assert!(is_dead(&mut app));
}

#[test]
fn a_flame_only_licks_the_ground_and_burns_whom_it_meets() {
    let mut app = thrown(FireKind::Flame, Vec2::new(80.0, 40.0), DOWN);
    wait(&mut app, 0.4);
    assert_eq!(count::<Fireball>(&mut app), 0);
    assert!(is_solid(&app, 5) && !is_dead(&mut app));

    let mut app = thrown(FireKind::Flame, Vec2::new(100.0, 20.0), -300.0 * Vec2::X);
    wait(&mut app, 0.2);
    assert!(is_dead(&mut app));
}

/// `FireballBombardment.RunLine`: 660 px/s.
#[test]
fn a_line_and_a_cross_show_where_a_ball_will_fall() {
    let at = Vec2::new(160.0, FLOOR + 400.0);
    let mut app = thrown(FireKind::Bombardment, at, Vec2::new(0.0, -400.0));
    wait(&mut app, 0.5);
    let marks = |app: &mut App| (count::<FallLine>(app), count::<FallCross>(app));
    assert_eq!(marks(&mut app), (1, 0));
    wait(&mut app, 0.2);
    assert_eq!(marks(&mut app), (1, 1));
    let world = app.world_mut();
    let mut crosses = world.query_filtered::<&Transform, With<FallCross>>();
    let cross = crosses.single(world).unwrap().translation;
    assert!((cross.truncate() - Vec2::new(160.0, FLOOR)).length() < 3.0);
    // The ball comes down, and the cross goes away in 9 frames.
    wait(&mut app, 0.4);
    assert_eq!(count::<Fireball>(&mut app), 0);
    assert_eq!(marks(&mut app), (0, 1));
    assert!(!is_solid(&app, 10));
    wait(&mut app, 0.4);
    assert_eq!(marks(&mut app), (0, 0));
}
