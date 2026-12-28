//! Skulls crumble under the feet and take their neighbours with them (`SandBlock`,
//! `SkullsBlock`).

use super::barrels::{grid, wait_until};
use super::beefy_satan::place_hero;
use super::pipes::{hit, works};
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::doodads::{Mook, update_falling_blocks};
use crate::terrain::{SANDBAG, update_block_collapse, update_falling_slabs};

const EARTH: u8 = 1;
const PLANK: u8 = 4;
const SLAB: u8 = 12;
const SKULLS: u8 = 44;
/// Far from the hero in column 3.
const COL: usize = 10;

fn pile(cells: &[(usize, usize, u8)]) -> App {
    let mut app = works(cells);
    app.add_systems(
        Update,
        (
            update_falling_slabs
                .after(update_player)
                .before(update_block_collapse),
            update_falling_blocks.after(update_block_collapse),
        ),
    );
    app
}

fn block(app: &App, (x, y): (usize, usize)) -> u8 {
    grid(app).cells[y][x]
}

/// Seconds until the cell is empty.
fn gone_in(app: &mut App, cell: (usize, usize)) -> f32 {
    wait_until(app, "it breaks", |app| block(app, cell) == 0) as f32 / 60.0
}

/// Every wait ends in a frame of its own.
fn assert_near(time: f32, expected: f32, what: &str) {
    let late = time - expected;
    assert!((-0.03..=0.051).contains(&late), "{what}: {time}");
}

/// `StepOnBlock`: `collapseDelay` 0.24.
#[test]
fn skulls_break_soon_after_somebody_lands_on_them() {
    let at = Vec2::new(COL as f32, 1.5) * TILE;
    let mut app = pile(&[(COL, 1, SKULLS)]);
    place_hero(&mut app, at + Vec2::Y * 30.0);
    wait_until(&mut app, "he lands", |app| {
        player_state(app).0.y <= at.y + 0.1
    });
    assert_near(gone_in(&mut app, (COL, 1)), 0.24, "a hero");

    let mut app = pile(&[(COL, 1, SKULLS)]);
    spawn_mook(&mut app, at + Vec2::Y * 30.0, 15);
    let time = gone_in(&mut app, (COL, 1));
    assert!((0.3..0.8).contains(&time), "an enemy: {time}");
}

/// A fall counts wherever its last frame begins.
#[test]
fn no_landing_on_skulls_is_missed() {
    let at = Vec2::new(COL as f32, 1.5) * TILE;
    let missed = |fall: fn(&mut App, Vec2)| {
        let heights = (6..=60).step_by(3).filter(|&height| {
            let mut app = pile(&[(COL, 1, SKULLS)]);
            fall(&mut app, at + Vec2::Y * height as f32);
            run_for(&mut app, 1.5, PlayerInput::default());
            block(&app, (COL, 1)) == SKULLS
        });
        heights.collect::<Vec<i32>>()
    };
    assert_eq!(missed(place_hero), []);
    // Straight down: he would run aside.
    let drop_enemy = |app: &mut App, from| {
        let enemy = spawn_mook(app, from, 15);
        app.world_mut().get_mut::<Mook>(enemy).unwrap().stun = 60.0;
    };
    assert_eq!(missed(drop_enemy), []);
}

#[test]
fn skulls_bear_whoever_stands_on_them() {
    let mut app = pile(&[(COL, 1, SKULLS)]);
    place_hero(&mut app, Vec2::new(COL as f32, 1.5) * TILE);
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(block(&app, (COL, 1)), SKULLS);
}

/// `collapseDelayTime` 0.05 or 0.15, and `CrumbleBridge`.
#[test]
fn broken_skulls_take_the_ones_around_with_them() {
    let start = (COL, 3);
    for (path, time) in [
        (&[(COL, 4)][..], 0.05),
        (&[(COL, 4), (COL, 5)], 0.1),
        (&[(COL, 2)], 0.07),
        // The ray of 24 px touches the block behind a gap.
        (&[(COL, 1)], 0.07),
        (&[(COL + 1, 3)], 0.2),
        (&[(COL - 1, 3)], 0.2),
        (&[(COL + 1, 3), (COL + 2, 3)], 0.5),
    ] {
        let cells = path.iter().chain([&start]);
        let cells: Vec<_> = cells.map(|&(x, y)| (x, y, SKULLS)).collect();
        let mut app = pile(&cells);
        hit(&mut app, start, 2);
        let last = *path.last().unwrap();
        assert_near(gone_in(&mut app, last), time, &format!("{path:?}"));
    }
}

/// `Block.RunCollapseLogic` calls `CrumbleBridge` as well.
#[test]
fn any_broken_block_takes_the_skulls_beside_it() {
    let mut app = pile(&[(COL, 1, EARTH), (COL + 1, 1, SKULLS)]);
    hit(&mut app, (COL, 1), 5);
    assert_near(gone_in(&mut app, (COL + 1, 1)), 0.35, "beside earth");
}

#[test]
fn skulls_only_take_what_is_loose_besides() {
    for (raw, falls) in [(EARTH, false), (PLANK, true), (SLAB, true), (SANDBAG, true)] {
        let mut app = pile(&[(COL, 1, SKULLS), (COL, 2, raw)]);
        hit(&mut app, (COL, 1), 2);
        run_for(&mut app, 1.0, PlayerInput::default());
        assert_eq!(block(&app, (COL, 2)) == 0, falls, "{raw} above");
    }
    let mut app = pile(&[(COL, 2, SKULLS), (COL, 1, EARTH), (COL + 1, 2, EARTH)]);
    hit(&mut app, (COL, 2), 2);
    run_for(&mut app, 1.0, PlayerInput::default());
    assert_eq!(block(&app, (COL, 1)), EARTH);
    assert_eq!(block(&app, (COL + 1, 2)), EARTH);
}

/// Skulls, small bones, and dots of two colours: how fast they fly.
fn bones(app: &mut App) -> (Vec<(Bits, f32, f32)>, Vec<f32>, usize) {
    let world = app.world_mut();
    let (mut bits, mut dots) = (vec![], vec![]);
    for event in world.resource_mut::<Messages<VfxEvent>>().drain() {
        match event {
            VfxEvent::Bits {
                bits: kind,
                force,
                vel,
                ..
            } => bits.push((kind, force, vel.y)),
            VfxEvent::Dots { force, .. } => dots.push(force),
            _ => {}
        }
    }
    let mut sounds = world.resource_mut::<Messages<Sfx>>();
    let sounds = sounds.drain().filter(|&s| s == Sfx::SandBreak).count();
    (bits, dots, sounds)
}

/// `EffectsDestroyed` with 65 + 24 a point of damage, and `EffectsCollapse`.
#[test]
fn skulls_fly_apart_when_shot_and_drop_when_they_crumble() {
    let mut app = pile(&[(COL, 1, SKULLS), (COL + 1, 1, SKULLS)]);
    bones(&mut app);
    hit(&mut app, (COL, 1), 5);
    run_for(&mut app, 0.02, PlayerInput::default());
    let (bits, dots, sounds) = bones(&mut app);
    let force = 185.0;
    let shot = [(Bits::Skull, force, 50.0), (Bits::SmallBone, force, 40.0)];
    assert_eq!((bits, sounds), (shot.to_vec(), 1));
    assert_eq!(dots, [force * 1.4; 2]);
    gone_in(&mut app, (COL + 1, 1));
    let (bits, dots, sounds) = bones(&mut app);
    let crumbled = [(Bits::Skull, 10.0, 20.0), (Bits::SmallBone, 40.0, 0.0)];
    assert_eq!((bits, sounds), (crumbled.to_vec(), 1));
    assert_eq!(dots, [56.0; 2]);
}
