//! Slime on the blocks (`EffectsController.CreateSlimeCover`, `SlimeGroundCover`).

use super::hanging::hall;
use super::*;
use crate::doodads::{DoodadSprites, MookCorpse, MookExtra, MookKind, spawn_mook_corpse};
use crate::slime::{SlimeCover, SlimeSpill, bleed_slime, eat_blocks, spill_slime};
use crate::stains::Side;

const SETH: usize = 38;
const EARTH: u8 = 1;
const ROCK: u8 = 21;
/// Between the blocks (11, 1) and (13, 1).
const PIT: Vec2 = Vec2::new(192.0, 16.0);

type Cell = (usize, usize);

/// A bro on a floor of rock in the row 0, and blocks of earth.
fn cave(id: usize, blocks: &[Cell]) -> App {
    let mut app = hall(id, None);
    let world = app.world_mut();
    let mut grid = world.resource_mut::<TerrainGrid>();
    grid.cells[0].fill(ROCK);
    for &(col, row) in blocks {
        grid.cells[row][col] = EARTH;
    }
    let hp = TerrainHealth::from_grid(&grid);
    world.insert_resource(hp);
    app.add_systems(
        Update,
        (bleed_slime, spill_slime, eat_blocks)
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn spill(app: &mut App, spill: SlimeSpill, at: Vec2) {
    app.world_mut().spawn(spill.at(at));
    step_app(app, PlayerInput::default());
}

fn covers(app: &mut App) -> Vec<((i32, i32), Side, i32)> {
    let world = app.world_mut();
    let mut covers = world.query::<&SlimeCover>();
    let covers = covers.iter(world).map(|c| (c.cell, c.side, c.damage));
    let mut covers = Vec::from_iter(covers);
    covers.sort_by_key(|c| c.0);
    covers
}

fn hp(app: &App, (col, row): Cell) -> i32 {
    app.world().resource::<TerrainHealth>().hp[row][col]
}

fn raw(app: &App, (col, row): Cell) -> u8 {
    app.world().resource::<TerrainGrid>().cells[row][col]
}

/// `CreateSlimeCover`: a ray to every block around, and the side that it hits.
#[test]
fn slime_covers_the_open_sides_in_reach() {
    let blocks = [(11, 1), (13, 1), (12, 2)];
    let pit = SlimeSpill::new(24.0, 5);
    let left = ((11, 1), Side::Right, 5);
    let floor = ((12, 0), Side::Top, 5);
    let roof = ((12, 2), Side::Bottom, 5);
    let right = ((13, 1), Side::Left, 5);
    let downward = SlimeSpill {
        is_downward: true,
        ..pit
    };
    for (slime, expected) in [
        (pit, vec![left, floor, roof, right]),
        (downward, vec![left, floor, right]),
        (SlimeSpill::new(6.0, 5), vec![]),
    ] {
        let mut app = cave(0, &blocks);
        spill(&mut app, slime, PIT);
        assert_eq!(covers(&mut app), expected, "{slime:?}");
        assert_eq!(count::<SlimeSpill>(&mut app), 0);
        // The picture lies on the side.
        let world = app.world_mut();
        let mut looks = world.query::<(&SlimeCover, &Transform)>();
        for (cover, tf) in looks.iter(world) {
            let way = match cover.side {
                Side::Top => Vec2::Y,
                Side::Bottom => Vec2::NEG_Y,
                Side::Left => Vec2::NEG_X,
                Side::Right => Vec2::X,
            };
            let middle = Vec2::new(cover.cell.0 as f32, cover.cell.1 as f32) * TILE;
            let at = tf.translation.truncate();
            assert!(at.distance(middle + way * 16.0) < 0.01, "{at}");
            assert!((tf.rotation * Vec3::Y).truncate().distance(way) < 0.01);
        }
    }
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// `SlimeGroundCover.Setup`: it starts at an age of 0 to 1 s, dies at 2 s, and
/// only then hurts the block.
#[test]
fn slime_eats_its_block_after_a_while() {
    let mut app = cave(0, &[(12, 0)]);
    let spill_all = [11, 12, 13].map(|col| Vec2::new(col as f32 * TILE, 12.0));
    for at in spill_all {
        app.world_mut().spawn(SlimeSpill::new(5.0, 5).at(at));
    }
    wait(&mut app, 0.95);
    assert_eq!(covers(&mut app).len(), 3);
    assert_eq!((hp(&app, (11, 0)), hp(&app, (12, 0))), (10, 4));
    wait(&mut app, 1.1);
    assert_eq!(covers(&mut app), []);
    assert_eq!((hp(&app, (11, 0)), hp(&app, (13, 0))), (5, 5));
    assert_eq!(raw(&app, (12, 0)), 0, "5 are enough for earth");
}

/// `SlimeGroundCover.AddSlime`.
#[test]
fn more_slime_lasts_longer_until_it_is_too_much() {
    let mut app = cave(0, &[]);
    let at = Vec2::new(192.0, 12.0);
    for drops in 1..=8 {
        spill(&mut app, SlimeSpill::new(5.0, 1), at);
        wait(&mut app, 0.5);
        assert_eq!(covers(&mut app), [((12, 0), Side::Top, drops)]);
    }
    assert_eq!(hp(&app, (12, 0)), 10);
    spill(&mut app, SlimeSpill::new(5.0, 8), at);
    assert_eq!(covers(&mut app), []);
    assert_eq!(raw(&app, (12, 0)), 0);
}

#[test]
fn slime_goes_with_its_block() {
    let mut app = cave(0, &[(12, 1)]);
    spill(&mut app, SlimeSpill::new(6.0, 5), Vec2::new(192.0, 28.0));
    assert_eq!(covers(&mut app).len(), 1);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][12] = 0;
    wait(&mut app, 0.05);
    assert_eq!(covers(&mut app), []);
    assert_eq!(hp(&app, (12, 0)), 10);
}

fn dead(app: &mut App, kind: MookKind, height: f32) {
    let feet = Vec2::new(192.0, 8.0 + height);
    let pos = feet + Vec2::Y * kind.frame_dims().2;
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let commands = &mut world.commands();
    spawn_mook_corpse(commands, Some(&sprites), pos, Vec2::ZERO, 1.0, kind, None);
    world.flush();
}

/// `AlienXenomorph.Death`, and the fourth frame of `AlienBrute.AnimateActualDeath`.
#[test]
fn dying_aliens_spill_their_blood() {
    let mut app = cave(0, &[]);
    dead(&mut app, MookKind::Regular, 0.0);
    wait(&mut app, 0.5);
    assert_eq!(covers(&mut app), []);

    dead(&mut app, MookKind::AlienXenomorph, 0.0);
    wait(&mut app, 0.05);
    let slime = covers(&mut app);
    assert!(slime.len() >= 3, "{slime:?}");
    assert!(slime.iter().all(|c| c.1 == Side::Top && c.2 == 15));

    let mut app = cave(0, &[]);
    dead(&mut app, MookKind::AlienBrute, 40.0);
    let mut lies = 0.0;
    while covers(&mut app).is_empty() && lies < 1.0 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let mut bodies = world.query::<&MookCorpse>();
        let body = bodies.single(world).unwrap();
        lies = if body.grounded { body.time } else { 0.0 };
    }
    assert!((0.12..0.17).contains(&lies), "{lies}");
    let slime = covers(&mut app);
    assert!(slime.iter().all(|c| c.1 == Side::Top && c.2 == 12));
    let before = slime.len();
    wait(&mut app, 0.3);
    assert_eq!(covers(&mut app).len(), before, "only once");
}

/// `SlimeDrop.ProjectileApplyDamageToBlock` and `MakeEffects` of `FlyVomit`: at a
/// block, at an enemy, and at the end of its life.
#[test]
fn seths_vomit_covers_the_ground() {
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    for (target, is_old, touch) in [
        (None, false, vec![2]),
        (Some(20.0), false, vec![]),
        (None, true, vec![]),
    ] {
        let mut app = cave(SETH, &[]);
        let hero = player_state(&mut app).0;
        let mook = target.map(|dx| spawn_mook(&mut app, hero + Vec2::new(dx, 0.0), 99));
        step_app(&mut app, fire);
        let world = app.world_mut();
        for mut shot in world.query::<&mut Bullet>().iter_mut(world) {
            shot.life = if is_old { 0.01 } else { shot.life };
        }
        for _ in 0..60 {
            if covers(&mut app).is_empty() {
                step_app(&mut app, PlayerInput::default());
            }
        }
        let slime = covers(&mut app);
        assert!(slime.iter().all(|c| c.1 == Side::Top && c.2 == 5));
        assert!(slime.len() > 1, "{target:?} {is_old}: {slime:?}");
        let hurt = (0..20)
            .map(|col| 10 - hp(&app, (col, 0)))
            .filter(|&d| d > 0);
        assert_eq!(Vec::from_iter(hurt), touch, "{target:?} {is_old}");
        let hurt = mook.map(|mook| app.world().get::<MookExtra>(mook).unwrap().hp < 99);
        assert_eq!(hurt, target.map(|_| true));
    }
}
