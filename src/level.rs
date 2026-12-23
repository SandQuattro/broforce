//! Lossless parser for `assets/local/levels/level1a.full`.
//!
//! The file is written by `scripts/extract_level1_prefabs.py` from the original
//! `WM_Intro(mouse)` level data: ASCII foreground/background grids, raw
//! `TerrainType` hex grids (`RAWFG` / `RAWBG`) and the complete `DoodadList`.

use bevy::prelude::Resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doodad {
    pub x: i32,
    pub y: i32,
    pub dtype: u16,
    pub variation: i32,
}

impl Doodad {
    /// Picks a prefab variant like `Map.PlaceDoodad`: an explicit variation is
    /// used when in range, otherwise a deterministic per-cell stand-in for the
    /// original's `UnityEngine.Random.Range` is chosen.
    pub fn variant_index(&self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        if self.variation >= 0 && (self.variation as usize) < len {
            return self.variation as usize;
        }
        let mut h = (self.x as u32).wrapping_mul(374_761_393)
            ^ (self.y as u32).wrapping_mul(668_265_263)
            ^ (self.dtype as u32).wrapping_mul(2_246_822_519);
        h ^= h >> 13;
        h = h.wrapping_mul(1_274_126_177);
        h ^= h >> 16;
        (h as usize) % len
    }
}

#[derive(Debug, Clone, Resource)]
#[allow(dead_code)] // ASCII grids and backwall types are used by later terrain steps
pub struct LevelData {
    pub width: usize,
    pub height: usize,
    pub spawn_tile: (usize, usize),
    pub fg_lines: Vec<String>,
    pub bg_lines: Vec<String>,
    /// Raw `TerrainType` foreground grid, indexed `[y][x]` with `y = 0` at the bottom.
    pub raw_terrain: Vec<Vec<u8>>,
    /// Raw `TerrainType` background grid, indexed `[y][x]` with `y = 0` at the bottom.
    pub raw_back: Vec<Vec<u8>>,
    pub doodads: Vec<Doodad>,
}

const DEFAULT_SPAWN: (usize, usize) = (6, 11);

fn parse_hex_grid(
    lines: &mut std::str::Lines<'_>,
    width: usize,
    height: usize,
    marker: &str,
) -> Result<Vec<Vec<u8>>, String> {
    match lines.next() {
        Some(l) if l == marker => {}
        other => return Err(format!("expected {marker}, got {other:?}")),
    }
    let mut top_down: Vec<Vec<u8>> = Vec::with_capacity(height);
    for _ in 0..height {
        let row = lines
            .next()
            .ok_or_else(|| format!("unexpected end of {marker}"))?;
        if row.len() != width * 2 {
            return Err(format!("{marker} row has bad width: {row:?}"));
        }
        let mut parsed = Vec::with_capacity(width);
        for pair in row.as_bytes().chunks(2) {
            let text = std::str::from_utf8(pair).map_err(|_| "bad hex pair")?;
            parsed.push(u8::from_str_radix(text, 16).map_err(|_| format!("bad hex {text:?}"))?);
        }
        top_down.push(parsed);
    }
    // The file stores rows top-to-bottom; expose y = 0 at the bottom (map row 0).
    top_down.reverse();
    Ok(top_down)
}

pub fn parse_level(text: &str) -> Result<LevelData, String> {
    let mut lines = text.lines();
    let header = lines.next().ok_or("missing size header")?;
    let mut hp = header.split_whitespace();
    let width: usize = hp
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("bad level width in {header:?}"))?;
    let height: usize = hp
        .next()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("bad level height in {header:?}"))?;
    if width == 0 || height == 0 {
        return Err("empty level".to_string());
    }

    let mut spawn_tile = DEFAULT_SPAWN;
    let mut peeked: Option<&str> = None;
    let first = lines.next().ok_or("unexpected end after header")?;
    if let Some(rest) = first.strip_prefix("SPAWN ") {
        let mut sp = rest.split_whitespace();
        let sx: usize = sp
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad SPAWN x")?;
        let sy: usize = sp
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad SPAWN y")?;
        spawn_tile = (sx.min(width - 1), sy.min(height - 1));
    } else {
        peeked = Some(first);
    }

    let take_grid_row = |peeked: &mut Option<&str>, lines: &mut std::str::Lines<'_>| {
        peeked
            .take()
            .map(str::to_string)
            .or_else(|| lines.next().map(str::to_string))
            .ok_or_else(|| "unexpected end of level grid".to_string())
    };

    let mut fg_lines = Vec::with_capacity(height);
    for _ in 0..height {
        let row = take_grid_row(&mut peeked, &mut lines)?;
        if row.chars().count() != width {
            return Err(format!("foreground row has bad width: {row:?}"));
        }
        fg_lines.push(row);
    }
    let mut bg_lines = Vec::with_capacity(height);
    for _ in 0..height {
        let row = take_grid_row(&mut peeked, &mut lines)?;
        if row.chars().count() != width {
            return Err(format!("background row has bad width: {row:?}"));
        }
        bg_lines.push(row);
    }

    let raw_terrain = parse_hex_grid(&mut lines, width, height, "RAWFG")?;
    let raw_back = parse_hex_grid(&mut lines, width, height, "RAWBG")?;

    let mut doodads = Vec::new();
    for line in lines {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("DOODAD") {
            continue;
        }
        let x: i32 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad doodad x")?;
        let y: i32 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad doodad y")?;
        let dtype: u16 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad doodad type")?;
        let variation: i32 = parts
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or("bad doodad variation")?;
        doodads.push(Doodad {
            x,
            y,
            dtype,
            variation,
        });
    }

    Ok(LevelData {
        width,
        height,
        spawn_tile,
        fg_lines,
        bg_lines,
        raw_terrain,
        raw_back,
        doodads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_level_with_doodads() {
        let text = "\
2 1
SPAWN 1 0
##
ee
RAWFG
0120
RAWBG
0709
DOODAD -3 4 15 -1
DOODAD 10 20 41 0
";
        let lvl = parse_level(text).expect("level parses");
        assert_eq!((lvl.width, lvl.height), (2, 1));
        assert_eq!(lvl.spawn_tile, (1, 0));
        assert_eq!(lvl.raw_terrain, vec![vec![0x01, 0x20]]);
        assert_eq!(lvl.raw_back, vec![vec![0x07, 0x09]]);
        assert_eq!(lvl.doodads.len(), 2);
        assert_eq!(
            lvl.doodads[0],
            Doodad {
                x: -3,
                y: 4,
                dtype: 15,
                variation: -1
            }
        );
        assert_eq!(lvl.doodads[1].dtype, 41);
    }

    #[test]
    fn raw_grid_is_bottom_up() {
        let text = "2 2\n##\n##\nee\nee\nRAWFG\n0102\n0300\nRAWBG\n0000\n0000\n";
        let lvl = parse_level(text).expect("level parses");
        assert_eq!(lvl.raw_terrain.len(), 2);
        assert_eq!(lvl.raw_terrain[0][0], 0x03); // bottom row
        assert_eq!(lvl.raw_terrain[1][0], 0x01); // top row
        assert_eq!(lvl.raw_terrain[1][1], 0x02);
    }

    #[test]
    fn rejects_wrong_row_width() {
        let text = "2 1\n#\nee\nRAWFG\n0120\nRAWBG\n0709\n";
        assert!(parse_level(text).is_err());
    }

    #[test]
    fn variant_index_uses_explicit_value_or_hashes() {
        let base = Doodad {
            x: 4,
            y: 7,
            dtype: 14,
            variation: 2,
        };
        assert_eq!(base.variant_index(3), 2);
        let random = Doodad {
            variation: -1,
            ..base
        };
        assert!(random.variant_index(3) < 3);
        let out_of_range = Doodad {
            variation: 99,
            ..base
        };
        assert!(out_of_range.variant_index(3) < 3);
    }
}
