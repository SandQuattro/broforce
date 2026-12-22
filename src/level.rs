//! Lossless parser for `assets/local/levels/level1a.full`.
//!
//! The file is written by `scripts/extract_level1_prefabs.py` from the original
//! `WM_Intro(mouse)` level data: ASCII foreground/background grids, raw
//! `TerrainType` hex grids (`RAWFG` / `RAWBG`) and the complete `DoodadList`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Doodad {
    pub x: i32,
    pub y: i32,
    pub dtype: u16,
    pub variation: i32,
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // grids/raw terrain are consumed by the upcoming terrain step
pub struct LevelData {
    pub width: usize,
    pub height: usize,
    pub spawn_tile: (usize, usize),
    pub fg_lines: Vec<String>,
    pub bg_lines: Vec<String>,
    pub raw_fg: Vec<String>,
    pub raw_bg: Vec<String>,
    pub doodads: Vec<Doodad>,
}

const DEFAULT_SPAWN: (usize, usize) = (6, 11);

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

    let expect = |lines: &mut std::str::Lines<'_>, marker: &str| -> Result<(), String> {
        match lines.next() {
            Some(l) if l == marker => Ok(()),
            other => Err(format!("expected {marker}, got {other:?}")),
        }
    };
    expect(&mut lines, "RAWFG")?;
    let mut raw_fg = Vec::with_capacity(height);
    for _ in 0..height {
        let row = lines.next().ok_or("unexpected end of RAWFG")?;
        if row.len() != width * 2 {
            return Err(format!("RAWFG row has bad width: {row:?}"));
        }
        raw_fg.push(row.to_string());
    }
    expect(&mut lines, "RAWBG")?;
    let mut raw_bg = Vec::with_capacity(height);
    for _ in 0..height {
        let row = lines.next().ok_or("unexpected end of RAWBG")?;
        if row.len() != width * 2 {
            return Err(format!("RAWBG row has bad width: {row:?}"));
        }
        raw_bg.push(row.to_string());
    }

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
        raw_fg,
        raw_bg,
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
    fn rejects_wrong_row_width() {
        let text = "2 1\n#\nee\nRAWFG\n0120\nRAWBG\n0709\n";
        assert!(parse_level(text).is_err());
    }
}
