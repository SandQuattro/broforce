//! Barrels, propane tanks and crates that a hero pushes (`FallingBlock.Push`).

use super::*;
use crate::doodads::{
    PropaneRocket, update_falling_blocks, update_lit_barrels, update_propane_rockets,
    update_rolling_barrels,
};
use crate::terrain::{
    BarrelPushState, CellDamageResult, FallingBlock, RollingBarrel, TerrainDirty, TerrainHealth,
    WideCrate, damage_terrain_cell,
};

const EARTH: u8 = 1;
const STEEL: u8 = 13;
const BARREL: u8 = 16;
const TANK: u8 = 17;
const CRATE: u8 = 18;
/// The row that the hero and the block stand in.
const ROW: usize = 5;
/// Column of the block, right of the hero.
const COL: usize = 4;

/// A shelf up to column `edge` over a floor in row 0, with `raw` on it and a
/// hero who stands `step` cells higher to the left of it.
pub(super) fn shelf(raw: u8, edge: usize, step: usize, build: impl Fn(&mut TerrainGrid)) -> App {
    let mut grid = TerrainGrid {
        width: 40,
        height: 14,
        cells: vec![vec![0; 40]; 14],
        back: vec![vec![0; 40]; 14],
        ..default()
    };
    grid.cells[0].fill(EARTH);
    grid.cells[ROW - 1][..=edge].fill(EARTH);
    for row in &mut grid.cells[ROW..ROW + step] {
        row[..COL].fill(EARTH);
    }
    grid.cells[ROW][COL] = raw;
    build(&mut grid);
    let health = TerrainHealth::from_grid(&grid);
    let feet = (ROW + step) as f32 * TILE - 8.0;
    let mut app = app_with_grid(grid, Vec2::new((COL - 1) as f32 * TILE, feet));
    app.add_message::<Explosion>();
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(BarrelPushState::default());
    app.add_systems(
        Update,
        (
            update_rolling_barrels,
            update_lit_barrels,
            update_propane_rockets,
            update_falling_blocks,
        )
            .chain()
            .after(update_player),
    );
    app
}

pub(super) fn count<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&T>().iter(world).count()
}

fn explosions(app: &App) -> usize {
    app.world().resource::<Messages<Explosion>>().len()
}

pub(super) fn grid(app: &App) -> &TerrainGrid {
    app.world().resource::<TerrainGrid>()
}

/// Pushes to the right until `done`, and returns the frames it took.
pub(super) fn push_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) -> usize {
    run_until(app, hold(false, false, false, true), what, done)
}

pub(super) fn wait_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) -> usize {
    run_until(app, PlayerInput::default(), what, done)
}

fn run_until(
    app: &mut App,
    input: PlayerInput,
    what: &str,
    done: impl Fn(&mut App) -> bool,
) -> usize {
    for frame in 0..240 {
        if done(app) {
            return frame;
        }
        step_app(app, input);
    }
    panic!("never: {what}");
}

pub(super) fn rolled_to(col: usize, raw: u8) -> impl Fn(&mut App) -> bool {
    move |app| grid(app).raw(col as i32, ROW as i32) == raw
}

fn rocket(app: &mut App) -> Option<Vec2> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&Transform, With<PropaneRocket>>();
    q.iter(world).next().map(|tf| tf.translation.truncate())
}

/// A tank that lies on its side in `COL + 1` and `COL + 2`, burning.
fn lying_tank(build: impl Fn(&mut TerrainGrid)) -> App {
    let mut app = shelf(TANK, 30, 0, build);
    push_until(&mut app, "the tank lies", rolled_to(COL + 1, TANK));
    app
}

#[test]
fn a_tank_is_pushed_by_either_half() {
    for step in [0, 1] {
        let mut app = shelf(TANK, 30, step, |_| {});
        push_until(&mut app, "the tank rolls", |app| {
            count::<RollingBarrel>(app) == 1
        });
        assert_eq!(grid(&app).raw(COL as i32, ROW as i32), 0, "step {step}");
    }
}

#[test]
fn a_rolled_tank_lies_on_its_side() {
    let mut app = lying_tank(|_| {});
    let (col, row) = (COL as i32, ROW as i32);
    let solid = |x: i32, y: i32| grid(&app).is_solid(x, y);
    assert!(solid(col + 1, row) && solid(col + 2, row));
    assert!(!solid(col + 1, row + 1));
    // Both cells are the same block.
    let hit = app
        .world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, COL + 2, ROW, 1)
        });
    assert_eq!(hit, CellDamageResult::IgnitedBarrel);
}

#[test]
fn a_tank_with_its_far_end_on_the_ground_does_not_fall() {
    // A hole of one cell right behind the tank.
    let mut app = shelf(TANK, 30, 0, |grid| grid.cells[ROW - 1][COL + 1] = 0);
    push_until(&mut app, "the tank lies", rolled_to(COL + 1, TANK));
}

#[test]
fn a_lying_tank_flies_along_its_axis_through_the_blocks_and_explodes_in_time() {
    let wall = COL + 6;
    let mut app = lying_tank(|grid| {
        for row in &mut grid.cells[ROW..ROW + 3] {
            row[wall] = EARTH;
        }
    });
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    let start = rocket(&mut app).unwrap();
    for _ in 0..70 {
        step_app(&mut app, PlayerInput::default());
    }
    let end = rocket(&mut app).unwrap();
    assert!((end.y - start.y).abs() < 0.1, "{start} {end}");
    // 40 px/s and 300 px/s^2, held back a little by the wall.
    assert!((190.0..260.0).contains(&(end.x - start.x)), "{start} {end}");
    let holes: Vec<_> = (ROW..ROW + 3)
        .map(|row| grid(&app).raw(wall as i32, row as i32))
        .collect();
    assert_eq!(holes, [0, EARTH, EARTH]);
    assert_eq!(explosions(&app), 0);
    let left = wait_until(&mut app, "the explosion", |app| explosions(app) > 0);
    assert!((3..=6).contains(&left), "{left}");
}

#[test]
fn a_tank_explodes_at_steel() {
    let mut app = lying_tank(|grid| grid.cells[ROW][COL + 5] = STEEL);
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    let frames = wait_until(&mut app, "the explosion", |app| explosions(app) > 0);
    assert!(frames < 40, "{frames}");
}

#[test]
fn a_standing_tank_flies_up_through_the_ceiling() {
    let ceiling = ROW + 4;
    let mut app = shelf(TANK, 30, 0, |grid| grid.cells[ceiling].fill(EARTH));
    app.world_mut()
        .resource_mut::<TerrainGrid>()
        .lit_barrels
        .insert((COL, ROW), 0.05);
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    wait_until(&mut app, "the hole", |app| {
        grid(app).raw(COL as i32, ceiling as i32) == 0
    });
    assert_eq!(explosions(&app), 0);
    assert!(rocket(&mut app).is_some());
}

#[test]
fn a_barrel_keeps_its_turn_after_every_roll() {
    let mut app = shelf(BARREL, 30, 0, |_| {});
    for turns in 1..=3 {
        let col = COL + turns;
        push_until(&mut app, "the next cell", rolled_to(col, BARREL));
        assert_eq!(grid(&app).rolled[&(col, ROW)].turns, -(turns as i32));
    }
}

#[test]
fn a_crate_rolls_and_breaks_below_the_edge() {
    let mut app = shelf(CRATE, COL + 1, 0, |_| {});
    push_until(&mut app, "the crate rolls", rolled_to(COL + 1, CRATE));
    push_until(&mut app, "the crate falls", |app| {
        count::<FallingBlock>(app) == 1
    });
    wait_until(&mut app, "the crate breaks", |app| {
        count::<FallingBlock>(app) == 0
    });
    let left: Vec<_> = (0..40)
        .filter(|&col| (1..14).any(|row| grid(&app).raw(col, row) == CRATE))
        .collect();
    assert_eq!(left, []);
    assert_eq!(explosions(&app), 0);
}

#[test]
fn a_crate_shot_while_it_rolls_does_not_explode() {
    let mut app = shelf(CRATE, 30, 0, |_| {});
    push_until(&mut app, "the crate rolls", |app| {
        count::<RollingBarrel>(app) == 1
    });
    let at = Vec2::new(COL as f32, ROW as f32) * TILE;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::ZERO,
            life: 1.0,
            anim_time: 0.0,
            def: crate::assets::bro_defs::BROS[0].projectile,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Transform::from_xyz(at.x, at.y, 0.0),
    ));
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
    assert_eq!(explosions(&app), 0);
}

/// `BoulderBlock.Push`.
#[test]
fn a_wide_crate_cannot_be_pushed() {
    let mut app = shelf(0, 30, 0, |grid| {
        let (doodad, look, col, row) = (0, 1, COL, ROW);
        assert!(grid.stand_crate(WideCrate {
            doodad,
            look,
            col,
            row
        }));
    });
    for _ in 0..60 {
        step_app(&mut app, hold(false, false, false, true));
    }
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
    assert_eq!(grid(&app).raw(COL as i32, ROW as i32), CRATE);
}

/// `MapData.propaneTankSpawnProbability` and `oilBarrelSpawnProbability`.
#[test]
fn a_level_sets_the_odds_of_tanks_and_oil() {
    let root = crate::assets::local_assets_dir();
    let mut without_tanks = 0;
    for (i, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&root, i);
        let grid = TerrainGrid::from_level(&level);
        let tanks = |cells: &Vec<Vec<u8>>| cells.iter().flatten().filter(|&&c| c == TANK).count();
        let rolled = tanks(&grid.cells) - tanks(&level.raw_terrain);
        if level.meta.propane_prob == 0.0 {
            without_tanks += 1;
            assert_eq!(rolled, 0, "{}", mission.id);
        }
        if level.meta.oil_barrel_prob == 0.0 {
            let oil = crate::terrain::barrel_variants_from_cells(
                level.width,
                level.height,
                &level.raw_terrain,
                &level.meta,
            );
            assert!(oil.iter().flatten().all(|&v| v != 1), "{}", mission.id);
        }
    }
    assert!(without_tanks > 5, "{without_tanks}");
}
