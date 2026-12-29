//! Saw blades (`SawBlade`).

use super::hanging::{hall, set_trap};
use super::*;
use crate::doodads::{MookCorpse, MookExtra, update_enemy_bullets};
use crate::land_mine::LandMine;
use crate::level::Doodad;
use crate::player::bros::spawn_strike;
use crate::saw_blade::{SawBlade, SawHolder, run_saw_blades, strike_saw_blades};

const RIGHT: i32 = 2;
const LEFT: i32 = 3;

/// A hall with blades in these cells. The hero stands in the third column.
fn workshop(blades: &[(i32, i32, i32)]) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (run_saw_blades, update_enemy_bullets)
            .chain()
            .after(update_bullets),
    );
    let strikes = strike_saw_blades.after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, strikes.before(update_bullets));
    for &(x, y, variation) in blades {
        let trap = Doodad {
            x,
            y,
            dtype: 21,
            variation,
        };
        set_trap(&mut app, 3, trap);
    }
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// The place of the only blade, and whether it is loose.
fn blade(app: &mut App) -> Option<(Vec2, bool)> {
    let world = app.world_mut();
    let mut blades = world.query::<(&SawBlade, &Transform)>();
    let (blade, tf) = blades.iter(world).next()?;
    Some((tf.translation.truncate(), blade.is_loose()))
}

fn strike(app: &mut App, at: Vec2, damage: i32) {
    let commands = &mut app.world_mut().commands();
    let half = Vec2::splat(2.0);
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn stop(app: &mut App, mook: Entity) {
    let mut mook = app
        .world_mut()
        .get_mut::<crate::doodads::Mook>(mook)
        .unwrap();
    mook.stun = 60.0;
}

/// `Map.HitUnits`: 1 damage to the enemies and to the hero every 1/30 s.
#[test]
fn a_blade_cuts_whoever_touches_it() {
    let mut app = workshop(&[(7, 1, RIGHT)]);
    assert_eq!(count::<LandMine>(&mut app), 0);
    let near = spawn_mook(&mut app, Vec2::new(98.0, 8.0), 5);
    let far = spawn_mook(&mut app, Vec2::new(150.0, 8.0), 5);
    stop(&mut app, near);
    stop(&mut app, far);
    wait(&mut app, 0.05);
    let hp = app.world().get::<MookExtra>(near).unwrap().hp;
    assert!((1..5).contains(&hp), "{hp}");
    wait(&mut app, 0.3);
    assert!(app.world().get_entity(near).is_err());
    assert_eq!(app.world().get::<MookExtra>(far).unwrap().hp, 5);
    assert!(!hero_is_dead(&mut app));

    let run = PlayerInput {
        move_x: 1.0,
        ..Default::default()
    };
    run_for(&mut app, 1.0, run);
    assert!(hero_is_dead(&mut app));
}

/// A body has no rest under a blade.
#[test]
fn a_blade_tears_a_body_apart() {
    let mut app = workshop(&[(7, 1, RIGHT)]);
    let mook = spawn_mook(&mut app, Vec2::new(108.0, 8.0), 1);
    stop(&mut app, mook);
    wait(&mut app, 0.1);
    let world = app.world_mut();
    let hp = world.query::<&MookCorpse>().single(world).unwrap().hp;
    wait(&mut app, 0.1);
    let world = app.world_mut();
    let bodies = world.query::<&MookCorpse>().iter(world).next();
    assert!(bodies.is_none_or(|body| body.hp < hp));
}

/// `Damage` and `Detach`: only below zero, and it runs in the way of its turn.
#[test]
fn a_shot_blade_comes_loose_and_rolls_away() {
    for (variation, side) in [(RIGHT, 1.0), (LEFT, -1.0)] {
        let mut app = workshop(&[(10, 4, variation)]);
        let start = Vec2::new(160.0, 64.0);
        strike(&mut app, start, 5);
        wait(&mut app, 0.1);
        assert_eq!(blade(&mut app), Some((start, false)));
        strike(&mut app, start, 1);
        wait(&mut app, 0.7);
        let (at, loose) = blade(&mut app).unwrap();
        assert!(loose);
        assert!((at.x - start.x) * side > 5.0, "{at}");
        assert!(at.y < 60.0 && at.y > 16.0, "{at}");
        // The holder stays.
        assert_eq!(count::<SawHolder>(&mut app), 1);
    }
}

/// `invulnerabilityTime` and `health = 3`.
#[test]
fn a_loose_blade_breaks_after_a_second_blow() {
    let mut app = workshop(&[(10, 4, RIGHT)]);
    strike(&mut app, Vec2::new(160.0, 64.0), 6);
    wait(&mut app, 0.1);
    let (at, _) = blade(&mut app).unwrap();
    strike(&mut app, at, 50);
    wait(&mut app, 0.25);
    let (at, _) = blade(&mut app).unwrap();
    strike(&mut app, at, 4);
    wait(&mut app, 0.05);
    assert_eq!(blade(&mut app), None);
}

/// `terrainHitsLeft`.
#[test]
fn a_loose_blade_digs_up_to_four_blocks() {
    let mut app = workshop(&[(5, 2, RIGHT)]);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for col in 9..19 {
        (grid.cells[1][col], grid.cells[2][col]) = (1, 1);
    }
    app.insert_resource(TerrainHealth::from_grid(
        app.world().resource::<TerrainGrid>(),
    ));
    strike(&mut app, Vec2::new(80.0, 32.0), 6);
    wait(&mut app, 3.0);
    assert_eq!(blade(&mut app), None);
    let grid = app.world().resource::<TerrainGrid>();
    let dug = (9..19).filter(|&col| !grid.is_solid(col, 1)).count();
    assert!((3..=5).contains(&dug), "{dug}");
    // It leaves the floor alone.
    assert!((0..19).all(|col| grid.is_solid(col, 0)));
}

/// `MapController.DamageGround` strikes the other blades too.
#[test]
fn a_loose_blade_sets_off_the_next_one() {
    let mut app = workshop(&[(5, 2, RIGHT), (9, 2, RIGHT)]);
    let held = |app: &mut App| {
        let world = app.world_mut();
        let mut blades = world.query::<&SawBlade>();
        blades.iter(world).filter(|saw| !saw.is_loose()).count()
    };
    assert_eq!(held(&mut app), 2);
    strike(&mut app, Vec2::new(80.0, 32.0), 6);
    wait(&mut app, 0.1);
    assert_eq!(held(&mut app), 1);
    wait(&mut app, 0.8);
    assert_eq!(held(&mut app), 0);
}

/// `attatchToTerrain` is on in `SawBladeReversed` alone.
#[test]
fn only_the_left_blade_falls_with_its_block() {
    for (variation, left) in [(RIGHT, 1), (LEFT, 0)] {
        let mut app = workshop(&[(10, 2, variation)]);
        wait(&mut app, 0.1);
        app.world_mut().resource_mut::<TerrainGrid>().cells[0][10] = 0;
        wait(&mut app, 0.1);
        assert_eq!(count::<SawBlade>(&mut app), left);
        assert_eq!(count::<SawHolder>(&mut app), left);
    }
}
