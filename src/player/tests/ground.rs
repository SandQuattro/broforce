//! What the ground stands and what comes down with it (`MapController.DamageGround`,
//! `Block.RunCollapseLogic`, `BridgeBlock`, `FallingBlock`).

use super::*;
use crate::terrain::{
    CellDamageResult, TerrainDirty, TerrainHealth, blast_ground, damage_terrain_cell,
};

const EARTH: u8 = 1;
const BRICK: u8 = 2;
const PLANK: u8 = 4;
/// Planks as well everywhere but in Hell.
const STONE_BRIDGE: u8 = 5;
const LADDER: u8 = 6;
const BIG_BRICK: u8 = 8;
const SLAB: u8 = 12;
const BARREL: u8 = 16;
const CRATE: u8 = 18;
const ROCK: u8 = 21;
const SKULLS: u8 = 44;

/// Seconds until the neighbours of a destroyed block give way.
const DELAY: f32 = 0.2;
/// How long a slab shakes before it falls.
const SHAKE: f32 = 0.35;

fn empty(width: usize, height: usize) -> TerrainGrid {
    TerrainGrid {
        width,
        height,
        cells: vec![vec![0; width]; height],
        back: vec![vec![0; width]; height],
        ..default()
    }
}

/// The blocks alone, without a hero.
fn blocks(grid: TerrainGrid) -> App {
    let mut app = App::new();
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(Time::<()>::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<EnemyExplosion>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::terrain::update_block_collapse,
            crate::doodads::update_falling_blocks,
        )
            .chain(),
    );
    app
}

/// The same blocks with a hero.
fn with_hero(grid: TerrainGrid, feet: Vec2) -> App {
    let health = TerrainHealth::from_grid(&grid);
    let mut app = app_with_grid(grid, feet);
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.add_message::<EnemyExplosion>();
    app.add_systems(
        Update,
        (
            crate::terrain::update_block_collapse,
            crate::terrain::update_falling_slabs,
            crate::doodads::update_falling_blocks,
        )
            .chain()
            .after(update_player),
    );
    app
}

fn hit(app: &mut App, col: usize, row: usize, damage: i32) -> CellDamageResult {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col, row, damage)
        })
}

fn wait(app: &mut App, seconds: f32) {
    for _ in 0..(seconds * 60.0).round() as usize {
        app.update();
    }
}

fn raw(app: &App, col: i32, row: i32) -> u8 {
    app.world().resource::<TerrainGrid>().raw(col, row)
}

/// Columns of the row that hold something.
fn filled(app: &App, row: usize) -> Vec<usize> {
    let cells = &app.world().resource::<TerrainGrid>().cells[row];
    (0..cells.len()).filter(|&col| cells[col] != 0).collect()
}

fn points_to_destroy(raw: u8, is_city: bool) -> i32 {
    let mut grid = empty(3, 3);
    grid.is_city = is_city;
    grid.cells[0].fill(13);
    grid.cells[1][1] = raw;
    let mut health = TerrainHealth::from_grid(&grid);
    let mut points = 0;
    while grid.raw(1, 1) == raw {
        damage_terrain_cell(&mut grid, &mut health, 1, 1, 1);
        points += 1;
        assert!(points < 100, "{raw}");
    }
    points
}

#[test]
fn blocks_have_the_health_of_their_prefabs() {
    // `health` less `collapseHealthPoint`.
    for (raw, points) in [
        (EARTH, 5),
        (BRICK, 5),
        (3, 5),
        (PLANK, 5),
        (BIG_BRICK, 9),
        (SLAB, 16),
        (CRATE, 2),
        (ROCK, 12),
        (43, 5),
        (20, 16),
        (30, 6),
        (31, 4),
        (32, 8),
        (44, 2),
        (46, 12),
        (47, 5),
        (48, 12),
    ] {
        assert_eq!(points_to_destroy(raw, false), points, "{raw}");
    }
    for (raw, points) in [(EARTH, 5), (BRICK, 8), (PLANK, 10), (ROCK, 9)] {
        assert_eq!(points_to_destroy(raw, true), points, "{raw} in the city");
    }
}

#[test]
fn a_blast_hits_the_blocks_within_half_its_range() {
    let mut grid = empty(9, 9);
    for row in &mut grid.cells {
        row.fill(EARTH);
    }
    let mut health = TerrainHealth::from_grid(&grid);
    blast_ground(&mut grid, &mut health, Vec2::splat(4.0 * TILE), 50.0, 12);
    let gone: Vec<_> = (0..9)
        .flat_map(|row| (0..9).map(move |col| (col, row)))
        .filter(|&(col, row)| grid.raw(col, row) == 0)
        .collect();
    // 25 px: three blocks by three and the ones behind the middle of each side.
    assert_eq!(gone.len(), 13, "{gone:?}");
    assert!(gone.contains(&(6, 4)) && !gone.contains(&(6, 5)));
}

#[test]
fn a_rocket_only_cracks_the_rock_of_a_cave() {
    let mut grid = empty(3, 3);
    grid.cells[1][1] = ROCK;
    let mut health = TerrainHealth::from_grid(&grid);
    let at = Vec2::new(TILE, 2.0 * TILE);
    blast_ground(&mut grid, &mut health, at, 28.0, 10);
    assert_eq!(grid.raw(1, 1), ROCK);
    blast_ground(&mut grid, &mut health, at, 28.0, 10);
    assert_eq!(grid.raw(1, 1), 0);
}

#[test]
fn the_block_above_comes_down_for_sure_and_the_next_ones_by_chance() {
    const COLS: usize = 60;
    let mut grid = empty(COLS, 5);
    for row in &mut grid.cells[..4] {
        row.fill(EARTH);
    }
    let mut app = blocks(grid);
    for col in 0..COLS {
        hit(&mut app, col, 0, 99);
    }
    wait(&mut app, DELAY - 0.05);
    assert_eq!(filled(&app, 1).len(), COLS, "not at once");
    wait(&mut app, 0.1);
    assert_eq!(filled(&app, 1).len(), 0);
    wait(&mut app, 1.0);
    // Every second one, and every fourth of those.
    let left = filled(&app, 2).len();
    assert!((COLS / 4..COLS * 3 / 4).contains(&left), "{left}");
    assert!(filled(&app, 3).len() > left);
}

/// `collapseChanceMultiplier`: 1 of planks, and 0.5 of the stone in Hell.
#[test]
fn a_stone_bridge_brings_less_down_than_planks() {
    const COLS: usize = 60;
    let left = |is_hell| {
        let mut grid = empty(COLS, 5);
        grid.is_hell = is_hell;
        grid.cells[0].fill(STONE_BRIDGE);
        for row in &mut grid.cells[1..3] {
            row.fill(EARTH);
        }
        let mut app = blocks(grid);
        for col in 0..COLS {
            hit(&mut app, col, 0, 99);
        }
        wait(&mut app, 1.0);
        assert_eq!(filled(&app, 1).len(), 0);
        filled(&app, 2).len()
    };
    assert_eq!(left(false), 0);
    assert!((COLS / 4..COLS * 3 / 4).contains(&left(true)));
}

#[test]
fn what_stands_on_a_destroyed_block_depends_on_both() {
    for (below, above, goes) in [
        (EARTH, BRICK, true),
        (ROCK, EARTH, true),
        (BRICK, BRICK, true),
        (BRICK, 3, true),
        (BRICK, EARTH, false),
        (BIG_BRICK, BRICK, false),
        (BRICK, PLANK, true),
        (PLANK, BRICK, true),
        (EARTH, LADDER, false),
        (EARTH, 13, false),
        // A crate takes no one along but what can fall.
        (CRATE, EARTH, false),
        (CRATE, CRATE, true),
        (CRATE, BARREL, true),
    ] {
        let mut grid = empty(3, 5);
        grid.cells[0].fill(13);
        grid.cells[1][1] = below;
        grid.cells[2][1] = above;
        let mut app = blocks(grid);
        hit(&mut app, 1, 1, 99);
        wait(&mut app, DELAY + SHAKE + 0.1);
        assert_eq!(raw(&app, 1, 2) == 0, goes, "{above} on {below}");
    }
}

/// Earth at both ends of a bridge in the columns 1 to 12.
fn bridge() -> TerrainGrid {
    let mut grid = empty(14, 4);
    grid.cells[2].fill(PLANK);
    grid.cells[2][0] = EARTH;
    grid.cells[2][13] = EARTH;
    grid
}

#[test]
fn a_shot_plank_takes_two_on_either_side() {
    let mut app = blocks(bridge());
    hit(&mut app, 6, 2, 5);
    assert_eq!(filled(&app, 2).len(), 13);
    wait(&mut app, DELAY + 0.05);
    assert_eq!(filled(&app, 2).len(), 11);
    wait(&mut app, 2.0);
    assert_eq!(filled(&app, 2), [0, 1, 2, 3, 9, 10, 11, 12, 13]);
}

#[test]
fn planks_without_a_hold_all_fall() {
    let mut grid = bridge();
    grid.cells[2][0] = 0;
    let mut app = blocks(grid);
    hit(&mut app, 6, 2, 5);
    wait(&mut app, 3.0);
    assert_eq!(filled(&app, 2), [9, 10, 11, 12, 13]);
}

/// A slab in the row 5 over the floor.
fn slab() -> TerrainGrid {
    let mut grid = empty(6, 8);
    grid.cells[0].fill(EARTH);
    grid.cells[5][3] = SLAB;
    grid
}

#[test]
fn a_slab_falls_from_a_hit_and_lies_on_the_floor() {
    let mut app = blocks(slab());
    hit(&mut app, 3, 5, 1);
    wait(&mut app, 1.0);
    assert_eq!(raw(&app, 3, 5), SLAB, "a weak hit");
    hit(&mut app, 3, 5, 2);
    wait(&mut app, SHAKE - 0.05);
    assert_eq!(raw(&app, 3, 5), SLAB, "still shaking");
    wait(&mut app, 0.1);
    assert_eq!(raw(&app, 3, 5), 0);
    wait(&mut app, 1.5);
    assert_eq!(raw(&app, 3, 1), SLAB);
    let mut falling = app.world_mut().query::<&crate::terrain::FallingBlock>();
    assert_eq!(falling.iter(app.world()).count(), 0);
}

#[test]
fn a_slab_with_something_below_it_stays() {
    let mut grid = slab();
    grid.cells[4][3] = EARTH;
    let mut app = blocks(grid);
    hit(&mut app, 3, 5, 2);
    wait(&mut app, 1.0);
    assert_eq!(raw(&app, 3, 5), SLAB);
    // Until that is gone.
    hit(&mut app, 3, 4, 5);
    wait(&mut app, DELAY + SHAKE + 0.1);
    assert_eq!(raw(&app, 3, 5), 0);
}

#[test]
fn a_slab_falls_when_the_block_above_it_is_gone() {
    let mut grid = slab();
    grid.cells[6][3] = EARTH;
    let mut app = blocks(grid);
    hit(&mut app, 3, 6, 5);
    wait(&mut app, DELAY + SHAKE + 0.1);
    assert_eq!(raw(&app, 3, 5), 0);
}

#[test]
fn a_falling_slab_crushes_all_below_it() {
    let mut app = with_hero(slab(), Vec2::new(3.0 * TILE + 4.0, 8.0));
    let mook = spawn_mook(&mut app, Vec2::new(3.0 * TILE, 8.0), 5);
    hit(&mut app, 3, 5, 2);
    let mut hero_struck = false;
    for _ in 0..90 {
        app.update();
        let mut blows = app.world_mut().resource_mut::<Messages<EnemyExplosion>>();
        hero_struck |= blows.drain().count() > 0;
    }
    assert!(app.world().get_entity(mook).is_err());
    let mut guns = app.world_mut().query::<&crate::doodads::MookGun>();
    assert_eq!(guns.iter(app.world()).count(), 0, "his arms are gone, too");
    assert!(hero_struck);
}

/// `CrateBlock.HitUnits`.
#[test]
fn a_crate_breaks_on_the_hero_and_does_him_no_harm() {
    let mut grid = empty(6, 8);
    grid.cells[0].fill(EARTH);
    grid.cells[4][3] = EARTH;
    grid.cells[5][3] = CRATE;
    let mut app = with_hero(grid, Vec2::new(3.0 * TILE, 8.0));
    hit(&mut app, 3, 4, 5);
    let mut lowest = f32::MAX;
    let mut hero_struck = false;
    for _ in 0..90 {
        app.update();
        let world = app.world_mut();
        let mut falling = world.query_filtered::<&Transform, With<crate::terrain::FallingBlock>>();
        lowest = falling
            .iter(world)
            .fold(lowest, |low, tf| low.min(tf.translation.y));
        let mut blows = world.resource_mut::<Messages<EnemyExplosion>>();
        hero_struck |= blows.drain().count() > 0;
    }
    assert!((24.0..48.0).contains(&lowest), "{lowest}");
    assert!(!hero_struck);
}

/// `Block.EffectsCollapse` only throws particles.
#[test]
fn crumbling_earth_hurts_nobody() {
    let mut grid = empty(6, 8);
    grid.cells[0].fill(EARTH);
    grid.cells[5][3] = EARTH;
    grid.cells[4][3] = EARTH;
    let mut app = with_hero(grid, Vec2::new(TILE, 8.0));
    let mook = spawn_mook(&mut app, Vec2::new(3.0 * TILE, 8.0), 1);
    hit(&mut app, 3, 4, 5);
    wait(&mut app, 1.0);
    assert_eq!(raw(&app, 3, 5), 0);
    assert!(app.world().get_entity(mook).is_ok());
}

#[test]
fn a_slab_gives_way_to_who_lands_on_it() {
    let top = 5.0 * TILE + 8.0;
    // `Land` only counts above 50 px/s.
    for (height, stays) in [(20.0, false), (0.0, true)] {
        let mut app = with_hero(slab(), Vec2::new(3.0 * TILE, top + height));
        run_for(&mut app, 1.2, PlayerInput::default());
        assert_eq!(raw(&app, 3, 5) == SLAB, stays, "from {height} px");
    }
}

/// `BroBase.ConstrainToWalls`.
#[test]
fn a_slab_gives_way_to_who_holds_on_to_it() {
    for (right, stays) in [(true, false), (false, true)] {
        let mut app = with_hero(slab(), Vec2::new(34.0, 5.0 * TILE - 2.0));
        run_for(&mut app, 0.2, hold(false, false, false, right));
        run_for(&mut app, 1.0, PlayerInput::default());
        assert_eq!(raw(&app, 3, 5) == SLAB, stays, "right: {right}");
    }
}

/// `HitCeiling` counts only with a held button.
#[test]
fn a_slab_gives_way_to_a_jump_against_it() {
    for (jump_held, stays) in [(true, false), (false, true)] {
        let mut app = with_hero(slab(), Vec2::new(3.0 * TILE, 40.0));
        let world = app.world_mut();
        let mut heroes = world.query::<&mut Player>();
        heroes.single_mut(world).unwrap().vel.y = 240.0;
        let input = PlayerInput {
            jump_held,
            ..default()
        };
        run_for(&mut app, 0.7, input);
        assert_eq!(raw(&app, 3, 5) == SLAB, stays, "jump: {jump_held}");
    }
}

/// `Map.ConstrainToBlocks`.
#[test]
fn a_slab_gives_way_to_a_grenade() {
    // From above, from the side, and past it. Skulls do not mind (`SandBlock.StepOn`).
    for (block, at, vel, stays) in [
        (SLAB, Vec2::new(48.0, 110.0), Vec2::ZERO, false),
        (SLAB, Vec2::new(20.0, 85.0), Vec2::new(200.0, 60.0), false),
        (SLAB, Vec2::new(20.0, 85.0), Vec2::ZERO, true),
        (SKULLS, Vec2::new(48.0, 110.0), Vec2::ZERO, true),
    ] {
        let mut grid = slab();
        grid.cells[5][3] = block;
        let mut app = with_hero(grid, Vec2::new(16.0, 8.0));
        app.add_message::<Explosion>().add_message::<FlashStun>();
        app.add_systems(
            Update,
            update_grenades.before(crate::terrain::update_falling_slabs),
        );
        let grenade = crate::player::Grenade {
            vel,
            life: 2.0,
            spin: 0.0,
            def: crate::assets::bro_defs::BROS[0].special,
            stuck: false,
        };
        let tf = Transform::from_translation(at.extend(0.0));
        app.world_mut().spawn((grenade, tf, Sprite::default()));
        run_for(&mut app, 1.2, PlayerInput::default());
        assert_eq!(raw(&app, 3, 5) == block, stays, "from {at} at {vel}");
    }
}
