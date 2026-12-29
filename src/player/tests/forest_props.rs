//! The decorations of the forest and of the burning jungle (their `ThemeHolder`s).

use std::collections::HashSet;

use super::barrels::{count, grid, push_until, rolled_to, shelf, wait_until};
use super::city_props::{doodad, pictures};
use super::hanging::furnish_all;
use super::pipes::{hit, works};
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::decor::{Decor, prefabs, sheets, strike_decor, windows};
use crate::doodads::{DoodadSprites, update_falling_blocks};
use crate::level::{BiomeTheme, Doodad};
use crate::terrain::{FallingBlock, RollingBarrel, TYRE, Z_BACKWALL, update_block_collapse};
use crate::vfx::VfxEvent;

const OUTDOOR: u16 = 11;
const INDOOR: u16 = 12;
const BUSH: u16 = 13;
const FENCE: u16 = 22;
const EVIL: u16 = 40;
const WINDOW: u16 = 50;
/// The blocks among the outdoor doodads of the forest: a tyre and crates.
const BLOCKS: [i32; 4] = [0, 1, 4, 5];

fn glade(theme: BiomeTheme, doodads: Vec<Doodad>) -> App {
    let mut app = bro_app(0);
    furnish_all(&mut app, theme as u8, doodads);
    app.init_resource::<DoodadSprites>();
    app.add_systems(Update, strike_decor);
    app
}

fn drain<M: Message>(app: &mut App) -> std::vec::IntoIter<M> {
    let mut messages = app.world_mut().resource_mut::<Messages<M>>();
    messages.drain().collect::<Vec<_>>().into_iter()
}

#[test]
fn the_forest_and_the_burning_jungle_have_props_of_their_own() {
    let look = |theme, (dtype, variation)| {
        let (_, sprite, sheet) =
            pictures(&mut glade(theme, vec![doodad(dtype, variation, 5, 1)])).remove(0);
        (sheet, sprite.rect.unwrap())
    };
    let forest = [
        ((OUTDOOR, 2), "decor/forest_doodads.rgba"),
        ((OUTDOOR, 8), "decor/skullspike2.rgba"),
        ((INDOOR, 1), "decor/forest_doodads.rgba"),
        ((BUSH, 0), "decor/grass_twigs_01.rgba"),
        ((FENCE, 0), "decor/fence.rgba"),
    ];
    let burning = [
        ((INDOOR, 3), "decor/jungle_destructables.rgba"),
        ((BUSH, 0), "decor/bush1_v2.rgba"),
        ((EVIL, 6), "decor/tent.rgba"),
    ];
    let all = [
        (BiomeTheme::Forest, &forest[..]),
        (BiomeTheme::BurningJungle, &burning),
    ];
    for (theme, props) in all {
        for &(prop, sheet) in props {
            let found = look(theme, prop);
            assert_eq!(found.0, sheet, "{theme:?} {prop:?}");
            assert_ne!(found, look(BiomeTheme::Jungle, prop), "{theme:?} {prop:?}");
        }
    }
}

/// A sheet that is not loaded would leave a prop invisible.
#[test]
fn the_sheets_of_all_themes_are_loaded() {
    let loaded = sheets();
    let themes = [
        BiomeTheme::Jungle,
        BiomeTheme::City,
        BiomeTheme::BurningJungle,
        BiomeTheme::Forest,
        BiomeTheme::Hell,
    ];
    for theme in themes {
        let grid = TerrainGrid {
            theme,
            is_city: theme == BiomeTheme::City,
            is_hell: theme == BiomeTheme::Hell,
            ..default()
        };
        let lists = (0..100).filter_map(|dtype| Some((dtype, prefabs(dtype, &grid)?.0)));
        for (dtype, list) in lists {
            for def in list {
                let worn = def.toughness.iter();
                let worn = worn.flat_map(|tough| tough.damaged.into_iter().chain(tough.skeleton));
                let parts = def.layers.iter().map(|layer| layer.sheet);
                let pieces = def.pieces.iter().map(|piece| piece.sheet);
                let bloody = def.grass.iter().flat_map(|grass| grass.bloody);
                let all = worn.chain(parts).chain(pieces).chain(bloody);
                let mut all = all.chain([def.sheet]);
                let missing = all.find(|&sheet| !loaded.contains(sheet));
                assert_eq!(missing, None, "{theme:?} {dtype}");
            }
        }
    }
}

/// No level asks for a variation that is not there.
#[test]
fn every_prop_of_the_forest_levels_is_found() {
    for mission in [13, 15, 18, 19, 24] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let theme = level.biome_theme();
        // A skull that is only a falling piece is hidden (`DoodadPiece.Awake`).
        let is_other = |d: &Doodad| match theme {
            _ if d.dtype != OUTDOOR => false,
            BiomeTheme::Forest => BLOCKS.contains(&d.variation),
            _ => d.variation == 4,
        };
        let is_prop =
            |d: &Doodad| matches!(d.dtype, OUTDOOR | INDOOR | BUSH | FENCE | EVIL | WINDOW);
        let grid = TerrainGrid::from_level(&level);
        let props = level.doodads.iter().filter(|d| is_prop(d));
        let props: Vec<_> = props.filter(|d| !is_other(d)).collect();
        for d in &props {
            let (list, _) = prefabs(d.dtype, &grid).unwrap();
            assert!(
                d.variation < list.len() as i32,
                "{mission}: {} {}",
                d.dtype,
                d.variation
            );
        }
        let all = level.doodads.iter().filter(|d| is_prop(d)).cloned();
        let mut app = glade(theme, all.collect());
        assert_eq!(count::<Decor>(&mut app), props.len(), "{mission}");
    }
}

/// `RustedSign` is at 18, and the rusted cars at 34: the back wall at 17 hides them.
#[test]
fn rust_lies_behind_the_back_wall() {
    let all = [6, 9, 10].map(|variation| doodad(OUTDOOR, variation, variation * 2, 1));
    let mut app = glade(BiomeTheme::Forest, all.into());
    let depths: Vec<f32> = pictures(&mut app).iter().map(|(at, ..)| at.z).collect();
    let [sign, cars @ ..] = &depths[..] else {
        panic!("no sign");
    };
    assert!(*sign < Z_BACKWALL);
    assert_eq!(cars.len(), 2);
    assert!(cars.iter().all(|car| car < sign), "{depths:?}");
}

/// `Doodad Cardboard Pieces` with six shrapnels.
#[test]
fn a_blow_tears_cardboard_boxes() {
    assert_eq!(Bits::Cardboard.cells().len(), 6);
    for (dtype, variation) in [(OUTDOOR, 2), (OUTDOOR, 3), (INDOOR, 0), (INDOOR, 1)] {
        let mut app = glade(BiomeTheme::Forest, vec![doodad(dtype, variation, 7, 1)]);
        let at = pictures(&mut app)[0].0;
        assert!(at.z > Z_BACKWALL, "{at}");
        app.world_mut().write_message(Explosion {
            pos: at.truncate(),
            radius: 12.0,
            damage: 1,
            ..default()
        });
        step_app(&mut app, PlayerInput::default());
        assert_eq!(count::<Decor>(&mut app), 0);
        let bits = |event| match event {
            VfxEvent::Bits { bits, .. } => Some(bits),
            _ => None,
        };
        let torn: Vec<Bits> = drain::<VfxEvent>(&mut app).filter_map(bits).collect();
        assert_eq!(torn, [Bits::Cardboard]);
        assert!(drain::<Sfx>(&mut app).any(|sound| sound == Sfx::MetalBreak));
    }
}

/// `HideTerrain` of the windows in the walls of the factory.
#[test]
fn factory_windows_take_the_place_of_the_wall() {
    let window = || doodad(WINDOW, 0, 4, 2);
    let mut app = glade(BiomeTheme::Forest, vec![window()]);
    let holes = windows(app.world().resource(), &[window()]);
    assert_eq!(holes, HashSet::from([(4, 2), (5, 2), (4, 3), (5, 3)]));
    assert!(pictures(&mut app)[0].0.z < Z_BACKWALL);
}

/// `TyreBlock`, "Doodad Big Crate", and "Doodad Small Crate" 1 and 2.
#[test]
fn a_tyre_and_crates_of_the_forest_are_blocks() {
    let blocks = [(0, 2), (1, 5), (4, 9), (5, 13)].map(|(look, x)| doodad(OUTDOOR, look, x, 1));
    let mut app = glade(BiomeTheme::Forest, blocks.to_vec());
    let row = |app: &App, y: usize| grid(app).cells[y][..16].to_vec();
    let mut low = vec![0; 16];
    low[2] = TYRE;
    for x in [5, 6, 9, 10, 13, 14] {
        low[x] = 18;
    }
    let mut high = vec![0; 16];
    high[5..=6].fill(18);
    assert_eq!((row(&app, 1), row(&app, 2)), (low, high));
    let looks: Vec<usize> = grid(&app).crates.iter().map(|wide| wide.look).collect();
    assert_eq!(looks, [0, 2, 1]);
    assert_eq!(count::<Decor>(&mut app), 0);
    let app = glade(BiomeTheme::Jungle, blocks.to_vec());
    assert_eq!(row(&app, 1), [0; 16]);
}

/// The places in "Goliath" and "Turrets".
#[test]
fn the_levels_have_two_tyres() {
    for (mission, at) in [(24, (60, 36)), (19, (40, 12))] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let grid = TerrainGrid::from_level(&level);
        let rows = grid.cells.iter().enumerate();
        let tyres = rows.flat_map(|(y, row)| {
            let is_tyre = |&(_, raw): &(usize, &u8)| *raw == TYRE;
            row.iter()
                .enumerate()
                .filter(is_tyre)
                .map(move |(x, _)| (x, y))
        });
        assert_eq!(tyres.collect::<Vec<_>>(), [at], "{mission}");
    }
}

/// `CrateBlock` with `health` 10, "Metal Shrapnel", and "SoundHolder Tyre".
#[test]
fn a_tyre_breaks_like_a_crate() {
    let mut app = works(&[(10, 5, TYRE), (10, 4, 1)]);
    let fall = update_falling_blocks
        .after(update_block_collapse)
        .before(update_barrel_explosions);
    app.add_systems(Update, fall);
    hit(&mut app, (10, 5), 9);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(grid(&app).cells[5][10], TYRE);
    drain::<VfxEvent>(&mut app);
    drain::<Sfx>(&mut app);
    let is_broken = |app: &mut App| {
        let is_metal =
            |e: &VfxEvent| matches!(e, VfxEvent::Bits { bits, .. } if *bits == Bits::Metal);
        let is_heard = drain::<Sfx>(app).any(|sound| sound == Sfx::TileBreakWood);
        drain::<VfxEvent>(app).any(|e| is_metal(&e)) && is_heard
    };
    let mut other = works(&[(10, 1, TYRE)]);
    hit(&mut other, (10, 1), 10);
    step_app(&mut other, PlayerInput::default());
    assert_eq!(grid(&other).cells[1][10], 0);
    assert!(is_broken(&mut other));
    // `collapseOnLand`.
    hit(&mut app, (10, 4), 9);
    wait_until(&mut app, "it falls", |app| count::<FallingBlock>(app) == 1);
    wait_until(&mut app, "it lands", |app| count::<FallingBlock>(app) == 0);
    assert!(is_broken(&mut app));
    assert_eq!(grid(&app).cells[1][10], 0);
}

#[test]
fn a_tyre_can_be_pushed_and_shot_on_its_way() {
    let mut app = shelf(TYRE, 5, 0, |_| {});
    push_until(&mut app, "it rolls", rolled_to(5, TYRE));
    push_until(&mut app, "it falls", |app| count::<FallingBlock>(app) == 1);
    let mut app = shelf(TYRE, 20, 0, |_| {});
    app.init_resource::<DoodadSprites>();
    app.add_message::<VfxEvent>();
    push_until(&mut app, "it rolls", |app| count::<RollingBarrel>(app) == 1);
    let world = app.world_mut();
    let mut rolling = world.query_filtered::<&Transform, With<RollingBarrel>>();
    let at = *rolling.single(world).unwrap();
    let bullet = Bullet {
        vel: Vec2::ZERO,
        life: 0.5,
        anim_time: 0.0,
        def: bro_defs::BROS[0].projectile,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    world.spawn((bullet, Sprite::default(), at));
    let is_metal = |e| matches!(e, VfxEvent::Bits { bits, .. } if bits == Bits::Metal);
    wait_until(&mut app, "it breaks", |app| {
        drain::<VfxEvent>(app).any(is_metal)
    });
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
}
