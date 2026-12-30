//! Boulders (`BoulderBlock`) and the containers of the City (`DoodadCrate`): loose
//! blocks that land whole.

use super::barrels::{count, grid, push_until, shelf};
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::level::{Doodad, LevelData};
use crate::terrain::{
    CellDamageResult, FallingBlock, HEAVY, RollingBarrel, TerrainDirty, TerrainHealth, WideCrate,
    damage_terrain_cell, rebuild_terrain,
};

const EARTH: u8 = 1;
const STEEL: u8 = 13;
const BOULDER: u16 = 63;
const INDOOR: u16 = 12;
const BLUE: i32 = 16;
/// The lower left cell of the block.
const COL: usize = 5;
const ROW: usize = 6;
/// Where [`shelf`] puts its block.
const SHELF: (usize, usize) = (4, 5);

const JUNGLE: u8 = 0;
const CITY: u8 = 1;
const HELL: u8 = 4;

/// `(type, variation, theme, side in cells, health down to its end)`.
const KINDS: [(u16, i32, u8, usize, i32); 7] = [
    (BOULDER, 0, JUNGLE, 1, 12),
    (BOULDER, 1, JUNGLE, 2, 15),
    (BOULDER, 1, CITY, 2, 15),
    (BOULDER, 1, HELL, 1, 12),
    (BOULDER, 2, HELL, 2, 15),
    (INDOOR, BLUE, CITY, 2, 15),
    (INDOOR, BLUE + 1, CITY, 2, 15),
];

/// The block on two supports over a pit with a floor of earth.
fn level((dtype, variation, theme): (u16, i32, u8), supports: [u8; 2]) -> LevelData {
    let mut raw = vec![vec![0u8; 12]; 14];
    raw[0].fill(EARTH);
    raw[ROW - 1][COL..COL + 2].copy_from_slice(&supports);
    LevelData {
        width: 12,
        height: 14,
        meta: crate::level::LevelMeta { theme, ..default() },
        raw_terrain: raw,
        raw_back: vec![vec![0; 12]; 14],
        doodads: vec![Doodad {
            x: COL as i32,
            y: ROW as i32,
            dtype,
            variation,
        }],
        ..default()
    }
}

fn blocks(level: &LevelData) -> App {
    let grid = TerrainGrid::from_level(level);
    let mut app = App::new();
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(Time::<()>::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::terrain::update_block_collapse,
            crate::doodads::update_falling_blocks,
        )
            .chain(),
    );
    app
}

fn hit(app: &mut App, (col, row): (usize, usize), damage: i32) -> CellDamageResult {
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, col, row, damage)
        })
}

fn run(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

/// The cells of the block.
fn cells(app: &App) -> Vec<(usize, usize)> {
    let grid = app.world().resource::<TerrainGrid>();
    (0..grid.height)
        .flat_map(|row| (0..grid.width).map(move |col| (col, row)))
        .filter(|&(col, row)| grid.cells[row][col] == HEAVY)
        .collect()
}

fn square((col, row): (usize, usize), side: usize) -> Vec<(usize, usize)> {
    (row..row + side)
        .flat_map(|row| (col..col + side).map(move |col| (col, row)))
        .collect()
}

#[test]
fn every_boulder_and_container_of_the_campaign_is_a_solid_block() {
    let root = crate::assets::local_assets_dir();
    let mut found = [0; 2];
    for (i, mission) in crate::level::CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = crate::level::load_mission_level(&root, i);
        let grid = TerrainGrid::from_level(&level);
        let is_city = level.meta.theme == CITY;
        for (doodad, d) in level.doodads.iter().enumerate() {
            let is_container = is_city && d.dtype == INDOOR && matches!(d.variation, 16 | 17);
            if d.dtype != BOULDER && !is_container {
                continue;
            }
            found[usize::from(is_container)] += 1;
            assert!(
                grid.crates.iter().any(|block| block.doodad == doodad),
                "{} ({},{})",
                mission.id,
                d.x,
                d.y
            );
            assert!(grid.is_solid(d.x, d.y));
        }
    }
    assert_eq!(found, [1210, 11]);
}

/// `health`, `collapseHealthPoint`, `collumnWidth`, and `rowHeight`.
#[test]
fn they_break_as_a_whole_after_as_much_damage_as_in_the_original() {
    for (dtype, variation, theme, side, health) in KINDS {
        let mut app = blocks(&level((dtype, variation, theme), [EARTH; 2]));
        let all = square((COL, ROW), side);
        assert_eq!(cells(&app), all, "{dtype}/{variation} of {theme}");
        let far = (COL + side - 1, ROW + side - 1);
        assert_eq!(
            hit(&mut app, far, health - 1),
            CellDamageResult::Chipped(HEAVY)
        );
        assert_eq!(cells(&app), all);
        hit(&mut app, (COL, ROW), 1);
        assert_eq!(cells(&app), []);
    }
}

#[test]
fn they_land_whole() {
    for (dtype, variation, theme, side, _) in KINDS {
        let mut app = blocks(&level((dtype, variation, theme), [EARTH; 2]));
        // The other support gives way with the first one.
        hit(&mut app, (COL, ROW - 1), 99);
        run(&mut app, 35);
        assert_eq!(cells(&app), [], "in the air");
        run(&mut app, 90);
        let lowest = 1;
        assert_eq!(cells(&app), square((COL, lowest), side));
    }
}

/// `CheckGroundBelowWhileResting`.
#[test]
fn a_big_one_breaks_the_ledge_that_it_lands_on() {
    let mut level = level((BOULDER, 1, JUNGLE), [EARTH; 2]);
    level.raw_terrain[3][COL + 1] = EARTH;
    let mut app = blocks(&level);
    hit(&mut app, (COL, ROW - 1), 99);
    run(&mut app, 200);
    assert_eq!(cells(&app), square((COL, 1), 2));
}

#[test]
fn what_it_took_stays_with_it_when_it_falls() {
    let mut app = blocks(&level((BOULDER, 1, JUNGLE), [EARTH; 2]));
    hit(&mut app, (COL, ROW), 10);
    hit(&mut app, (COL, ROW - 1), 99);
    run(&mut app, 125);
    assert_eq!(cells(&app), square((COL, 1), 2));
    hit(&mut app, (COL, 1), 5);
    assert_eq!(cells(&app), []);
}

/// `landDamage`: 2, and 0 of the boulders. Brick has 5.
#[test]
fn a_container_dents_the_ground() {
    let brick = 2;
    for (kind, left) in [((INDOOR, BLUE, CITY), 6), ((BOULDER, 1, CITY), 8)] {
        let mut level = level(kind, [EARTH; 2]);
        level.raw_terrain[0].fill(brick);
        let mut app = blocks(&level);
        hit(&mut app, (COL, ROW - 1), 99);
        run(&mut app, 125);
        assert_eq!(cells(&app), square((COL, 1), 2));
        let health = app.world().resource::<TerrainHealth>();
        assert_eq!(health.hp[0][COL], left);
    }
}

#[test]
fn a_falling_boulder_kills_those_below_and_stays_whole() {
    for (variation, x) in [(0, COL as f32), (1, COL as f32 + 1.0)] {
        let mut app = blocks(&level((BOULDER, variation, JUNGLE), [EARTH; 2]));
        let mook = spawn_mook(&mut app, Vec2::new(x * TILE, TILE * 0.5), 1);
        hit(&mut app, (COL, ROW - 1), 99);
        run(&mut app, 125);
        assert!(app.world().get_entity(mook).is_err());
        assert!(!cells(&app).is_empty());
    }
}

/// [`shelf`] with a block of `look` in the place of the barrel.
fn shelf_with(look: usize, edge: usize) -> App {
    shelf(0, edge, 0, |grid| {
        let (col, row) = SHELF;
        assert!(grid.stand_crate(WideCrate::new(0, look, (col, row))));
    })
}

const SMALL: usize = 7;
const BIG: usize = 8;

/// `BoulderBlock.Push`.
#[test]
fn only_a_small_boulder_can_be_pushed() {
    let mut app = shelf_with(SMALL, 30);
    push_until(&mut app, "the boulder rolls", |app| {
        cells(app) == [(SHELF.0 + 1, SHELF.1)]
    });
    assert_eq!(grid(&app).crates[0].turns, -1);

    let mut app = shelf_with(BIG, 30);
    for _ in 0..60 {
        step_app(&mut app, hold(false, false, false, true));
    }
    assert_eq!(count::<RollingBarrel>(&mut app), 0);
    assert_eq!(cells(&app), square(SHELF, 2));
}

#[test]
fn a_boulder_pushed_over_the_edge_lands_whole() {
    let mut app = shelf_with(SMALL, SHELF.0);
    push_until(&mut app, "the boulder falls", |app| {
        count::<FallingBlock>(app) == 1
    });
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(count::<FallingBlock>(&mut app), 0);
    assert_eq!(cells(&app), [(SHELF.0 + 1, 1)]);
}

/// `FallingBlock.DamageInternal`: a boulder without `health` holds on until -10.
#[test]
fn a_shot_rolls_a_worn_boulder_away() {
    for (look, taken, dir, col) in [
        (SMALL, 2, 1.0, SHELF.0 + 1),
        (SMALL, 2, -1.0, SHELF.0 - 1),
        (SMALL, 1, 1.0, SHELF.0),
        (BIG, 6, 1.0, SHELF.0),
    ] {
        let mut app = shelf_with(look, 30);
        app.add_systems(Update, update_bullets.after(update_player));
        let world = app.world_mut();
        let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
        heroes.single_mut(world).unwrap().translation.x = 25.0 * TILE;
        hit(&mut app, SHELF, taken);
        let at = Vec2::new(SHELF.0 as f32, SHELF.1 as f32) * TILE;
        let def = crate::assets::bro_defs::BROS[0].projectile;
        assert_eq!(def.damage, 1);
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(dir * 300.0, 0.0),
                life: 1.0,
                anim_time: 0.0,
                def,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(at.x - dir * 14.0, at.y, 0.0),
        ));
        for _ in 0..60 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(cells(&app)[0], (col, SHELF.1), "{look} {taken} {dir}");
    }
}

#[derive(Resource, Default)]
struct Heard(Vec<Sfx>, Vec<Bits>);

/// What [`rebuild_terrain`] shows and plays when the block goes to pieces.
#[test]
fn boulders_leave_rubble_and_containers_painted_metal() {
    for (dtype, variation, theme, bits, sound) in [
        (BOULDER, 0, JUNGLE, Bits::Rubble, Sfx::TileBreakStone),
        (BOULDER, 0, HELL, Bits::HellRubble, Sfx::TileBreakStone),
        (INDOOR, BLUE, CITY, Bits::BlueMetal, Sfx::TurretBreak),
        (INDOOR, BLUE + 1, CITY, Bits::RedMetal, Sfx::TurretBreak),
    ] {
        let level = level((dtype, variation, theme), [EARTH, STEEL]);
        let mut app = blocks(&level);
        app.add_message::<Sfx>().add_message::<VfxEvent>();
        let art = crate::assets::L1TerrainSprites::load(
            &crate::assets::local_assets_dir(),
            &mut Assets::default(),
        );
        app.insert_resource(art);
        app.insert_resource(level);
        app.init_resource::<Heard>();
        app.add_systems(
            Update,
            (
                rebuild_terrain,
                |mut sfx: MessageReader<Sfx>,
                 mut vfx: MessageReader<VfxEvent>,
                 mut heard: ResMut<Heard>| {
                    heard.0.extend(sfx.read());
                    heard.1.extend(vfx.read().filter_map(|event| match event {
                        VfxEvent::Bits { bits, .. } => Some(*bits),
                        _ => None,
                    }));
                },
            )
                .chain()
                .after(crate::doodads::update_falling_blocks),
        );
        hit(&mut app, (COL, ROW), 99);
        run(&mut app, 2);
        let Heard(sounds, all) = app.world().resource::<Heard>();
        assert!(sounds.contains(&sound), "{sounds:?}");
        assert!(!all.is_empty() && all.iter().all(|&b| b == bits), "{all:?}");
    }
}
