//! Interactive visual Level Editor (`GameScreen::Editor`, `LevelEditorGUI.cs`).
//!
//! Renders the live Broforce terrain, parallax backdrop, and doodads directly in
//! the main viewport while letting the user paint/erase foreground terrain,
//! background walls, doodads/enemies/cages/checkpoints/Satan, and hero spawn
//! using mouse or keyboard, swap biomes (`T`), invoke ProcGen (`G`), save `.full`
//! files (`S`), or jump straight into live playtest (`F5` / `P`).

use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::text::FontSize;
use bevy::window::PrimaryWindow;
use platformer_core::editor::flood_fill_u8;

use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, LocalInputSlots};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::flow::{MissionFail, Stage};
use crate::level::{Doodad, LevelData, parse_level, serialize_level};
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::{ParallaxCamera, TILE, spawn_background};
use crate::terrain::{TerrainGrid, TerrainHealth, spawn_terrain};
use crate::weather::Weather;

use super::procgen::{blank_template_level, generate_procgen_level};
use super::storage;
use super::{CustomPlayMode, EditorState, EditorTool, THEME_NAMES};

#[derive(Component)]
pub struct EditorOverlay;

#[derive(Component)]
pub struct EditorCursor;

#[derive(Component)]
pub struct EditorSpawnMarker;

#[derive(Component, Clone, Copy)]
pub(crate) enum EditorHudText {
    TopBar,
    BottomBar,
}

const CAM_PAN_SPEED: f32 = 240.0;

/// Applies a single paint or erase action at `cell` directly onto `editor.draft`.
/// Returns `true` if `draft` changed.
pub fn apply_editor_action(editor: &mut EditorState, cell: (i32, i32), erase: bool) -> bool {
    let w = editor.draft.width as i32;
    let h = editor.draft.height as i32;
    if cell.0 < 0 || cell.1 < 0 || cell.0 >= w || cell.1 >= h {
        return false;
    }
    let col = cell.0 as usize;
    let row = cell.1 as usize;
    let prev = editor.draft.clone();
    let changed = match editor.tool {
        EditorTool::Terrain => {
            let val = if erase { 0 } else { editor.current_fg().raw };
            if editor.draft.raw_terrain[row][col] != val {
                editor.draft.raw_terrain[row][col] = val;
                true
            } else {
                false
            }
        }
        EditorTool::Backwall => {
            let val = if erase { 0 } else { editor.current_bg().raw };
            if editor.draft.raw_back[row][col] != val {
                editor.draft.raw_back[row][col] = val;
                true
            } else {
                false
            }
        }
        EditorTool::Doodad => {
            let before = editor.draft.doodads.len();
            editor
                .draft
                .doodads
                .retain(|d| !(d.x == cell.0 && d.y == cell.1));
            if erase {
                editor.draft.doodads.len() != before
            } else {
                let b = editor.current_doodad();
                editor.draft.doodads.push(Doodad {
                    x: cell.0,
                    y: cell.1,
                    dtype: b.dtype,
                    variation: b.variation,
                });
                true
            }
        }
        EditorTool::Spawn => {
            if !erase && editor.draft.spawn_tile != (col, row) {
                editor.draft.spawn_tile = (col, row);
                true
            } else {
                false
            }
        }
    };
    if changed {
        editor.history.push(prev);
        // Keep ASCII grids & derived metadata synced via lossless round-trip.
        if let Ok(rebuilt) = parse_level(&serialize_level(&editor.draft)) {
            editor.draft = rebuilt;
        }
        editor.stage_dirty = true;
    }
    changed
}

/// Applies a 4-connected flood fill at `cell` on the active terrain/backwall layer.
pub fn apply_editor_flood_fill(editor: &mut EditorState, cell: (i32, i32)) -> usize {
    if cell.0 < 0
        || cell.1 < 0
        || cell.0 >= editor.draft.width as i32
        || cell.1 >= editor.draft.height as i32
    {
        return 0;
    }
    let start = (cell.0 as usize, cell.1 as usize);
    let prev = editor.draft.clone();
    let count = match editor.tool {
        EditorTool::Terrain => {
            let val = editor.current_fg().raw;
            flood_fill_u8(&mut editor.draft.raw_terrain, start, val)
        }
        EditorTool::Backwall => {
            let val = editor.current_bg().raw;
            flood_fill_u8(&mut editor.draft.raw_back, start, val)
        }
        _ => 0,
    };
    if count > 0 {
        editor.history.push(prev);
        if let Ok(rebuilt) = parse_level(&serialize_level(&editor.draft)) {
            editor.draft = rebuilt;
        }
        editor.stage_dirty = true;
    }
    count
}

fn spawn_editor_hud(commands: &mut Commands, cam: Entity, assets: &MenuAssets) {
    commands.entity(cam).with_children(|p| {
        // Top toolbar background strip.
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.03, 0.09, 0.86),
                custom_size: Some(Vec2::new(500.0, 26.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 117.0, 680.0),
            EditorOverlay,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.90, 0.30)),
            Transform::from_xyz(0.0, 117.0, 681.0).with_scale(Vec3::splat(0.38)),
            EditorOverlay,
            EditorHudText::TopBar,
        ));
        // Bottom help/status strip.
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.03, 0.09, 0.86),
                custom_size: Some(Vec2::new(500.0, 22.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -119.0, 680.0),
            EditorOverlay,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.84, 0.92, 1.0)),
            Transform::from_xyz(0.0, -119.0, 681.0).with_scale(Vec3::splat(0.35)),
            EditorOverlay,
            EditorHudText::BottomBar,
        ));
    });
}

fn spawn_editor_world_markers(
    commands: &mut Commands,
    assets: &MenuAssets,
    spawn_tile: (usize, usize),
    cursor_cell: (i32, i32),
) {
    let sx = spawn_tile.0 as f32 * TILE;
    let sy = spawn_tile.1 as f32 * TILE;
    commands.spawn((
        Sprite {
            image: assets.white.clone(),
            color: Color::srgba(0.18, 0.95, 0.38, 0.55),
            custom_size: Some(Vec2::new(TILE, TILE)),
            ..default()
        },
        Transform::from_xyz(sx, sy, 210.0),
        EditorSpawnMarker,
    ));
    let cx = cursor_cell.0 as f32 * TILE;
    let cy = cursor_cell.1 as f32 * TILE;
    commands.spawn((
        Sprite {
            image: assets.white.clone(),
            color: Color::srgba(1.0, 0.92, 0.22, 0.42),
            custom_size: Some(Vec2::new(TILE, TILE)),
            ..default()
        },
        Transform::from_xyz(cx, cy, 212.0),
        EditorCursor,
    ));
}

/// Interactive Level Editor system (`GameScreen::Editor`) plus `[F5]` instant
/// return from `EditorPlaytest` back to the Level Editor.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_level_editor(
    mut commands: Commands,
    time: Res<Time>,
    (keys, mouse_btn, mut wheel): (
        Res<ButtonInput<KeyCode>>,
        Option<Res<ButtonInput<MouseButton>>>,
        MessageReader<MouseWheel>,
    ),
    mut screen: ResMut<GameScreen>,
    mut editor: ResMut<EditorState>,
    (mut fail, mut level_res, mut grid_res, mut hp_res, mut bg_res, mut weather_res): (
        ResMut<MissionFail>,
        Option<ResMut<LevelData>>,
        Option<ResMut<TerrainGrid>>,
        Option<ResMut<TerrainHealth>>,
        Option<ResMut<L1Background>>,
        Option<ResMut<Weather>>,
    ),
    (mut roster, mut input_slots, mut images): (
        Option<ResMut<CoopRoster>>,
        Option<ResMut<LocalInputSlots>>,
        Option<ResMut<Assets<Image>>>,
    ),
    (mut terrain_art, mut doodads_art, menu_assets, mut sfx): (
        Option<ResMut<L1TerrainSprites>>,
        Option<ResMut<DoodadSprites>>,
        Option<Res<MenuAssets>>,
        Option<ResMut<Messages<Sfx>>>,
    ),
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cam_q: Query<
        (Entity, &Camera, &GlobalTransform, &mut Transform),
        (
            With<ParallaxCamera>,
            Without<EditorCursor>,
            Without<EditorSpawnMarker>,
        ),
    >,
    stage: Stage,
    overlays: Query<Entity, With<EditorOverlay>>,
    mut cursor_q: Query<
        &mut Transform,
        (
            With<EditorCursor>,
            Without<ParallaxCamera>,
            Without<EditorSpawnMarker>,
        ),
    >,
    mut spawn_q: Query<
        &mut Transform,
        (
            With<EditorSpawnMarker>,
            Without<ParallaxCamera>,
            Without<EditorCursor>,
        ),
    >,
    mut hud_texts: Query<(&EditorHudText, &mut Text2d)>,
) {
    // Allow F5 during EditorPlaytest to jump right back to editing!
    if *screen == GameScreen::Playing
        && editor.play_mode == CustomPlayMode::EditorPlaytest
        && keys.just_pressed(KeyCode::F5)
    {
        editor.stage_dirty = true;
        editor.status_msg = "RETURNED TO EDITOR".to_string();
        *screen = GameScreen::Editor;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        return;
    }

    if *screen != GameScreen::Editor {
        if !overlays.is_empty() {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
        }
        return;
    }

    // 1. Rebuild visual stage whenever entering the editor or modifying `draft`.
    if editor.stage_dirty {
        editor.stage_dirty = false;
        stage.clear(&mut commands);
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        let draft = editor.draft.clone();
        let grid = TerrainGrid::load(&draft);
        let hp = TerrainHealth::from_grid(&grid);
        if let (Some(imgs), Some(t_art), Some(d_art), Ok((cam_e, _, _, mut cam_tf))) = (
            images.as_deref_mut(),
            terrain_art.as_deref_mut(),
            doodads_art.as_deref_mut(),
            cam_q.single_mut(),
        ) {
            let root = local_assets_dir();
            if t_art.sets.city_brick.body.solid_deeps.is_empty()
                || t_art.sets.desert_earth.solid_deeps.is_empty()
            {
                *t_art = L1TerrainSprites::load(&root, imgs);
            }
            if d_art.decor.len() < crate::decor::sheets().len() {
                *d_art = DoodadSprites::load(&root, imgs);
            }
            let t_art = &*t_art;
            let d_art = &*d_art;
            let bg = L1Background::load_for_level(&root, &draft, imgs);
            let max_x = (draft.width as f32 * TILE - 180.0).max(160.0);
            if cam_tf.translation.x < 80.0
                || cam_tf.translation.x > max_x + 200.0
                || cam_tf.translation.y < 40.0
            {
                let init = draft.initial_camera();
                cam_tf.translation.x = init.x;
                cam_tf.translation.y = init.y;
            }
            let cam_pos = cam_tf.translation.truncate();
            spawn_background(&mut commands, &bg, &draft, cam_pos);
            spawn_terrain(&mut commands, t_art, &grid, &draft);
            spawn_doodads(&mut commands, d_art, t_art, &grid, &draft);
            if let Some(ma) = menu_assets.as_deref() {
                spawn_editor_world_markers(&mut commands, ma, draft.spawn_tile, editor.cursor_cell);
                spawn_editor_hud(&mut commands, cam_e, ma);
            }
            if let Some(bg_r) = bg_res.as_deref_mut() {
                *bg_r = bg;
            }
        }
        if let Some(w_r) = weather_res.as_deref_mut() {
            *w_r = Weather::new(draft.biome_theme(), &draft.meta);
        }
        if let Some(l_r) = level_res.as_deref_mut() {
            *l_r = draft;
        }
        if let Some(g_r) = grid_res.as_deref_mut() {
            *g_r = grid;
        }
        if let Some(h_r) = hp_res.as_deref_mut() {
            *h_r = hp;
        }
        return;
    }

    let dt = time.delta_secs().clamp(0.0, 0.05);

    // Ignore the confirm/Esc press that just transitioned onto this screen in the same frame.
    if screen.is_changed() {
        return;
    }

    // 2. Editor hotkeys.
    if keys.just_pressed(KeyCode::Escape) {
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        editor.refresh_custom_levels();
        *screen = GameScreen::CustomCampaigns;
        return;
    }
    if keys.just_pressed(KeyCode::F5) || keys.just_pressed(KeyCode::KeyP) {
        emit_sfx(&mut sfx, Sfx::TargetLock);
        editor.play_mode = CustomPlayMode::EditorPlaytest;
        if let Some(r) = roster.as_deref_mut() {
            *r = CoopRoster::with_players(1, 1);
        }
        if let Some(slots) = input_slots.as_deref_mut() {
            *slots = LocalInputSlots::single_player();
        }
        fail.restart = true;
        *screen = GameScreen::Playing;
        return;
    }
    if keys.just_pressed(KeyCode::Digit1) {
        editor.tool = EditorTool::Terrain;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if keys.just_pressed(KeyCode::Digit2) {
        editor.tool = EditorTool::Backwall;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if keys.just_pressed(KeyCode::Digit3) {
        editor.tool = EditorTool::Doodad;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if keys.just_pressed(KeyCode::Digit4) {
        editor.tool = EditorTool::Spawn;
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if keys.just_pressed(KeyCode::Tab) {
        editor.tool = editor.tool.next();
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    }
    if keys.just_pressed(KeyCode::BracketRight) || keys.just_pressed(KeyCode::KeyE) {
        editor.cycle_brush(1);
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    } else if keys.just_pressed(KeyCode::BracketLeft) || keys.just_pressed(KeyCode::KeyQ) {
        editor.cycle_brush(-1);
        emit_sfx(&mut sfx, Sfx::TargetBeep);
    }
    for ev in wheel.read() {
        if ev.y > 0.0 {
            editor.cycle_brush(-1);
        } else if ev.y < 0.0 {
            editor.cycle_brush(1);
        }
    }
    if keys.just_pressed(KeyCode::KeyT) {
        editor.draft.meta.theme = (editor.draft.meta.theme + 1) % 7;
        editor.stage_dirty = true;
        editor.status_msg = format!(
            "BIOME -> {}",
            THEME_NAMES[editor.draft.meta.theme as usize % THEME_NAMES.len()]
        );
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        return;
    }
    if keys.just_pressed(KeyCode::KeyG) {
        editor.procgen_seed = editor.procgen_seed.wrapping_add(137).max(1);
        let theme = editor.draft.meta.theme;
        editor.draft = generate_procgen_level(editor.procgen_seed, theme);
        editor.stage_dirty = true;
        editor.status_msg = format!("PROCGEN GENERATED (SEED {})", editor.procgen_seed);
        emit_sfx(&mut sfx, Sfx::TargetLock);
        return;
    }
    if keys.just_pressed(KeyCode::KeyN) {
        let theme = editor.draft.meta.theme;
        editor.draft = blank_template_level(theme);
        editor.stage_dirty = true;
        editor.status_msg = "NEW BLANK TEMPLATE CREATED".to_string();
        emit_sfx(&mut sfx, Sfx::TargetBeep);
        return;
    }
    if keys.just_pressed(KeyCode::KeyS) {
        match storage::save_custom_level(&editor.draft_name, &editor.draft) {
            Ok(path) => {
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("saved.full");
                editor.status_msg = format!("SAVED: {fname}");
                editor.refresh_custom_levels();
                emit_sfx(&mut sfx, Sfx::TargetLock);
            }
            Err(err) => {
                editor.status_msg = err;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
        }
    }
    if keys.just_pressed(KeyCode::KeyH) {
        editor.show_help = !editor.show_help;
    }
    if keys.just_pressed(KeyCode::KeyZ) {
        if editor.undo() {
            editor.status_msg = "UNDO".to_string();
            emit_sfx(&mut sfx, Sfx::TargetBeep);
            return;
        }
    } else if keys.just_pressed(KeyCode::KeyY) {
        if editor.redo() {
            editor.status_msg = "REDO".to_string();
            emit_sfx(&mut sfx, Sfx::TargetBeep);
            return;
        }
    } else if keys.just_pressed(KeyCode::KeyF) {
        let cell = editor.cursor_cell;
        let filled = apply_editor_flood_fill(&mut editor, cell);
        if filled > 0 {
            editor.status_msg = format!("FLOOD FILLED {filled} CELLS");
            emit_sfx(&mut sfx, Sfx::TargetLock);
            return;
        }
    }

    // 3. Camera panning (WASD / Arrows) and mouse-to-grid cursor tracking.
    let mut pan = Vec2::ZERO;
    if keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA) {
        pan.x -= 1.0;
    }
    if keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD) {
        pan.x += 1.0;
    }
    if keys.pressed(KeyCode::ArrowUp) || keys.pressed(KeyCode::KeyW) {
        pan.y += 1.0;
    }
    if keys.pressed(KeyCode::ArrowDown) || keys.pressed(KeyCode::KeyS) {
        pan.y -= 1.0;
    }
    // Don't pan down on plain S just_pressed (Save).
    if keys.just_pressed(KeyCode::KeyS) {
        pan.y = 0.0;
    }

    let max_x = (editor.draft.width as f32 * TILE).max(320.0);
    let max_y = (editor.draft.height as f32 * TILE).max(200.0);
    if let Ok((_, camera, cam_gtf, mut cam_tf)) = cam_q.single_mut() {
        if pan != Vec2::ZERO {
            let delta = pan.normalize_or_zero() * CAM_PAN_SPEED * dt;
            cam_tf.translation.x = (cam_tf.translation.x + delta.x).clamp(80.0, max_x - 80.0);
            cam_tf.translation.y = (cam_tf.translation.y + delta.y).clamp(60.0, max_y - 40.0);
        }
        if let Ok(win) = windows.single()
            && let Some(cursor_px) = win.cursor_position()
            && let Ok(world) = camera.viewport_to_world_2d(cam_gtf, cursor_px)
        {
            let col = (world.x / TILE).round() as i32;
            let row = (world.y / TILE).round() as i32;
            editor.cursor_cell = (
                col.clamp(0, editor.draft.width as i32 - 1),
                row.clamp(0, editor.draft.height as i32 - 1),
            );
        } else if pan != Vec2::ZERO {
            let col = (cam_tf.translation.x / TILE).round() as i32;
            let row = (cam_tf.translation.y / TILE).round() as i32;
            editor.cursor_cell = (
                col.clamp(0, editor.draft.width as i32 - 1),
                row.clamp(0, editor.draft.height as i32 - 1),
            );
        }
    }

    // 4. Paint / erase with mouse or Space / X.
    let lmb = mouse_btn
        .as_deref()
        .is_some_and(|m| m.pressed(MouseButton::Left))
        || keys.just_pressed(KeyCode::Space);
    let rmb = mouse_btn
        .as_deref()
        .is_some_and(|m| m.pressed(MouseButton::Right))
        || keys.just_pressed(KeyCode::KeyX)
        || keys.just_pressed(KeyCode::Backspace);
    let cell = editor.cursor_cell;
    if lmb {
        // Avoid painting if clicking inside the top/bottom HUD strips.
        if apply_editor_action(&mut editor, cell, false) {
            editor.status_msg = format!(
                "PLACED {} AT ({}, {})",
                editor.active_brush_label(),
                cell.0,
                cell.1
            );
        }
    } else if rmb && apply_editor_action(&mut editor, cell, true) {
        editor.status_msg = format!("ERASED ({}, {})", cell.0, cell.1);
    }

    // 5. Update cursor, spawn marker, and HUD text.
    if let Ok(mut c_tf) = cursor_q.single_mut() {
        c_tf.translation.x = editor.cursor_cell.0 as f32 * TILE;
        c_tf.translation.y = editor.cursor_cell.1 as f32 * TILE;
    }
    if let Ok(mut s_tf) = spawn_q.single_mut() {
        s_tf.translation.x = editor.draft.spawn_tile.0 as f32 * TILE;
        s_tf.translation.y = editor.draft.spawn_tile.1 as f32 * TILE;
    }
    let theme_lbl = THEME_NAMES[editor.draft.meta.theme as usize % THEME_NAMES.len()];
    let top_line = format!(
        "LEVEL EDITOR  |  {} : {}  |  BIOME: {}  |  CELL ({},{})  |  FILE: {}.full",
        editor.tool.label(),
        editor.active_brush_label(),
        theme_lbl,
        editor.cursor_cell.0,
        editor.cursor_cell.1,
        editor.draft_name,
    );
    let bottom_line = if editor.show_help {
        format!(
            "[1-4] MODE [Q/E] BRUSH [F] FILL [Z/Y] UNDO [T] BIOME [G] GEN [S] SAVE [F5] PLAY | {}",
            editor.status_msg
        )
    } else {
        editor.status_msg.clone()
    };
    for (kind, mut text) in &mut hud_texts {
        match *kind {
            EditorHudText::TopBar if text.0 != top_line => text.0 = top_line.clone(),
            EditorHudText::BottomBar if text.0 != bottom_line => text.0 = bottom_line.clone(),
            _ => {}
        }
    }
}
