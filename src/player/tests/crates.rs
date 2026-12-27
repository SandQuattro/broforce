//! Wide crates (`DoodadCrate`): blocks of 2x1 and 2x2 cells.

use super::*;
use crate::level::{Doodad, LevelData, LevelMeta};
use crate::terrain::{
    CellDamageResult, PendingBlockCollapse, TerrainDirty, TerrainHealth, damage_terrain_cell,
};

const EARTH: u8 = 1;
const STEEL: u8 = 13;
const BARREL: u8 = 16;
const CRATE: u8 = 18;
/// Left column of the crate.
const COL: i32 = 5;
/// Its lowest row, on two single blocks over a pit.
const ROW: i32 = 6;

const BIG: i32 = 0;
const SMALL: i32 = 1;

/// A crate on a block under each half, `floor` rows of earth at the bottom.
fn level(variation: i32, supports: [u8; 2]) -> LevelData {
    let mut raw = vec![vec![0u8; 12]; 14];
    raw[0].fill(EARTH);
    for (i, raw_support) in supports.into_iter().enumerate() {
        raw[ROW as usize - 1][COL as usize + i] = raw_support;
    }
    LevelData {
        width: 12,
        height: 14,
        spawn_tile: (1, 1),
        meta: LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: raw,
        raw_back: vec![vec![0; 12]; 14],
        doodads: vec![Doodad {
            x: COL,
            y: ROW,
            dtype: 46,
            variation,
        }],
        triggers: vec![],
        ..default()
    }
}

/// The blocks that fall, without a hero.
fn blocks(level: &LevelData) -> App {
    let grid = TerrainGrid::from_level(level);
    let mut app = App::new();
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(PendingBlockCollapse::default());
    app.insert_resource(Time::<()>::default());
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

fn hit(app: &mut App, col: i32, row: i32, damage: i32) -> CellDamageResult {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col as usize, row as usize, damage)
        })
}

/// Takes the support under one half away, as a bullet does.
fn break_support(app: &mut App, col: i32) {
    hit(app, col, ROW - 1, 99);
    app.world_mut()
        .resource_scope(|world, mut pending: Mut<PendingBlockCollapse>| {
            crate::terrain::schedule_collapse_above(
                world.resource::<TerrainGrid>(),
                &mut pending,
                col as usize,
                ROW as usize - 1,
                EARTH,
                0.55,
            );
        });
}

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// Rows of the solid cells above the floor in the two columns of the crate.
fn standing(app: &App) -> Vec<(i32, i32)> {
    let grid = app.world().resource::<TerrainGrid>();
    (1..14)
        .flat_map(|row| [(COL, row), (COL + 1, row)])
        .filter(|&(col, row)| grid.is_solid(col, row))
        .collect()
}

fn broken(app: &App) -> bool {
    let grid = app.world().resource::<TerrainGrid>();
    grid.collapsed_doodads.contains(&0)
}

#[test]
fn every_wide_crate_of_the_campaign_is_a_solid_block() {
    let root = crate::assets::local_assets_dir();
    let mut crates = 0;
    for (i, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&root, i);
        let grid = TerrainGrid::from_level(&level);
        for d in level.doodads.iter().filter(|d| d.dtype == 46) {
            crates += 1;
            let rows = if d.variation == BIG { 2 } else { 1 };
            for (col, row) in [0, 1]
                .into_iter()
                .flat_map(|c| (0..rows).map(move |r| (c, r)))
            {
                let (col, row) = (d.x + col, d.y + row);
                assert!(grid.is_solid(col, row), "{} ({col},{row})", mission.id);
            }
        }
    }
    assert!(crates > 60, "{crates}");
}

#[test]
fn a_wide_crate_breaks_as_a_whole_whichever_half_is_shot() {
    for half in [0, 1] {
        let mut app = blocks(&level(SMALL, [EARTH; 2]));
        assert_eq!(
            hit(&mut app, COL + half, ROW, 1),
            CellDamageResult::Chipped(CRATE)
        );
        assert!(!broken(&app));
        // `health` 1, and it falls apart at `collapseHealthPoint` -1.
        assert_eq!(
            hit(&mut app, COL + 1 - half, ROW, 1),
            CellDamageResult::Destroyed(CRATE)
        );
        assert!(broken(&app));
        assert_eq!(standing(&app), [(COL, ROW - 1), (COL + 1, ROW - 1)]);
    }
}

#[test]
fn the_big_crate_takes_six_hits_on_any_of_its_four_cells() {
    let mut app = blocks(&level(BIG, [EARTH; 2]));
    for (col, row) in [(0, 0), (1, 0), (0, 1), (1, 1), (1, 1)] {
        let result = hit(&mut app, COL + col, ROW + row, 1);
        assert_eq!(result, CellDamageResult::Chipped(CRATE));
    }
    hit(&mut app, COL, ROW + 1, 1);
    assert!(broken(&app));
    assert_eq!(standing(&app), [(COL, ROW - 1), (COL + 1, ROW - 1)]);
}

#[test]
fn a_blast_breaks_the_whole_crate() {
    let level = level(BIG, [EARTH; 2]);
    let mut grid = TerrainGrid::from_level(&level);
    let corner = Vec2::new((COL + 2) as f32, (ROW + 1) as f32) * TILE;
    crate::terrain::carve_terrain_circle(&mut grid, corner, 18.0);
    assert!(grid.collapsed_doodads.contains(&0));
    assert!(!grid.is_solid(COL, ROW));
}

#[test]
fn what_stood_on_either_half_comes_down() {
    for on in [0, 1] {
        let mut level = level(SMALL, [EARTH; 2]);
        level.raw_terrain[ROW as usize + 1][(COL + on) as usize] = BARREL;
        let mut app = blocks(&level);
        hit(&mut app, COL + 1 - on, ROW, 2);
        run(&mut app, 20);
        let grid = app.world().resource::<TerrainGrid>();
        assert_eq!(grid.raw(COL + on, ROW + 1), 0, "barrel on half {on}");
    }
}

#[test]
fn a_small_crate_falls_with_the_first_support_and_breaks_below() {
    for half in [0, 1] {
        let mut app = blocks(&level(SMALL, [EARTH; 2]));
        break_support(&mut app, COL + half);
        // `BoulderBlock.DamageGroundUnderneath`: the other block gives way too.
        run(&mut app, 14);
        assert_eq!(standing(&app), []);
        assert!(!broken(&app), "still in the air");
        run(&mut app, 60);
        assert!(broken(&app));
        assert_eq!(standing(&app), []);
    }
}

#[test]
fn a_crate_stays_on_one_half_that_does_not_give_way() {
    let mut app = blocks(&level(SMALL, [EARTH, STEEL]));
    break_support(&mut app, COL);
    run(&mut app, 60);
    assert_eq!(
        standing(&app),
        [(COL + 1, ROW - 1), (COL, ROW), (COL + 1, ROW)]
    );
}

#[test]
fn the_big_crate_lands_whole() {
    let mut app = blocks(&level(BIG, [EARTH; 2]));
    break_support(&mut app, COL);
    run(&mut app, 80);
    assert!(!broken(&app));
    assert_eq!(
        standing(&app),
        [(COL, 1), (COL + 1, 1), (COL, 2), (COL + 1, 2)]
    );
}

#[test]
fn a_falling_crate_kills_whoever_stands_under_either_half() {
    for half in [0, 1] {
        let mut app = blocks(&level(SMALL, [EARTH; 2]));
        let x = (COL + half) as f32 * TILE + if half == 0 { -6.0 } else { 6.0 };
        let mook = spawn_mook(&mut app, Vec2::new(x, TILE * 0.5), 1);
        break_support(&mut app, COL);
        run(&mut app, 80);
        assert!(app.world().get_entity(mook).is_err(), "half {half}");
    }
}
