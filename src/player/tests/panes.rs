//! `DoodadDestroyable` without health: windows, gratings, and the heads of lamps.

use super::beefy_satan::place_hero;
use super::hanging::{hall, stab};
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::decor::{Decor, spawn_decor, strike_decor};
use crate::doodads::{DoodadSprites, EnemyBullet, Mook, MookCorpse, MookExtra, MookKind};
use crate::doodads::{resolve_doodad_hits, update_enemy_bullets};
use crate::doors::{Door, Pane, hang_door, run_doors};
use crate::level::{BiomeTheme, Doodad};
use crate::vehicles::ride_roofs;

const RAMBRO: usize = 0;
const EARTH: u8 = 1;
const FLOOR: f32 = 8.0;
/// The column of the glass, its middle, and the row of its lintel.
const COL: usize = 8;
const X: f32 = 128.0;
const LINTEL: usize = 3;

const WINDOW: (u16, i32) = (12, 0);
const VENT_LEFT: (u16, i32) = (12, 6);
const VENT_TOP: (u16, i32) = (12, 8);
const VENT: (u16, i32) = (77, 0);
const STREET_LAMP: (u16, i32) = (11, 4);
const CEILING_LAMP: (u16, i32) = (12, 15);
/// The row of a corridor over the hall, and the one of its floor.
const DECK: usize = 6;

/// A hall in the City with things in the cells, and the hero on its floor at `x`.
pub(super) fn room_with(
    x: f32,
    things: &[((u16, i32), i32, i32)],
    build: impl FnOnce(&mut TerrainGrid),
) -> App {
    let mut app = hall(RAMBRO, None);
    let mut grid = app.world().resource::<TerrainGrid>().clone();
    grid.is_city = true;
    build(&mut grid);
    let doodads = things.iter().map(|&((dtype, variation), x, y)| Doodad {
        x,
        y,
        dtype,
        variation,
    });
    let doodads: Vec<_> = doodads.collect();
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, &doodads);
    world.flush();
    app.insert_resource(grid);
    app.add_systems(
        Update,
        (
            run_doors.after(update_player).before(resolve_doodad_hits),
            (strike_decor, ride_roofs)
                .chain()
                .after(resolve_doodad_hits)
                .before(update_bullets),
            update_enemy_bullets.after(update_bullets),
        ),
    );
    place_hero(&mut app, Vec2::new(x, FLOOR));
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

/// The hero at `x` near a window in a wall.
fn house(x: f32) -> App {
    room_with(x, &[(WINDOW, COL as i32, 1)], |grid| {
        grid.cells[LINTEL][COL] = EARTH;
    })
}

/// A grating in the floor of a corridor, and the hero `hero` from the middle of
/// the column in that floor.
fn shaft(hero: Vec2) -> App {
    let mut app = room_with(X, &[(VENT_TOP, COL as i32, DECK as i32)], |grid| {
        grid.cells[DECK].fill(EARTH);
        grid.cells[DECK][COL] = 0;
    });
    place_hero(&mut app, deck() + hero);
    app
}

/// The top of the floor over the hall, where the grating is.
fn deck() -> Vec2 {
    Vec2::new(X, DECK as f32 * TILE + 8.0)
}

/// Which of the three pictures every decoration shows, from the left to the right.
fn looks(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut all = world.query_filtered::<(&Transform, &Sprite), With<Decor>>();
    let mut all: Vec<_> = all.iter(world).collect();
    all.sort_by(|a, b| a.0.translation.x.total_cmp(&b.0.translation.x));
    let look = |sprite: &Sprite| sprite.rect.unwrap().min.x / sprite.rect.unwrap().width();
    all.into_iter().map(|(_, sprite)| look(sprite)).collect()
}

const WHOLE: f32 = 0.0;
const BROKEN: f32 = 2.0;

/// Steps for a while. Returns where glass has burst.
fn watch(app: &mut App, seconds: f32, input: PlayerInput) -> Vec<Vec2> {
    let mut bursts = vec![];
    for i in 0..(seconds * 60.0) as usize {
        step_app(app, if i == 0 { input } else { held(input) });
        let mut seen = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        bursts.extend(seen.drain().filter_map(|event| match event {
            VfxEvent::Bits {
                bits: Bits::Shards,
                pos,
                ..
            } => Some(pos),
            _ => None,
        }));
    }
    bursts
}

fn held(input: PlayerInput) -> PlayerInput {
    PlayerInput {
        jump_just_pressed: false,
        jump_button_just_pressed: false,
        ..input
    }
}

fn wait(app: &mut App, seconds: f32) -> Vec<Vec2> {
    watch(app, seconds, PlayerInput::default())
}

fn walk(side: f32) -> PlayerInput {
    hold(false, false, side < 0.0, side > 0.0)
}

fn hero_shot(app: &mut App, at: Vec2, vel: Vec2) -> Entity {
    let bullet = Bullet {
        vel,
        life: 1.0,
        anim_time: 0.0,
        def: bro_defs::ProjectileDef {
            damage: 1,
            ..bro_defs::BROS[RAMBRO].projectile
        },
        pierce_left: 0,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation(at.extend(0.0));
    let world = app.world_mut();
    world.spawn((bullet, Sprite::default(), tf)).id()
}

fn enemy_shot(app: &mut App, x: f32) {
    let vel = Vec2::new(-300.0, 0.0);
    let tf = Transform::from_xyz(x, FLOOR + 9.0, 0.0);
    let bullet = EnemyBullet { vel, life: 1.0 };
    app.world_mut().spawn((bullet, Sprite::default(), tf));
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn x_of(app: &App, entity: Entity) -> f32 {
    app.world().get::<Transform>(entity).unwrap().translation.x
}

/// `Projectile.HitFragile`: it bounces off a door only.
#[test]
fn a_shot_of_the_hero_breaks_the_window_and_flies_on() {
    let mut app = house(40.0);
    assert_eq!(looks(&mut app), [WHOLE]);
    let shot = hero_shot(&mut app, Vec2::new(90.0, FLOOR + 9.0), Vec2::X * 300.0);
    let bursts = wait(&mut app, 0.2);
    assert_eq!(bursts, [Vec2::new(X, 24.0)]);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert!(x_of(&app, shot) > X + 10.0);

    // There is nothing more to break.
    hero_shot(&mut app, Vec2::new(90.0, FLOOR + 9.0), Vec2::X * 300.0);
    assert_eq!(wait(&mut app, 0.2), []);
    assert_eq!(looks(&mut app), [BROKEN]);
}

#[test]
fn a_shot_of_an_enemy_kills_the_hero_behind_a_window() {
    let mut app = house(100.0);
    enemy_shot(&mut app, 170.0);
    assert_eq!(wait(&mut app, 0.25).len(), 1);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert!(hero_is_dead(&mut app));
}

/// So fast that it is never near them in a frame.
#[test]
fn a_shot_breaks_every_window_before_the_door_that_stops_it() {
    let windows = [5, 7, 11].map(|col| (WINDOW, col, 1));
    let mut app = room_with(30.0, &windows, |grid| grid.cells[LINTEL].fill(EARTH));
    let grid = app.world().resource::<TerrainGrid>().clone();
    let world = app.world_mut();
    let door = Doodad {
        x: 9,
        y: 1,
        dtype: 26,
        variation: 0,
    };
    let sprites = DoodadSprites::default();
    hang_door(
        &mut world.commands(),
        &sprites,
        &grid,
        BiomeTheme::City,
        &door,
    );
    world.flush();
    hero_shot(&mut app, Vec2::new(64.0, FLOOR + 9.0), Vec2::X * 9000.0);
    assert_eq!(wait(&mut app, 0.1).len(), 2);
    assert_eq!(looks(&mut app), [BROKEN, BROKEN, WHOLE]);
    let world = app.world_mut();
    let mut doors = world.query_filtered::<&Sprite, With<Door>>();
    let door = doors.single(world).unwrap().rect.unwrap();
    assert_eq!(door.min.x, 32.0, "the door is whole");
}

/// `Grenade.HitFragile`.
#[test]
fn a_grenade_breaks_a_window_and_flies_on() {
    let mut app = house(40.0);
    let grenade = Grenade {
        vel: Vec2::new(200.0, 0.0),
        life: 1.0,
        spin: 0.0,
        def: bro_defs::BROS[RAMBRO].special,
        stuck: false,
    };
    let tf = Transform::from_xyz(100.0, FLOOR + 14.0, 0.0);
    let grenade = app.world_mut().spawn((grenade, Sprite::default(), tf)).id();
    assert_eq!(wait(&mut app, 0.25).len(), 1);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert!(x_of(&app, grenade) > X + 8.0);
}

/// `BroBase.KickDoors`.
#[test]
fn a_knife_breaks_a_window() {
    let mut app = house(X - 14.0);
    assert_eq!(looks(&mut app), [WHOLE]);
    stab(&mut app);
    assert_eq!(looks(&mut app), [BROKEN]);
}

/// `isDamageable` is off, and blasts do not look for `fragileLayer`.
#[test]
fn a_blast_does_nothing_to_a_window() {
    let steel = 13;
    let mut app = room_with(40.0, &[(WINDOW, COL as i32, 1)], |grid| {
        grid.cells[0].fill(steel);
        grid.cells[LINTEL].fill(steel);
    });
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(X + 10.0, FLOOR + 10.0),
        radius: 40.0,
        damage: 20,
        ..default()
    });
    assert_eq!(wait(&mut app, 0.2), []);
    assert_eq!(looks(&mut app), [WHOLE]);
}

/// `TestVanDammeAnim.ConstrainToFragileBarriers`: it does not even slow him.
#[test]
fn the_hero_runs_through_a_window() {
    let mut open = room_with(80.0, &[], |_| {});
    let mut app = house(80.0);
    watch(&mut open, 0.6, walk(1.0));
    assert_eq!(watch(&mut app, 0.6, walk(1.0)).len(), 1);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert_eq!(player_state(&mut app).0, player_state(&mut open).0);
}

/// `Mook.ConstrainToFragileBarriers`: he stops in front of the glass, but not when
/// he is scared.
#[test]
fn only_a_calm_enemy_stops_at_a_window() {
    for is_scared in [false, true] {
        let mut app = house(20.0);
        let mook = spawn_mook(&mut app, Vec2::new(X + 30.0, FLOOR), 3);
        let mut nearest = f32::MAX;
        for _ in 0..(20 * 60) {
            let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
            if is_scared {
                (ex.panic, ex.panic_dir) = (2.0, -1.0);
            }
            step_app(&mut app, PlayerInput::default());
            nearest = nearest.min(x_of(&app, mook) - X);
            if nearest < -10.0 {
                break;
            }
        }
        if is_scared {
            assert_eq!(looks(&mut app), [BROKEN]);
            assert!(nearest < -10.0, "{nearest}");
        } else {
            assert_eq!(looks(&mut app), [WHOLE]);
            assert!((11.0..11.5).contains(&nearest), "{nearest}");
        }
    }
}

/// `HeroController.CanSeePlayer`.
#[test]
fn enemies_do_not_see_the_hero_through_a_whole_window() {
    let mut app = house(80.0);
    spawn_mook(&mut app, Vec2::new(180.0, FLOOR), 3);
    wait(&mut app, 2.0);
    assert!(!hero_is_dead(&mut app));
    assert_eq!(looks(&mut app), [WHOLE], "he shoots at the window");

    enemy_shot(&mut app, 150.0);
    wait(&mut app, 0.1);
    assert_eq!(looks(&mut app), [BROKEN]);
    wait(&mut app, 2.0);
    assert!(hero_is_dead(&mut app), "he does not see him");
}

/// Falling faster than 25 px/s, and it does not slow him.
#[test]
fn the_hero_falls_through_a_grating() {
    let mut app = shaft(Vec2::new(0.0, 40.0));
    let bursts = wait(&mut app, 0.8);
    assert_eq!(bursts, [deck() - Vec2::new(0.0, 2.5)]);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert_eq!(player_state(&mut app).0, Vec2::new(X, FLOOR));
}

/// `GetGroundLayer` has the glass in it.
#[test]
fn the_hero_walks_over_a_grating() {
    let mut app = shaft(Vec2::new(-24.0, 0.0));
    assert_eq!(watch(&mut app, 0.3, walk(1.0)), []);
    assert_eq!(wait(&mut app, 0.5), []);
    let (feet, is_grounded, _) = player_state(&mut app);
    assert!((feet.x - X).abs() < 8.0, "{feet}");
    assert_eq!((feet.y, is_grounded), (deck().y, true));
    assert_eq!(looks(&mut app), [WHOLE]);
}

/// The ray from his feet to his head.
#[test]
fn the_hero_jumps_through_a_grating_from_below() {
    let mut app = shaft(Vec2::ZERO);
    place_hero(&mut app, Vec2::new(X, FLOOR));
    app.world_mut().resource_mut::<TerrainGrid>().cells[DECK - 4].fill(EARTH);
    place_hero(&mut app, Vec2::new(X, (DECK - 4) as f32 * TILE + 8.0));
    wait(&mut app, 0.2);
    assert_eq!(looks(&mut app), [WHOLE]);
    let jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        ..Default::default()
    };
    assert_eq!(watch(&mut app, 0.3, jump).len(), 1);
    assert_eq!(looks(&mut app), [BROKEN]);
}

#[test]
fn an_enemy_stands_on_a_grating_and_falls_through_it() {
    let mut app = shaft(Vec2::new(-80.0, 0.0));
    let mook = spawn_mook(&mut app, deck(), 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    let y = |app: &App| app.world().get::<Transform>(mook).unwrap().translation.y;
    assert_eq!(wait(&mut app, 0.5), []);
    assert_eq!(y(&app), deck().y + SPRITE_OFFSET_Y);

    let mut tf = app.world_mut().get_mut::<Transform>(mook).unwrap();
    tf.translation.y += 30.0;
    assert_eq!(wait(&mut app, 0.4).len(), 1);
    assert!(y(&app) < deck().y - 10.0, "it stops him");
}

/// The dead go through everything.
#[test]
fn a_thrown_body_breaks_the_window() {
    let mut app = house(20.0);
    let corpse = MookCorpse {
        kind: MookKind::Regular,
        headless: false,
        vel: Vec2::new(-200.0, 100.0),
        life: 12.0,
        grounded: false,
        blow: Vec2::ZERO,
        hp: 0,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let tf = Transform::from_xyz(X + 30.0, FLOOR + SPRITE_OFFSET_Y, 0.0);
    let body = app.world_mut().spawn((corpse, Sprite::default(), tf)).id();
    assert_eq!(wait(&mut app, 0.4).len(), 1);
    assert_eq!(looks(&mut app), [BROKEN]);
    assert!(x_of(&app, body) < X - 10.0);
}

/// `DoodadFloorGrating.Start`: how much it is turned to the left.
fn turn(build: impl FnOnce(&mut TerrainGrid)) -> i32 {
    let cell = (COL as i32, DECK as i32);
    let mut app = room_with(20.0, &[(VENT, cell.0, cell.1)], build);
    let world = app.world_mut();
    let mut vents = world.query::<(&Transform, &Pane)>();
    let (tf, pane) = vents.single(world).unwrap();
    let side = tf.rotation * Vec3::Y;
    let middle = Vec2::new(X, DECK as f32 * TILE);
    // The picture and the glass are on the side that it is turned to.
    let at = tf.translation.truncate() - middle;
    assert!((at - side.truncate() * 5.0).length() < 1e-3, "{at}");
    let glass = pane.bounds.center() - middle;
    assert!((glass - side.truncate() * 5.5).length() < 1e-3, "{glass}");
    let size = pane.bounds.size();
    let is_upright = side.x.abs() > 0.5;
    let expected = if is_upright { (5.0, 16.0) } else { (16.0, 5.0) };
    assert!((size - Vec2::from(expected)).length() < 1e-3, "{size}");
    (tf.rotation.to_euler(EulerRot::XYZ).2.to_degrees() / 90.0).round() as i32
}

/// Blocks around the vent: `(column, row)` from its cell.
fn with(blocks: &[(i32, i32)], walls: &[((i32, i32), u8)]) -> i32 {
    let at = |(x, y): (i32, i32)| ((DECK as i32 + y) as usize, (COL as i32 + x) as usize);
    turn(|grid| {
        for &cell in blocks {
            let (row, col) = at(cell);
            grid.cells[row][col] = EARTH;
        }
        for &(cell, wall) in walls {
            let (row, col) = at(cell);
            grid.back[row][col] = wall;
        }
    })
}

#[test]
fn a_vent_turns_to_its_shaft() {
    /// `VentBehind`, `BrickBehind`.
    const SHAFT: u8 = 49;
    const WALL: u8 = 9;
    let level = [(0, 1), (0, -1)];
    let upright = [(-1, 0), (1, 0)];
    let (left, right) = ((-1, 0), (1, 0));
    let (up, down) = ((0, 1), (0, -1));

    // In a corridor: to the outside of the shaft or of the house.
    assert_eq!(with(&level, &[(right, SHAFT)]), 1);
    assert_eq!(with(&level, &[(left, SHAFT)]), -1);
    assert_eq!(with(&level, &[(left, WALL)]), -1);
    assert_eq!(with(&level, &[(right, WALL)]), 1);
    assert_eq!(with(&level, &[(left, WALL), (right, SHAFT)]), 1);
    // By the blocks below, and then by those above.
    assert_eq!(with(&[(0, 1), (0, -1), (1, -1)], &[]), 1);
    assert_eq!(with(&[(0, 1), (0, -1), (-1, -1)], &[]), -1);
    assert_eq!(with(&[(0, 1), (0, -1), (1, 1)], &[]), 1);
    assert_eq!(with(&[(0, 1), (0, -1), (-1, 1)], &[]), -1);
    assert_eq!(with(&level, &[]), 0);

    // Between two floors.
    assert_eq!(with(&upright, &[(down, SHAFT)]), 0);
    assert_eq!(with(&upright, &[(up, SHAFT)]).abs(), 2);
    assert_eq!(with(&upright, &[(up, WALL)]).abs(), 2);
    assert_eq!(with(&upright, &[(down, WALL)]), 0);
    assert_eq!(with(&[left, right, (-1, 1)], &[]).abs(), 2);
    assert_eq!(with(&[left, right, (-1, -1)], &[]), 0);
    assert_eq!(with(&[left, right, (1, 1)], &[]).abs(), 2);

    // In a corner.
    assert_eq!(with(&[right, up], &[(left, SHAFT)]).abs(), 2);
    assert_eq!(with(&[left, up], &[(right, SHAFT)]).abs(), 2);
    assert_eq!(with(&[left, up], &[(down, SHAFT)]), 0);
}

/// Only the tube breaks, and it does not carry anybody.
#[test]
fn the_head_of_a_lamp_breaks_without_its_pole() {
    let mut app = room_with(X - 12.0, &[(STREET_LAMP, COL as i32, 1)], |_| {});
    let heads = |app: &mut App| {
        let world = app.world_mut();
        let mut heads = world.query_filtered::<&Sprite, With<ChildOf>>();
        let edges = heads.iter(world).map(|sprite| sprite.rect.unwrap().min.x);
        edges.collect::<Vec<_>>()
    };
    let pole = looks(&mut app);
    assert_eq!(heads(&mut app), [4.0]);
    hero_shot(&mut app, Vec2::new(80.0, TILE + 58.0), Vec2::X * 300.0);
    assert_eq!(wait(&mut app, 0.2), [Vec2::new(X - 12.0, TILE + 59.0)]);
    assert_eq!(heads(&mut app), [36.0]);
    assert_eq!(looks(&mut app), pole);
}

#[test]
fn a_ceiling_lamp_hangs_with_its_glass_below() {
    let mut app = room_with(20.0, &[(CEILING_LAMP, COL as i32, 2)], |grid| {
        grid.cells[LINTEL][COL] = EARTH;
    });
    hero_shot(&mut app, Vec2::new(90.0, 2.0 * TILE + 2.0), Vec2::X * 300.0);
    assert_eq!(wait(&mut app, 0.2).len(), 1);
}

/// `DoodadDestroyable.Collapse`: it goes to pieces, unless it is broken already. The
/// lintel of a window is too far from it to hold it (`AttachUpwards`).
#[test]
fn a_window_bursts_with_the_block_below_it() {
    for (row, is_broken) in [(0, false), (0, true), (LINTEL, false)] {
        let mut app = house(40.0);
        if is_broken {
            hero_shot(&mut app, Vec2::new(90.0, FLOOR + 9.0), Vec2::X * 300.0);
            wait(&mut app, 0.2);
        }
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][COL] = 0;
        let falls = row == 0;
        let bursts = usize::from(falls && !is_broken);
        assert_eq!(wait(&mut app, 0.1).len(), bursts);
        assert_eq!(looks(&mut app).is_empty(), falls);
        let grid = app.world().resource::<TerrainGrid>();
        assert_eq!(grid.barriers.is_empty(), falls, "row {row}");
    }
}

/// The picture of a vent on the left is mirrored.
#[test]
fn a_vent_on_the_left_is_at_the_left_edge() {
    let mut app = room_with(40.0, &[(VENT_LEFT, COL as i32, 1)], |grid| {
        grid.cells[2][COL] = EARTH;
    });
    let world = app.world_mut();
    let bounds = world.query::<&Pane>().single(world).unwrap().bounds;
    assert_eq!(bounds, Rect::new(X - 8.0, 8.0, X - 4.0, 24.0));
}

/// Dredd does not call `KickDoors`.
#[test]
fn the_baton_breaks_no_window() {
    let mut app = house(X - 14.0);
    let commands = &mut app.world_mut().commands();
    let half = Vec2::new(13.0, 24.0);
    let at = Vec2::new(X, FLOOR + 8.0);
    crate::player::bros::spawn_strike(commands, TAZER, at, half, 1, 1, Vec2::ZERO);
    wait(&mut app, 0.2);
    assert_eq!(looks(&mut app), [WHOLE]);
}
