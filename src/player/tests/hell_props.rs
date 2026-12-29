//! The decorations of Hell (`ThemeHolder` of Hell).

use std::collections::HashSet;

use super::city_props::{doodad, pictures};
use super::hanging::furnish;
use super::*;
use crate::assets::decor_prefabs::{Bits, HELICOPTER_WRECK, HELL_GULL, SKULL_HEAPS, WRECK_SMOKE};
use crate::cars::{Car, run_cars};
use crate::cross::Gull;
use crate::decor::{TREE_DEPTH, layer, perch_gulls, prefabs, spawn_decor, strike_decor, windows};
use crate::doodads::DoodadSprites;
use crate::hell_air::{Mote, run_emitters};
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::ParallaxCamera;
use crate::skulls::{SkullHeap, strike_heaps};
use crate::terrain::{Z_BACKWALL, Z_TERRAIN};
use crate::vfx::VfxEvent;

const BUSH: u16 = 13;
const TREE: u16 = 14;
const FENCE: u16 = 22;
const WINDOW: u16 = 51;
const SKULL_PILE: (u16, i32) = (53, 3);
const WRECK: (u16, i32) = (56, 15);
/// Where the pile and the wreck of these tests are.
const COL: i32 = 12;
/// `Skull Pile Base 1`, over the cell of the pile.
const HEAP: Vec2 = Vec2::new(COL as f32 * TILE, TILE - 5.5);

fn place(app: &mut App, theme: BiomeTheme, doodads: Vec<Doodad>) {
    for doodad in doodads {
        furnish(app, theme as u8, doodad);
    }
}

fn yard(theme: BiomeTheme, doodads: Vec<Doodad>) -> App {
    let mut app = bro_app(0);
    place(&mut app, theme, doodads);
    app.init_resource::<DoodadSprites>();
    app.add_systems(Update, (strike_decor, strike_heaps, run_cars, run_emitters));
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn dig(app: &mut App, row: usize, cols: impl IntoIterator<Item = usize>) {
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    cols.into_iter().for_each(|col| grid.cells[row][col] = 0);
}

#[test]
fn hell_has_fences_and_windows_of_its_own() {
    let all = || {
        let fences = [doodad(FENCE, 0, 2, 1), doodad(FENCE, 1, 6, 1)];
        fences.into_iter().chain([doodad(WINDOW, 3, 10, 3)])
    };
    let sheets = |theme| {
        let pictures = pictures(&mut yard(theme, all().collect())).into_iter();
        pictures.map(|(.., sheet)| sheet).collect::<Vec<_>>()
    };
    let hell = [
        "decor/hell_roof_fence_elements.rgba",
        "decor/hell_picket_fence.rgba",
        "decor/cathedral_windows.rgba",
    ];
    assert_eq!(sheets(BiomeTheme::Hell), hell);
    let jungle = sheets(BiomeTheme::Jungle);
    assert_eq!(jungle.len(), 3);
    assert!(jungle[..2].iter().all(|sheet| !hell.contains(sheet)));
}

/// `HideTerrain` of the windows in the stone walls: the wall is at 17, the windows
/// are at 23.5.
#[test]
fn windows_in_stone_take_the_place_of_the_wall() {
    for theme in [BiomeTheme::Hell, BiomeTheme::Jungle] {
        let window = doodad(WINDOW, 0, 4, 2);
        let mut app = yard(theme, vec![window]);
        let holes = windows(app.world().resource(), &[doodad(WINDOW, 0, 4, 2)]);
        assert_eq!(holes, HashSet::from([(4, 2), (5, 2), (4, 3), (5, 3)]));
        assert!(pictures(&mut app)[0].0.z < Z_BACKWALL, "{theme:?}");
    }
}

/// The bushes are at 43.5, the trees at 45.
#[test]
fn bushes_grow_between_the_back_wall_and_the_trees() {
    let mut app = yard(BiomeTheme::Jungle, vec![doodad(BUSH, 0, 4, 1)]);
    let bush = pictures(&mut app)[0].0.z;
    assert!(
        (layer(TREE_DEPTH) + 0.02..Z_BACKWALL).contains(&bush),
        "{bush}"
    );
}

/// The trees of Hell have the sheet `SeaGull Hell`, and those of the burning jungle
/// have no seagulls.
#[test]
fn seagulls_of_hell_sit_in_the_trees() {
    let trees: Vec<_> = (0..20).map(|col| doodad(TREE, col, col, 1)).collect();
    let mut images = Assets::<Image>::default();
    let (black, white) = (images.add(Image::default()), images.add(Image::default()));
    let sprites = DoodadSprites {
        seagull: white.clone(),
        decor: [(HELL_GULL, black.clone())].into_iter().collect(),
        ..default()
    };
    let gulls = |theme| {
        let mut world = World::new();
        perch_gulls(&mut world.commands(), &sprites, theme, &trees);
        world.flush();
        let mut gulls = world.query_filtered::<&Sprite, With<Gull>>();
        let looks = gulls.iter(&world).map(|gull| gull.image.clone());
        looks.collect::<Vec<_>>()
    };
    for (theme, look) in [(BiomeTheme::Hell, black), (BiomeTheme::Jungle, white)] {
        let gulls = gulls(theme);
        assert!((5..40).contains(&gulls.len()), "{theme:?}: {}", gulls.len());
        assert!(gulls.iter().all(|gull| *gull == look), "{theme:?}");
    }
    assert!(gulls(BiomeTheme::BurningJungle).is_empty());
}

/// No level asks for a variation that is not there.
#[test]
fn every_prop_of_the_hell_levels_is_found() {
    for mission in [14, 16, 22, 23] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let is_decor = |d: &Doodad| matches!(d.dtype, BUSH | FENCE | 40 | WINDOW);
        let props: Vec<_> = level.doodads.into_iter().filter(is_decor).collect();
        let grid = TerrainGrid {
            is_hell: true,
            ..default()
        };
        for d in &props {
            let (list, _) = prefabs(d.dtype, &grid).unwrap();
            let is_known = (0..list.len() as i32).contains(&d.variation);
            assert!(is_known, "{} {} at {}, {}", d.dtype, d.variation, d.x, d.y);
        }
        let mut app = bro_app(0);
        let world = app.world_mut();
        spawn_decor(
            &mut world.commands(),
            &DoodadSprites::default(),
            &grid,
            &props,
        );
        world.flush();
        assert_eq!(pictures(&mut app).len(), props.len());
    }
}

fn pile() -> App {
    let (dtype, variation) = SKULL_PILE;
    yard(BiomeTheme::Hell, vec![doodad(dtype, variation, COL, 1)])
}

fn heaps(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut heaps = world.query_filtered::<&Transform, With<SkullHeap>>();
    let mut heaps: Vec<f32> = heaps.iter(world).map(|tf| tf.translation.x).collect();
    heaps.sort_by(f32::total_cmp);
    heaps
}

fn skulls(app: &mut App) -> Vec<Vec3> {
    let world = app.world_mut();
    let mut skulls = world.query::<(&Transform, &ChildOf)>();
    let skulls = skulls.iter(world).map(|(tf, heap)| {
        let heap = world.get::<Transform>(heap.parent()).unwrap();
        heap.translation + tf.translation
    });
    skulls.collect()
}

/// The single bits of the next frames with their places and speeds.
fn bits(app: &mut App, seconds: f32, each: impl Fn(&mut App)) -> Vec<(Bits, Vec2, Vec2)> {
    let mut bits = vec![];
    for _ in 0..(seconds * 60.0).round() as usize {
        each(app);
        wait(app, 1.0 / 60.0);
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        bits.extend(events.drain().filter_map(|event| match event {
            VfxEvent::Bit { bits, pos, vel, .. } => Some((bits, pos, vel)),
            _ => None,
        }));
    }
    bits
}

/// `DoodadSkullPile`: four heaps from the cell on the left to the second one on the
/// right, before the units.
#[test]
fn a_pile_of_skulls_has_four_heaps() {
    let mut app = pile();
    let cols = [-1.0, 0.0, 1.0, 2.0].map(|col| (COL as f32 + col) * TILE);
    assert_eq!(heaps(&mut app), cols);
    let all: usize = SKULL_HEAPS.iter().map(|heap| heap.skulls.len()).sum();
    let skulls = skulls(&mut app);
    assert_eq!(skulls.len(), all);
    assert!(skulls.iter().all(|skull| skull.z > Z_PLAYER));
}

/// `Awake`: `Map.GetBlock`.
#[test]
fn there_is_no_heap_in_a_block() {
    let mut app = bro_app(0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][COL as usize + 1] = 1;
    let (dtype, variation) = SKULL_PILE;
    let pile = doodad(dtype, variation, COL, 1);
    place(&mut app, BiomeTheme::Hell, vec![pile]);
    let cols = [-1.0, 0.0, 2.0].map(|col| (COL as f32 + col) * TILE);
    assert_eq!(heaps(&mut app), cols);
}

/// `PopOffSkull`: once in 0.2 s, `skullpPopOffChance` is 0.5, and the highest skull
/// is the first. The pile stays.
#[test]
fn blows_throw_the_skulls_off_a_pile() {
    let mut app = pile();
    let before = skulls(&mut app);
    let highest = before
        .iter()
        .filter(|skull| (skull.x - HEAP.x).abs() < 9.0)
        .map(|skull| skull.y)
        .fold(f32::MIN, f32::max);
    let blast = |app: &mut App| {
        let blast = Explosion {
            pos: HEAP,
            radius: 1.0,
            damage: 1,
            ..default()
        };
        app.world_mut().write_message(blast);
    };
    let bits = bits(&mut app, 4.0, blast);
    let of = |kind| bits.iter().filter(move |(bits, ..)| *bits == kind);
    // The blast reaches the heaps next to it too.
    let blows = 3 * 19..=3 * 20;
    assert!(blows.contains(&of(Bits::Bone).count()), "{}", bits.len());
    assert!(
        of(Bits::Bone).all(|(.., vel)| vel.x.abs() <= 25.0 && (100.0..=180.0).contains(&vel.y))
    );
    let thrown = of(Bits::HeapSkull).count();
    assert!((12..=45).contains(&thrown), "{thrown}");
    assert!(of(Bits::HeapSkull).all(|(.., vel)| (50.0..=90.0).contains(&vel.y)));
    let first = of(Bits::HeapSkull).find(|(_, pos, _)| (pos.x - HEAP.x).abs() < 9.0);
    assert_eq!(first.unwrap().1.y, highest);
    assert_eq!(skulls(&mut app).len(), before.len() - thrown);
    assert_eq!(heaps(&mut app).len(), 4);
}

/// `DropGibs`: every skull flies, and five bones.
#[test]
fn a_heap_falls_to_pieces_with_its_ground() {
    let mut app = pile();
    let before = skulls(&mut app).len();
    dig(&mut app, 0, [COL as usize + 2]);
    let bits = bits(&mut app, 0.1, |_| ());
    let cols = [-1.0, 0.0, 1.0].map(|col| (COL as f32 + col) * TILE);
    assert_eq!(heaps(&mut app), cols);
    let of = |kind| bits.iter().filter(move |(bits, ..)| *bits == kind);
    assert_eq!(of(Bits::Bone).count(), 5);
    assert_eq!(of(Bits::HeapSkull).count(), before - skulls(&mut app).len());
    // `gibForce` + 30.
    let is_up = |vel: &Vec2| vel.x.abs() <= 48.0 && (0.0..=60.0).contains(&vel.y);
    assert!(of(Bits::HeapSkull).all(|(.., vel)| is_up(vel)), "{bits:?}");
    assert!(of(Bits::HeapSkull).any(|(.., vel)| vel.y > 30.0));
}

/// The columns below the wreck.
const BED: std::ops::RangeInclusive<usize> = COL as usize - 2..=COL as usize + 2;

/// The wreck in row 6 on a ledge over the floor.
fn wreck() -> App {
    let (dtype, variation) = WRECK;
    let mut app = bro_app(0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[5][BED].fill(1);
    let wreck = doodad(dtype, variation, COL, 6);
    place(&mut app, BiomeTheme::Hell, vec![wreck]);
    app.init_resource::<DoodadSprites>();
    app.add_systems(Update, (run_cars, run_emitters).chain());
    let camera = Transform::from_xyz(COL as f32 * TILE, 6.0 * TILE, 0.0);
    app.world_mut().spawn((ParallaxCamera, camera));
    app
}

fn wreck_look(app: &mut App) -> (Vec3, Rect) {
    let world = app.world_mut();
    let mut wreck = world.query_filtered::<(&Transform, &Sprite), With<Car>>();
    let (tf, sprite) = wreck.single(world).unwrap();
    (tf.translation, sprite.rect.unwrap())
}

/// `Crashed Helicopter Doodad`: 30000 of health, and it does not explode.
#[test]
fn the_wreck_of_a_helicopter_stays_as_it_is() {
    let mut app = wreck();
    let before = wreck_look(&mut app);
    let behind = Z_BACKWALL..Z_TERRAIN;
    assert!(behind.contains(&before.0.z), "{before:?}");
    assert_eq!(
        before.0.truncate(),
        Vec2::new(COL as f32, 6.0) * TILE + 20.0 * Vec2::Y
    );
    let blast = Explosion {
        pos: before.0.truncate(),
        radius: 8.0,
        damage: 500,
        ..default()
    };
    app.world_mut().write_message(blast);
    wait(&mut app, 0.5);
    assert_eq!(wreck_look(&mut app), before);
    dig(&mut app, 5, BED);
    for _ in 0..90 {
        wait(&mut app, 1.0 / 60.0);
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        let is_blast = |event| matches!(event, VfxEvent::Explosion { .. });
        assert!(!events.drain().any(is_blast));
    }
    let fallen = before.0 - Vec3::Y * 5.0 * TILE;
    assert_eq!(wreck_look(&mut app), (fallen, before.1), "in row 1");
}

/// `FireSpawner`: a flame every 0.04 s within 20 px, and three kinds of smoke, two of
/// them behind the wreck.
#[test]
fn the_wreck_burns_and_smokes_where_it_lies() {
    let mut app = wreck();
    let (at, _) = wreck_look(&mut app);
    let mut flames = vec![];
    for _ in 0..60 {
        wait(&mut app, 1.0 / 60.0);
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        flames.extend(events.drain().filter_map(|event| match event {
            VfxEvent::BackFlame { pos } => Some(pos),
            _ => None,
        }));
    }
    assert!((23..=26).contains(&flames.len()), "{}", flames.len());
    let reach = |flame: &Vec2| (*flame - at.truncate()).abs().max_element();
    assert!(flames.iter().all(|flame| reach(flame) <= 20.0));
    assert!(flames.iter().any(|flame| reach(flame) > 10.0));

    let world = app.world_mut();
    let mut motes = world.query_filtered::<(&Transform, &Sprite), With<Mote>>();
    let puffs = motes
        .iter(world)
        .filter(|(_, sprite)| sprite.rect.is_some());
    let puffs: Vec<Vec3> = puffs.map(|(tf, _)| tf.translation).collect();
    let cell = at.truncate() - Vec2::from(HELICOPTER_WRECK.cell.at);
    for (i, (from, pause, _)) in WRECK_SMOKE.iter().enumerate() {
        let from = cell + Vec2::from(*from);
        // They have not been moved here.
        let of = puffs.iter().filter(|puff| {
            let away = (puff.truncate() - from).abs();
            away.max_element() <= 6.0
        });
        let of: Vec<&Vec3> = of.collect();
        let expected = 1.0 / pause;
        assert!(
            (of.len() as f32 - expected).abs() <= 1.5,
            "{i}: {}",
            of.len()
        );
        assert!(of.iter().all(|puff| (puff.z < at.z) == (i < 2)), "{i}");
    }

    dig(&mut app, 5, BED);
    wait(&mut app, 1.5);
    app.world_mut().resource_mut::<Messages<VfxEvent>>().clear();
    wait(&mut app, 0.05);
    let events = app.world().resource::<Messages<VfxEvent>>();
    let mut cursor = events.get_cursor();
    let flame = cursor.read(events).find_map(|event| match event {
        VfxEvent::BackFlame { pos } => Some(pos.y),
        _ => None,
    });
    assert!(flame.unwrap() < at.y - 40.0, "its fire has fallen with it");
}

#[test]
fn a_melee_throws_a_skull_off_a_pile() {
    let furnish = || {
        let mut app = pile();
        wait(&mut app, 0.3);
        app
    };
    assert_melee_strikes(furnish, HEAP, Vec2::splat(8.0), |app| {
        let events = app.world().resource::<Messages<VfxEvent>>();
        let is_bone = |event: &VfxEvent| matches!(event, VfxEvent::Bit { bits: Bits::Bone, pos, .. } if pos.x == HEAP.x);
        events.iter_current_update_messages().any(is_bone)
    });
}
