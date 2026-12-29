//! Alien eggs (`AlienEggBlock`, `AlienEggExplosive`).

use super::barrels::{count, grid, wait_until};
use super::hanging::hall;
use super::*;
use crate::acid::Acid;
use crate::boomer::{Vomit, fly_vomit};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, feet_of, update_lit_barrels};
use crate::eggs::{ACID_EGG, EGG, Egg, spawn_eggs, update_eggs, upright};
use crate::level::parse_level;
use crate::terrain::{TerrainHealth, damage_terrain_cell, update_block_collapse};

const EARTH: u8 = 14;
/// The column of the egg, far from the hero in column 3.
const COL: usize = 12;
/// `LaunchFaceHugger` of an egg on its right side, before the first step.
const THROWN: Vec2 = Vec2::new(280.0, 100.0);

/// A hall with a ceiling in row 6 and `raw` in some cells.
fn nest(cells: &[(usize, usize, u8)]) -> App {
    let mut app = hall(0, Some(6));
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for &(x, y, raw) in cells {
        grid.cells[y][x] = raw;
    }
    let grid = grid.clone();
    app.insert_resource(TerrainHealth::from_grid(&grid));
    let world = app.world_mut();
    spawn_eggs(&mut world.commands(), &DoodadSprites::default(), &grid);
    world.flush();
    app.add_systems(
        Update,
        (
            update_eggs,
            fly_vomit,
            update_lit_barrels,
            update_block_collapse,
        )
            .chain()
            .before(update_barrel_explosions),
    );
    app
}

fn idle() -> PlayerInput {
    PlayerInput::default()
}

fn hit(app: &mut App, (x, y): (usize, usize), damage: i32) {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, x, y, damage)
        });
}

/// The aliens, and where their feet are.
fn aliens(app: &mut App) -> Vec<(MookKind, Vec2, Mook)> {
    let world = app.world_mut();
    let mut q = world.query::<(&Mook, &MookExtra, &Transform)>();
    q.iter(world)
        .map(|(mook, ex, tf)| {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            (ex.kind, feet, mook.clone())
        })
        .collect()
}

fn place_hero(app: &mut App, feet: Vec2) {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    let mut tf = heroes.single_mut(world).unwrap();
    tf.translation.x = feet.x;
    tf.translation.y = feet.y + SPRITE_OFFSET_Y;
}

/// Numbers of eggs that stand, hang, and stick to a wall on their left or right.
fn turns_of(level: &str, raw: u8) -> Option<[usize; 4]> {
    let path = crate::assets::local_assets_dir().join(format!("levels/{level}.full"));
    let level = parse_level(&std::fs::read_to_string(path).ok()?).unwrap();
    let grid = TerrainGrid::from_level(&level);
    let mut turns = [0; 4];
    for y in 0..grid.height {
        for x in (0..grid.width).filter(|&x| grid.cells[y][x] == raw) {
            let place = [0, 2, -1, 1]
                .iter()
                .position(|&t| t == upright(&grid, x, y));
            turns[place.unwrap()] += 1;
        }
    }
    Some(turns)
}

/// `SetEggRotation`.
#[test]
fn an_egg_grows_from_the_block_that_holds_it() {
    for (level, raw, turns) in [
        ("level_alien1", EGG, [4, 15, 6, 2]),
        ("level_alien1", ACID_EGG, [4, 7, 1, 1]),
        ("level_sandworm", EGG, [2, 3, 0, 0]),
    ] {
        if let Some(found) = turns_of(level, raw) {
            assert_eq!(found, turns, "{level} {raw}");
        }
    }
}

/// `StandingOnBlock`, `RunAnimation`, `LaunchFaceHugger` and `Disintegrate`.
#[test]
fn an_egg_opens_under_the_hero_and_lets_a_facehugger_out() {
    let mut app = nest(&[(COL, 1, EGG)]);
    run_for(&mut app, 1.0, idle());
    assert_eq!(count::<Egg>(&mut app), 1);
    place_hero(&mut app, Vec2::new(COL as f32 * TILE, 24.0));
    let hatched = wait_until(&mut app, "it hatches", |app| !aliens(app).is_empty());
    // 3 to 5 pulses of 5 frames, and 7 more, of 0.05 to 0.1 s each.
    let time = hatched as f32 / 60.0;
    assert!((1.0..=3.4).contains(&time), "{time}");
    let (kind, _, mook) = aliens(&mut app).remove(0);
    assert_eq!(kind, MookKind::AlienFaceHugger);
    let vel = mook.vel;
    assert!(vel.y > 200.0 && vel.x.abs() <= 100.0, "{vel}");
    assert_eq!(grid(&app).raw(COL as i32, 1), 0, "nobody stands on it");
    let gone = wait_until(&mut app, "it falls apart", |app| count::<Egg>(app) == 0);
    let time = gone as f32 / 60.0;
    assert!((0.2..=0.55).contains(&time), "{time}");
    assert_eq!(aliens(&mut app).len(), 1);
}

/// `LaunchFaceHugger` of an egg on a wall, and `spawnBaneling`.
#[test]
fn an_explosive_egg_on_a_wall_throws_a_melter_aside() {
    // Only its right side is free.
    let mut app = nest(&[
        (COL - 1, 2, EARTH),
        (COL, 1, EARTH),
        (COL, 3, EARTH),
        (COL, 2, ACID_EGG),
    ]);
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .write(Explosion {
            pos: Vec2::new((COL + 3) as f32, 2.0) * TILE,
            radius: 1.0,
            damage: 1,
            ..default()
        });
    wait_until(&mut app, "it hatches", |app| !aliens(app).is_empty());
    let (kind, _, mook) = aliens(&mut app).remove(0);
    assert_eq!(kind, MookKind::AlienMelter);
    assert!((mook.vel.x - THROWN.x).abs() < 20.0, "{}", mook.vel);
    assert_eq!(count::<BarrelExplosion>(&mut app), 0);
}

/// `AlienEggListener`: it hears a shot, and not one far away.
#[test]
fn a_shot_near_by_wakes_an_egg() {
    for (gap, wakes) in [(40.0, true), (70.0, false)] {
        let mut app = nest(&[(COL, 1, EGG)]);
        let at = Vec2::new(COL as f32 * TILE - gap, 24.0);
        let shot = Bullet {
            vel: Vec2::ZERO,
            life: 0.05,
            anim_time: 0.0,
            def: crate::assets::bro_defs::BROS[0].projectile,
            pierce_left: 0,
            hit_cooldown: 0.0,
        };
        let shot = (shot, Transform::from_translation(at.extend(0.0)));
        let shot = app.world_mut().spawn(shot).id();
        step_app(&mut app, idle());
        app.world_mut().despawn(shot);
        // The delay of up to 4 s, and the opening.
        run_for(&mut app, 4.0 + 3.5, idle());
        assert_eq!(aliens(&mut app).len(), usize::from(wakes), "{gap}");
    }
}

/// `Map.DisturbWildLife` does not reach the `AlienEggListener`.
#[test]
fn a_scream_does_not_wake_an_egg() {
    let mut app = nest(&[(COL, 1, EGG)]);
    let at = Vec2::new(COL as f32 * TILE - 20.0, 24.0);
    app.world_mut()
        .write_message(Whisper::Cry { at, range: 70.0 });
    run_for(&mut app, 4.0 + 3.5, idle());
    assert_eq!(aliens(&mut app).len(), 0);
}

/// `health`, `CreateGibs`: the alien dies in it.
#[test]
fn eight_damage_kills_an_egg_with_its_facehugger() {
    let mut app = nest(&[(COL, 1, EGG)]);
    hit(&mut app, (COL, 1), 7);
    run_for(&mut app, 1.0, idle());
    assert_eq!(count::<Egg>(&mut app), 1);
    hit(&mut app, (COL, 1), 1);
    run_for(&mut app, 0.1, idle());
    assert_eq!(count::<Egg>(&mut app), 0);
    assert_eq!(aliens(&mut app).len(), 0);
}

/// `RunExploding` and `Explode`.
#[test]
fn a_hit_sets_an_explosive_egg_off() {
    for (damage, fuse) in [(1, 0.27), (8, 0.0)] {
        let mut app = nest(&[(COL, 1, ACID_EGG)]);
        app.add_systems(
            Update,
            crate::acid::splash_heroes.after(update_barrel_explosions),
        );
        place_hero(&mut app, Vec2::new((COL as f32 - 1.5) * TILE, 8.0));
        hit(&mut app, (COL, 1), damage);
        let frames = wait_until(&mut app, "it explodes", |app| {
            grid(app).raw(COL as i32, 1) == 0
        });
        let time = frames as f32 / 60.0;
        assert!((time - fuse).abs() <= 0.04, "{damage}: {time}");
        run_for(&mut app, 0.05, idle());
        assert_eq!(count::<Egg>(&mut app), 0);
        assert_eq!(count::<Acid>(&mut app), 1, "it covers the hero in acid");
        assert_eq!(aliens(&mut app).len(), 0);
    }
}

/// `Disturb`, `StartFalling` and `Bounce`: a deep fall frees the alien.
#[test]
fn a_hanging_egg_falls_when_it_is_hit() {
    for (row, ceiling, survives) in [(5, 6, true), (2, 3, false)] {
        let mut app = nest(&[(COL, ceiling, EARTH), (COL, row, EGG)]);
        hit(&mut app, (COL, row), 1);
        run_for(&mut app, 0.3, idle());
        assert_ne!(grid(&app).raw(COL as i32, row as i32), 0, "it shakes");
        wait_until(&mut app, "it bursts", |app| count::<Egg>(app) == 0);
        assert_eq!(grid(&app).raw(COL as i32, row as i32), 0);
        let found = aliens(&mut app);
        assert_eq!(found.len(), usize::from(survives), "{row}");
        if let Some((kind, feet, mook)) = found.first() {
            assert_eq!(*kind, MookKind::AlienFaceHugger);
            assert!(feet.y < 24.0, "{feet}");
            assert!(mook.stun > 1.5);
            let mut bodies = app.world_mut().query::<&MookExtra>();
            let body = bodies.single(app.world()).unwrap();
            assert_eq!(body.dazed, 2.0);
        }
    }
}

/// `HitUnits` of a falling egg.
#[test]
fn a_falling_egg_kills_an_enemy_and_only_wets_the_hero() {
    let below = Vec2::new(COL as f32 * TILE, 8.0);
    let mut app = nest(&[(COL, 5, EGG)]);
    let mook = spawn_mook(&mut app, below, 15);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    hit(&mut app, (COL, 5), 1);
    wait_until(&mut app, "it bursts", |app| count::<Egg>(app) == 0);
    assert!(app.world().get::<Mook>(mook).is_none());

    let mut app = nest(&[(COL, 5, EGG)]);
    place_hero(&mut app, below);
    hit(&mut app, (COL, 5), 1);
    wait_until(&mut app, "it bursts", |app| count::<Egg>(app) == 0);
    assert_eq!(aliens(&mut app).len(), 0, "it broke on his head");
    let world = app.world_mut();
    assert!(!world.query::<&PlayerLife>().single(world).unwrap().dead);
}

/// An egg does not turn into rubble with the block below it.
#[test]
fn an_egg_falls_with_its_ground() {
    let mut app = nest(&[(COL, 1, EARTH), (COL, 2, EGG)]);
    run_for(&mut app, 0.1, idle());
    hit(&mut app, (COL, 1), 10);
    run_for(&mut app, 0.2, idle());
    assert_eq!(count::<Egg>(&mut app), 1);
    assert_eq!(grid(&app).raw(COL as i32, 2), EGG);
    wait_until(&mut app, "it bursts", |app| count::<Egg>(app) == 0);
    assert_eq!(count::<crate::terrain::FallingBlock>(&mut app), 0);
}

/// `Push` and `FinishRoll`.
#[test]
fn an_egg_that_the_hero_rolls_opens() {
    let mut app = nest(&[(COL, 1, EGG)]);
    place_hero(&mut app, Vec2::new((COL - 1) as f32 * TILE, 8.0));
    let mut frames = 0;
    while grid(&app).raw(COL as i32 + 1, 1) != EGG {
        step_app(&mut app, hold(false, false, false, true));
        frames += 1;
        assert!(frames < 30, "it rolls");
    }
    assert_eq!(grid(&app).raw(COL as i32, 1), 0);
    wait_until(&mut app, "it hatches", |app| !aliens(app).is_empty());
    let (_, _, mook) = aliens(&mut app).remove(0);
    assert!(mook.vel.distance(THROWN) < 20.0, "it lies on its side");
}

/// `RunPulse` of `hangingFromCeiling`.
#[test]
fn a_hanging_explosive_egg_drips_on_the_hero_below() {
    let mut app = nest(&[(COL, 5, ACID_EGG)]);
    run_for(&mut app, 7.0, idle());
    assert_eq!(count::<Vomit>(&mut app), 0, "nobody is there");
    place_hero(&mut app, Vec2::new(COL as f32 * TILE + 4.0, 8.0));
    wait_until(&mut app, "it drips", |app| count::<Vomit>(app) == 1);
    wait_until(&mut app, "the drop covers him", |app| {
        count::<Acid>(app) == 1
    });
    assert_eq!(count::<Egg>(&mut app), 1);
}
