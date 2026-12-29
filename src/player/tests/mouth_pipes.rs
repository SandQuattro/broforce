//! The pipes of the aliens swallow what comes to their mouths (`AssMouthBlock`,
//! `AssMouthOrifice`, and `AssMouthTransportWrapper`).

use std::f32::consts::{FRAC_PI_2, PI};

use super::alien_earth::shown;
use super::barrels::{count, grid, wait_until};
use super::beefy_satan::place_hero;
use super::pipes::{hit, works};
use super::*;
use crate::decor::layer;
use crate::doodads::{EnemyBullet, update_lit_barrels};
use crate::mouth_pipes::{
    Bulge, InPipe, MOUTH_PIPE, Mouth, Pipes, blow_up_pipes, carry_loads, feed_mouths, show_bulges,
    show_mouths, spawn_mouths, strike_mouths,
};
use crate::parallax::ParallaxCamera;
use crate::player::bros::spawn_strike;
use crate::stains::Side;
use crate::vfx::{Breakable, SLIME};

/// A broken one in the back wall.
const BROKEN: u8 = 0x80 | MOUTH_PIPE;
const EARTH: u8 = 1;
/// The first column of a pipe on the floor. Its left mouth is in the next one to the left.
const COL: usize = 8;

type Cells = Vec<(usize, usize)>;

/// A hall with a pipe.
fn pipe_and(pipe: &[(usize, usize)], others: &[(usize, usize, u8)]) -> App {
    let mut cells: Vec<_> = pipe.iter().map(|&(x, y)| (x, y, MOUTH_PIPE)).collect();
    cells.extend(others);
    let mut app = works(&cells);
    find_pipes(&mut app);
    app.add_systems(
        Update,
        (
            blow_up_pipes.after(update_lit_barrels),
            (
                feed_mouths,
                strike_mouths,
                carry_loads,
                show_mouths,
                show_bulges,
            )
                .chain()
                .after(update_player)
                .before(update_bullets),
        ),
    );
    app
}

/// What a level does at the start.
fn find_pipes(app: &mut App) {
    let world = app.world_mut();
    let mut grid = world.resource_mut::<TerrainGrid>();
    grid.pipes = Pipes::of(&grid.cells);
    let grid = grid.clone();
    spawn_mouths(&mut world.commands(), &Handle::default(), &grid);
    world.flush();
}

/// A pipe of so many blocks on the floor.
fn lying(length: usize) -> Cells {
    (COL..COL + length).map(|x| (x, 1)).collect()
}

/// A pipe of 3 blocks in the air.
fn standing() -> Cells {
    (3..6).map(|y| (COL, y)).collect()
}

fn centre(x: usize, y: usize) -> Vec2 {
    Vec2::new(x as f32, y as f32) * TILE
}

fn mouths(app: &mut App) -> Vec<((i32, i32), Side)> {
    let world = app.world_mut();
    let mut mouths = world.query::<&Mouth>();
    let mut mouths: Vec<_> = mouths.iter(world).map(|m| (m.root, m.side)).collect();
    mouths.sort_by_key(|&(root, _)| root);
    mouths
}

/// The cell of the picture of the mouth on this side: its column and its row.
fn picture(app: &mut App, side: Side) -> (f32, f32) {
    let world = app.world_mut();
    let mut mouths = world.query::<(&Mouth, &Sprite)>();
    let (_, sprite) = mouths.iter(world).find(|(m, _)| m.side == side).unwrap();
    let rect = sprite.rect.unwrap();
    assert_eq!(rect.size(), Vec2::new(64.0, 32.0));
    (rect.min.x / 64.0, rect.min.y / 32.0)
}

fn mouth_place(app: &mut App, side: Side) -> Transform {
    let world = app.world_mut();
    let mut mouths = world.query::<(&Mouth, &Transform)>();
    *mouths.iter(world).find(|(m, _)| m.side == side).unwrap().1
}

fn throw_hero(app: &mut App, feet: Vec2, vel: Vec2) {
    place_hero(app, feet);
    let world = app.world_mut();
    world.query::<&mut Player>().single_mut(world).unwrap().vel = vel;
}

fn heard(app: &mut App) -> Vec<Sfx> {
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    sounds.drain().collect()
}

fn is_away(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut heroes = world.query::<&PlayerIntro>();
    heroes.single(world).unwrap().pending
}

fn is_hidden<T: Component>(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut parts = world.query_filtered::<&Visibility, With<T>>();
    *parts.single(world).unwrap() == Visibility::Hidden
}

/// The hero must be allowed to be away.
fn with_intro(mut app: App) -> App {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    let hero = heroes.single(world).unwrap();
    let parts = (PlayerIntro { pending: false }, Visibility::Inherited);
    world.entity_mut(hero).insert(parts);
    app
}

fn blast(app: &mut App, pos: Vec2, damage: i32) {
    app.world_mut().write_message(Explosion {
        pos,
        radius: 6.0,
        damage,
        ..default()
    });
}

fn shoot(app: &mut App, from: Vec2, vel: Vec2) -> Entity {
    let bullet = Bullet {
        vel,
        life: 0.5,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 0,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation(from.extend(3.0));
    let world = app.world_mut();
    world.spawn((bullet, Sprite::default(), tf)).id()
}

fn place(app: &App, entity: Entity) -> Vec2 {
    let tf = app.world().get::<Transform>(entity).unwrap();
    tf.translation.truncate()
}

#[test]
fn every_pipe_of_the_aliens_has_two_mouths() {
    let queen = 21;
    let level = crate::level::load_mission_level(&crate::assets::local_assets_dir(), queen);
    let grid = TerrainGrid::from_level(&level);
    let mut app = App::new();
    spawn_mouths(&mut app.world_mut().commands(), &Handle::default(), &grid);
    app.world_mut().flush();
    let expected = [
        ((97, 20), Side::Left),
        ((106, 14), Side::Bottom),
        ((118, 9), Side::Left),
        ((121, 13), Side::Right),
        ((143, 4), Side::Right),
        ((148, 9), Side::Top),
        ((174, 4), Side::Right),
        ((175, 9), Side::Top),
    ];
    assert_eq!(mouths(&mut app), expected);
}

/// `CreateOrifice`: the picture reaches 8 px out of the next cell.
#[test]
fn a_mouth_looks_away_from_its_pipe() {
    let mut app = pipe_and(&lying(3), &[]);
    let left = mouth_place(&mut app, Side::Left);
    let right = mouth_place(&mut app, Side::Right);
    let [first, last] = [centre(COL - 1, 1), centre(COL + 3, 1)];
    assert_eq!(left.translation.truncate(), first - Vec2::new(8.0, 0.0));
    assert_eq!(right.translation.truncate(), last + Vec2::new(8.0, 0.0));
    assert!(
        left.rotation
            .angle_between(Quat::from_rotation_z(FRAC_PI_2))
            < 1e-3
    );
    assert!(
        right
            .rotation
            .angle_between(Quat::from_rotation_z(-FRAC_PI_2))
            < 1e-3
    );
    let world = app.world_mut();
    let mut mouths = world.query::<(&Mouth, &Sprite)>();
    for (mouth, sprite) in mouths.iter(world) {
        assert_eq!(sprite.flip_x, mouth.side == Side::Right);
    }
    let mut app = pipe_and(&standing(), &[]);
    let top = mouth_place(&mut app, Side::Top);
    let bottom = mouth_place(&mut app, Side::Bottom);
    assert_eq!(top.translation.truncate(), centre(COL, 6) + Vec2::Y * 8.0);
    assert_eq!(
        bottom.translation.truncate(),
        centre(COL, 2) - Vec2::Y * 8.0
    );
    assert!(top.rotation.angle_between(Quat::IDENTITY) < 1e-3);
    assert!(bottom.rotation.angle_between(Quat::from_rotation_z(PI)) < 1e-3);
}

/// `RunAssMouthMovement`: the speed goes up and down between 1 and 17 blocks per second.
#[test]
fn a_pipe_carries_the_hero_to_its_other_mouth() {
    for (length, time) in [(2, 0.19), (5, 0.77)] {
        let mut app = with_intro(pipe_and(&lying(length), &[]));
        place_hero(&mut app, Vec2::new((COL - 1) as f32 * TILE - 8.5, 8.0));
        step_app(&mut app, PlayerInput::default());
        assert!(!is_away(&mut app), "he is 8.5 px from the middle");
        place_hero(&mut app, Vec2::new((COL - 1) as f32 * TILE - 7.0, 8.0));
        step_app(&mut app, PlayerInput::default());
        assert!(is_away(&mut app));
        assert_eq!(count::<InPipe>(&mut app), 1);
        let sounds = heard(&mut app);
        assert!(sounds.contains(&Sfx::MouthEnter), "{sounds:?}");
        assert!(is_hidden::<GunVisual>(&mut app));
        let enters = wait_until(&mut app, "he is out of sight", is_hidden::<Player>);
        assert_eq!(enters, 4, "he is behind the mouth up to the first block");
        let world = app.world_mut();
        let mut loads = world.query::<(&InPipe, &Transform)>();
        let (load, tf) = loads.single(world).unwrap();
        let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
        let lag = feet.distance(load.place - Vec2::Y * 8.0);
        assert!(lag < 4.0, "{lag}");
        assert_eq!(tf.translation.z, layer(20.0));
        let frames = wait_until(&mut app, "he is back", |app| !is_away(app));
        assert!(!is_hidden::<Player>(&mut app));
        let spent = (1 + enters + frames) as f32 / 60.0;
        assert!((spent - time).abs() < 0.035, "{length}: {spent}");
        let (player, feet) = player_full(&mut app);
        let exit = centre(COL + length, 1) + Vec2::new(4.0, -8.0);
        assert_eq!((feet, player.vel), (exit, Vec2::new(350.0, 0.0)));
        step_app(&mut app, PlayerInput::default());
        assert!(!is_hidden::<GunVisual>(&mut app));
        assert_eq!(count::<InPipe>(&mut app), 0);
        assert_eq!(picture(&mut app, Side::Right).1, 0.0, "it is open");
        let sounds = heard(&mut app);
        assert!(sounds.contains(&Sfx::MouthExit), "{sounds:?}");
        assert!(sounds.contains(&Sfx::PipeSuck), "{sounds:?}");
        // `recentlyExpelledObjects`.
        for _ in 0..25 {
            throw_hero(&mut app, exit, Vec2::ZERO);
            step_app(&mut app, PlayerInput::default());
            assert!(!is_away(&mut app));
        }
        run_for(&mut app, 0.1, PlayerInput::default());
        throw_hero(&mut app, exit, Vec2::ZERO);
        wait_until(&mut app, "he may go in again", is_away);
    }
}

#[test]
fn an_upright_pipe_throws_the_hero_up_or_down() {
    for (height, speed, exit) in [
        // His head touches the pipe.
        (-8.0, 100.0, centre(COL, 6) + Vec2::Y * 4.0),
        (56.0, 0.0, centre(COL, 2) - Vec2::Y * 4.0),
    ] {
        let mut app = with_intro(pipe_and(&standing(), &[]));
        let from = centre(COL, 2) + Vec2::Y * height;
        throw_hero(&mut app, from, Vec2::Y * speed);
        wait_until(&mut app, "he is swallowed", is_away);
        wait_until(&mut app, "he is back", |app| !is_away(app));
        let (player, feet) = player_full(&mut app);
        let way = (exit - centre(COL, 4)).normalize();
        assert_eq!((feet, player.vel), (exit, way * 350.0));
    }
}

/// Only what comes to it: not the hero who falls past the lower mouth.
#[test]
fn a_mouth_does_not_swallow_what_leaves_it() {
    let mut app = with_intro(pipe_and(&standing(), &[]));
    throw_hero(&mut app, centre(COL, 2) - Vec2::Y * 4.0, Vec2::Y * -100.0);
    step_app(&mut app, PlayerInput::default());
    assert!(!is_away(&mut app));
}

#[test]
fn the_dead_hero_is_not_swallowed() {
    let mut app = with_intro(pipe_and(&lying(3), &[]));
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().dead = true;
    place_hero(&mut app, centre(COL - 1, 1) - Vec2::Y * 8.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(!is_away(&mut app));
}

/// A corner: the way goes on to the only neighbour that is left.
#[test]
fn a_load_goes_round_the_corners() {
    let pipe = [(8, 1), (9, 1), (9, 2), (9, 3), (10, 3)];
    let mut app = with_intro(pipe_and(&pipe, &[]));
    place_hero(&mut app, centre(7, 1) - Vec2::Y * 8.0);
    wait_until(&mut app, "he is swallowed", is_away);
    wait_until(&mut app, "he is back", |app| !is_away(app));
    assert_eq!(
        player_full(&mut app).1,
        centre(11, 3) + Vec2::new(4.0, -8.0)
    );
}

#[test]
fn the_camera_follows_the_hero_through_a_pipe() {
    let mut app = with_intro(pipe_and(&[], &[]));
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.width = 80;
    for row in &mut grid.cells {
        row.resize(80, 0);
    }
    grid.cells[1][30..44].fill(MOUTH_PIPE);
    find_pipes(&mut app);
    let camera = (ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0));
    let camera = app.world_mut().spawn(camera).id();
    app.add_systems(Update, follow_camera.after(update_bullets));
    place_hero(&mut app, centre(44, 1) - Vec2::Y * 8.0);
    run_for(&mut app, 0.8, PlayerInput::default());
    assert!(is_away(&mut app));
    let there = place(&app, camera).x;
    run_for(&mut app, 0.4, PlayerInput::default());
    assert!(is_away(&mut app));
    assert!(place(&app, camera).x < there - 20.0);
}

/// `ExitAssMouth`: not slower than 350 px/s, and turned to its way.
#[test]
fn shots_fly_through_a_pipe() {
    for (speed, faster) in [(200.0, 350.0), (500.0, 500.0)] {
        let mut app = pipe_and(&[(8, 1), (9, 1), (9, 2)], &[]);
        let at = centre(7, 1) - Vec2::X * 24.0;
        let shot = shoot(&mut app, at, Vec2::X * speed);
        wait_until(&mut app, "it is swallowed", |app| {
            app.world().get::<InPipe>(shot).is_some()
        });
        assert!(app.world().get::<Bullet>(shot).is_none());
        wait_until(&mut app, "it is hidden", |app| {
            app.world().get::<Visibility>(shot) == Some(&Visibility::Hidden)
        });
        run_for(&mut app, 0.2, PlayerInput::default());
        wait_until(&mut app, "it is back", |app| {
            app.world().get::<Bullet>(shot).is_some()
        });
        let world = app.world();
        let bullet = world.get::<Bullet>(shot).unwrap();
        assert_eq!(bullet.vel, Vec2::Y * faster);
        assert!(bullet.life > 0.3, "it does not grow older in the pipe");
        assert_eq!(world.get::<Visibility>(shot), Some(&Visibility::Inherited));
        let tf = world.get::<Transform>(shot).unwrap();
        assert_eq!(tf.translation.x, 9.0 * TILE);
        assert_eq!(tf.translation.z, 3.0);
        assert!(tf.rotation.angle_between(Quat::from_rotation_z(FRAC_PI_2)) < 1e-3);
    }
}

/// `Projectile.SetRotation`: the picture looks where the shot flies to.
#[test]
fn a_shot_turns_with_the_pipe() {
    let back = [(8, 1), (9, 1), (9, 2), (9, 3), (8, 3)];
    let aside = [(8, 3), (8, 4), (9, 4)];
    let up = [(9, 1), (8, 1), (8, 2), (8, 3)];
    for (pipe, from, way, (is_left, angle)) in [
        (&back[..], (6, 1), Vec2::X, (true, 0.0)),
        (&aside, (8, 1), Vec2::Y, (false, 0.0)),
        (&up, (11, 1), Vec2::NEG_X, (false, FRAC_PI_2)),
    ] {
        let mut app = pipe_and(pipe, &[]);
        let from = centre(from.0, from.1);
        let shot = shoot(&mut app, from, way * 200.0);
        let world = app.world_mut();
        let enemy_shot = EnemyBullet {
            vel: way * 200.0,
            life: 1.0,
        };
        let place = Transform::from_translation(from.extend(3.0));
        let shots = [shot, world.spawn((enemy_shot, place)).id()];
        for shot in shots {
            let sprite = Sprite {
                flip_x: way.x < 0.0,
                ..default()
            };
            world.entity_mut(shot).insert(sprite);
            let mut tf = world.get_mut::<Transform>(shot).unwrap();
            tf.rotation = Quat::from_rotation_z(way.y * FRAC_PI_2);
        }
        wait_until(&mut app, "they are swallowed", |app| {
            count::<InPipe>(app) == 2
        });
        wait_until(&mut app, "they are back", |app| count::<InPipe>(app) == 0);
        for shot in shots {
            let world = app.world();
            assert_eq!(world.get::<Sprite>(shot).unwrap().flip_x, is_left, "{way}");
            let turned = world.get::<Transform>(shot).unwrap().rotation;
            let expected = Quat::from_rotation_z(angle);
            assert!(turned.angle_between(expected) < 1e-3, "{way}: {turned}");
        }
    }
}

#[test]
fn a_mouth_opens_for_every_shot_of_the_level() {
    let mut app = pipe_and(&lying(2), &[]);
    shoot(&mut app, centre(COL + 12, 4), Vec2::X * 10.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(picture(&mut app, Side::Left).1, 0.0);
}

#[test]
fn shots_of_the_enemies_and_grenades_fly_through_a_pipe() {
    let mut app = pipe_and(&lying(2), &[]);
    let at = centre(COL - 1, 1).extend(0.0);
    let vel = Vec2::X * 180.0;
    let world = app.world_mut();
    let shot = EnemyBullet { vel, life: 1.0 };
    let shot = world.spawn((shot, Sprite::default(), Transform::from_translation(at)));
    let shot = shot.id();
    let grenade = Grenade {
        vel,
        life: 1.0,
        spin: 0.0,
        def: bro_defs::BROS[0].special,
        stuck: false,
    };
    let grenade = world.spawn((grenade, Sprite::default(), Transform::from_translation(at)));
    let grenade = grenade.id();
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<InPipe>(&mut app), 2);
    wait_until(&mut app, "they are back", |app| count::<InPipe>(app) == 0);
    let world = app.world();
    assert_eq!(world.get::<EnemyBullet>(shot).unwrap().vel.x, 350.0);
    // The air and the floor slow it down in the same frame.
    let vel = world.get::<Grenade>(grenade).unwrap().vel;
    assert!(vel.x > 200.0, "{vel}");
}

/// The reach is 10 px, and 10 more along the way of the mouth.
#[test]
fn a_mouth_catches_the_shots_near_it() {
    let middle = centre(COL - 1, 1) + Vec2::X;
    for (from, vel, is_caught) in [
        (Vec2::new(-19.5, 0.0), Vec2::X, true),
        (Vec2::new(-21.0, 0.0), Vec2::X, false),
        (Vec2::new(-5.0, 9.5), Vec2::X, true),
        (Vec2::new(-5.0, 10.5), Vec2::X, false),
        (Vec2::new(-5.0, 9.5), Vec2::NEG_Y, true),
        (Vec2::new(-5.0, 0.0), Vec2::NEG_X, false),
    ] {
        let mut app = pipe_and(&lying(2), &[]);
        shoot(&mut app, middle + from, vel * 60.0);
        step_app(&mut app, PlayerInput::default());
        let caught = count::<InPipe>(&mut app) == 1;
        assert_eq!(caught, is_caught, "{from} {vel}");
    }
}

#[test]
fn strikes_are_not_swallowed() {
    let mut app = pipe_and(&lying(2), &[]);
    let at = centre(COL - 1, 1);
    let half = Vec2::splat(2.0);
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, 1, 9, Vec2::X);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<InPipe>(&mut app), 0);
}

/// `health` 8 and `explodeDelayTime` 0.1; 10 damage to every pipe beside it, and no blast.
#[test]
fn the_blasts_run_along_the_whole_pipe() {
    let others = [(COL, 2, EARTH), (COL + 2, 2, 28)];
    let mut app = pipe_and(&lying(4), &others);
    let start = (COL, 1);
    hit(&mut app, start, 7);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(grid(&app).cells[1][COL], MOUTH_PIPE);
    hit(&mut app, start, 1);
    for col in COL..COL + 4 {
        let gone = |app: &mut App| {
            let messages = app.world().resource::<Messages<VfxEvent>>();
            let mut events = messages.iter_current_update_messages();
            let is_spark = |event: &_| matches!(event, VfxEvent::BarrelSparks { .. });
            assert!(!events.any(is_spark));
            grid(app).cells[1][col] == 0
        };
        let time = wait_until(&mut app, "it is gone", gone) as f32 / 60.0;
        assert!((0.08..=0.13).contains(&time), "{col}: {time}");
        assert_eq!(grid(&app).back[1][col], BROKEN);
        step_app(&mut app, PlayerInput::default());
        let shown = shown(&mut app, SLIME);
        assert_eq!(shown.slime.len(), 5, "{col}");
        assert!(shown.bits.is_empty());
    }
    assert_eq!(grid(&app).cells[2][COL], EARTH);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(grid(&app).cells[2][COL + 2], 0, "the other kind of a pipe");
    assert_eq!(count::<Mouth>(&mut app), 0);
}

/// `Block.DelayedCollapseAbove`.
#[test]
fn a_pipe_does_not_fall_with_the_ground_below_it() {
    let ground = [COL, COL + 1, COL + 2].map(|x| (x, 1, EARTH));
    let pipe = ground.map(|(x, ..)| (x, 2));
    let mut app = pipe_and(&pipe, &ground);
    for (x, y, _) in ground {
        hit(&mut app, (x, y), 100);
    }
    run_for(&mut app, 0.6, PlayerInput::default());
    let grid = grid(&app);
    assert_eq!(grid.cells[1][COL..COL + 3], [0; 3]);
    assert_eq!(grid.cells[2][COL..COL + 3], [MOUTH_PIPE; 3]);
}

/// `SetIncrementedDeathPitch`: 0.15 more, and at last half of the way to 3.
#[test]
fn every_block_of_the_chain_sounds_higher() {
    let pipe: Cells = (0..20).map(|x| (x, 5)).collect();
    let mut app = pipe_and(&pipe, &[]);
    hit(&mut app, (2, 5), 8);
    wait_until(&mut app, "all are gone", |app| {
        grid(app).cells[5].iter().all(|&raw| raw == 0)
    });
    let expected = [
        (0, 1.3),
        (1, 1.15),
        (2, 1.0),
        (3, 1.15),
        (4, 1.3),
        (13, 2.65),
        (14, 2.8),
        (15, 2.9),
        (16, 2.95),
    ];
    for (col, expected) in expected {
        let pitch = grid(&app).pipes.pitch((col, 5));
        assert!((pitch - expected).abs() < 1e-3, "{col}: {pitch}");
    }
}

#[test]
fn a_mouth_dies_of_fifteen_damage_and_its_pipe_with_it() {
    let mut app = pipe_and(&lying(3), &[]);
    let at = centre(COL - 1, 1);
    blast(&mut app, at, 14);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<Mouth>(&mut app), 2);
    // `damageDelay` after the first wound.
    blast(&mut app, at, 5);
    run_for(&mut app, 0.35, PlayerInput::default());
    assert_eq!(count::<Mouth>(&mut app), 2);
    blast(&mut app, at, 1);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<Mouth>(&mut app), 1);
    let messages = app.world().resource::<Messages<VfxEvent>>();
    let gibs = messages.iter_current_update_messages().any(|event| {
        matches!(event, VfxEvent::DoodadGibs { doodad: Breakable::Mouth, pos, .. }
            if *pos == centre(COL - 1, 1))
    });
    assert!(gibs);
    assert!(heard(&mut app).contains(&Sfx::MouthBreak));
    let frames = wait_until(&mut app, "its block is gone", |app| {
        grid(app).cells[1][COL] == 0
    });
    assert!((5..=8).contains(&frames), "{frames}");
    wait_until(&mut app, "the other mouth is gone", |app| {
        count::<Mouth>(app) == 0
    });
}

/// The upper mouth has only this health left, and can be wounded again.
fn weak_mouth(health: i32) -> App {
    let mut app = pipe_and(&standing(), &[]);
    blast(&mut app, centre(COL, 6), 15 - health);
    run_for(&mut app, 0.4, PlayerInput::default());
    app
}

/// `Damage`: a shot from the side or past the gullet wounds it, and ends there.
#[test]
fn a_mouth_is_wounded_by_the_shots_that_it_does_not_swallow() {
    for (from, vel, is_wounded) in [
        (Vec2::new(-13.0, 0.0), Vec2::X, true),
        (Vec2::new(-13.0, 0.0), Vec2::new(1.0, 0.5), true),
        (Vec2::new(-13.0, 0.0), Vec2::new(1.0, 0.7), false),
        (Vec2::new(-9.0, 5.0), Vec2::NEG_Y, false),
        (Vec2::new(-12.0, 5.0), Vec2::NEG_Y, true),
        (Vec2::new(-15.0, 5.0), Vec2::NEG_Y, false),
        (Vec2::new(-12.0, -5.0), Vec2::Y, false),
    ] {
        let mut app = weak_mouth(1);
        let shot = shoot(&mut app, centre(COL, 6) + from, vel * 30.0);
        step_app(&mut app, PlayerInput::default());
        let left = if is_wounded { 1 } else { 2 };
        assert_eq!(count::<Mouth>(&mut app), left, "{from} {vel}");
        let is_gone = app.world().get_entity(shot).is_err();
        assert_eq!(is_gone, is_wounded, "{from} {vel}");
    }
}

#[test]
fn a_strike_wounds_a_mouth_once() {
    let mut app = weak_mouth(6);
    let commands = &mut app.world_mut().commands();
    let half = Vec2::splat(4.0);
    spawn_strike(commands, "", centre(COL, 6), half, 5, 9, Vec2::X);
    run_for(&mut app, 0.3, PlayerInput::default());
    assert_eq!(count::<Mouth>(&mut app), 2);
    blast(&mut app, centre(COL, 6), 1);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<Mouth>(&mut app), 1);
}

/// `Doodad.IsPointInRange`: its box of 28x28 px, and the range of the blast around it.
#[test]
fn a_blast_beside_a_mouth_wounds_it() {
    for (gap, is_wounded) in [(19.0, true), (21.0, false)] {
        let mut app = weak_mouth(1);
        blast(&mut app, centre(COL, 6) + Vec2::Y * gap, 1);
        step_app(&mut app, PlayerInput::default());
        let left = if is_wounded { 1 } else { 2 };
        assert_eq!(count::<Mouth>(&mut app), left, "{gap}");
    }
}

/// `Quiver`.
#[test]
fn a_struck_mouth_shakes_its_lips() {
    let mut app = pipe_and(&lying(3), &[]);
    let rest = mouth_place(&mut app, Side::Left).translation;
    blast(&mut app, centre(COL - 1, 1), 1);
    let mut far: f32 = 0.0;
    for _ in 0..25 {
        step_app(&mut app, PlayerInput::default());
        let shaken = mouth_place(&mut app, Side::Left).translation - rest;
        assert_eq!(shaken.x, 0.0);
        far = far.max(shaken.y.abs());
    }
    assert!((0.4..=1.0).contains(&far), "{far}");
    run_for(&mut app, 0.2, PlayerInput::default());
    assert_eq!(mouth_place(&mut app, Side::Left).translation, rest);
}

/// He falls out where the way ends. A straight one goes on without its blocks.
#[test]
fn a_broken_pipe_drops_the_hero() {
    for (pipe, end) in [
        (vec![(8, 1), (9, 1), (9, 2), (9, 3), (9, 4)], (9, 1)),
        (lying(5), (12, 1)),
    ] {
        let mut app = with_intro(pipe_and(&pipe, &[]));
        place_hero(&mut app, centre(7, 1) - Vec2::Y * 8.0);
        wait_until(&mut app, "he is swallowed", is_away);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for &(x, y) in &pipe[2..] {
            grid.cells[y][x] = 0;
        }
        wait_until(&mut app, "he is back", |app| !is_away(app));
        let (player, feet) = player_full(&mut app);
        assert_eq!(player.vel, Vec2::ZERO);
        let end = centre(end.0, end.1);
        assert!(feet.distance(end) < 5.0, "{end}: {feet}");
    }
}

/// `RunBulgeSprite`: the picture by the distance to the load, on both halves of a block.
#[test]
fn a_load_bulges_the_pipe() {
    let mut app = with_intro(pipe_and(&lying(6), &[]));
    place_hero(&mut app, centre(COL - 1, 1) - Vec2::Y * 8.0);
    wait_until(&mut app, "he is swallowed", is_away);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..240 {
        if !is_away(&mut app) {
            break;
        }
        let world = app.world_mut();
        let mut loads = world.query::<&InPipe>();
        let load = loads.single(world).unwrap().place;
        let mut bulges = world.query_filtered::<(&Sprite, &Transform), With<Bulge>>();
        let bulges: Vec<_> = bulges.iter(world).collect();
        assert!(bulges.len() <= 5, "{}", bulges.len());
        for (sprite, tf) in bulges {
            let at = tf.translation.truncate();
            assert_eq!(at.y, TILE);
            assert_eq!((at.x + 4.0) % 8.0, 0.0);
            assert!(tf.rotation.angle_between(Quat::from_rotation_z(-FRAC_PI_2)) < 1e-3);
            let row = ((at.x - load.x).abs() / 5.0).round();
            let corner = Vec2::new(0.0, row * 8.0);
            let picture = Rect::from_corners(corner, corner + Vec2::new(32.0, 8.0));
            assert_eq!(sprite.rect, Some(picture));
            seen.insert(row as i32);
        }
        step_app(&mut app, PlayerInput::default());
    }
    assert!(!is_away(&mut app));
    assert!(seen.into_iter().eq(0..4));
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<Bulge>(&mut app), 0);
}

#[test]
fn a_corner_does_not_bulge() {
    let mut app = with_intro(pipe_and(&[(8, 1), (9, 1), (9, 2), (9, 3)], &[]));
    place_hero(&mut app, centre(7, 1) - Vec2::Y * 8.0);
    wait_until(&mut app, "he is swallowed", is_away);
    let mut upright = 0;
    for _ in 0..240 {
        if !is_away(&mut app) {
            break;
        }
        let world = app.world_mut();
        let mut bulges = world.query_filtered::<&Transform, With<Bulge>>();
        for tf in bulges.iter(world) {
            let at = tf.translation.truncate();
            let is_corner = (at - centre(9, 1)).abs().max_element() <= 8.0;
            assert!(!is_corner, "{at}");
            if at.x == 9.0 * TILE {
                assert!(tf.rotation.angle_between(Quat::IDENTITY) < 1e-3);
                upright += 1;
            }
        }
        step_app(&mut app, PlayerInput::default());
    }
    assert!(!is_away(&mut app));
    assert!(upright > 0);
}

/// `RunIdleAnimation`, `RunOpenAnimation`, and `RunSwallowAnimation`.
#[test]
fn a_mouth_chews_opens_and_swallows() {
    let mut app = with_intro(pipe_and(&lying(3), &[]));
    place_hero(&mut app, Vec2::new(16.0, 8.0));
    let mut columns = vec![];
    for _ in 0..48 {
        step_app(&mut app, PlayerInput::default());
        let (column, row) = picture(&mut app, Side::Left);
        assert_eq!(row, 1.0);
        columns.push(column);
    }
    columns.dedup();
    assert_eq!(columns[..8], [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.0]);

    // In the range of 48 px.
    let near = centre(COL - 1, 1) - Vec2::new(8.0 + 45.0, 8.0);
    let mut opens = vec![];
    for _ in 0..14 {
        place_hero(&mut app, near);
        step_app(&mut app, PlayerInput::default());
        let (column, row) = picture(&mut app, Side::Left);
        assert_eq!(row, 0.0);
        opens.push(column);
    }
    let half = opens.iter().position(|&column| column == 1.0);
    assert!((5..=7).contains(&half.unwrap()), "{opens:?}");
    opens.dedup();
    assert_eq!(opens, [0.0, 1.0, 2.0]);
    assert_eq!(
        picture(&mut app, Side::Right).1,
        1.0,
        "the other one is far"
    );

    // A quarter of a second, and 0.2 s to close.
    place_hero(&mut app, Vec2::new(16.0, 8.0));
    let closes = |app: &mut App| picture(app, Side::Left).1 == 1.0;
    let frames = wait_until(&mut app, "it closes", closes);
    assert!((26..=30).contains(&frames), "{frames}");

    place_hero(&mut app, centre(COL - 1, 1) - Vec2::Y * 8.0);
    let mut swallows = vec![];
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        swallows.push(picture(&mut app, Side::Left));
    }
    swallows.dedup();
    let expected = [4.0, 5.0, 6.0, 7.0].map(|column| (column, 0.0));
    assert_eq!(swallows[..4], expected);
    assert!(swallows[4].0 < 4.0, "{swallows:?}");
}

/// `CheckForUpComingOrifice`: 7 blocks before it he makes it quiver, and in the next to
/// the last one it opens.
#[test]
fn the_other_mouth_waits_for_the_load() {
    let mut app = with_intro(pipe_and(&lying(11), &[]));
    place_hero(&mut app, centre(COL - 1, 1) - Vec2::Y * 8.0);
    let rest = mouth_place(&mut app, Side::Right).translation;
    let shakes = |app: &mut App| mouth_place(app, Side::Right).translation != rest;
    wait_until(&mut app, "it quivers", shakes);
    let world = app.world_mut();
    let mut loads = world.query::<&InPipe>();
    let load = loads.single(world).unwrap().place;
    let ahead = (COL + 10) as f32 - load.x / TILE;
    assert!((6.9..=8.1).contains(&ahead), "{ahead}");
    assert_eq!(picture(&mut app, Side::Right).1, 1.0);
    wait_until(&mut app, "it opens", |app| {
        picture(app, Side::Right).1 == 0.0
    });
    assert!(is_away(&mut app));
    wait_until(&mut app, "he is back", |app| !is_away(app));
    run_for(&mut app, 0.2, PlayerInput::default());
    let place = mouth_place(&mut app, Side::Right).translation;
    assert_eq!(place, rest, "it is calm again");
}

#[test]
fn a_melee_wounds_a_mouth() {
    let is_dead = |app: &mut App| count::<Mouth>(app) == 1;
    let half = Vec2::splat(14.0);
    assert_melee_strikes(|| weak_mouth(3), centre(COL, 6), half, is_dead);
    let mut app = weak_mouth(4);
    app.world_mut().write_message(DoodadBlow(centre(COL, 6)));
    step_app(&mut app, PlayerInput::default());
    assert!(!is_dead(&mut app));
}
