//! Webs (`CobWebDoodad`, `JigglySlimeDoodad`) and trash bags (`TrashBag`).

use super::panes::room_with;
use super::pipes::hit;
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::decor::{Decor, spawn_decor};
use crate::doodads::DoodadSprites;
use crate::level::load_mission_level;
use crate::terrain::TerrainHealth;

const EARTH: u8 = 1;
const COBWEB: (u16, i32) = (70, 9);
const SLIME: (u16, i32) = (70, 11);
const TRASH: (u16, i32) = (11, 30);
/// The cell of the thing, far from the hero and high over the floor.
const COL: usize = 10;
const ROW: usize = 5;
const HERO: f32 = 48.0;

type Cell = (i32, i32);

/// The thing among the blocks around it.
fn among(thing: (u16, i32), blocks: &[Cell]) -> App {
    let mut app = room_with(HERO, &[(thing, COL as i32, ROW as i32)], |grid| {
        for &(x, y) in blocks {
            grid.cells[(ROW as i32 + y) as usize][(COL as i32 + x) as usize] = EARTH;
        }
    });
    let health = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(health);
    app
}

/// Where the picture is from the middle of the cell, its turn in degrees, and the
/// lower left corner of its cell in the sheet.
fn look(app: &mut App) -> Option<(Vec2, f32, Vec2)> {
    let world = app.world_mut();
    let mut decors = world.query_filtered::<(&Transform, &Sprite), With<Decor>>();
    decors.iter(world).next().map(|(tf, sprite)| {
        let middle = Vec2::new(COL as f32, ROW as f32) * TILE;
        let rect = sprite.rect.unwrap();
        let turn = tf.rotation.to_euler(EulerRot::ZYX).0.to_degrees();
        let at = tf.translation.truncate() - middle;
        (at.round(), turn.round(), Vec2::new(rect.min.x, rect.max.y))
    })
}

fn breaks(app: &mut App, (x, y): Cell) -> bool {
    let cell = ((COL as i32 + x) as usize, (ROW as i32 + y) as usize);
    hit(app, cell, 9);
    run_for(app, 0.05, PlayerInput::default());
    look(app).is_none()
}

/// `rotateToFitCorner`.
#[test]
fn a_cobweb_fills_its_corner() {
    for (blocks, at, turn) in [
        ([(-1, 0), (0, -1)], Vec2::new(8.0, 8.0), 0.0),
        ([(-1, 0), (0, 1)], Vec2::new(8.0, -8.0), -90.0),
        ([(1, 0), (0, -1)], Vec2::new(-8.0, 8.0), 90.0),
        ([(1, 0), (0, 1)], Vec2::new(-8.0, -8.0), 180.0),
    ] {
        let (found, angle, _) = look(&mut among(COBWEB, &blocks)).unwrap();
        assert_eq!(found, at, "{blocks:?}");
        assert_eq!(angle.rem_euclid(360.0), f32::rem_euclid(turn, 360.0));
    }
}

/// `useSpriteFrameToFitCorner`.
#[test]
fn slime_has_a_picture_for_its_place() {
    let near = |x, y| Vec2::new(x, y);
    for (blocks, at, corner) in [
        (&[(-1, 0), (0, -1)][..], near(8.0, 8.0), near(0.0, 32.0)),
        (&[(-1, 0), (0, 1)], near(8.0, -8.0), near(32.0, 32.0)),
        (&[(1, 0), (0, -1)], near(-8.0, 8.0), near(0.0, 64.0)),
        (&[(1, 0), (0, 1)], near(-8.0, -8.0), near(32.0, 64.0)),
        // Column 10 is the third of four and the fifth of six.
        (&[(0, 1)], near(0.0, -8.0), near(96.0, 64.0)),
        (&[(0, 1), (0, -2)], near(0.0, -8.0), near(192.0, 32.0)),
        (&[(0, 1), (0, -1)], near(0.0, -8.0), near(192.0, 32.0)),
        // Between two walls it moves twice.
        (
            &[(-1, 0), (1, 0), (0, 1)],
            near(0.0, -16.0),
            near(32.0, 64.0),
        ),
    ] {
        let found = look(&mut among(SLIME, blocks));
        assert_eq!(found, Some((at, 0.0, corner)), "{blocks:?}");
    }
}

/// `AttatchToTerrain`, and that of every `Doodad`.
#[test]
fn a_web_falls_with_any_block_that_holds_it() {
    let around: [Cell; 6] = [(-1, 0), (0, 1), (-1, 1), (1, 1), (-1, -1), (1, -1)];
    // The one to its right below and the one to its left above, as it is turned.
    for (thing, holds) in [
        (COBWEB, [true, true, false, true, true, false]),
        (SLIME, [true, true, true, false, false, true]),
    ] {
        for (block, falls) in around.into_iter().zip(holds) {
            let mut app = among(thing, &around);
            assert_eq!(breaks(&mut app, block), falls, "{thing:?} {block:?}");
        }
    }
}

#[test]
fn the_ground_far_below_slime_holds_it_too() {
    for (below, falls) in [(-3, true), (-4, false)] {
        let mut app = among(SLIME, &[(0, 1), (0, below)]);
        assert_eq!(breaks(&mut app, (0, below)), falls, "{below}");
    }
    // What is below a cobweb in the upper corner is the wall.
    let mut app = among(COBWEB, &[(-1, 0), (0, 1), (0, -2)]);
    assert!(!breaks(&mut app, (0, -2)));
}

#[test]
fn shots_do_not_hurt_a_web() {
    for thing in [COBWEB, SLIME] {
        let mut app = among(thing, &[(-1, 0), (0, 1)]);
        let at = Vec2::new(COL as f32, ROW as f32) * TILE;
        app.world_mut().write_message(Explosion {
            pos: at - Vec2::new(0.0, 24.0),
            radius: 30.0,
            damage: 1,
            ..default()
        });
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(look(&mut app).is_some(), "{thing:?}");
    }
}

fn trash_flies(app: &App) -> bool {
    let effects = app.world().resource::<Messages<VfxEvent>>();
    let mut effects = effects.iter_current_update_messages();
    effects.any(|effect| matches!(effect, VfxEvent::Bits { bits, .. } if *bits == Bits::Trash))
}

/// `TrashBag.Start`, `Knock` and `Bounce`.
#[test]
fn a_trash_bag_bursts_when_it_is_hit_or_falls() {
    let bag = || among(TRASH, &[(0, -1)]);
    assert_eq!(look(&mut bag()).unwrap().0, Vec2::new(0.0, -3.0));

    let mut app = bag();
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(COL as f32 + 1.0, ROW as f32) * TILE,
        radius: 20.0,
        damage: 1,
        ..default()
    });
    let mut flies = false;
    for _ in 0..3 {
        step_app(&mut app, PlayerInput::default());
        flies |= trash_flies(&app);
    }
    assert!(flies && look(&mut app).is_none());

    assert!(breaks(&mut bag(), (0, -1)));
}

#[test]
fn the_levels_have_their_webs() {
    // `level_city1` and `level_alien1`.
    for (mission, count) in [(12, 5), (15, 29)] {
        let mut level = load_mission_level(&crate::assets::local_assets_dir(), mission);
        let grid = TerrainGrid::from_level(&level);
        level.doodads.retain(|d| d.dtype == 70);
        let mut world = World::new();
        let sprites = DoodadSprites::default();
        spawn_decor(&mut world.commands(), &sprites, &grid, &level.doodads);
        world.flush();
        assert_eq!(world.query::<&Decor>().iter(&world).count(), count);
    }
}
