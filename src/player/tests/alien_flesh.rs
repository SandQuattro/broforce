//! Alien flesh grows again, wobbles, and throws the hero up (`AlienFleshBlock`).

use std::f32::consts::PI;

use super::alien_earth::{Shown, shown};
use super::barrels::{grid, wait_until};
use super::beefy_satan::place_hero;
use super::pipes::{hit, works};
use super::*;
use crate::alien_flesh::{
    ALIEN_FLESH, Flesh, Regrowth, Skin, push_off_flesh, regrow_flesh, show_growth, wobble_flesh,
};
use crate::assets::L1TerrainSprites;
use crate::assets::decor_prefabs::Bits;
use crate::gore::RED;
use crate::level::LevelData;
use crate::stains::{Edge, Side};
use crate::terrain::{
    CellDamageResult, TerrainDirty, spawn_terrain, standing_on_solid, sweep_hit_solid_cell,
    update_block_collapse,
};

const EARTH: u8 = 1;
/// Far from the hero in column 3.
const COL: usize = 10;
/// The floor of the hall is in row 0.
const TOP: usize = 1;

fn flesh_and(flesh: &[(usize, usize)], others: &[(usize, usize, u8)]) -> App {
    let mut cells: Vec<_> = flesh.iter().map(|&(x, y)| (x, y, ALIEN_FLESH)).collect();
    cells.extend(others);
    let mut app = works(&cells);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.flesh = Flesh::of(&grid.cells);
    app.add_systems(
        Update,
        (regrow_flesh, push_off_flesh, show_growth, wobble_flesh)
            .chain()
            .after(update_block_collapse),
    );
    step_app(&mut app, PlayerInput::default());
    app
}

/// The cell is empty, but the blocks above it do not crumble.
fn lose(app: &mut App, (x, y): (usize, usize)) {
    app.world_mut().resource_mut::<TerrainGrid>().cells[y][x] = 0;
}

fn is_whole(app: &App, (x, y): (usize, usize)) -> bool {
    grid(app).cells[y][x] == ALIEN_FLESH
}

fn centre((x, y): (usize, usize)) -> Vec2 {
    Vec2::new(x as f32, y as f32) * TILE
}

/// What a cell has of the flesh that grows in it.
fn grown(app: &App, (x, y): (usize, usize)) -> Option<Rect> {
    let (x, y) = (x as i32, y as i32);
    grid(app).flesh.grown((x, y))
}

fn seconds_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) -> f32 {
    wait_until(app, what, done) as f32 / 60.0
}

/// `DestroyBlockInternal`: the neighbours wait for 1 to 1.4 s, 0.7 to 1.2 s if they are
/// above, and 0.5 to 0.9 s if they are below. The growth takes 0.93 s.
#[test]
fn a_neighbour_makes_flesh_grow_again() {
    const GROWTH: f32 = 0.033 + 15.0 * 0.06;
    for (neighbour, shortest, longest) in [
        ((COL, 4), 0.7, 1.2),
        ((COL, 2), 0.5, 0.9),
        ((COL - 1, 3), 1.0, 1.4),
        ((COL + 1, 3), 1.0, 1.4),
    ] {
        let home = (COL, 3);
        let mut app = flesh_and(&[home, neighbour], &[]);
        lose(&mut app, home);
        let starts = seconds_until(&mut app, "it starts", |app| grown(app, home).is_some());
        assert!(!is_whole(&app, home));
        // The first pixel comes 0.033 s after the start.
        let range = shortest..longest + 0.08;
        assert!(range.contains(&starts), "{neighbour:?}: {starts}");
        let ends = seconds_until(&mut app, "it is whole", |app| is_whole(app, home));
        assert!((ends + 0.05 - GROWTH).abs() < 0.12, "{ends}");
        assert!(app.world().resource::<TerrainDirty>().0);

        // As hard as before.
        hit(&mut app, home, 4);
        assert!(is_whole(&app, home));
        hit(&mut app, home, 1);
        assert!(!is_whole(&app, home));
    }
}

#[test]
fn only_flesh_brings_flesh_back() {
    let mut app = flesh_and(&[(COL, TOP)], &[(COL + 1, TOP, EARTH)]);
    hit(&mut app, (COL, TOP), 5);
    run_for(&mut app, 3.0, PlayerInput::default());
    assert!(!is_whole(&app, (COL, TOP)));
}

/// `blocksToRegenerate` of a destroyed block waits until it has grown again.
#[test]
fn a_destroyed_neighbour_comes_first() {
    let [a, b, c] = [0, 1, 2].map(|x| (COL + x, TOP));
    let mut app = flesh_and(&[a, b, c], &[]);
    hit(&mut app, a, 5);
    hit(&mut app, b, 5);
    seconds_until(&mut app, "the next one is whole", |app| is_whole(app, b));
    assert!(grown(&app, a).is_none());
    let more = seconds_until(&mut app, "the last one starts", |app| {
        grown(app, a).is_some()
    });
    assert!((1.0..1.5).contains(&more), "{more}");
}

/// The two in the middle come back from the outer ones, and need not call each other.
#[test]
fn whole_flesh_does_not_start_anew() {
    let row = [0, 1, 2, 3].map(|x| (COL + x, TOP));
    let mut app = flesh_and(&row, &[]);
    lose(&mut app, row[1]);
    lose(&mut app, row[2]);
    seconds_until(&mut app, "they are whole", |app| {
        row.iter().all(|&cell| is_whole(app, cell))
    });
    for _ in 0..180 {
        step_app(&mut app, PlayerInput::default());
        assert!(row.iter().all(|&cell| {
            grown(&app, cell).is_none_or(|part| part.size() == Vec2::splat(TILE))
        }));
    }
}

/// `SetRegenCollider`: a pixel with every frame, from the side of the neighbour.
#[test]
fn growing_flesh_is_solid_as_far_as_it_has_come() {
    let home = (COL, 3);
    let middle = centre(home);
    for (neighbour, corner) in [
        ((COL, 2), Vec2::new(0.0, -8.0)),
        ((COL, 4), Vec2::new(0.0, 8.0)),
        ((COL - 1, 3), Vec2::new(-8.0, 0.0)),
        ((COL + 1, 3), Vec2::new(8.0, 0.0)),
    ] {
        let mut app = flesh_and(&[home, neighbour], &[]);
        lose(&mut app, home);
        let depth = |app: &App| {
            let size = grown(app, home).map(|part| part.size());
            size.map_or(0.0, |size| if corner.x == 0.0 { size.y } else { size.x })
        };
        wait_until(&mut app, "a part of it", |app| depth(app) == 6.0);
        let part = grown(&app, home).unwrap();
        // It touches the neighbour with a whole side.
        assert_eq!(
            part.center(),
            middle + corner * (5.0 / 8.0),
            "{neighbour:?}"
        );
        assert_eq!(part.size().max_element(), TILE);

        // Shots end in this part only.
        let shot = |to: Vec2| {
            let half = Vec2::splat(0.5);
            let found = sweep_hit_solid_cell(grid(&app), to, to, half);
            found.map(|(x, y, _)| (x, y))
        };
        assert_eq!(shot(middle + corner * 0.5), Some(home));
        assert_eq!(shot(middle - corner * 0.5), None);
    }
}

/// `Damage` while it grows: no blood, and the neighbours start anew.
#[test]
fn a_blow_tears_growing_flesh_off() {
    let mut app = flesh_and(&[(COL, TOP), (COL + 1, TOP)], &[]);
    hit(&mut app, (COL, TOP), 5);
    wait_until(&mut app, "it grows", |app| grown(app, (COL, TOP)).is_some());
    shown(&mut app, RED);
    hit(&mut app, (COL, TOP), 1);
    assert!(grown(&app, (COL, TOP)).is_none());
    run_for(&mut app, 0.9, PlayerInput::default());
    assert!(grown(&app, (COL, TOP)).is_none());
    assert_eq!(shown(&mut app, RED), Shown::default());
    seconds_until(&mut app, "it is whole", |app| is_whole(app, (COL, TOP)));
}

/// `SoundHolder Alien Flesh Terrain`: `specialSounds` and `special2Sounds`.
#[test]
fn flesh_can_be_heard_as_it_grows() {
    let mut app = flesh_and(&[(COL, TOP), (COL + 1, TOP)], &[]);
    let heard = |app: &mut App| {
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        let is_flesh = |sound: &Sfx| matches!(sound, Sfx::FleshGrow | Sfx::FleshGrown);
        sounds.drain().filter(is_flesh).collect::<Vec<_>>()
    };
    hit(&mut app, (COL, TOP), 5);
    let mut all = vec![];
    for _ in 0..180 {
        step_app(&mut app, PlayerInput::default());
        all.extend(heard(&mut app));
    }
    assert_eq!(all, [Sfx::FleshGrow, Sfx::FleshGrown]);
}

pub(super) fn hero_damage(app: &mut App) -> i32 {
    let mut blows = app.world_mut().resource_mut::<Messages<EnemyExplosion>>();
    blows.drain().map(|blow| blow.damage).sum()
}

/// The hero is in a gap of the flesh floor, which closes under his feet.
#[test]
fn flesh_lifts_those_who_stand_in_its_way() {
    let mut app = flesh_and(&[(COL, TOP), (COL, TOP + 1)], &[]);
    hit(&mut app, (COL, TOP + 1), 5);
    let floor = TOP as f32 * TILE + 8.0;
    place_hero(&mut app, Vec2::new(COL as f32 * TILE, floor));
    let mook = spawn_mook(&mut app, Vec2::new(COL as f32 * TILE + 3.0, floor), 3);
    let mut last = floor;
    for _ in 0..150 {
        step_app(&mut app, PlayerInput::default());
        let (feet, grounded, _) = player_state(&mut app);
        assert!((0.0..=1.01).contains(&(feet.y - last)), "{last} {}", feet.y);
        assert!(grounded, "at {}", feet.y);
        assert_eq!(feet.x, COL as f32 * TILE);
        last = feet.y;
    }
    assert_eq!(last, floor + TILE);
    assert!(is_whole(&app, (COL, TOP + 1)));
    let feet = app.world().get::<Transform>(mook).unwrap().translation.y - SPRITE_OFFSET_Y;
    assert!((feet - last).abs() < 0.6, "{feet}");
    assert_eq!(hero_damage(&mut app), 0);
}

/// `Map.CrushUnitsAgainstWalls...`: how far the flesh has come when it kills the hero and
/// an enemy. Nobody but the hero is short enough for a gap of one cell.
#[test]
fn flesh_crushes_those_who_have_no_way_out() {
    let home = (COL, TOP + 1);
    let feet = Vec2::new(COL as f32 * TILE, TOP as f32 * TILE + 8.0);
    for (neighbour, wall, hero, enemy) in [
        ((COL, TOP), Some((COL, TOP + 2)), Some(1.0), None),
        ((COL, TOP), Some((COL, TOP + 3)), Some(14.0), Some(13.0)),
        ((COL, TOP), Some((COL, TOP + 4)), None, None),
        ((COL, TOP + 2), Some((COL, TOP)), Some(5.0), None),
        (
            (COL - 1, TOP + 1),
            Some((COL + 1, TOP + 1)),
            Some(1.0),
            Some(1.0),
        ),
        (
            (COL + 1, TOP + 1),
            Some((COL - 1, TOP + 1)),
            Some(1.0),
            Some(1.0),
        ),
        ((COL - 1, TOP + 1), None, None, None),
        ((COL + 1, TOP + 1), None, None, None),
        // There is room for him before the wall.
        ((COL - 1, TOP + 1), Some((COL + 2, TOP + 1)), None, None),
    ] {
        let mut others: Vec<_> = (COL - 2..COL + 3).map(|x| (x, TOP, EARTH)).collect();
        others.retain(|&(x, y, _)| (x, y) != neighbour);
        others.extend(wall.map(|(x, y)| (x, y, EARTH)));
        let mut app = flesh_and(&[home, neighbour], &others);
        lose(&mut app, home);
        place_hero(&mut app, feet);
        type Enemy = crate::doodads::Mook;
        let is_low = grid(&app).cells[TOP + 2][COL] != 0;
        let mook = (!is_low).then(|| spawn_mook(&mut app, feet, 3));
        if let Some(mook) = mook {
            app.world_mut().get_mut::<Enemy>(mook).unwrap().stun = 60.0;
        }
        let mut found = (None, None);
        let mut depth = 0.0;
        while !is_whole(&app, home) {
            depth = grown(&app, home).map_or(depth, |part| part.size().min_element());
            if hero_damage(&mut app) >= 20 {
                found.0.get_or_insert(depth);
            }
            let has_died = |mook| {
                !app.world()
                    .get::<Enemy>(mook)
                    .is_some_and(|mook| mook.alive)
            };
            if mook.is_some_and(has_died) {
                found.1.get_or_insert(depth);
            }
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(found, (hero, enemy), "{neighbour:?} {wall:?}");
        if neighbour.1 == home.1 && hero.is_none() {
            let (at, ..) = player_state(&mut app);
            let aside = if neighbour.0 > COL { -13.0 } else { 13.0 };
            assert!((at.x - feet.x - aside).abs() < 0.01, "{at}");
            assert!(standing_on_solid(grid(&app), at, 5.0));
        }
    }
}

#[test]
fn flesh_spares_those_beside_it() {
    let (home, neighbour) = ((COL, TOP + 1), (COL, TOP));
    let floor = [1, 2].map(|x| (COL + x, TOP, EARTH));
    let others = [(COL, TOP + 2, EARTH), floor[0], floor[1]];
    let mut app = flesh_and(&[home, neighbour], &others);
    lose(&mut app, home);
    place_hero(&mut app, centre(home) + Vec2::new(1.5 * TILE, -8.0));
    while !is_whole(&app, home) {
        assert_eq!(hero_damage(&mut app), 0);
        step_app(&mut app, PlayerInput::default());
    }
}

type Pictures = Vec<(Option<Side>, Rect, Vec2, f32)>;

/// The pictures of the growth of a cell: the side, the box, the place, and the angle.
fn pictures(app: &mut App, home: (usize, usize)) -> Pictures {
    let mut found: Pictures = vec![];
    let mut all = app.world_mut().query::<(&Regrowth, &Sprite, &Transform)>();
    for (part, sprite, tf) in all.iter(app.world()) {
        if part.cell == (home.0 as i32, home.1 as i32) {
            let angle = tf.rotation.to_euler(EulerRot::XYZ).2;
            let at = tf.translation.truncate() - centre(home);
            found.push((part.edge, sprite.rect.unwrap(), at, angle));
        }
    }
    found
}

/// `SetRegenFrame`: the rows of the sheet are for flesh below, above, on the right, and
/// on the left.
#[test]
fn the_growth_has_16_pictures_for_every_side() {
    let home = (COL, 3);
    for (neighbour, row) in [
        ((COL, 4), 1.0),
        ((COL, 2), 0.0),
        ((COL + 1, 3), 2.0),
        ((COL - 1, 3), 3.0),
    ] {
        let mut app = flesh_and(&[home, neighbour], &[]);
        lose(&mut app, home);
        run_for(&mut app, 0.4, PlayerInput::default());
        assert_eq!(pictures(&mut app, home), []);
        let mut columns = vec![];
        for _ in 0..180 {
            step_app(&mut app, PlayerInput::default());
            for (edge, rect, at, _) in pictures(&mut app, home) {
                if edge.is_none() {
                    assert_eq!((rect.size(), at), (Vec2::splat(TILE), Vec2::ZERO));
                    assert_eq!(rect.min.y, row * TILE, "{neighbour:?}");
                    columns.push(rect.min.x / TILE);
                }
            }
        }
        columns.dedup();
        let all: Vec<_> = (0..16).map(|column| column as f32).collect();
        assert_eq!(columns, all);
    }
}

/// The edges of the set that the terrain draws around a cell.
fn edges_drawn(app: &App, (x, y): (usize, usize)) -> Vec<Side> {
    let cell = (x as i32, y as i32);
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&crate::assets::local_assets_dir(), &mut images);
    let grid = grid(app);
    let level = LevelData {
        width: grid.width,
        height: grid.height,
        raw_terrain: grid.cells.clone(),
        raw_back: grid.back.clone(),
        ..default()
    };
    let mut world = World::new();
    let mut queue = bevy::ecs::world::CommandQueue::default();
    spawn_terrain(&mut Commands::new(&mut queue, &world), &art, grid, &level);
    queue.apply(&mut world);
    // They wobble with their block.
    let mut edges = world.query::<(&Edge, &Skin)>();
    let edges = edges.iter(&world).filter(|(edge, _)| edge.cell == cell);
    let mut sides: Vec<_> = edges
        .map(|(edge, skin)| (skin.0 == cell, edge.side))
        .collect();
    sides.sort_by_key(|&(_, side)| Side::ALL.iter().position(|&other| other == side));
    assert!(sides.iter().all(|&(is_own, _)| is_own));
    sides.into_iter().map(|(_, side)| side).collect()
}

/// `RunRegenSides`: the open edges of the new block come in 5 frames, and the edge of
/// the neighbour goes the same way back.
#[test]
fn the_edges_change_in_5_frames() {
    let (home, neighbour) = ((COL, 3), (COL + 1, 3));
    let mut app = flesh_and(&[home, neighbour], &[]);
    hit(&mut app, home, 5);
    wait_until(&mut app, "it is whole", |app| is_whole(app, home));
    let is_hidden = |app: &App, side| grid(app).flesh.is_fading_in((COL as i32, 3), side);
    assert!(is_hidden(&app, Side::Top) && !is_hidden(&app, Side::Right));
    assert_eq!(edges_drawn(&app, home), []);
    app.world_mut().resource_mut::<TerrainDirty>().0 = false;

    let mut mine: Pictures = vec![];
    let mut other: Pictures = vec![];
    let mut frames = 0;
    while is_hidden(&app, Side::Top) {
        mine.extend(pictures(&mut app, home));
        other.extend(pictures(&mut app, neighbour));
        step_app(&mut app, PlayerInput::default());
        frames += 1;
    }
    assert!((frames as f32 / 60.0 - 0.36).abs() < 0.08, "{frames}");
    // The edges of the set take their place. The rim above has no blood to grow.
    let sides = [Side::Bottom, Side::Left];
    assert_eq!(edges_drawn(&app, home), sides);
    assert!(app.world().resource::<TerrainDirty>().0);
    assert_eq!(pictures(&mut app, home), []);
    assert_eq!(pictures(&mut app, neighbour), []);

    let frames_of = |all: &Pictures, side, place: Vec2, turn: f32| {
        let mut rows = vec![];
        for &(edge, rect, at, angle) in all {
            if edge == Some(side) {
                assert_eq!((rect.min.x, rect.size()), (272.0, Vec2::new(16.0, 5.0)));
                assert!(at.distance(place) < 0.01 && (angle.abs() - turn.abs()).abs() < 0.01);
                assert!(turn == PI || angle * turn >= 0.0);
                rows.push(rect.min.y / 5.0);
            }
        }
        rows.dedup();
        rows
    };
    let comes = [0.0, 1.0, 2.0, 3.0, 4.0];
    assert_eq!(frames_of(&mine, Side::Top, Vec2::new(0.0, 7.5), 0.0), comes);
    assert_eq!(
        frames_of(&mine, Side::Bottom, Vec2::new(0.0, -7.5), PI),
        comes
    );
    assert_eq!(
        frames_of(&mine, Side::Left, Vec2::new(-7.5, 0.0), PI / 2.0),
        comes
    );
    assert_eq!(frames_of(&mine, Side::Right, Vec2::ZERO, 0.0), []);
    // At first the last picture stands for the edge of the set.
    let goes = [4.0, 3.0, 2.0, 1.0, 0.0];
    assert_eq!(
        frames_of(&other, Side::Left, Vec2::new(-7.5, 0.0), PI / 2.0),
        goes
    );
    assert!(other.iter().all(|part| part.0 == Some(Side::Left)));
}

#[test]
fn the_new_edges_go_with_their_block() {
    let home = (COL, 3);
    let mut app = flesh_and(&[home, (COL + 1, 3)], &[]);
    lose(&mut app, home);
    wait_until(&mut app, "it is whole", |app| is_whole(app, home));
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_ne!(pictures(&mut app, home), []);
    lose(&mut app, home);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert_eq!(pictures(&mut app, home), []);
}

/// `EffectsDestroyed`.
#[test]
fn flesh_flies_apart_in_red() {
    let mut app = flesh_and(&[(COL, TOP), (COL + 3, 5)], &[]);
    shown(&mut app, RED);
    hit(&mut app, (COL, TOP), 4);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert_eq!(shown(&mut app, RED), Shown::default());
    app.world_mut().resource_mut::<TerrainDirty>().0 = false;
    // No dust and no sound of a stone.
    let result = hit(&mut app, (COL, TOP), 1);
    assert_eq!(result, CellDamageResult::IgnitedBarrel);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert!(app.world().resource::<TerrainDirty>().0);
    let burst = shown(&mut app, RED);
    let ways: Vec<_> = burst.gushes.iter().map(|vel| vel.x.signum()).collect();
    assert_eq!((ways, burst.jets.len()), (vec![-1.0, 1.0], 2));
    let at = centre((COL, TOP)) + Vec2::new(0.0, 6.0);
    assert_eq!(burst.bits, [(Bits::Flesh, at, 25.0)]);
    let slime = [(30.0, 2), (30.0, 2), (35.0, 2), (35.0, 2), (35.0, 2)];
    assert_eq!(burst.slime, slime);
    assert_eq!((burst.others, burst.sounds), (0, vec![Sfx::FleshBreak]));
}

#[test]
fn flesh_crumbles_in_red_too() {
    let column: Vec<_> = (1..6).map(|y| (COL, y)).collect();
    let mut app = flesh_and(&column, &[]);
    hit(&mut app, (COL, 1), 5);
    run_for(&mut app, 0.02, PlayerInput::default());
    shown(&mut app, RED);
    let left = |app: &App| column.iter().filter(|&&cell| is_whole(app, cell)).count();
    let whole = left(&app);
    wait_until(&mut app, "the next one crumbles", |app| left(app) < whole);
    let next = shown(&mut app, RED);
    assert_eq!((next.gushes.len(), next.bits.len(), next.others), (2, 1, 0));
    assert_eq!(next.sounds, [Sfx::FleshBreak]);
}

/// How high the hero gets from a floor of blocks if he jumps so long after landing.
/// Below 0: he presses Jump so long before it.
fn jump_height(raw: u8, after_landing: f32) -> f32 {
    let mut app = flesh_and(&[], &[2, 3, 4, 5].map(|x| (x, TOP, raw)));
    let floor = TOP as f32 * TILE + 8.0;
    let start = Vec2::new(3.0 * TILE, floor + 30.0);
    place_hero(&mut app, start);
    step_app(&mut app, PlayerInput::default());
    let falls = |app: &mut App| {
        let (feet, grounded, _) = player_state(app);
        let vel = player_full(app).0.vel.y;
        !grounded && (feet.y - floor + vel * -after_landing.min(0.0)) > 0.0
    };
    wait_until(&mut app, "he is there", |app| !falls(app));
    if after_landing > 0.0 {
        run_for(&mut app, after_landing, PlayerInput::default());
    }
    let mut jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        ..default()
    };
    let mut highest = 0.0_f32;
    for _ in 0..90 {
        step_app(&mut app, jump);
        jump.jump_just_pressed = false;
        highest = highest.max(player_state(&mut app).0.y - floor);
    }
    highest
}

/// `graceJumping`: only who jumps again at once is thrown up.
#[test]
fn flesh_and_eggs_throw_the_hero_up() {
    let usual = jump_height(EARTH, 0.5);
    for raw in [ALIEN_FLESH, 26, 42] {
        assert!((jump_height(raw, 0.5) - usual).abs() < 1.0, "{raw}");
        for time in [0.05, -0.05] {
            let high = jump_height(raw, time);
            // `jumpForce * 1.9` against gravity of 1100.
            assert!((105.0..111.0).contains(&high), "{raw} {time}: {high}");
        }
        assert!((jump_height(raw, 0.15) - usual).abs() < 1.0, "{raw}");
    }
    for time in [0.05, -0.05] {
        assert!((jump_height(EARTH, time) - usual).abs() < 1.0);
    }
}

/// A piece in the middle of every cell, and how far it is stretched.
fn stretch(app: &mut App, xs: std::ops::Range<usize>) -> Vec<f32> {
    let mut found = vec![0.0; xs.len()];
    let mut skins = app.world_mut().query::<(&Skin, &Transform)>();
    for (Skin(cell), tf) in skins.iter(app.world()) {
        let bottom = tf.translation.y - tf.scale.y * TILE / 2.0;
        let home = cell.1 as f32 * TILE - TILE / 2.0;
        assert!(
            (bottom - home).abs() < 1e-3,
            "the lower side stays: {bottom}"
        );
        found[cell.0 as usize - xs.start] = tf.scale.y - 1.0;
    }
    found
}

/// When the blocks of columns 1 to 8 begin to move, and how far they are stretched, after a
/// jump from column 5. The blocks are flesh apart from `others`.
fn wave(others: &[(usize, usize, u8)]) -> (Vec<Option<usize>>, Vec<Vec<f32>>) {
    let cols = 1..9_usize;
    let is_flesh = |x: &usize| !others.iter().any(|&(ox, y, _)| (ox, y) == (*x, TOP));
    let flesh: Vec<_> = cols.clone().filter(is_flesh).map(|x| (x, TOP)).collect();
    let mut app = flesh_and(&flesh, others);
    for &(x, y) in &flesh {
        let cell = (x as i32, y as i32);
        let at = centre((x, y));
        let place = Transform::from_xyz(at.x, at.y, 0.0);
        app.world_mut().spawn((Skin(cell), place));
    }
    let at = Vec2::new(5.0 * TILE, TOP as f32 * TILE + 8.0);
    place_hero(&mut app, at);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert!(stretch(&mut app, cols.clone()).iter().all(|&s| s == 0.0));

    let mut input = PlayerInput {
        jump_just_pressed: true,
        ..default()
    };
    let mut frames = vec![];
    for _ in 0..240 {
        step_app(&mut app, input);
        input = PlayerInput::default();
        frames.push(stretch(&mut app, cols.clone()));
    }
    let of = |i: usize| frames.iter().map(|frame| frame[i]).collect::<Vec<_>>();
    let moves: Vec<_> = (0..cols.len()).map(of).collect();
    let start = |all: &Vec<f32>| all.iter().position(|s| s.abs() > 1e-3);
    (moves.iter().map(start).collect(), moves)
}

/// `BounceOn` and `PassTheBounce`: 0.2 s to the next block, and 2 blocks far.
#[test]
fn a_jump_sends_a_wave_through_the_flesh() {
    let (starts, moves) = wave(&[]);
    let is_moved: Vec<_> = starts.iter().map(Option::is_some).collect();
    assert_eq!(
        is_moved,
        [false, false, true, true, true, true, true, false]
    );
    assert!((-0.32..-0.2).contains(&moves[4][0]), "{:?}", moves[4]);
    for (near, far) in [(4, 3), (3, 2), (4, 5), (5, 6)] {
        let wait = (starts[far].unwrap() - starts[near].unwrap()) as f32 / 60.0;
        assert!((wait - 0.2).abs() < 0.04, "{starts:?}");
        // The others start with a rise.
        assert!(moves[far][starts[far].unwrap()] > 0.0);
        let most = |i: usize| moves[i].iter().copied().fold(0.0, f32::max);
        assert!(most(near) > most(far), "{near} {far}");
        assert!((0.1..0.25).contains(&most(near)));
    }
    assert!(moves.iter().all(|all| all.last() == Some(&0.0)));
    // It slows down: 7.5 pi less 9.2.
    let is_high: Vec<_> = moves[4].iter().filter(|&&s| s != 0.0).collect();
    let turns = is_high.windows(2).filter(|s| *s[0] * *s[1] < 0.0).count();
    assert_eq!(turns, 3);
}

/// `topEdge`: a covered block does not move, nor does the wave go through another one.
#[test]
fn other_blocks_stop_the_wave() {
    let (starts, _) = wave(&[(4, TOP, 2), (7, TOP + 1, 2)]);
    let is_moved: Vec<_> = starts.iter().map(Option::is_some).collect();
    assert_eq!(
        is_moved,
        [false, false, false, false, true, true, false, false]
    );
}
