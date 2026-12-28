//! Maggots of a burst boomer (`Worm`, `Maggot`, and `MaggotSmall`).

use super::hanging::hall;
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::level::load_mission_level;
use crate::maggots::{Maggot, crawl_maggots, spawn_maggots};
use crate::slime::SlimeSpill;

const FLOOR: f32 = 8.0;

/// Maggots `dx` px from the hero, some time after their birth.
fn nest(dx: f32, age: f32) -> App {
    let mut app = hall(0, None);
    app.add_systems(Update, crawl_maggots.after(update_player));
    let feet = player_state(&mut app).0 + Vec2::new(dx, 0.0);
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    spawn_maggots(&mut world.commands(), &sprites, feet, 1.0);
    world.flush();
    run_for(&mut app, age, PlayerInput::default());
    app
}

fn places(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut maggots = world.query_filtered::<&Transform, With<Maggot>>();
    let places = maggots.iter(world).map(|tf| tf.translation.truncate());
    places.collect()
}

fn walk_right() -> PlayerInput {
    PlayerInput {
        move_x: 1.0,
        ..Default::default()
    }
}

#[test]
fn maggots_fall_out_of_the_boomer_and_crawl() {
    let mut app = nest(200.0, 0.0);
    let born = places(&mut app);
    assert_eq!(born.len(), 16);
    assert!(born.iter().all(|at| at.y >= FLOOR + 20.0));
    run_for(&mut app, 2.0, PlayerInput::default());
    let landed = places(&mut app);
    assert!(
        landed.iter().all(|at| (at.y - FLOOR - 4.0).abs() < 1.0),
        "{landed:?}"
    );
    run_for(&mut app, 2.0, PlayerInput::default());
    let crawled = places(&mut app);
    let moved = |(a, b): (&Vec2, &Vec2)| a.x != b.x;
    assert!(landed.iter().zip(&crawled).all(moved));
}

/// `Map.GeLivingtUnit` within 48 px.
#[test]
fn maggots_run_away_from_the_hero() {
    let mut app = nest(30.0, 1.0);
    let hero = player_state(&mut app).0.x;
    let mean = |app: &mut App| {
        let ways: Vec<f32> = places(app).iter().map(|at| (at.x - hero).abs()).collect();
        ways.iter().sum::<f32>() / ways.len() as f32
    };
    let before = mean(&mut app);
    run_for(&mut app, 2.0, PlayerInput::default());
    assert!(mean(&mut app) > before + 3.0);
}

/// `Worm.Death`: not in the first four seconds, and never by who stands still.
/// `Worm.Gib` leaves slime.
#[test]
fn a_walking_hero_squashes_old_maggots() {
    for (age, input, dies) in [
        (1.0, walk_right(), false),
        (4.5, PlayerInput::default(), false),
        (4.5, walk_right(), true),
    ] {
        let mut app = nest(40.0, age);
        run_for(&mut app, 0.8, input);
        let left = places(&mut app).len();
        assert_eq!(left < 16, dies, "age {age}: {left} left");
        let world = app.world_mut();
        let slime = Vec::from_iter(world.query::<&SlimeSpill>().iter(world).copied());
        assert_eq!(slime, vec![SlimeSpill::new(6.0, 1); 16 - left]);
    }
}

/// The worm on the ground of `level_alienqueen` (`ThemeHolder.groundDecoration`).
#[test]
fn the_queen_has_a_worm_of_another_look() {
    let mut app = hall(0, None);
    app.add_systems(Update, crawl_maggots.after(update_player));
    let mut level = load_mission_level(&local_assets_dir(), 21);
    level.doodads.retain(|d| (d.dtype, d.variation) == (70, 10));
    let grid = TerrainGrid::from_level(&level);
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut Assets::default());
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites {
        worm: images.add(Image::default()),
        ..default()
    };
    let world = app.world_mut();
    spawn_doodads(&mut world.commands(), &sprites, &art, &grid, &level);
    world.flush();
    app.insert_resource(grid);
    let look = |app: &mut App| {
        let world = app.world_mut();
        let mut worms = world.query_filtered::<(&Transform, &Sprite), With<Maggot>>();
        let (tf, sprite) = worms.single(world).unwrap();
        (tf.translation.truncate(), sprite.image.clone())
    };
    let start = Vec2::new(127.0, 11.0) * TILE;
    assert_eq!(look(&mut app), (start, sprites.worm));
    run_for(&mut app, 1.0, PlayerInput::default());
    let landed = look(&mut app).0;
    // The ground is in the row 9.
    assert!((landed.y - 156.0).abs() < 1.0, "{landed}");
    run_for(&mut app, 4.0, PlayerInput::default());
    assert_ne!(look(&mut app).0.x, landed.x);
}
