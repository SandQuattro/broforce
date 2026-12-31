//! The decorations of the City (`ThemeHolder` of the City, `sharedObjectsReference`).

use super::barrels::count;
use super::hanging::{furnish, hall};
use super::*;
use crate::blood_pool::{Blood, Flotsam, float_trash, ripple_blood};
use crate::cars::Car;
use crate::cross::Gull;
use crate::decor::{Decor, prefabs, spawn_decor, strike_decor};
use crate::doodads::DoodadSprites;
use crate::level::Doodad;
use crate::stains::{Stain, stain_blocks};
use crate::terrain::{Z_BACKWALL, Z_TERRAIN};

const CITY: u8 = 1;
const OUTDOOR: u16 = 11;
const INDOOR: u16 = 12;
const FENCE: u16 = 22;
const GRASS: u16 = 53;
const WINDOW: u16 = 85;
const REFUGEES: u16 = 92;

pub(super) fn doodad(dtype: u16, variation: i32, x: i32, y: i32) -> Doodad {
    Doodad {
        x,
        y,
        dtype,
        variation,
    }
}

/// A floor of stone in row 0 with the decorations on it.
fn street(is_city: bool, doodads: &[Doodad]) -> App {
    let mut app = bro_app(0);
    let world = app.world_mut();
    world.resource_mut::<TerrainGrid>().is_city = is_city;
    decorate(world, doodads);
    app.add_systems(Update, strike_decor);
    app
}

fn decorate(world: &mut World, doodads: &[Doodad]) {
    let grid = world.resource::<TerrainGrid>().clone();
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, doodads);
    world.flush();
}

/// The decorations from the left to the right.
pub(super) fn pictures(app: &mut App) -> Vec<(Vec3, Sprite, &'static str)> {
    let world = app.world_mut();
    let mut all = world.query::<(&Transform, &Sprite, &Decor)>();
    let all = all.iter(world);
    let mut all: Vec<_> = all
        .map(|(tf, sprite, decor)| (tf.translation, sprite.clone(), decor.sheet()))
        .collect();
    all.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    all
}

#[test]
fn the_city_has_decorations_of_its_own() {
    let all = [
        doodad(OUTDOOR, 3, 2, 1),
        doodad(INDOOR, 1, 6, 1),
        doodad(FENCE, 3, 10, 1),
    ];
    let sheets = |is_city| {
        let pictures = pictures(&mut street(is_city, &all));
        pictures
            .into_iter()
            .map(|(.., sheet)| sheet)
            .collect::<Vec<_>>()
    };
    let city = [
        "decor/city_signs.rgba",
        "decor/city_randomdoodads.rgba",
        "decor/fence_refugee.rgba",
    ];
    assert_eq!(sheets(true), city);
    assert!(sheets(false).iter().all(|sheet| !city.contains(sheet)));
}

/// `Map.PlaceDoodad` counts the props of the refugees from the third on.
#[test]
fn the_refugees_have_their_boxes() {
    let mut app = street(true, &[doodad(REFUGEES, 34, 5, 1)]);
    let (_, sprite, sheet) = pictures(&mut app).remove(0);
    assert_eq!(sheet, "decor/refugeeprops_01.rgba");
    assert_eq!(sprite.rect.unwrap().min, Vec2::new(47.0, 80.0));
}

#[test]
fn a_pipe_on_the_left_is_mirrored_and_a_vent_below_is_upside_down() {
    let all = [
        doodad(OUTDOOR, 2, 2, 1),
        doodad(OUTDOOR, 3, 6, 1),
        doodad(INDOOR, 9, 10, 1),
    ];
    let pictures = pictures(&mut street(true, &all));
    let turns = pictures.iter().map(|(_, sprite, _)| sprite);
    let turns: Vec<_> = turns.map(|sprite| (sprite.flip_x, sprite.flip_y)).collect();
    assert_eq!(turns, [(true, false), (false, false), (false, true)]);
}

/// The lamp of a street lamp is before its post.
#[test]
fn the_parts_of_a_decoration_go_with_it() {
    let mut app = street(true, &[doodad(OUTDOOR, 4, 5, 1)]);
    let post = pictures(&mut app)[0].0;
    let world = app.world_mut();
    let mut lamps = world.query_filtered::<(Entity, &Transform, &Sprite), With<ChildOf>>();
    let (lamp, tf, sprite) = lamps.single(world).unwrap();
    assert_eq!(sprite.rect.unwrap(), Rect::new(4.0, 0.0, 20.0, 16.0));
    let at = post + tf.translation;
    assert_eq!(at.truncate(), Vec2::new(5.0 * TILE - 10.0, TILE + 64.0));
    assert!(tf.translation.z > 0.0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][5] = 0;
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(app.world().get_entity(lamp).is_err());
}

/// `attachToTopAsWell`, `attachToSides`.
#[test]
fn a_ceiling_lamp_falls_with_the_ceiling_and_a_camera_with_its_wall() {
    let mut app = bro_app(0);
    let world = app.world_mut();
    let mut grid = world.resource_mut::<TerrainGrid>();
    grid.is_city = true;
    grid.cells[7][3] = 1;
    grid.cells[6][9] = 1;
    decorate(world, &[doodad(INDOOR, 15, 3, 6), doodad(OUTDOOR, 9, 8, 6)]);
    app.add_systems(Update, strike_decor);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(pictures(&mut app).len(), 2);
    app.world_mut().resource_mut::<TerrainGrid>().cells[7][3] = 0;
    run_for(&mut app, 0.1, PlayerInput::default());
    let left = pictures(&mut app);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].2, "decor/camera_anim.rgba");
    app.world_mut().resource_mut::<TerrainGrid>().cells[6][9] = 0;
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(pictures(&mut app).is_empty());
}

/// The back wall is at 17, the windows at 23.5, and the fences behind the houses
/// at 30.
#[test]
fn windows_and_fences_stand_behind_the_back_wall() {
    let all = [
        doodad(WINDOW, 0, 2, 3),
        doodad(OUTDOOR, 0, 8, 1),
        doodad(OUTDOOR, 8, 14, 1),
    ];
    let depths: Vec<f32> = pictures(&mut street(true, &all))
        .iter()
        .map(|(at, ..)| at.z)
        .collect();
    let [window, fence, billboard] = depths[..] else {
        panic!("{depths:?}");
    };
    assert!(fence < window && window < Z_BACKWALL, "{depths:?}");
    assert!((Z_BACKWALL..Z_TERRAIN).contains(&billboard), "{billboard}");
}

/// `chanceToSpawn` is 0.33 for the two seats of a fence.
#[test]
fn seagulls_sit_on_the_fences() {
    let fences: Vec<_> = (0..20).map(|i| doodad(OUTDOOR, 0, i * 2, 1)).collect();
    let mut app = street(true, &fences);
    let world = app.world_mut();
    let mut gulls = world.query::<(&Gull, &Transform)>();
    let heights: Vec<f32> = gulls.iter(world).map(|(_, tf)| tf.translation.y).collect();
    assert!((6..20).contains(&heights.len()), "{}", heights.len());
    let seat = TILE + 19.18 + 8.0;
    assert!(heights.iter().all(|y| (y - seat).abs() < 0.01));
}

/// No level asks for a variation that is not there.
#[test]
fn every_prop_of_the_city_levels_is_found() {
    for mission in [12, 20, 25, 26, 27] {
        let level = crate::level::load_mission_level(&local_assets_dir(), mission);
        let props = level
            .doodads
            .into_iter()
            .filter(|d| matches!(d.dtype, 11 | 12 | 22 | 76 | 77 | 85 | 92));
        let props: Vec<_> = props.collect();
        let city = TerrainGrid {
            is_city: true,
            ..default()
        };
        for d in &props {
            let (dtype, variation) = (d.dtype, d.variation);
            let (list, _) = prefabs(dtype, &city).unwrap();
            let last = list.len() as i32 + if dtype == REFUGEES { 3 } else { 0 };
            assert!(variation < last, "{dtype} {variation} at {}, {}", d.x, d.y);
        }
        // The containers are blocks, and the barbed wire is a trap.
        let is_other = |d: &&Doodad| match d.dtype {
            INDOOR => matches!(d.variation, 16 | 17),
            FENCE => d.variation == 1,
            _ => false,
        };
        let others = props.iter().filter(is_other).count();
        let mut app = street(true, &props);
        let found = pictures(&mut app).len() + count::<Car>(&mut app);
        assert_eq!(found, props.len() - others);
    }
}

/// Pools in the columns from 5 on between two walls.
fn sewer(variation: i32, pools: i32) -> App {
    let mut app = hall(0, None);
    let cells = &mut app.world_mut().resource_mut::<TerrainGrid>().cells[1];
    cells[4] = 1;
    cells[5 + pools as usize] = 1;
    for x in 5..5 + pools {
        furnish(&mut app, CITY, doodad(GRASS, variation, x, 1));
    }
    app.add_systems(Update, (ripple_blood, float_trash, stain_blocks).chain());
    app
}

/// The heights of the trash over the floor from the left to the right.
fn trash(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut trash = world.query_filtered::<(&Transform, &ChildOf), With<Flotsam>>();
    let mut trash: Vec<Vec2> = trash
        .iter(world)
        .map(|(tf, pool)| {
            let pool = world.get::<Transform>(pool.parent()).unwrap();
            assert!(tf.translation.z < 0.0, "it swims in the water");
            (pool.translation + tf.translation).truncate()
        })
        .collect();
    trash.sort_by(|a, b| a.x.total_cmp(&b.x));
    trash.into_iter().map(|at| at.y - TILE * 0.5).collect()
}

/// `FluidType.Sewerage` leaves no blood on the block below.
#[test]
fn the_sewers_are_full_of_sewage() {
    let mut app = sewer(2, 2);
    run_for(&mut app, 0.2, PlayerInput::default());
    let world = app.world_mut();
    assert_eq!(world.query::<&Blood>().iter(world).count(), 8);
    assert_eq!(world.query::<&Stain>().iter(world).count(), 0);
    assert!(trash(&mut app).is_empty());
}

/// `floatingObjects`, `ChanceToSpawn`: 0.9 for each of the four.
#[test]
fn trash_goes_down_with_the_sewage() {
    let mut app = sewer(3, 8);
    run_for(&mut app, 0.2, PlayerInput::default());
    let full = trash(&mut app);
    assert!((22..32).contains(&full.len()), "{}", full.len());
    assert!(full.iter().all(|y| (9.0..=11.0).contains(y)), "{full:?}");
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][4] = 0;
    run_for(&mut app, 4.0, PlayerInput::default());
    let low = trash(&mut app);
    for (full, low) in full.iter().zip(&low) {
        assert!((full - low - 7.2).abs() < 0.1, "{full} {low}");
    }
}

/// They are blocks (`FallingBlock`), and the terrain draws them.
#[test]
fn containers_are_no_decorations() {
    let all = [doodad(INDOOR, 16, 3, 1), doodad(INDOOR, 17, 8, 1)];
    assert!(pictures(&mut street(true, &all)).is_empty());
}

/// `DoodadBloodPool.CreateBloodOnDeath` + `DamageOptional` (`BloodColor.Sewerage`):
/// collapsing or shot sewage pools splash brown `PoopBit` drops without staining blocks.
#[test]
fn sewage_pools_splash_drops_on_shot_and_floor_collapse_without_stains() {
    let mut app = sewer(2, 2);
    app.init_resource::<crate::vfx::VfxSprites>();
    app.add_systems(
        Update,
        (crate::gore::spawn_gore, crate::gore::fly_drops)
            .chain()
            .after(ripple_blood),
    );
    // Bullet passing through the pool splashes brown sewage drops.
    let shot = app
        .world_mut()
        .spawn((
            Transform::from_xyz(5.0 * TILE, TILE, 0.0),
            crate::player::Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 1.0,
                anim_time: 0.0,
                def: crate::assets::bro_defs::BROS[0].projectile,
                pierce_left: 0,
                hit_cooldown: 0.0,
            },
        ))
        .id();
    run_for(&mut app, 0.1, PlayerInput::default());
    app.world_mut().despawn(shot);
    let shot_drops: usize = app
        .world_mut()
        .query::<&crate::gore::BloodDrop>()
        .iter(app.world())
        .filter(|d| d.is_sewage)
        .count();
    assert!(
        shot_drops >= 8,
        "shooting a City sewage pool must spawn sewage splash drops (got {shot_drops})"
    );
    // Breaking the floor beneath column 6 bursts the sewage pool pieces into drops.
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][6] = 0;
    run_for(&mut app, 0.2, PlayerInput::default());
    let total_drops: usize = app
        .world_mut()
        .query::<&crate::gore::BloodDrop>()
        .iter(app.world())
        .filter(|d| d.is_sewage)
        .count();
    assert!(
        total_drops > shot_drops,
        "collapsing floor under sewage pool must emit sewage drops ({shot_drops} -> {total_drops})"
    );
    // Sewage drops never leave red/green block stains.
    assert_eq!(
        app.world_mut().query::<&Stain>().iter(app.world()).count(),
        0
    );
}
