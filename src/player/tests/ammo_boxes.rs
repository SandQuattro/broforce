//! Special ammo in crates (`Map.woodBlockCount`, `CrateBlock`, `DoodadCrate`)
//! and the box that a broken one throws out (`Pickupable`).

use super::barrels::{count, grid, push_until, rolled_to, shelf, wait_until};
use super::*;
use crate::ammo_box::{AmmoBox, run_ammo_boxes};
use crate::level::{Doodad, LevelMeta};
use crate::terrain::{
    AMMO_CRATE, FallingBlock, Rolled, RollingBarrel, TerrainHealth, WIDE_AMMO_CRATE,
    damage_terrain_cell, update_block_collapse,
};
use crate::villagers::{Bubble, run_bubbles};

const CRATE: u8 = 18;
const EARTH: u8 = 1;
const RAMBRO: usize = 0;
const BROLANDER: usize = 31;
/// Where the hero of `bro_app` stands.
const HERO: Vec2 = Vec2::new(48.0, 8.0);

/// A level 50 cells wide with crates in `rows`, all along, and wide crates of
/// these variations in the row above them.
fn level(rows: std::ops::Range<usize>, wide: &[i32]) -> LevelData {
    let (width, height) = (50, 12);
    let mut raw = vec![vec![0; width]; height];
    for row in &mut raw[rows.clone()] {
        row.fill(CRATE);
    }
    let doodads = wide.iter().enumerate().map(|(i, &variation)| Doodad {
        x: i as i32 * 2,
        y: rows.end as i32,
        dtype: 46,
        variation,
    });
    LevelData {
        width,
        height,
        spawn_tile: (1, 1),
        meta: LevelMeta {
            ammo_crates: true,
            ..default()
        },
        fg_lines: vec![],
        bg_lines: vec![],
        raw_back: vec![vec![0; width]; height],
        raw_terrain: raw,
        doodads: doodads.collect(),
        triggers: vec![],
        ..default()
    }
}

/// The crates with ammo in them, and the wide ones, when the count of the
/// crates starts at `first`.
fn hidden(level: &LevelData, first: u32) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut grid = TerrainGrid::from_level(level);
    grid.hide_ammo(level, first);
    let ammo = |(_, rolled): &(_, &Rolled)| rolled.variant == AMMO_CRATE;
    let mut cells: Vec<_> = grid.rolled.iter().filter(ammo).map(|(&c, _)| c).collect();
    cells.sort_unstable();
    let wide = grid.crates.iter().filter(|w| w.look == WIDE_AMMO_CRATE);
    (cells, wide.map(|w| w.doodad).collect())
}

#[test]
fn every_twenty_third_crate_of_a_level_holds_ammo() {
    assert_eq!(hidden(&level(0..1, &[]), 0).0, [(22, 0), (45, 0)]);
    assert_eq!(hidden(&level(0..1, &[]), 144).0, [(16, 0), (39, 0)]);
    // They are counted column by column, from below.
    assert_eq!(hidden(&level(0..2, &[]), 0).0[0], (11, 0));
    // `woodBlockCount += x * y % 8`, which is 6 for the first one here.
    assert_eq!(hidden(&level(1..2, &[]), 0).0, [(22, 1), (39, 1)]);
}

#[test]
fn every_eleventh_small_wide_crate_holds_ammo() {
    // Only `Doodad Small Crate 1` is ever one of them, or counts.
    let mut wide = vec![1; 24];
    wide[3] = 0;
    wide[7] = 2;
    wide[8] = 3;
    assert_eq!(hidden(&level(0..0, &wide), 0).1, [13]);
    // The 50 ordinary ones are counted first.
    assert_eq!(hidden(&level(0..1, &wide), 0).1, [5, 18]);
}

#[test]
fn a_level_may_have_no_ammo_in_its_crates() {
    let mut level = level(0..4, &[1; 24]);
    level.meta.ammo_crates = false;
    assert_eq!(hidden(&level, 0), (vec![], vec![]));
}

#[test]
fn the_first_levels_of_the_campaign_have_no_ammo_in_their_crates() {
    let root = crate::assets::local_assets_dir();
    let without: Vec<_> = (crate::level::CAMPAIGN_MISSIONS.iter().enumerate())
        .filter(|&(i, _)| !crate::level::load_mission_level(&root, i).meta.ammo_crates)
        .map(|(_, mission)| mission.id)
        .collect();
    assert_eq!(
        without,
        [
            "level1a",
            "level1",
            "level2b",
            "level2",
            "level_trucks",
            "level_panama_prelude",
            "level_covert_ammo",
            "level_covert_macbrover",
            "level_covert_mech",
            "level_covert_timebro",
            "level_covert_alien",
        ]
    );
}

/// The hero at [`HERO`], who has no ammo, in a hall with a floor in row 0.
fn armoury(bro: usize) -> App {
    let mut app = bro_app(bro);
    app.add_systems(
        Update,
        (run_ammo_boxes, run_bubbles).chain().after(update_player),
    );
    set_ammo(&mut app, 0);
    app
}

fn set_ammo(app: &mut App, ammo: u8) {
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>();
    hero.single_mut(world).unwrap().special_ammo = ammo;
}

fn ammo(app: &mut App) -> u8 {
    player_full(app).0.special_ammo
}

/// A crate broke at `at`.
fn spill(app: &mut App, at: Vec2) {
    app.world_mut()
        .resource_mut::<TerrainGrid>()
        .spilled
        .push((at, crate::ammo_box::SupplyDrop::Standard));
}

fn wait(app: &mut App, frames: usize) {
    for _ in 0..frames {
        step_app(app, PlayerInput::default());
    }
}

fn boxes(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut boxes = world.query_filtered::<&Transform, With<AmmoBox>>();
    let at = boxes.iter(world).map(|tf| tf.translation.truncate());
    at.collect()
}

/// Sizes of the bubbles that are seen.
fn bubbles(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut bubbles = world.query_filtered::<(&Sprite, &Visibility), With<Bubble>>();
    let seen = bubbles
        .iter(world)
        .filter(|(_, v)| **v != Visibility::Hidden);
    seen.map(|(s, _)| s.custom_size.unwrap().x).collect()
}

fn heard(app: &App, sound: Sfx) -> bool {
    let sounds = app.world().resource::<Messages<Sfx>>();
    sounds.iter_current_update_messages().any(|&s| s == sound)
}

#[test]
fn a_box_flies_up_out_of_the_crate_and_comes_to_rest() {
    let mut app = armoury(RAMBRO);
    spill(&mut app, Vec2::new(160.0, 32.0));
    wait(&mut app, 1);
    assert!(heard(&app, Sfx::AmmoLaunch));
    assert!(app.world().resource::<TerrainGrid>().spilled.is_empty());
    // 200 px/s against 700 px/s^2.
    wait(&mut app, 17);
    let [top] = boxes(&mut app)[..] else {
        panic!("one box");
    };
    assert!((58.0..62.0).contains(&top.y), "{top}");
    wait(&mut app, 100);
    // Its radius is 8.
    assert_eq!(boxes(&mut app), [Vec2::new(160.0, 16.0)]);
}

#[test]
fn a_box_falls_after_a_moment_when_its_ground_is_gone() {
    let mut app = armoury(RAMBRO);
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][10] = EARTH;
    spill(&mut app, Vec2::new(160.0, 64.0));
    wait(&mut app, 120);
    assert_eq!(boxes(&mut app)[0].y, 64.0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][10] = 0;
    // `shakeTime` 0.23 runs out in a third of a second.
    wait(&mut app, 15);
    assert_eq!(boxes(&mut app)[0].y, 64.0);
    wait(&mut app, 120);
    assert_eq!(boxes(&mut app), [Vec2::new(160.0, 16.0)]);
}

#[test]
fn a_box_that_leaves_the_map_is_gone() {
    let mut app = armoury(RAMBRO);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][10] = 0;
    spill(&mut app, Vec2::new(160.0, 16.0));
    wait(&mut app, 120);
    assert!(boxes(&mut app).is_empty());
}

#[test]
fn the_hero_takes_a_box_and_all_his_ammo_is_back() {
    let mut app = armoury(RAMBRO);
    spill(&mut app, HERO + Vec2::new(11.0, 8.0));
    // `pickupDelay` 0.3, and it is in the air above him.
    wait(&mut app, 17);
    assert_eq!(ammo(&mut app), 0);
    let mut taken = false;
    for _ in 0..90 {
        wait(&mut app, 1);
        taken |= heard(&app, Sfx::AmmoTaken);
        if taken {
            break;
        }
    }
    assert!(taken);
    assert!(boxes(&mut app).is_empty());
    let full = starting_ammo(bro_defs::by_id(RAMBRO).unwrap());
    assert_eq!(ammo(&mut app), full);
    wait(&mut app, 12);
    assert_eq!(bubbles(&mut app), [64.0]);
}

#[test]
fn a_box_out_of_reach_stays() {
    let mut app = armoury(RAMBRO);
    spill(&mut app, HERO + Vec2::new(13.0, 8.0));
    wait(&mut app, 120);
    assert_eq!(boxes(&mut app).len(), 1);
    assert_eq!(ammo(&mut app), 0);
}

#[test]
fn a_hero_with_all_his_ammo_leaves_the_box() {
    let mut app = armoury(RAMBRO);
    let full = starting_ammo(bro_defs::by_id(RAMBRO).unwrap());
    set_ammo(&mut app, full);
    spill(&mut app, HERO + Vec2::new(0.0, 8.0));
    wait(&mut app, 120);
    assert_eq!(boxes(&mut app).len(), 1);
    assert_eq!(bubbles(&mut app), [32.0]);
    set_ammo(&mut app, full - 1);
    wait(&mut app, 2);
    assert!(boxes(&mut app).is_empty());
    assert_eq!(ammo(&mut app), full);
}

#[test]
fn a_box_gives_brolander_one_charge() {
    let mut app = armoury(BROLANDER);
    spill(&mut app, HERO + Vec2::new(0.0, 8.0));
    wait(&mut app, 120);
    assert!(boxes(&mut app).is_empty());
    assert_eq!(ammo(&mut app), 1);
    // `enemiesSlain += enemiesSlainPerPowerValue`.
    assert_eq!(buffs(&app).brolander.kills, 5);
}

const ROW: usize = 5;
const COL: usize = 4;

/// The hero left of a crate on a shelf that ends in the column `edge`.
fn crate_on_shelf(edge: usize, variant: usize) -> App {
    let mut app = shelf(CRATE, edge, 0, |grid| {
        if variant == AMMO_CRATE {
            grid.rolled.insert((COL, ROW), Rolled { variant, turns: 0 });
        }
    });
    app.add_systems(Update, update_block_collapse.after(update_player));
    app
}

fn hit(app: &mut App, col: usize) {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col, ROW, 99);
        });
}

fn spilled(app: &App) -> Vec<Vec2> {
    grid(app).spilled.iter().map(|&(at, _)| at).collect()
}

fn center(col: usize) -> Vec2 {
    Vec2::new(col as f32, ROW as f32) * TILE
}

#[test]
fn only_a_crate_with_ammo_throws_a_box_out() {
    for (variant, thrown) in [(0, vec![]), (AMMO_CRATE, vec![center(COL)])] {
        let mut app = crate_on_shelf(30, variant);
        hit(&mut app, COL);
        assert_eq!(spilled(&app), thrown);
    }
}

#[test]
fn a_crate_keeps_its_ammo_when_it_rolls() {
    let mut app = crate_on_shelf(30, AMMO_CRATE);
    push_until(&mut app, "the crate rolls", rolled_to(COL + 1, CRATE));
    assert_eq!(spilled(&app), []);
    hit(&mut app, COL + 1);
    assert_eq!(spilled(&app), [center(COL + 1)]);
}

#[test]
fn a_crate_that_is_shot_while_it_rolls_throws_its_box_out() {
    let mut app = crate_on_shelf(30, AMMO_CRATE);
    push_until(&mut app, "the crate rolls", |app| {
        count::<RollingBarrel>(app) == 1
    });
    let world = app.world_mut();
    let mut rolling = world.query_filtered::<&Transform, With<RollingBarrel>>();
    let at = *rolling.single(world).unwrap();
    let shot = Bullet {
        vel: Vec2::ZERO,
        life: 1.0,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    world.spawn((shot, at));
    wait(&mut app, 2);
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
    assert_eq!(spilled(&app).len(), 1);
}

#[test]
fn a_crate_that_falls_throws_its_box_out_below() {
    // Off the edge, and when its ground breaks.
    for is_pushed in [true, false] {
        let mut app = crate_on_shelf(COL, AMMO_CRATE);
        if is_pushed {
            push_until(&mut app, "the crate falls", |app| {
                count::<FallingBlock>(app) == 1
            });
        } else {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            grid.collapse_cell(COL, ROW - 1);
            wait_until(&mut app, "the crate falls", |app| {
                count::<FallingBlock>(app) == 1
            });
        }
        assert_eq!(spilled(&app), []);
        wait_until(&mut app, "the crate breaks", |app| {
            count::<FallingBlock>(app) == 0
        });
        let [at] = spilled(&app)[..] else {
            panic!("one box");
        };
        assert_eq!(at.x, center(COL + usize::from(is_pushed)).x);
        assert!(at.y < 24.0, "{at}");
    }
}

#[test]
fn the_box_of_a_wide_crate_comes_out_of_its_middle() {
    let level = level(0..1, &[1, 1]);
    let mut grid = TerrainGrid::from_level(&level);
    grid.crates[1].look = WIDE_AMMO_CRATE;
    for col in [0, 3] {
        grid.collapse_cell(col, 1);
    }
    // `ammoXOffset` 8.
    assert_eq!(
        grid.spilled,
        [(Vec2::new(40.0, 16.0), crate::ammo_box::SupplyDrop::Standard)]
    );
}
