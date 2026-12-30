use super::*;

fn action(line: &str) -> TriggerActionDef {
    let text =
        format!("1 1\nSPAWN 0 0\n.\n.\nRAWFG\n00\nRAWBG\n00\nTRIGGER Area 0 0 0 0 1\n{line}\n");
    parse_level(&text).unwrap().triggers[0].actions[0].clone()
}

/// `WorldTerritory3D.properties` against the levels of its campaign.
#[test]
fn a_territory_looks_like_its_levels() {
    let root = crate::assets::local_assets_dir();
    let others = CAMPAIGN_MISSIONS
        .iter()
        .enumerate()
        .filter(|(index, mission)| {
            load_mission_level(&root, *index).biome_theme() != mission.territory.theme()
        });
    let others: Vec<_> = others
        .map(|(index, mission)| {
            (
                mission.territory,
                load_mission_level(&root, index).biome_theme(),
            )
        })
        .collect();
    // The Amazon, Hawaii, and Covert Alien are jungle on the map and forest in their levels;
    // Muscle Temple 4 (`chileTerrainMuscle`) is jungle on the map and desert in its levels.
    assert!(!others.is_empty());
    assert!(
        others.iter().all(|&(territory, theme)| {
            (matches!(
                territory,
                Territory::Amazon | Territory::Hawaii | Territory::CovertAlien
            ) && theme == BiomeTheme::Forest)
                || (territory == Territory::MuscleTemple4 && theme == BiomeTheme::Desert)
        }),
        "{others:?}"
    );
}

#[test]
fn an_event_gives_orders_to_a_unit_or_calls_a_function_of_it() {
    let orders = "wait:2.5 fire:3.0 move:44,12 face:26,2.0 alert panic:1.0 idle";
    let expected = TriggerActionDef::Orders {
        delay: 0.5,
        cell: (45, 13),
        orders: vec![
            Order::Wait(2.5),
            Order::Fire(3.0),
            Order::Move((44, 12)),
            Order::Face(26, 2.0),
            Order::Alert,
            Order::Panic(1.0),
            Order::Idle,
        ],
    };
    assert_eq!(
        action(&format!("ACTION Orders 0.5 45 13 {orders}")),
        expected
    );
    for (name, function) in [("GoUp", Call::GoUp), ("DestroyUnit", Call::DestroyUnit)] {
        let expected = TriggerActionDef::Call {
            delay: 9.3,
            cell: (48, 12),
            function,
        };
        assert_eq!(action(&format!("ACTION Call 9.3 48 12 {name}")), expected);
    }
}

#[test]
fn a_spawn_event_brings_alerted_enemies_or_a_truck() {
    for (line, flags) in [
        ("ACTION SpawnMooks 0.0 60 18 0 2 0 16 0 1 0", (true, false)),
        ("ACTION SpawnMooks 0.0 57 18 1 0 0 16 0 0 1", (false, true)),
    ] {
        let TriggerActionDef::SpawnMooks { alert, truck, .. } = action(line) else {
            panic!("{line}");
        };
        assert_eq!((alert, truck), flags, "{line}");
    }
}

#[test]
fn weather_of_the_level_and_of_its_events() {
    let level = |meta: &str| {
        let text = format!("1 1\nSPAWN 0 0\n.\n.\nRAWFG\n00\nRAWBG\n00\nMETA {meta}\n");
        parse_level(&text).unwrap().meta
    };
    let meta = level("theme=3 weather=3 ambience=1 bloom=0.8024,0.9958");
    assert_eq!((meta.weather, meta.ambience), (3, 1));
    assert_eq!(meta.bloom, Some((0.8024, 0.9958)));
    assert_eq!(level("theme=0 weather=1 ambience=1").bloom, None);
    assert_eq!(
        action("ACTION Weather 4.0 3 2 11"),
        TriggerActionDef::Weather {
            delay: 4.0,
            weather: 3,
            rain: 2,
            ambience: 11,
        }
    );
    assert_eq!(
        action("ACTION Bloom 1.2 0.9916 0.9022"),
        TriggerActionDef::Bloom {
            delay: 1.2,
            intensity: 0.9916,
            threshold: 0.9022,
        }
    );
}

#[test]
fn events_of_the_satan_fight() {
    assert_eq!(
        action("ACTION Cage 15.0 108 58"),
        TriggerActionDef::Cage {
            delay: 15.0,
            col: 108,
            row: 58,
        }
    );
    assert_eq!(
        action("ACTION Walk 0.0 96 45 5.0"),
        TriggerActionDef::Walk {
            delay: 0.0,
            col: 96,
            row: 45,
            seconds: 5.0,
        }
    );
    assert_eq!(
        action("ACTION Lives 2.0 1"),
        TriggerActionDef::Lives {
            delay: 2.0,
            count: 1,
        }
    );
}

#[test]
fn camera_move_parses_its_legs() {
    let leg = |row, seconds, zoom| CameraLeg {
        col: 226,
        row,
        seconds,
        zoom,
    };
    assert_eq!(
        action("ACTION CameraMove 0.5 226 19 0.8 1.0 1 0.6 226 19 1.6 226 25 0.8 zooms 1 0.8 1.4"),
        TriggerActionDef::CameraMove {
            delay: 0.5,
            hold: true,
            letterbox: Some(0.6),
            lock_zoom: true,
            lock_x: false,
            lock_y: false,
            legs: vec![leg(19, 1.0, 0.8), leg(19, 1.6, 0.8), leg(25, 0.8, 1.4)],
        }
    );
    for (line, last_zoom) in [
        (
            "ACTION CameraMove 4.0 102 47 1.33 2.0 0 - zooms 1 lock_x",
            1.33,
        ),
        (
            "ACTION CameraMove 4.0 102 47 1.33 2.0 0 - 102 40 1.0 zooms 1 0.5 lock_x",
            0.5,
        ),
    ] {
        let TriggerActionDef::CameraMove { lock_x, legs, .. } = action(line) else {
            unreachable!()
        };
        assert!(lock_x, "{line}");
        assert_eq!(legs.last().unwrap().zoom, last_zoom, "{line}");
    }
    assert_eq!(
        action("ACTION CameraZoom 3.0 2.0 1.5"),
        TriggerActionDef::CameraZoom {
            delay: 3.0,
            zoom: 2.0,
            seconds: 1.5,
        }
    );
    let TriggerActionDef::CameraMove {
        hold, letterbox, ..
    } = action("ACTION CameraMove 0 95 16 1.0 2.0 0 - 95 20 4.0 zooms 0 1.0")
    else {
        unreachable!()
    };
    assert_eq!((hold, letterbox), (false, None));
}

/// `Map.FindStartLocation` looks for air first.
#[test]
fn the_truck_stops_under_an_overhang() {
    let level = LevelData {
        width: 1,
        height: 4,
        raw_terrain: vec![vec![1], vec![1], vec![0], vec![1]],
        ..Default::default()
    };
    assert_eq!(level.start_location(), Vec2::new(80.0, 24.0));
}

#[test]
fn all_four_wm_intro_missions_parse_with_triggers_and_spawn() {
    let root = crate::assets::local_assets_dir();
    if !root.join("levels/level1.full").exists() {
        return;
    }
    for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        let lvl = load_mission_level(&root, i);
        assert!(lvl.width >= 40 && lvl.height >= 32, "{}", m.id);
        let ts = lvl.start_location();
        assert!(
            ts.x >= 0.0 && ts.x < lvl.width as f32 * TILE && ts.y >= 24.0,
            "{} {ts:?}",
            m.id
        );
        if i < 4 {
            assert!(
                (ts.x - 80.0).abs() < 0.01 && ts.y >= 100.0,
                "{} {ts:?}",
                m.id
            );
        }
        assert!(!lvl.doodads.is_empty(), "{} doodads", m.id);
        if (1..4).contains(&i) {
            assert!(!lvl.triggers.is_empty(), "{} triggers", m.id);
        }
    }
}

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

#[test]
fn biome_campaign_missions_parse_with_themes_and_solid_terrain() {
    let root = crate::assets::local_assets_dir();
    let expected = [
        (12, BiomeTheme::City, false),
        (13, BiomeTheme::BurningJungle, false),
        (14, BiomeTheme::Hell, false),
        (15, BiomeTheme::Forest, true),
    ];
    for (idx, theme, alien) in expected {
        let path = root.join(CAMPAIGN_MISSIONS[idx].file);
        if !path.exists() {
            continue;
        }
        let lvl = load_mission_level(&root, idx);
        assert_eq!(lvl.biome_theme(), theme, "mission {idx} biome theme");
        assert_eq!(lvl.has_alien_content(), alien, "mission {idx} alien flag");
        let grid = crate::terrain::TerrainGrid::from_level(&lvl);
        let solid_count = (0..grid.height)
            .flat_map(|y| (0..grid.width).map(move |x| (x as i32, y as i32)))
            .filter(|&(x, y)| grid.is_solid(x, y))
            .count();
        assert!(
            solid_count > 100,
            "mission {idx} must recognize biome terrain as solid (got {solid_count})"
        );
    }
}

#[test]
fn biome_terrain_types_are_solid_climbable_and_destructible() {
    let mut grid = crate::terrain::TerrainGrid {
        width: 8,
        height: 4,
        cells: vec![vec![0; 8]; 4],
        back: vec![vec![0; 8]; 4],
        ..Default::default()
    };
    // CityBrick(59), CityRoad(78), HellEarth(47), HellRock(48),
    // AlienEarth(14), AlienFlesh(36), MetalLadder(63), AlienLadder(39)
    grid.cells[1] = vec![59, 78, 47, 48, 14, 36, 63, 39];
    for col in 0..6 {
        assert!(grid.is_solid(col, 1), "col {col} should be solid");
        assert!(
            grid.health_of(grid.cells[1][col as usize]) > 0,
            "col {col} should be destructible"
        );
    }
    assert!(grid.is_ladder(6, 1), "MetalLadder (63) should be climbable");
    assert!(grid.is_ladder(7, 1), "AlienLadder (39) should be climbable");
    assert!(!grid.is_solid(6, 1));
    assert!(!grid.is_solid(7, 1));
}
