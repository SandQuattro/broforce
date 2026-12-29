//! Embers, smoke, torches and lanterns of the burning jungle and of Hell.

use super::beefy_satan::place_hero;
use super::block_fires;
use super::grenadier::is_dead;
use super::hanging::{furnish, hall};
use super::*;
use crate::block_fires::burn_blocks;
use crate::doodads::{Mook, MookExtra, burn_units, update_enemy_bullets};
use crate::hell_air::{
    Lantern, Link, Mote, Torch, break_torches, drift_motes, run_emitters, sway_lanterns,
};
use crate::level::Doodad;
use crate::parallax::ParallaxCamera;
use crate::player::bros::spawn_strike;
use crate::terrain::Z_TERRAIN;

const BURNING: u8 = 2;
const HELL: u8 = 4;
/// Where the doodad of the column 10 stands.
const SPOT: f32 = 160.0;

/// A hall with a decoration in the column 10 and the camera at `camera_x`.
fn furnished(theme: u8, variation: i32, row: i32, camera_x: f32) -> App {
    let mut app = hall(0, Some(7));
    if row > 0 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row as usize - 1][10] = 1;
    }
    let camera = (ParallaxCamera, Transform::from_xyz(camera_x, 64.0, 0.0));
    app.world_mut().spawn(camera);
    let systems = (run_emitters, drift_motes, break_torches, sway_lanterns);
    let systems = systems.chain().after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, systems.before(update_bullets));
    let fires = (burn_blocks, burn_units).chain().after(update_bullets);
    app.add_systems(Update, fires);
    let doodad = Doodad {
        x: 10,
        y: row,
        dtype: 80,
        variation,
    };
    furnish(&mut app, theme, doodad);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn motes(app: &mut App) -> Vec<Vec3> {
    let world = app.world_mut();
    let mut motes = world.query_filtered::<&Transform, With<Mote>>();
    motes.iter(world).map(|tf| tf.translation).collect()
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// The flames of the next frames.
fn flames(app: &mut App, seconds: f32) -> Vec<Vec2> {
    let mut flames = vec![];
    for _ in 0..(seconds * 60.0).round() as usize {
        wait(app, 1.0 / 60.0);
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        flames.extend(events.drain().filter_map(|event| match event {
            VfxEvent::BackFlame { pos } => Some(pos),
            _ => None,
        }));
    }
    flames
}

fn drop_floor(app: &mut App) {
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][10] = 0;
}

/// `EmberSpawner`: one spark in 0.1 s within 64 px, or one in 0.3 s within 16 px.
#[test]
fn embers_rise_around_their_place() {
    for (variation, half, sparks) in [(4, 64.0, 9..=11), (5, 16.0, 3..=4)] {
        let mut app = furnished(BURNING, variation, 1, SPOT);
        wait(&mut app, 1.0);
        let embers = motes(&mut app);
        assert!(sparks.contains(&embers.len()), "{} sparks", embers.len());
        for at in embers {
            // In a second one flies up to 30 px to the right.
            let side = at.x - SPOT;
            assert!((-half - 8.0..=half + 45.0).contains(&side), "{side}");
            assert!(at.z > Z_PLAYER);
        }
        wait(&mut app, 1.0);
        let highest = motes(&mut app).iter().map(|at| at.y).fold(0.0, f32::max);
        assert!(highest > 16.0 + 30.0, "{highest}");
    }
}

#[test]
fn nothing_burns_far_from_the_screen() {
    for (theme, variation) in [(BURNING, 4), (BURNING, 6), (HELL, 14)] {
        let mut app = furnished(theme, variation, 1, SPOT + 1000.0);
        assert_eq!(flames(&mut app, 1.0), []);
        assert_eq!(motes(&mut app), []);
    }
}

/// `ThemeHolder.hellDecorations`: Hell has an array of its own.
#[test]
fn the_same_number_means_other_things_in_other_themes() {
    for (theme, variation, burns) in [(BURNING, 24, false), (HELL, 24, true), (0, 4, false)] {
        let mut app = furnished(theme, variation, 1, SPOT);
        wait(&mut app, 0.5);
        assert_eq!(!motes(&mut app).is_empty(), burns, "{theme}: {variation}");
    }
}

/// `FireSpawner.tryAttachToTerrain` with `hellSmoke`.
#[test]
fn smoke_rises_behind_the_ground_as_long_as_its_block_is_there() {
    let mut app = furnished(HELL, 26, 0, SPOT);
    wait(&mut app, 1.0);
    let puffs = motes(&mut app);
    assert!((38..=41).contains(&puffs.len()), "{} puffs", puffs.len());
    assert!(puffs.iter().all(|at| at.z < Z_TERRAIN));
    drop_floor(&mut app);
    wait(&mut app, 1.0);
    let left = motes(&mut app).len();
    assert!(left <= puffs.len() + 1, "{left} puffs");
}

#[test]
fn a_shot_torch_breaks_and_the_bullet_flies_on() {
    let mut app = furnished(HELL, 14, 1, SPOT);
    let burning = flames(&mut app, 0.5);
    assert!((4..=6).contains(&burning.len()), "{}", burning.len());
    let top = Vec2::new(SPOT + 0.55, 16.0 + 15.7);
    assert!(burning.iter().all(|at| at.distance(top) < 1.5));

    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    };
    run_for(&mut app, 0.6, fire);
    assert_eq!(count::<Torch>(&mut app), 0);
    let world = app.world_mut();
    let mut shots = world.query_filtered::<&Transform, With<Bullet>>();
    let farthest = shots.iter(world).map(|tf| tf.translation.x);
    let farthest = farthest.fold(0.0, f32::max);
    assert!(farthest > SPOT + 16.0, "{farthest}");
}

#[test]
fn a_torch_falls_with_its_floor() {
    let mut app = furnished(HELL, 14, 5, SPOT);
    wait(&mut app, 0.2);
    app.world_mut().resource_mut::<TerrainGrid>().cells[4][10] = 0;
    wait(&mut app, 0.2);
    assert_eq!(count::<Torch>(&mut app), 1);
    let burning = flames(&mut app, 0.1);
    assert!(!burning.is_empty() && burning.iter().all(|at| at.y < 80.0 + 14.0));
    wait(&mut app, 0.6);
    assert_eq!(count::<Torch>(&mut app), 0);
    // `BurnGround_Local` at the place where it breaks.
    assert_eq!(block_fires::flames(&mut app, 0.3), [9, 10, 11].into());
}

fn shoot_torch(app: &mut App) {
    let (at, half) = (Vec2::new(SPOT, 24.0), Vec2::splat(3.0));
    spawn_strike(
        &mut app.world_mut().commands(),
        "",
        at,
        half,
        1,
        1,
        Vec2::ZERO,
    );
    wait(app, 0.05);
    assert_eq!(count::<Torch>(app), 0);
}

/// `DoodadPieceFirey.Death`: the piece is 17 px lower than its picture, so that it breaks
/// in its floor.
#[test]
fn a_shot_torch_burns_the_ground_beside_it_and_those_who_are_near() {
    let mut app = furnished(HELL, 14, 1, SPOT);
    let near_and_far = [18.0, -24.0].map(|dx| {
        let mook = spawn_mook(&mut app, Vec2::new(SPOT + dx, 8.0), 9);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
        mook
    });
    shoot_torch(&mut app);
    let burns = near_and_far.map(|mook| app.world().get::<MookExtra>(mook).unwrap().burning > 0.0);
    assert_eq!(burns, [true, false]);
    assert_eq!(block_fires::flames(&mut app, 0.3), [9, 11].into());
}

/// `HitLivingUnits` with nobody to spare.
#[test]
fn a_breaking_torch_kills_the_hero_beside_it() {
    for (dx, lives) in [(-18.0, false), (-24.0, true)] {
        let mut app = furnished(HELL, 14, 1, SPOT);
        app.add_systems(Update, update_enemy_bullets);
        place_hero(&mut app, Vec2::new(SPOT + dx, 8.0));
        shoot_torch(&mut app);
        wait(&mut app, 0.1);
        assert_eq!(!is_dead(&mut app), lives, "{dx}");
    }
}

/// `JigglyBit`: the swing dies out in two seconds; whoever passes renews it.
#[test]
fn a_lantern_sways_when_somebody_passes() {
    let mut app = furnished(HELL, 18, 2, SPOT);
    let sway = |app: &mut App, seconds: f32| {
        let mut widest = 0.0f32;
        for _ in 0..(seconds * 60.0) as usize {
            wait(app, 1.0 / 60.0);
            let world = app.world_mut();
            let mut links = world.query::<(&Link, &Transform)>();
            let sides = links.iter(world).map(|(_, tf)| tf.translation.x.abs());
            widest = sides.fold(widest, f32::max);
        }
        widest
    };
    assert_eq!(count::<Lantern>(&mut app), 1);
    assert!(sway(&mut app, 0.5) > 0.3);
    assert!(!flames(&mut app, 0.2).is_empty());
    sway(&mut app, 2.0);
    assert_eq!(sway(&mut app, 0.5), 0.0);
    let mook = spawn_mook(&mut app, Vec2::new(SPOT, 24.0), 1);
    app.world_mut()
        .get_mut::<crate::doodads::Mook>(mook)
        .unwrap()
        .vel
        .x = 60.0;
    assert!(sway(&mut app, 0.1) > 0.3);
}

#[test]
fn a_melee_breaks_a_torch() {
    let furnish = || furnished(HELL, 14, 1, SPOT);
    let mut app = furnish();
    let world = app.world_mut();
    let mut torches = world.query_filtered::<&Transform, With<Torch>>();
    let torch = torches.single(world).unwrap().translation.truncate();
    assert_melee_strikes(furnish, torch, Vec2::new(8.0, 16.0), |app| {
        count::<Torch>(app) == 0
    });
}

#[test]
fn a_melee_pushes_a_lantern() {
    let furnish = || {
        let mut app = furnished(HELL, 18, 2, SPOT);
        // The hero of the hall is far away, and its first swing is over.
        wait(&mut app, 3.0);
        app
    };
    let mut app = furnish();
    let world = app.world_mut();
    let mut lanterns = world.query_filtered::<&Transform, With<Lantern>>();
    let lantern = lanterns.single(world).unwrap().translation.truncate();
    let middle = lantern + Vec2::Y * 1.5;
    assert_melee_strikes(furnish, middle, Vec2::new(8.0, 20.0), |app| {
        let world = app.world_mut();
        let mut links = world.query_filtered::<&Transform, With<Link>>();
        links.iter(world).any(|tf| tf.translation.x.abs() > 0.01)
    });
}
