//! The breakable decorations of a level (`Doodad`, `DoodadScaffolding`): bushes,
//! pots, skulls, fences, and scaffolds.

use std::collections::{BTreeSet, HashSet};
use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use crate::alarms::{ALARM, ON_TOWER, equip_tower};
use crate::assets::decor_prefabs::{
    ALARM_TOWER, ALIEN_CAGE, ALIEN_DOORS, ALIEN_PIECES, AMERICA_FENCES, AMERICA_INDOOR,
    AMERICA_OUTDOOR, ASHES_CAR, BLOOD_FALL, BLOODY_WIRE, BURNING_BUSHES, BURNING_EVIL,
    BURNING_INDOOR, BUSHES, Bits, Body, CITY_FENCES, CITY_GRASS, CITY_INDOOR, CITY_OUTDOOR,
    CITY_WINDOWS, DESERT_FENCES, DESERT_GRASS, DESERT_INDOOR, DESERT_OUTDOOR,
    DESERT_SCAFFOLDS_BEHIND, DecorDef, DecorPiece, EVIL, FACTORY_WINDOWS, FENCES, FLOTSAM,
    FOREST_BUSHES, FOREST_INDOOR, FOREST_OUTDOOR, Fits, Flip, HELICOPTER_WRECK, HELL_FENCES,
    HELL_GULL, HELL_TREE_GULLS, HELL_WINDOWS, HELL_ZIPLINE_POSTS, HELL_ZIPLINES, INDOOR,
    LONG_GRASS, MOOK_DOORS, OUTDOOR, POLES, REFUGEE_PROPS, SCAFFOLDS, SCAFFOLDS_BEHIND, SEWAGE,
    SKULL_PILE, STONE_WINDOWS, Scaffold, Strip, TEMPLE_BACKGROUNDS, TOWER_LEDGES, TOWERS,
    TREE_GULLS, TRENCH_BACKGROUNDS, TUTORIAL_ARROWS, TUTORIAL_ARROWS_DIAGONAL, VAULT_WINDOWS,
    VENTS, WEBS, ZIPLINE_POSTS, ZIPLINES,
};
use crate::assets::hanging_prefabs::Piece;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::cars::Car;
use crate::corpse_cages::Fly;
use crate::cross::perch_gull;
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookExtra, Z_DOODAD, batter_mook, blind, feet_of,
    unit_in_reach,
};
use crate::doors::Pane;
use crate::flame_worm::enemy_step;
use crate::grass::plant;
use crate::hanging::{chance, is_frozen};
use crate::hell_air::burn_wreck;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::TILE;
use crate::player::bros::damage_single_cell;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, Z_PLAYER};
use crate::roofs::POLE;
use crate::terrain::{
    OneWayPlatform, OneWayPlatforms, TerrainGrid, Z_BACKWALL, Z_FOREGROUND_DOODADS, is_loose,
    quarter_turns,
};
use crate::vehicles::Roofs;
use crate::vehicles::drill_carrier::ground_below;
use crate::vfx::{VfxEvent, emit_vfx};

pub type Cell = (i32, i32);

/// `Projectile` and `Map.DamageDoodads`: how far a shot reaches.
pub const SHOT_REACH: f32 = 8.0;
/// `Doodad.DamageOptional`: this much over its health ruins a doodad at once.
const RUIN: i32 = 4;
/// `DoodadScaffolding.Collapse`: to the next scaffold and the blocks that it holds,
/// and to the blocks beside those.
const NEXT: f32 = 0.25;
const BESIDE: f32 = 0.5;
/// `Map.PlaceDoodad`: how many kinds of the scaffolds behind it chooses from.
const RANDOM_BEHIND: usize = 3;
/// `DoodadType.Tree`.
const TREE: u16 = 14;
/// `DoodadType.HorizontalCheckPoint`.
pub const TOWER: u16 = 33;
/// `DoodadType.TreeBushForeground`: the long grass; the pools of the City; the pile of
/// skulls of Hell.
pub const GRASS: u16 = 53;
/// `DoodadType.Fence`.
const FENCE: u16 = 22;
/// Their first variations are no pictures.
const REFUGEES: u16 = 92;
/// `DoodadType.AlienTerrainDecoration`, of which only the webs are here: every other
/// variation from the first one on.
const ALIEN_GROUND: u16 = 70;
const FIRST_WEB: i32 = 9;
const FIRST_REFUGEE: i32 = 3;
/// `DoodadType.BackgroundWindowStone`.
pub const STONE_WINDOW: u16 = 51;
/// `DoodadType.BackgroundWindowFactory`.
const FACTORY_WINDOW: u16 = 50;
/// `DoodadType.TutorialObject`: arrow signs and the crashed helicopter.
const TUTORIAL: u16 = 56;
const WRECK: i32 = 15;
/// `Map.PlaceBlock`: the depth of the back wall.
const BACK_WALL: f32 = 17.0;
/// Of the trees, and of the seagulls in them.
pub const TREE_DEPTH: f32 = 45.0;
const GULL_DEPTH: f32 = 42.5;
/// Between two decorations of the same depth.
const LIFT: f32 = 5e-5;
/// A block that falls apart whatever its health is.
const FORCED: i32 = 999;

#[derive(Component)]
pub struct Decor {
    def: &'static DecorDef,
    cell: Cell,
    sheet: &'static str,
    is_mirrored: bool,
    health: i32,
    /// The time while the blows do nothing.
    spared: f32,
    /// Nothing is left to break but the ground below.
    is_bare: bool,
    /// The blocks that it stands on.
    bases: Vec<Cell>,
    /// The scaffold on top.
    above: Option<Entity>,
    /// The block that hangs on it.
    roof: Option<(usize, usize)>,
    /// The time to its fall.
    falls: Option<f32>,
    clock: f32,
}

/// Something of a level that one can stand on and that never moves.
#[derive(Component)]
pub struct Ledge(pub OneWayPlatform);

/// `DoodadPiece`.
#[derive(Component)]
pub struct FallingPiece {
    piece: &'static DecorPiece,
    at: Vec2,
    speed: f32,
    shakes: f32,
}

/// `SlideDownOnStep`: an impaled mook.
#[derive(Component)]
pub struct Impaled {
    body: &'static Body,
    /// The centre of its cell in the level, and how far it has slid from there.
    at: Vec2,
    slid: f32,
    speed: f32,
    is_stepped: bool,
    clock: f32,
}

/// `Invoke("CollapseForced")` of a block.
#[derive(Component)]
pub struct Crumbling {
    cell: Cell,
    left: f32,
}

/// The prefabs of `DoodadType`, and how many of them stand for a random one.
pub fn prefabs(dtype: u16, grid: &TerrainGrid) -> Option<(&'static [DecorDef], usize)> {
    let (is_city, is_hell) = (grid.is_city, grid.is_hell);
    let is_america = grid.theme == BiomeTheme::America;
    let is_forest = grid.theme == BiomeTheme::Forest;
    let is_burning = grid.theme == BiomeTheme::BurningJungle;
    let is_desert = grid.theme == BiomeTheme::Desert;
    let list = match dtype {
        11 if is_desert => DESERT_OUTDOOR,
        12 if is_desert => DESERT_INDOOR,
        FENCE if is_desert => DESERT_FENCES,
        28 if is_desert => return Some((DESERT_SCAFFOLDS_BEHIND, RANDOM_BEHIND)),
        GRASS if is_desert => DESERT_GRASS,
        11 if is_america => AMERICA_OUTDOOR,
        12 if is_america => AMERICA_INDOOR,
        FENCE if is_america => AMERICA_FENCES,
        11 if is_forest => FOREST_OUTDOOR,
        12 if is_forest => FOREST_INDOOR,
        13 if is_forest => FOREST_BUSHES,
        // The railings of the jungle come first.
        FENCE if is_forest => &FENCES[2..],
        12 if is_burning => BURNING_INDOOR,
        13 if is_burning => BURNING_BUSHES,
        40 if is_burning => BURNING_EVIL,
        11 if is_city => CITY_OUTDOOR,
        11 => OUTDOOR,
        12 if is_city => CITY_INDOOR,
        12 => INDOOR,
        13 => BUSHES,
        FENCE if is_city => CITY_FENCES,
        FENCE if is_hell => HELL_FENCES,
        FENCE => FENCES,
        POLE if is_city => &POLES[1..],
        POLE => &POLES[..1],
        27 => SCAFFOLDS,
        28 => return Some((SCAFFOLDS_BEHIND, RANDOM_BEHIND)),
        40 => EVIL,
        STONE_WINDOW if is_hell => HELL_WINDOWS,
        STONE_WINDOW => STONE_WINDOWS,
        FACTORY_WINDOW => FACTORY_WINDOWS,
        GRASS if is_city && !is_america => CITY_GRASS,
        GRASS if !is_hell => LONG_GRASS,
        ALIEN_GROUND => WEBS,
        76 => VAULT_WINDOWS,
        77 => VENTS,
        78 => ALIEN_PIECES,
        85 => CITY_WINDOWS,
        REFUGEES => REFUGEE_PROPS,
        97 => TRENCH_BACKGROUNDS,
        101 => TEMPLE_BACKGROUNDS,
        _ => return None,
    };
    Some((list, list.len()))
}

/// Every sheet that the decorations need.
pub fn sheets() -> BTreeSet<&'static str> {
    let lists = [
        OUTDOOR,
        INDOOR,
        BUSHES,
        FENCES,
        SCAFFOLDS,
        SCAFFOLDS_BEHIND,
        POLES,
        EVIL,
        CITY_OUTDOOR,
        CITY_INDOOR,
        CITY_FENCES,
        AMERICA_OUTDOOR,
        AMERICA_INDOOR,
        AMERICA_FENCES,
        DESERT_OUTDOOR,
        DESERT_INDOOR,
        DESERT_FENCES,
        DESERT_SCAFFOLDS_BEHIND,
        DESERT_GRASS,
        TEMPLE_BACKGROUNDS,
        TRENCH_BACKGROUNDS,
        CITY_GRASS,
        LONG_GRASS,
        VAULT_WINDOWS,
        VENTS,
        ALIEN_PIECES,
        CITY_WINDOWS,
        REFUGEE_PROPS,
        WEBS,
        STONE_WINDOWS,
        FACTORY_WINDOWS,
        BURNING_INDOOR,
        BURNING_BUSHES,
        BURNING_EVIL,
        FOREST_OUTDOOR,
        FOREST_INDOOR,
        FOREST_BUSHES,
        HELL_FENCES,
        HELL_WINDOWS,
        ZIPLINE_POSTS,
        HELL_ZIPLINE_POSTS,
        TUTORIAL_ARROWS,
        TUTORIAL_ARROWS_DIAGONAL,
    ];
    let all = lists.into_iter().chain(TOWERS).flatten().flat_map(|def| {
        let tough = def.toughness.iter();
        let worn = tough.flat_map(|tough| tough.damaged.into_iter().chain(tough.skeleton));
        let pieces = def.pieces.iter().map(|piece| piece.sheet);
        let layers = def.layers.iter().map(|layer| layer.sheet);
        let bloody = def.grass.iter().flat_map(|grass| grass.bloody);
        [def.sheet]
            .into_iter()
            .chain(worn)
            .chain(pieces)
            .chain(layers)
            .chain(bloody)
    });
    let doors = MOOK_DOORS.iter().flat_map(|def| {
        let parts = [&def.front, &def.behind].into_iter().chain(&def.leaf);
        parts.map(|part| part.sheet).chain(def.ruins)
    });
    let alien_doors = ALIEN_DOORS.iter().flat_map(|def| {
        [&def.front, &def.behind]
            .into_iter()
            .chain(&def.middle)
            .chain(&def.middle_collapsed)
            .map(|part| part.sheet)
    });
    let trash = FLOTSAM.iter().map(|item| item.sheet);
    let lines = ZIPLINES.iter().chain(HELL_ZIPLINES).flat_map(|def| {
        let parts = def.pole.iter().flatten().chain(def.cable.clothes);
        parts.map(|part| part.sheet).chain([def.cable.sheet])
    });
    all.chain(doors)
        .chain(alien_doors)
        .chain(lines)
        .chain(trash)
        .chain([
            ALARM_TOWER.sheet,
            HELICOPTER_WRECK.sheet,
            ASHES_CAR.sheet,
            ALIEN_CAGE.sheet,
        ])
        .chain([SEWAGE, BLOODY_WIRE, HELL_GULL, SKULL_PILE, BLOOD_FALL.sheet])
        .collect()
}

/// Barbed wire is a trap (`spikes::WIRE`).
pub fn is_wire(d: &Doodad, is_city: bool) -> bool {
    is_city && d.dtype == FENCE && d.variation == 1
}

fn prefab(d: &Doodad, grid: &TerrainGrid) -> Option<&'static DecorDef> {
    match d.dtype {
        ALARM => return (d.variation == ON_TOWER).then_some(&ALARM_TOWER),
        TUTORIAL => {
            return if d.variation == WRECK {
                Some(&HELICOPTER_WRECK)
            } else if (1..=12).contains(&d.variation) {
                TUTORIAL_ARROWS.get((d.variation - 1) as usize)
            } else if (21..=22).contains(&d.variation) {
                TUTORIAL_ARROWS_DIAGONAL.get((d.variation - 21) as usize)
            } else {
                None
            };
        }
        _ if is_wire(d, grid.is_city && grid.theme != BiomeTheme::America) => return None,
        _ => {}
    }
    let (list, random) = prefabs(d.dtype, grid)?;
    if d.dtype == ALIEN_GROUND {
        let web = d.variation - FIRST_WEB;
        let web = usize::try_from(web).ok().filter(|web| web % 2 == 0)?;
        return list.get(web / 2);
    }
    let first = match d.dtype {
        // `DoodadBloodPool`.
        GRASS if d.variation >= list.len() as i32 => return None,
        // The freight containers are blocks (`WideCrate`).
        12 if grid.is_city && matches!(d.variation, 16 | 17) => return None,
        // `Themeholder Hell.indoorDoodads[3, 4]` are `Maggot Small` and `Maggot`.
        12 if grid.is_hell && matches!(d.variation, 3 | 4) => return None,
        // The tyre and the crates of the forest are blocks as well.
        11 if grid.theme == BiomeTheme::Forest && matches!(d.variation, 0 | 1 | 4 | 5) => {
            return None;
        }
        REFUGEES => FIRST_REFUGEE,
        _ => 0,
    };
    let fixed = usize::try_from(d.variation - first).ok();
    let fixed = fixed.filter(|variation| *variation < list.len());
    let variation = fixed.unwrap_or_else(|| d.variant_index(random));
    // `DoodadPiece.Awake` hides this skull, for it is a falling piece alone.
    let is_hidden = grid.theme == BiomeTheme::BurningJungle && (d.dtype, variation) == (11, 4);
    (!is_hidden).then(|| &list[variation])
}

/// Where the depth of the original is here: the units are at 0, the blocks between
/// 6.8 and 10, and the back wall at 17.
pub const fn layer(depth: f32) -> f32 {
    match depth {
        ..0.0 => Z_PLAYER + 1.0 - depth * 0.2,
        ..10.0 => Z_DOODAD + 3.0 - depth * 0.4,
        ..=BACK_WALL => Z_FOREGROUND_DOODADS + 0.5 - depth * 0.02,
        _ => Z_BACKWALL - depth * 0.02,
    }
}

/// `HideTerrain`: the cells of the back wall that the windows take the place of.
pub fn windows(grid: &TerrainGrid, doodads: &[Doodad]) -> HashSet<Cell> {
    let is_window = |d: &&Doodad| matches!(d.dtype, FACTORY_WINDOW | STONE_WINDOW | 76 | 78 | 85);
    let cells = doodads.iter().filter(is_window).flat_map(|d| {
        let [cols, rows] = prefab(d, grid).map_or([0; 2], |def| def.hides);
        (0..cols).flat_map(move |col| (0..rows).map(move |row| (d.x + col, d.y + row)))
    });
    cells.collect()
}

pub fn center(cell: Cell) -> Vec2 {
    Vec2::new(cell.0 as f32, cell.1 as f32) * TILE
}

/// The place of a picture in a sheet and in the level.
pub fn picture(piece: &Piece, is_mirrored: bool) -> (Rect, Vec2) {
    let [left, top, w, h] = piece.rect;
    let [x, y] = piece.at;
    let side = if is_mirrored { -1.0 } else { 1.0 };
    (
        Rect::new(left, top, left + w, top + h),
        Vec2::new(x * side, y),
    )
}

/// `Doodad.AttachDownwards`: the first block down to `reach` cells below.
pub fn base(grid: &TerrainGrid, (col, row): Cell, reach: i32) -> Option<Cell> {
    let below = (1..=reach).map(|down| (col, row - down));
    below
        .into_iter()
        .find(|&(col, row)| grid.is_solid(col, row))
}

/// `DoodadFloorGrating.Start`: how many quarter turns to the left a vent makes to
/// close its shaft.
fn vent_turns(grid: &TerrainGrid, (col, row): Cell) -> i32 {
    /// `BackgroundVent`.
    const SHAFT: u8 = 49;
    const NEAR: [Cell; 4] = [(-1, 0), (1, 0), (0, 1), (0, -1)];
    const BELOW_AND_ABOVE: [[Cell; 2]; 2] = [[(-1, -1), (1, -1)], [(-1, 1), (1, 1)]];
    const LEFT_AND_RIGHT: [[Cell; 2]; 2] = [[(-1, 1), (-1, -1)], [(1, 1), (1, -1)]];
    let [left, right, up, down] = NEAR;
    let is_free = |(x, y): Cell| !grid.is_solid(col + x, row + y);
    let wall = |(x, y): Cell| match grid.back_raw(col + x, row + y) {
        0 => grid.raw(col + x, row + y),
        wall => wall,
    };
    // Its two ends, the turns that put it at the one or the other, and the blocks
    // that tell them apart.
    let (ends, turns, corners) = match NEAR.map(is_free) {
        [true, true, true, true] => return 0,
        [true, true, ..] => ([left, right], [-1, 1], BELOW_AND_ABOVE),
        [_, _, true, true] => ([up, down], [2, 0], LEFT_AND_RIGHT),
        [true, _, _, true] => ([left, down], [2, 0], LEFT_AND_RIGHT),
        [_, true, _, true] => ([right, down], [2, 0], LEFT_AND_RIGHT),
        _ => return 0,
    };
    let walls = ends.map(wall);
    let clues = [walls.map(|wall| wall == SHAFT), walls.map(|wall| wall != 0)];
    let blocks = corners.map(|corners| corners.map(|cell| !is_free(cell)));
    let mut clues = clues.into_iter().chain(blocks);
    let clue = clues.find(|[first, second]| first != second);
    clue.map_or(0, |[first, _]| turns[usize::from(!first)])
}

/// The seagulls in the trees. Those of the burning jungle have none.
pub fn perch_gulls(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    theme: BiomeTheme,
    doodads: &[Doodad],
) {
    let (seats, image) = match theme {
        BiomeTheme::BurningJungle => return,
        BiomeTheme::Hell => (HELL_TREE_GULLS, sprites.decor(HELL_GULL)),
        _ => (TREE_GULLS, sprites.seagull.clone()),
    };
    for d in doodads.iter().filter(|d| d.dtype == TREE) {
        let place = center((d.x, d.y)).extend(layer(GULL_DEPTH));
        let seats = seats[d.variant_index(seats.len())];
        for (i, perch) in seats.iter().enumerate() {
            let z = d.x as f32 * 1e-4 + i as f32 * 1e-5;
            perch_gull(commands, &image, perch, place + Vec3::Z * z);
        }
    }
}

/// The towers of the super checkpoints without their flags.
pub fn raise_towers(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    theme: BiomeTheme,
    doodads: &[Doodad],
) {
    let parts = match theme {
        BiomeTheme::City => TOWERS[1],
        BiomeTheme::BurningJungle => TOWERS[2],
        _ => TOWERS[0],
    };
    for d in doodads.iter().filter(|d| d.dtype == TOWER) {
        let cell = (d.x, d.y);
        let middle = center(cell);
        for (i, def) in parts.iter().enumerate() {
            let (rect, at) = picture(&def.cell, false);
            let sprite = Sprite {
                image: sprites.decor(def.sheet),
                rect: Some(rect),
                ..default()
            };
            let z = layer(def.depth) + i as f32 * 5e-5;
            let at = Transform::from_translation((middle + at).extend(z));
            commands.spawn((Decor::new(def, cell), sprite, at));
        }
        for &[left, right, top] in TOWER_LEDGES {
            let ledge = OneWayPlatform {
                min_x: middle.x + left,
                max_x: middle.x + right,
                top: middle.y + top,
                is_floor: false,
            };
            commands.spawn((Ledge(ledge), Transform::default()));
        }
    }
}

pub fn lay_ledges(ledges: Query<&Ledge>, platforms: Option<ResMut<OneWayPlatforms>>) {
    let Some(mut platforms) = platforms else {
        return;
    };
    for Ledge(ledge) in &ledges {
        if !platforms.0.contains(ledge) {
            platforms.0.push(*ledge);
        }
    }
}

/// `CobWebDoodad.Start`: how many quarter turns to the left a cobweb makes to fill
/// its corner.
fn cobweb_turns(grid: &TerrainGrid, (col, row): Cell) -> i32 {
    let [left, right, down, up] =
        [(-1, 0), (1, 0), (0, -1), (0, 1)].map(|(x, y): Cell| grid.is_solid(col + x, row + y));
    match (down, up) {
        (true, _) if right => 1,
        (false, true) if right => 2,
        (false, true) if left => -1,
        _ => 0,
    }
}

/// `JigglySlimeDoodad.Setup`: the lower left corner of its picture in the sheet, and
/// how far the picture is from the middle of the cell.
fn slime_look(grid: &TerrainGrid, (col, row): Cell) -> (Vec2, Vec2) {
    const DRIPS: [[f32; 2]; 4] = [[64.0, 32.0], [64.0, 64.0], [96.0, 64.0], [96.0, 32.0]];
    const PUDDLES: [[f32; 2]; 6] = [
        [128.0, 32.0],
        [128.0, 64.0],
        [160.0, 32.0],
        [160.0, 64.0],
        [192.0, 32.0],
        [192.0, 64.0],
    ];
    let is_solid = |x, y| grid.is_solid(col + x, row + y);
    let (is_on, is_under) = (is_solid(0, -1), is_solid(0, 1));
    let mut look = (Vec2::from(PUDDLES[0]), Vec2::ZERO);
    if is_under && !is_solid(-1, 0) && !is_solid(1, 0) {
        let looks: &[_] = if is_on || is_solid(0, -2) {
            &PUDDLES
        } else {
            &DRIPS
        };
        let corner = looks[col.rem_euclid(looks.len() as i32) as usize];
        look = (corner.into(), Vec2::new(0.0, -8.0));
    }
    for (side, top) in [(-1, 32.0), (1, 64.0)] {
        if is_solid(side, 0) && (is_on || is_under) {
            let (left, y) = if is_on { (0.0, 8.0) } else { (32.0, -8.0) };
            // The one in a shaft moves twice.
            look = (
                Vec2::new(left, top),
                look.1 + Vec2::new(side as f32 * -8.0, y),
            );
        }
    }
    look
}

pub fn spawn_decor(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    doodads: &[Doodad],
) {
    let found = doodads
        .iter()
        .filter_map(|d| Some(((d.x, d.y), prefab(d, grid)?)));
    let (grass, found): (Vec<_>, Vec<_>) = found.partition(|(_, def)| def.grass.is_some());
    for (i, (cell, def)) in grass.into_iter().enumerate() {
        plant(
            commands,
            sprites,
            grid,
            cell,
            def,
            (found.len() + i) as f32 * LIFT,
        );
    }
    let placed: Vec<(Entity, Cell, &'static DecorDef)> = found
        .into_iter()
        .map(|(cell, def)| (commands.spawn_empty().id(), cell, def))
        .collect();
    // `Map.GetStaticDoodad`.
    let scaffold_at = |cell: Cell| {
        let mut all = placed.iter();
        let found = all.find(|(_, at, def)| *at == cell && def.scaffold.is_some());
        found.map(|&(entity, ..)| entity)
    };
    let is_solid = |&(col, row): &Cell| grid.is_solid(col, row);
    // `Doodad.flipCount`.
    let mut flips = 0;
    for (i, &(entity, cell, def)) in placed.iter().enumerate() {
        let (col, row) = cell;
        flips += usize::from(def.flip.is_some());
        let is_odd = flips % 2 == 1;
        let is_mirrored = def.flip == Some(Flip::Mirror) && !is_odd;
        let turns = match def.fits {
            Some(Fits::Shaft) => vent_turns(grid, cell),
            Some(Fits::Corner) => cobweb_turns(grid, cell),
            Some(Fits::Picture) | None => 0,
        };
        let turned = |x, y| (quarter_turns(turns) * Vec3::new(x, y, 0.0)).truncate();
        let (mut rect, at) = picture(&def.cell, is_mirrored);
        let mut at = turned(at.x, at.y);
        if def.fits == Some(Fits::Picture) {
            let (corner, offset) = slime_look(grid, cell);
            let (min, max) = (
                corner - Vec2::Y * rect.height(),
                corner + Vec2::X * rect.width(),
            );
            (rect, at) = (Rect::from_corners(min, max), offset);
        }
        if def.flip == Some(Flip::Lower) && is_odd {
            let lower = Vec2::new(0.0, rect.height());
            rect = Rect::from_corners(rect.min + lower, rect.max + lower);
        }
        let mut bases = vec![];
        let [is_on, is_under, is_beside] = def.holds;
        let beside = |x, y| {
            let aside = turned(x, y).round().as_ivec2();
            (col + aside.x, row + aside.y)
        };
        if is_on {
            let mut below = (1..=3).map(|down| beside(0.0, -down as f32));
            bases.extend(below.find(is_solid));
        }
        if matches!(def.fits, Some(Fits::Corner | Fits::Picture)) {
            // `AttatchToTerrain`.
            let corners = [beside(1.0, -1.0), beside(-1.0, 1.0)];
            bases.extend(corners.iter().filter(|cell| is_solid(cell)));
        }
        if is_under {
            bases.extend(Some((col, row + 1)).filter(is_solid));
        }
        if is_beside {
            bases.extend(
                [(col - 1, row), (col + 1, row)]
                    .into_iter()
                    .filter(is_solid),
            );
        }
        let aside = match def.strip {
            None => 0.0,
            Some(Strip::Random(count)) => {
                (chance(col as f32 + row as f32 * 0.7) * count as f32).floor() * rect.width()
            }
            Some(Strip::Column(count)) => col.rem_euclid(count) as f32 * TILE,
        };
        let shift = |rect: Rect| Rect {
            min: rect.min + Vec2::X * aside,
            max: rect.max + Vec2::X * aside,
        };
        let mut above = None;
        let mut roof = None;
        if let Some(scaffold) = &def.scaffold {
            if scaffold.cols > 1 {
                bases.extend(base(grid, (col + 1, row), 2));
            }
            above = scaffold_at((col, row + 1));
            if scaffold.is_tall {
                above = above.or_else(|| scaffold_at((col, row + 2)));
            }
            if scaffold.holds_roof {
                let top = (col as usize, (row + scaffold.rows) as usize);
                roof = Some(top).filter(|top| grid.roofs.held.contains(top));
            }
        }
        let mut thing = commands.entity(entity);
        let decor = Decor {
            is_mirrored,
            bases,
            above,
            roof,
            ..Decor::new(def, cell)
        };
        let sprite = Sprite {
            image: sprites.decor(def.sheet),
            rect: Some(shift(rect)),
            flip_x: is_mirrored != def.mirrored[0],
            flip_y: def.mirrored[1],
            ..default()
        };
        let lift = i as f32 * LIFT;
        let z = layer(def.depth) + lift;
        let image = sprite.image.clone();
        let place = Transform::from_translation((center(cell) + at).extend(z));
        thing.insert((sprite, place.with_rotation(quarter_turns(turns))));
        let glass = |look: usize| {
            let found = def.panes.iter().find(|(i, _)| *i == look);
            found.map(|(_, edges)| Pane::put(center(cell), *edges, turns))
        };
        if let Some(glass) = glass(0) {
            thing.insert(glass);
        }
        if let Some(car) = &def.car {
            thing.insert(Car::new(car, center(cell), at));
        } else {
            thing.insert(decor);
        }
        if !def.ledges.is_empty() {
            thing.insert(Roofs::over(center(cell), def.ledges));
        }
        for (n, part) in def.layers.iter().enumerate() {
            let (rect, offset) = picture(&part.cell, is_mirrored);
            let sprite = Sprite {
                image: sprites.decor(part.sheet),
                rect: Some(shift(rect)),
                flip_x: is_mirrored,
                ..default()
            };
            let above = layer(part.depth) + lift + (n + 1) as f32 * 2e-5 - z;
            let place = Transform::from_translation((offset - at).extend(above));
            let mut part = commands.spawn((sprite, place, ChildOf(entity)));
            if let Some(glass) = glass(n + 1) {
                part.insert(glass);
            }
        }
        for (perch, depth) in def.gulls {
            let z = layer(*depth) + lift;
            perch_gull(commands, &sprites.seagull, perch, center(cell).extend(z));
        }
        if def.sheet == ALARM_TOWER.sheet {
            equip_tower(commands, sprites, entity, (cell, at), image, z);
        }
        if def.sheet == HELICOPTER_WRECK.sheet {
            burn_wreck(commands, entity, at);
        }
        if let Some(body) = &def.body {
            let middle = Vec2::from(def.cell.at);
            impale(
                commands,
                sprites,
                body,
                entity,
                middle,
                center(cell).extend(z),
            );
        }
    }
}

/// The mook of `DoodadDeadMook2` on its spike, whose picture is `middle` px away
/// from the centre of the cell.
fn impale(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    body: &'static Body,
    spike: Entity,
    middle: Vec2,
    pos: Vec3,
) {
    let at = pos.truncate();
    let mook = Impaled {
        body,
        at,
        slid: 0.0,
        speed: 0.0,
        is_stepped: false,
        clock: 0.0,
    };
    let (rect, offset) = picture(&body.cell, false);
    let sprite = Sprite {
        image: sprites.decor(OUTDOOR[0].sheet),
        rect: Some(rect),
        ..default()
    };
    let place = Transform::from_translation((offset - middle).extend(1e-5));
    commands.entity(spike).with_children(|parent| {
        parent.spawn((mook, sprite, place));
        for (i, &home) in body.flies.iter().enumerate() {
            let fly = Fly::around(Vec2::from(home) - middle, at.x + i as f32);
            let look = fly.look(1.0);
            parent.spawn((fly, look));
        }
    });
    perch_gull(commands, &sprites.seagull, &body.gull, pos + Vec3::Z * 0.1);
}

/// `AnimatedTexture` and `SlideDownOnStep`. One can stand on the mooks.
pub fn slide_impaled(
    time: Res<Time>,
    clock: EnemyClock,
    hero: Query<(&Player, &Transform), Without<Impaled>>,
    platforms: Option<ResMut<OneWayPlatforms>>,
    mut laid: Local<Vec<OneWayPlatform>>,
    mut mooks: Query<(&mut Impaled, &mut Sprite, &mut Transform)>,
) {
    let Some(mut platforms) = platforms else {
        return;
    };
    if is_frozen(&clock) || (mooks.is_empty() && laid.is_empty()) {
        return;
    }
    platforms.0.retain(|platform| !laid.contains(platform));
    laid.clear();
    let dt = clock.step(&time);
    let hero = hero.single().ok().filter(|(player, _)| player.grounded);
    let hero = hero.map(|(_, tf)| tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y);
    for (mut mook, mut sprite, mut tf) in &mut mooks {
        let body = mook.body;
        let stand = mook.at + Vec2::new(0.0, body.top - mook.slid);
        let is_on_it =
            |feet: Vec2| (feet.x - stand.x).abs() < body.half && (feet.y - stand.y).abs() < 0.5;
        if !mook.is_stepped && hero.is_some_and(is_on_it) {
            mook.is_stepped = true;
            mook.speed = body.slide;
        }
        let down = mook.speed * dt;
        mook.slid += down;
        mook.speed *= body.drag * (1.0 - dt);
        tf.translation.y -= down;
        mook.clock += dt;
        let frame = (mook.clock / body.frame_time) as usize % body.frames;
        let aside = Vec2::new(frame as f32 * body.cell.rect[2], 0.0);
        let (rect, _) = picture(&body.cell, false);
        sprite.rect = Some(Rect::from_corners(rect.min + aside, rect.max + aside));
        laid.push(OneWayPlatform {
            min_x: stand.x - body.half,
            max_x: stand.x + body.half,
            top: stand.y - down,
            is_floor: false,
        });
    }
    platforms.0.extend_from_slice(&laid);
}

/// What a blow does to a decoration.
enum Loss {
    Leaves,
    Everything,
}

impl Decor {
    fn new(def: &'static DecorDef, cell: Cell) -> Self {
        Self {
            def,
            cell,
            sheet: def.sheet,
            is_mirrored: false,
            health: def.toughness.as_ref().map_or(0, |tough| tough.health),
            spared: 0.0,
            is_bare: def.toughness.is_none(),
            bases: vec![],
            above: None,
            roof: None,
            falls: None,
            clock: 0.0,
        }
    }

    #[cfg(test)]
    pub fn sheet(&self) -> &'static str {
        self.sheet
    }

    fn shell(&self) -> Shell {
        let tough = self.def.toughness.as_ref();
        let half = tough.map_or(Vec2::ZERO, |tough| Vec2::from(tough.half));
        Shell {
            center: center(self.cell) + picture(&self.def.cell, self.is_mirrored).1,
            half: half + SHOT_REACH,
            round: 0.0,
        }
    }

    /// `Doodad.DamageOptional`.
    fn take(&mut self, damage: i32) -> Option<Loss> {
        let tough = self.def.toughness.as_ref()?;
        let Some(damaged) = tough.damaged else {
            return Some(Loss::Everything);
        };
        if damage >= tough.health + RUIN || self.health <= 1 {
            return Some(Loss::Everything);
        }
        if self.spared > 0.0 {
            return None;
        }
        self.health -= 1;
        self.spared = tough.delay * if self.health <= 1 { 2.0 } else { 1.0 };
        let is_first = self.sheet != damaged;
        self.sheet = damaged;
        is_first.then_some(Loss::Leaves)
    }

    /// The blocks that fall after a scaffold, and when.
    fn load(&self, scaffold: &Scaffold, grid: &TerrainGrid) -> Vec<(Cell, f32)> {
        let has = |cell: &Cell| grid.raw(cell.0, cell.1) != 0;
        let (col, row) = self.cell;
        let (right, top) = (col + scaffold.cols, row + scaffold.rows);
        if scaffold.holds_roof {
            // `Block.SupportedByDoodad`: it knows at once.
            return Vec::from_iter(Some(((col, top), 0.0)).filter(|(cell, _)| has(cell)));
        }
        let mut load = vec![];
        let mut beside = vec![((col - 1, top), BESIDE), ((right, top), BESIDE)];
        if scaffold.cols == 1 {
            // Only next to a block, and over nothing.
            let holds = has(&(col, top));
            beside.retain(|&((side, _), _)| holds && !has(&(side, row)));
        }
        load.extend((col..right).map(|col| ((col, top), NEXT)));
        load.extend(beside);
        if scaffold.holds_sides {
            for row in row..top {
                load.extend([((right, row), NEXT), ((col - 1, row), NEXT)]);
            }
        }
        load.retain(|(cell, _)| has(cell));
        load
    }
}

fn throw_leaves(fb: &mut PlayerFeedback, pos: Vec2, force: Vec2) {
    let leaves = VfxEvent::Bits {
        bits: Bits::Leaf,
        pos: pos + Vec2::new(0.0, 3.0),
        spread: 4.0,
        force: (force.x.abs() + force.y.abs()) * 0.2,
        vel: Vec2::new(force.x * 0.2, 25.0 + force.y * 0.15),
    };
    emit_vfx(&mut fb.vfx, leaves);
}

/// `GibHolder.ExplodeFromPoint` of a web or of a trash bag.
fn burst(fb: &mut PlayerFeedback, bits: Bits, pos: Vec2) {
    let (spread, force, rise) = match bits {
        Bits::Web => (10.0, 40.0, 0.0),
        Bits::Slime => (14.0, 5.0, 0.0),
        _ => {
            // `TrashBag.Death`.
            emit_sfx(&mut fb.sfx, Sfx::TrashBreak);
            let dirt = VfxEvent::TileChip {
                pos,
                wood: false,
                count: 12,
            };
            emit_vfx(&mut fb.vfx, dirt);
            (4.0, 35.0, 50.0)
        }
    };
    let bits = VfxEvent::Bits {
        bits,
        pos,
        spread,
        force,
        vel: Vec2::new(0.0, rise),
    };
    emit_vfx(&mut fb.vfx, bits);
}

/// `DoodadPiece.Launch`: a piece with the look `sprite` falls from `at`.
pub fn drop_piece(commands: &mut Commands, piece: &'static DecorPiece, sprite: Sprite, at: Vec3) {
    let turns = Quat::from_rotation_z(piece.turns as f32 * FRAC_PI_2);
    let falling = FallingPiece {
        piece,
        at: at.truncate(),
        speed: 0.0,
        shakes: piece.delay,
    };
    let place = Transform::from_translation(at).with_rotation(turns);
    let offset = picture(&piece.cell, false).1;
    commands
        .spawn((falling, place, Visibility::Inherited))
        .with_child((sprite, Transform::from_translation(offset.extend(0.0))));
}

/// `DoodadPiece.Death`.
fn shatter(fb: &mut PlayerFeedback, piece: &DecorPiece, at: Vec2, speed: f32) {
    let force = 80.0 + (speed / 3.0 - 50.0).clamp(0.0, 200.0);
    let bits = VfxEvent::Bits {
        bits: piece.bits,
        pos: at,
        spread: piece.size,
        force,
        vel: Vec2::new(0.0, force * 0.7),
    };
    emit_vfx(&mut fb.vfx, bits);
    let sound = match piece.bits {
        Bits::Bone => Sfx::SkullBreak,
        Bits::Pot => Sfx::PotBreak,
        Bits::Glass => Sfx::BottleBreak,
        Bits::Wire => Sfx::WireLand,
        Bits::Wood | Bits::DarkWood | Bits::Bamboo => Sfx::ScaffoldBreak,
        Bits::Cardboard | Bits::FileCabinet | Bits::RubbishBin => Sfx::MetalBreak,
        _ => return,
    };
    emit_sfx(&mut fb.sfx, sound);
}

/// `Map.DamageDoodads`, `Doodad.Death` and `Doodad.Collapse`.
#[allow(clippy::type_complexity)]
pub fn strike_decor(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut blows: Blows,
    mut decors: Query<
        (Entity, &mut Decor, &mut Sprite, &Transform, Option<&Pane>),
        Without<Bullet>,
    >,
) {
    let (targets, shells): (Vec<Entity>, Vec<Shell>) = decors
        .iter()
        .filter(|(_, decor, ..)| !decor.is_bare)
        .map(|(entity, decor, ..)| (entity, decor.shell()))
        .unzip();
    let struck = blows.through(&shells, SHOT_REACH);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    let image = |sheet| sprites.as_deref().map(|sprites| sprites.decor(sheet));
    let mut shot = vec![];
    for blow in struck {
        let entity = targets[blow.index];
        let Ok((_, mut decor, mut sprite, ..)) = decors.get_mut(entity) else {
            continue;
        };
        if decor.is_bare {
            continue;
        }
        let Some(loss) = decor.take(blow.damage) else {
            continue;
        };
        let tough = decor.def.toughness.as_ref();
        let is_leafy = tough.is_some_and(|tough| tough.is_leafy);
        if is_leafy {
            throw_leaves(&mut blows.fb, shells[blow.index].center, blow.force);
        }
        if let Loss::Everything = loss {
            decor.is_bare = true;
            match tough.and_then(|tough| tough.skeleton) {
                Some(skeleton) => decor.sheet = skeleton,
                None => shot.push(entity),
            }
        }
        if is_leafy {
            let sound = match loss {
                Loss::Leaves => Sfx::BushHit,
                Loss::Everything => Sfx::BushDeath,
            };
            emit_sfx(&mut blows.fb.sfx, sound);
        }
        if let Some(image) = image(decor.sheet) {
            sprite.image = image;
        }
    }
    let mut next = vec![];
    for (entity, mut decor, mut sprite, tf, pane) in &mut decors {
        let def = decor.def;
        decor.spared = (decor.spared - dt).max(0.0);
        if def.frames > 1 {
            decor.clock += dt;
            let frame = (decor.clock / def.frame_time) as usize % def.frames;
            let size = Vec2::new(def.cell.rect[2], def.cell.rect[3]);
            let cell = Vec2::new((frame % def.in_row) as f32, (frame / def.in_row) as f32);
            let corner = Vec2::new(def.cell.rect[0], def.cell.rect[1]) + cell * size;
            sprite.rect = Some(Rect::from_corners(corner, corner + size));
        }
        if let Some(left) = &mut decor.falls {
            *left -= dt;
        }
        let is_shot = shot.contains(&entity);
        let has_lost_base = decor
            .bases
            .iter()
            .any(|&(col, row)| !grid.is_solid(col, row));
        let has_lost_roof = decor
            .roof
            .is_some_and(|top| !grid.roofs.held.contains(&top));
        let has_lost_hold = has_lost_base || has_lost_roof;
        if !is_shot && !has_lost_hold && decor.falls.is_none_or(|left| left > 0.0) {
            continue;
        }
        blows.commands.entity(entity).try_despawn();
        if let Some(pane) = pane {
            pane.burst(&mut blows.fb, Vec2::ZERO);
        }
        if let Some(bits) = def.gibs {
            burst(&mut blows.fb, bits, tf.translation.truncate());
        }
        let side = if decor.is_mirrored { -1.0 } else { 1.0 };
        for piece in def.pieces {
            let at = center(decor.cell) + Vec2::new(piece.from[0] * side, piece.from[1]);
            if is_shot {
                shatter(&mut blows.fb, piece, at, 0.0);
                continue;
            }
            let sprite = Sprite {
                image: image(piece.sheet).unwrap_or_default(),
                rect: Some(picture(&piece.cell, false).0),
                flip_x: piece.mirrored != decor.is_mirrored,
                ..default()
            };
            drop_piece(
                &mut blows.commands,
                piece,
                sprite,
                at.extend(tf.translation.z),
            );
        }
        if let Some(scaffold) = &def.scaffold {
            next.extend(decor.above);
            for (cell, left) in decor.load(scaffold, &grid) {
                blows.commands.spawn(Crumbling { cell, left });
            }
        }
    }
    for above in next {
        if let Ok((_, mut decor, ..)) = decors.get_mut(above) {
            decor.falls.get_or_insert(NEXT);
        }
    }
}

/// `Block.CollapseForced`.
pub fn crumble(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut blocks: Query<(Entity, &mut Crumbling)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut block) in &mut blocks {
        block.left -= dt;
        if block.left > 0.0 {
            continue;
        }
        commands.entity(entity).try_despawn();
        let (col, row) = block.cell;
        if let (Ok(col), Ok(row)) = (usize::try_from(col), usize::try_from(row)) {
            grid.roofs.held.remove(&(col, row));
            if is_loose(grid.raw(block.cell.0, block.cell.1)) {
                grid.disturb(block.cell.0, block.cell.1);
                continue;
            }
            let at = center(block.cell);
            damage_single_cell(&mut grid, &mut fb, col, row, at, FORCED);
        }
    }
}

/// `DoodadPiece.Update`.
#[allow(clippy::too_many_arguments)]
pub fn drop_pieces(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut pieces: Query<(Entity, &mut FallingPiece, &mut Transform)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform), Without<FallingPiece>>,
) {
    const GRAVITY: f32 = 900.0;
    const DAMAGE: i32 = 3;
    /// `Mook.Damage` of `DamageType.Stun`.
    const BLIND_TIME: f32 = 4.0;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut falling, mut tf) in &mut pieces {
        let piece = falling.piece;
        if falling.shakes > 0.0 {
            falling.shakes -= dt;
            let aside = (time.elapsed_secs() * 60.0).sin();
            tf.translation.x = (falling.at.x + aside).round();
            continue;
        }
        falling.speed += GRAVITY * dt;
        let half = piece.size * 0.5;
        let down = falling.speed * dt;
        let ground = ground_below(&grid, falling.at + Vec2::new(0.0, 4.0), piece.size + 7.0);
        let mut is_broken = false;
        if let Some(ground) = ground.filter(|ground| falling.at.y - down - half < *ground) {
            falling.at.y = ground + half;
            is_broken = true;
        } else {
            falling.at.y -= down;
            if piece.stuns {
                let edge = falling.at - Vec2::new(0.0, half);
                let reach = Vec2::splat(piece.size);
                let hit = mooks.iter_mut().find(|(_, mook, ex, tf)| {
                    let feet = feet_of(tf, ex.kind.frame_dims().2);
                    mook.alive && unit_in_reach(edge, reach, feet, ex.kind.unit_size())
                });
                if let Some((victim, mut mook, mut ex, tf)) = hit {
                    let force = Vec2::new(0.0, falling.speed * 0.5);
                    let sprites = sprites.as_deref();
                    let body = (victim, &mut *mook, &mut *ex, tf);
                    batter_mook(
                        &mut commands,
                        &mut fb,
                        &mut enemy_booms,
                        sprites,
                        body,
                        DAMAGE,
                        force,
                    );
                    blind(&mut mook, &mut ex, BLIND_TIME, time.elapsed_secs());
                    is_broken = true;
                }
            }
        }
        // It falls into the depth below the level.
        if is_broken {
            shatter(&mut fb, piece, falling.at, falling.speed);
        }
        if is_broken || falling.at.y < -TILE * 4.0 {
            commands.entity(entity).try_despawn();
        }
        let at = falling.at.round();
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
    }
}
