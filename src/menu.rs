//! Main Menu, Pause Menu (`Esc`), and Mission Statistics (`MissionStats`).
//!
//! - On a normal launch (`make run`), the game opens on [`GameScreen::MainMenu`]
//!   with the waving US flag backdrop (`flagUSSprite` + scrolling `flagShadows`),
//!   the official animated **BROFORCE** logo (`MenuLogoAnimation`), looping
//!   `music_menu.wav`, and keyboard/gamepad navigation (`PLAY CAMPAIGN`,
//!   `SELECT BRO` cycling all 48 bros, `QUIT`).
//! - During gameplay, `Esc` (or Gamepad `Start`) opens [`GameScreen::Paused`]
//!   (`RESUME`, `RESTART MISSION`, `MAIN MENU`) freezing all simulation systems.
//! - Headless tests and offscreen capture runs (`BF_SCREENSHOT`, `BF_BRO`, etc.)
//!   default straight to [`GameScreen::Playing`] unless `BF_MENU=1` or `BF_PAUSE=1`.

use std::path::Path;

use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::{bro_defs, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::{CAMPAIGN_MISSIONS, CampaignState};
use crate::parallax::ParallaxCamera;
use crate::player::{ActiveBroDef, PendingBroSwitch};

const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;
const SHADOW_TILE_W: f32 = 512.0;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameScreen {
    MainMenu,
    #[default]
    Playing,
    Paused,
}

/// Returns the startup screen: `MainMenu` for normal interactive launches,
/// `Playing` when automation/capture env vars are set (unless `BF_MENU=1`/`BF_PAUSE=1`).
pub fn initial_game_screen() -> GameScreen {
    if std::env::var_os("BF_MENU").is_some() {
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
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct MissionStats {
    pub elapsed: f32,
    pub kills: u32,
    pub rescues: u32,
}

impl MissionStats {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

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

pub fn tick_mission_stats(
    time: Res<Time>,
    mut stats: ResMut<MissionStats>,
    mut sfx: MessageReader<Sfx>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<MissionFail>>,
    extraction: Option<Res<ExtractionState>>,
) {
    for &ev in sfx.read() {
        match ev {
            Sfx::MookDeath | Sfx::SatanDeath => stats.kills += 1,
            Sfx::Rescue => stats.rescues += 1,
            _ => {}
        }
    }
    if cutscene.is_some_and(|c| c.active)
        || fail.is_some_and(|f| f.active)
        || extraction.is_some_and(|e| e.is_boarded())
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

#[derive(Resource, Debug)]
pub struct MenuState {
    pub selected: usize,
    pub selected_bro: usize,
    pub selected_mission: usize,
    pub spawned_for: Option<GameScreen>,
    pub anim_time: f32,
    pub keep_bro_on_restart: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            selected: 0,
            selected_bro: 0,
            selected_mission: 0,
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

fn spawn_menu_item(
    parent: &mut ChildSpawnerCommands,
    idx: usize,
    label: String,
    y: f32,
    selected: bool,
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
        Transform::from_xyz(0.0, y, 710.0).with_scale(Vec3::splat(0.62)),
        MenuOverlay,
        MenuVisual::Item(idx),
    ));
}

fn spawn_main_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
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
                custom_size: Some(Vec2::new(224.0, 116.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 48.0, 705.0),
            MenuOverlay,
            MenuVisual::Logo,
        ));
        // Dark arcade menu box behind options.
        let mission_name =
            CAMPAIGN_MISSIONS[state.selected_mission % CAMPAIGN_MISSIONS.len()].display_name;
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.0, 0.02, 0.08, 0.78),
                custom_size: Some(Vec2::new(286.0, 100.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -48.0, 706.0),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "PLAY CAMPAIGN".into(), -15.0, state.selected == 0);
        spawn_menu_item(
            p,
            1,
            format!("MISSION: < {mission_name} >"),
            -37.0,
            state.selected == 1,
        );
        spawn_menu_item(
            p,
            2,
            format!("BRO: < {bro_name} >"),
            -59.0,
            state.selected == 2,
        );
        spawn_menu_item(p, 3, "QUIT".into(), -81.0, state.selected == 3);

        p.spawn((
            Text2d::new("ARROWS / WASD: SELECT   |   ENTER / Z / SPACE: CONFIRM"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.82, 0.92)),
            Transform::from_xyz(0.0, -106.0, 710.0).with_scale(Vec3::splat(0.42)),
            MenuOverlay,
        ));
    });
}

fn spawn_pause_menu_ui(
    commands: &mut Commands,
    cam: Entity,
    assets: &MenuAssets,
    state: &MenuState,
) {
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
                custom_size: Some(Vec2::new(220.0, 126.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -4.0, 704.0),
            MenuOverlay,
        ));
        p.spawn((
            Text2d::new("PAUSED"),
            TextFont {
                font_size: FontSize::Px(32.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 38.0, 710.0).with_scale(Vec3::splat(0.68)),
            MenuOverlay,
        ));
        spawn_menu_item(p, 0, "RESUME".into(), 2.0, state.selected == 0);
        spawn_menu_item(p, 1, "RESTART MISSION".into(), -24.0, state.selected == 1);
        spawn_menu_item(p, 2, "MAIN MENU".into(), -50.0, state.selected == 2);
    });
}

#[derive(SystemParam)]
pub struct MenuGameRefs<'w> {
    cutscene: Option<Res<'w, CutsceneState>>,
    fail: Option<ResMut<'w, MissionFail>>,
    extraction: Option<Res<'w, ExtractionState>>,
    active_bro: Option<ResMut<'w, ActiveBroDef>>,
    pending_bro: Option<ResMut<'w, PendingBroSwitch>>,
    campaign: Option<ResMut<'w, CampaignState>>,
    sfx: Option<ResMut<'w, Messages<Sfx>>>,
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
    match *screen {
        GameScreen::Playing => {
            let blocked = refs.cutscene.as_deref().is_some_and(|c| c.active)
                || refs.fail.as_deref().is_some_and(|f| f.active)
                || refs.extraction.as_deref().is_some_and(|e| e.is_boarded());
            if esc && !blocked {
                *screen = GameScreen::Paused;
                state.selected = 0;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            }
        }
        GameScreen::MainMenu => {
            if up {
                state.selected = (state.selected + 3) % 4;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            } else if down {
                state.selected = (state.selected + 1) % 4;
                emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
            }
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
            }
            if confirm {
                emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                match state.selected {
                    0..=2 => {
                        let chosen = bro_defs::BROS[state.selected_bro % bro_defs::BROS.len()];
                        if let Some(ab) = refs.active_bro.as_deref_mut() {
                            ab.0 = chosen;
                        }
                        if let Some(pb) = refs.pending_bro.as_deref_mut() {
                            pb.0 = Some(chosen);
                            pb.1 = false;
                        }
                        if let Some(camp) = refs.campaign.as_deref_mut() {
                            camp.index = state.selected_mission % CAMPAIGN_MISSIONS.len();
                        }
                        state.keep_bro_on_restart = true;
                        if let Some(f) = refs.fail.as_deref_mut() {
                            f.restart = true;
                        }
                        *screen = GameScreen::Playing;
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
                if up {
                    state.selected = (state.selected + 2) % 3;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if down {
                    state.selected = (state.selected + 1) % 3;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
                if confirm {
                    emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                    match state.selected {
                        0 => *screen = GameScreen::Playing,
                        1 => {
                            state.keep_bro_on_restart = true;
                            if let Some(f) = refs.fail.as_deref_mut() {
                                f.restart = true;
                            }
                            *screen = GameScreen::Playing;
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

    if *screen == GameScreen::MainMenu && state.selected == 2 && *last_selected != 2 {
        emit_sfx(&mut refs.sfx, Sfx::AnnouncerChooseBro);
    }
    *last_selected = state.selected;

    // 2) Spawn / despawn overlay entities when GameScreen changes.
    let want = (*screen != GameScreen::Playing).then_some(*screen);
    if state.spawned_for != want {
        for e in &overlays {
            commands.entity(e).try_despawn();
        }
        state.spawned_for = want;
        if let (Some(target), Some(assets), Ok(cam)) = (want, assets.as_deref(), cam_q.single()) {
            match target {
                GameScreen::MainMenu => spawn_main_menu_ui(&mut commands, cam, assets, &state),
                GameScreen::Paused => spawn_pause_menu_ui(&mut commands, cam, assets, &state),
                GameScreen::Playing => {}
            }
        }
        return;
    }

    // 3) Animate waving flag shadow, pulsing logo, and live selection highlight.
    if want.is_none() {
        return;
    }
    let scroll = (state.anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    let logo_scale = 1.0 + (state.anim_time * 3.0).sin() * 0.025;
    let bro_name = bro_defs::BROS[state.selected_bro % bro_defs::BROS.len()]
        .name
        .to_uppercase();

    let mission_name =
        CAMPAIGN_MISSIONS[state.selected_mission % CAMPAIGN_MISSIONS.len()].display_name;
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
                let base = match (*screen, idx) {
                    (GameScreen::MainMenu, 0) => "PLAY CAMPAIGN".to_string(),
                    (GameScreen::MainMenu, 1) => format!("MISSION: < {mission_name} >"),
                    (GameScreen::MainMenu, 2) => format!("BRO: < {bro_name} >"),
                    (GameScreen::MainMenu, _) => "QUIT".to_string(),
                    (GameScreen::Paused, 0) => "RESUME".to_string(),
                    (GameScreen::Paused, 1) => "RESTART MISSION".to_string(),
                    _ => "MAIN MENU".to_string(),
                };
                if let Some(mut t) = text {
                    t.0 = if is_sel {
                        format!(">  {base}  <")
                    } else {
                        base
                    };
                }
                if let Some(mut c) = color {
                    c.0 = if is_sel {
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

    #[test]
    fn mission_stats_formats_time_kills_and_rescues() {
        let s = MissionStats {
            elapsed: 74.5,
            kills: 11,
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
}
