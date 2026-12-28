//! Loose sandbags (`SandbagBlock`).

use super::barrels::{count, grid, wait_until};
use super::beefy_satan::place_hero;
use super::pipes::{hit, works};
use super::*;
use crate::doodads::{Mook, update_falling_blocks};
use crate::level::load_mission_level;
use crate::terrain::{FallingBlock, TerrainHealth, blast_ground};

const EARTH: u8 = 1;
const SANDBAG: u8 = 83;
/// The heap, far from the hero in column 3.
const COL: usize = 10;
const X: f32 = COL as f32 * TILE;
/// The city among the missions.
const CITY: usize = 12;

fn heap(cells: &[(usize, usize, u8)]) -> App {
    let mut app = works(cells);
    let fall = update_falling_blocks
        .after(crate::terrain::update_block_collapse)
        .before(update_barrel_explosions);
    app.add_systems(Update, fall);
    app
}

fn column(app: &App) -> [u8; 4] {
    [1, 2, 3, 4].map(|y| grid(app).cells[y][COL])
}

/// `SandbagBlock.Damage` and `collapseHealthPoint` -1 below the 4 of health.
#[test]
fn only_every_second_shot_hurts_a_sandbag() {
    for damage in [1, 3] {
        let mut app = heap(&[(COL, 1, SANDBAG)]);
        for _ in 0..9 {
            hit(&mut app, (COL, 1), damage);
            run_for(&mut app, 0.05, PlayerInput::default());
        }
        assert_eq!(column(&app)[0], SANDBAG, "{damage}");
        hit(&mut app, (COL, 1), damage);
        run_for(&mut app, 0.05, PlayerInput::default());
        assert_eq!(column(&app)[0], 0, "{damage}");
    }
}

#[test]
fn a_blast_hurts_a_sandbag_at_once() {
    for (damage, left) in [(4, SANDBAG), (5, 0)] {
        let mut app = heap(&[(COL, 1, SANDBAG)]);
        app.world_mut()
            .resource_scope(|world, mut health: Mut<TerrainHealth>| {
                let mut grid = world.resource_mut::<TerrainGrid>();
                blast_ground(&mut grid, &mut health, Vec2::new(X, TILE), 8.0, damage);
            });
        run_for(&mut app, 0.05, PlayerInput::default());
        assert_eq!(column(&app)[0], left, "{damage}");
    }
}

/// `StartFalling` and `Land`: it stays whole.
#[test]
fn sandbags_fall_when_their_ground_is_gone() {
    let cells = [EARTH, EARTH, SANDBAG, SANDBAG];
    let cells: Vec<_> = (1..).zip(cells).map(|(y, raw)| (COL, y, raw)).collect();
    let mut app = heap(&cells);
    hit(&mut app, (COL, 2), 9);
    hit(&mut app, (COL, 1), 9);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert_eq!(column(&app), [0, 0, SANDBAG, SANDBAG], "they shake");
    wait_until(&mut app, "they lie on the floor", |app| {
        column(app) == [SANDBAG, SANDBAG, 0, 0]
    });
    assert_eq!(count::<FallingBlock>(&mut app), 0);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(column(&app), [SANDBAG, SANDBAG, 0, 0]);
}

/// `Disturb`.
#[test]
fn a_sandbag_that_hangs_in_the_air_falls_when_it_is_shot() {
    let mut app = heap(&[(COL, 3, SANDBAG)]);
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(column(&app), [0, 0, SANDBAG, 0]);
    hit(&mut app, (COL, 3), 1);
    wait_until(&mut app, "it lands", |app| column(app)[0] == SANDBAG);
}

/// `HitUnits` with 20 damage.
#[test]
fn a_falling_sandbag_crushes_whoever_is_below() {
    let mut app = heap(&[(COL, 5, SANDBAG), (COL, 4, EARTH)]);
    let below = Vec2::new(X, 8.0);
    let mook = spawn_mook(&mut app, below, 15);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    hit(&mut app, (COL, 4), 9);
    wait_until(&mut app, "it lands", |app| column(app)[0] == SANDBAG);
    assert!(app.world().get::<Mook>(mook).is_none());

    let mut app = heap(&[(COL, 5, SANDBAG), (COL, 4, EARTH)]);
    place_hero(&mut app, below);
    hit(&mut app, (COL, 4), 9);
    run_for(&mut app, 1.5, PlayerInput::default());
    let world = app.world_mut();
    assert!(world.query::<&PlayerLife>().single(world).unwrap().dead);
}

/// `Map.PlaceGround`: the top of a heap has a picture of its own, and every
/// second column too.
#[test]
fn a_sandbag_keeps_its_picture() {
    let level = load_mission_level(&crate::assets::local_assets_dir(), CITY);
    let grid = TerrainGrid::from_level(&level);
    let looks = [
        (125, 12, 2),
        (125, 13, 3),
        (126, 12, 1),
        (152, 15, 1),
        (153, 15, 3),
    ];
    for (x, y, look) in looks {
        assert_eq!(grid.cells[y][x], SANDBAG);
        assert_eq!(grid.rolled[&(x, y)].variant, look, "{x}, {y}");
    }

    let mut app = heap(&[(COL, 2, SANDBAG), (COL, 1, EARTH)]);
    let look = crate::terrain::Rolled {
        variant: 3,
        turns: 0,
    };
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.rolled.insert((COL, 2), look);
    hit(&mut app, (COL, 1), 9);
    wait_until(&mut app, "it lands", |app| column(app)[0] == SANDBAG);
    let rolled = &app.world().resource::<TerrainGrid>().rolled;
    assert_eq!(rolled[&(COL, 1)], look);
}
