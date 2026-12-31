use std::collections::{BTreeSet, HashSet};

use crate::alarms::{ALARM, ON_TOWER};
use crate::assets::decor_prefabs::{
    ALARM_TOWER, ALIEN_CAGE, ALIEN_DOORS, ALIEN_PIECES, AMERICA_FENCES, AMERICA_INDOOR,
    AMERICA_OUTDOOR, ASHES_CAR, BLOOD_FALL, BLOODY_WIRE, BURNING_BUSHES, BURNING_EVIL,
    BURNING_INDOOR, BUSHES, CITY_FENCES, CITY_GRASS, CITY_INDOOR, CITY_OUTDOOR, CITY_WINDOWS,
    DESERT_FENCES, DESERT_GRASS, DESERT_INDOOR, DESERT_OUTDOOR, DESERT_SCAFFOLDS_BEHIND, DecorDef,
    EVIL, FACTORY_WINDOWS, FENCES, FLOTSAM, FOREST_BUSHES, FOREST_INDOOR, FOREST_OUTDOOR,
    HELICOPTER_WRECK, HELL_FENCES, HELL_GULL, HELL_WINDOWS, HELL_ZIPLINE_POSTS, HELL_ZIPLINES,
    INDOOR, LONG_GRASS, MOOK_DOORS, OUTDOOR, POLES, REFUGEE_PROPS, SCAFFOLDS, SCAFFOLDS_BEHIND,
    SEWAGE, SKULL_PILE, STONE_WINDOWS, TEMPLE_BACKGROUNDS, TOWERS, TRENCH_BACKGROUNDS,
    TUTORIAL_ARROWS, TUTORIAL_ARROWS_DIAGONAL, VAULT_WINDOWS, VENTS, WEBS, ZIPLINE_POSTS, ZIPLINES,
};
use crate::level::{BiomeTheme, Doodad};
use crate::roofs::POLE;
use crate::terrain::TerrainGrid;

use super::{
    ALIEN_GROUND, Cell, FACTORY_WINDOW, FENCE, FIRST_REFUGEE, FIRST_WEB, GRASS, RANDOM_BEHIND,
    REFUGEES, STONE_WINDOW, TUTORIAL, WRECK,
};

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

pub(super) fn prefab(d: &Doodad, grid: &TerrainGrid) -> Option<&'static DecorDef> {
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

/// `HideTerrain`: the cells of the back wall that the windows take the place of.
pub fn windows(grid: &TerrainGrid, doodads: &[Doodad]) -> HashSet<Cell> {
    let is_window = |d: &&Doodad| matches!(d.dtype, FACTORY_WINDOW | STONE_WINDOW | 76 | 78 | 85);
    let cells = doodads.iter().filter(is_window).flat_map(|d| {
        let [cols, rows] = prefab(d, grid).map_or([0; 2], |def| def.hides);
        (0..cols).flat_map(move |col| (0..rows).map(move |row| (d.x + col, d.y + row)))
    });
    cells.collect()
}
