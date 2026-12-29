//! `DoodadBloodPool`: the pits of Hell that are full of blood.

use super::hanging::{furnish, hall};
use super::*;
use crate::blood_pool::{Blood, ripple_blood};
use crate::level::Doodad;

const HELL: u8 = 4;
/// The floor of a pit in the row 1, and the surface of the blood in it.
const FLOOR: f32 = 8.0;
const FULL: f32 = FLOOR + 9.0;

/// A hall with walls in the row 1 and blood in the columns between them.
fn pit(walls: [usize; 2], pools: std::ops::Range<i32>) -> App {
    let mut app = hall(0, None);
    for col in walls {
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][col] = 1;
    }
    app.add_systems(Update, ripple_blood.after(crate::doodads::apply_explosions));
    for x in pools {
        let doodad = Doodad {
            x,
            y: 1,
            dtype: 80,
            variation: 4,
        };
        furnish(&mut app, HELL, doodad);
    }
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The surface of every piece from left to right.
fn surface(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut pieces = world.query_filtered::<(&Transform, &Sprite), With<Blood>>();
    let mut pieces: Vec<(f32, f32)> = pieces
        .iter(world)
        .map(|(tf, sprite)| {
            let height = sprite.custom_size.unwrap().y;
            let bottom = tf.translation.y - height * 0.5;
            assert!((bottom - FLOOR).abs() < 0.01, "{bottom}");
            (tf.translation.x, bottom + height)
        })
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    pieces.into_iter().map(|(_, top)| top).collect()
}

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn blood_stays_between_walls() {
    let mut app = pit([9, 12], 10..12);
    wait(&mut app, 1.0);
    let tops = surface(&mut app);
    assert_eq!(tops.len(), 8);
    assert!(tops.iter().all(|&top| is_near(top, FULL)), "{tops:?}");
}

/// `Drain`: the pieces run out one after the other.
#[test]
fn blood_runs_out_through_a_broken_wall() {
    let mut app = pit([9, 12], 10..12);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][9] = 0;
    wait(&mut app, 0.1);
    let tops = surface(&mut app);
    assert!(tops[0] < tops[3] && tops[3] <= tops[7], "{tops:?}");
    wait(&mut app, 2.0);
    let tops = surface(&mut app);
    assert!(tops.iter().all(|&top| is_near(top, FULL - 7.2)), "{tops:?}");
}

#[test]
fn blood_ripples_around_who_wades_in_it() {
    let mut app = pit([1, 9], 2..9);
    wait(&mut app, 1.0);
    let still = surface(&mut app);
    assert!(still.iter().all(|&top| is_near(top, FULL)), "{still:?}");
    run_for(&mut app, 0.4, hold(false, false, false, true));
    let tops = surface(&mut app);
    let highest = tops.iter().copied().fold(0.0, f32::max);
    assert!((FULL + 0.2..=FULL + 0.5).contains(&highest), "{highest}");
    // Nobody has been in the last column yet.
    assert!(tops[24..].iter().all(|&top| is_near(top, FULL)), "{tops:?}");
    wait(&mut app, 8.0);
    let tops = surface(&mut app);
    assert!(tops.iter().all(|&top| is_near(top, FULL)), "{tops:?}");
}

/// `Map.ShakeTrees`: 128 px to the sides, and 256 px for a great blast.
#[test]
fn a_blast_ripples_the_blood() {
    for (radius, away, ripples) in [
        (20.0, 120.0, true),
        (20.0, 140.0, false),
        (48.0, 140.0, true),
    ] {
        let mut app = pit([13, 15], 14..15);
        wait(&mut app, 0.5);
        let pos = Vec2::new(14.0 * TILE - away, 40.0);
        app.world_mut().write_message(Explosion {
            pos,
            radius,
            damage: 0,
            ..default()
        });
        wait(&mut app, 0.6);
        let tops = surface(&mut app);
        let moved = tops.iter().any(|&top| !is_near(top, FULL));
        assert_eq!(moved, ripples, "{radius} at {away}: {tops:?}");
    }
}

#[test]
fn blood_splashes_when_its_floor_is_gone() {
    let mut app = pit([9, 12], 10..12);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][10] = 0;
    step_app(&mut app, PlayerInput::default());
    assert_eq!(surface(&mut app).len(), 4);
    let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let splashes = events.drain().filter(|event| {
        matches!(event, VfxEvent::Blood { pos, count: 16, .. } if (pos.x - 160.0).abs() < 8.0)
    });
    assert_eq!(splashes.count(), 4);
    // The rest runs out into the hole.
    wait(&mut app, 1.5);
    let tops = surface(&mut app);
    assert!(tops.iter().all(|&top| top < FULL - 7.0), "{tops:?}");
}
