use std::collections::HashSet;
use std::fs;

use bevy::math::Vec2;

use crate::assets::sprites::local_assets_dir;
use crate::constants::TILE_SIZE;
use crate::world::BackwallKind;
use crate::world::collapse::find_unsupported_wood;
use crate::world::tilemap::{TileKind, TileMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecorKind {
    PalmTall,
    PalmShort,
    Bush,
    BgDrums,
    BgCrate,
    OutpostBanner,
    SignPost,
    SkullSpike,
    SpawnTruck,
}

#[derive(Debug, Clone, Copy)]
pub struct DoodadPlacement {
    pub x: i32,
    pub y: i32,
    pub dtype: u16,
    pub variation: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct DecorPlacement {
    pub tile_x: usize,
    pub tile_y: usize,
    pub kind: DecorKind,
    pub flip_x: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Scenery {
    DistantTrees,
    Hill,
    Canopy,
    Cloud,
    Fern,
}

#[derive(Debug, Clone, Copy)]
pub struct SceneryPlacement {
    pub pos: Vec2,
    pub kind: Scenery,
    pub variant: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Biome {
    TropicalDay,
    FortressDusk,
    SawmillAmber,
    QuarryCanyon,
    NightOps,
    SunsetDocks,
    VolcanicPass,
    PowerGrid,
    FortifiedHarbor,
    SkyCitadel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemySpawnKind {
    Grunt,
    Bomber,
    Heavy,
    Grenadier,
    Spotter,
    Turret,
}

#[derive(Debug, Clone, Copy)]
pub struct MissionSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub biome: Biome,
    pub ascii: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelValidationError {
    pub mission_id: String,
    pub message: String,
    pub coord: Option<(usize, usize)>,
}

impl std::fmt::Display for LevelValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.coord {
            Some((x, y)) => write!(f, "{} at ({x}, {y}): {}", self.mission_id, self.message),
            None => write!(f, "{}: {}", self.mission_id, self.message),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LevelSpawnData {
    pub id: &'static str,
    pub name: &'static str,
    pub biome: Biome,
    pub map: TileMap,
    pub player_spawn: Vec2,
    pub checkpoint: Option<Vec2>,
    pub extra_checkpoints: Vec<Vec2>,
    pub helicopter: Vec2,
    pub pure_evil: Option<Vec2>,
    pub boss_spawn: Option<Vec2>,
    pub air_boss_spawn: Option<Vec2>,
    pub generators: Vec<Vec2>,
    pub ignited_tiles: Vec<(usize, usize)>,
    pub cages: Vec<Vec2>,
    pub barrels: Vec<Vec2>,
    pub enemies: Vec<(Vec2, EnemySpawnKind)>,
    pub explicit_backwalls: Option<Vec<BackwallKind>>,
    pub explicit_decor: Option<Vec<DecorPlacement>>,
    /// Raw original DoodadList entries (rendered from prefab composites for Level1a).
    pub doodads: Vec<DoodadPlacement>,
    pub scenery: Vec<SceneryPlacement>,
}

/// Ordered campaign mission registry (Stage 0.9: full 10-mission campaign with stable IDs & biomes).
pub const MISSIONS: &[MissionSpec] = &[
    MissionSpec {
        id: "jungle_outpost",
        name: "STAGE 1: JUNGLE OUTPOST",
        biome: Biome::TropicalDay,
        ascii: LEVEL_1_ASCII,
    },
    MissionSpec {
        id: "iron_fortress",
        name: "STAGE 2: IRON FORTRESS",
        biome: Biome::FortressDusk,
        ascii: LEVEL_2_ASCII,
    },
    MissionSpec {
        id: "sawmill",
        name: "STAGE 3: SAWMILL",
        biome: Biome::SawmillAmber,
        ascii: LEVEL_3_SAWMILL_ASCII,
    },
    MissionSpec {
        id: "quarry",
        name: "STAGE 4: QUARRY",
        biome: Biome::QuarryCanyon,
        ascii: LEVEL_4_QUARRY_ASCII,
    },
    MissionSpec {
        id: "radio_relay",
        name: "STAGE 5: RADIO RELAY",
        biome: Biome::NightOps,
        ascii: LEVEL_5_RADIO_ASCII,
    },
    MissionSpec {
        id: "harbor_docks",
        name: "STAGE 6: HARBOR DOCKS",
        biome: Biome::SunsetDocks,
        ascii: LEVEL_6_DOCKS_ASCII,
    },
    MissionSpec {
        id: "mountain_pass",
        name: "STAGE 7: MOUNTAIN PASS",
        biome: Biome::VolcanicPass,
        ascii: LEVEL_7_MOUNTAIN_PASS_ASCII,
    },
    MissionSpec {
        id: "power_plant",
        name: "STAGE 8: POWER PLANT",
        biome: Biome::PowerGrid,
        ascii: LEVEL_8_POWER_PLANT_ASCII,
    },
    MissionSpec {
        id: "fortified_dock",
        name: "STAGE 9: FORTIFIED DOCK",
        biome: Biome::FortifiedHarbor,
        ascii: LEVEL_9_FORTIFIED_DOCK_ASCII,
    },
    MissionSpec {
        id: "sky_citadel",
        name: "STAGE 10: SKY CITADEL",
        biome: Biome::SkyCitadel,
        ascii: LEVEL_10_SKY_CITADEL_ASCII,
    },
];

pub fn level_count() -> usize {
    MISSIONS.len()
}

/// Looks up a mission strictly by stable ID; unknown IDs never fall back to another mission.
#[allow(dead_code)]
pub fn mission_by_id(id: &str) -> Option<&'static MissionSpec> {
    MISSIONS.iter().find(|m| m.id == id)
}

/// Builds and validates mission `index`. Returns an error for out-of-range indices or invalid maps.
pub fn try_build_level(index: usize) -> Result<LevelSpawnData, LevelValidationError> {
    #[cfg(not(test))]
    if let Some(orig) = try_load_extracted_mission(index) {
        return Ok(orig);
    }

    let spec = MISSIONS.get(index).ok_or_else(|| LevelValidationError {
        mission_id: format!("index:{index}"),
        message: format!("unknown mission index {index} (total {})", MISSIONS.len()),
        coord: None,
    })?;
    validate_mission(spec)
}

/// Extracted 1-to-1 original Broforce campaign maps (`WM_Intro` + `WM_Mission1`) mapped onto
/// campaign indices 0..6 when `assets/local/levels/*.map` is present.
pub const EXTRACTED_MISSIONS: &[(usize, &str, &str, &str, Biome)] = &[
    (
        0,
        "levels/level1a.map",
        "jungle_outpost",
        "STAGE 1: JUNGLE OUTPOST",
        Biome::TropicalDay,
    ),
    (
        1,
        "levels/level1.map",
        "iron_fortress",
        "STAGE 2: BRIDGE ASSAULT",
        Biome::TropicalDay,
    ),
    (
        2,
        "levels/level2b.map",
        "sawmill",
        "STAGE 3: JUNGLE STRONGHOLD",
        Biome::FortressDusk,
    ),
    (
        3,
        "levels/level2.map",
        "quarry",
        "STAGE 4: FORTRESS ASCENT",
        Biome::SawmillAmber,
    ),
    (
        4,
        "levels/level3b.map",
        "radio_relay",
        "STAGE 5: DEEP JUNGLE",
        Biome::QuarryCanyon,
    ),
    (
        5,
        "levels/level_trucks.map",
        "harbor_docks",
        "STAGE 6: CONVOY CANYON",
        Biome::SunsetDocks,
    ),
];

/// Backwards-compatible helper for Stage 1 (`Level1a`).
#[allow(dead_code)]
pub fn try_load_extracted_level1a() -> Option<LevelSpawnData> {
    try_load_extracted_mission(0)
}

/// Loads one of the 6 extracted 1-to-1 original Broforce campaign maps from `assets/local/levels/`.
/// Returns `None` if the local file is absent (e.g. headless CI without Broforce.app).
pub fn try_load_extracted_mission(index: usize) -> Option<LevelSpawnData> {
    let &(_, rel_path, id, name, biome) = EXTRACTED_MISSIONS.iter().find(|m| m.0 == index)?;
    let root = local_assets_dir();
    let path = {
        let p = root.join(rel_path);
        if p.exists() {
            p
        } else if index == 0 {
            root.join("level1a.map")
        } else {
            return None;
        }
    };
    if index == 0 {
        let full = root.join("levels/level1a.full");
        if full.exists()
            && let Some(level) = try_load_level1a_full(&full, id, name, biome)
        {
            return Some(level);
        }
    }
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines().peekable();
    let header = lines.next()?;
    let mut dims = header.split_whitespace();
    let width: usize = dims.next()?.parse().ok()?;
    let height: usize = dims.next()?.parse().ok()?;
    if width == 0 || height == 0 {
        return None;
    }

    // Optional `SPAWN x y` line written by the multi-mission extractor
    let mut spawn_tile = (6usize, 11usize);
    if let Some(&next_line) = lines.peek()
        && let Some(rest) = next_line.strip_prefix("SPAWN ")
    {
        let mut sp = rest.split_whitespace();
        if let (Some(sx), Some(sy)) = (
            sp.next().and_then(|s| s.parse::<usize>().ok()),
            sp.next().and_then(|s| s.parse::<usize>().ok()),
        ) {
            spawn_tile = (sx.min(width - 1), sy.min(height - 1));
        }
        lines.next();
    }

    let mut map = TileMap::new(width, height);
    let mut barrels = Vec::new();
    let mut backwalls = vec![BackwallKind::None; width * height];

    // 1. Foreground terrain grid (top row y=height-1 down to y=0)
    for row_idx in 0..height {
        let line = lines.next()?;
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().take(width).enumerate() {
            match ch {
                '#' => map.set_raw(x, y, TileKind::Dirt, 1),
                'S' => map.set_raw(x, y, TileKind::Stone, 2),
                '=' => map.set_raw(x, y, TileKind::Wood, 4),
                'W' => map.set_raw(x, y, TileKind::Wood, 18),
                'H' => map.set_raw(x, y, TileKind::Ladder, 6),
                'O' => {
                    map.set_raw(x, y, TileKind::Empty, 16);
                    barrels.push(TileMap::tile_to_world(x, y));
                }
                _ => {}
            }
        }
    }

    // 2. Explicit background wall grid (`e` = recessed earth, `b` = recessed bunker stone)
    for row_idx in 0..height {
        let line = lines.next()?;
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().take(width).enumerate() {
            backwalls[y * width + x] = match ch {
                'e' => BackwallKind::Earth,
                'b' => BackwallKind::Bunker,
                _ => BackwallKind::None,
            };
        }
    }

    // Ensure earth cliffs behind solid dirt also reveal dark recessed earth when blown open
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if backwalls[idx] == BackwallKind::None
                && map.get_kind(x as i32, y as i32) == TileKind::Dirt
                && map.get_kind(x as i32, y as i32 - 1).is_solid()
            {
                backwalls[idx] = BackwallKind::Earth;
            }
        }
    }

    // Upgrade exposed top dirt tiles to GrassDirt (open sky + recessed jungle shaft floors!)
    for y in 0..height {
        for x in 0..width {
            if map.get_kind(x as i32, y as i32) == TileKind::Dirt {
                let above_solid = map.get_kind(x as i32, y as i32 + 1).is_solid();
                let above_bg = if y + 1 < height {
                    backwalls[(y + 1) * width + x]
                } else {
                    BackwallKind::None
                };
                if !above_solid && above_bg != BackwallKind::Bunker {
                    map.set(x, y, TileKind::GrassDirt);
                }
            }
        }
    }

    // 3. Exact DoodadList records
    let mut cages = Vec::new();
    let mut checkpoints = Vec::new();
    let mut pure_evil: Option<Vec2> = None;
    let mut helicopter =
        TileMap::tile_to_world(width.saturating_sub(14), height.saturating_sub(12));
    let mut enemies = Vec::new();
    let mut decor = Vec::new();
    let mut scenery = Vec::new();
    if index == 0 {
        decor.push(DecorPlacement {
            tile_x: 3,
            tile_y: 11,
            kind: DecorKind::SpawnTruck,
            flip_x: false,
        });
    } else if spawn_tile.0 >= 2 {
        decor.push(DecorPlacement {
            tile_x: spawn_tile.0.saturating_sub(2),
            tile_y: spawn_tile.1,
            kind: DecorKind::SpawnTruck,
            flip_x: false,
        });
    }

    let mut banner_xs = HashSet::new();
    let mut mook_idx = 0usize;
    for line in lines {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("DOODAD") {
            continue;
        }
        let (Some(dx), Some(dy), Some(dtype), Some(var)) = (
            parts.next().and_then(|s| s.parse::<usize>().ok()),
            parts.next().and_then(|s| s.parse::<usize>().ok()),
            parts.next().and_then(|s| s.parse::<u16>().ok()),
            parts.next().and_then(|s| s.parse::<i32>().ok()),
        ) else {
            continue;
        };
        if dx >= width || dy >= height {
            continue;
        }
        let wpos = TileMap::tile_to_world(dx, dy);
        match dtype {
            15..=18 | 20 if index == 0 => {
                let kind = match dtype {
                    15 => Scenery::DistantTrees,
                    16 => Scenery::Hill,
                    17 => Scenery::Canopy,
                    18 => Scenery::Cloud,
                    _ => Scenery::Fern,
                };
                scenery.push(SceneryPlacement {
                    pos: wpos,
                    kind,
                    variant: var,
                });
            }
            // Map records point at the upper-left tile of a 2x2 cell.
            1 => cages.push(wpos + Vec2::new(0.5, -0.5) * TILE_SIZE),
            3 => checkpoints.push(wpos),
            4 => {
                // PureEvil Devil / Evil General objective -> helicopter extraction LZ right above!
                pure_evil = Some(wpos);
                helicopter = wpos;
            }
            5 => {
                // Mix in bombers/heavies/grenadiers on later original levels while keeping Stage 1 pure grunts
                let kind = if index == 0 {
                    EnemySpawnKind::Grunt
                } else {
                    match (mook_idx + index) % 7 {
                        2 => EnemySpawnKind::Bomber,
                        5 => EnemySpawnKind::Grenadier,
                        6 if index >= 2 => EnemySpawnKind::Heavy,
                        _ => EnemySpawnKind::Grunt,
                    }
                };
                mook_idx += 1;
                enemies.push((wpos, kind));
            }
            11 => {
                // DoodadType::OutdoorDoodad (11): skull-on-stick before bridges on open jungle cliffs;
                // industrial drums/crates inside fortress zones.
                let inside_fortress = backwalls[dy * width + dx] != BackwallKind::None || dx >= 35;
                decor.push(DecorPlacement {
                    tile_x: dx,
                    tile_y: dy,
                    kind: if !inside_fortress {
                        if index == 0 && var == 2 {
                            DecorKind::SignPost
                        } else if index == 0 && dx == 13 && dy == 11 {
                            DecorKind::SkullSpike
                        } else {
                            DecorKind::Bush
                        }
                    } else if (dx + dy) % 2 == 0 {
                        DecorKind::BgDrums
                    } else {
                        DecorKind::BgCrate
                    },
                    flip_x: var % 2 != 0,
                });
            }
            12 => {
                let inside_fortress = backwalls[dy * width + dx] != BackwallKind::None || dx >= 35;
                decor.push(DecorPlacement {
                    tile_x: dx,
                    tile_y: dy,
                    kind: if !inside_fortress {
                        DecorKind::Bush
                    } else if (dx + dy) % 2 == 0 {
                        DecorKind::BgCrate
                    } else {
                        DecorKind::BgDrums
                    },
                    flip_x: dx % 2 == 0,
                });
            }
            13 => decor.push(DecorPlacement {
                tile_x: dx,
                tile_y: dy,
                kind: DecorKind::Bush,
                flip_x: dx % 2 == 0,
            }),
            14 | 19 => {
                // Foreground and background trees have separate silhouettes.
                let on_ground = dy > 0
                    && map.get_kind(dx as i32, dy as i32) == TileKind::Empty
                    && map.get_kind(dx as i32, dy as i32 - 1).is_solid()
                    && backwalls[dy * width + dx] == BackwallKind::None;
                if on_ground {
                    decor.push(DecorPlacement {
                        tile_x: dx,
                        tile_y: dy,
                        kind: if dtype == 14 {
                            DecorKind::PalmTall
                        } else {
                            DecorKind::PalmShort
                        },
                        flip_x: var == 1 || (var < 0 && dx % 2 == 1),
                    });
                }
            }
            40 if banner_xs.insert((dx, dy)) => {
                decor.push(DecorPlacement {
                    tile_x: dx,
                    tile_y: dy,
                    kind: DecorKind::OutpostBanner,
                    flip_x: false,
                });
            }
            _ => {}
        }
    }

    // A checkpoint takes precedence over a decorative banner on the same pole.
    decor.retain(|d| {
        d.kind != DecorKind::OutpostBanner
            || !checkpoints.contains(&TileMap::tile_to_world(d.tile_x, d.tile_y))
    });

    // Convert any single crate resting only on a barrel or floating prop into decorative BgCrate
    // so structural collapse never triggers prematurely on load.
    for (ux, uy) in find_unsupported_wood(&map) {
        map.set(ux, uy, TileKind::Empty);
        decor.push(DecorPlacement {
            tile_x: ux,
            tile_y: uy,
            kind: DecorKind::BgCrate,
            flip_x: false,
        });
    }
    let _ = map.take_dirty_tiles();

    let mut cp_iter = checkpoints.into_iter();
    let checkpoint = cp_iter.next();
    let extra_checkpoints: Vec<Vec2> = cp_iter.collect();

    Some(LevelSpawnData {
        id,
        name,
        biome,
        map,
        player_spawn: TileMap::tile_to_world(spawn_tile.0, spawn_tile.1),
        checkpoint,
        extra_checkpoints,
        helicopter,
        pure_evil,
        boss_spawn: None,
        air_boss_spawn: None,
        generators: Vec::new(),
        ignited_tiles: Vec::new(),
        cages,
        barrels,
        enemies,
        explicit_backwalls: Some(backwalls),
        explicit_decor: Some(decor),
        doodads: Vec::new(),
        scenery,
    })
}

/// Lossless Level1a description written by `scripts/extract_level1_prefabs.py`:
/// ASCII grids for gameplay plus the original raw TerrainType hex rows and every
/// `DoodadList` row (including negative/out-of-bounds background objects).
fn try_load_level1a_full(
    path: &std::path::Path,
    id: &'static str,
    name: &'static str,
    biome: Biome,
) -> Option<LevelSpawnData> {
    let text = fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let mut dims = lines.next()?.split_whitespace();
    let width: usize = dims.next()?.parse().ok()?;
    let height: usize = dims.next()?.parse().ok()?;
    let spawn_line = lines.next()?;
    let mut sp = spawn_line.strip_prefix("SPAWN ")?.split_whitespace();
    let spawn_x: usize = sp.next()?.parse().ok()?;
    let spawn_y: usize = sp.next()?.parse().ok()?;

    let mut map = TileMap::new(width, height);
    let mut barrels = Vec::new();
    let mut backwalls = vec![BackwallKind::None; width * height];

    for row_idx in 0..height {
        let line = lines.next()?;
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().take(width).enumerate() {
            match ch {
                '#' => map.set_raw(x, y, TileKind::Dirt, 1),
                'S' => map.set_raw(x, y, TileKind::Stone, 2),
                '=' => map.set_raw(x, y, TileKind::Wood, 4),
                'W' => map.set_raw(x, y, TileKind::Wood, 18),
                'H' => map.set_raw(x, y, TileKind::Ladder, 6),
                'O' => {
                    map.set_raw(x, y, TileKind::Empty, 16);
                    barrels.push(TileMap::tile_to_world(x, y));
                }
                _ => {}
            }
        }
    }
    for row_idx in 0..height {
        let line = lines.next()?;
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().take(width).enumerate() {
            backwalls[y * width + x] = match ch {
                'e' => BackwallKind::Earth,
                'b' => BackwallKind::Bunker,
                _ => BackwallKind::None,
            };
        }
    }
    // Raw terrain rows replace the lossy ASCII terrain bytes.
    if lines.next()? == "RAWFG" {
        for row_idx in 0..height {
            let line = lines.next()?;
            let y = height - 1 - row_idx;
            for x in 0..width {
                let byte = u8::from_str_radix(line.get(x * 2..x * 2 + 2)?, 16).ok()?;
                map.set_cell_terrain(x, y, byte);
            }
        }
    }
    if lines.next()? == "RAWBG" {
        for _ in 0..height {
            lines.next()?;
        }
    }
    let mut doodads = Vec::new();
    for line in lines {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("DOODAD") {
            continue;
        }
        let (Some(dx), Some(dy), Some(dtype), Some(var)) = (
            parts.next().and_then(|v| v.parse::<i32>().ok()),
            parts.next().and_then(|v| v.parse::<i32>().ok()),
            parts.next().and_then(|v| v.parse::<u16>().ok()),
            parts.next().and_then(|v| v.parse::<i32>().ok()),
        ) else {
            continue;
        };
        doodads.push(DoodadPlacement {
            x: dx,
            y: dy,
            dtype,
            variation: var,
        });
    }

    // Same gameplay upgrades as the legacy parser.
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if backwalls[idx] == BackwallKind::None
                && map.get_kind(x as i32, y as i32) == TileKind::Dirt
                && map.get_kind(x as i32, y as i32 - 1).is_solid()
            {
                backwalls[idx] = BackwallKind::Earth;
            }
        }
    }
    for y in 0..height {
        for x in 0..width {
            if map.get_kind(x as i32, y as i32) == TileKind::Dirt {
                let above_solid = map.get_kind(x as i32, y as i32 + 1).is_solid();
                let above_bg = if y + 1 < height {
                    backwalls[(y + 1) * width + x]
                } else {
                    BackwallKind::None
                };
                if !above_solid && above_bg != BackwallKind::Bunker {
                    map.set_kind_keep_terrain(x, y, TileKind::GrassDirt);
                }
            }
        }
    }

    let mut cages = Vec::new();
    let mut checkpoints = Vec::new();
    let mut pure_evil: Option<Vec2> = None;
    let mut helicopter =
        TileMap::tile_to_world(width.saturating_sub(14), height.saturating_sub(12));
    let mut enemies = Vec::new();
    let mut mook_idx = 0usize;
    for d in &doodads {
        if d.x < 0 || d.y < 0 || d.x as usize >= width || d.y as usize >= height {
            if d.dtype == 4 {
                // Objective markers may live slightly outside the trimmed playfield.
            } else {
                continue;
            }
        }
        let x = d.x.max(0) as usize;
        let y = d.y.max(0) as usize;
        let wpos = TileMap::tile_to_world(x, y);
        match d.dtype {
            1 | 2 => cages.push(wpos + Vec2::new(0.5, -0.5) * TILE_SIZE),
            3 => checkpoints.push(wpos),
            4 => {
                pure_evil = Some(wpos);
                helicopter = wpos;
            }
            5 => {
                let kind = if mook_idx % 3 == 2 {
                    EnemySpawnKind::Bomber
                } else {
                    EnemySpawnKind::Grunt
                };
                mook_idx += 1;
                enemies.push((wpos, kind));
            }
            _ => {}
        }
    }
    // Original Level1a starts with the Broforce truck behind the player.
    let mut decor = vec![DecorPlacement {
        tile_x: 3,
        tile_y: 11,
        kind: DecorKind::SpawnTruck,
        flip_x: false,
    }];
    // Keep the same gameplay cleanup as the legacy parser: loose crates become decor.
    for (ux, uy) in find_unsupported_wood(&map) {
        let terrain = map.terrain_at(ux as i32, uy as i32);
        map.set_raw(ux, uy, TileKind::Empty, terrain);
        decor.push(DecorPlacement {
            tile_x: ux,
            tile_y: uy,
            kind: DecorKind::BgCrate,
            flip_x: false,
        });
    }
    let _ = map.take_dirty_tiles();
    let mut cp_iter = checkpoints.into_iter();
    let checkpoint = cp_iter.next();
    let extra_checkpoints: Vec<Vec2> = cp_iter.collect();
    Some(LevelSpawnData {
        id,
        name,
        biome,
        map,
        player_spawn: TileMap::tile_to_world(spawn_x, spawn_y),
        checkpoint,
        extra_checkpoints,
        helicopter,
        pure_evil,
        boss_spawn: None,
        air_boss_spawn: None,
        generators: Vec::new(),
        ignited_tiles: Vec::new(),
        cages,
        barrels,
        enemies,
        explicit_backwalls: Some(backwalls),
        explicit_decor: Some(decor),
        doodads,
        scenery: Vec::new(),
    })
}

/// Convenience wrapper for loading a known campaign index.
pub fn build_level(index: usize) -> LevelSpawnData {
    try_build_level(index).unwrap_or_else(|e| panic!("invalid built-in mission {index}: {e}"))
}

/// Validates every registered mission for unique IDs and map integrity.
pub fn validate_all_missions() -> Result<(), LevelValidationError> {
    let mut seen = HashSet::new();
    for spec in MISSIONS {
        if !seen.insert(spec.id) {
            return Err(LevelValidationError {
                mission_id: spec.id.to_string(),
                message: "duplicate mission id".to_string(),
                coord: None,
            });
        }
        let _ = validate_mission(spec)?;
    }
    Ok(())
}

/// Legend for ASCII level maps:
/// `.` = Empty air
/// `#` = Dirt (automatically becomes GrassDirt if empty directly above)
/// `S` = Stone / Concrete (resists small arms, breaks from explosions)
/// `=` = Bedrock (indestructible boundary floor/wall)
/// `W` = Wood platform/crate (soft destructible & flammable)
/// `H` = Ladder
/// `^` = Spikes (deadly hazard)
/// `P` = Player spawn (exactly one)
/// `B` = Red explosive barrel
/// `C` = Bro Cage (rescue for +1 life & random bro switch)
/// `F` = Checkpoint Flag
/// `X` = Helicopter extraction LZ (exactly one)
/// `V` = Armored Vehicle Boss ("IRON RHINO" two-phase APC)
/// `A` = Airborne Cargo Gunship Boss ("SKY FORTRESS" altitude-cycling boss)
/// `G` = Power Generator (destroying cuts power to nearby turrets)
/// `f` = Pre-ignited burning wood tile (starts fire spreading from below!)
/// `g` = Enemy Grunt (rifleman)
/// `d` = Enemy Bomber (dynamite runner)
/// `k` = Enemy Heavy (armored burst gunner)
/// `r` = Enemy Grenadier (arcing frag grenade thrower)
/// `s` = Enemy Spotter (calls one bounded reinforcement wave with flare)
/// `t` = Enemy Turret (sector-locked machine-gun nest with overheat cooldown)
pub fn validate_mission(spec: &MissionSpec) -> Result<LevelSpawnData, LevelValidationError> {
    let rows: Vec<&str> = spec
        .ascii
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .collect();

    if rows.is_empty() {
        return Err(LevelValidationError {
            mission_id: spec.id.to_string(),
            message: "mission map has no rows".to_string(),
            coord: None,
        });
    }

    let height = rows.len();
    let width = rows[0].len();
    for (row_idx, row) in rows.iter().enumerate() {
        if row.len() != width {
            return Err(LevelValidationError {
                mission_id: spec.id.to_string(),
                message: format!("row width mismatch: expected {width}, got {}", row.len()),
                coord: Some((0, height - 1 - row_idx)),
            });
        }
    }

    let mut map = TileMap::new(width, height);
    let mut player_spawn: Option<(usize, usize)> = None;
    let mut checkpoint: Option<(usize, usize)> = None;
    let mut helicopter: Option<(usize, usize)> = None;
    let mut boss_spawn = None;
    let mut air_boss_spawn = None;
    let mut generators = Vec::new();
    let mut ignited_tiles = Vec::new();
    let mut cages = Vec::new();
    let mut barrels = Vec::new();
    let mut enemies = Vec::new();

    for (row_idx, line) in rows.iter().enumerate() {
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().enumerate() {
            let world_pos = TileMap::tile_to_world(x, y);
            match ch {
                '.' => {}
                '#' => map.set(x, y, TileKind::Dirt),
                'S' => map.set(x, y, TileKind::Stone),
                '=' => map.set(x, y, TileKind::Bedrock),
                'W' => map.set(x, y, TileKind::Wood),
                'f' => {
                    map.set(x, y, TileKind::Wood);
                    ignited_tiles.push((x, y));
                }
                'H' => map.set(x, y, TileKind::Ladder),
                '^' => map.set(x, y, TileKind::Spikes),
                'P' => {
                    if player_spawn.is_some() {
                        return Err(LevelValidationError {
                            mission_id: spec.id.to_string(),
                            message: "duplicate player spawn 'P'".to_string(),
                            coord: Some((x, y)),
                        });
                    }
                    player_spawn = Some((x, y));
                }
                'X' => {
                    if helicopter.is_some() {
                        return Err(LevelValidationError {
                            mission_id: spec.id.to_string(),
                            message: "duplicate helicopter LZ 'X'".to_string(),
                            coord: Some((x, y)),
                        });
                    }
                    helicopter = Some((x, y));
                }
                'F' => checkpoint = Some((x, y)),
                'V' => boss_spawn = Some(world_pos),
                'A' => air_boss_spawn = Some(world_pos),
                'G' => generators.push(world_pos),
                'B' => barrels.push(world_pos),
                // ASCII marks the middle of the bottom row.
                'C' => cages.push(world_pos + Vec2::Y * (TILE_SIZE * 0.5)),
                'g' => enemies.push((world_pos, EnemySpawnKind::Grunt)),
                'd' => enemies.push((world_pos, EnemySpawnKind::Bomber)),
                'k' => enemies.push((world_pos, EnemySpawnKind::Heavy)),
                'r' => enemies.push((world_pos, EnemySpawnKind::Grenadier)),
                's' => enemies.push((world_pos, EnemySpawnKind::Spotter)),
                't' => enemies.push((world_pos, EnemySpawnKind::Turret)),
                other => {
                    return Err(LevelValidationError {
                        mission_id: spec.id.to_string(),
                        message: format!("invalid map character '{other}'"),
                        coord: Some((x, y)),
                    });
                }
            }
        }
    }

    let (px, py) = player_spawn.ok_or_else(|| LevelValidationError {
        mission_id: spec.id.to_string(),
        message: "missing player spawn 'P'".to_string(),
        coord: None,
    })?;
    let (hx, hy) = helicopter.ok_or_else(|| LevelValidationError {
        mission_id: spec.id.to_string(),
        message: "missing helicopter LZ 'X'".to_string(),
        coord: None,
    })?;

    // Check clear headroom above helicopter LZ so the rope ladder is always reachable
    for dy in 1..=3 {
        if map.get_kind(hx as i32, hy as i32 + dy).is_solid() {
            return Err(LevelValidationError {
                mission_id: spec.id.to_string(),
                message: "solid tile blocks helicopter rope headroom".to_string(),
                coord: Some((hx, hy + dy as usize)),
            });
        }
    }

    // Check free space at checkpoint flag if present
    if let Some((fx, fy)) = checkpoint
        && map.get_kind(fx as i32, fy as i32).is_solid()
    {
        return Err(LevelValidationError {
            mission_id: spec.id.to_string(),
            message: "checkpoint flag overlaps solid tile".to_string(),
            coord: Some((fx, fy)),
        });
    }

    // Upgrade exposed top dirt tiles to GrassDirt for crisp jungle/canyon turf
    for y in 0..height {
        for x in 0..width {
            if map.get_kind(x as i32, y as i32) == TileKind::Dirt {
                let above = map.get_kind(x as i32, y as i32 + 1);
                if !above.is_solid() {
                    map.set(x, y, TileKind::GrassDirt);
                }
            }
        }
    }

    // Verify no wooden bridges/catwalks start unsupported on frame 1
    let unsupported = find_unsupported_wood(&map);
    if let Some(&(ux, uy)) = unsupported.first() {
        return Err(LevelValidationError {
            mission_id: spec.id.to_string(),
            message: "unsupported wooden structure on initial load".to_string(),
            coord: Some((ux, uy)),
        });
    }

    // Clear initial dirty queue since level spawn will instantiate all tiles fresh
    let _ = map.take_dirty_tiles();

    Ok(LevelSpawnData {
        id: spec.id,
        name: spec.name,
        biome: spec.biome,
        map,
        player_spawn: TileMap::tile_to_world(px, py),
        checkpoint: checkpoint.map(|(fx, fy)| TileMap::tile_to_world(fx, fy)),
        extra_checkpoints: Vec::new(),
        helicopter: TileMap::tile_to_world(hx, hy),
        pure_evil: None,
        boss_spawn,
        air_boss_spawn,
        generators,
        ignited_tiles,
        cages,
        barrels,
        enemies,
        explicit_backwalls: None,
        explicit_decor: None,
        doodads: Vec::new(),
        scenery: Vec::new(),
    })
}

/// Stage 1: 96 x 20 — Jungle Outpost
const LEVEL_1_ASCII: &str = r#"
................................................................................................
................................................................................................
................................................................................................
................................................................................................
.........................................................................g....B..g..............
........................................................................HSSSWWWWSSH.............
...................................................g...B..C.............H.........H.............
..................................................H#########H...........H..k...C..H.............
.....................g..B..C..............H.......H.........H...........HWWWWWWWWWH.............
....................HWWWWWWWH.............H..d..B.H....k....H...........H....B....H.............
..........g..B..g...H.......H......g..B...HSSSSSSSH.........H.....g..d..H...g..B..H.............
...P......#######...H...g...H.....######..H.......H..B...B..H....######.HSSSSSSSSSH........X....
########..#######...H..B..B.H..W..######..H...F...H..#####..H....######.H....g....H..WWWSSSSSSSS
########..#######...#########..W..######..#########..#####..H..B.######.###########..WWWSSSSSSSS
########..#######...#########WWWW#######..#########..#####..###########.###########.....SSSSSSSS
########..#######...###^^^###WWWW#######..#########..#####..###########.###########.....SSSSSSSS
########..#######...#########....#######..#########..#####..###########.###########.....SSSSSSSS
########^^#######^^^#########^^^^#######^^#########^^#####^^###########^###########^^^^^SSSSSSSS
================================================================================================
================================================================================================
"#;

/// Stage 2: 112 x 22 — Iron Fortress + Iron Rhino Boss Arena
const LEVEL_2_ASCII: &str = r#"
................................................................................................................
................................................................................................................
................................................................................................................
................................................................................................................
................................................................................................................
...............................................................g..B..C..g.......................................
..............................................................HWWWWWWWWWWH......................................
.......................................r..B..k................H..........H......................................
......................................HSSSSSSSH...............H..d....B..H..........k...B..s....................
...................g..B..r............H.......H...............H..######..H.........HSSSSSSSSH....HWWWWWWWH......
..................H#######H...........H..C..B.H......g..B..d..H..........H.........H........H....H.......H......
..................H.......H...........HSSSSSSSH.....H#######H.H....t.....H.........H..C..B..H....H.......H......
.........g..B..d..H...t...H....s..B...H.......H.....H.......H.HSSSSSSSSSSH...g..B..HWWWWWWWWH....H.......H......
...P....WWWWWWWWW.H..B.B..H...######..H...F...H.....H..B.B..H.H..........H..######.H........H....H....V..H...X..
######..#########.#SSSSSSS#...######..#########..W..#########.#....g.....#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#.......#...######..#########..W..#########.#..B....B..#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#...g...#WWW######..#########WWW..#########.#..######..#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#########WWW######..#########.....#########.############..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#########...######..#########.....#########.############..######.##########..SSSSSSSSSSSSSSSSS
######^^#########^^^^^^^^^^...######^^#########^^^^^#########^############^^######^##########^^SSSSSSSSSSSSSSSSS
================================================================================================================
================================================================================================================
"#;

/// Stage 3: 96 x 20 — Sawmill (Flammable timber warehouses, roof bypass vs interior fire dash!)
const LEVEL_3_SAWMILL_ASCII: &str = r#"
................................................................................................
................................................................................................
................................................................................................
................................................................................................
...............................................r....B....g......................................
..............................................HWWWWWWWWWWWH...................g....B....r.......
.......................g...B...C..............H...........H..................HWWWWWWWWWWWH......
......................HWWWWWWWWWH.............H..d..B..C..H..................H...........H......
......................H.........H.............HWWWWWWWWWWWH..................H...t...B...H......
............g..B..d...H..B...r..H....g..B.....H...........H......g..B..d.....HWWWWWWWWWWWH......
...........HWWWWWWWH..HWWWWWWWWWH...HWWWWWH...H....k......H.....HWWWWWWWH....H.....B.....H......
...P.......H.......H..H....g....H...H.....H...H.....F.....H.....H...g...H....H...g...d...H..X...
#########..H..B..B.H..###########...H..B..H...#############..W..H..B..B.H....#############..SSSS
#########..#########..###########WWW#######...#############..W..#########WWW##############..SSSS
#########..#########..###########WWW#######...#############WWWWW#########WWW##############..SSSS
#########..#########..###########...#######...#############.....#########...##############..SSSS
#########..#########..###########...#######...#############.....#########...##############..SSSS
#########^^#########^^###########^^^#######^^^#############^^^^^#########^^^##############^^SSSS
================================================================================================
================================================================================================
"#;

/// Stage 4: 96 x 22 — Quarry (Vertical terraced cliffs, wall-climb shafts & turret ridges)
const LEVEL_4_QUARRY_ASCII: &str = r#"
................................................................................................
................................................................................................
................................................................................................
................................................................................................
.............................................................................g...B...k.....X....
............................................................................SSSSSSSSSSSSSSSSSSSS
............................................................g...B...C.......H......B...........S
...........................................................H#########H......H...t.....r........S
.............................................r...B...t.....H.........H......HSSSSSSSSSS........S
............................................HSSSSSSSSSH....H...k.....H......H..................S
.............................g...B...C......H.........H....H#########H......H...g...B...d......S
............................H#########H.....H...d..B..H....H....F....HWWWWWWH##################S
...............g...B...d....H.........H.....HSSSSSSSSSH....###########WWWWWWH##################S
..............H#########H...H....t....H.....H....g....H....###########......H##################S
...P..........H....g....H...HWWWWWWWWWH.....H..B...B..H....###########......H##################S
###########...H..B...B..H...###########..W..###########....###########......###################S
###########...###########...###########..W..###########....###########......###################S
###########...###########WWW###########WWWWW###########....###########......###################S
###########...###########WWW###########.....###########....###########......###################S
###########^^^###########^^^###########^^^^^###########^^^^###########^^^^^^###################S
================================================================================================
================================================================================================
"#;

/// Stage 5: 98 x 20 — Radio Relay (Night-ops watchtowers with Spotters + underground tunnel bypass!)
const LEVEL_5_RADIO_ASCII: &str = r#"
..................................................................................................
..................................................................................................
..................................................................................................
..................................................................................................
...................................s....B...r............................s....B....k..............
..................................HSSSSSSSSSSH..........................HSSSSSSSSSSSH.............
.................s...B...C........H..........H..........................H...........H.............
................HSSSSSSSSSH.......H...t......H.........g...B...C........H....t...B..H.............
................H.........H.......HWWWWWWWWWWH........H#########H.......HWWWWWWWWWWWH.............
........g..B....H....g....H.......H..........H........H....d....H.......H...........H.............
.......H#####H..H..B...B..H.......H....F.....H........H..B...B..H.......H....r..B...H........X....
...P...H.....H..HSSSSSSSSSH..WWW..HSSSSSSSSSSH...WW...H#########H..WWW..HSSSSSSSSSSSH....SSSSSSSSS
#########...#######.....#####WWW###..........#####WW###.........####WWW##...........#....SSSSSSSSS
#########...#######..d..#####...###..g....B..#####..###...B..g..####...##..d.....B..#....SSSSSSSSS
#########...#######WWWW######...###WWWWWWWWWW#####..###WWWWWWWWW####...##WWWWWWWWWWW#....SSSSSSSSS
#########...#################...##################..################...##############....SSSSSSSSS
#########...#################...##################..################...##############....SSSSSSSSS
#########^^^#################^^^##################^^################^^^##############^^^^SSSSSSSSS
==================================================================================================
==================================================================================================
"#;

/// Stage 6: 108 x 22 — Harbor Docks (Cargo catwalks, coastal turrets & final Iron Rhino pier boss!)
const LEVEL_6_DOCKS_ASCII: &str = r#"
............................................................................................................
............................................................................................................
............................................................................................................
............................................................................................................
............................................................................................................
................................................g...B...C...r...............................................
...............................................HWWWWWWWWWWWWWH..............................................
...........................r...B...s...........H.............H...........................HWWWWWWWWWH........
..........................HWWWWWWWWWH..........H...t.....B...H.......k....B....s.........H.........H........
..........................H.........H..........HWWWWWWWWWWWWWH......HSSSSSSSSSSSH........H..B...B..H........
............g...B...C.....H....k....H..........H.............H......H...........H........HWWWWWWWWWH........
...........HWWWWWWWWWH....HWWWWWWWWWH..........H...d....B....H......H....C...B..H........H.........H........
...........H.........H....H....g....H...g..B...H......F......H......HWWWWWWWWWWWH........H.........H........
...P.......H...t..B..H....H..B...B..H..HWWWWWH.HSSSSSSSSSSSSSH......H.....g.....H........H.....V...H....X...
#########..###########..W.###########..H.....H.###############WWWWWW#############WWWWWWWSSSSSSSSSSSSSSSSSSSS
#########..###########..W.###########..#######.###############WWWWWW#############WWWWWWWSSSSSSSSSSSSSSSSSSSS
#########..###########WWWW###########..#######.###############......#############.......SSSSSSSSSSSSSSSSSSSS
#########..###########WWWW###########..#######.###############......#############.......SSSSSSSSSSSSSSSSSSSS
#########..###########....###########..#######.###############......#############.......SSSSSSSSSSSSSSSSSSSS
#########^^###########^^^^###########^^#######^###############^^^^^^#############^^^^^^^SSSSSSSSSSSSSSSSSSSS
============================================================================================================
============================================================================================================
"#;

/// Stage 7: 96 x 22 — Mountain Pass (Rising lower timber fire + dual vertical ladder/wall-climb paths!)
const LEVEL_7_MOUNTAIN_PASS_ASCII: &str = r#"
................................................................................................
................................................................................................
................................................................................................
................................................................................................
...........................................................................g...B...r.....X......
..........................................................................SSSSSSSSSSSSSSSSSSSSSS
.........................................................g...B...C........H.....B..............S
........................................................HSSSSSSSSSH.......H..t.....k...........S
.......................................r...B...k........H.........H.......HSSSSSSSSS...........S
......................................H#########H.......H....d....H.......H....................S
.....................g...B...C........H.........H.......H#########H.......H...g...B...d........S
....................H#########H.......H...t.....H.......H....F....HWWWWWWWH####################S
....................H.........H.......HSSSSSSSSSH.......###########WWWWWWWH####################S
.........g...B..d...H....r....H.......H....B....HWWWWWWW###########.......H####################S
...P....H#########H.HWWWWWWWWWH...S...HWWWWWWWWWHWWWWWWW###########.......H####################S
######..H....g....H.S.........S...S...S.........S.......###########.......#####################S
######..H..B...B..H.S..d...B..S...S...S..g...B..S.......###########.......#####################S
######..#WWWWWWWWW#.S.WWWWWWW.S...S...S.WWWWWWW.S.......###########.......#####################S
######..#fWWWWWWWf#.S.fWWWWWf.S...S...S.fWWWWWf.S.......###########.......#####################S
######^^###########^SSSSSSSSSSS^^^S^^^SSSSSSSSSSS^^^^^^^###########^^^^^^^#####################S
================================================================================================
================================================================================================
"#;

/// Stage 8: 100 x 20 — Power Plant (Generators power nearby Turrets; destroy G or flank cooldown!)
const LEVEL_8_POWER_PLANT_ASCII: &str = r#"
....................................................................................................
....................................................................................................
....................................................................................................
....................................................................................................
.................................................s....B....r........................................
................................................HSSSSSSSSSSSH...................g....B....k.........
.....................g...B...C..................H...........H..................HSSSSSSSSSSSH........
....................HSSSSSSSSSH.................H....t...B..H..................H...........H........
....................H.........H.................HSSSSSSSSSSSH..................H....t...B..H........
.........g...B......H....t....H.....g...B.......H...........H.......g...B..C...HSSSSSSSSSSSH........
........H#####H.....HSSSSSSSSSH....H#####H......H.....F.....H......H#########H.H...........H....X...
...P....H.....H.....H.........H....H.....H......HSSSSSSSSSSSH......H....d....H.H....t..B...H..SSSSSS
#######.H..B..H..W..H..G...B..H....H..B..H..WW..H...........H..WW..H..G...B..H.HSSSSSSSSSSSH..SSSSSS
#######.#######..W..###########....#######..WW..H..d.....B..H..WW..###########.H.....g.....H..SSSSSS
#######.#######WWWW############....#######WWWWWW#############WWWWWW###########.#############..SSSSSS
#######.#######WWWW############....#######......#############......###########.#############..SSSSSS
#######.#######....############....#######......#############......###########.#############..SSSSSS
#######^#######^^^^############^^^^#######^^^^^^#############^^^^^^###########^#############^^SSSSSS
====================================================================================================
====================================================================================================
"#;

/// Stage 9: 102 x 22 — Fortified Dock (Collapsible cargo decks over patrols + stone climb fallbacks!)
const LEVEL_9_FORTIFIED_DOCK_ASCII: &str = r#"
......................................................................................................
......................................................................................................
......................................................................................................
......................................................................................................
......................................................................................................
................................................r....B....C....s......................................
...............................................HWWWWWWWWWWWWWWWH......................................
.......................g...B...k...............H...............H..............g...B...C...r...........
......................HWWWWWWWWWH..............H...t.......B...H.............HWWWWWWWWWWWWWH..........
......................H.........H..............HWWWWWWWWWWWWWWWH.............H.............H..........
...........g...B..d...H..B...r..H..............H...............H....s...B....H....k....B...H..........
..........HWWWWWWWH...HWWWWWWWWWH....g...B.....H.......F.......H...HWWWWWH...HWWWWWWWWWWWWWH..........
..........H.......H...H....g....H...H#####H....HSSSSSSSSSSSSSSSH...H.....H...H......d......H.....X....
...P......H..B.B..H...H..B...B..H...H..d..H....H.......g.......H...H..B..H...H...B.....B...H..SSSSSSSS
########..#########...###########...#######.WW.##################..#######...###############..SSSSSSSS
########..#########...###########...#######.WW.##################..#######...###############..SSSSSSSS
########..#########WWW###########WWW#######WWWW##################WW#######WWW###############..SSSSSSSS
########..#########WWW###########WWW#######....##################WW#######WWW###############..SSSSSSSS
########..#########...###########...#######....##################..#######...###############..SSSSSSSS
########^^#########^^^###########^^^#######^^^^##################^^#######^^^###############^^SSSSSSSS
======================================================================================================
======================================================================================================
"#;

/// Stage 10: 114 x 22 — Sky Citadel (Cloudtop fortress assault + SKY FORTRESS Airborne Cargo Boss!)
const LEVEL_10_SKY_CITADEL_ASCII: &str = r#"
..................................................................................................................
..................................................................................................................
..................................................................................................................
..................................................................................................................
..................................................................................................................
...........................................r...B...C...s..........................................................
..........................................HSSSSSSSSSSSSSH.........................................................
..........................................H.............H.........................................................
......................g...B...k...........H....t....B...H.........................................................
.....................HSSSSSSSSSH..........HWWWWWWWWWWWWWH............k...B...C....................................
.....................H.........H..........H.............H...........HSSSSSSSSSH...................................
..........g...B..d...H....r....H....s..B..H......F......H...........H.........H...................................
.........H#######H...HWWWWWWWWWH...H#####HHSSSSSSSSSSSSSH...........H...t..B..H...................................
...P.....H...g...H...H.........H...H.....HH.............H...g...B...HWWWWWWWWWH..................A............X...
#######..H..B.B..H...H..B...B..H...H..B..HH......d......H..#######..H.........H..SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
#######..#########...###########...######.###############..#######..###########..SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
#######..#########WWW###########WWW######.###############WW#######WW###########..SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
#######..#########WWW###########WWW######.###############WW#######WW###########..SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
#######..#########...###########...######.###############..#######..###########..SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
#######^^#########^^^###########^^^######^###############^^#######^^###########^^SSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSSS
==================================================================================================================
==================================================================================================================
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ten_campaign_missions_pass_strict_validation() {
        assert_eq!(level_count(), 10);
        validate_all_missions().expect("all 10 built-in campaign missions must validate cleanly");
        for idx in 0..level_count() {
            let lvl = build_level(idx);
            assert!(lvl.map.width >= 90, "level {} too narrow", lvl.id);
            assert!(lvl.map.height >= 20, "level {} too short", lvl.id);
            assert!(
                lvl.checkpoint.is_some(),
                "level {} missing checkpoint",
                lvl.id
            );
            assert!(lvl.cages.len() >= 2, "level {} needs >=2 bro cages", lvl.id);
            assert!(
                lvl.barrels.len() >= 8,
                "level {} needs explosive barrels",
                lvl.id
            );
            assert!(lvl.enemies.len() >= 8, "level {} needs enemies", lvl.id);
        }
        assert!(
            build_level(1).boss_spawn.is_some(),
            "Stage 2 must spawn Iron Rhino boss"
        );
        assert!(
            build_level(5).boss_spawn.is_some(),
            "Stage 6 must spawn Iron Rhino boss"
        );
        assert!(
            !build_level(6).ignited_tiles.is_empty(),
            "Stage 7 Mountain Pass must contain pre-ignited lower timber"
        );
        assert!(
            build_level(7).generators.len() >= 2,
            "Stage 8 Power Plant must contain power generators"
        );
        assert!(
            build_level(9).air_boss_spawn.is_some(),
            "Stage 10 Sky Citadel must spawn Sky Fortress airborne boss"
        );
    }

    #[test]
    fn validator_rejects_bad_maps_and_unknown_ids_with_coordinates() {
        assert!(mission_by_id("jungle_outpost").is_some());
        assert!(mission_by_id("harbor_docks").is_some());
        assert!(mission_by_id("nonexistent_stage").is_none());
        assert!(try_build_level(99).is_err());

        // Bad character reports exact coordinate
        let bad_char = MissionSpec {
            id: "bad_char",
            name: "BAD",
            biome: Biome::TropicalDay,
            ascii: "......\n..P?X.\n======\n",
        };
        let err = validate_mission(&bad_char).unwrap_err();
        assert_eq!(err.coord, Some((3, 1)));

        // Uneven row widths rejected
        let bad_width = MissionSpec {
            id: "bad_width",
            name: "BAD",
            biome: Biome::TropicalDay,
            ascii: "......\n..P.X\n======\n",
        };
        assert!(validate_mission(&bad_width).is_err());

        // Missing exit 'X' rejected
        let no_exit = MissionSpec {
            id: "no_exit",
            name: "BAD",
            biome: Biome::TropicalDay,
            ascii: "......\n..P...\n======\n",
        };
        assert!(validate_mission(&no_exit).is_err());
    }
}
