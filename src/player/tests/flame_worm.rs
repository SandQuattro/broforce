//! The flaming worms that Satan calls (`AlienGiantSandWorm`, `Hell BoneWorm`).

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{DoodadSprites, MookKind, spawn_mook_with_vel, update_enemy_bullets};
use crate::flame_worm::{FlameWorm, call_worm, leap_flame_worms};
use crate::level::Doodad;

const FLOOR: f32 = 8.0;
const HERO: f32 = 48.0;

fn arena() -> App {
    let mut app = hall(0, None);
    let worms = (leap_flame_worms, update_enemy_bullets).chain();
    app.add_systems(Update, worms.after(update_bullets));
    app
}

/// `SatanMiniboss.CallWorm`: a worm that falls to the right and lands at `x`.
fn call(app: &mut App, x: f32) {
    let at = Vec2::new(x - 168.0, FLOOR + 128.0);
    let commands = &mut app.world_mut().commands();
    call_worm(commands, &DoodadSprites::default(), at, 1.0, 0);
    app.world_mut().flush();
}

fn worms(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&FlameWorm>().iter(world).count()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// `RunDamageTerrain`: a sphere of 16 px, 40 points ahead of the head, breaks
/// the blocks in its way.
#[test]
fn a_called_worm_breaks_the_ground_beside_the_hero_and_vanishes() {
    let mut app = arena();
    call(&mut app, 168.0);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert!(app.world().resource::<TerrainGrid>().is_solid(10, 0));
    run_for(&mut app, 0.7, PlayerInput::default());
    let grid = app.world().resource::<TerrainGrid>();
    let holes: Vec<i32> = (0..20).filter(|&col| !grid.is_solid(col, 0)).collect();
    assert_eq!(holes, [9, 10, 11, 12]);
    assert_eq!(worms(&mut app), 1);
    run_for(&mut app, 3.0, PlayerInput::default());
    assert_eq!(worms(&mut app), 0);
    assert!(!is_dead(&mut app));
}

/// `Map.HitUnits` with 20 damage.
#[test]
fn a_falling_worm_crushes_whoever_is_in_its_way() {
    let mut app = arena();
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let (feet, kind) = (Vec2::new(HERO, FLOOR), MookKind::Regular);
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, false);
    world.flush();
    call(&mut app, HERO);
    run_for(&mut app, 0.85, PlayerInput::default());
    // Not by a fall into the hole.
    assert!(is_dead(&mut app));
    assert!(player_state(&mut app).0.y > 0.0);
    assert!(app.world().get_entity(mook).is_err());
}

/// The pieces lie on the layer `LargeObjects`, a part of `Map.groundLayer`.
#[test]
fn a_worm_stops_shots_unharmed() {
    let mut app = arena();
    call(&mut app, HERO + 72.0);
    run_for(&mut app, 0.8, PlayerInput::default());
    let mut fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    };
    let mut farthest = 0.0_f32;
    for _ in 0..12 {
        step_app(&mut app, fire);
        fire.fire_just_pressed = false;
        let world = app.world_mut();
        let mut shots = world.query_filtered::<&Transform, With<Bullet>>();
        farthest = shots
            .iter(world)
            .map(|tf| tf.translation.x)
            .fold(farthest, f32::max);
    }
    assert!((80.0..HERO + 72.0).contains(&farthest), "{farthest}");
    assert_eq!(worms(&mut app), 1);
}

/// The four of `level_beefysatan` only wait for the call.
#[test]
fn the_worms_of_a_level_wait_for_the_call() {
    let mut app = arena();
    let doodad = Doodad {
        x: 12,
        y: 6,
        dtype: 74,
        variation: 7,
    };
    furnish(&mut app, 4, doodad);
    assert_eq!(worms(&mut app), 0);
}
