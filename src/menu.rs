//! Main Menu, Pause Menu (`Esc`), and Mission Statistics (`MissionStats`).
//!
//! - On a normal launch (`make run`), the game opens on [`GameScreen::MainMenu`]
//!   with the waving US flag backdrop (`flagUSSprite` + scrolling `flagShadows`),
//!   the official animated **BROFORCE** logo (`MenuLogoAnimation`), looping
//!   `music_menu.wav`, and keyboard/gamepad navigation (`PLAY CAMPAIGN` on the
//!   [`crate::world_map`], `MISSION` for one mission without the map,
//!   `SELECT BRO` cycling all 48 bros, `RESET PROGRESS`, `QUIT`).
//! - During gameplay, `Esc` (or Gamepad `Start`) opens [`GameScreen::Paused`]
//!   (`RESUME`, `RESTART MISSION`, `RETURN TO MAP` in the missions from the map,
//!   `MAIN MENU`) freezing all simulation systems.
//! - Headless tests and offscreen capture runs (`BF_SCREENSHOT`, `BF_BRO`, etc.)
//!   default straight to [`GameScreen::Playing`] unless `BF_MENU=1` or `BF_PAUSE=1`.

use std::path::Path;

use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::{bro_defs, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::{CutsceneState, SeenIntros};
use crate::extraction::ExtractionState;
use crate::flight::Flight;
use crate::flow::MissionFail;
use crate::level::{CAMPAIGN_MISSIONS, CampaignState};
use crate::parallax::ParallaxCamera;
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch};
use crate::save::{
    CampaignProgress, ControlAction, GameSettings, KeyBindings, first_bindable_just_pressed,
    key_display_label,
};
use crate::world_map::progress::Journey;

const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameScreen {
    MainMenu,
    #[default]
    Playing,
    Paused,
    /// The helicopter on its way to a territory: [`crate::flight`].
    Flight,
    /// The globe with the territories.
    Map,
}

/// Returns the startup screen: `MainMenu` for normal interactive launches,
/// `Playing` when automation/capture env vars are set (unless `BF_MENU=1`/`BF_PAUSE=1`).
pub fn initial_game_screen() -> GameScreen {
    if std::env::var_os("BF_MAP").is_some() {
        return GameScreen::Map;
    }
    if std::env::var_os("BF_MENU").is_some() || std::env::var_os("BF_CONTROLS").is_some() {
        return GameScreen::MainMenu;
    }
    if std::env::var_os("BF_PAUSE").is_some() {
        return GameScreen::Paused;
    }
    let automated = [
        "BF_SCREENSHOT",
        "BF_BRO",
        "BF_LEVEL",
        "BF_CAM",
        "BF_BLAST",
        "BF_KILL_AT",
        "BF_AUTO_FIRE",
        "BF_AUTO_SPECIAL",
        "BF_CUTSCENE",
        "BF_EXTRACT",
        "BF_FLIGHT",
    ]
    .iter()
    .any(|k| std::env::var_os(k).is_some());
    if automated {
        GameScreen::Playing
    } else {
        GameScreen::MainMenu
    }
}

pub fn is_playing(screen: Option<Res<GameScreen>>) -> bool {
    screen.is_none_or(|s| *s == GameScreen::Playing)
}

/// Per-mission runtime counters displayed on the `"AREA LIBERATED"` summary.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct MissionStats {
    pub elapsed: f32,
    pub kills: u32,
    pub satan_killed: bool,
    pub rescues: u32,
}

impl MissionStats {
    #[cfg(test)]
    pub fn format_summary(&self) -> String {
        let total = self.elapsed.max(0.0);
        let mins = (total / 60.0).floor() as u32;
        let secs = total - mins as f32 * 60.0;
        format!(
            "TIME {:02}:{:04.1}   |   KILLS {}   |   BROS RESCUED {}",
            mins, secs, self.kills, self.rescues
        )
    }
}

/// `LevelStats.elapsedTime`. [`crate::brotality::run_brotality`] counts the rest.
pub fn tick_mission_stats(
    time: Res<Time>,
    mut stats: ResMut<MissionStats>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    extraction: Option<Res<ExtractionState>>,
) {
    if cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
        || extraction.is_some_and(|e| e.is_over())
    {
        return;
    }
    stats.elapsed += time.delta_secs().clamp(0.0, 0.05);
}

#[derive(Resource, Clone)]
pub struct MenuAssets {
    pub logo: Handle<Image>,
    pub flag: Handle<Image>,
    pub flag_shadows: Handle<Image>,
    pub white: Handle<Image>,
}

impl MenuAssets {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [20, 30, 60, 255].repeat(4), false)),
            }
        };
        Self {
            logo: load("props/menu_logo.rgba", images),
            flag: load("props/menu_flag.rgba", images),
            flag_shadows: load("cutscenes/flag_shadows.rgba", images),
            white: images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnedMenu {
    Main,
    Paused,
    Controls(GameScreen),
}

#[derive(Resource, Debug)]
pub struct MenuState {
    pub selected: usize,
    pub prev_selected: usize,
    pub selected_bro: usize,
    pub selected_mission: usize,
    pub controls_open: bool,
    /// RESET PROGRESS waits for a second press.
    pub asks_to_reset: bool,
    pub rebinding: Option<usize>,
    pub spawned_for: Option<SpawnedMenu>,
    pub anim_time: f32,
    pub keep_bro_on_restart: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            selected: 0,
            prev_selected: 0,
            selected_bro: 0,
            selected_mission: 0,
            controls_open: std::env::var_os("BF_CONTROLS").is_some(),
            asks_to_reset: false,
            rebinding: None,
            spawned_for: None,
            anim_time: 0.0,
            keep_bro_on_restart: false,
        }
    }
}

#[derive(Component)]
pub struct MenuOverlay;

#[derive(Component, Clone, Copy)]
pub enum MenuVisual {
    FlagShadow(usize),
    Logo,
    Item(usize),
}

fn spawn_menu_item_scaled(
    parent: &mut ChildSpawnerCommands,
    idx: usize,
    label: String,
    y: f32,
    selected: bool,
    scale: f32,
) {
    let color = if selected {
        Color::srgb(1.0, 0.88, 0.22)
    } else {
        Color::srgb(0.92, 0.94, 0.98)
    };
    let text = if selected {
        format!(">  {label}  <")
    } else {
        label
    };
    parent.spawn((
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(22.0),
            ..default()
        },
        TextColor(color),
        Transform::from_xyz(0.0, y, 710.0 + idx as f32 * 0.05).with_scale(Vec3::splat(scale)),
        MenuOverlay,
        MenuVisual::Item(idx),
    ));
}

fn spawn_menu_item(
    parent: &mut ChildSpawnerCommands,
    idx: usize,
    label: String,
    y: f32,
    selected: bool,
) {
    spawn_menu_item_scaled(parent, idx, label, y, selected, 0.50);
}

fn control_row_label(idx: usize, settings: GameSettings, rebinding: Option<usize>) -> String {
    if let Some(&action) = ControlAction::ALL.get(idx) {
        if rebinding == Some(idx) {
            format!("{} :  [ PRESS KEY ... ]", action.label())
        } else {
            format!(
                "{} :  [ {} ]",
                action.label(),
                key_display_label(settings.keys.get(action))
            )
        }
    } else if idx == ControlAction::ALL.len() {
        "RESET DEFAULTS".to_string()
    } else {
        "BACK".to_string()
    }
}

fn mission_label(idx: usize, progress: Option<&CampaignProgress>) -> String {
    let m = idx % CAMPAIGN_MISSIONS.len();
    let name = CAMPAIGN_MISSIONS[m].display_name;
    if progress.is_some_and(|p| p.is_completed(m)) {
        format!("MISSION: < {name} [LIBERATED] >")
    } else {
        format!("MISSION: < {name} >")
    }
}

fn reset_label(state: &MenuState) -> String {
    let label = if state.asks_to_reset {
        "RESET PROGRESS: PRESS AGAIN"
    } else {
        "RESET PROGRESS"
    };
    label.to_string()
}

fn spawn_main_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
    progress: Option<&CampaignProgress>,
) {
    let bro_name = bro_defs::BROS[state.selected_bro % bro_defs::BROS.len()]
        .name
        .to_uppercase();
    commands.entity(cam).with_children(|p| {
        // Waving patriotic US flag backdrop + dark cinema vignette.
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            MenuOverlay,
        ));
        for idx in 0..2 {
            p.spawn((
                Sprite {
                    image: assets.flag_shadows.clone(),
                    color: Color::srgba(1.0, 1.0, 1.0, 0.22),
                    custom_size: Some(Vec2::new(SHADOW_TILE_W, WORLD_H * 1.16)),
                    ..default()
                },
                Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 0.0, 701.0 + idx as f32 * 0.1),
                MenuOverlay,
                MenuVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.52),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        // Official BROFORCE logo (`MenuLogoAnimation` final frame).
        p.spawn((
            Sprite {
                image: assets.logo.clone(),
                custom_size: Some(Vec2::new(192.0, 100.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 66.0, 705.0),
            MenuOverlay,
            MenuVisual::Logo,
        ));
        // Dark arcade menu box behind options.
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.02, 0.08, 0.82),
                custom_size: Some(Vec2::new(330.0, 114.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -46.0, 706.0),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "PLAY CAMPAIGN".into(), 0.0, state.selected == 0);
        spawn_menu_item(
            p,
            1,
            mission_label(state.selected_mission, progress),
            -13.0,
            state.selected == 1,
        );
        spawn_menu_item(
            p,
            2,
            format!("BRO: < {bro_name} >"),
            -26.0,
            state.selected == 2,
        );
        spawn_menu_item(
            p,
            3,
            format!("MODE: < {} >", settings.mode.label()),
            -39.0,
            state.selected == 3,
        );
        spawn_menu_item(
            p,
            4,
            format!("VOLUME: < {}% >", settings.volume_pct),
            -52.0,
            state.selected == 4,
        );
        spawn_menu_item(p, 5, "CONTROLS".into(), -65.0, state.selected == 5);
        spawn_menu_item(p, 6, reset_label(state), -78.0, state.selected == 6);
        spawn_menu_item(p, 7, "QUIT".into(), -91.0, state.selected == 7);

        p.spawn((
            Text2d::new("ARROWS / WASD: SELECT   |   ENTER / Z / SPACE: CONFIRM"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 711.0).with_scale(Vec3::splat(0.40)),
            MenuOverlay,
        ));
    });
}

fn spawn_pause_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
    is_from_map: bool,
) {
    let mut last = vec!["RESTART MISSION", "MAIN MENU"];
    if is_from_map {
        last.insert(1, "RETURN TO MAP");
    }
    let height = 118.0 + 20.0 * last.len() as f32;
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.0, 0.04, 0.68),
                custom_size: Some(Vec2::new(WORLD_W + 160.0, WORLD_H + 160.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.05, 0.14, 0.92),
                custom_size: Some(Vec2::new(244.0, height)),
                ..default()
            },
            Transform::from_xyz(0.0, 75.0 - height / 2.0, 704.0),
            MenuOverlay,
        ));
        p.spawn((
            Text2d::new("PAUSED"),
            TextFont {
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 52.0, 709.0).with_scale(Vec3::splat(0.66)),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "RESUME".into(), 20.0, state.selected == 0);
        spawn_menu_item(
            p,
            1,
            format!("VOLUME: < {}% >", settings.volume_pct),
            0.0,
            state.selected == 1,
        );
        spawn_menu_item(p, 2, "CONTROLS".into(), -20.0, state.selected == 2);
        for (idx, label) in (3..).zip(last) {
            let y = 20.0 - 20.0 * idx as f32;
            spawn_menu_item(p, idx, label.into(), y, state.selected == idx);
        }
    });
}

fn spawn_controls_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
    settings: GameSettings,
    from_main_menu: bool,
) {
    commands.entity(cam).with_children(|p| {
        if from_main_menu {
            p.spawn((
                Sprite {
                    image: assets.flag.clone(),
                    custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 700.0),
                MenuOverlay,
            ));
            for idx in 0..2 {
                p.spawn((
                    Sprite {
                        image: assets.flag_shadows.clone(),
                        color: Color::srgba(1.0, 1.0, 1.0, 0.22),
                        custom_size: Some(Vec2::new(SHADOW_TILE_W, WORLD_H * 1.16)),
                        ..default()
                    },
                    Transform::from_xyz(idx as f32 * SHADOW_TILE_W, 0.0, 701.0 + idx as f32 * 0.1),
                    MenuOverlay,
                    MenuVisual::FlagShadow(idx),
                ));
            }
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.02, 0.06, 0.72),
                custom_size: Some(Vec2::new(WORLD_W + 160.0, WORLD_H + 160.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            MenuOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.05, 0.14, 0.94),
                custom_size: Some(Vec2::new(310.0, 214.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 704.0),
            MenuOverlay,
        ));
        p.spawn((
            Text2d::new("CONTROLS"),
            TextFont {
                font_size: FontSize::Px(28.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 88.0, 709.0).with_scale(Vec3::splat(0.62)),
            MenuOverlay,
        ));
        for idx in 0..11 {
            let y = 64.0 - idx as f32 * 14.5;
            spawn_menu_item_scaled(
                p,
                idx,
                control_row_label(idx, settings, state.rebinding),
                y,
                state.selected == idx,
                0.45,
            );
        }
        p.spawn((
            Text2d::new("ENTER / SPACE: REBIND KEY   |   ESC: CANCEL / BACK"),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.82, 0.92)),
            Transform::from_xyz(0.0, -98.0, 712.0).with_scale(Vec3::splat(0.38)),
            MenuOverlay,
        ));
    });
}

#[derive(SystemParam)]
pub struct MenuGameRefs<'w> {
    cutscene: Option<Res<'w, CutsceneState>>,
    fail: Option<ResMut<'w, MissionFail>>,
    extraction: Option<Res<'w, ExtractionState>>,
    active_bro: Option<ResMut<'w, ActiveBroDef>>,
    pending_bro: Option<ResMut<'w, PendingBroSwitch>>,
    unlocks: Option<ResMut<'w, BroUnlocks>>,
    campaign: Option<ResMut<'w, CampaignState>>,
    settings: Option<ResMut<'w, GameSettings>>,
    progress: Option<ResMut<'w, CampaignProgress>>,
    seen_intros: Option<ResMut<'w, SeenIntros>>,
    flight: Option<ResMut<'w, Flight>>,
    journey: Option<ResMut<'w, Journey>>,
    sfx: Option<ResMut<'w, Messages<Sfx>>>,
}

impl MenuGameRefs<'_> {
    /// The campaign begins anew. The mode, the volume and the keys stay.
    fn reset_progress(&mut self, state: &mut MenuState) {
        if let Some(unlocks) = self.unlocks.as_deref_mut() {
            *unlocks = BroUnlocks::default();
        }
        if let Some(progress) = self.progress.as_deref_mut() {
            *progress = CampaignProgress {
                dirty: true,
                ..default()
            };
        }
        if let Some(seen) = self.seen_intros.as_deref_mut() {
            *seen = SeenIntros::default();
            // Rambro starts without his card.
            seen.0[0] = true;
        }
        if let Some(journey) = self.journey.as_deref_mut() {
            *journey = Journey::default();
        }
        (state.selected_bro, state.selected_mission) = (0, 0);
    }

    fn choose_bro(&mut self, bro: usize) {
        let chosen = bro_defs::BROS[bro % bro_defs::BROS.len()];
        if let Some(ab) = self.active_bro.as_deref_mut() {
            ab.0 = chosen;
        }
        if let Some(pb) = self.pending_bro.as_deref_mut() {
            pb.0 = Some(chosen);
            pb.1 = false;
        }
        if let Some(u) = self.unlocks.as_deref_mut() {
            u.reset_ironbro();
            u.ensure_unlocked(chosen.id);
        }
    }

    fn is_from_map(&self) -> bool {
        self.journey.as_deref().is_some_and(|journey| journey.is_on)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_menu_and_pause(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut screen: ResMut<GameScreen>,
    mut state: ResMut<MenuState>,
    assets: Option<Res<MenuAssets>>,
    mut refs: MenuGameRefs,
    mut exit: MessageWriter<AppExit>,
    mut announced_title: Local<bool>,
    mut last_selected: Local<usize>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<MenuOverlay>>,
    mut visuals: Query<(
        &MenuVisual,
        &mut Transform,
        Option<&mut Text2d>,
        Option<&mut TextColor>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    state.anim_time += dt;

    let pad_start = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::Start));
    let pad_up = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::DPadUp));
    let pad_down = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::DPadDown));
    let pad_left = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::DPadLeft));
    let pad_right = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::DPadRight));
    let pad_confirm = gamepads
        .iter()
        .any(|g| g.just_pressed(GamepadButton::South));

    let esc = keys.just_pressed(KeyCode::Escape) || pad_start;
    let up = keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW) || pad_up;
    let down =
        keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS) || pad_down;
    let left =
        keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA) || pad_left;
    let right =
        keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD) || pad_right;
    let confirm = keys.just_pressed(KeyCode::Enter)
        || keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyZ)
        || pad_confirm;

    // 1) Handle state transitions & input.
    if *screen == GameScreen::MainMenu && !*announced_title {
        *announced_title = true;
        emit_sfx(&mut refs.sfx, Sfx::AnnouncerBroforce);
    }
    if *screen != GameScreen::Playing && state.controls_open {
        if let Some(slot) = state.rebinding {
            if esc {
                state.rebinding = None;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            } else if let Some(new_key) = first_bindable_just_pressed(&keys) {
                if let (Some(&action), Some(gs)) =
                    (ControlAction::ALL.get(slot), refs.settings.as_deref_mut())
                {
                    gs.keys.set(action, new_key);
                }
                state.rebinding = None;
                emit_sfx(&mut refs.sfx, Sfx::TargetLock);
            }
        } else if esc {
            state.controls_open = false;
            state.selected = state.prev_selected;
            emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
        } else {
            if up {
                state.selected = (state.selected + 10) % 11;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            } else if down {
                state.selected = (state.selected + 1) % 11;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            }
            if confirm {
                match state.selected {
                    0..=8 => {
                        state.rebinding = Some(state.selected);
                        emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                    }
                    9 => {
                        if let Some(gs) = refs.settings.as_deref_mut() {
                            gs.keys = KeyBindings::default();
                        }
                        emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                    }
                    _ => {
                        state.controls_open = false;
                        state.selected = state.prev_selected;
                        emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                    }
                }
            }
        }
    } else {
        match *screen {
            GameScreen::Flight | GameScreen::Map => {}
            GameScreen::Playing => {
                let blocked = refs.cutscene.as_deref().is_some_and(|c| c.active)
                    || refs.fail.as_deref().is_some_and(|f| f.active)
                    || refs.extraction.as_deref().is_some_and(|e| e.is_over());
                if esc && !blocked {
                    *screen = GameScreen::Paused;
                    state.selected = 0;
                    state.controls_open = false;
                    state.rebinding = None;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
            }
            GameScreen::MainMenu => {
                if up {
                    state.selected = (state.selected + 7) % 8;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if down {
                    state.selected = (state.selected + 1) % 8;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
                state.asks_to_reset &= state.selected == 6;
                if state.selected == 1 && (left || right) {
                    let len = CAMPAIGN_MISSIONS.len();
                    state.selected_mission = if right {
                        (state.selected_mission + 1) % len
                    } else {
                        (state.selected_mission + len - 1) % len
                    };
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if state.selected == 2 && (left || right) {
                    let len = bro_defs::BROS.len();
                    state.selected_bro = if right {
                        (state.selected_bro + 1) % len
                    } else {
                        (state.selected_bro + len - 1) % len
                    };
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if state.selected == 3 && (left || right) {
                    if let Some(gs) = refs.settings.as_deref_mut() {
                        gs.mode = if right {
                            gs.mode.next()
                        } else {
                            gs.mode.prev()
                        };
                    }
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if state.selected == 4 && (left || right) {
                    if let Some(gs) = refs.settings.as_deref_mut() {
                        gs.adjust_volume(if right { 10 } else { -10 });
                    }
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
                if confirm {
                    emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                    match state.selected {
                        0 => {
                            refs.choose_bro(state.selected_bro);
                            *screen = GameScreen::Map;
                        }
                        1..=4 => {
                            refs.choose_bro(state.selected_bro);
                            if let Some(journey) = refs.journey.as_deref_mut() {
                                journey.is_on = false;
                            }
                            if let Some(camp) = refs.campaign.as_deref_mut() {
                                camp.index = state.selected_mission % CAMPAIGN_MISSIONS.len();
                            }
                            state.keep_bro_on_restart = true;
                            if let Some(f) = refs.fail.as_deref_mut() {
                                f.restart = true;
                            }
                            if let Some(flight) = refs.flight.as_deref_mut() {
                                flight.is_due = true;
                            }
                            *screen = GameScreen::Playing;
                        }
                        5 => {
                            state.prev_selected = state.selected;
                            state.controls_open = true;
                            state.rebinding = None;
                            state.selected = 0;
                        }
                        6 => {
                            if state.asks_to_reset {
                                refs.reset_progress(&mut state);
                            }
                            state.asks_to_reset = !state.asks_to_reset;
                        }
                        _ => {
                            exit.write(AppExit::Success);
                        }
                    }
                }
            }
            GameScreen::Paused => {
                if esc {
                    *screen = GameScreen::Playing;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else {
                    let items = if refs.is_from_map() { 6 } else { 5 };
                    if up {
                        state.selected = (state.selected + items - 1) % items;
                        emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                    } else if down {
                        state.selected = (state.selected + 1) % items;
                        emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                    }
                    if state.selected == 1 && (left || right) {
                        if let Some(gs) = refs.settings.as_deref_mut() {
                            gs.adjust_volume(if right { 10 } else { -10 });
                        }
                        emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                    }
                    if confirm {
                        emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                        match state.selected {
                            0 | 1 => *screen = GameScreen::Playing,
                            2 => {
                                state.prev_selected = state.selected;
                                state.controls_open = true;
                                state.rebinding = None;
                                state.selected = 0;
                            }
                            3 => {
                                state.keep_bro_on_restart = true;
                                if let Some(f) = refs.fail.as_deref_mut() {
                                    f.restart = true;
                                }
                                *screen = GameScreen::Playing;
                            }
                            4 if refs.is_from_map() => {
                                state.selected = 0;
                                state.keep_bro_on_restart = true;
                                *screen = GameScreen::Map;
                            }
                            _ => {
                                state.selected = 0;
                                state.keep_bro_on_restart = true;
                                if let Some(f) = refs.fail.as_deref_mut() {
                                    f.restart = true;
                                }
                                *screen = GameScreen::MainMenu;
                            }
                        }
                    }
                }
            }
        }
    }

    if *screen == GameScreen::MainMenu
        && !state.controls_open
        && state.selected == 2
        && *last_selected != 2
    {
        emit_sfx(&mut refs.sfx, Sfx::AnnouncerChooseBro);
    }
    *last_selected = state.selected;

    let cur_settings = refs.settings.as_deref().copied().unwrap_or_default();

    // 2) Spawn / despawn overlay entities when GameScreen or submenu changes.
    let want = match (*screen, state.controls_open) {
        (GameScreen::Playing | GameScreen::Flight | GameScreen::Map, _) => None,
        (sc, true) => Some(SpawnedMenu::Controls(sc)),
        (GameScreen::MainMenu, false) => Some(SpawnedMenu::Main),
        (GameScreen::Paused, false) => Some(SpawnedMenu::Paused),
    };
    if state.spawned_for != want {
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        state.spawned_for = want;
        if let (Some(target), Some(assets), Ok(cam)) = (want, assets.as_deref(), cam_q.single()) {
            match target {
                SpawnedMenu::Main => spawn_main_menu_ui(
                    &mut commands,
                    cam,
                    assets,
                    &state,
                    cur_settings,
                    refs.progress.as_deref(),
                ),
                SpawnedMenu::Paused => spawn_pause_menu_ui(
                    &mut commands,
                    cam,
                    assets,
                    &state,
                    cur_settings,
                    refs.is_from_map(),
                ),
                SpawnedMenu::Controls(sc) => spawn_controls_menu_ui(
                    &mut commands,
                    cam,
                    assets,
                    &state,
                    cur_settings,
                    sc == GameScreen::MainMenu,
                ),
            }
        }
        return;
    }

    // 3) Animate waving flag shadow, pulsing logo, and live selection highlight.
    let Some(active_menu) = want else {
        return;
    };
    let scroll = (state.anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    let logo_scale = 1.0 + (state.anim_time * 3.0).sin() * 0.025;
    let bro_name = bro_defs::BROS[state.selected_bro % bro_defs::BROS.len()]
        .name
        .to_uppercase();

    for (vis, mut tf, text, color) in &mut visuals {
        match *vis {
            MenuVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            MenuVisual::Logo => {
                tf.scale = Vec3::splat(logo_scale);
            }
            MenuVisual::Item(idx) => {
                let is_sel = idx == state.selected;
                let is_rebinding =
                    matches!(active_menu, SpawnedMenu::Controls(_)) && state.rebinding == Some(idx);
                let base = match (active_menu, idx) {
                    (SpawnedMenu::Controls(_), i) => {
                        control_row_label(i, cur_settings, state.rebinding)
                    }
                    (SpawnedMenu::Main, 0) => "PLAY CAMPAIGN".to_string(),
                    (SpawnedMenu::Main, 1) => {
                        mission_label(state.selected_mission, refs.progress.as_deref())
                    }
                    (SpawnedMenu::Main, 2) => format!("BRO: < {bro_name} >"),
                    (SpawnedMenu::Main, 3) => format!("MODE: < {} >", cur_settings.mode.label()),
                    (SpawnedMenu::Main, 4) => {
                        format!("VOLUME: < {}% >", cur_settings.volume_pct)
                    }
                    (SpawnedMenu::Main, 5) => "CONTROLS".to_string(),
                    (SpawnedMenu::Main, 6) => reset_label(&state),
                    (SpawnedMenu::Main, _) => "QUIT".to_string(),
                    (SpawnedMenu::Paused, 0) => "RESUME".to_string(),
                    (SpawnedMenu::Paused, 1) => {
                        format!("VOLUME: < {}% >", cur_settings.volume_pct)
                    }
                    (SpawnedMenu::Paused, 2) => "CONTROLS".to_string(),
                    (SpawnedMenu::Paused, 3) => "RESTART MISSION".to_string(),
                    (SpawnedMenu::Paused, 4) if refs.is_from_map() => "RETURN TO MAP".to_string(),
                    (SpawnedMenu::Paused, _) => "MAIN MENU".to_string(),
                };
                if let Some(mut t) = text {
                    t.0 = if is_sel {
                        format!(">  {base}  <")
                    } else {
                        base
                    };
                }
                if let Some(mut c) = color {
                    c.0 = if is_rebinding {
                        Color::srgb(0.32, 0.92, 1.0)
                    } else if is_sel {
                        Color::srgb(1.0, 0.88, 0.22)
                    } else {
                        Color::srgb(0.92, 0.94, 0.98)
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::Territory;

    #[test]
    fn mission_stats_formats_time_kills_and_rescues() {
        let s = MissionStats {
            elapsed: 74.5,
            kills: 11,
            satan_killed: false,
            rescues: 2,
        };
        assert_eq!(
            s.format_summary(),
            "TIME 01:14.5   |   KILLS 11   |   BROS RESCUED 2"
        );
    }

    #[test]
    fn menu_selects_bro_starts_play_and_esc_toggles_pause() {
        let mut app = App::new();
        app.add_message::<AppExit>();
        app.add_message::<Sfx>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(GameScreen::MainMenu);
        app.insert_resource(MenuState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(Flight::default());
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        app.add_systems(Update, update_menu_and_pause);

        // Move down twice to BRO selector, press Right twice -> bro 2 (Broracus).
        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ArrowDown);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
        assert_eq!(app.world().resource::<MenuState>().selected, 2);

        for _ in 0..2 {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ArrowRight);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
        assert_eq!(app.world().resource::<MenuState>().selected_bro, 2);

        // Press Enter -> launches Playing as bro 2!
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
        assert_eq!(
            app.world().resource::<ActiveBroDef>().0.id,
            bro_defs::BROS[2].id
        );
        assert!(app.world().resource::<Flight>().is_due);

        // Press Esc -> Paused; press Esc again -> Playing!
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
    }

    #[test]
    fn menu_adjusts_game_mode_and_volume_in_main_and_pause() {
        let mut app = App::new();
        app.add_message::<AppExit>();
        app.add_message::<Sfx>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(GameScreen::MainMenu);
        app.insert_resource(MenuState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(GameSettings::default());
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        app.add_systems(Update, update_menu_and_pause);

        let press = |app: &mut App, key: KeyCode| {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        };

        // Row 3 = MODE: Normal -> Hard -> Ironbro
        for _ in 0..3 {
            press(&mut app, KeyCode::ArrowDown);
        }
        assert_eq!(app.world().resource::<MenuState>().selected, 3);
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(
            app.world().resource::<GameSettings>().mode,
            crate::save::GameMode::Hard
        );
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(
            app.world().resource::<GameSettings>().mode,
            crate::save::GameMode::Ironbro
        );

        // Row 4 = VOLUME: 100% -> 80%
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.world().resource::<MenuState>().selected, 4);
        press(&mut app, KeyCode::ArrowLeft);
        press(&mut app, KeyCode::ArrowLeft);
        assert_eq!(app.world().resource::<GameSettings>().volume_pct, 80);

        // Enter Playing, then Pause -> Row 1 = VOLUME -> 70%
        press(&mut app, KeyCode::Enter);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
        press(&mut app, KeyCode::Escape);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.world().resource::<MenuState>().selected, 1);
        press(&mut app, KeyCode::ArrowLeft);
        assert_eq!(app.world().resource::<GameSettings>().volume_pct, 70);

        // Pause -> Row 2 = CONTROLS -> open, rebind FIRE (row 5) to KeyF, then reset & back!
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.world().resource::<MenuState>().selected, 2);
        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<MenuState>().controls_open);
        for _ in 0..5 {
            press(&mut app, KeyCode::ArrowDown);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(app.world().resource::<MenuState>().rebinding, Some(5));
        press(&mut app, KeyCode::KeyF);
        assert_eq!(app.world().resource::<MenuState>().rebinding, None);
        assert_eq!(
            app.world().resource::<GameSettings>().keys.fire,
            KeyCode::KeyF
        );
        // Move to RESET DEFAULTS (row 9) and confirm.
        for _ in 0..4 {
            press(&mut app, KeyCode::ArrowDown);
        }
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            app.world().resource::<GameSettings>().keys.fire,
            KeyCode::KeyZ
        );
        // Press Esc -> closes CONTROLS back to Paused menu.
        press(&mut app, KeyCode::Escape);
        assert!(!app.world().resource::<MenuState>().controls_open);
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);
    }
    /// The main menu after some play: mission 3 and Brodell are chosen.
    fn played() -> App {
        let mut app = App::new();
        app.add_message::<AppExit>();
        app.add_message::<Sfx>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.insert_resource(GameScreen::MainMenu);
        app.insert_resource(MenuState {
            selected_bro: 3,
            selected_mission: 2,
            ..default()
        });
        app.insert_resource(MissionFail::default());
        app.insert_resource(BroUnlocks::from_save(9, vec![0, 3, 5], vec![7], 3));
        app.insert_resource(CampaignProgress {
            completed_missions: vec![0, 1],
            truck: crate::save::TruckBlood {
                amount: 2,
                last_mission: Some(1),
            },
            dirty: false,
        });
        app.insert_resource(SeenIntros([true; 48]));
        app.insert_resource(GameSettings {
            volume_pct: 40,
            ..default()
        });
        app.add_systems(Update, update_menu_and_pause);
        app
    }

    fn press(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
    }

    /// Freed bros, unlocked bros, completed missions, and the volume.
    fn kept(app: &App) -> (u32, usize, usize, u8) {
        let unlocks = app.world().resource::<BroUnlocks>();
        let progress = app.world().resource::<CampaignProgress>();
        let settings = app.world().resource::<GameSettings>();
        (
            unlocks.freed_bros,
            unlocks.unlocked.len(),
            progress.completed_missions.len(),
            settings.volume_pct,
        )
    }

    #[test]
    fn the_second_press_resets_the_progress_but_not_the_settings() {
        let mut app = played();
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::Enter);
        assert_eq!(kept(&app), (9, 3, 2, 40), "it does not ask");

        press(&mut app, KeyCode::Enter);
        assert_eq!(kept(&app), (0, 1, 0, 40));
        assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);
        assert!(app.world().resource::<CampaignProgress>().dirty);
        let state = app.world().resource::<MenuState>();
        assert_eq!((state.selected_bro, state.selected_mission), (0, 0));
        // Rambro, who starts, has no card on his rescue.
        let seen = &app.world().resource::<SeenIntros>().0;
        assert_eq!(seen.iter().filter(|seen| **seen).count(), 1);
        assert!(seen[0] && app.should_exit().is_none());
    }

    #[test]
    fn another_item_calls_the_reset_off() {
        let mut app = played();
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        assert_eq!(kept(&app), (9, 3, 2, 40));
    }

    /// Only the way from the map of the world leads through the air.
    #[test]
    fn a_mission_begins_again_without_a_flight() {
        let mut app = played();
        app.insert_resource(Flight::default());
        app.insert_resource(GameScreen::Paused);
        for _ in 0..3 {
            press(&mut app, KeyCode::ArrowDown);
        }
        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<MissionFail>().restart);
        assert!(!app.world().resource::<Flight>().is_due);
    }
    fn on_the_map(is_on: bool) -> Journey {
        Journey {
            is_on,
            freed: Some(Territory::Vietnam),
            seen: None,
        }
    }

    #[test]
    fn the_campaign_begins_on_the_map() {
        let mut app = played();
        app.insert_resource(Flight::default());
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        press(&mut app, KeyCode::Enter);
        let world = app.world();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Map);
        assert_eq!(world.resource::<ActiveBroDef>().0.id, bro_defs::BROS[3].id);
        // The mission starts after the landing.
        assert!(!world.resource::<MissionFail>().restart);
        assert!(!world.resource::<Flight>().is_due);
    }

    #[test]
    fn a_mission_from_the_menu_does_not_lead_to_the_map() {
        let mut app = played();
        app.insert_resource(CampaignState::default());
        app.insert_resource(on_the_map(true));
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::Enter);
        let world = app.world();
        assert_eq!(*world.resource::<GameScreen>(), GameScreen::Playing);
        assert!(world.resource::<MissionFail>().restart);
        assert_eq!(world.resource::<CampaignState>().index, 2);
        assert!(!world.resource::<Journey>().is_on);
    }

    #[test]
    fn the_reset_forgets_the_way_over_the_map() {
        let mut app = played();
        app.insert_resource(on_the_map(true));
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::ArrowUp);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Enter);
        assert_eq!(*app.world().resource::<Journey>(), Journey::default());
    }

    /// `returnToWorldMap`.
    #[test]
    fn the_pause_leads_to_the_map_only_from_its_missions() {
        let choose = |is_on: bool, steps_up: usize| {
            let mut app = played();
            app.insert_resource(on_the_map(is_on));
            app.insert_resource(GameScreen::Paused);
            for _ in 0..steps_up {
                press(&mut app, KeyCode::ArrowUp);
            }
            press(&mut app, KeyCode::Enter);
            let is_restarted = app.world().resource::<MissionFail>().restart;
            (*app.world().resource::<GameScreen>(), is_restarted)
        };
        assert_eq!(choose(true, 1), (GameScreen::MainMenu, true));
        assert_eq!(choose(true, 2), (GameScreen::Map, false));
        assert_eq!(choose(true, 3), (GameScreen::Playing, true));
        assert_eq!(choose(false, 1), (GameScreen::MainMenu, true));
        assert_eq!(choose(false, 2), (GameScreen::Playing, true));
    }
}
