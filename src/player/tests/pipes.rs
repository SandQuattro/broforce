//! Pipes that blow up (`PipeBlock`).

use super::barrels::{count, grid, wait_until};
use super::beefy_satan::place_hero;
use super::hanging::hall;
use super::*;
use crate::doodads::{FirePatch, Mook, update_enemy_bullets, update_lit_barrels};
use crate::terrain::{CellDamageResult, TerrainHealth, damage_terrain_cell, update_block_collapse};

const EARTH: u8 = 1;
const BRIDGE: u8 = 4;
const PIPE: u8 = 28;
const CITY_BRICK: u8 = 59;
/// A broken pipe in the back wall.
const BROKEN_PIPE: u8 = 0x80 | PIPE;
/// The first pipe, far from the hero in column 3.
const COL: usize = 10;

/// A hall with blocks in some cells.
pub(super) fn works(cells: &[(usize, usize, u8)]) -> App {
    let mut app = hall(0, None);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for &(x, y, raw) in cells {
        grid.cells[y][x] = raw;
    }
    let health = TerrainHealth::from_grid(&grid);
    app.insert_resource(health);
    app.add_systems(
        Update,
        (
            (update_lit_barrels, update_block_collapse)
                .chain()
                .before(update_barrel_explosions),
            update_enemy_bullets.after(update_bullets),
        ),
    );
    app
}

pub(super) fn hit(app: &mut App, (x, y): (usize, usize), damage: i32) -> CellDamageResult {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, x, y, damage)
        })
}

fn block(app: &App, x: usize, y: usize) -> u8 {
    grid(app).cells[y][x]
}

/// Seconds until the pipe in the column is gone.
fn blows_up_in(app: &mut App, col: usize) -> f32 {
    let frames = wait_until(app, "it explodes", |app| block(app, col, 1) != PIPE);
    frames as f32 / 60.0
}

/// `health` 3 and `explodeDelayTime` 0.11.
#[test]
fn a_pipe_explodes_a_moment_after_it_breaks() {
    let mut app = works(&[(COL, 1, PIPE)]);
    hit(&mut app, (COL, 1), 2);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(block(&app, COL, 1), PIPE);
    hit(&mut app, (COL, 1), 1);
    let time = blows_up_in(&mut app, COL);
    assert!((time - 0.11).abs() <= 0.02, "{time}");
    assert_eq!(grid(&app).back[1][COL], BROKEN_PIPE);
}

#[test]
fn the_next_blow_sets_a_broken_pipe_off() {
    let mut app = works(&[(COL, 1, PIPE)]);
    hit(&mut app, (COL, 1), 3);
    hit(&mut app, (COL, 1), 1);
    assert!(blows_up_in(&mut app, COL) <= 0.02);
}

#[test]
fn the_blasts_run_along_a_pipe() {
    let cells: Vec<_> = (COL..COL + 5).map(|x| (x, 1, PIPE)).collect();
    let mut app = works(&cells);
    hit(&mut app, (COL, 1), 3);
    for col in COL..COL + 5 {
        let time = blows_up_in(&mut app, col);
        assert!((0.09..=0.17).contains(&time), "{col}: {time}");
    }
}

/// `DamageGround` of 5 in the range of 20: the circle of half of it.
#[test]
fn the_blast_of_a_pipe_digs_only_beside_it() {
    let mut app = works(&[
        (COL, 1, PIPE),
        (COL - 1, 1, EARTH),
        (COL - 2, 1, EARTH),
        (COL + 1, 1, CITY_BRICK),
        (COL + 1, 2, EARTH),
    ]);
    hit(&mut app, (COL, 1), 3);
    blows_up_in(&mut app, COL);
    run_for(&mut app, 0.05, PlayerInput::default());
    assert_eq!(block(&app, COL - 1, 1), 0, "it has 5 health");
    assert_eq!(block(&app, COL - 2, 1), EARTH);
    assert_eq!(block(&app, COL + 1, 1), CITY_BRICK, "it has 8");
    assert_eq!(app.world().resource::<TerrainHealth>().hp[1][COL + 1], 3);
    assert_eq!(block(&app, COL + 1, 2), EARTH, "it is on the diagonal");
}

/// `ExplodeUnits` with 13 damage within 30, and `BurnUnitsAround`.
#[test]
fn the_blast_of_a_pipe_kills_the_enemies_near_it() {
    let x = COL as f32 * TILE;
    let mut app = works(&[(COL, 1, PIPE)]);
    let mut enemy = |dx: f32, hp| {
        let mook = spawn_mook(&mut app, Vec2::new(x + dx, 8.0), hp);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        mook
    };
    let [near, strong, far] = [enemy(-26.0, 13), enemy(26.0, 14), enemy(60.0, 1)];
    hit(&mut app, (COL, 1), 3);
    blows_up_in(&mut app, COL);
    run_for(&mut app, 0.05, PlayerInput::default());
    let lives = |mook| app.world().get::<Mook>(mook).is_some_and(|m| m.alive);
    assert_eq!([near, strong, far].map(lives), [false, true, true]);
    assert_eq!(count::<FirePatch>(&mut app), 1);
}

#[test]
fn the_blast_of_a_pipe_kills_the_hero_beside_it() {
    for (dx, dies) in [(-15.0, true), (-27.0, false)] {
        let mut app = works(&[(COL, 1, PIPE)]);
        place_hero(&mut app, Vec2::new(COL as f32 * TILE + dx, 8.0));
        hit(&mut app, (COL, 1), 3);
        blows_up_in(&mut app, COL);
        run_for(&mut app, 0.05, PlayerInput::default());
        let world = app.world_mut();
        let life = world.query::<&PlayerLife>().single(world).unwrap();
        assert_eq!(life.dead, dies, "{dx}");
    }
}

/// `Collapse` with a chance below 1 does nothing.
#[test]
fn a_pipe_does_not_fall_with_the_ground_below_it() {
    for below in [EARTH, BRIDGE] {
        let mut app = works(&[(COL, 1, below), (COL, 2, PIPE), (COL, 3, PIPE)]);
        hit(&mut app, (COL, 1), 5);
        run_for(&mut app, 1.0, PlayerInput::default());
        assert_eq!(block(&app, COL, 1), 0);
        let pipes = [block(&app, COL, 2), block(&app, COL, 3)];
        assert_eq!(pipes, [PIPE; 2], "{below}");
    }
}
