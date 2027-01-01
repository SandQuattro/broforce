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

fn push_def_sheets(def: &'static DecorDef, out: &mut BTreeSet<&'static str>) {
    out.insert(def.sheet);
    if let Some(tough) = &def.toughness {
        if let Some(s) = tough.damaged {
            out.insert(s);
        }
        if let Some(s) = tough.skeleton {
            out.insert(s);
        }
    }
    for piece in def.pieces {
        out.insert(piece.sheet);
    }
    for layer in def.layers {
        out.insert(layer.sheet);
    }
    if let Some(grass) = &def.grass {
        for s in grass.bloody {
            out.insert(s);
        }
    }
    if def.body.is_some() {
        out.insert(OUTDOOR[0].sheet);
    }
}

/// Only the decoration sheets that `level` and `grid` can actually reference.
pub fn sheets_for_level(
    level: &crate::level::LevelData,
    grid: &TerrainGrid,
) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let theme = level.biome_theme();
    let is_city_non_america = grid.is_city && grid.theme != BiomeTheme::America;
    let mut has_tower = false;
    let mut has_mook_door = false;
    let mut has_alien_door = false;
    let mut has_zipline = false;
    let mut has_sewage = false;
    let mut has_wire = false;

    for d in &level.doodads {
        if let Some(def) = prefab(d, grid) {
            push_def_sheets(def, &mut out);
        }
        if is_wire(d, is_city_non_america) {
            has_wire = true;
        }
        match d.dtype {
            super::TOWER => has_tower = true,
            10 => has_mook_door = true,
            68 => has_alien_door = true,
            crate::ziplines::ZIPLINE => has_zipline = true,
            crate::doodads::ALIEN_CAGE => {
                out.insert(ALIEN_CAGE.sheet);
            }
            super::TREE if grid.is_hell => {
                out.insert(HELL_GULL);
            }
            GRASS if grid.is_city && d.variation >= 2 => has_sewage = true,
            GRASS if grid.is_hell && d.variation == 3 => {
                out.insert(SKULL_PILE);
            }
            STONE_WINDOW if grid.is_hell => {
                out.insert(BLOOD_FALL.sheet);
            }
            _ => {}
        }
    }

    if grid.is_city {
        out.insert(ASHES_CAR.sheet);
    }
    if has_wire {
        out.insert(BLOODY_WIRE);
        if let Some(fence) = CITY_FENCES.get(1) {
            push_def_sheets(fence, &mut out);
        }
    }
    if has_tower {
        let idx = match theme {
            BiomeTheme::City => 1,
            BiomeTheme::BurningJungle => 2,
            _ => 0,
        };
        for def in TOWERS[idx] {
            push_def_sheets(def, &mut out);
        }
    }
    if has_mook_door {
        for def in MOOK_DOORS {
            out.insert(def.front.sheet);
            out.insert(def.behind.sheet);
            if let Some(part) = def.leaf {
                out.insert(part.sheet);
            }
            for s in def.ruins {
                out.insert(s);
            }
        }
    }
    if has_alien_door {
        for def in ALIEN_DOORS {
            out.insert(def.front.sheet);
            out.insert(def.behind.sheet);
            if let Some(part) = def.middle {
                out.insert(part.sheet);
            }
            if let Some(part) = def.middle_collapsed {
                out.insert(part.sheet);
            }
        }
    }
    if has_zipline {
        let posts = if grid.is_hell {
            HELL_ZIPLINE_POSTS
        } else {
            ZIPLINE_POSTS
        };
        for def in posts {
            push_def_sheets(def, &mut out);
        }
        let lines = if grid.is_hell {
            HELL_ZIPLINES
        } else {
            ZIPLINES
        };
        for def in lines {
            out.insert(def.cable.sheet);
            for part in def.pole.iter().flatten().chain(def.cable.clothes) {
                out.insert(part.sheet);
            }
        }
    }
    if has_sewage {
        out.insert(SEWAGE);
        for item in FLOTSAM {
            out.insert(item.sheet);
        }
    }
    out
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
