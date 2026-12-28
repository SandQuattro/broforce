//! The barbed wire of the City (`Spikes.slowRunningMovement`,
//! `TestVanDammeAnim.IsSurroundedByBarbedWire`).

use super::beefy_satan::place_hero;
use super::hanging::hall;
use super::spikes::count_lives;
use super::*;
use crate::assets::decor_prefabs::{BLOODY_WIRE, Bits};
use crate::decor::drop_pieces;
use crate::doodads::{DoodadSprites, Mook, MookCorpse};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::level::{Doodad, LevelData, LevelMeta};
use crate::spikes::{Impaled, Spikes, impale};
use bevy::asset::uuid_handle;

const CITY: u8 = 1;
const FENCE: u16 = 22;
const WIRE: i32 = 1;
/// The top of the floor.
const FLOOR: f32 = 8.0;
const BLOODY: Handle<Image> = uuid_handle!("0f1c2a52-7d5e-4b0c-9a63-3c1f5e8d2b47");
/// The columns with the wire.
const COLS: std::ops::Range<i32> = 6..12;
const LEFT: f32 = (COLS.start as f32 - 0.5) * TILE;
const RIGHT: f32 = (COLS.end as f32 - 0.5) * TILE;
const MIDDLE: f32 = (LEFT + RIGHT) * 0.5;

#[derive(Resource, Default)]
struct Seen {
    blood: usize,
    bits: usize,
    sounds: Vec<Sfx>,
}

fn look(
    mut vfx: MessageReader<VfxEvent>,
    mut sfx: MessageReader<Sfx>,
    mut seen: ResMut<Seen>,
    heroes: Query<&Transform, With<Player>>,
) {
    let hero = heroes.single().unwrap().translation;
    for event in vfx.read() {
        match event {
            VfxEvent::Blood { pos, .. } if pos.distance(hero.truncate()) < 20.0 => seen.blood += 1,
            VfxEvent::Bits {
                bits: Bits::Wire, ..
            } => seen.bits += 1,
            _ => {}
        }
    }
    seen.sounds.extend(sfx.read().copied());
}

/// A hero at `feet` in a hall with a coil of wire on the floor, if there `is_wired`.
fn yard(feet: Vec2, is_wired: bool) -> App {
    let mut app = hall(0, None);
    count_lives(&mut app);
    let grid = app.world().resource::<TerrainGrid>();
    let wire = COLS.map(|x| Doodad {
        x,
        y: 1,
        dtype: FENCE,
        variation: WIRE,
    });
    let level = LevelData {
        width: grid.width,
        height: grid.height,
        meta: LevelMeta {
            theme: CITY,
            ..default()
        },
        raw_terrain: grid.cells.clone(),
        raw_back: grid.back.clone(),
        doodads: wire.filter(|_| is_wired).collect(),
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let world = app.world_mut();
    let mut sprites = DoodadSprites::default();
    sprites.decor.insert(BLOODY_WIRE, BLOODY);
    let commands = &mut world.commands();
    spawn_world_hazards_and_bosses(commands, &sprites, None, None, &grid, &level);
    world.flush();
    app.insert_resource(sprites);
    app.insert_resource(grid);
    app.init_resource::<Seen>();
    app.add_systems(
        Update,
        (impale, drop_pieces, update_player_life, look)
            .chain()
            .after(crate::doodads::update_mook_corpses),
    );
    place_hero(&mut app, feet);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn seen(app: &App) -> &Seen {
    app.world().resource()
}

/// How many cells of the wire are bloody.
fn bloody(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut sprites = world.query::<&Sprite>();
    let all = sprites.iter(world);
    all.filter(|sprite| sprite.image == BLOODY).count()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// How long the hero runs through the yard, and how often he stops on the way.
fn run_through(is_wired: bool) -> (usize, usize, App) {
    let mut app = yard(Vec2::new(LEFT - 24.0, FLOOR), is_wired);
    let (mut frames, mut stops) = (0, 0);
    while player_state(&mut app).0.x < RIGHT + 4.0 {
        let x = player_state(&mut app).0.x;
        step_app(&mut app, hold(false, false, false, true));
        let hero = player_full(&mut app).0;
        stops += usize::from(hero.vel.x == 0.0 && x > LEFT);
        if x > LEFT + 4.0 && x < RIGHT - 4.0 && hero.vel.x > 5.0 {
            let slow = if is_wired { 2.0 } else { 1.0 };
            assert_eq!(hero.frame_rate, RUN_FRAME_RATE * slow);
        }
        frames += 1;
        assert!(frames < 1000, "he is stuck at {x}");
    }
    (frames, stops, app)
}

/// `SetLowerLeftBasedOnCollumn`: four pictures in a row.
#[test]
fn the_wire_goes_on_from_cell_to_cell() {
    let mut app = yard(Vec2::new(32.0, FLOOR), true);
    let world = app.world_mut();
    let mut wire = world.query_filtered::<(&Transform, &Sprite), With<Spikes>>();
    let mut wire: Vec<_> = wire
        .iter(world)
        .map(|(tf, sprite)| (tf.translation.truncate(), sprite.rect.unwrap().min.x))
        .collect();
    wire.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let at = |col: i32| (Vec2::new(col as f32, 1.0) * TILE, (col % 4) as f32 * 16.0);
    assert_eq!(wire, Vec::from_iter(COLS.map(at)));
}

/// `GetSpeed`, `CheckForTraps`: half as fast, and the barbs stop him again and again.
#[test]
fn wire_slows_a_running_hero_and_cuts_him() {
    let (free, no_stops, app) = run_through(false);
    assert_eq!((no_stops, seen(&app).blood), (0, 0));
    let (frames, stops, mut app) = run_through(true);
    assert!(frames > free * 2, "{frames} {free}");
    assert!((2..8).contains(&stops), "{stops}");
    assert_eq!(seen(&app).blood, stops);
    let cuts = seen(&app).sounds.iter().filter(|s| **s == Sfx::WireCut);
    assert_eq!(cuts.count(), stops);
    assert!((1..=stops).contains(&bloody(&mut app)));
    assert!(!is_dead(&mut app));
}

#[test]
fn a_hero_who_stands_in_wire_is_safe() {
    let mut app = yard(Vec2::new(MIDDLE, FLOOR), true);
    wait(&mut app, 0.5);
    assert_eq!((seen(&app).blood, bloody(&mut app)), (0, 0));
}

/// `IsSurroundedByBarbedWire` looks at `invulnerable`.
#[test]
fn wire_does_not_hold_an_invulnerable_hero() {
    let mut app = yard(Vec2::new(LEFT, FLOOR), true);
    let world = app.world_mut();
    let mut life = world.query::<&mut PlayerLife>();
    life.single_mut(world).unwrap().invuln = 5.0;
    run_for(&mut app, 0.5, hold(false, false, false, true));
    assert_eq!(seen(&app).blood, 0);
    assert!(player_state(&mut app).0.x > LEFT + 40.0);
}

/// `Jump`: `jumpForce * 0.8`, and no `jumpTime`.
#[test]
fn a_jump_out_of_wire_is_low() {
    let peak = |is_wired: bool| {
        let mut app = yard(Vec2::new(MIDDLE, FLOOR), is_wired);
        wait(&mut app, 0.2);
        let jump = PlayerInput {
            jump_just_pressed: true,
            jump_button_just_pressed: true,
            ..hold(true, false, false, false)
        };
        step_app(&mut app, jump);
        let force = player_full(&mut app).0.vel.y;
        let mut peak = 0.0f32;
        for _ in 0..40 {
            step_app(&mut app, hold(true, false, false, false));
            peak = peak.max(player_state(&mut app).0.y - FLOOR);
        }
        (force, peak, seen(&app).blood)
    };
    let (force, high, no_blood) = peak(false);
    let (wired, low, blood) = peak(true);
    assert!(wired < force * 0.85, "{wired} {force}");
    assert!(low > 5.0 && low < high * 0.6, "{low} {high}");
    assert_eq!((no_blood, blood > 0), (0, true));
}

/// `CheckForTraps`: `impaleHeroes` is false.
#[test]
fn wire_breaks_the_fall_of_a_hero() {
    let mut broken = 0;
    for more in 0..8 {
        let mut app = yard(Vec2::new(MIDDLE, FLOOR + 60.0 + more as f32), true);
        let mut speed = 0.0;
        for _ in 0..60 {
            step_app(&mut app, PlayerInput::default());
            let hero = player_full(&mut app).0;
            if speed < -150.0 && !hero.grounded && hero.vel.y > speed * 0.4 {
                broken += 1;
            }
            speed = hero.vel.y;
        }
        assert!(player_state(&mut app).1 && !is_dead(&mut app), "{more}");
    }
    // The wire is not much higher than the way of one frame.
    assert!(broken >= 4, "{broken}");
}

/// `EvaluateImpalent`.
#[test]
fn an_enemy_who_falls_into_wire_stays_there() {
    for (is_wired, height, held) in [(true, 60.0, 1), (false, 60.0, 0), (true, 8.0, 0)] {
        let mut app = yard(Vec2::new(32.0, FLOOR), is_wired);
        let mook = spawn_mook(&mut app, Vec2::new(MIDDLE, FLOOR + height), 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().grounded = false;
        wait(&mut app, 0.8);
        let world = app.world_mut();
        let mut bodies = world.query_filtered::<&MookCorpse, With<Impaled>>();
        assert_eq!(bodies.iter(world).count(), held, "{is_wired} {height}");
    }
}

#[test]
fn wire_slows_the_enemies() {
    let way = |is_wired: bool| {
        let mut app = yard(Vec2::new(32.0, FLOOR), is_wired);
        let mook = spawn_mook(&mut app, Vec2::new(MIDDLE, FLOOR), 3);
        let mut entity = app.world_mut().entity_mut(mook);
        let mut extra = entity.get_mut::<crate::doodads::MookExtra>().unwrap();
        (extra.panic, extra.panic_dir) = (2.0, 1.0);
        wait(&mut app, 0.3);
        app.world().get::<Transform>(mook).unwrap().translation.x - MIDDLE
    };
    let (free, wired) = (way(false), way(true));
    assert!(wired > 5.0 && wired < free * 0.7, "{wired} {free}");
}

/// `DoodadDestroyable`: it shakes, falls, and goes to pieces.
#[test]
fn wire_falls_with_its_block() {
    let mut app = yard(Vec2::new(32.0, FLOOR), true);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][COLS.start as usize] = 0;
    wait(&mut app, 0.1);
    let world = app.world_mut();
    let left = world.query::<&Spikes>().iter(world).count();
    assert_eq!(left, COLS.len() - 1);
    assert_eq!(seen(&app).bits, 0);
    let (feet, col) = (Vec2::new(LEFT + 8.0, FLOOR), COLS.start as usize);
    // The block is back before it lands.
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][col] = 2;
    wait(&mut app, 0.6);
    assert_eq!(seen(&app).bits, 1);
    assert!(seen(&app).sounds.contains(&Sfx::WireLand));
    // Without its wire it does no harm.
    let grid = app.world().resource::<TerrainGrid>();
    assert_eq!(grid.wire_at(feet), None);
}

#[test]
fn a_new_hero_finds_the_wire_of_the_level() {
    let mut level = crate::level::load_mission_level(&crate::assets::local_assets_dir(), 12);
    level.triggers.clear();
    let grid = TerrainGrid::from_level(&level);
    let is_wire = |d: &&Doodad| d.dtype == FENCE && d.variation == WIRE;
    let wire: Vec<_> = level.doodads.iter().filter(is_wire).collect();
    assert_eq!(wire.len(), 23);
    for d in wire {
        let feet = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE - 8.0);
        assert!(grid.wire_at(feet).is_some(), "{} {}", d.x, d.y);
        assert!(grid.wire_at(feet + Vec2::new(0.0, 11.0)).is_none());
        assert!(grid.wire_at(feet - Vec2::new(0.0, 8.0)).is_none());
    }
}
