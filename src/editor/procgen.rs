//! Deterministic Procedural Level Generator (`MainMenu.LoadProcGen` / `World.Generation`).
//!
//! Generates complete, playable `68×28` Broforce levels across all 7 original
//! `LevelTheme` biomes with terrain relief, destructible bridges, multi-story
//! bunkers with ladders & backwalls, explosive barrels/propane, biome-matched
//! enemies, rescue cages, checkpoints, and a final Satan fortress for extraction.

use crate::level::{Doodad, LevelData, LevelMeta, parse_level, serialize_level};

const PROCGEN_W: usize = 68;
const PROCGEN_H: usize = 28;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xB40F_04CE_CAFE_BABE)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn range(&mut self, lo: usize, hi_excl: usize) -> usize {
        if hi_excl <= lo {
            return lo;
        }
        lo + ((self.next_u64() >> 16) as usize % (hi_excl - lo))
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        (self.next_u64() >> 20) % den < num
    }
}

struct ThemePalette {
    earth: u8,
    bunker: u8,
    bridge: u8,
    ladder: u8,
    bg_earth: u8,
    bg_bunker: u8,
    enemy_dtype: u16,
    music: u8,
    ambience: u8,
}

fn palette_for_theme(theme: u8) -> ThemePalette {
    match theme % 7 {
        1 => ThemePalette {
            // City
            earth: 57,
            bunker: 59,
            bridge: 61,
            ladder: 64,
            bg_earth: 69,
            bg_bunker: 10,
            enemy_dtype: 5,
            music: 0,
            ambience: 1,
        },
        2 => ThemePalette {
            // Burning Jungle
            earth: 1,
            bunker: 3,
            bridge: 4,
            ladder: 6,
            bg_earth: 7,
            bg_bunker: 11,
            enemy_dtype: 5,
            music: 0,
            ambience: 2,
        },
        3 => ThemePalette {
            // Forest
            earth: 1,
            bunker: 18,
            bridge: 4,
            ladder: 6,
            bg_earth: 7,
            bg_bunker: 33,
            enemy_dtype: 5,
            music: 0,
            ambience: 0,
        },
        4 => ThemePalette {
            // Hell
            earth: 47,
            bunker: 48,
            bridge: 61,
            ladder: 63,
            bg_earth: 9,
            bg_bunker: 11,
            enemy_dtype: 74,
            music: 0,
            ambience: 4,
        },
        5 => ThemePalette {
            // America
            earth: 57,
            bunker: 59,
            bridge: 61,
            ladder: 64,
            bg_earth: 69,
            bg_bunker: 10,
            enemy_dtype: 5,
            music: 0,
            ambience: 1,
        },
        6 => ThemePalette {
            // Desert
            earth: 56,
            bunker: 60,
            bridge: 4,
            ladder: 65,
            bg_earth: 66,
            bg_bunker: 68,
            enemy_dtype: 5,
            music: 10,
            ambience: 8,
        },
        _ => ThemePalette {
            // Jungle (0)
            earth: 1,
            bunker: 3,
            bridge: 4,
            ladder: 6,
            bg_earth: 7,
            bg_bunker: 11,
            enemy_dtype: 5,
            music: 0,
            ambience: 0,
        },
    }
}

/// Builds a clean, editable blank starter template with flat ground, spawn,
/// one checkpoint, one rescue cage, and a Satan finish platform.
pub fn blank_template_level(theme: u8) -> LevelData {
    let theme = theme % 7;
    let pal = palette_for_theme(theme);
    let w = 52;
    let h = 24;
    let mut raw_terrain = vec![vec![0u8; w]; h];
    let mut raw_back = vec![vec![0u8; w]; h];

    for col in 0..w {
        for row in 0..6 {
            raw_terrain[row][col] = pal.earth;
            raw_back[row][col] = pal.bg_earth;
        }
    }
    // Steel support beneath final checkpoint & Satan platform.
    raw_terrain[5][(w - 10)..(w - 3)].fill(13);

    let doodads = vec![
        Doodad {
            x: 16,
            y: 6,
            dtype: 5,
            variation: 0,
        },
        Doodad {
            x: 24,
            y: 6,
            dtype: 1,
            variation: 0,
        },
        Doodad {
            x: 30,
            y: 6,
            dtype: 3,
            variation: 0,
        },
        Doodad {
            x: (w - 8) as i32,
            y: 6,
            dtype: 4,
            variation: 0,
        },
        Doodad {
            x: (w - 5) as i32,
            y: 6,
            dtype: 3,
            variation: 0,
        },
    ];

    finalize_level(w, h, (5, 6), theme, &pal, raw_terrain, raw_back, doodads)
}

/// Generates a complete deterministic Broforce level for `(seed, theme)`.
pub fn generate_procgen_level(seed: u64, theme: u8) -> LevelData {
    let theme = theme % 7;
    let pal = palette_for_theme(theme);
    let mut rng = Rng::new(seed ^ ((theme as u64 + 1) << 32));

    let w = PROCGEN_W;
    let h = PROCGEN_H;
    let mut raw_terrain = vec![vec![0u8; w]; h];
    let mut raw_back = vec![vec![0u8; w]; h];
    let mut doodads = Vec::new();

    // 1. Height profile across the level: safe flat landing zone, rolling hills,
    //    gorges bridged by destructible spans, and a raised final fortress.
    let mut surface = vec![7usize; w];
    let mut cur_y = 7usize;
    let mut col = 12usize;
    while col < w - 12 {
        let seg_len = rng.range(6, 12).min(w - 12 - col);
        let is_gorge = col > 16 && col + seg_len < w - 16 && rng.chance(1, 4);
        if is_gorge && seg_len >= 5 {
            let bridge_y = cur_y;
            for c in col..(col + seg_len) {
                surface[c] = 2; // deep pit
                raw_terrain[bridge_y][c] = pal.bridge;
            }
            // Support pillars on either lip.
            raw_terrain[bridge_y][col.saturating_sub(1)] = pal.bunker;
            raw_terrain[bridge_y][(col + seg_len).min(w - 1)] = pal.bunker;
            // Explosive barrel on the bridge!
            let mid = col + seg_len / 2;
            raw_terrain[bridge_y + 1][mid] = if rng.chance(1, 2) { 16 } else { 17 };
        } else {
            let step = rng.range(0, 5) as isize - 2; // -2..=+2
            cur_y = (cur_y as isize + step).clamp(5, 12) as usize;
            surface[col..(col + seg_len)].fill(cur_y);
        }
        col += seg_len;
    }
    // Flat final fortress plateau.
    let end_y = cur_y.clamp(6, 10);
    surface[(w - 12)..w].fill(end_y);

    // 2. Fill solid earth below surface.
    for (c, &sy) in surface.iter().enumerate() {
        for r in 0..sy {
            raw_terrain[r][c] = pal.earth;
            raw_back[r][c] = pal.bg_earth;
        }
    }

    // 3. Carve 2–3 multi-story destructible bunkers with ladders, backwalls, crates & guards.
    let mut b_col = 15usize;
    while b_col < w - 18 {
        let bw = rng.range(6, 10).min(w - 16 - b_col);
        let floor_y = surface[b_col];
        // Only build on solid plateaus (skip gorges).
        let flat = (b_col..(b_col + bw)).all(|c| surface[c] == floor_y && floor_y >= 5);
        if flat && floor_y + 8 < h {
            let roof_y = floor_y + 4;
            for row in &mut raw_back[floor_y..roof_y] {
                row[b_col..(b_col + bw)].fill(pal.bg_bunker);
            }
            raw_terrain[roof_y][b_col..(b_col + bw)].fill(pal.bunker);
            // Side walls with doorway openings.
            for row in &mut raw_terrain[(floor_y + 2)..roof_y] {
                row[b_col] = pal.bunker;
                row[b_col + bw - 1] = pal.bunker;
            }
            // Ladder climbing to the roof.
            let ladder_c = b_col + 1;
            for row in &mut raw_terrain[floor_y..=roof_y] {
                row[ladder_c] = pal.ladder;
            }
            // Barrel / propane inside or on the roof.
            let barrel_c = b_col + bw / 2;
            raw_terrain[floor_y][barrel_c] = if rng.chance(1, 2) { 16 } else { 17 };
            // Guards inside & on roof.
            let var_in = pick_enemy_var(&mut rng, pal.enemy_dtype);
            let var_top = pick_enemy_var(&mut rng, pal.enemy_dtype);
            doodads.push(Doodad {
                x: (b_col + bw - 2) as i32,
                y: floor_y as i32,
                dtype: pal.enemy_dtype,
                variation: var_in,
            });
            doodads.push(Doodad {
                x: (b_col + bw / 2 + 1) as i32,
                y: (roof_y + 1) as i32,
                dtype: pal.enemy_dtype,
                variation: var_top,
            });
            // Optional ammo/explosive crate on the roof.
            if rng.chance(1, 2) {
                doodads.push(Doodad {
                    x: (b_col + bw - 2) as i32,
                    y: (roof_y + 1) as i32,
                    dtype: 59,
                    variation: 0,
                });
            }
            b_col += bw + rng.range(5, 10);
        } else {
            b_col += 4;
        }
    }

    // 4. Sprinkle patrol enemies, decorative trees/sandbags, rescue cages & mid-level checkpoint.
    let mut c = 13usize;
    while c < w - 14 {
        let sy = surface[c];
        if sy >= 5 && raw_terrain[sy][c] == 0 {
            if rng.chance(2, 5) {
                let var = pick_enemy_var(&mut rng, pal.enemy_dtype);
                doodads.push(Doodad {
                    x: c as i32,
                    y: sy as i32,
                    dtype: pal.enemy_dtype,
                    variation: var,
                });
            } else if rng.chance(1, 4) && matches!(theme, 0 | 2 | 3) {
                doodads.push(Doodad {
                    x: c as i32,
                    y: sy as i32,
                    dtype: 14,
                    variation: 0,
                });
            }
        }
        c += rng.range(3, 6);
    }

    // Rescue cages at ~30% and ~62% of the map.
    for frac in [22usize, 44usize] {
        let cx = frac.min(w - 15);
        let sy = surface[cx].max(6);
        raw_terrain[sy - 1][cx] = pal.bunker;
        raw_terrain[sy][cx] = 0;
        doodads.push(Doodad {
            x: cx as i32,
            y: sy as i32,
            dtype: 1,
            variation: 0,
        });
    }

    // Mid-level checkpoint at ~50% of the map.
    let mid_cp = w / 2;
    let cp_y = surface[mid_cp].max(6);
    for dx in mid_cp.saturating_sub(1)..=(mid_cp + 1).min(w - 1) {
        raw_terrain[cp_y - 1][dx] = 13; // steel support
        raw_terrain[cp_y][dx] = 0;
    }
    doodads.push(Doodad {
        x: mid_cp as i32,
        y: cp_y as i32,
        dtype: 3,
        variation: 0,
    });

    // 5. Final fortress: steel platform + Satan (`PureEvil`, dtype 4) + extraction checkpoint (`dtype 3`) + guards.
    for fc in (w - 11)..(w - 2) {
        raw_terrain[end_y - 1][fc] = 13;
        raw_terrain[end_y][fc] = 0;
        raw_terrain[end_y + 1][fc] = 0;
    }
    // Fortress tower wall behind Satan.
    for r in end_y..(end_y + 5).min(h - 1) {
        raw_terrain[r][w - 2] = pal.bunker;
        raw_back[r][w - 3] = pal.bg_bunker;
    }
    doodads.push(Doodad {
        x: (w - 10) as i32,
        y: end_y as i32,
        dtype: pal.enemy_dtype,
        variation: if pal.enemy_dtype == 5 { 2 } else { 0 },
    });
    doodads.push(Doodad {
        x: (w - 7) as i32,
        y: end_y as i32,
        dtype: 4, // PureEvil (Satan)
        variation: 0,
    });
    doodads.push(Doodad {
        x: (w - 4) as i32,
        y: end_y as i32,
        dtype: 3, // Final extraction CheckPoint
        variation: 0,
    });

    finalize_level(w, h, (5, 7), theme, &pal, raw_terrain, raw_back, doodads)
}

fn pick_enemy_var(rng: &mut Rng, dtype: u16) -> i32 {
    if dtype != 5 {
        return 0;
    }
    match rng.range(0, 10) {
        0..=4 => 0, // Regular
        5..=6 => 1, // Suicide
        7 => 2,     // BigGuy
        8 => 3,     // RiotShield
        _ => 4,     // Dog
    }
}

#[allow(clippy::too_many_arguments)]
fn finalize_level(
    width: usize,
    height: usize,
    spawn_tile: (usize, usize),
    theme: u8,
    pal: &ThemePalette,
    raw_terrain: Vec<Vec<u8>>,
    raw_back: Vec<Vec<u8>>,
    doodads: Vec<Doodad>,
) -> LevelData {
    let draft = LevelData {
        width,
        height,
        spawn_tile,
        meta: LevelMeta {
            theme,
            spawn_mode: 0,
            suicide_mook_prob: 0.15,
            big_mook_prob: 0.12,
            oil_barrel_prob: 0.5,
            propane_prob: 0.35,
            acid_barrel_prob: 0.0,
            ammo_crates: true,
            weather: 0,
            ambience: pal.ambience,
            music: pal.music,
            bloom: None,
            only_triggers_win: false,
            forced_bros_buf: [0; 8],
            forced_bros_len: 0,
        },
        fg_lines: Vec::new(),
        bg_lines: Vec::new(),
        raw_terrain,
        raw_back,
        doodads,
        triggers: Vec::new(),
        start: None,
        first_col: 0,
    };
    // Round-trip through `.full` serializer/parser so `fg_lines`, `bg_lines`, and
    // derived triggers stay 100% consistent with disk-loaded campaign levels.
    let serialized = serialize_level(&draft);
    parse_level(&serialized).expect("procgen level must serialize and parse cleanly")
}
