//! Lossless parser for extracted `.full` Broforce level files.

use super::*;
use crate::ambush::{Ambush, Way};
use crate::bombardment::Bomb;
use crate::doodads::MookKind;
use crate::scenes::{Call, Order};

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

fn cell_of<'a>(parts: &mut impl Iterator<Item = &'a str>) -> (i32, i32) {
    let mut next = || parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    (next(), next())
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

    let mut meta = LevelMeta::default();
    let mut doodads = Vec::new();
    let mut triggers: Vec<TriggerDef> = Vec::new();
    for line in lines {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("META") => {
                for kv in parts {
                    if let Some((k, v)) = kv.split_once('=') {
                        match k {
                            "theme" => {
                                if let Ok(n) = v.parse() {
                                    meta.theme = n;
                                }
                            }
                            "spawn_mode" => {
                                if let Ok(n) = v.parse() {
                                    meta.spawn_mode = n;
                                }
                            }
                            "suicide_mook" => {
                                if let Ok(n) = v.parse() {
                                    meta.suicide_mook_prob = n;
                                }
                            }
                            "big_mook" => {
                                if let Ok(n) = v.parse() {
                                    meta.big_mook_prob = n;
                                }
                            }
                            "oil" => {
                                if let Ok(n) = v.parse() {
                                    meta.oil_barrel_prob = n;
                                }
                            }
                            "propane" => {
                                if let Ok(n) = v.parse() {
                                    meta.propane_prob = n;
                                }
                            }
                            "acid" => {
                                if let Ok(n) = v.parse() {
                                    meta.acid_barrel_prob = n;
                                }
                            }
                            "ammo_crates" => meta.ammo_crates = v == "1",
                            "weather" => meta.weather = v.parse().unwrap_or(0),
                            "ambience" => meta.ambience = v.parse().unwrap_or(0),
                            "music" => meta.music = v.parse().unwrap_or(0),
                            "bloom" => {
                                meta.bloom = v
                                    .split_once(',')
                                    .and_then(|(i, t)| Some((i.parse().ok()?, t.parse().ok()?)));
                            }
                            "only_triggers_win" => meta.only_triggers_win = v == "1",
                            "forced_bros" => {
                                meta.forced_bros_len = 0;
                                for part in v.split(',') {
                                    if let Ok(id) = part.parse::<u8>()
                                        && (meta.forced_bros_len as usize)
                                            < meta.forced_bros_buf.len()
                                    {
                                        meta.forced_bros_buf[meta.forced_bros_len as usize] = id;
                                        meta.forced_bros_len += 1;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Some("DOODAD") => {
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
            Some("TRIGGER") => {
                let kind_name = parts.next();
                let (Some(bl_c), Some(bl_r), Some(ur_c), Some(ur_r), Some(once)) = (
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse().ok()),
                    parts.next().and_then(|v| v.parse::<u8>().ok()),
                ) else {
                    continue;
                };
                let needs_brotality = parts.next() == Some("1");
                let mut tail: Vec<&str> = parts.collect();
                let start_enabled = if tail.last() == Some(&"disabled") {
                    tail.pop();
                    false
                } else {
                    true
                };
                let mut extra = tail.into_iter();
                let kind = match kind_name {
                    Some("Area") => TriggerKind::Area,
                    Some("OnScreen") => TriggerKind::OnScreen,
                    Some("Time") => TriggerKind::Time,
                    Some("Entity") => {
                        let mut cells = vec![(bl_c, bl_r)];
                        while let (Some(c), Some(r)) = (
                            extra.next().and_then(|v| v.parse().ok()),
                            extra.next().and_then(|v| v.parse().ok()),
                        ) {
                            cells.push((c, r));
                        }
                        TriggerKind::Entity(cells)
                    }
                    Some("Altar") => TriggerKind::Altar((bl_c, bl_r)),
                    Some("CheckTerrain") => TriggerKind::CheckTerrain {
                        is_terrain_empty: extra.next() != Some("0"),
                    },
                    Some("Variable") => {
                        let value = extra.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        let smaller = extra.next() == Some("1");
                        let name = extra.next().unwrap_or("").to_string();
                        TriggerKind::Variable {
                            name,
                            value,
                            smaller,
                        }
                    }
                    Some("EnemyDeath") => TriggerKind::EnemyDeath {
                        frequency: extra.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    },
                    _ => continue,
                };
                triggers.push(TriggerDef {
                    kind,
                    bottom_left: (bl_c, bl_r),
                    upper_right: (ur_c, ur_r),
                    only_once: once != 0,
                    needs_brotality,
                    start_enabled,
                    actions: Vec::new(),
                });
            }
            Some("ACTION") => {
                let Some(last) = triggers.last_mut() else {
                    continue;
                };
                let act_name = parts.next().unwrap_or("");
                let delay: f32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let action = match act_name {
                    "Collapse" => Some(TriggerActionDef::Collapse {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Explosion" => Some(TriggerActionDef::Explosion {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        damage: parts.next().and_then(|v| v.parse().ok()).unwrap_or(30),
                    }),
                    "SpawnMooks" => Some(TriggerActionDef::SpawnMooks {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        mooks: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        suicide_mooks: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        parachute: parts.next().and_then(|v| v.parse::<u8>().ok()).unwrap_or(0)
                            != 0,
                        x_range: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                        y_range: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                        alert: parts.next() == Some("1"),
                        truck: parts.next() == Some("1"),
                        undead: parts.next() == Some("1"),
                        boomer: parts.next() == Some("1"),
                        satan: parts.next() == Some("1"),
                    }),
                    "Bombardment" => Some(TriggerActionDef::Bombardment {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        repeat: parts.next() == Some("1"),
                        bomb: match parts.next() {
                            Some("1") => Bomb::Fire,
                            Some("2") => Bomb::FireFromAbove,
                            _ => Bomb::Shell,
                        },
                    }),
                    "CameraMove" => {
                        let mut first = CameraLeg {
                            col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                            row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                            zoom: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                            seconds: 0.0,
                        };
                        first.seconds = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.5);
                        let hold = parts.next() == Some("1");
                        let letterbox = parts.next().and_then(|v| v.parse().ok());
                        let mut legs = vec![first];
                        // The further targets end at the word `zooms`.
                        legs.extend(std::iter::from_fn(|| {
                            Some(CameraLeg {
                                col: parts.next()?.parse().ok()?,
                                row: parts.next()?.parse().ok()?,
                                seconds: parts.next()?.parse().ok()?,
                                zoom: first.zoom,
                            })
                        }));
                        let lock_zoom = parts.next() == Some("1");
                        let mut lock_x = false;
                        let mut lock_y = false;
                        let mut rest = legs[1..].iter_mut();
                        for word in parts {
                            if word == "lock_x" {
                                lock_x = true;
                            } else if word == "lock_y" {
                                lock_y = true;
                            } else if let Some(leg) = rest.next() {
                                leg.zoom = word.parse().unwrap_or(leg.zoom);
                            }
                        }
                        Some(TriggerActionDef::CameraMove {
                            delay,
                            hold,
                            letterbox,
                            lock_zoom,
                            lock_x,
                            lock_y,
                            legs,
                        })
                    }
                    "CameraZoom" => Some(TriggerActionDef::CameraZoom {
                        delay,
                        zoom: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        seconds: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                    }),
                    "TimeSlowdown" => Some(TriggerActionDef::TimeSlowdown {
                        delay,
                        scale: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.25),
                        duration: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.5),
                    }),
                    "LevelEvent" => Some(TriggerActionDef::LevelEvent {
                        delay,
                        action_type: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        cutscene: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Weather" => Some(TriggerActionDef::Weather {
                        delay,
                        weather: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        rain: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        ambience: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Bloom" => Some(TriggerActionDef::Bloom {
                        delay,
                        intensity: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        threshold: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                    }),
                    "Cage" => Some(TriggerActionDef::Cage {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "AmmoCrate" => Some(TriggerActionDef::AmmoCrate {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Walk" => Some(TriggerActionDef::Walk {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        seconds: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0),
                    }),
                    "Lives" => Some(TriggerActionDef::Lives {
                        delay,
                        count: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Specials" => Some(TriggerActionDef::Specials {
                        delay,
                        count: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "Orders" => Some(TriggerActionDef::Orders {
                        delay,
                        cell: cell_of(&mut parts),
                        orders: parts.filter_map(Order::parse).collect(),
                    }),
                    "Call" => {
                        let cell = cell_of(&mut parts);
                        let function = parts.next().and_then(Call::parse);
                        function.map(|function| TriggerActionDef::Call {
                            delay,
                            cell,
                            function,
                        })
                    }
                    "CallHelicopter" => Some(TriggerActionDef::CallHelicopter {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "CallFakeHelicopter" => Some(TriggerActionDef::CallFakeHelicopter {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "CallHellPortal" => Some(TriggerActionDef::CallHellPortal {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "DamageUnit" => Some(TriggerActionDef::DamageUnit {
                        delay,
                        cell: cell_of(&mut parts),
                        damage: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "SpawnAlien" => {
                        let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let kind = match parts.next() {
                            Some("AlienFaceHugger") => Some(0),
                            Some("AlienXenomorph") => Some(1),
                            Some("AlienBrute") => Some(2),
                            Some("AlienMelter") => Some(3),
                            _ => None,
                        };
                        kind.map(|kind| TriggerActionDef::SpawnAlien {
                            delay,
                            col,
                            row,
                            kind,
                        })
                    }
                    "SpawnBossTank" => Some(TriggerActionDef::SpawnBossTank {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "AlienSpawn" => {
                        let col = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let row = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let dir = parts.next().and_then(|v| v.parse().ok()).unwrap_or(2);
                        let kind = match parts.next().and_then(|v| v.parse::<u8>().ok()) {
                            Some(0) => MookKind::AlienFaceHugger,
                            Some(3) => MookKind::AlienMelter,
                            Some(1) => MookKind::AlienXenomorph,
                            _ => MookKind::AlienMosquito,
                        };
                        let count = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1);
                        let rate = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
                        let check_screen = parts.next() == Some("1");
                        let offscreen = parts.next() == Some("1");
                        Some(TriggerActionDef::Ambush(Ambush {
                            delay,
                            target: (col, row),
                            kind,
                            way: Way::from_raw(dir),
                            count,
                            rate,
                            wait: 0.0,
                            check_screen,
                            offscreen,
                        }))
                    }
                    "Variable" => {
                        let manipulation = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                        let amount = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
                        let name = parts.next().unwrap_or("").to_string();
                        Some(TriggerActionDef::Variable {
                            delay,
                            manipulation,
                            amount,
                            name,
                        })
                    }
                    "TextDisplayContinuous" => {
                        let action_name = parts.next().unwrap_or("").to_string();
                        let display_decimals = parts.next() == Some("1");
                        let template = parts.collect::<Vec<_>>().join(" ");
                        Some(TriggerActionDef::TextDisplayContinuous {
                            delay,
                            action_name,
                            display_decimals,
                            template,
                        })
                    }
                    "StopTriggerAction" => {
                        let action_name = parts.collect::<Vec<_>>().join(" ");
                        Some(TriggerActionDef::StopTriggerAction { delay, action_name })
                    }
                    "CallLaserBeam" => Some(TriggerActionDef::CallLaserBeam {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        col2: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row2: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        target_heli: parts.next() == Some("1"),
                    }),
                    "CallBros" => parts
                        .next()
                        .and_then(BroCall::parse)
                        .map(|function| TriggerActionDef::CallBros { delay, function }),
                    "CallSandworm" => Some(TriggerActionDef::CallSandworm {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        direction: parts.next().and_then(|v| v.parse().ok()).unwrap_or(5),
                    }),
                    "TeleportBros" => Some(TriggerActionDef::TeleportBros {
                        delay,
                        col: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                        row: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0),
                    }),
                    "CameraShake" => Some(TriggerActionDef::CameraShake {
                        delay,
                        amount: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                        speed: parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
                    }),
                    _ => None,
                };
                if let Some(a) = action {
                    last.actions.push(a);
                }
            }
            _ => {}
        }
    }

    triggers.extend(doodads.iter().filter_map(Ambush::trigger));
    Ok(LevelData {
        width,
        height,
        spawn_tile,
        meta,
        fg_lines,
        bg_lines,
        raw_terrain,
        raw_back,
        doodads,
        triggers,
        start: None,
        first_col: 0,
    })
}

/// Lossless serializer back to the `.full` level format accepted by [`parse_level`].
pub fn serialize_level(level: &LevelData) -> String {
    use std::fmt::Write;
    let w = level.width;
    let h = level.height;
    let mut out = String::with_capacity(w * h * 6 + 1024);
    let _ = writeln!(out, "{w} {h}");
    let _ = writeln!(out, "SPAWN {} {}", level.spawn_tile.0, level.spawn_tile.1);

    // ASCII foreground grid (top-to-bottom).
    for row in (0..h).rev() {
        for col in 0..w {
            let v = level
                .raw_terrain
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0);
            let ch = match v {
                0 => '.',
                4 | 5 | 40 | 61 | 62 | 74 => '=',
                6 | 39 | 63 | 64 | 65 => 'H',
                13 | 85 => 'S',
                16 | 17 | 79 => 'B',
                _ => '#',
            };
            out.push(ch);
        }
        out.push('\n');
    }
    // ASCII background grid (top-to-bottom).
    for row in (0..h).rev() {
        for col in 0..w {
            let v = level
                .raw_back
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0);
            out.push(if v == 0 { '.' } else { ':' });
        }
        out.push('\n');
    }

    // RAWFG hex grid (top-to-bottom).
    out.push_str("RAWFG\n");
    for row in (0..h).rev() {
        for col in 0..w {
            let v = level
                .raw_terrain
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0);
            let _ = write!(out, "{v:02x}");
        }
        out.push('\n');
    }
    // RAWBG hex grid (top-to-bottom).
    out.push_str("RAWBG\n");
    for row in (0..h).rev() {
        for col in 0..w {
            let v = level
                .raw_back
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0);
            let _ = write!(out, "{v:02x}");
        }
        out.push('\n');
    }

    let m = &level.meta;
    let _ = write!(
        out,
        "META theme={} spawn_mode={} suicide_mook={} big_mook={} oil={} propane={} acid={} ammo_crates={} weather={} ambience={} music={} only_triggers_win={}",
        m.theme,
        m.spawn_mode,
        m.suicide_mook_prob,
        m.big_mook_prob,
        m.oil_barrel_prob,
        m.propane_prob,
        m.acid_barrel_prob,
        u8::from(m.ammo_crates),
        m.weather,
        m.ambience,
        m.music,
        u8::from(m.only_triggers_win),
    );
    if let Some((i, t)) = m.bloom {
        let _ = write!(out, " bloom={i},{t}");
    }
    if !m.forced_bros().is_empty() {
        let list: Vec<String> = m.forced_bros().iter().map(u8::to_string).collect();
        let _ = write!(out, " forced_bros={}", list.join(","));
    }
    out.push('\n');

    for d in &level.doodads {
        let _ = writeln!(out, "DOODAD {} {} {} {}", d.x, d.y, d.dtype, d.variation);
    }
    out
}
