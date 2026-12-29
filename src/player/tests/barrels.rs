//! Barrels, propane tanks and crates that a hero pushes (`FallingBlock.Push`).

use super::alien_flesh::hero_damage;
use super::beefy_satan::place_hero;
use super::climbers::feet;
use super::*;
use crate::acid::{Acid, splash_heroes};
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{
    BarrelWarning, EnemyBullet, MookCorpse, MookExtra, MookKind, PropaneRocket, ThrownMook,
    burn_units, flash_lit_barrels, push_off_tanks, update_enemy_bullets, update_falling_blocks,
    update_lit_barrels, update_propane_rockets, update_rolling_barrels,
};
use crate::slime::SlimeSpill;
use crate::terrain::{
    BarrelPushState, CellDamageResult, FallingBlock, Rolled, RollingBarrel, TerrainDirty,
    TerrainHealth, WideCrate, damage_terrain_cell, quarter_turns,
};
use crate::vehicles::{Roofs, ride_roofs};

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
            push_off_tanks,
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

/// A standing tank that is about to take off, below a ceiling of earth in this row.
fn launch_pad(ceiling: usize) -> App {
    let mut app = shelf(TANK, 30, 0, |grid| grid.cells[ceiling].fill(EARTH));
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<EnemyExplosion>();
    app.add_systems(Update, ride_roofs.after(update_player));
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.lit_barrels.insert((COL, ROW), 0.05);
    app
}

const ON_TANK: Vec2 = Vec2::new(COL as f32 * TILE, (ROW + 2) as f32 * TILE - 8.0);

fn lives(app: &App, mook: Entity) -> bool {
    app.world().get_entity(mook).is_ok()
}

/// `PropaneBlock` is solid ground in flight, too, and `Map.CrushUnitsAgainstWallsVertical`
/// begins as far below the ceiling as the unit is tall.
#[test]
fn a_flying_tank_carries_and_crushes_those_on_it() {
    let ceiling = ROW + 7;
    let mut app = launch_pad(ceiling);
    let at_the_edge = ON_TANK + Vec2::new(7.0, 0.0);
    let rider = spawn_mook(&mut app, at_the_edge, 3);
    let beside = spawn_mook(&mut app, ON_TANK - Vec2::new(1.5 * TILE, 0.0), 3);
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    wait_until(&mut app, "he is crushed", |app| {
        let top = rocket(app).expect("the tank flies").y + 24.0;
        if lives(app, rider) {
            let feet = feet(app, rider);
            // He is a frame late.
            assert!((-0.1..5.0).contains(&(top - feet.y)), "{top} {feet}");
            assert_eq!(feet.x, at_the_edge.x);
        }
        !lives(app, rider)
    });
    let top = rocket(&mut app).unwrap().y + 24.0;
    let room = ceiling as f32 * TILE - 8.0 - (top - 2.0);
    assert!((12.0..=19.0).contains(&room), "{room}");
    assert!(lives(&app, beside));
    wait_until(&mut app, "the hole", |app| {
        grid(app).raw(COL as i32, ceiling as i32) == 0
    });
    assert!(lives(&app, beside));
}

#[test]
fn a_flying_tank_carries_the_hero_and_crushes_him() {
    let mut app = launch_pad(ROW + 8);
    place_hero(&mut app, ON_TANK);
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    let start = rocket(&mut app).unwrap().y;
    wait_until(&mut app, "he is crushed", |app| {
        let (feet, grounded, _) = player_state(app);
        let top = rocket(app).expect("the tank flies").y + 24.0;
        assert!((-0.1..6.0).contains(&(top - feet.y)), "{top} {feet}");
        // He falls for a frame when the tank takes off.
        assert!(grounded || top < ON_TANK.y + 3.0, "{top}");
        hero_damage(app) == 20
    });
    assert!(rocket(&mut app).unwrap().y - start > 2.0 * TILE);
}

#[test]
fn a_lying_tank_carries_those_on_both_halves() {
    let mut app = lying_tank(|_| {});
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(Update, ride_roofs.after(update_player));
    let start = Vec2::new((COL + 1) as f32, ROW as f32) * TILE;
    let places = [-14.0, -12.0, -4.0, 20.0, 28.0].map(|x| start + Vec2::new(x, 8.0));
    let riders = places.map(|at| spawn_mook(&mut app, at, 3));
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
    }
    let way = rocket(&mut app).unwrap().x - start.x;
    let ways = [0, 1, 2, 3, 4].map(|i| feet(&app, riders[i]) - places[i]);
    assert!(ways.iter().all(|way| way.y == 0.0), "{ways:?}");
    let goes: Vec<_> = ways.iter().map(|at| (way - at.x).abs() < 5.0).collect();
    assert_eq!(goes, [false, true, true, true, true], "{way} {ways:?}");
}

/// A tank that lies on the shelf and flies to the side of `way`, with its base in `col`.
fn fly_aside(app: &mut App, col: f32, way: f32) -> Entity {
    let tank = PropaneRocket {
        speed: 40.0,
        timer: 1.25,
        smoke_tick: 9.0,
    };
    let place = Transform::from_translation((Vec2::new(col, ROW as f32) * TILE).extend(0.0))
        .with_rotation(quarter_turns(-way as i32));
    app.world_mut().spawn((tank, Roofs::default(), place)).id()
}

fn spawn_corpse(app: &mut App, feet: Vec2) -> Entity {
    let corpse = MookCorpse {
        kind: MookKind::Regular,
        headless: false,
        hp: 0,
        vel: Vec2::ZERO,
        blow: Vec2::ZERO,
        life: 12.0,
        grounded: true,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let place = Transform::from_translation((feet + Vec2::Y * SPRITE_OFFSET_Y).extend(0.0));
    app.world_mut().spawn((corpse, place)).id()
}

fn x_of(app: &App, unit: Entity) -> f32 {
    app.world().get::<Transform>(unit).unwrap().translation.x
}

/// `TestVanDammeAnim.ConstrainToWalls`: the tank is solid ground, which moves them out of
/// its way.
#[test]
fn a_flying_tank_pushes_everybody_ahead_of_it() {
    for way in [1.0, -1.0] {
        let mut app = shelf(0, 39, 0, |_| {});
        app.add_message::<EnemyExplosion>();
        let start = Vec2::new(20.0 * TILE, ROW as f32 * TILE - 8.0);
        let ahead = |cells: f32| start + Vec2::new(way * cells * TILE, 0.0);
        let tank = fly_aside(&mut app, 20.0, way);
        place_hero(&mut app, ahead(4.0));
        let soldier = spawn_mook(&mut app, ahead(3.0), 3);
        let kind = MookKind::AlienBrute;
        let higher = Vec2::Y * (kind.frame_dims().2 - SPRITE_OFFSET_Y);
        let brute = spawn_mook(&mut app, ahead(4.0) + higher, 3);
        app.world_mut().get_mut::<MookExtra>(brute).unwrap().kind = kind;
        let corpse = spawn_corpse(&mut app, ahead(3.5));
        // He runs against it.
        let input = hold(way > 0.0, false, false, way < 0.0);
        for _ in 0..72 {
            step_app(&mut app, input);
            let tip = x_of(&app, tank) + way * 24.0;
            let hero = player_state(&mut app).0.x;
            let gaps = [
                hero,
                x_of(&app, soldier),
                x_of(&app, corpse),
                x_of(&app, brute),
            ]
            .map(|x| (x - tip) * way);
            for (gap, least) in gaps.into_iter().zip([5.0, 5.0, 5.0, 24.0]) {
                assert!(gap > least - 0.01, "{way}: {gaps:?}");
            }
        }
        let way_of = |x: f32| (x - start.x) * way / TILE;
        assert!(way_of(x_of(&app, soldier)) > 12.0);
        assert!(way_of(player_state(&mut app).0.x) > 12.0);
    }
}

/// `waistHeight`, `toeHeight`, and `headHeight - 3`: heights of the rays that feel a wall.
#[test]
fn a_flying_tank_pushes_only_those_whom_its_sides_touch() {
    let floor = ROW as f32 * TILE - 8.0;
    // The lowest and the highest place, from the floor, where the tank pushes him.
    let cases = [
        (MookKind::Regular, -15.0, 12.0),
        (MookKind::BigGuy, -23.0, 12.0),
        (MookKind::AlienFaceHugger, -9.0, 12.0),
    ];
    for (kind, low, high) in cases {
        for (height, is_pushed) in [
            (high - 0.5, true),
            (high + 0.5, false),
            (low + 0.5, true),
            (low - 0.5, false),
        ] {
            let mut app = shelf(0, 0, 0, |_| {});
            fly_aside(&mut app, 10.0, 1.0);
            let at = Vec2::new(13.0 * TILE, floor + height);
            let mook = spawn_mook(&mut app, at, 3);
            app.world_mut().get_mut::<MookExtra>(mook).unwrap().kind = kind;
            for _ in 0..40 {
                step_app(&mut app, PlayerInput::default());
            }
            assert_eq!(x_of(&app, mook) > at.x, is_pushed, "{kind:?}, {height}");
        }
    }
    for (height, is_pushed) in [(-6.5, true), (-7.5, false)] {
        let mut app = shelf(0, 0, 0, |_| {});
        fly_aside(&mut app, 10.0, 1.0);
        let at = Vec2::new(13.0 * TILE, floor + height);
        let corpse = spawn_corpse(&mut app, at);
        for _ in 0..40 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(x_of(&app, corpse) > at.x, is_pushed, "corpse, {height}");
    }
}

/// The rear end and the sides of a rising tank are walls as well.
#[test]
fn nobody_walks_into_a_flying_tank_from_behind_or_aside() {
    let mut app = shelf(0, 39, 0, |_| {});
    let tank = fly_aside(&mut app, 10.0, 1.0);
    let floor = ROW as f32 * TILE - 8.0;
    place_hero(&mut app, Vec2::new(10.0 * TILE - 13.0, floor));
    for _ in 0..12 {
        step_app(&mut app, hold(false, false, false, true));
        let gap = x_of(&app, tank) - 8.0 - player_state(&mut app).0.x;
        assert!(gap > 4.99, "{gap}");
    }

    let mut app = launch_pad(ROW + 8);
    // Whoever is too deep inside does not feel the sides.
    let units = [-11.0, -7.0, -5.0, 5.0, 7.0, 11.0]
        .map(|x| spawn_mook(&mut app, ON_TANK + Vec2::new(x, -6.0), 3));
    wait_until(&mut app, "launch", |app| rocket(app).is_some());
    step_app(&mut app, PlayerInput::default());
    let gaps = units.map(|unit| x_of(&app, unit) - ON_TANK.x);
    assert_eq!(gaps, [-13.0, -13.0, -5.0, 5.0, 13.0, 13.0]);
}

/// `Map.CrushUnitsAgainstWallsHorizontal`: there is a wall up to twice his `width` before
/// the tank.
#[test]
fn a_flying_tank_crushes_those_whom_it_presses_against_a_wall() {
    let wall = COL + 7;
    let mut app = lying_tank(|grid| grid.cells[ROW][wall] = EARTH);
    app.add_message::<EnemyExplosion>();
    let floor = ROW as f32 * TILE - 8.0;
    let mut stand = |x: f32, y: f32| spawn_mook(&mut app, Vec2::new(x, y), 3);
    let face = wall as f32 * TILE - 8.0;
    let in_the_way = stand(face - 20.0, floor);
    let at_the_wall = stand(face - 5.0, floor);
    let over_the_tank = stand(face - 5.0, floor + 16.0);
    let strong = spawn_mook(&mut app, Vec2::new(face - 9.0, floor), 9999);
    wait_until(&mut app, "he is crushed", |app| {
        for unit in [in_the_way, at_the_wall] {
            assert!(!lives(app, unit) || x_of(app, unit) <= face - 5.0);
        }
        !lives(app, at_the_wall)
    });
    let room = face - rocket(&mut app).unwrap().x - 22.0;
    assert!((5.0..=16.0).contains(&room), "{room}");
    wait_until(&mut app, "the hole", |app| {
        let is_open = grid(app).raw(wall as i32, ROW as i32) == 0;
        assert!(is_open || x_of(app, strong) <= face - 5.0);
        is_open
    });
    assert!(!lives(&app, in_the_way) && lives(&app, over_the_tank));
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
    for by_enemy in [false, true] {
        let mut app = shelf(CRATE, 30, 0, |_| {});
        push_until(&mut app, "the crate rolls", |app| {
            count::<RollingBarrel>(app) == 1
        });
        let at = Vec2::new(COL as f32, ROW as f32) * TILE;
        let place = Transform::from_xyz(at.x, at.y, 0.0);
        if by_enemy {
            let (vel, life) = (Vec2::ZERO, 1.0);
            app.world_mut().spawn((EnemyBullet { vel, life }, place));
        } else {
            let shot = Bullet {
                vel: Vec2::ZERO,
                life: 1.0,
                anim_time: 0.0,
                def: crate::assets::bro_defs::BROS[0].projectile,
                pierce_left: 1,
                hit_cooldown: 0.0,
            };
            app.world_mut().spawn((shot, place));
        }
        step_app(&mut app, PlayerInput::default());
        step_app(&mut app, PlayerInput::default());
        assert_eq!(count::<RollingBarrel>(&mut app), 0, "{by_enemy}");
        assert_eq!(explosions(&app), 0);
    }
}

/// `BoulderBlock.Push`.
#[test]
fn a_wide_crate_cannot_be_pushed() {
    let mut app = shelf(0, 30, 0, |grid| {
        assert!(grid.stand_crate(WideCrate::new(0, 1, (COL, ROW))));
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
            assert!(
                grid.rolled.values().all(|r| r.variant != 1),
                "{}",
                mission.id
            );
        }
    }
    assert!(without_tanks > 5, "{without_tanks}");
}

/// Barrels in the columns of `barrels` on the floor before a bro.
fn yard(id: usize, barrels: &[(usize, usize)]) -> App {
    let mut app = bro_app(id);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for &(col, variant) in barrels {
        grid.cells[1][col] = BARREL;
        grid.rolled.insert((col, 1), Rolled { variant, turns: 0 });
    }
    let health = TerrainHealth::from_grid(&grid);
    app.insert_resource(health);
    app.add_systems(Update, update_lit_barrels.before(update_barrel_explosions));
    step_app(&mut app, PlayerInput::default());
    app
}

fn light(app: &mut App, col: usize) {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col, 1, 1)
        });
}

fn blasts(app: &App) -> Vec<Explosion> {
    let blasts = app.world().resource::<Messages<Explosion>>();
    blasts.iter_current_update_messages().copied().collect()
}

/// `delayExplosionTime` and `range` of `Barrel 1` and `BarrelOil 1`.
#[test]
fn a_barrel_burns_where_it_stands() {
    for (variant, fuse, range) in [(0, 0.12, 50.0), (1, 1.0, 44.0)] {
        let mut app = yard(0, &[(12, variant)]);
        light(&mut app, 12);
        let mut stands = 0;
        let blast = loop {
            step_app(&mut app, PlayerInput::default());
            if let Some(blast) = blasts(&app).first() {
                break *blast;
            }
            assert_eq!(grid(&app).raw(12, 1), BARREL);
            stands += 1;
        };
        let time = stands as f32 / 60.0;
        assert!((time - fuse).abs() < 0.03, "{variant}: {time}");
        assert_eq!(blast.pos, Vec2::new(12.0, 1.0) * TILE);
        assert_eq!(blast.radius, range);
        assert_eq!(grid(&app).raw(12, 1), 0);
    }
}

/// `BarrelBlock.Explode`: the flames of the oil reach farther than the blast, and they
/// are on the side of the soldiers.
#[test]
fn the_flames_of_the_oil_burn_only_aliens() {
    for (kind, burns) in [(MookKind::Regular, false), (MookKind::AlienMelter, true)] {
        let mut app = yard(0, &[(8, 1)]);
        app.add_systems(Update, burn_units.after(update_barrel_explosions));
        let mook = spawn_mook(&mut app, Vec2::new(8.0 * TILE + 80.0, 8.0), 99);
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().kind = kind;
        light(&mut app, 8);
        while blasts(&app).is_empty() {
            step_app(&mut app, PlayerInput::default());
        }
        step_app(&mut app, PlayerInput::default());
        let ex = app.world().get::<MookExtra>(mook).unwrap();
        assert_eq!(ex.burning > 0.0, burns, "{kind:?}");
    }
}

/// `BarrelBlock.RunWarning`: slow flashes in the last half second, then quick
/// ones. An ordinary barrel has time for a single one.
#[test]
fn a_lit_barrel_flashes_before_the_blast() {
    for (variant, flashes) in [(0, 1), (1, 4)] {
        let mut app = yard(0, &[(12, variant)]);
        app.add_systems(Update, flash_lit_barrels.after(update_lit_barrels));
        light(&mut app, 12);
        let (mut seen, mut before) = (0, 0);
        while blasts(&app).is_empty() {
            step_app(&mut app, PlayerInput::default());
            let now = count::<BarrelWarning>(&mut app);
            assert!(now <= 1);
            seen += usize::from(now > before);
            before = now;
        }
        assert_eq!(seen, flashes, "{variant}");
        assert_eq!(before, 0);
    }
}

/// `BarrelBlock.warningMaterial`: every barrel turns red.
#[test]
fn a_flash_is_red() {
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
    assert_eq!(art.sets.barrel_warnings.len(), art.sets.barrels.len());
    for (variant, paint) in art.sets.barrel_warnings.iter().enumerate() {
        let texels = images.get(&paint.image).unwrap().data.as_ref().unwrap();
        let sum = |channel: usize| {
            let values = texels.iter().skip(channel).step_by(4);
            values.map(|&value| f32::from(value)).sum::<f32>()
        };
        let red = sum(0) / sum(1);
        assert!(red > 1.4, "{variant}: {red}");
    }
}

/// `BarrelBlock.DamageInternal`: no blow takes the barrel away.
#[test]
fn a_blow_of_any_bro_lights_the_barrel() {
    let mut lit = vec![];
    for def in bro_defs::BROS {
        let mut app = yard(def.id, &[(4, 1), (5, 1)]);
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
        heroes.single_mut(world).unwrap().translation.x = 50.0;
        let input = PlayerInput {
            melee_just_pressed: true,
            melee_held: true,
            ..Default::default()
        };
        for _ in 0..45 {
            step_app(&mut app, input);
            assert_eq!(grid(&app).raw(4, 1), BARREL, "{}", def.name);
            if grid(&app).lit_barrels.contains_key(&(4, 1)) {
                lit.push(def.id);
                break;
            }
        }
    }
    assert!(lit.len() > 20, "{lit:?}");
}

/// Steps until a shot of an enemy that flies to the right from `from` has ended.
fn enemy_shot(app: &mut App, from: Vec2) {
    let (vel, life) = (Vec2::new(250.0, 0.0), 0.5);
    let place = Transform::from_translation(from.extend(0.0));
    let shot = (EnemyBullet { vel, life }, Sprite::default(), place);
    let shot = app.world_mut().spawn(shot).id();
    wait_until(app, "the end of the shot", |app| {
        app.world().get_entity(shot).is_err()
    });
}

/// `Projectile.Bounce`: it does not matter who fires.
#[test]
fn a_shot_of_an_enemy_lights_the_barrel() {
    for (variant, raw) in [(0, BARREL), (1, BARREL), (2, TANK)] {
        let mut app = yard(0, &[(12, variant)]);
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][12] = raw;
        app.add_systems(Update, update_enemy_bullets.after(update_lit_barrels));
        enemy_shot(&mut app, Vec2::new(9.0, 1.0) * TILE);
        let lit: Vec<_> = grid(&app).lit_barrels.keys().copied().collect();
        assert_eq!(lit, [(12, 1)], "{variant}");
    }
}

/// `Bullet Mook` does 1 damage to any block.
#[test]
fn the_shots_of_the_enemies_wear_the_ground() {
    let mut app = yard(0, &[]);
    app.add_systems(Update, update_enemy_bullets);
    app.world_mut()
        .resource_scope(|_, mut grid: Mut<TerrainGrid>| {
            (grid.cells[1][12], grid.cells[2][12]) = (EARTH, STEEL);
        });
    let health = TerrainHealth::from_grid(grid(&app));
    let whole = health.hp[1][12];
    assert!(whole > 1);
    app.insert_resource(health);
    let from = |row: f32| Vec2::new(9.0, row) * TILE;
    for shots in 1..whole {
        enemy_shot(&mut app, from(1.0));
        let left = app.world().resource::<TerrainHealth>().hp[1][12];
        assert_eq!(left, whole - shots);
    }
    assert!(!app.world().resource::<TerrainDirty>().0);
    enemy_shot(&mut app, from(1.0));
    assert_eq!(grid(&app).raw(12, 1), 0);
    assert!(app.world().resource::<TerrainDirty>().0);
    enemy_shot(&mut app, from(2.0));
    assert_eq!(grid(&app).raw(12, 2), STEEL);
}

/// `MapController.DamageGround` damages a barrel as anything else does.
#[test]
fn a_blast_lights_the_barrels_around() {
    let mut app = yard(0, &[(12, 0), (14, 1)]);
    light(&mut app, 12);
    wait_until(&mut app, "the first blast", |app| !blasts(app).is_empty());
    step_app(&mut app, PlayerInput::default());
    assert_eq!(grid(&app).raw(14, 1), BARREL);
    let frames = wait_until(&mut app, "the second blast", |app| !blasts(app).is_empty());
    assert!((56..=62).contains(&frames), "{frames}");
}

/// `Map.PlaceGround`: `barrelBlockCount` begins with `Random.Range(0, 100)`.
#[test]
fn the_kinds_of_the_barrels_change_with_every_start() {
    let root = crate::assets::local_assets_dir();
    let mission = |id| {
        crate::level::CAMPAIGN_MISSIONS
            .iter()
            .position(|m| m.id == id)
    };
    let level = crate::level::load_mission_level(&root, mission("level_alien1").unwrap());
    let kinds = |count| {
        let mut grid = TerrainGrid::from_level(&level);
        grid.roll_barrels(&level, count);
        let mut kinds: Vec<_> = grid.rolled.iter().map(|(at, r)| (*at, r.variant)).collect();
        kinds.sort();
        kinds
    };
    let starts: Vec<_> = (0..100).map(kinds).collect();
    assert!(starts.iter().any(|kinds| *kinds != starts[0]));
    let with = |kind| starts.iter().flatten().filter(|(_, k)| *k == kind).count();
    let all = starts.iter().flatten().count() as f32;
    let (oil, acid) = (with(1) as f32 / all, with(3) as f32 / all);
    assert!((0.45..0.6).contains(&oil), "every second one is oil: {oil}");
    // One of twenty of the others.
    assert!((0.01..0.04).contains(&acid), "{acid}");
}

/// Two kinds at the same place, one after another, and no trace of the first.
#[test]
fn a_new_start_replaces_the_tanks() {
    let root = crate::assets::local_assets_dir();
    let mut level = crate::level::load_mission_level(&root, 0);
    for row in &mut level.raw_terrain {
        row.fill(0);
    }
    level.raw_terrain[1][3] = BARREL;
    level.meta.propane_prob = 1.1;
    level.meta.oil_barrel_prob = 0.0;
    let mut grid = TerrainGrid::from_level(&level);
    assert_eq!(grid.raw(3, 1), TANK);
    level.meta.propane_prob = 0.0;
    level.meta.acid_barrel_prob = 1.1;
    grid.roll_barrels(&level, 0);
    assert_eq!(grid.raw(3, 1), BARREL);
    assert_eq!(crate::terrain::barrel_variant_at(&grid, 3, 1), 3);
}

/// `BarrelAcidBlock.Explode`: whoever stands near is covered, the others fly.
#[test]
fn an_acid_barrel_covers_those_around() {
    let mut app = yard(0, &[(12, 3)]);
    app.add_systems(Update, splash_heroes.after(update_barrel_explosions));
    let near = spawn_mook(&mut app, Vec2::new(14.0 * TILE, 8.0), 25);
    let far = spawn_mook(&mut app, Vec2::new(15.0 * TILE, 8.0), 25);
    let away = spawn_mook(&mut app, Vec2::new(18.0 * TILE, 8.0), 25);
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<(Entity, &mut Transform), With<Player>>();
    let (hero, mut tf) = heroes.single_mut(world).unwrap();
    tf.translation.x = 10.0 * TILE;
    light(&mut app, 12);
    let extra = |app: &App, mook| app.world().get::<MookExtra>(mook).unwrap().clone();
    let mut frames = 0;
    while grid(&app).raw(12, 1) == BARREL {
        for mook in [near, far, away] {
            assert!(extra(&app, mook).acid.is_none());
        }
        step_app(&mut app, PlayerInput::default());
        frames += 1;
    }
    assert!((58..=62).contains(&frames), "{frames}");
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get::<Acid>(hero).is_some());
    assert!(!app.world().get::<PlayerLife>(hero).unwrap().dead);
    assert!(extra(&app, near).acid.is_some());
    assert!(app.world().get::<ThrownMook>(near).is_none());
    assert!(extra(&app, far).acid.is_some());
    assert!(app.world().get::<ThrownMook>(far).is_some());
    assert!(extra(&app, away).acid.is_none());
    assert_eq!(count::<SlimeSpill>(&mut app), 1);
    assert_eq!(grid(&app).raw(12, 0), 0, "the ground is eaten");
}
