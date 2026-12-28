//! Water and slime that drip from the ceilings (`AddDripsToCeilingDoodad`).

use std::collections::{BTreeMap, HashMap, HashSet};

use super::city_props::doodad;
use super::*;
use crate::doodads::DoodadSprites;
use crate::drips::{Drip, drip_from_ceilings, wet_ceilings};
use crate::gore::{BloodDrop, fly_drops, spawn_gore};
use crate::hanging::cell_of;
use crate::level::Doodad;
use crate::vfx::VfxSprites;

const EFFECTS: u16 = 71;
const WATER: i32 = 0;
const SLIME: i32 = 1;
const CEILING: i32 = 7;
const WIDTH: usize = 54;

/// Rooms of 9 cells side by side, a doodad in the middle of each of them.
fn rooms(count: i32, row: i32, variation: i32) -> Vec<Doodad> {
    let middle = |room| doodad(EFFECTS, variation, 4 + 9 * room, row);
    (0..count).map(middle).collect()
}

fn cave(doodads: &[Doodad]) -> App {
    let mut app = bro_app(0);
    app.init_resource::<VfxSprites>();
    app.init_resource::<DoodadSprites>();
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.width = WIDTH;
        for (row, cells) in grid.cells.iter_mut().enumerate() {
            let is_solid = [0, CEILING as usize].contains(&row);
            *cells = vec![u8::from(is_solid); WIDTH];
        }
    }
    let systems = (drip_from_ceilings, spawn_gore, fly_drops);
    let systems = systems.chain().after(crate::doodads::apply_explosions);
    app.add_systems(Update, systems);
    let world = app.world_mut();
    world.resource_scope(|world, grid: Mut<TerrainGrid>| {
        wet_ceilings(&mut world.commands(), &grid, doodads);
    });
    world.flush();
    app
}

fn drips(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut drips = world.query_filtered::<&Transform, With<Drip>>();
    let places = drips.iter(world).map(|tf| tf.translation.truncate());
    places.collect()
}

/// The drops that are there now with their colours.
fn drops(app: &mut App) -> Vec<(Entity, Vec2, Color)> {
    let world = app.world_mut();
    let mut drops = world.query_filtered::<(Entity, &Transform, &Sprite), With<BloodDrop>>();
    let drops = drops.iter(world);
    drops
        .map(|(entity, tf, sprite)| (entity, tf.translation.truncate(), sprite.color))
        .collect()
}

/// Three of ten tries hit, and the cell in the middle has three of them.
#[test]
fn a_third_of_the_ceiling_drips() {
    let mut app = cave(&rooms(6, 5, WATER));
    let drips = drips(&mut app);
    assert!((10..=28).contains(&drips.len()), "{}", drips.len());
    let bottom = CEILING as f32 * TILE - 8.0;
    let mut cols: Vec<i32> = vec![];
    for at in drips {
        assert_eq!(at.y, bottom);
        let col = cell_of(at.x);
        assert!((-7.0..=6.0).contains(&(at.x - col as f32 * TILE)), "{at}");
        cols.push(col);
    }
    cols.sort();
    assert!(cols.windows(2).all(|pair| pair[0] < pair[1]), "{cols:?}");
    assert!((0..54).contains(&cols[0]) && *cols.last().unwrap() < 54);
}

/// The ray is 48 px long.
#[test]
fn only_a_low_ceiling_drips() {
    for (row, drips_there) in [(CEILING - 4, false), (CEILING - 3, true), (CEILING, false)] {
        let mut app = cave(&rooms(6, row, WATER));
        assert_eq!(!drips(&mut app).is_empty(), drips_there, "{row}");
    }
}

#[test]
fn a_drip_goes_with_its_block() {
    let mut app = cave(&rooms(6, 5, WATER));
    run_for(&mut app, 0.1, PlayerInput::default());
    let before = drips(&mut app);
    let gone = before[0];
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[CEILING as usize][cell_of(gone.x) as usize] = 0;
    run_for(&mut app, 0.1, PlayerInput::default());
    let after = drips(&mut app);
    assert_eq!(after.len(), before.len() - 1);
    assert!(!after.contains(&gone));
}

/// The times at which the drops of every column appear.
fn falls(app: &mut App, seconds: usize) -> BTreeMap<i32, Vec<(f32, f32)>> {
    let mut seen = HashSet::new();
    let mut times: BTreeMap<i32, Vec<(f32, f32)>> = BTreeMap::new();
    for frame in 0..seconds * 60 {
        step_app(app, PlayerInput::default());
        for (entity, at, _) in drops(app) {
            if seen.insert(entity) {
                let time = frame as f32 / 60.0;
                times.entry(cell_of(at.x)).or_default().push((time, at.x));
            }
        }
    }
    times
}

/// `delay`: from half a second to four seconds, and always the same for one drip.
#[test]
fn every_drip_has_its_own_pace() {
    let mut app = cave(&rooms(6, 5, WATER));
    let places = drips(&mut app);
    let falls = falls(&mut app, 20);
    assert_eq!(falls.len(), places.len());
    let mut paces = vec![];
    for fall in falls.values() {
        assert!((0.1..1.4).contains(&fall[0].0), "{fall:?}");
        let gaps: Vec<f32> = fall.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
        let pace = gaps.iter().sum::<f32>() / gaps.len() as f32;
        assert!(gaps.iter().all(|gap| (gap - pace).abs() < 0.04), "{gaps:?}");
        assert!((0.48..4.1).contains(&pace), "{pace}");
        assert!(fall.iter().all(|(_, x)| *x == fall[0].1));
        paces.push(pace);
    }
    paces.sort_by(f32::total_cmp);
    assert!(paces[0] < 1.5 && *paces.last().unwrap() > 2.5, "{paces:?}");
}

/// `IncreaseDripRate`: every further hit takes a second off, down to half a second.
#[test]
fn many_doodads_make_it_drip_faster() {
    let doodads: Vec<_> = (0..20).flat_map(|_| rooms(1, 5, WATER)).collect();
    let many: Vec<_> = (0..20)
        .map(|i| doodad(EFFECTS, WATER, 4 + i % 3, 5))
        .collect();
    for doodads in [doodads, many] {
        let mut app = cave(&doodads);
        let falls = falls(&mut app, 6);
        assert!(falls.len() <= 11);
        let fastest = falls.values().map(Vec::len).max().unwrap();
        assert!((9..=13).contains(&fastest), "{fastest}");
    }
}

/// Water ends on the ground (`collisionEnergyLoss` 10), slime jumps up once more and
/// spreads by 3 px.
#[test]
fn water_is_white_and_slime_is_green() {
    let floor = 8.0;
    for variation in [WATER, SLIME] {
        let mut app = cave(&rooms(6, 5, variation));
        let mut heights: HashMap<Entity, Vec<f32>> = HashMap::new();
        for _ in 0..600 {
            step_app(&mut app, PlayerInput::default());
            for (entity, at, color) in drops(&mut app) {
                let [r, g, b, _] = color.to_srgba().to_f32_array();
                let is_white = color == Color::WHITE;
                assert_eq!(is_white, variation == WATER, "{color:?}");
                assert!(is_white || g > r && r > b, "{color:?}");
                assert!(at.y >= floor);
                heights.entry(entity).or_default().push(at.y);
            }
        }
        let rises = |path: &&Vec<f32>| path.windows(2).any(|pair| pair[1] > pair[0]);
        let jumps = heights.values().filter(rises).count();
        assert!(heights.len() > 20);
        assert_eq!(jumps > 10, variation == SLIME, "{jumps}");
        assert!(variation == SLIME || jumps == 0);
    }
    let mut app = cave(&rooms(6, 5, SLIME));
    let places = drips(&mut app);
    let falls = falls(&mut app, 20);
    let spread = |fall: &Vec<(f32, f32)>| {
        let xs = fall.iter().map(|(_, x)| *x);
        xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min)
    };
    let widest = falls.values().map(spread).fold(0.0, f32::max);
    assert!((3.0..=16.0).contains(&widest), "{widest}");
    for x in falls.values().flatten().map(|(_, x)| *x) {
        assert!(places.iter().any(|at| (at.x - x).abs() <= 3.001), "{x}");
    }
}

/// Every place in the levels has a ceiling that drips.
#[test]
fn the_caves_of_the_levels_drip() {
    for (mission, expected) in [(12, 3), (14, 2), (15, 10)] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let is_wet = |d: &&Doodad| d.dtype == EFFECTS;
        assert_eq!(level.doodads.iter().filter(is_wet).count(), expected);
        let grid = TerrainGrid::from_level(&level);
        let mut world = World::new();
        wet_ceilings(&mut world.commands(), &grid, &level.doodads);
        world.flush();
        let mut drips = world.query::<(&Drip, &Transform)>();
        let count = drips.iter(&world).count();
        assert!(
            (expected..expected * 9).contains(&count),
            "{mission}: {count}"
        );
        for (_, tf) in drips.iter(&world) {
            let at = tf.translation;
            let (col, row) = (cell_of(at.x), cell_of(at.y + 1.0));
            assert!(grid.is_solid(col, row) && !grid.is_solid(col, row - 1));
        }
    }
}
