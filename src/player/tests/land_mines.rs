//! `MineFieldSign`, `Mine`, and `Block.CheckForMine`.

use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, idle};
use super::hanging::{furnish_all, hall};
use super::*;
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_mook_corpse};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::land_mine::{LandMine, update_land_mines};
use crate::level::{Doodad, LevelData};
use crate::terrain::{SANDBAG, TYRE};
use std::collections::BTreeSet;

const EARTH: u8 = 1;
const JUNGLE: u8 = 4;
/// How often a piece of ground is repeated.
const PIECES: usize = 60;
/// The cell of the only mine.
const CELL: (i32, i32) = (15, 0);
const X: f32 = CELL.0 as f32 * TILE;
/// The top of the ground.
const FLOOR: f32 = 8.0;

/// The columns of a piece with a mine, for every one of the pieces with these rows of
/// blocks and with signs in row 1.
fn plant(above: [u8; 7], ground: [u8; 7], signs: &[i32]) -> Vec<Vec<i32>> {
    plant_on(above, ground, signs, |_, _| ())
}

fn plant_on(
    above: [u8; 7],
    ground: [u8; 7],
    signs: &[i32],
    change: fn(&mut TerrainGrid, usize),
) -> Vec<Vec<i32>> {
    let cells = vec![
        ground.repeat(PIECES),
        above.repeat(PIECES),
        vec![0; 7 * PIECES],
    ];
    let mut app = hall(0, None);
    app.insert_resource(TerrainGrid {
        width: 7 * PIECES,
        height: 3,
        back: vec![vec![0; 7 * PIECES]; 3],
        cells,
        ..default()
    });
    let starts = (0..PIECES as i32).map(|piece| piece * 7);
    let doodads = starts.flat_map(|x| signs.iter().map(move |sign| sign_at(x + sign)));
    furnish_all(&mut app, JUNGLE, doodads.collect());
    let world = app.world_mut();
    world.resource_scope(|world, level: Mut<LevelData>| {
        world.resource_scope(|world, mut grid: Mut<TerrainGrid>| {
            (0..PIECES).for_each(|piece| change(&mut grid, piece * 7));
            let sprites = DoodadSprites::default();
            let commands = &mut world.commands();
            spawn_world_hazards_and_bosses(commands, &sprites, None, &grid, &level);
        });
    });
    world.flush();
    let mut pieces = vec![vec![]; PIECES];
    for (mine, tf) in world.query::<(&LandMine, &Transform)>().iter(world) {
        let (col, row) = mine.cell;
        assert_eq!(
            tf.translation.truncate(),
            Vec2::new(col as f32, row as f32) * TILE
        );
        assert_eq!((row, mine.fuse), (0, None));
        pieces[(col / 7) as usize].push(col % 7);
    }
    pieces
}

fn sign_at(x: i32) -> Doodad {
    Doodad {
        x,
        y: 1,
        dtype: 21,
        variation: 1,
    }
}

/// `SetupMines` and `TryPlaceMine`.
#[test]
fn a_mine_lies_in_one_of_the_blocks_around_its_sign() {
    let air = [0; 7];
    let flat = [EARTH; 7];
    for (what, above, ground, expected) in [
        ("flat", air, flat, vec![1, 2, 3, 4, 5]),
        ("a wall", [0, 0, 1, 0, 0, 0, 0], flat, vec![3, 4, 5]),
        ("a far wall", [0, 0, 0, 0, 0, 1, 0], flat, vec![1, 2, 3, 4]),
        ("a pit", air, [1, 1, 1, 1, 0, 1, 1], vec![1, 2, 3]),
        ("no ground", air, [1, 1, 1, 0, 1, 1, 1], vec![1, 2, 4, 5]),
    ] {
        let pieces = plant(above, ground, &[3]);
        assert!(pieces.iter().all(|mines| mines.len() == 1), "{what}");
        let seen: BTreeSet<i32> = pieces.concat().into_iter().collect();
        assert_eq!(Vec::from_iter(seen), expected, "{what}");
    }
}

/// `CanPlaceInBlock`.
#[test]
fn no_mine_lies_in_a_bridge_a_barrel_or_steel() {
    let (bridge, slab, steel, barrel, tank, roof) = (4, 12, 13, 16, 17, 20);
    for block in [bridge, slab, steel, barrel, tank, TYRE, roof, SANDBAG] {
        let pieces = plant([0; 7], [1, 1, 1, block, 1, 1, 1], &[3]);
        let seen: BTreeSet<i32> = pieces.concat().into_iter().collect();
        assert_eq!(Vec::from_iter(seen), [1, 2, 4, 5], "{block}");
    }
}

/// `CanPlaceInBlock(replacementBlockType)`.
#[test]
fn no_mine_lies_in_a_block_that_turns_into_steel() {
    let pieces = plant_on([0; 7], [EARTH; 7], &[3], |grid, x| {
        grid.steel_on_collapse
            .extend([1, 2, 4].map(|col| (x + col, 0)));
    });
    let seen: BTreeSet<i32> = pieces.concat().into_iter().collect();
    assert_eq!(Vec::from_iter(seen), [3, 5]);
}

/// `block.mine != null`.
#[test]
fn no_block_holds_two_mines() {
    for mines in plant([0; 7], [EARTH; 7], &[2, 3, 4]) {
        let places: BTreeSet<i32> = mines.iter().copied().collect();
        assert_eq!((mines.len(), places.len()), (3, 3), "{mines:?}");
    }
    let one_place = [0, 0, 0, EARTH, 0, 0, 0];
    for mines in plant([0; 7], one_place, &[2, 4]) {
        assert_eq!(mines, [3]);
    }
}

/// The hero far away from a mine in a flat floor.
fn mined() -> App {
    let mut app = hall(0, None);
    app.add_systems(Update, update_land_mines.after(update_bullets));
    let looks = (
        Sprite::default(),
        Transform::from_xyz(X, CELL.1 as f32 * TILE, 0.0),
    );
    app.world_mut().spawn((LandMine::new(CELL), looks));
    step_app(&mut app, idle());
    assert_eq!(fuse(&mut app), Some(None));
    app
}

/// The seconds left if there is a mine and if it beeps.
fn fuse(app: &mut App) -> Option<Option<f32>> {
    let world = app.world_mut();
    let mut mines = world.query::<&LandMine>();
    mines.iter(world).map(|mine| mine.fuse).last()
}

fn beeps(app: &mut App) -> bool {
    fuse(app) != Some(None)
}

/// The blasts of this frame, and how many of them hurt the hero.
fn blasts(app: &App) -> (Vec<Vec2>, usize) {
    let blasts = app.world().resource::<Messages<Explosion>>();
    let deadly = app.world().resource::<Messages<EnemyExplosion>>();
    (
        blasts
            .iter_current_update_messages()
            .map(|b| b.pos)
            .collect(),
        deadly.iter_current_update_messages().count(),
    )
}

/// `CheckForTraps`: a ray from the middle and 3 px to every side.
#[test]
fn a_step_on_the_block_of_a_mine_sets_it_off() {
    for (aside, height, expected) in [
        (0.0, 0.0, true),
        (10.5, 0.0, true),
        (-10.5, 0.0, true),
        (11.5, 0.0, false),
        (-11.5, 0.0, false),
        (0.0, 9.0, true),
        (0.0, 13.0, false),
    ] {
        let mut app = mined();
        place_hero(&mut app, Vec2::new(X + aside, FLOOR + height));
        step_app(&mut app, idle());
        assert_eq!(beeps(&mut app), expected, "hero at {aside}, {height}");

        let mut app = mined();
        let place = Vec2::new(X + aside, FLOOR + height);
        let mook = enemy(&mut app, MookKind::Regular, place, false);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
        step_app(&mut app, idle());
        assert_eq!(beeps(&mut app), expected, "enemy at {aside}, {height}");
    }
}

#[test]
fn a_mine_does_not_feel_who_is_below_it() {
    let mut app = mined();
    let (cell, world) = ((CELL.0, 4), app.world_mut());
    world.resource_mut::<TerrainGrid>().cells[4][cell.0 as usize] = EARTH;
    let mut mines = world.query::<&mut LandMine>();
    mines.single_mut(world).unwrap().cell = cell;
    place_hero(&mut app, Vec2::new(X, FLOOR));
    run_for(&mut app, 0.2, idle());
    assert!(!beeps(&mut app));
}

#[test]
fn a_body_sets_a_mine_off_when_it_falls_on_it() {
    let mut app = mined();
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let (place, kind) = (Vec2::new(X, FLOOR + 30.0), MookKind::Regular);
    let commands = &mut world.commands();
    spawn_mook_corpse(
        commands,
        Some(&sprites),
        place,
        Vec2::ZERO,
        1.0,
        kind,
        Some(9),
    );
    world.flush();
    step_app(&mut app, idle());
    assert!(!beeps(&mut app));
    run_for(&mut app, 0.4, idle());
    assert!(beeps(&mut app));
}

#[test]
fn an_invulnerable_hero_does_not_set_a_mine_off() {
    let mut app = mined();
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().invuln = 9.0;
    place_hero(&mut app, Vec2::new(X, FLOOR));
    run_for(&mut app, 0.2, idle());
    assert!(!beeps(&mut app));
}

/// `DetonationProcess` and `Explode(-10)`.
#[test]
fn a_mine_beeps_for_a_while_and_then_hurts_everyone() {
    let mut app = mined();
    place_hero(&mut app, Vec2::new(X, FLOOR));
    step_app(&mut app, idle());
    let heard = app.world().resource::<Messages<Sfx>>();
    let heard = heard.iter_current_update_messages();
    assert_eq!(heard.filter(|sfx| **sfx == Sfx::TargetBeep).count(), 1);
    let world = app.world_mut();
    let mut mines = world.query_filtered::<(&Sprite, &Transform), With<LandMine>>();
    let (sprite, tf) = mines.single(world).unwrap();
    assert_eq!(sprite.rect, Some(Rect::new(16.0, 0.0, 32.0, 16.0)));
    assert!(tf.translation.z > Z_PLAYER, "before the units");
    // He runs away.
    place_hero(&mut app, at(4, 1));
    let steps = (1..60).find(|_| {
        step_app(&mut app, idle());
        fuse(&mut app).is_none()
    });
    let time = steps.unwrap() as f32 / 60.0;
    assert!((0.28..=0.32).contains(&time), "{time}");
    assert_eq!(blasts(&app), (vec![Vec2::new(X, 0.0)], 1));
}

/// `Block.Collapse`: `Detonate(immediate: true)`, and `Explode(5)` spares the heroes.
#[test]
fn a_mine_goes_off_at_once_with_its_block_and_spares_the_hero() {
    for is_lit in [false, true] {
        let mut app = mined();
        if is_lit {
            place_hero(&mut app, Vec2::new(X, FLOOR));
            step_app(&mut app, idle());
            place_hero(&mut app, at(4, 1));
        }
        let (col, row) = (CELL.0 as usize, CELL.1 as usize);
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][col] = 0;
        step_app(&mut app, idle());
        assert_eq!(fuse(&mut app), None);
        assert_eq!(blasts(&app), (vec![Vec2::new(X, 0.0)], 0), "{is_lit}");
    }
}

/// Only its block feels them.
#[test]
fn a_shot_and_a_blast_near_a_mine_do_not_set_it_off() {
    let mut app = mined();
    let shot = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 9.0,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_xyz(X - 20.0, FLOOR + 6.0, Z_BULLET);
    let shot = app.world_mut().spawn((shot, Sprite::default(), tf)).id();
    app.world_mut().write_message(WreckBlast {
        pos: Vec2::new(X, FLOOR + 8.0),
        damage: 12,
        units: UnitBlast::new(48.0, 32.0, 200.0, 120.0),
        gives_grace: false,
    });
    run_for(&mut app, 0.1, idle());
    assert!(!beeps(&mut app));
    let tf = app.world().get::<Transform>(shot).expect("it flies on");
    assert!(tf.translation.x > X + 5.0);
}

/// `Grenade.Bounce`: only a fall faster than 40 px/s, and not of what breaks.
#[test]
fn a_grenade_that_falls_on_a_mine_sets_it_off() {
    let of = |class| {
        let bros = bro_defs::BROS.iter().map(|bro| bro.special);
        let mut specials = bros.filter(|special| special.class == class);
        specials.next().unwrap()
    };
    for (class, height, expected) in [
        ("Grenade", 30.0, true),
        ("Grenade", 5.0, false),
        ("GrenadeMolotov", 30.0, false),
    ] {
        let mut app = mined();
        let grenade = Grenade {
            vel: Vec2::ZERO,
            life: 9.0,
            spin: 0.0,
            def: of(class),
            stuck: false,
        };
        let tf = Transform::from_xyz(X, FLOOR + height, 0.0);
        let grenade = app.world_mut().spawn((grenade, Sprite::default(), tf)).id();
        // The fire of a bottle breaks the block later.
        let lit = (0..30).any(|_| {
            step_app(&mut app, idle());
            matches!(fuse(&mut app), Some(Some(_)))
        });
        assert_eq!(lit, expected, "{class} from {height}");
        if lit {
            let tf = app.world().get::<Transform>(grenade).unwrap();
            let rest = tf.translation.y - FLOOR;
            assert!(rest < 8.0, "{rest} px above the mine");
        }
    }
}
