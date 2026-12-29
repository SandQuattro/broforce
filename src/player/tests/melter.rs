//! The alien melters (`AlienMelter`, `AlienMelterAI`).

use super::barrels::{count, wait_until};
use super::hanging::hall;
use super::*;
use crate::acid::{Acid, splash_heroes};
use crate::doodads::{
    DoodadSprites, EvilGrenade, Mook, MookCorpse, MookExtra, MookKind, feet_of,
    spawn_mook_with_vel, update_mook_corpses, update_mooks, update_thrown_mooks,
};
use crate::player::bros::spawn_strike;
use crate::player::rider::update_rider;
use crate::undead_bomber::burn_fuses;

const FLOOR: f32 = 8.0;
const COLS: usize = 60;

/// A long hall with the hero in column 3.
fn nest() -> App {
    let mut app = hall(0, None);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    let grid = &mut *grid;
    grid.width = COLS;
    for rows in [&mut grid.cells, &mut grid.back] {
        for row in rows {
            let last = *row.last().unwrap();
            row.resize(COLS, last);
        }
    }
    app.add_systems(
        Update,
        (
            update_thrown_mooks
                .after(update_mooks)
                .before(update_mook_corpses),
            (burn_fuses, splash_heroes)
                .chain()
                .after(update_mook_corpses),
        ),
    );
    app
}

fn melter(app: &mut App, x: f32) -> Entity {
    let world = app.world_mut();
    let mook = spawn_mook_with_vel(
        &mut world.commands(),
        &DoodadSprites::default(),
        Vec2::new(x, FLOOR),
        Vec2::ZERO,
        MookKind::AlienMelter,
        false,
        false,
    );
    world.flush();
    mook
}

/// A melter who does nothing.
fn dazed(app: &mut App, x: f32) -> Entity {
    let mook = melter(app, x);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

fn hero(app: &mut App) -> Vec2 {
    player_state(app).0
}

/// Where the hero is seen after he has left, until the next call.
fn move_hero(app: &mut App, x: f32) {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.x = x;
}

fn strike(app: &mut App, damage: i32, blow: Vec2) {
    let (at, half) = (Vec2::new(480.0, 16.0), Vec2::new(480.0, 16.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, damage, 9, blow);
}

fn cell_of_sprite(app: &App, unit: Entity) -> (usize, usize) {
    let rect = app.world().get::<Sprite>(unit).unwrap().rect.unwrap();
    let corner = rect.min / 32.0;
    (corner.x as usize, corner.y as usize)
}

/// The first blast and the seconds up to it.
fn first_blast(app: &mut App, seconds: f32) -> Option<(f32, AcidExplosion)> {
    let mut cursor = app
        .world()
        .resource::<Messages<AcidExplosion>>()
        .get_cursor_current();
    for frame in 1..=(seconds * 60.0) as u32 {
        step_app(app, PlayerInput::default());
        let blasts = app.world().resource::<Messages<AcidExplosion>>();
        if let Some(&blast) = cursor.read(blasts).next() {
            return Some((frame as f32 / 60.0, blast));
        }
    }
    None
}

/// `PressSpecial4`, `AnimateIdle` and `AnimateMelterRolling`.
#[test]
fn a_melter_curls_up_and_rolls_at_the_hero() {
    let mut app = nest();
    let from = hero(&mut app).x + 170.0;
    let mook = melter(&mut app, from);
    let mut curls = vec![];
    for _ in 0..28 {
        step_app(&mut app, PlayerInput::default());
        curls.push(cell_of_sprite(&app, mook));
    }
    let x = |app: &App| app.world().get::<Transform>(mook).unwrap().translation.x;
    assert!((x(&app) - from).abs() < 1.0, "{}", x(&app));
    assert_eq!(curls[0], (10, 2));
    let mut seen = curls.clone();
    seen.dedup();
    assert_eq!(seen[..11], std::array::from_fn::<_, 11, _>(|i| (10 + i, 2)));

    run_for(&mut app, 0.5, PlayerInput::default());
    let mut cells = vec![];
    for _ in 0..12 {
        step_app(&mut app, PlayerInput::default());
        cells.push(cell_of_sprite(&app, mook));
    }
    assert!(cells.iter().all(|c| (20..32).contains(&c.0) && c.1 == 2));
    let vel = app.world().get::<Mook>(mook).unwrap().vel;
    assert!((vel.x + 150.0).abs() < 2.0, "{vel}");
    assert_eq!(count::<EvilGrenade>(&mut app), 0, "he throws nothing");
}

/// `IsPlayerNearby` and `MakeEffects`.
#[test]
fn a_rolling_melter_bursts_at_the_hero() {
    let mut app = nest();
    let hero = hero(&mut app);
    melter(&mut app, hero.x + 170.0);
    let (time, AcidExplosion { blast, .. }) = first_blast(&mut app, 3.0).unwrap();
    // 0.5 s in place, 126 px, and the last 0.25 s.
    assert!((1.5..1.9).contains(&time), "{time}");
    assert!((blast.pos.x - hero.x).abs() < 16.0, "{blast:?}");
    assert_eq!((blast.radius, blast.damage), (30.0, 9));
    assert_eq!(blast.units, UnitBlast::new(46.0, 30.0, 500.0, 300.0));
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<Acid>(&mut app), 1, "he covers the hero in acid");
    assert_eq!(count::<Mook>(&mut app), 0);
    let blasts = app.world().resource::<Messages<EnemyExplosion>>();
    assert_eq!(blasts.len(), 0);
}

/// It measures from 3 px above the feet of the hero.
#[test]
fn the_acid_reaches_the_middle_of_the_hero() {
    for (height, covers) in [(22.0, true), (24.0, false)] {
        let mut app = nest();
        let feet = hero(&mut app);
        app.world_mut().write_message(AcidExplosion {
            blast: Explosion {
                pos: feet + Vec2::Y * height,
                radius: 0.0,
                damage: 0,
                units: UnitBlast::default(),
                ..default()
            },
            heroes: 20.0,
            ground: (Vec2::ZERO, 0.0, 0),
        });
        step_app(&mut app, PlayerInput::default());
        assert_eq!(count::<Acid>(&mut app), covers as usize, "{height}");
    }
}

/// `suicideTimer`: 6 s that run twice in every frame, and a wall takes 2.5 more.
#[test]
fn a_melter_without_the_hero_rolls_on_and_bursts() {
    for (wall, fuse) in [(false, 3.0), (true, 1.7)] {
        let mut app = nest();
        let from = 700.0;
        move_hero(&mut app, from - 150.0);
        let mook = melter(&mut app, from);
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(app.world().get::<MookExtra>(mook).unwrap().suicide_armed);
        move_hero(&mut app, 48.0);
        if wall {
            let col = (from / TILE) as usize - 2;
            app.world_mut().resource_mut::<TerrainGrid>().cells[1][col] = 1;
        }
        let (time, blast) = first_blast(&mut app, 4.0).unwrap();
        assert!((time + 0.1 - fuse).abs() < 0.15, "{wall}: {time}");
        assert!(blast.blast.pos.x < from - 10.0, "he keeps his way");
    }
}

/// `Land`: he bounces like a ball.
#[test]
fn a_rolling_melter_bounces() {
    let mut app = nest();
    let from = hero(&mut app).x + 220.0;
    let mook = melter(&mut app, from);
    run_for(&mut app, 0.7, PlayerInput::default());
    let mut tf = app.world_mut().get_mut::<Transform>(mook).unwrap();
    tf.translation.y += 40.0;
    let mut hop: f32 = 0.0;
    for _ in 0..30 {
        step_app(&mut app, PlayerInput::default());
        hop = hop.max(app.world().get::<Mook>(mook).map_or(0.0, |m| m.vel.y));
    }
    // 297 px/s down.
    assert!((70.0..=92.0).contains(&hop), "{hop}");
}

/// `Death`, `deathCounter` and `Gib`.
#[test]
fn a_dead_melter_bursts_a_moment_later() {
    for (damage, from, to, harms_heroes) in [(3, 0.35, 0.5, true), (14, 0.0, 0.06, false)] {
        let mut app = nest();
        dazed(&mut app, 400.0);
        strike(&mut app, damage, Vec2::ZERO);
        let (time, blast) = first_blast(&mut app, 2.0).unwrap();
        assert!((from..=to).contains(&time), "{damage}: {time}");
        assert_eq!(blast.heroes > 0.0, harms_heroes, "{damage}");
        assert_eq!(count::<MookCorpse>(&mut app), 0);
    }
}

/// `Update` and `Land` of a dead one.
#[test]
fn a_flying_body_bursts_on_the_ground() {
    let mut app = nest();
    dazed(&mut app, 400.0);
    strike(&mut app, 3, Vec2::new(0.0, 400.0));
    let mut height: f32 = 0.0;
    wait_until(&mut app, "he dies", |app| count::<MookCorpse>(app) == 1);
    wait_until(&mut app, "he bursts", |app| {
        let world = app.world_mut();
        let mut bodies = world.query::<(&MookCorpse, &Transform)>();
        for (_, tf) in bodies.iter(world) {
            let y = feet_of(tf, SPRITE_OFFSET_Y).y;
            assert!(y >= FLOOR);
        }
        count::<MookCorpse>(app) == 0
    });
    let blasts = app.world().resource::<Messages<AcidExplosion>>();
    for blast in blasts.iter_current_update_messages() {
        height = height.max(blast.blast.pos.y);
    }
    assert!((FLOOR..FLOOR + 6.0).contains(&height), "{height}");
}

/// `ThrowMook`: 1.4 s.
#[test]
fn a_thrown_melter_is_dead_and_bursts() {
    let mut app = nest();
    app.add_systems(
        Update,
        update_rider
            .after(update_thrown_mooks)
            .before(update_mook_corpses),
    );
    let at = hero(&mut app).x + 12.0;
    dazed(&mut app, at);
    let press = PlayerInput {
        melee_held: true,
        melee_just_pressed: true,
        ..Default::default()
    };
    step_app(&mut app, press);
    let held = PlayerInput {
        melee_just_pressed: false,
        ..press
    };
    let mut frames = 0;
    while count::<MookCorpse>(&mut app) == 0 {
        step_app(&mut app, held);
        frames += 1;
        assert!(frames < 60, "he is not thrown");
    }
    step_app(&mut app, PlayerInput::default());
    let world = app.world_mut();
    let mut bodies = world.query_filtered::<Entity, With<MookCorpse>>();
    let body = bodies.single(world).unwrap();
    let (col, row) = cell_of_sprite(&app, body);
    assert!((20..32).contains(&col) && row == 2, "{col} {row}");
    let (time, blast) = first_blast(&mut app, 3.0).unwrap();
    assert!((1.3..1.5).contains(&time), "{time}");
    assert!(blast.blast.pos.x > at + 60.0, "{blast:?}");
}
