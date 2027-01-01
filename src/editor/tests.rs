use crate::level::{parse_level, serialize_level};

use super::editor_sys::{apply_editor_action, apply_editor_flood_fill};
use super::procgen::blank_template_level;
use super::storage::{
    delete_custom_level, list_custom_levels_in, load_custom_level, sanitize_level_name,
    save_level_to_path,
};
use super::*;

#[test]
fn level_serialize_and_parse_round_trip_all_biomes() {
    for theme in 0..7u8 {
        let lvl = generate_procgen_level(1984 + theme as u64, theme);
        let text = serialize_level(&lvl);
        let parsed = parse_level(&text).expect("serialized level must parse cleanly");
        assert_eq!(parsed.width, lvl.width);
        assert_eq!(parsed.height, lvl.height);
        assert_eq!(parsed.spawn_tile, lvl.spawn_tile);
        assert_eq!(parsed.meta.theme, theme);
        assert_eq!(parsed.raw_terrain, lvl.raw_terrain);
        assert_eq!(parsed.raw_back, lvl.raw_back);
        assert_eq!(parsed.doodads, lvl.doodads);
    }
}

#[test]
fn procgen_generates_complete_deterministic_levels_for_all_7_biomes() {
    for theme in 0..7u8 {
        let a = generate_procgen_level(4242, theme);
        let b = generate_procgen_level(4242, theme);
        assert_eq!(
            a.raw_terrain, b.raw_terrain,
            "procgen must be deterministic"
        );
        assert_eq!(a.doodads, b.doodads);

        // Must have solid ground under hero spawn, rescue cages, checkpoints, enemies & Satan.
        let (sx, sy) = a.spawn_tile;
        assert!(a.raw_terrain[sy - 1][sx] != 0, "spawn must stand on ground");
        assert!(
            a.doodads.iter().any(|d| d.dtype == 4),
            "biome {theme} must include Satan finish"
        );
        assert!(
            a.doodads.iter().filter(|d| d.dtype == 3).count() >= 2,
            "biome {theme} must include mid and final checkpoints"
        );
        assert!(
            a.doodads.iter().any(|d| d.dtype == 1),
            "biome {theme} must include rescue cage"
        );
        let enemy_count = a
            .doodads
            .iter()
            .filter(|d| d.dtype == 5 || d.dtype == 74)
            .count();
        assert!(enemy_count >= 5, "biome {theme} must spawn enemies");
    }
}

#[test]
fn custom_level_storage_saves_lists_loads_and_deletes() {
    let dir = std::env::temp_dir().join(format!("broforce_editor_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    assert_eq!(sanitize_level_name("My Boss Map!!"), "my_boss_map__");
    let lvl = blank_template_level(4);
    let path = dir.join("test_hell.full");
    save_level_to_path(&path, &lvl).unwrap();

    let entries = list_custom_levels_in(&dir);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "test_hell");
    assert_eq!(entries[0].theme, 4);

    let loaded = load_custom_level(&entries[0].path).unwrap();
    assert_eq!(loaded.meta.theme, 4);
    assert_eq!(loaded.doodads, lvl.doodads);

    delete_custom_level(&entries[0].path).unwrap();
    assert!(list_custom_levels_in(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editor_undo_redo_and_flood_fill_work_via_platformer_core() {
    let mut ed = EditorState {
        draft: blank_template_level(0),
        ..Default::default()
    };
    ed.tool = EditorTool::Terrain;
    ed.fg_brush = 1; // STONE (raw = 2)
    assert_eq!(ed.draft.raw_terrain[10][10], 0);
    assert!(apply_editor_action(&mut ed, (10, 10), false));
    assert_eq!(ed.draft.raw_terrain[10][10], 2);
    assert!(ed.undo());
    assert_eq!(ed.draft.raw_terrain[10][10], 0);
    assert!(ed.redo());
    assert_eq!(ed.draft.raw_terrain[10][10], 2);

    // Flood-fill the bottom earth band (row 0, col 0) from earth (1) to stone (2).
    let filled = apply_editor_flood_fill(&mut ed, (0, 0));
    assert!(filled > 50);
    assert_eq!(ed.draft.raw_terrain[0][0], 2);
    assert!(ed.undo());
    assert_eq!(ed.draft.raw_terrain[0][0], 1);
}

#[test]
fn editor_paints_terrain_backwall_doodads_and_spawn_and_erases() {
    let mut ed = EditorState {
        draft: blank_template_level(0),
        ..Default::default()
    };

    // Paint steel block at (10, 10) then erase it.
    ed.tool = EditorTool::Terrain;
    ed.fg_brush = FG_BRUSHES.iter().position(|b| b.raw == 13).unwrap();
    assert!(apply_editor_action(&mut ed, (10, 10), false));
    assert_eq!(ed.draft.raw_terrain[10][10], 13);
    assert!(apply_editor_action(&mut ed, (10, 10), true));
    assert_eq!(ed.draft.raw_terrain[10][10], 0);

    // Paint backwall at (12, 8).
    ed.tool = EditorTool::Backwall;
    ed.bg_brush = 0;
    assert!(apply_editor_action(&mut ed, (12, 8), false));
    assert_eq!(ed.draft.raw_back[8][12], BG_BRUSHES[0].raw);

    // Place a Terrorcopter doodad at (20, 12) then erase it.
    ed.tool = EditorTool::Doodad;
    ed.doodad_brush = DOODAD_BRUSHES.iter().position(|b| b.dtype == 9).unwrap();
    assert!(apply_editor_action(&mut ed, (20, 12), false));
    assert!(
        ed.draft
            .doodads
            .iter()
            .any(|d| d.x == 20 && d.y == 12 && d.dtype == 9)
    );
    assert!(apply_editor_action(&mut ed, (20, 12), true));
    assert!(!ed.draft.doodads.iter().any(|d| d.x == 20 && d.y == 12));

    // Move hero spawn to (8, 6).
    ed.tool = EditorTool::Spawn;
    assert!(apply_editor_action(&mut ed, (8, 6), false));
    assert_eq!(ed.draft.spawn_tile, (8, 6));
}
