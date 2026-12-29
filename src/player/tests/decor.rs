//! The decorations of the levels (`Doodad`, `DoodadPiece`, `DoodadScaffolding`).

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::cross::{Gull, fly_gulls};
use crate::decor::{
    Decor, FallingPiece, crumble, drop_pieces, perch_gulls, slide_impaled, spawn_decor,
    strike_decor,
};
use crate::doodads::{DoodadSprites, Mook, MookExtra};
use crate::level::{BiomeTheme, Doodad};
use crate::vfx::VfxEvent;

const OUTDOOR: u16 = 11;
const INDOOR: u16 = 12;
const BUSH: u16 = 13;
const SCAFFOLD: u16 = 27;
const SCAFFOLD_BEHIND: u16 = 28;
const POT: i32 = 2;
const PILE_OF_SKULLS: i32 = 7;
const EARTH: u8 = 1;
/// The blasts of these tests leave the ground below.
const RADIUS: f32 = 12.0;

#[derive(Resource, Default)]
struct Burst(Vec<Bits>);

fn note_bits(mut burst: ResMut<Burst>, mut events: MessageReader<VfxEvent>) {
    let bits = events.read().filter_map(|event| match event {
        VfxEvent::Bits { bits, .. } => Some(*bits),
        _ => None,
    });
    burst.0.extend(bits);
}

fn doodad(dtype: u16, variation: i32, x: i32, y: i32) -> Doodad {
    Doodad {
        x,
        y,
        dtype,
        variation,
    }
}

/// Rambro at (48, 8) on a floor of stone in row 0, with a layer of earth in row 3
/// from column 10 on.
fn yard(doodads: Vec<Doodad>) -> App {
    let mut app = bro_app(0);
    let world = app.world_mut();
    world.resource_mut::<TerrainGrid>().cells[3][10..].fill(EARTH);
    let grid = world.resource::<TerrainGrid>().clone();
    world.insert_resource(TerrainHealth::from_grid(&grid));
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, &doodads);
    world.flush();
    app.init_resource::<Burst>();
    app.add_systems(
        Update,
        (strike_decor, crumble, drop_pieces, slide_impaled, note_bits)
            .chain()
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The sheets of the decorations that are left, from the left to the right and
/// up.
fn looks(app: &mut App) -> Vec<&'static str> {
    let world = app.world_mut();
    let mut all: Vec<_> = world
        .query::<(&Decor, &Transform)>()
        .iter(world)
        .map(|(decor, tf)| (tf.translation, decor.sheet()))
        .collect();
    all.sort_by(|(a, _), (b, _)| (a.x, a.y).partial_cmp(&(b.x, b.y)).unwrap());
    all.into_iter().map(|(_, sheet)| sheet).collect()
}

fn falling(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut pieces = world.query_filtered::<&Transform, With<FallingPiece>>();
    let places = pieces.iter(world).map(|tf| tf.translation.truncate());
    places.collect()
}

fn blast(app: &mut App, col: i32, row: i32, damage: i32) {
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(col as f32, row as f32) * TILE,
        radius: RADIUS,
        damage,
        ..default()
    });
}

fn dig(app: &mut App, col: usize, row: usize) {
    app.world_mut().resource_mut::<TerrainGrid>().cells[row][col] = 0;
}

fn solid(app: &App, row: usize) -> Vec<usize> {
    let grid = app.world().resource::<TerrainGrid>();
    (0..grid.width)
        .filter(|&col| grid.cells[row][col] != 0)
        .collect()
}

/// What has burst since the last call.
fn bits(app: &mut App) -> Vec<Bits> {
    std::mem::take(&mut app.world_mut().resource_mut::<Burst>().0)
}

/// `damageDelay` is 0.33 s, and `health` is 3.
#[test]
fn a_bush_loses_its_leaves_blow_by_blow() {
    let mut app = yard(vec![doodad(BUSH, 0, 7, 1)]);
    assert_eq!(looks(&mut app), ["decor/bush1.rgba"]);
    blast(&mut app, 7, 1, 1);
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app), ["decor/bush1_damaged.rgba"]);
    assert_eq!(bits(&mut app), [Bits::Leaf]);
    // Too early to count.
    blast(&mut app, 7, 1, 1);
    wait(&mut app, 0.4);
    // The third point of health, and the last one.
    for _ in 0..2 {
        assert_eq!(looks(&mut app), ["decor/bush1_damaged.rgba"]);
        blast(&mut app, 7, 1, 1);
        wait(&mut app, 0.05);
    }
    assert_eq!(looks(&mut app), ["decor/bush1_skeleton.rgba"]);
    assert_eq!(bits(&mut app), [Bits::Leaf]);
    blast(&mut app, 7, 1, 50);
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app), ["decor/bush1_skeleton.rgba"]);
    assert!(bits(&mut app).is_empty());
}

#[test]
fn a_strong_blast_strips_a_bush_at_once() {
    let mut app = yard(vec![doodad(BUSH, 0, 7, 1), doodad(BUSH, 0, 15, 4)]);
    // `maxHealth` and 4.
    blast(&mut app, 7, 1, 7);
    wait(&mut app, 0.05);
    let left = ["decor/bush1_skeleton.rgba", "decor/bush1.rgba"];
    assert_eq!(looks(&mut app), left);
}

/// `Projectile` damages the doodads that it passes.
#[test]
fn a_bullet_breaks_the_pots_in_its_way_and_flies_on() {
    let mut app = yard(vec![doodad(INDOOR, POT, 5, 1), doodad(INDOOR, POT, 8, 1)]);
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.5, fire);
    assert_eq!(bits(&mut app), [Bits::Pot; 2]);
    assert!(looks(&mut app).is_empty());
    assert!(falling(&mut app).is_empty(), "they burst where they stood");
}

#[test]
fn skulls_take_no_blows_and_fall_with_the_ground_below_them() {
    let mut app = yard(vec![doodad(INDOOR, PILE_OF_SKULLS, 12, 4)]);
    blast(&mut app, 12, 4, 50);
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app).len(), 1);
    dig(&mut app, 12, 3);
    wait(&mut app, 0.05);
    assert!(looks(&mut app).is_empty());
    let start = falling(&mut app);
    assert_eq!(start.len(), 2);
    assert!(
        start.iter().all(|at| (55.0..60.0).contains(&at.y)),
        "{start:?}"
    );
    // They shake for 0.2 s first, and burst on the floor 48 px below.
    wait(&mut app, 0.1);
    assert_eq!(falling(&mut app)[0].y, start[0].y);
    assert!(bits(&mut app).is_empty());
    wait(&mut app, 0.6);
    assert!(falling(&mut app).is_empty());
    assert_eq!(bits(&mut app), [Bits::Bone; 2]);
}

/// `damageMooks`.
#[test]
fn a_falling_pot_strikes_the_enemy_below() {
    let mut app = yard(vec![doodad(INDOOR, POT, 12, 4)]);
    app.init_resource::<DoodadSprites>();
    let mook = spawn_mook(&mut app, Vec2::new(12.0 * TILE, 8.0), 5);
    dig(&mut app, 12, 3);
    wait(&mut app, 0.6);
    assert_eq!(bits(&mut app), [Bits::Pot]);
    assert!(app.world().get::<Mook>(mook).unwrap().alive);
    let blind = app.world().get::<MookExtra>(mook).unwrap().blind;
    assert_eq!(blind, 4.0);
}

/// `DoodadScaffolding.Collapse`: 0.25 s from one to the next, and then the
/// blocks above.
#[test]
fn scaffolds_come_down_one_after_another_and_bring_the_blocks_down() {
    let pillar = [4, 5, 6, 7].map(|row| doodad(SCAFFOLD_BEHIND, 1, 12, row));
    let mut app = yard(pillar.to_vec());
    app.world_mut().resource_mut::<TerrainGrid>().cells[8][11..15].fill(EARTH);
    dig(&mut app, 12, 3);
    // The lower three stand on the same block.
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app).len(), 1);
    assert_eq!(solid(&app, 8), [11, 12, 13, 14]);
    wait(&mut app, 0.3);
    assert!(looks(&mut app).is_empty());
    assert_eq!(solid(&app, 8), [11, 12, 13, 14]);
    wait(&mut app, 0.2);
    assert_eq!(solid(&app, 8), [11, 13, 14]);
    wait(&mut app, 0.3);
    assert_eq!(solid(&app, 8), [14]);
}

#[test]
fn the_scaffolds_behind_stand_the_shots_and_those_in_front_do_not() {
    let mut app = yard(vec![
        doodad(SCAFFOLD_BEHIND, 1, 7, 1),
        doodad(SCAFFOLD, 0, 7, 1),
    ]);
    blast(&mut app, 7, 1, 1);
    wait(&mut app, 0.05);
    assert_eq!(looks(&mut app).len(), 1);
    assert_eq!(bits(&mut app), [Bits::Wood]);
}

/// `flipCount`: the second one is mirrored, and a scaffold takes the picture below
/// instead when its number is odd.
#[test]
fn every_second_decoration_is_mirrored() {
    let skull = |col| doodad(OUTDOOR, 4, col, 1);
    let scaffold = |col| doodad(SCAFFOLD, 0, col, 1);
    let mut app = yard(vec![
        skull(1),
        skull(2),
        doodad(OUTDOOR, 1, 3, 1),
        scaffold(4),
        scaffold(5),
    ]);
    let world = app.world_mut();
    let mut all = world.query_filtered::<(&Sprite, &Transform), With<Decor>>();
    let mut all: Vec<_> = all
        .iter(world)
        .map(|(sprite, tf)| (tf.translation.x, sprite.flip_x, sprite.rect.unwrap().min.y))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mirrored: Vec<bool> = all.iter().map(|&(_, mirrored, _)| mirrored).collect();
    assert_eq!(mirrored, [false, true, false, false, false]);
    assert_eq!((all[3].2, all[4].2), (32.0, 16.0));
}

#[test]
fn random_scaffolds_are_of_one_cell() {
    let row = (0..20).map(|col| doodad(SCAFFOLD_BEHIND, -1, col, 1));
    let mut app = yard(row.collect());
    let world = app.world_mut();
    let mut all = world.query_filtered::<&Sprite, With<Decor>>();
    let sizes: Vec<_> = all.iter(world).map(|s| s.rect.unwrap().size()).collect();
    assert_eq!(sizes, [Vec2::new(19.0, 16.0); 20]);
}

/// `SlideDownOnStep`: 60 px/s that lose more than a fifth in every frame.
#[test]
fn an_impaled_mook_slides_down_a_little_under_the_hero() {
    const TOP: f32 = 16.0 + 12.86;
    let mut app = yard(vec![doodad(OUTDOOR, 0, 3, 1)]);
    place_hero(&mut app, Vec2::new(48.0, 40.0));
    let mut feet = vec![];
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        feet.push(player_state(&mut app).0.y);
    }
    let highest = feet.iter().position(|&y| (y - TOP).abs() < 0.3);
    assert!(highest.is_some(), "{feet:?}");
    let end = feet[89];
    assert!((TOP - 5.0..TOP - 4.0).contains(&end), "{end}");
    assert!((feet[60] - end).abs() < 0.01, "{}", feet[60]);
}

/// `HeroTransport.EnteringLevel` and `Map.DisturbWildLife`.
#[test]
fn the_seagulls_of_the_trees_fly_away_from_a_shot() {
    let trees = (0..20).map(|col| doodad(14, col % 6, col, 1));
    let trees: Vec<Doodad> = trees.collect();
    let mut app = yard(vec![]);
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    perch_gulls(&mut world.commands(), &sprites, BiomeTheme::Jungle, &trees);
    world.flush();
    app.add_systems(Update, fly_gulls.after(update_bullets));
    let highest = |app: &mut App| {
        let world = app.world_mut();
        let mut gulls = world.query_filtered::<&Transform, With<Gull>>();
        let heights: Vec<f32> = gulls.iter(world).map(|tf| tf.translation.y).collect();
        (heights.len(), heights.into_iter().fold(0.0, f32::max))
    };
    wait(&mut app, 0.5);
    let (count, top) = highest(&mut app);
    // About a third of 60 seats.
    assert!((10..30).contains(&count), "{count}");
    assert!(top < 16.0 + 93.0, "{top}");
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 1.5, fire);
    let (_, now) = highest(&mut app);
    assert!(now > top + 30.0, "{now}");
}

#[test]
fn a_melee_breaks_a_pot() {
    let furnish = || yard(vec![doodad(INDOOR, POT, 8, 1)]);
    let world = &mut furnish();
    let world = world.world_mut();
    let mut pots = world.query_filtered::<&Transform, With<Decor>>();
    let pot = pots.single(world).unwrap().translation.truncate();
    assert_melee_strikes(furnish, pot, Vec2::splat(8.0), |app| looks(app).is_empty());
}
