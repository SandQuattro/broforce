//! `MookDoor`: the doors that send mooks out.

use super::barrels::count;
use super::hanging::{hall, set_trap};
use super::*;
use crate::assets::local_assets_dir;
use crate::doodads::{DoodadSprites, Mook, MookExtra, update_mooks};
use crate::level::{Doodad, parse_level};
use crate::mook_doors::{Leaver, MookDoor, send_mooks_out, spawn_mook_door, walk_out};
use crate::parallax::ParallaxCamera;
use std::collections::HashSet;

const JUNGLE: u8 = 0;
const FOREST: u8 = 3;
const COL: usize = 14;
const DOOR_X: f32 = COL as f32 * TILE;

/// A door on the floor of a hall, and the camera at `camera_x`. The hero is dead, so
/// that nobody shoots at him.
fn guarded(theme: u8, camera_x: f32) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (send_mooks_out, walk_out).chain().after(update_mooks),
    );
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(camera_x, 130.0, 0.0)));
    let world = app.world_mut();
    let mut life = world.query::<&mut PlayerLife>();
    life.single_mut(world).unwrap().dead = true;
    let door = Doodad {
        x: COL as i32,
        y: 1,
        dtype: 10,
        variation: 0,
    };
    set_trap(&mut app, theme, door);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn mooks(app: &mut App) -> Vec<(Entity, Vec2, f32)> {
    let world = app.world_mut();
    let mut mooks = world.query::<(Entity, &Transform, &MookExtra)>();
    let found = mooks.iter(world);
    found
        .map(|(entity, tf, ex)| (entity, tf.translation.truncate(), ex.burning))
        .collect()
}

fn pictures(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut doors = world.query::<(&MookDoor, &Transform)>();
    let (door, front) = doors.single(world).unwrap();
    let parts = door.parts();
    let front = front.translation.truncate();
    let place = |part: Entity| world.get::<Transform>(part).unwrap().translation.truncate();
    [front].into_iter().chain(parts.map(place)).collect()
}

#[test]
fn a_mook_door_stands_on_its_cell() {
    let mut app = guarded(JUNGLE, DOOR_X);
    let middle = Vec2::new(DOOR_X, TILE);
    let places = [Vec2::new(0.0, 16.0), Vec2::new(0.0, 8.0)];
    assert_eq!(pictures(&mut app), places.map(|at| middle + at));
}

#[test]
fn a_mook_door_keeps_three_mooks_alive() {
    let mut app = guarded(JUNGLE, DOOR_X);
    wait(&mut app, 6.0);
    let first = mooks(&mut app);
    assert_eq!(first.len(), 3);

    app.world_mut().entity_mut(first[0].0).despawn();
    wait(&mut app, 2.0);
    assert_eq!(mooks(&mut app).len(), 3);
}

#[test]
fn a_mook_door_out_of_sight_waits() {
    let mut app = guarded(JUNGLE, DOOR_X + 240.0);
    wait(&mut app, 4.0);
    assert_eq!(mooks(&mut app).len(), 0);
}

#[test]
fn a_mook_walks_out_from_behind_the_wall() {
    let mut app = guarded(JUNGLE, DOOR_X);
    let mut starts = vec![];
    for _ in 0..80 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let mut leavers = world.query_filtered::<&Transform, With<Leaver>>();
        starts.extend(leavers.iter(world).map(|tf| tf.translation.x));
        if count::<Mook>(&mut app) > 0 {
            break;
        }
    }
    let first = (starts[0] - DOOR_X).abs();
    assert!((14.0..=16.0).contains(&first), "{first}");
    let (_, at, _) = mooks(&mut app)[0];
    assert!((at.x - DOOR_X).abs() < 3.0, "{at}");
}

#[test]
fn a_blast_does_not_break_a_mook_door() {
    let mut app = guarded(JUNGLE, DOOR_X);
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(DOOR_X, TILE + 8.0),
        radius: 12.0,
        damage: 20,
        ..default()
    });
    wait(&mut app, 4.0);
    let world = app.world_mut();
    let mut doors = world.query::<&MookDoor>();
    assert!(!doors.single(world).unwrap().is_ruined());
}

/// `MookDoor.Collapse` and `MookDoor.DestroyDoor`.
#[test]
fn burning_mooks_leave_a_door_without_ground() {
    let mut app = guarded(JUNGLE, DOOR_X);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][COL] = 0;
    let mut burning = HashSet::new();
    let mut time = 0.0;
    while time < 4.0 {
        step_app(&mut app, PlayerInput::default());
        time += 1.0 / 60.0;
        let all = mooks(&mut app).into_iter();
        burning.extend(all.filter(|mook| mook.2 > 0.0).map(|mook| mook.0));
        let world = app.world_mut();
        let mut fires = world.query::<&MookExtra>();
        assert!(fires.iter(world).all(|ex| ex.burn_damage == 3));
        let world = app.world_mut();
        if world
            .query::<&MookDoor>()
            .single(world)
            .unwrap()
            .is_ruined()
        {
            break;
        }
    }
    assert!((1.4..3.1).contains(&time), "{time}");
    assert!(burning.len() >= 3, "{burning:?}");

    let left = mooks(&mut app);
    for (mook, ..) in left {
        app.world_mut().entity_mut(mook).despawn();
    }
    wait(&mut app, 3.0);
    assert_eq!(mooks(&mut app).len(), 0);
}

/// `MookDoorSliding`.
#[test]
fn a_sliding_door_opens_for_its_mooks_and_closes_behind_them() {
    let mut app = guarded(FOREST, DOOR_X);
    assert_eq!(pictures(&mut app)[2], Vec2::new(DOOR_X, TILE + 8.0));
    wait(&mut app, 0.5);
    assert_eq!(pictures(&mut app)[2].x, DOOR_X - 18.0);
    assert_eq!(mooks(&mut app).len(), 0);

    wait(&mut app, 8.0);
    assert_eq!(mooks(&mut app).len(), 3);
    assert_eq!(pictures(&mut app)[2].x, DOOR_X);
}

#[test]
fn level3b_has_three_mook_doors() {
    let text = std::fs::read_to_string(local_assets_dir().join("levels/level3b.full")).unwrap();
    let level = parse_level(&text).unwrap();
    let grid = TerrainGrid::from_level(&level);
    let mut app = bro_app(0);
    app.init_resource::<DoodadSprites>();
    let sprites = DoodadSprites::default();
    let doors = level.doodads.iter().filter(|d| d.dtype == 10);
    let mut commands = app.world_mut().commands();
    for d in doors {
        spawn_mook_door(&mut commands, &sprites, &grid, level.biome_theme(), d);
    }
    app.world_mut().flush();
    let world = app.world_mut();
    let mut doors = world.query::<(&MookDoor, &Transform)>();
    let found: Vec<Vec2> = doors
        .iter(world)
        .map(|(_, tf)| tf.translation.truncate())
        .collect();
    let cells = [(33.0, 10.0), (52.0, 23.0), (79.0, 32.0)];
    assert_eq!(
        found,
        cells.map(|(x, y)| Vec2::new(x * TILE, y * TILE + 16.0))
    );
}
