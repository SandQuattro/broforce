use bevy::prelude::*;

use crate::alarms::equip_tower;
use crate::assets::decor_prefabs::{
    ALARM_TOWER, Body, DecorDef, Fits, Flip, HELICOPTER_WRECK, HELL_GULL, HELL_TREE_GULLS, OUTDOOR,
    Strip, TOWER_LEDGES, TOWERS, TREE_GULLS,
};
use crate::cars::Car;
use crate::corpse_cages::Fly;
use crate::cross::perch_gull;
use crate::doodads::DoodadSprites;
use crate::doors::Pane;
use crate::grass::plant;
use crate::hanging::chance;
use crate::hell_air::burn_wreck;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::TILE;
use crate::terrain::{OneWayPlatform, TerrainGrid, quarter_turns};
use crate::vehicles::Roofs;

use super::catalog::prefab;
use super::{
    Cell, Decor, GULL_DEPTH, Impaled, LIFT, Ledge, TOWER, TREE, base, center, layer, picture,
};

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
