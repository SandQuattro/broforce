//! The waterfalls of blood under the windows of Hell (`BloodWaterfallSource`).

use std::collections::HashMap;

use super::city_props::doodad;
use super::hanging::{furnish, hall};
use super::*;
use crate::assets::decor_prefabs::BLOOD_FALL;
use crate::blood_falls::{Stream, flow_blood, pour_blood};
use crate::blood_pool::{Blood, ripple_blood};
use crate::decor::layer;
use crate::doodads::DoodadSprites;
use crate::terrain::{Z_BACKWALL, Z_TERRAIN};

const WINDOW: u16 = 51;
const HELL: u8 = 4;
/// The window of these tests, over a floor in the row 0. Its blood falls between the
/// columns 4 and 5.
const AT: (i32, i32) = (4, 9);
const MIDDLE: f32 = 4.5 * TILE;
/// The lower end of the apex.
const APEX_END: f32 = AT.1 as f32 * TILE - 47.0;

fn poured(theme: u8, variation: i32) -> App {
    let mut app = hall(0, None);
    let floor = &mut app.world_mut().resource_mut::<TerrainGrid>().cells[0];
    floor.fill(1);
    app.add_systems(
        Update,
        (flow_blood, ripple_blood)
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    furnish(&mut app, theme, doodad(WINDOW, variation, AT.0, AT.1));
    step_app(&mut app, PlayerInput::default());
    app
}

/// The upper edge, the length, and the picture of every piece from the top to the bottom.
fn stream(app: &mut App) -> Vec<(f32, f32, Rect)> {
    let world = app.world_mut();
    let mut pieces = world.query_filtered::<(&Transform, &Sprite), With<Stream>>();
    let pieces = pieces.iter(world).map(|(tf, sprite)| {
        assert_eq!(tf.translation.x, MIDDLE);
        let depth = tf.translation.z;
        assert!((Z_BACKWALL..Z_TERRAIN).contains(&depth), "{depth}");
        (tf.translation.y, tf.scale.y * TILE, sprite.rect.unwrap())
    });
    let mut pieces: Vec<_> = pieces.collect();
    pieces.sort_by(|a, b| b.0.total_cmp(&a.0));
    pieces
}

fn end(app: &mut App) -> f32 {
    let (top, length, _) = *stream(app).last().unwrap();
    top - length
}

fn assert_picture_is_whole(pieces: &[(f32, f32, Rect)]) {
    for pair in pieces.windows(2) {
        let below = (pair[1].2.min.y - pair[0].2.min.y).rem_euclid(128.0);
        assert!((below - TILE).abs() < 0.01, "{below}");
    }
}

fn dig(app: &mut App, row: usize) {
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[row].fill(0);
}

#[test]
fn blood_runs_from_the_window_into_the_ground() {
    let mut app = poured(HELL, 2);
    let pieces = stream(&mut app);
    assert_eq!(pieces[0].0, APEX_END);
    let is_whole = |pair: &[(f32, f32, Rect)]| pair[0].0 - pair[0].1 == pair[1].0;
    assert!(pieces.windows(2).all(is_whole), "{pieces:?}");
    // The top of the floor is at 8.
    assert_eq!(end(&mut app), 1.0);

    let world = app.world_mut();
    let mut apex = world.query_filtered::<(&Transform, &Sprite), Without<Stream>>();
    let sheet = Rect::from_corners(Vec2::new(16.0, 0.0), Vec2::new(32.0, 192.0));
    let apex = apex
        .iter(world)
        .find(|(_, sprite)| sprite.rect == Some(sheet))
        .map(|(tf, sprite)| (tf.translation, sprite.custom_size.unwrap()));
    let (at, size) = apex.expect("the apex");
    assert_eq!(size, Vec2::new(16.0, 48.0));
    assert_eq!(at.truncate(), Vec2::new(MIDDLE, APEX_END + 24.0));
    assert_eq!(at.z, layer(BLOOD_FALL.depth));
}

#[test]
fn only_one_window_of_hell_bleeds() {
    for (theme, variation) in [(HELL, 1), (HELL, 3), (0, 2)] {
        let mut app = poured(theme, variation);
        assert!(stream(&mut app).is_empty(), "{theme} {variation}");
    }
}

#[test]
fn blood_over_a_pit_falls_out_of_the_level() {
    let mut app = poured(HELL, 1);
    dig(&mut app, 0);
    furnish(&mut app, HELL, doodad(WINDOW, 2, AT.0, AT.1));
    assert_eq!(end(&mut app), 1.0 - TILE);
}

#[test]
fn nine_windows_of_the_levels_bleed_into_the_ground() {
    let mut count = 0;
    for mission in [14, 16, 23] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let grid = TerrainGrid::from_level(&level);
        let mut world = World::new();
        let sprites = DoodadSprites::default();
        pour_blood(&mut world.commands(), &sprites, &grid, &level.doodads);
        world.flush();
        let mut streams: HashMap<i32, f32> = HashMap::new();
        for tf in world
            .query_filtered::<&Transform, With<Stream>>()
            .iter(&world)
        {
            let lowest = streams.entry(tf.translation.x as i32).or_insert(f32::MAX);
            *lowest = lowest.min(tf.translation.y - TILE);
        }
        for (x, end) in streams {
            let (col, row) = (x / TILE as i32 + 1, (end / TILE).round() as i32);
            assert!(grid.is_solid(col, row), "{mission}: {x} {end}");
            count += 1;
        }
    }
    assert_eq!(count, 9);
}

/// `fallSpeed`: 150 px/s, on a sheet that repeats after 128 rows.
#[test]
fn the_picture_of_the_stream_runs_down() {
    let mut app = poured(HELL, 2);
    let mut run = 0.0;
    let mut last = stream(&mut app);
    assert_picture_is_whole(&last);
    for _ in 0..60 {
        step_app(&mut app, PlayerInput::default());
        let now = stream(&mut app);
        for (_, _, rect) in &now {
            assert!((rect.size() - TILE).abs().max_element() < 0.001);
            assert!((0.0..128.0).contains(&rect.min.y), "{rect:?}");
        }
        run += (last[0].2.min.y - now[0].2.min.y).rem_euclid(128.0);
        last = now;
    }
    assert!((run - 150.0).abs() < 0.5, "{run}");
}

/// `CreateBlockBelow`: 20 pieces in a second, down to the bottom of the level.
#[test]
fn blood_runs_on_when_the_ground_is_dug_out() {
    let mut app = poured(HELL, 2);
    let count = stream(&mut app).len();
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(stream(&mut app).len(), count);
    dig(&mut app, 0);
    let mut ends = vec![];
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        ends.push(end(&mut app));
    }
    let longest = ends
        .windows(2)
        .map(|pair| pair[0] - pair[1])
        .fold(0.0, f32::max);
    assert!((longest - TILE / 3.0).abs() < 0.01, "{ends:?}");
    assert_eq!(ends.last(), Some(&(1.0 - 3.0 * TILE)));
    assert_picture_is_whole(&stream(&mut app));
}

/// `BloodWaterfall.Update`: it splashes only where a block stops it.
#[test]
fn only_the_foot_of_the_stream_splashes() {
    let mut app = poured(HELL, 2);
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let mut pieces = world.query::<(&Stream, &Transform)>();
    let feet = pieces.iter(world).filter_map(|(s, tf)| s.foot(tf, &grid));
    assert_eq!(feet.collect::<Vec<_>>(), [Vec2::new(MIDDLE, 14.0)]);
}

/// `Map.JiggleDoodads`: 10 px to the sides.
#[test]
fn the_foot_of_the_stream_ripples_the_pool() {
    for (is_bleeding, variation) in [(true, 2), (false, 1)] {
        let mut app = poured(HELL, variation);
        for wall in [2, 7] {
            app.world_mut().resource_mut::<TerrainGrid>().cells[1][wall] = 1;
        }
        for x in 3..=6 {
            furnish(&mut app, HELL, doodad(80, 4, x, 1));
        }
        let mut heights: Vec<(f32, f32, f32)> = vec![];
        for _ in 0..180 {
            step_app(&mut app, PlayerInput::default());
            let world = app.world_mut();
            let mut pools = world.query_filtered::<(&Transform, &Sprite), With<Blood>>();
            for (tf, sprite) in pools.iter(world) {
                let (x, height) = (tf.translation.x, sprite.custom_size.unwrap().y);
                match heights.iter_mut().find(|(at, ..)| *at == x) {
                    Some((_, low, high)) => {
                        (*low, *high) = (low.min(height), high.max(height));
                    }
                    None => heights.push((x, height, height)),
                }
            }
        }
        assert_eq!(heights.len(), 16);
        for (x, low, high) in heights {
            let is_near = is_bleeding && (x - MIDDLE).abs() <= 10.0;
            assert_eq!(high - low > 0.8, is_near, "{x}: {low}..{high}");
            assert!(is_near || high == low, "{x}: {low}..{high}");
        }
    }
}
