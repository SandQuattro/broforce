//! The cages of the aliens (`AlienCage`) and what is left of them, and the crates with ammo
//! that a level places (`crateAmmo`).

use super::alien_earth::shown;
use super::barrels::{count, grid, wait_until};
use super::beefy_satan::place_hero;
use super::city_props::doodad;
use super::pipes::hit;
use super::rescue_cages::{COL, X, bars, cage_of, captive, covered, land, wait};
use super::*;
use crate::alien_flesh::{ALIEN_FLESH, Skin, wobble_flesh};
use crate::assets::decor_prefabs::{self, Bits};
use crate::decor::{layer, sheets};
use crate::doodads::{
    ALIEN_CAGE, Cage, Quiver, Remains, SaveMeBubble, update_remains, update_rescue_cages,
};
use crate::pathing::cell_at;
use crate::terrain::{AMMO_CRATE, CellDamageResult};
use crate::vfx::{CameraShake, DebrisParticle, SLIME, VfxSprites, spawn_vfx};
use bevy::sprite::Anchor;

const FOREST: u8 = 3;
const EARTH: u8 = 1;
/// The lower cells of the cage.
const ROW: usize = 3;
/// Its lower edge, and its middle.
const FLOOR: f32 = ROW as f32 * TILE - 8.0;
const MIDDLE: f32 = FLOOR + 16.0;

/// A cage on two blocks above the floor of the hall.
fn nest() -> App {
    let mut app = cage_of(
        ALIEN_CAGE,
        FOREST,
        ROW,
        &[(COL, ROW - 1, EARTH), (COL + 1, ROW - 1, EARTH)],
    );
    app.init_resource::<CameraShake>();
    app.add_systems(Update, update_remains.after(update_rescue_cages));
    wait(&mut app, 0.1);
    app
}

/// Opens the cage.
fn open(app: &mut App) {
    hit(app, (COL, ROW), 5);
    step_app(app, PlayerInput::default());
}

/// The middle of the only picture of `C`, and its left edge in the sheet.
fn picture<C: Component>(app: &mut App) -> Option<(Vec3, f32)> {
    let world = app.world_mut();
    let mut looks = world.query_filtered::<(&Transform, &Sprite, &Anchor), With<C>>();
    let (tf, sprite, anchor) = looks.single(world).ok()?;
    let cell = sprite.rect.unwrap();
    assert_eq!(cell.size(), Vec2::new(48.0, 64.0));
    let middle = tf.translation - (anchor.0 * cell.size() * tf.scale.truncate()).extend(0.0);
    Some((middle, cell.min.x))
}

fn remains(app: &mut App) -> Option<(Vec3, f32)> {
    picture::<Remains>(app)
}

#[test]
fn an_alien_cage_holds_a_captive() {
    let mut app = nest();
    assert_eq!(bars(&mut app), Some(Vec2::new(X, MIDDLE)));
    let (col, row) = (COL as i32, ROW as i32);
    let cells = [
        (col, row),
        (col + 1, row),
        (col, row + 1),
        (col + 1, row + 1),
    ];
    assert_eq!(covered(&app), cells);
    let around = (0..8).flat_map(|y| (4..20).map(move |x| (x, y)));
    let alive = around.filter(|&cell| grid(&app).has_alien_cage(cell));
    assert_eq!(alive.collect::<Vec<_>>(), cells);
    assert_eq!(captive(&mut app), (Vec2::new(X, MIDDLE - 14.0), false));
    // Before the units and above the middle.
    let place = Vec3::new(X, MIDDLE + 8.0, layer(-10.0));
    assert_eq!(picture::<Cage>(&mut app), Some((place, 0.0)));
    assert!(sheets().contains(decor_prefabs::ALIEN_CAGE.sheet));
}

/// `Block.Damage` with `IsAlien`: every blow bleeds, from the side that it comes from.
#[test]
fn blows_on_an_alien_cage_bleed() {
    for (column, way) in [(COL, 1.0), (COL + 1, -1.0)] {
        let mut app = nest();
        shown(&mut app, SLIME);
        // Not a chip of metal.
        let blow = hit(&mut app, (column, ROW), 1);
        assert_eq!(blow, CellDamageResult::IgnitedBarrel);
        step_app(&mut app, PlayerInput::default());
        // Always out of the upper left cell.
        let looks = app.world().resource::<Messages<VfxEvent>>();
        let gush = looks.iter_current_update_messages().find_map(|e| match e {
            VfxEvent::BloodGush { pos, .. } => Some(*pos),
            _ => None,
        });
        assert_eq!(gush.map(cell_at), Some((COL as i32, ROW as i32 + 1)));
        let shown = shown(&mut app, SLIME);
        assert_eq!(shown.gushes.len(), 1);
        assert_eq!(shown.gushes[0].x.signum(), way);
        assert_eq!(shown.bits, []);
        assert!(bars(&mut app).is_some() && remains(&mut app).is_none());
    }
}

/// `AlienCage.DestroyBlockInternal` and `SetCollapsedVisuals`.
#[test]
fn an_alien_cage_bursts_and_throws_the_captive_up() {
    let mut app = nest();
    hit(&mut app, (COL, ROW), 4);
    step_app(&mut app, PlayerInput::default());
    assert!(!captive(&mut app).1);
    app.world_mut().resource_mut::<Messages<Sfx>>().clear();
    hit(&mut app, (COL + 1, ROW + 1), 1);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(bars(&mut app), None);
    assert_eq!(covered(&app), []);
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    let sounds: Vec<_> = sounds.drain().collect();
    assert_eq!(sounds, [Sfx::CageHit, Sfx::EggDeath]);
    // It leaves no splinters.
    let looks = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let is_debris = |e: &VfxEvent| matches!(e, VfxEvent::CageDebris { .. });
    assert_eq!(
        looks
            .iter_current_update_messages()
            .filter(|e| is_debris(e))
            .count(),
        0
    );

    assert!(captive(&mut app).1);
    let world = app.world_mut();
    let mut captives = world.query::<&crate::doodads::Rescue>();
    assert_eq!(captives.single(world).unwrap().vel_y, 200.0);
}

/// `openedAlienCage` with its `AnimatedTexture`: in the place of the cage, but behind the
/// units.
#[test]
fn the_open_cage_stays() {
    let mut app = nest();
    open(&mut app);
    let (at, _) = remains(&mut app).expect("what is left");
    assert_eq!(at.truncate(), Vec2::new(X, MIDDLE + 8.0));
    let units = layer(0.0);
    assert!(at.z < units && at.z > crate::terrain::Z_TERRAIN);
    let mut seen = vec![];
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        let (_, left) = remains(&mut app).unwrap();
        if seen.last().is_none_or(|&(last, _)| last != left) {
            seen.push((left, 0));
        }
        seen.last_mut().unwrap().1 += 1;
    }
    let lefts: Vec<_> = seen.iter().map(|&(left, _)| left).collect();
    let all: Vec<_> = (0..11).map(|frame| frame as f32 * 48.0).collect();
    assert_eq!(lefts, all);
    // 0.066 s each.
    let lasts = seen[1..10].iter().map(|&(_, frames)| frames);
    assert!(
        lasts.clone().all(|frames| (3..=5).contains(&frames)),
        "{seen:?}"
    );
    assert!((34..=37).contains(&lasts.sum::<i32>()), "{seen:?}");
}

/// `DoodadDestroyable.GetGroundHeight`, `Land` and `Death`.
#[test]
fn the_open_cage_falls_without_ground_and_breaks() {
    let mut app = nest();
    open(&mut app);
    wait(&mut app, 0.2);
    // Either of its blocks holds it.
    hit(&mut app, (COL, ROW - 1), 99);
    wait(&mut app, 0.5);
    let (before, _) = remains(&mut app).expect("it still stands");
    hit(&mut app, (COL + 1, ROW - 1), 99);
    shown(&mut app, SLIME);
    let mut way = 0.0;
    let mut falls = 0;
    let bits = loop {
        step_app(&mut app, PlayerInput::default());
        falls += 1;
        let world = app.world_mut();
        let mut looks = world.resource_mut::<Messages<VfxEvent>>();
        let bits = looks.drain().filter_map(|event| match event {
            VfxEvent::Bits {
                bits: Bits::AlienCage,
                pos,
                ..
            } => Some(pos),
            _ => None,
        });
        if let Some(pos) = bits.last() {
            break pos;
        }
        way = before.y - remains(&mut app).expect("it falls").0.y;
        assert!(falls < 60, "{way}");
    };
    // The 32 px to the floor of the hall at 800 px/s^2 take 0.28 s.
    assert!(
        (26.0..32.0).contains(&way) && (16..=18).contains(&falls),
        "{way} {falls}"
    );
    assert!(
        (bits.x - X).abs() < 1.0 && (8.0..24.0).contains(&bits.y),
        "{bits}"
    );
    assert!(remains(&mut app).is_none());
    assert!(app.world().resource::<CameraShake>().trauma > 0.0);
}

#[test]
fn the_open_cage_falls_out_of_the_level() {
    let mut app = nest();
    open(&mut app);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells[..ROW] {
        row.fill(0);
    }
    wait(&mut app, 1.0);
    assert!(remains(&mut app).is_none());
}

/// `gibHolderPrefab`: each of its seven pieces once.
#[test]
fn the_open_cage_breaks_into_seven_pieces() {
    let mut app = bro_app(0);
    app.init_resource::<VfxSprites>();
    app.add_systems(Update, spawn_vfx);
    app.world_mut().write_message(VfxEvent::Bits {
        bits: Bits::AlienCage,
        pos: Vec2::new(X, MIDDLE),
        spread: 10.0,
        force: 50.0,
        vel: Vec2::ZERO,
    });
    step_app(&mut app, PlayerInput::default());
    assert_eq!(count::<DebrisParticle>(&mut app), 7);
}

/// `AlienCage.Jiggle`.
#[test]
fn a_cage_quivers_for_a_while() {
    const DT: f32 = 1.0 / 60.0;
    let mut quiver = Quiver::default();
    assert_eq!(quiver.stretch(DT), 1.0);
    quiver.start();
    let heights: Vec<f32> = (0..60).map(|_| quiver.stretch(DT)).collect();
    let lowest = heights.iter().copied().reduce(f32::min).unwrap();
    let highest = heights.iter().copied().reduce(f32::max).unwrap();
    // It sinks first, and loses 0.12 of its height in a second.
    assert!((0.915..0.93).contains(&lowest), "{lowest}");
    assert!((1.02..1.035).contains(&highest), "{highest}");
    let place = |height| heights.iter().position(|&h| h == height);
    assert!(place(lowest) < place(highest));
    // 0.1 / 0.12 s.
    assert!(heights[48] != 1.0);
    assert_eq!(heights[51..], [1.0; 9]);
}

/// Another step does nothing in the first two radians.
#[test]
fn a_quivering_cage_does_not_start_anew_at_once() {
    const DT: f32 = 1.0 / 60.0;
    for (frames, starts_anew) in [(10, false), (18, true)] {
        let mut quiver = Quiver::default();
        quiver.start();
        (0..frames).for_each(|_| _ = quiver.stretch(DT));
        quiver.start();
        assert_eq!(quiver.stretch(DT) == 1.0, starts_anew, "{frames}");
    }
}

/// `AlienCage.StepOn`: its foot stays where it is.
#[test]
fn a_cage_quivers_under_the_hero() {
    let mut app = nest();
    let stretch = |app: &mut App| {
        let world = app.world_mut();
        let mut cages = world.query_filtered::<&Transform, With<Cage>>();
        let tf = *cages.single(world).unwrap();
        let foot = tf.translation.y - 16.0 * tf.scale.y;
        assert!((foot - FLOOR).abs() < 1e-3, "{foot}");
        let mut captives = world.query_filtered::<&Transform, With<crate::doodads::Rescue>>();
        let who = *captives.single(world).unwrap();
        assert_eq!(who.scale.y, tf.scale.y);
        let mut bubbles = world.query_filtered::<&Transform, With<SaveMeBubble>>();
        assert_eq!(bubbles.single(world).unwrap().scale.y, tf.scale.y);
        let rest = MIDDLE - 14.0 + SPRITE_OFFSET_Y - FLOOR;
        assert!((who.translation.y - FLOOR - rest * tf.scale.y).abs() < 1e-3);
        tf.scale.y
    };
    assert_eq!(stretch(&mut app), 1.0);
    place_hero(&mut app, Vec2::new(X, FLOOR + 52.0));
    let mut lowest = 1.0_f32;
    for _ in 0..40 {
        step_app(&mut app, PlayerInput::default());
        lowest = lowest.min(stretch(&mut app));
    }
    assert!(lowest < 0.93, "{lowest}");
    wait(&mut app, 1.0);
    assert_eq!(stretch(&mut app), 1.0);

    // Whoever opens it in the meantime finds the captive as he was.
    land(&mut app, FLOOR + 32.0);
    assert!(stretch(&mut app) != 1.0);
    open(&mut app);
    let world = app.world_mut();
    let mut captives = world.query_filtered::<&Transform, With<crate::doodads::Rescue>>();
    assert_eq!(captives.single(world).unwrap().scale.y, 1.0);
}

/// `IsBouncy`: who jumps again at once is thrown up.
#[test]
fn an_alien_cage_throws_the_hero_up() {
    let height = |dtype: u16| {
        let mut app = cage_of(dtype, FOREST, 1, &[]);
        place_hero(&mut app, Vec2::new(X, 60.0));
        step_app(&mut app, PlayerInput::default());
        wait_until(&mut app, "he is there", |app| player_state(app).1);
        let mut jump = PlayerInput {
            jump_held: true,
            jump_just_pressed: true,
            ..default()
        };
        let mut highest = 0.0_f32;
        for _ in 0..90 {
            step_app(&mut app, jump);
            jump.jump_just_pressed = false;
            highest = highest.max(player_state(&mut app).0.y - 40.0);
        }
        highest
    };
    let (usual, high) = (height(1), height(ALIEN_CAGE));
    assert!(high > usual * 1.7, "{usual} {high}");
}

/// Only flesh has its own `BounceOn`.
#[test]
fn a_jump_from_an_alien_cage_sends_no_wave_through_the_flesh() {
    let beside = (COL - 1, 2);
    let mut app = cage_of(ALIEN_CAGE, FOREST, 1, &[(beside.0, beside.1, ALIEN_FLESH)]);
    app.add_systems(Update, wobble_flesh);
    let cell = (beside.0 as i32, beside.1 as i32);
    let place = Transform::from_xyz(cell.0 as f32 * TILE, cell.1 as f32 * TILE, 0.0);
    let skin = app.world_mut().spawn((Skin(cell), place)).id();
    place_hero(&mut app, Vec2::new(COL as f32 * TILE, 60.0));
    step_app(&mut app, PlayerInput::default());
    wait_until(&mut app, "he is there", |app| player_state(app).1);
    let mut input = PlayerInput {
        jump_just_pressed: true,
        ..default()
    };
    for _ in 0..60 {
        step_app(&mut app, input);
        input = PlayerInput::default();
        let skin = app.world().get::<Transform>(skin).unwrap();
        assert_eq!(skin.scale.y, 1.0);
    }
}

/// `DoodadType.AmmoCrate`.
#[test]
fn a_level_places_crates_with_ammo() {
    let mut app = bro_app(0);
    super::hanging::furnish(&mut app, FOREST, doodad(59, 0, COL as i32, 1));
    let grid = grid(&app);
    assert_eq!(grid.raw(COL as i32, 1), 18);
    assert_eq!(grid.rolled[&(COL, 1)].variant, AMMO_CRATE);
    assert_eq!(count::<Cage>(&mut app), 0);
}

#[test]
fn the_campaign_has_its_alien_cages_and_ammo_crates() {
    let mut found = vec![];
    for (i, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&local_assets_dir(), i);
        let grid = TerrainGrid::from_level(&level);
        let places = |dtype: u16| level.doodads.iter().filter(move |d| d.dtype == dtype);
        for d in places(59) {
            assert_eq!(grid.raw(d.x, d.y), 18, "{} {d:?}", mission.id);
        }
        let counts = [ALIEN_CAGE, 59].map(|dtype| places(dtype).count());
        if counts != [0, 0] {
            found.push((mission.id, counts));
        }
    }
    let all = [
        ("level_hell1", [0, 1]),
        ("level_alien1", [2, 0]),
        ("level_turrets", [0, 1]),
        ("level_alienqueen", [3, 2]),
        ("level_congo_backtoback", [2, 0]),
        ("level_congo_brute", [2, 0]),
        ("level_amazon_alien0", [1, 0]),
        ("level_amazon_survival", [2, 0]),
        ("level_amazon_boss", [1, 0]),
        ("level_ph_dolph_boss", [0, 7]),
        ("level_covert_ammo", [0, 8]),
        ("level_covert_macbrover", [0, 3]),
        ("level_covert_mech", [0, 6]),
        ("level_covert_timebro", [0, 10]),
        ("level_covert_alien", [0, 9]),
        ("level_temple1", [0, 1]),
        ("level_temple2_oasis", [0, 2]),
        ("level_temple2_flex", [0, 2]),
        ("level_temple3_approach", [0, 1]),
        ("level_temple4_caves", [0, 2]),
    ];
    assert_eq!(found, all);
}
