//! `Block.SetAlight_Local`, `Burn`, and `RunBurnLogic`, and the flames of the wrecks.

use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, idle};
use super::hanging::hall;
use super::soldiers::extra;
use super::*;
use crate::block_fires::{Ignition, burn_blocks, kindle};
use crate::cutscene::CutsceneState;
use crate::doodads::{Blaze, Mook, MookKind, burn_units};
use crate::eggs::{ACID_EGG, EGG};
use crate::level::BiomeTheme;
use crate::terrain::{HEAVY, Rolled, SANDBAG, SMALL_CAGE, TYRE, WideCrate};
use crate::vehicles::{blow_up, wreck_at};
use std::collections::BTreeSet;

pub(super) const EARTH: u8 = 1;
pub(super) const BRICK: u8 = 2;
pub(super) const BRIDGE: u8 = 4;
const GIRDERS: u8 = 5;
const SLAB: u8 = 12;
pub(super) const BARREL: u8 = 16;
const TANK: u8 = 17;
pub(super) const CRATE: u8 = 18;
const ROOF: u8 = 20;
const THATCH: u8 = 32;
const METAL_BRIDGE: u8 = 61;

pub(super) type Cell = (usize, usize);

/// Blocks above the ground in row 0. The hero is far from them.
pub(super) fn yard(blocks: &[(Cell, u8)]) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (burn_blocks, burn_units)
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    let mut grid = TerrainGrid {
        width: 40,
        height: 12,
        cells: vec![vec![0; 40]; 12],
        back: vec![vec![0; 40]; 12],
        ..default()
    };
    grid.cells[0].fill(EARTH);
    for &((x, y), raw) in blocks {
        grid.cells[y][x] = raw;
    }
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    place_hero(&mut app, at(3, 1));
    app
}

fn crates(cols: std::ops::Range<usize>) -> Vec<(Cell, u8)> {
    cols.map(|x| ((x, 1), CRATE)).collect()
}

/// Flames that touch only this cell.
fn light(app: &mut App, (x, y): Cell) {
    let middle = Vec2::new(x as f32, y as f32) * TILE;
    let blaze = Blaze::of_mooks(6.0).lighting_blocks();
    app.world_mut().spawn(blaze.at(middle));
    step_app(app, idle());
}

/// `at` in blocks.
fn ignite(app: &mut App, fire: Ignition, (x, y): (f32, f32)) {
    app.world_mut().spawn(fire.at(Vec2::new(x, y) * TILE));
    step_app(app, idle());
}

fn wreck(app: &mut App, at: Vec2) {
    let blast = move |mut commands: Commands, mut fb: PlayerFeedback| {
        blow_up(&mut commands, &mut fb, wreck_at(at));
    };
    bevy::ecs::system::RunSystemOnce::run_system_once(app.world_mut(), blast).unwrap();
    step_app(app, idle());
}

/// The columns above which flames rise within `seconds`.
pub(super) fn flames(app: &mut App, seconds: f32) -> BTreeSet<usize> {
    let mut cols = BTreeSet::new();
    for _ in 0..(seconds * 60.0).round() as usize {
        app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
        step_app(app, idle());
        let events = app.world().resource::<Messages<VfxEvent>>();
        cols.extend(events.iter_current_update_messages().filter_map(|event| {
            let VfxEvent::FlamePuff { pos } = event else {
                return None;
            };
            Some((pos.x / TILE).round() as usize)
        }));
    }
    cols
}

pub(super) fn grid(app: &App) -> &TerrainGrid {
    app.world().resource::<TerrainGrid>()
}

pub(super) fn hp(app: &mut App, (x, y): Cell) -> &mut i32 {
    &mut app
        .world_mut()
        .resource_mut::<TerrainHealth>()
        .into_inner()
        .hp[y][x]
}

/// `BurnUnitsAround_NotNetworked(this, -1, 1, 64f, …)`: soldiers do not burn soldiers.
#[test]
fn a_wreck_burns_the_aliens_around_it() {
    for (kind, away, burns) in [
        (MookKind::AlienMelter, 70.0, true),
        (MookKind::AlienMelter, 74.0, false),
        (MookKind::Regular, 60.0, false),
    ] {
        let mut app = yard(&[]);
        let unit = enemy(&mut app, kind, at(20, 1), false);
        wreck(&mut app, at(20, 1) - Vec2::X * away);
        assert_eq!(extra(&app, unit).burning > 0.0, burns, "{kind:?} {away}");
    }
}

/// `range / 1.5` of `Physics.OverlapSphere`.
#[test]
fn a_wreck_sets_the_blocks_around_it_alight() {
    for (block, gap, burns) in [
        (CRATE, 42.0, true),
        (CRATE, 43.5, false),
        (EARTH, 10.0, false),
    ] {
        let mut app = yard(&[((20, 1), block)]);
        let edge = Vec2::new(20.0 * TILE - 8.0, TILE);
        wreck(&mut app, edge - Vec2::X * gap);
        let cols = flames(&mut app, 0.5);
        assert_eq!(cols.contains(&20), burns, "{block} {gap}: {cols:?}");
        assert!(cols.iter().all(|&col| col == 20), "{cols:?}");
    }
}

/// `flamable` of the prefabs in the themes.
#[test]
fn wood_and_fuel_burn_and_stone_does_not() {
    use BiomeTheme::{BurningJungle, City, Forest, Hell, Jungle};
    let all = [Jungle, City, BurningJungle, Forest, Hell];
    let not = |theme: BiomeTheme| all.into_iter().filter(|&t| t != theme).collect();
    let cases: [(u8, Vec<BiomeTheme>); 15] = [
        (CRATE, all.to_vec()),
        (SMALL_CAGE, all.to_vec()),
        (TYRE, all.to_vec()),
        (ROOF, all.to_vec()),
        (TANK, all.to_vec()),
        (BRIDGE, not(City)),
        (GIRDERS, not(Forest)),
        (THATCH, not(Forest)),
        (EARTH, vec![]),
        (BRICK, vec![]),
        (SLAB, vec![]),
        (BARREL, vec![]),
        (METAL_BRIDGE, vec![]),
        (SANDBAG, vec![]),
        (HEAVY, vec![]),
    ];
    for (block, themes) in cases {
        for theme in all {
            let mut app = yard(&[((20, 1), block)]);
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            (grid.theme, grid.is_city) = (theme, theme == City);
            light(&mut app, (20, 1));
            let burns = !flames(&mut app, 0.3).is_empty();
            assert_eq!(burns, themes.contains(&theme), "{block} in {theme:?}");
        }
    }
    // Oil and acid.
    for variant in [1, 2] {
        let mut app = yard(&[((20, 1), BARREL)]);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.rolled.insert((20, 1), Rolled { variant, turns: 0 });
        light(&mut app, (20, 1));
        assert!(!flames(&mut app, 0.3).is_empty(), "{variant}");
    }
}

/// `burnTime` of 4 s and `burnDamage` of 1.
#[test]
fn a_lone_crate_outlives_its_fire() {
    let mut app = yard(&crates(20..21));
    light(&mut app, (20, 1));
    app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
    let mut puffs = 0;
    for _ in 0..60 {
        step_app(&mut app, idle());
        let events = app.world().resource::<Messages<VfxEvent>>();
        let is_flame = |event: &&VfxEvent| matches!(event, VfxEvent::FlamePuff { .. });
        puffs += events
            .iter_current_update_messages()
            .filter(is_flame)
            .count();
    }
    assert!((18..=20).contains(&puffs), "{puffs}");
    assert_eq!(flames(&mut app, 2.9).len(), 1);
    assert_eq!(*hp(&mut app, (20, 1)), 2);
    flames(&mut app, 0.2);
    assert_eq!(*hp(&mut app, (20, 1)), 1);
    assert_eq!(flames(&mut app, 1.0).len(), 0);
    // `burnDamage == 0`: it does not catch fire again.
    light(&mut app, (20, 1));
    assert_eq!(flames(&mut app, 5.0).len(), 0);
    assert_eq!(*hp(&mut app, (20, 1)), 1);
}

/// `BurnBlocksAround` after 1 s and every 3 s from then on, and `BurnCollapsePoint`.
#[test]
fn neighbours_burn_each_other_down() {
    for (block, health, falls_at) in [
        (CRATE, 2, [10.0, 13.0]),
        (CRATE, 1, [1.0, 4.0]),
        (BRIDGE, 1, [7.0, 10.0]),
    ] {
        let mut app = yard(&[((20, 1), block), ((21, 1), block)]);
        for x in [20, 21] {
            *hp(&mut app, (x, 1)) = health;
        }
        let middle = Vec2::new(20.5, 1.0) * TILE;
        let blaze = Blaze::of_mooks(6.0).lighting_blocks();
        app.world_mut().spawn(blaze.at(middle));
        step_app(&mut app, idle());
        let mut time = 0.0;
        for (left, falls) in [(1, falls_at[0]), (0, falls_at[1])] {
            flames(&mut app, falls - 0.1 - time);
            let standing = |app: &App| {
                let cells = &grid(app).cells[1];
                cells.iter().filter(|&&raw| raw == block).count()
            };
            assert_eq!(standing(&app), left + 1, "{block} {health} before {falls}");
            flames(&mut app, 0.2);
            assert_eq!(standing(&app), left, "{block} {health} after {falls}");
            time = falls + 0.1;
        }
        assert_eq!(flames(&mut app, 0.5).len(), 0);
    }
}

/// `BurnCollapsePoint` of a `FallingBlock` counts from its `health`, not from its
/// `collapseHealthPoint`.
#[test]
fn burning_roofs_come_loose() {
    let mut app = yard(&[((20, 4), ROOF), ((21, 4), ROOF)]);
    for x in [20, 21] {
        light(&mut app, (x, 4));
    }
    flames(&mut app, 0.9);
    let is_shaking = |app: &App| !grid(app).shaking.is_empty();
    assert!(!is_shaking(&app));
    flames(&mut app, 0.3);
    assert!(is_shaking(&app));
    // The second one gives way first, and does not burn any more.
    assert_eq!(flames(&mut app, 0.5), [20].into());
}

/// `Block.Burn` breaks a block when the flames of the ones around it are enough.
#[test]
fn flames_from_all_sides_break_a_crate_at_once() {
    let around = [(19, 3), (21, 3), (20, 2), (20, 4)];
    for (health, breaks) in [(1, true), (2, false)] {
        let mut blocks: Vec<_> = around.iter().map(|&cell| (cell, CRATE)).collect();
        blocks.push(((20, 3), CRATE));
        let mut app = yard(&blocks);
        *hp(&mut app, (20, 3)) = health;
        for cell in around {
            light(&mut app, cell);
        }
        flames(&mut app, 0.9);
        assert_eq!(grid(&app).cells[3][20], CRATE);
        flames(&mut app, 0.2);
        let is_broken = grid(&app).cells[3][20] == 0;
        assert_eq!(is_broken, breaks, "{health}");
    }
}

#[test]
fn the_fire_goes_from_crate_to_crate() {
    let mut app = yard(&crates(18..24));
    light(&mut app, (20, 1));
    assert_eq!(flames(&mut app, 0.9), [20].into());
    assert_eq!(flames(&mut app, 0.9), [19, 20, 21].into());
    assert_eq!(flames(&mut app, 0.9), [18, 19, 20, 21, 22].into());
    assert_eq!(flames(&mut app, 0.9), [18, 19, 20, 21, 22, 23].into());
}

/// `burnTime` of 8 s.
#[test]
fn a_crate_that_a_neighbour_sets_alight_burns_longer() {
    let mut app = yard(&crates(20..22));
    light(&mut app, (20, 1));
    flames(&mut app, 1.1);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][20] = 0;
    assert_eq!(flames(&mut app, 7.6), [21].into());
    assert_eq!(*hp(&mut app, (21, 1)), 2);
    flames(&mut app, 0.4);
    assert_eq!(*hp(&mut app, (21, 1)), 1);
    assert_eq!(flames(&mut app, 0.5).len(), 0);
}

/// `SetAlight_Local` waits until the fire is out, and `BarrelBlock.Burn` does not.
#[test]
fn fuel_goes_off_after_the_fire_or_by_a_burning_neighbour() {
    let is_lit = |app: &App| !grid(app).lit_barrels.is_empty();
    let mut app = yard(&[((20, 1), TANK)]);
    light(&mut app, (20, 1));
    flames(&mut app, 3.9);
    assert!(!is_lit(&app));
    flames(&mut app, 0.2);
    assert!(is_lit(&app));
    for fuel in [TANK, BARREL] {
        let mut app = yard(&[((20, 1), CRATE), ((21, 1), fuel)]);
        light(&mut app, (20, 1));
        flames(&mut app, 0.9);
        assert!(!is_lit(&app), "{fuel}");
        flames(&mut app, 0.2);
        assert!(is_lit(&app), "{fuel}");
    }
}

/// `BurnUnitsAround_Local(this, 5, 1, 12f, x, y + 8f)` every 0.25 s.
#[test]
fn a_burning_crate_sets_everyone_on_it_alight() {
    for (kind, dx, burns) in [
        (MookKind::Regular, 0.0, true),
        (MookKind::AlienMelter, 0.0, true),
        (MookKind::Regular, 18.0, true),
        (MookKind::Regular, 22.0, false),
    ] {
        let mut app = yard(&crates(18..23));
        let place = at(20, 2) + Vec2::X * dx;
        let unit = enemy(&mut app, kind, place, false);
        app.world_mut().get_mut::<Mook>(unit).unwrap().stun = 9.0;
        light(&mut app, (20, 1));
        flames(&mut app, 0.2);
        assert!(extra(&app, unit).burning <= 0.0, "{kind:?} {dx}");
        flames(&mut app, 0.1);
        let is_burning = extra(&app, unit).burning > 0.0;
        assert_eq!(is_burning, burns, "{kind:?} {dx}");
    }
}

/// The flames are on top of the block, and reach only the tall ones under it.
#[test]
fn a_burning_crate_burns_those_who_are_tall_enough_below_it() {
    for (kind, burns) in [(MookKind::HellBoomer, true), (MookKind::Grenadier, false)] {
        let mut app = yard(&[((20, 2), CRATE)]);
        let unit = enemy(&mut app, kind, at(20, 1), false);
        light(&mut app, (20, 2));
        flames(&mut app, 0.4);
        assert_eq!(extra(&app, unit).burning > 0.0, burns, "{kind:?}");
    }
}

/// `DoodadCrate.CreateFlames` and `BurnSurroundingBlocks`.
#[test]
fn a_wide_crate_burns_as_one_block() {
    const LOOK: usize = 1;
    for lit in [20, 21] {
        let mut app = yard(&[((19, 1), CRATE), ((22, 1), CRATE)]);
        let wide = WideCrate::new(0, LOOK, (20, 1));
        let mut terrain = app.world_mut().resource_mut::<TerrainGrid>();
        assert!(terrain.stand_crate(wide));
        light(&mut app, (lit, 1));
        assert_eq!(flames(&mut app, 0.9), [20, 21].into(), "{lit}");
        assert_eq!(flames(&mut app, 0.5), [19, 20, 21, 22].into(), "{lit}");
    }
    let stand = |cols: &[usize]| {
        let mut app = yard(&[]);
        for &col in cols {
            let wide = WideCrate::new(0, LOOK, (col, 1));
            let mut terrain = app.world_mut().resource_mut::<TerrainGrid>();
            assert!(terrain.stand_crate(wide));
        }
        app
    };
    // It does not burn itself, whichever half the flames touch.
    for lit in [20, 21] {
        let mut app = stand(&[20]);
        light(&mut app, (lit, 1));
        flames(&mut app, 10.0);
        assert_eq!(grid(&app).crates.len(), 1, "{lit}");
    }
    // `health` of 1.
    let mut app = stand(&[20, 22]);
    light(&mut app, (20, 1));
    light(&mut app, (22, 1));
    flames(&mut app, 0.9);
    assert_eq!(grid(&app).crates.len(), 2);
    flames(&mut app, 0.2);
    assert_eq!(grid(&app).crates.len(), 1);
}

#[test]
fn a_broken_block_does_not_burn_on() {
    let mut app = yard(&crates(20..21));
    light(&mut app, (20, 1));
    assert_eq!(flames(&mut app, 0.5).len(), 1);
    let mut set = |raw: u8| {
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][20] = raw;
        flames(&mut app, 0.5).len()
    };
    assert_eq!(set(0), 0);
    // Another crate has fallen there.
    assert_eq!(set(CRATE), 0);
    for _ in 0..2 {
        light(&mut app, (20, 1));
        assert_eq!(flames(&mut app, 5.0).len(), 1);
        let mut terrain = app.world_mut().resource_mut::<TerrainGrid>();
        terrain.cells[1][20] = 0;
        flames(&mut app, 0.1);
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][20] = CRATE;
    }
}

#[test]
fn a_fire_waits_for_the_end_of_a_cutscene() {
    let mut app = yard(&crates(20..21));
    app.init_resource::<CutsceneState>();
    light(&mut app, (20, 1));
    let mut set = |active: bool, seconds: f32| {
        app.world_mut().resource_mut::<CutsceneState>().active = active;
        flames(&mut app, seconds).len()
    };
    assert_eq!(set(true, 5.0), 0);
    assert_eq!(set(false, 3.8), 1);
    assert_eq!(*hp(&mut app, (20, 1)), 2);
}

/// `BurnGround_Local`: 24 rays from the middle of a cell, and each finds one block.
#[test]
fn rays_of_fire_end_in_the_first_block() {
    for (range, cols, burning) in [
        (57.0, vec![24], vec![24]),
        (55.0, vec![24], vec![]),
        (64.0, vec![23, 24], vec![23]),
        (15.0, vec![19, 21], vec![19, 21]),
        // It does not see the block that it begins in.
        (15.0, vec![20], vec![]),
        (15.0, vec![20, 21, 22], vec![21]),
    ] {
        // Far above the ground.
        let blocks: Vec<_> = cols.iter().map(|&x| ((x, 5), CRATE)).collect();
        let mut app = yard(&blocks);
        ignite(&mut app, Ignition::Rays(range), (20.3, 4.6));
        let cols: Vec<_> = flames(&mut app, 0.5).into_iter().collect();
        assert_eq!(cols, burning, "{range}");
    }
}

/// `ForceBurn` of a block that is hit by many rays.
#[test]
fn rays_of_fire_light_a_block_once() {
    let mut app = yard(&[((21, 5), CRATE)]);
    ignite(&mut app, Ignition::Rays(15.0), (20.0, 5.0));
    // `burnTime` of 6 to 10 s.
    assert_eq!(flames(&mut app, 5.9).len(), 1);
    assert_eq!(*hp(&mut app, (21, 5)), 2);
    flames(&mut app, 4.2);
    assert_eq!(*hp(&mut app, (21, 5)), 1);
    assert_eq!(flames(&mut app, 0.5).len(), 0);
}

/// `RunBurnLogic` of what is not `flamable`.
#[test]
fn stone_burns_by_force_and_stays_whole() {
    for block in [EARTH, BRICK, METAL_BRIDGE] {
        let mut app = yard(&[((20, 5), block), ((21, 5), CRATE)]);
        let health = *hp(&mut app, (20, 5));
        let unit = enemy(&mut app, MookKind::Regular, at(20, 6), false);
        app.world_mut().get_mut::<Mook>(unit).unwrap().stun = 9.0;
        ignite(&mut app, Ignition::Rays(15.0), (19.0, 5.0));
        assert_eq!(flames(&mut app, 0.5), [20].into(), "{block}");
        assert!(extra(&app, unit).burning > 0.0, "{block}");
        // It passes the fire on.
        assert_eq!(flames(&mut app, 0.7), [20, 21].into(), "{block}");
        flames(&mut app, 10.0);
        assert!(!flames(&mut app, 0.5).contains(&20), "{block}");
        assert_eq!(grid(&app).cells[5][20], block);
        assert_eq!(*hp(&mut app, (20, 5)), health, "{block}");
    }
}

/// `burnTime += 6f + random.value * 4f`, and `BurnCollapsePoint`.
#[test]
fn more_and_more_fire_breaks_even_stone() {
    let mut app = yard(&[((20, 5), EARTH)]);
    for _ in 0..15 {
        ignite(&mut app, Ignition::Rays(15.0), (19.0, 5.0));
    }
    assert_eq!(grid(&app).cells[5][20], EARTH);
    ignite(&mut app, Ignition::Rays(15.0), (19.0, 5.0));
    assert_eq!(grid(&app).cells[5][20], 0);
    let mut app = yard(&[((20, 5), EARTH)]);
    for _ in 0..3 {
        ignite(&mut app, Ignition::Rays(15.0), (19.0, 5.0));
    }
    flames(&mut app, 17.8);
    assert_eq!(flames(&mut app, 0.1).len(), 1);
    flames(&mut app, 12.0);
    assert_eq!(flames(&mut app, 0.5).len(), 0);
}

/// `BurnLargeObjects`: `DamageType.Fire` within 7 px.
#[test]
fn fire_wears_down_stone_and_lights_wood() {
    let mut app = yard(&[((20, 5), EARTH)]);
    ignite(&mut app, Ignition::Lick(4), (20.0, 5.0));
    assert_eq!(*hp(&mut app, (20, 5)), 1);
    assert_eq!(flames(&mut app, 0.5).len(), 0);
    ignite(&mut app, Ignition::Lick(4), (20.0, 5.0));
    assert_eq!(grid(&app).cells[5][20], 0);

    // `burnTime` of 8 s, and `burnDamage` of 4.
    let mut app = yard(&[((20, 5), CRATE)]);
    ignite(&mut app, Ignition::Lick(4), (20.0, 5.0));
    assert_eq!(flames(&mut app, 0.9).len(), 1);
    assert_eq!(*hp(&mut app, (20, 5)), 2);
    // `BurnCollapsePoint() - 2` is 4.
    flames(&mut app, 6.9);
    assert_eq!(grid(&app).cells[5][20], CRATE);
    flames(&mut app, 0.3);
    assert_eq!(grid(&app).cells[5][20], 0);
    // `BurnCollapsePoint` is 6.
    let mut app = yard(&[((20, 5), CRATE)]);
    ignite(&mut app, Ignition::Lick(7), (20.0, 5.0));
    assert_eq!(grid(&app).cells[5][20], 0);

    for (gap, burns) in [(6.5, true), (7.5, false)] {
        let mut app = yard(&[((20, 5), CRATE)]);
        ignite(&mut app, Ignition::Lick(1), (20.5 + gap / TILE, 5.0));
        assert_eq!(flames(&mut app, 0.5).len(), usize::from(burns), "{gap}");
    }
}

/// `BurnBlocksAround`: rays of 9 px.
#[test]
fn fire_in_a_cell_lights_the_blocks_at_its_sides() {
    for is_forced in [false, true] {
        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, 1),
            (1, -1),
            (0, 0),
        ] {
            let cell = ((20 + dx) as usize, (5 + dy) as usize);
            let mut app = yard(&[(cell, CRATE)]);
            ignite(&mut app, Ignition::Beside { is_forced }, (20.0, 5.0));
            let is_side = (dx == 0) != (dy == 0);
            assert_eq!(!flames(&mut app, 0.5).is_empty(), is_side, "{dx} {dy}");
        }
        let mut app = yard(&[((21, 5), EARTH)]);
        ignite(&mut app, Ignition::Beside { is_forced }, (20.0, 5.0));
        let cols = flames(&mut app, 0.5);
        assert_eq!(cols.contains(&21), is_forced);
        assert_eq!(*hp(&mut app, (21, 5)), 5);
    }
}

/// `BurnDamageBlock`.
#[test]
fn fire_in_a_block_wears_it_down_and_lights_it() {
    let mut app = yard(&[((20, 5), EARTH), ((21, 5), EARTH)]);
    ignite(&mut app, Ignition::Block(2), (20.0, 5.0));
    assert_eq!(*hp(&mut app, (20, 5)), 3);
    assert_eq!(*hp(&mut app, (21, 5)), 5);
    assert_eq!(flames(&mut app, 0.5), [20].into());
    // What it has broken does not burn.
    let mut app = yard(&[((20, 5), EARTH)]);
    ignite(&mut app, Ignition::Block(5), (20.0, 5.0));
    assert_eq!(flames(&mut app, 0.5).len(), 0);
}

/// `AlienEggExplosive.SetAlight_Local`.
#[test]
fn a_blaze_starts_the_fuse_of_an_acid_egg() {
    for (raw, starts) in [(ACID_EGG, true), (EGG, false)] {
        let mut app = yard(&[((20, 1), raw)]);
        light(&mut app, (20, 1));
        assert_eq!(!grid(&app).lit_barrels.is_empty(), starts, "{raw}");
    }
}

/// `BarrelBlock.Burn` and `ForceBurn`: `explosionCounter = delayExplosionTime`.
#[test]
fn fire_sets_the_fuse_of_a_barrel_back() {
    const OIL: usize = 1;
    for (variant, fire, left) in [
        (OIL, Ignition::Rays(15.0), 1.0),
        (OIL, Ignition::Beside { is_forced: false }, 1.0),
        (OIL, Ignition::Lick(1), 1.0),
        (0, Ignition::Rays(15.0), 0.12),
        (0, Ignition::Beside { is_forced: false }, 0.12),
        // The red one is not `flamable`: that is an ordinary blow.
        (0, Ignition::Lick(1), 0.05),
    ] {
        let mut app = yard(&[((21, 5), BARREL)]);
        let mut terrain = app.world_mut().resource_mut::<TerrainGrid>();
        let rolled = Rolled { variant, turns: 0 };
        terrain.rolled.insert((21, 5), rolled);
        terrain.lit_barrels.insert((21, 5), 0.05);
        let x = match fire {
            Ignition::Lick(_) => 21.0,
            _ => 20.0,
        };
        ignite(&mut app, fire, (x, 5.0));
        assert_eq!(grid(&app).lit_barrels[&(21, 5)], left, "{variant} {fire:?}");
        assert_eq!(flames(&mut app, 0.5).len(), 0, "{variant} {fire:?}");
    }
}

/// `Block.Damage` by `DamageType.Fire`: how much of it is left for the ordinary way.
#[test]
fn only_what_cannot_burn_takes_the_damage_of_fire() {
    let mut app = yard(&[((20, 5), CRATE), ((21, 5), EARTH)]);
    let world = app.world_mut();
    world.resource_scope(|world, health: Mut<TerrainHealth>| {
        let mut terrain = world.resource_mut::<TerrainGrid>();
        assert_eq!(kindle(&mut terrain, &health, (21, 5), 3), 3);
        assert_eq!(kindle(&mut terrain, &health, (20, 5), 3), 0);
        assert_eq!(kindle(&mut terrain, &health, (20, 5), 3), 0);
        // All that it has gathered.
        assert_eq!(kindle(&mut terrain, &health, (20, 5), 3), 9);
    });
}

#[test]
fn new_fires_wait_for_the_end_of_a_cutscene_too() {
    let mut app = yard(&crates(20..21));
    app.init_resource::<CutsceneState>();
    app.world_mut().resource_mut::<CutsceneState>().active = true;
    ignite(&mut app, Ignition::Lick(1), (20.0, 1.0));
    assert_eq!(flames(&mut app, 1.0).len(), 0);
    app.world_mut().resource_mut::<CutsceneState>().active = false;
    assert_eq!(flames(&mut app, 0.5), [20].into());
}
