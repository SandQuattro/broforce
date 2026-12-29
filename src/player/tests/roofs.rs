//! Roofs, huts, and the poles below them (`RoofBlock`, `ThatchRoofBlock`,
//! `HutScaffoldingBlock`, `WoodenBackgroundBlock`, `DoodadScaffolding`).

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::Bits;
use crate::decor::{Decor, FallingPiece, crumble, drop_pieces, spawn_decor, strike_decor};
use crate::doodads::{DoodadSprites, Mook};
use crate::level::Doodad;
use crate::terrain::{
    FallingBlock, SMALL_CAGE, TYRE, TerrainDirty, WideCrate, damage_terrain_cell,
};
use crate::vfx::VfxEvent;

const POLE: u16 = 23;
const SCAFFOLD: u16 = 27;
const EARTH: u8 = 1;
const BRICK: u8 = 2;
const PLANK: u8 = 4;
const SLAB: u8 = 12;
const CRATE: u8 = 18;
const TILES: u8 = 20;
const HUT: u8 = 30;
const TIN: u8 = 31;
const THATCH: u8 = 32;
/// Of the back wall.
const BOARDS: u8 = 33;
/// From the first blow to the end of everything.
const LONG: f32 = 4.0;

/// Rambro at (48, 8) on a floor of stone in row 0.
fn site(poles: &[(i32, i32)], build: impl FnOnce(&mut TerrainGrid)) -> App {
    let doodads = poles.iter().map(|&(x, y)| (x, y, POLE));
    site_of(doodads.collect(), build)
}

fn site_of(doodads: Vec<(i32, i32, u16)>, build: impl FnOnce(&mut TerrainGrid)) -> App {
    let doodads = doodads.into_iter().map(|(x, y, dtype)| Doodad {
        x,
        y,
        dtype,
        variation: 0,
    });
    let doodads: Vec<Doodad> = doodads.collect();
    let mut app = bro_app(0);
    let world = app.world_mut();
    let mut grid = world.resource_mut::<TerrainGrid>();
    build(&mut grid);
    grid.settle_roofs(&doodads);
    let grid = grid.clone();
    world.insert_resource(TerrainHealth::from_grid(&grid));
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, &doodads);
    world.flush();
    app.add_systems(
        Update,
        (
            (strike_decor, crumble, drop_pieces)
                .chain()
                .after(crate::doodads::resolve_doodad_hits)
                .before(update_bullets),
            (
                crate::terrain::update_block_collapse,
                crate::doodads::update_falling_blocks,
            )
                .chain()
                .after(crate::doodads::apply_explosions),
        ),
    );
    app
}

fn grid(app: &App) -> &TerrainGrid {
    app.world().resource::<TerrainGrid>()
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn hit(app: &mut App, col: usize, row: usize, damage: i32) {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col, row, damage);
        });
}

/// A blast that leaves the blocks around alone.
fn blast(app: &mut App, col: i32, row: i32) {
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(col as f32, row as f32) * TILE,
        radius: 12.0,
        damage: 1,
        ..default()
    });
}

/// Columns of the row that hold something.
fn filled(app: &App, row: usize) -> Vec<usize> {
    let cells = &grid(app).cells[row];
    (0..cells.len()).filter(|&col| cells[col] != 0).collect()
}

/// Columns of the row with something of a hut behind.
fn behind(app: &App, row: usize) -> Vec<usize> {
    let back = &grid(app).back[row];
    (0..back.len()).filter(|&col| back[col] != 0).collect()
}

fn poles(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut all = world.query_filtered::<&Transform, With<Decor>>();
    let mut cols: Vec<f32> = all.iter(world).map(|tf| tf.translation.x / TILE).collect();
    cols.sort_by(f32::total_cmp);
    cols
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// Five blocks in row 3 with a pole at both ends.
fn gazebo() -> App {
    site(&[(8, 1), (12, 1)], |grid| grid.cells[3][8..=12].fill(TILES))
}

#[test]
fn a_roof_loses_only_what_is_shot_while_the_poles_stand() {
    let mut app = gazebo();
    hit(&mut app, 10, 3, 1);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [8, 9, 10, 11, 12], "it hangs on them");
    hit(&mut app, 10, 3, 1);
    // `shakeTime` 0.15 s, less three tenths.
    wait(&mut app, 0.08);
    assert_eq!(filled(&app, 3), [8, 9, 10, 11, 12]);
    wait(&mut app, 0.05);
    assert_eq!(filled(&app, 3), [8, 9, 11, 12]);
    assert_eq!(count::<FallingBlock>(&mut app), 1);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [8, 9, 11, 12]);
    assert_eq!(filled(&app, 1), [0usize; 0], "it goes to pieces");
    assert_eq!(count::<FallingBlock>(&mut app), 0);
}

/// `RoofBlock.IsSupported`: a pole holds two blocks on each side.
#[test]
fn a_roof_comes_down_to_the_pole_that_is_left() {
    let mut app = gazebo();
    assert_eq!(poles(&mut app), [8.0, 12.0]);
    blast(&mut app, 8, 1);
    wait(&mut app, 0.05);
    assert_eq!(poles(&mut app), [12.0]);
    assert_eq!(count::<FallingPiece>(&mut app), 0, "it goes to pieces");
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [10, 11, 12]);
}

#[test]
fn a_pole_goes_with_its_block() {
    // At once, and shot down.
    for blows in [&[16][..], &[2, 2]] {
        let mut app = gazebo();
        for &damage in blows {
            hit(&mut app, 8, 3, damage);
        }
        wait(&mut app, LONG);
        assert_eq!(poles(&mut app), [12.0], "{blows:?}");
        assert_eq!(filled(&app, 3), [10, 11, 12], "{blows:?}");
    }
}

#[test]
fn a_pole_falls_with_the_ground_below_it() {
    let mut app = gazebo();
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][8] = 0;
    wait(&mut app, 0.05);
    assert_eq!(count::<FallingPiece>(&mut app), 1);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [10, 11, 12]);
}

/// In the city the poles hold the ground.
#[test]
fn what_is_not_a_roof_breaks_without_its_pole() {
    let mut app = site(&[(8, 1), (12, 1)], |grid| {
        grid.is_city = true;
        grid.cells[3][8] = EARTH;
        grid.cells[3][12] = EARTH;
    });
    blast(&mut app, 8, 1);
    wait(&mut app, 0.05);
    assert_eq!(filled(&app, 3), [12]);
    assert_eq!(count::<FallingBlock>(&mut app), 0);
    hit(&mut app, 12, 3, 100);
    wait(&mut app, 0.05);
    assert!(poles(&mut app).is_empty());
}

/// `RoofBlock.CrumbleBridge`: the loss of an ordinary block beside it is too
/// much even with a pole.
#[test]
fn a_roof_falls_when_the_ground_beside_it_breaks() {
    let mut app = site(&[(8, 1)], |grid| {
        grid.cells[3][7] = EARTH;
        grid.cells[3][8] = TILES;
    });
    hit(&mut app, 7, 3, 100);
    wait(&mut app, 0.15);
    assert_eq!(filled(&app, 3), [8]);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [0usize; 0]);
}

/// `IsSupported` asks for firm ground on the right side alone.
#[test]
fn a_wall_holds_the_roof_to_its_left() {
    for (wall, shot, left) in [(11, 8, vec![9, 10, 11]), (7, 10, vec![7])] {
        let mut app = site(&[], |grid| {
            grid.cells[3][8..=10].fill(TIN);
            grid.cells[3][wall] = BRICK;
        });
        hit(&mut app, shot, 3, 4);
        wait(&mut app, LONG);
        assert_eq!(filled(&app, 3), left, "wall in column {wall}");
    }
}

/// The ends of a factory roof stand on the walls.
#[test]
fn a_factory_roof_falls_between_its_walls() {
    let mut app = site(&[], |grid| {
        for row in &mut grid.cells[1..=2] {
            row[8] = BRICK;
            row[12] = BRICK;
        }
        grid.cells[3][8..=12].fill(TIN);
    });
    hit(&mut app, 10, 3, 3);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [8, 9, 10, 11, 12]);
    hit(&mut app, 10, 3, 1);
    // They shake for 0.231 s.
    wait(&mut app, 0.2);
    assert_eq!(filled(&app, 3), [8, 9, 11, 12]);
    wait(&mut app, 0.05);
    assert_eq!(filled(&app, 3), [8, 12]);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [8, 12]);
    // `CrumbleBridge` has taken their health.
    hit(&mut app, 8, 3, 1);
    assert_eq!(filled(&app, 3), [12]);
}

/// `CrateBlock.HitUnits`.
#[test]
fn a_falling_roof_kills_a_soldier_and_breaks_on_the_hero() {
    let mut app = site(&[], |grid| {
        grid.cells[5][8] = TILES;
        grid.cells[5][14] = TILES;
    });
    let mook = spawn_mook(&mut app, Vec2::new(8.0 * TILE, 8.0), 5);
    place_hero(&mut app, Vec2::new(14.0 * TILE, 8.0));
    for col in [8, 14] {
        hit(&mut app, col, 5, 2);
    }
    let mut lowest = f32::MAX;
    for _ in 0..90 {
        wait(&mut app, 1.0 / 60.0);
        let world = app.world_mut();
        let mut falling = world.query_filtered::<&Transform, With<FallingBlock>>();
        let over_hero = falling.iter(world).filter(|tf| tf.translation.x > 200.0);
        lowest = over_hero.fold(lowest, |low, tf| low.min(tf.translation.y));
    }
    assert!(app.world().get::<Mook>(mook).is_none());
    assert!((24.0..48.0).contains(&lowest), "{lowest}");
    let mut hero = app.world_mut().query::<&PlayerLife>();
    assert!(!hero.single(app.world()).unwrap().dead);
}

/// The bits with their speed upwards, and the sounds.
fn note(app: &mut App) -> (Vec<(Bits, f32)>, Vec<Sfx>) {
    let world = app.world_mut();
    let all = world
        .resource_mut::<Messages<VfxEvent>>()
        .drain()
        .collect::<Vec<_>>();
    let bits = all.into_iter().filter_map(|event| match event {
        VfxEvent::Bits { bits, vel, .. } => Some((bits, vel.y)),
        _ => None,
    });
    let bits = bits.collect();
    let mut sounds = world.resource_mut::<Messages<Sfx>>();
    let sounds = sounds.drain();
    let is_break = |sound: &Sfx| {
        matches!(
            sound,
            Sfx::PotBreak | Sfx::TileBreakWood | Sfx::TileBreakDirt | Sfx::TileBreakStone
        )
    };
    (bits, sounds.filter(is_break).collect())
}

#[test]
fn every_roof_breaks_into_its_own_pieces() {
    for (raw, bits, sound) in [
        (TILES, (Bits::Tiles, 0.0), Sfx::PotBreak),
        (HUT, (Bits::Planks, 120.0), Sfx::TileBreakWood),
        (TIN, (Bits::Tin, 0.0), Sfx::PotBreak),
        (THATCH, (Bits::Thatch, 0.0), Sfx::TileBreakWood),
    ] {
        let mut app = site(&[], |grid| grid.cells[4][8..=10].fill(raw));
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(9.0, 4.0) * TILE,
            radius: 8.0,
            damage: 100,
            ..default()
        });
        wait(&mut app, 1.0 / 60.0);
        assert_eq!(note(&mut app), (vec![bits], vec![sound]), "{raw}");
        // The other two, on the ground.
        let mut last = (vec![], vec![]);
        for _ in 0..90 {
            wait(&mut app, 1.0 / 60.0);
            let (bits, sounds) = note(&mut app);
            last.0.extend(bits);
            last.1.extend(sounds);
        }
        assert_eq!(last, (vec![bits; 2], vec![sound; 2]), "{raw}");
    }
}

/// A floor in row 4 on two posts.
fn hut() -> App {
    site(&[], |grid| {
        grid.cells[4][8..=12].fill(HUT);
        for row in &mut grid.cells[1..=3] {
            row[8] = HUT;
            row[12] = HUT;
        }
    })
}

#[test]
fn the_posts_of_a_hut_stop_nobody() {
    let mut app = hut();
    for row in 1..=3 {
        assert_eq!(filled(&app, row), [0usize; 0]);
        assert_eq!(behind(&app, row), [8, 12]);
    }
    let right = hold(false, false, false, true);
    run_for(&mut app, 2.5, right);
    assert!(player_state(&mut app).0.x > 9.0 * TILE);
}

#[test]
fn a_hut_comes_down_whole_but_for_the_feet_of_its_posts() {
    let mut app = hut();
    hit(&mut app, 10, 4, 5);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [8, 9, 10, 11, 12]);
    hit(&mut app, 10, 4, 1);
    wait(&mut app, 0.05);
    assert_eq!(filled(&app, 4), [8, 9, 11, 12]);
    wait(&mut app, 0.1);
    assert_eq!(filled(&app, 4), [8, 12], "0.105 s after the middle");
    wait(&mut app, 0.1);
    assert_eq!(filled(&app, 4), [0usize; 0]);
    assert_eq!(behind(&app, 3), [8, 12], "the posts wait for the floor");
    // 0.2 s after a piece has shattered the next one goes.
    wait(&mut app, 0.6);
    assert_eq!(behind(&app, 3), [0usize; 0]);
    assert_eq!(behind(&app, 2), [8, 12]);
    wait(&mut app, LONG);
    assert_eq!(behind(&app, 2), [0usize; 0]);
    assert_eq!(behind(&app, 1), [8, 12]);
}

#[test]
fn a_hut_falls_when_the_ground_below_a_post_is_gone() {
    let mut app = hut();
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][8] = EARTH;
    let health = TerrainHealth::from_grid(grid(&app));
    app.insert_resource(health);
    hit(&mut app, 8, 0, 100);
    // 0.2 s for the ground, and 0.105 s for every part of the hut.
    wait(&mut app, 0.46);
    assert_eq!([1, 2, 3].map(|row| behind(&app, row).len()), [1, 1, 2]);
    assert_eq!(filled(&app, 4), [8, 9, 10, 11, 12]);
    wait(&mut app, 0.2);
    assert_eq!(behind(&app, 3), [12]);
    assert_eq!(filled(&app, 4), [9, 10, 11, 12]);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [0usize; 0]);
    assert_eq!(behind(&app, 1), [12]);
}

/// A picture that falls never fights with one that stands.
#[test]
fn falling_and_standing_parts_differ_in_depth() {
    let mut app = hut();
    let grid = grid(&app).clone();
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&crate::assets::local_assets_dir(), &mut images);
    let world = app.world_mut();
    crate::terrain::spawn_terrain(&mut world.commands(), &art, &grid, &default());
    world.flush();
    world.insert_resource(art);
    hit(&mut app, 8, 4, 6);
    wait(&mut app, 0.25);
    assert_eq!(count::<FallingBlock>(&mut app), 2);
    let world = app.world_mut();
    let mut parts = world.query_filtered::<&Transform, (With<Sprite>, With<ChildOf>)>();
    let mut depths: Vec<_> = parts
        .iter(world)
        .map(|tf| tf.translation.z.to_bits())
        .collect();
    let all = depths.len();
    assert!(all > 2);
    depths.sort_unstable();
    depths.dedup();
    assert_eq!(depths.len(), all);
}

/// `RoofBlock.Land` of the boards right above a floor.
#[test]
fn boards_that_settle_on_a_floor_bring_it_down() {
    let mut app = site(&[], |grid| {
        grid.cells[2][8..=12].fill(HUT);
        grid.cells[1][8] = HUT;
        grid.cells[1][12] = HUT;
        grid.back[3][11] = BOARDS;
        grid.cells[3][10] = TILES;
    });
    hit(&mut app, 10, 3, 16);
    wait(&mut app, 0.15);
    assert_eq!(filled(&app, 2), [8, 9, 10, 11, 12]);
    assert!(grid(&app).roofs.behind[&(11, 3)].is_settled);
    // The lost roof itself takes 0.3 s for it.
    wait(&mut app, 0.1);
    assert_eq!(filled(&app, 2), [8, 9, 10, 12]);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 2), [0usize; 0]);
    assert_eq!(behind(&app, 3), [0usize; 0], "the lost roof wakes it");
}

/// `RoofBlock.Land` disturbs what it lands on.
#[test]
fn a_piece_of_the_roof_brings_the_floor_down() {
    let mut app = site(&[], |grid| {
        grid.cells[2][8..=12].fill(HUT);
        grid.cells[1][8] = HUT;
        grid.cells[1][12] = HUT;
        grid.cells[5][10] = THATCH;
    });
    hit(&mut app, 10, 5, 6);
    wait(&mut app, 0.3);
    assert_eq!(filled(&app, 5), [0usize; 0]);
    assert_eq!(filled(&app, 2), [8, 9, 10, 11, 12]);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 2), [0usize; 0]);
}

/// A floor with a wall of boards behind it and a roof on top.
fn house(is_city: bool) -> App {
    site(&[], |grid| {
        grid.is_city = is_city;
        grid.cells[2][8..=10].fill(HUT);
        grid.cells[5][8..=10].fill(THATCH);
        for row in &mut grid.back[2..=4] {
            row[8..=10].fill(BOARDS);
        }
    })
}

#[test]
fn boards_fall_with_the_floor_and_take_the_roof_along() {
    let mut app = house(false);
    hit(&mut app, 9, 2, 6);
    wait(&mut app, 0.05);
    assert_eq!(behind(&app, 2), [8, 9, 10]);
    wait(&mut app, LONG);
    for row in 2..=5 {
        assert_eq!(filled(&app, row), [0usize; 0]);
        assert_eq!(behind(&app, row), [0usize; 0]);
    }
}

/// `WoodenBackgroundBlock` hangs on the roof in its own cell, and does not force
/// those beside it down.
#[test]
fn boards_hang_on_the_roof_before_them() {
    let mut app = site(&[(8, 1), (12, 1)], |grid| {
        grid.cells[3][8..=12].fill(TILES);
        grid.back[3][8..=12].fill(BOARDS);
    });
    hit(&mut app, 10, 3, 16);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 3), [8, 9, 11, 12]);
    assert_eq!(behind(&app, 3), [8, 9, 11, 12]);
}

/// `isInvulnerable` of the `Metal Background`.
#[test]
fn the_metal_walls_of_the_city_stay() {
    let mut app = house(true);
    hit(&mut app, 9, 2, 6);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 2), [0usize; 0]);
    assert_eq!(filled(&app, 5), [8, 9, 10]);
    assert_eq!(behind(&app, 4), [8, 9, 10]);
}

/// `WoodenBackgroundBlock.HitUnits` is empty, and it takes a fall of 2.6 px to
/// break.
#[test]
fn boards_hurt_nobody() {
    let mut app = site(&[], |grid| {
        grid.cells[4][8] = TILES;
        for row in &mut grid.back[1..=4] {
            row[8] = BOARDS;
        }
        grid.back[4][9] = BOARDS;
    });
    let mook = spawn_mook(&mut app, Vec2::new(9.0 * TILE, 8.0), 5);
    hit(&mut app, 8, 4, 16);
    wait(&mut app, LONG);
    // Nothing takes those below along.
    assert_eq!(behind(&app, 4), [0usize; 0]);
    assert_eq!(behind(&app, 3), [8]);
    assert!(app.world().get::<Mook>(mook).is_some_and(|mook| mook.alive));
}

/// A site with boards right on the ground of row 0 and a roof on column 8.
fn fence(ground: u8, boards: std::ops::RangeInclusive<usize>) -> App {
    let mut app = site(&[], |grid| {
        grid.cells[0][8..=11].fill(ground);
        grid.cells[1][8] = TILES;
        grid.back[1][boards].fill(BOARDS);
    });
    hit(&mut app, 8, 1, 100);
    app
}

/// `FallingBlock.Land`: a board alone comes to rest, and goes with its ground.
#[test]
fn a_board_on_the_ground_stays_there() {
    let mut app = fence(EARTH, 9..=9);
    wait(&mut app, LONG);
    assert_eq!(behind(&app, 1), [9]);
    let health = |app: &App| app.world().resource::<TerrainHealth>().hp[0][9];
    // `landDamage`: once with the roof, and once when `RunCollapseLogic` wakes it.
    assert_eq!(health(&app), 3);
    // Whatever breaks above it does the same.
    app.world_mut().resource_mut::<TerrainGrid>().cells[2][9] = BRICK;
    hit(&mut app, 9, 2, 100);
    wait(&mut app, LONG);
    assert_eq!(health(&app), 2);
    hit(&mut app, 9, 0, 100);
    wait(&mut app, 0.15);
    assert_eq!(behind(&app, 1), [9]);
    wait(&mut app, LONG);
    assert_eq!(behind(&app, 1), [0usize; 0]);
}

/// They have no `collapseBackgroundBlocks`, and a board that wakes hits its ground.
#[test]
fn a_crate_a_cage_and_a_tyre_leave_the_boards_alone() {
    for raw in [CRATE, SMALL_CAGE, TYRE] {
        let mut app = site(&[], |grid| {
            grid.cells[0][8..=11].fill(EARTH);
            grid.cells[1][8] = raw;
            grid.back[1][9] = BOARDS;
        });
        hit(&mut app, 8, 1, 100);
        wait(&mut app, LONG);
        assert_eq!(filled(&app, 1), [0usize; 0]);
        assert_eq!(app.world().resource::<TerrainHealth>().hp[0][9], 5, "{raw}");
    }
}

/// Two of them wake each other by `CrumbleBridge` every 0.07 s, and each landing
/// costs the ground one of its five points (recorded in `level_mammoth`).
#[test]
fn boards_grind_down_the_ground_below_them() {
    let mut app = fence(EARTH, 9..=10);
    let is_changed = |app: &App| app.world().resource::<TerrainDirty>().0;
    wait(&mut app, 0.3);
    app.insert_resource(TerrainDirty(false));
    wait(&mut app, 0.2);
    assert_eq!(filled(&app, 0)[8..=11], [8, 9, 10, 11]);
    assert_eq!(behind(&app, 1), [9, 10]);
    assert!(!is_changed(&app), "a landing changes no picture");
    while grid(&app).cells[0][9] != 0 {
        assert!(!is_changed(&app));
        step_app(&mut app, PlayerInput::default());
    }
    step_app(&mut app, PlayerInput::default());
    assert!(is_changed(&app));
    wait(&mut app, 0.1);
    assert_eq!(filled(&app, 0)[8..=9], [8, 11]);
    wait(&mut app, LONG);
    assert_eq!(behind(&app, 1), [0usize; 0]);
}

/// The ray of `CrumbleSurroundingBridges` ends at the block behind the board.
#[test]
fn a_block_behind_a_board_lets_it_rest() {
    let mut app = fence(EARTH, 9..=10);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][11] = BRICK;
    wait(&mut app, LONG);
    let hp = &app.world().resource::<TerrainHealth>().hp[0];
    assert_eq!((hp[9], hp[10]), (3, 4));
    assert_eq!(behind(&app, 1), [9, 10]);
}

/// `FallingBlock.CrumbleBridge`: once, and no further.
#[test]
fn a_falling_slab_takes_the_next_one_along() {
    let mut app = site(&[], |grid| grid.cells[4][8..=11].fill(SLAB));
    hit(&mut app, 8, 4, 2);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [10, 11]);
}

/// It lowers `collapseChance` of a slab that shakes already, too.
#[test]
fn two_shaking_slabs_leave_the_third_one() {
    let mut app = site(&[], |grid| grid.cells[4][8..=10].fill(SLAB));
    hit(&mut app, 8, 4, 2);
    wait(&mut app, 0.15);
    hit(&mut app, 9, 4, 2);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [10]);
}

/// `Block.DelayedCollapseAbove` halves the chance of what stood on the block.
#[test]
fn a_slab_that_lost_its_ground_leaves_the_next_one() {
    let mut app = site(&[], |grid| {
        grid.cells[3][8] = EARTH;
        grid.cells[4][8..=9].fill(SLAB);
    });
    hit(&mut app, 8, 3, 100);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [9]);
}

/// `BoulderBlock.CrumbleBridge` needs only a chance above 0.1.
#[test]
fn a_wide_crate_falls_with_a_slab_that_fell_with_another() {
    let mut app = site(&[], |grid| {
        grid.cells[4][8..=9].fill(SLAB);
        for col in [10, 12] {
            assert!(grid.stand_crate(WideCrate::new(0, 1, (col, 4))));
        }
    });
    hit(&mut app, 8, 4, 2);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [12, 13]);
}

/// The girders of a bridge only fall if nothing holds them.
#[test]
fn a_falling_slab_leaves_the_bridge_beside_it() {
    let mut app = site(&[], |grid| {
        grid.cells[4][5] = BRICK;
        grid.cells[4][6..=7].fill(PLANK);
        grid.cells[4][8] = SLAB;
    });
    hit(&mut app, 8, 4, 2);
    wait(&mut app, LONG);
    assert_eq!(filled(&app, 4), [5, 6, 7]);
}

/// `Block.IsSupported`.
#[test]
fn a_slab_stays_on_its_pole() {
    let mut app = site(&[(8, 1)], |grid| grid.cells[3][8] = SLAB);
    hit(&mut app, 8, 3, 2);
    wait(&mut app, 0.5);
    assert_eq!(filled(&app, 3), [8]);
    blast(&mut app, 8, 1);
    wait(&mut app, 0.5);
    assert_eq!(filled(&app, 3), [0usize; 0]);
}

/// `BridgeBlock.IsSolid`.
#[test]
fn a_roof_leans_on_a_bridge_that_hangs_on_something() {
    for (wall, left) in [(BRICK, vec![9, 10, 11]), (0, vec![])] {
        let mut app = site(&[], |grid| {
            grid.cells[3][8..=9].fill(TILES);
            grid.cells[3][10] = PLANK;
            grid.cells[3][11] = wall;
        });
        hit(&mut app, 8, 3, 16);
        wait(&mut app, LONG);
        assert_eq!(filled(&app, 3), left);
    }
}

/// `Block.CollapseForced` of a loose block.
#[test]
fn a_slab_falls_with_the_scaffold_below_it() {
    let mut app = site_of(vec![(8, 1, SCAFFOLD)], |grid| {
        grid.cells[2][8] = SLAB;
        grid.cells[2][7] = 0;
    });
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][8] = 0;
    wait(&mut app, 0.7);
    assert_eq!(filled(&app, 2), [0usize; 0]);
    assert_eq!(count::<FallingBlock>(&mut app), 1);
}

/// The column and the row of the sheet for each block, from the left.
fn cells_of_sheet(app: &App, row: usize) -> Vec<(usize, usize)> {
    let grid = grid(app);
    let cells = filled(app, row).into_iter();
    let looks = cells.map(|col| grid.rolled[&(col, row)].variant);
    looks.map(|look| (look % 8, look / 8)).collect()
}

/// `ThatchRoofBlock.ShowForeground`.
#[test]
fn a_roof_has_ends_and_a_ridge() {
    let app = site(&[], |grid| {
        grid.cells[4][8..=12].fill(THATCH);
        grid.cells[5][8..=12].fill(THATCH);
        grid.cells[7][3] = THATCH;
    });
    assert_eq!(cells_of_sheet(&app, 7), [(1, 0)]);
    for (row, look) in [(5, 0), (4, 1)] {
        let cells = cells_of_sheet(&app, row);
        assert_eq!((cells[0], cells[4]), ((0, look), (5, look)));
        for &(col, sheet_row) in &cells[1..4] {
            assert!((1..=4).contains(&col), "{cells:?}");
            assert_eq!(sheet_row, look);
        }
    }
    let app = site(&[], |grid| {
        grid.cells[4][..].fill(TIN);
        grid.cells[5][..].fill(TIN);
    });
    let mut rows: Vec<_> = cells_of_sheet(&app, 4).iter().map(|cell| cell.1).collect();
    rows.sort_unstable();
    rows.dedup();
    assert_eq!(rows, [1, 2, 3]);
}

/// `HutScaffoldingBlock.ShowBrokenBackground`: the shape of every part.
#[test]
fn a_hut_has_a_floor_with_two_ends_and_posts_with_feet() {
    let app = hut();
    let shapes: Vec<usize> = cells_of_sheet(&app, 4).iter().map(|cell| cell.0).collect();
    assert_eq!(shapes, [0, 1, 1, 1, 2]);
    let post = |row| grid(&app).roofs.behind[&(8, row)].look % 8;
    assert_eq!([1, 2, 3].map(post), [4, 3, 3]);
}

/// `SetCollapsedAboveVisuals`: the top of a post and of the boards is ragged
/// without what was on it.
#[test]
fn what_is_left_below_a_lost_roof_is_ragged() {
    let mut app = hut();
    let look = |app: &App, cell| grid(app).roofs.behind[&cell].look;
    assert!(look(&app, (8, 3)) < 128);
    hit(&mut app, 8, 4, 6);
    assert!(look(&app, (8, 3)) >= 128);
    assert!(look(&app, (12, 3)) < 128);
    let mut app = site(&[], |grid| {
        grid.cells[4][8..=10].fill(THATCH);
        for row in &mut grid.back[1..=4] {
            row[8..=10].fill(BOARDS);
        }
    });
    assert_eq!(look(&app, (9, 3)) & 8, 8);
    hit(&mut app, 9, 4, 8);
    assert_eq!([8, 9, 10].map(|col| look(&app, (col, 3)) & 8), [8, 0, 8]);
    // Only if they go on behind the roof.
    let mut app = site(&[], |grid| {
        grid.cells[4][8] = THATCH;
        grid.back[3][8] = BOARDS;
    });
    hit(&mut app, 8, 4, 8);
    assert_eq!(look(&app, (8, 3)) & 8, 8);
}

#[test]
fn the_city_has_poles_of_its_own() {
    for (is_city, sheet) in [
        (false, "decor/pole_jungle.rgba"),
        (true, "decor/pole_city.rgba"),
    ] {
        let mut app = site(&[(8, 1)], |grid| grid.is_city = is_city);
        let world = app.world_mut();
        let mut poles = world.query::<&Decor>();
        assert_eq!(poles.single(world).unwrap().sheet(), sheet);
    }
}

/// `WoodenBackgroundBlock.ShowForeground`.
#[test]
fn boards_fit_the_earth_around_them() {
    let app = site(&[], |grid| {
        for row in &mut grid.back[1..=3] {
            row[8..=10].fill(BOARDS);
        }
        grid.cells[2][11] = EARTH;
        grid.cells[4][9] = PLANK;
        grid.back[3][3] = BOARDS;
    });
    let look = |col, row| grid(&app).roofs.behind[&(col, row)].look;
    // Beside earth on the right, over the ground, and below others.
    let flags = |col, row| look(col, row) / 8 * 8;
    assert_eq!(look(3, 3), 1);
    assert_eq!(look(8, 3), 0);
    assert_eq!(look(10, 3), 5);
    assert_eq!(flags(9, 3), 8, "below the bridge");
    assert_eq!(flags(10, 2), 8 + 32);
    assert!((1..=4).contains(&(look(10, 2) % 8)));
    assert_eq!([8, 9, 10].map(|col| flags(col, 1)), [8 + 64; 3]);
}

/// `RoofScaffolding.Start`.
#[test]
fn girders_stay_below_a_lost_factory_roof() {
    let mut app = site(&[], |grid| {
        grid.cells[4][8..=11].fill(TIN);
        grid.cells[5][8..=11].fill(TIN);
        grid.cells[6][10] = TIN;
    });
    let girders = grid(&app).roofs.girders.clone();
    let of_row = |row: usize| -> Vec<[usize; 2]> {
        let row = girders.iter().filter(|((_, y), _)| *y == row);
        row.map(|(_, look)| *look).collect()
    };
    assert_eq!(of_row(5), [[0, 0], [3, 0], [2, 2], [5, 0]]);
    assert_eq!(of_row(4), [[0, 2], [3, 2], [2, 6], [5, 2]]);
    hit(&mut app, 9, 5, 4);
    wait(&mut app, LONG);
    assert_eq!(grid(&app).roofs.girders, girders);
}

/// Every picture of the levels lies in its sheet, and none shares its depth.
#[test]
fn the_roofs_of_the_levels_are_drawn_from_their_sheets() {
    let root = crate::assets::local_assets_dir();
    for name in ["burning1", "turrets", "city1", "trucks"] {
        let path = root.join(format!("levels/level_{name}.full"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            return; // assets/local is a gitignored local cache
        };
        let level = crate::level::parse_level(&text).expect("the level parses");
        let grid = TerrainGrid::from_level(&level);
        let mut images = Assets::<Image>::default();
        let art = L1TerrainSprites::load(&root, &mut images);
        let mut app = App::new();
        app.add_systems(Startup, move |mut commands: Commands| {
            crate::terrain::spawn_terrain(&mut commands, &art, &grid, &level);
        });
        app.update();
        let world = app.world_mut();
        let mut sprites = world.query::<(&Sprite, &Transform, Option<&ChildOf>)>();
        let mut depths = vec![];
        for (sprite, tf, parent) in sprites.iter(world) {
            let sheet = images.get(&sprite.image).expect("it is loaded").size_f32();
            if let Some(rect) = sprite.rect {
                let is_inside = rect.min.min_element() >= 0.0 && rect.max.cmple(sheet).all();
                assert!(is_inside, "{name}: {rect:?} in {sheet}");
            }
            if parent.is_some() {
                depths.push(tf.translation.z.to_bits());
            }
        }
        let count = depths.len();
        depths.sort_unstable();
        depths.dedup();
        assert!(count > 0 && depths.len() == count, "{name}: {count}");
    }
}
