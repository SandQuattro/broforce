//! Menu navigation, key rebinding, campaign progress reset, and live overlay animation.

use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::{CutsceneState, SeenIntros};
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::parallax::ParallaxCamera;
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch};
use crate::save::{
    CampaignProgress, ControlAction, GameSettings, KeyBindings, first_bindable_just_pressed,
};
use crate::world_map::progress::Journey;

use super::ui::{
    control_row_label, reset_label, spawn_controls_menu_ui, spawn_main_menu_ui, spawn_pause_menu_ui,
};
use super::{
    GameScreen, JoinLobbyState, MAIN_MENU_ITEMS, MenuAssets, MenuOverlay, MenuState, MenuVisual,
    SHADOW_TILE_W, SpawnedMenu,
};

#[derive(SystemParam)]
pub struct MenuGameRefs<'w> {
    cutscene: Option<Res<'w, CutsceneState>>,
    fail: Option<ResMut<'w, MissionFail>>,
    extraction: Option<Res<'w, ExtractionState>>,
    active_bro: Option<ResMut<'w, ActiveBroDef>>,
    pending_bro: Option<ResMut<'w, PendingBroSwitch>>,
    unlocks: Option<ResMut<'w, BroUnlocks>>,
    settings: Option<ResMut<'w, GameSettings>>,
    progress: Option<ResMut<'w, CampaignProgress>>,
    seen_intros: Option<ResMut<'w, SeenIntros>>,
    journey: Option<ResMut<'w, Journey>>,
    campaign: Option<ResMut<'w, crate::level::CampaignState>>,
    campaign_kind: Option<ResMut<'w, crate::level::CampaignKind>>,
    lobby: Option<ResMut<'w, JoinLobbyState>>,
    versus: Option<ResMut<'w, crate::versus::VersusState>>,
    extra: Option<ResMut<'w, crate::extra_modes::ExtraModeState>>,
    editor: Option<ResMut<'w, crate::editor::EditorState>>,
    net: Option<ResMut<'w, crate::net::NetSession>>,
    sfx: Option<ResMut<'w, Messages<Sfx>>>,
}

impl MenuGameRefs<'_> {
    /// The campaign begins anew. The mode, the volume and the keys stay.
    fn reset_progress(&mut self, state: &mut MenuState) {
        if let Some(ab) = self.active_bro.as_deref_mut() {
            ab.0 = bro_defs::BROS[0];
        }
        if let Some(pb) = self.pending_bro.as_deref_mut() {
            pb.0 = None;
            pb.1 = false;
        }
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
        state.selected_mission = 0;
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
    let alt_held = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let confirm = (!alt_held && keys.just_pressed(KeyCode::Enter))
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
            GameScreen::Online
            | GameScreen::ExtraModes
            | GameScreen::CustomCampaigns
            | GameScreen::Editor
            | GameScreen::Join
            | GameScreen::HeroSelect
            | GameScreen::Flight
            | GameScreen::Map
            | GameScreen::Credits => {}
            GameScreen::Playing => {
                let blocked = refs.cutscene.as_deref().is_some_and(|c| c.active)
                    || refs.fail.as_deref().is_some_and(|f| f.active)
                    || refs.extraction.as_deref().is_some_and(|e| e.is_over())
                    || refs.net.as_deref().is_some_and(|n| n.chat.typing);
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
                    state.selected = (state.selected + MAIN_MENU_ITEMS - 1) % MAIN_MENU_ITEMS;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if down {
                    state.selected = (state.selected + 1) % MAIN_MENU_ITEMS;
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
                state.asks_to_reset &= state.selected == 10;
                if state.selected == 7 && (left || right) {
                    if let Some(gs) = refs.settings.as_deref_mut() {
                        gs.mode = if right {
                            gs.mode.next()
                        } else {
                            gs.mode.prev()
                        };
                    }
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                } else if state.selected == 8 && (left || right) {
                    if let Some(gs) = refs.settings.as_deref_mut() {
                        gs.adjust_volume(if right { 10 } else { -10 });
                    }
                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                }
                if confirm {
                    match state.selected {
                        0 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(v) = refs.versus.as_deref_mut() {
                                v.stop();
                            }
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                *ck = crate::level::CampaignKind::WorldMap;
                            }
                            if let Some(u) = refs.unlocks.as_deref_mut() {
                                u.reset_ironbro();
                            }
                            if let Some(lobby) = refs.lobby.as_deref_mut() {
                                lobby.reset();
                            }
                            *screen = GameScreen::Join;
                        }
                        1 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(v) = refs.versus.as_deref_mut() {
                                v.stop();
                            }
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                *ck = crate::level::CampaignKind::Arcade;
                            }
                            let resume = refs.progress.as_deref().map_or(0, |p| {
                                p.arcade_level
                                    .min(crate::level::ARCADE_LEVEL_COUNT.saturating_sub(1))
                            });
                            if let Some(c) = refs.campaign.as_deref_mut() {
                                c.index = resume;
                            }
                            if let Some(j) = refs.journey.as_deref_mut() {
                                *j = Journey::default();
                            }
                            if let Some(u) = refs.unlocks.as_deref_mut() {
                                u.reset_ironbro();
                            }
                            if let Some(lobby) = refs.lobby.as_deref_mut() {
                                lobby.reset();
                            }
                            *screen = GameScreen::Join;
                        }
                        2 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(v) = refs.versus.as_deref_mut() {
                                v.stop();
                            }
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                *ck = crate::level::CampaignKind::BossRush;
                            }
                            if let Some(c) = refs.campaign.as_deref_mut() {
                                c.index = 0;
                            }
                            if let Some(j) = refs.journey.as_deref_mut() {
                                *j = Journey::default();
                            }
                            if let Some(u) = refs.unlocks.as_deref_mut() {
                                u.reset_ironbro();
                            }
                            if let Some(lobby) = refs.lobby.as_deref_mut() {
                                lobby.reset();
                            }
                            *screen = GameScreen::Join;
                        }
                        3 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                *ck = crate::level::CampaignKind::WorldMap;
                            }
                            if let Some(v) = refs.versus.as_deref_mut() {
                                v.start_session(0);
                            }
                            if let Some(lobby) = refs.lobby.as_deref_mut() {
                                lobby.reset();
                            }
                            *screen = GameScreen::Join;
                        }
                        4 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                *ck = crate::level::CampaignKind::WorldMap;
                            }
                            if let Some(v) = refs.versus.as_deref_mut() {
                                v.start_race_session(0);
                            }
                            if let Some(lobby) = refs.lobby.as_deref_mut() {
                                lobby.reset();
                            }
                            *screen = GameScreen::Join;
                        }
                        5 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.stop();
                            }
                            if let Some(ed) = refs.editor.as_deref_mut() {
                                ed.stop_custom_play();
                            }
                            if let Some(n) = refs.net.as_deref_mut() {
                                n.view = crate::net::OnlineView::Root;
                                n.selected = 0;
                                n.status_msg.clear();
                            }
                            *screen = GameScreen::Online;
                        }
                        6 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if let Some(ex) = refs.extra.as_deref_mut() {
                                ex.menu_selected = 0;
                            }
                            *screen = GameScreen::ExtraModes;
                        }
                        7 => {
                            if let Some(gs) = refs.settings.as_deref_mut() {
                                gs.mode = gs.mode.next();
                            }
                            emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                        }
                        8 => {}
                        9 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            state.prev_selected = state.selected;
                            state.controls_open = true;
                            state.rebinding = None;
                            state.selected = 0;
                        }
                        10 => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
                            if state.asks_to_reset {
                                refs.reset_progress(&mut state);
                            }
                            state.asks_to_reset = !state.asks_to_reset;
                        }
                        _ => {
                            emit_sfx(&mut refs.sfx, Sfx::TargetLock);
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
                                if refs.net.as_deref().is_some_and(|n| n.is_client()) {
                                    // Online Clients cannot locally restart the Host's level.
                                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                                } else {
                                    state.keep_bro_on_restart = true;
                                    if let Some(f) = refs.fail.as_deref_mut() {
                                        f.restart = true;
                                    }
                                    *screen = GameScreen::Playing;
                                }
                            }
                            4 if refs.is_from_map() => {
                                if refs.net.as_deref().is_some_and(|n| n.is_client()) {
                                    emit_sfx(&mut refs.sfx, Sfx::TargetBeep);
                                } else {
                                    state.selected = 0;
                                    state.keep_bro_on_restart = true;
                                    *screen = GameScreen::Map;
                                }
                            }
                            _ => {
                                state.selected = 0;
                                state.keep_bro_on_restart = true;
                                if let Some(v) = refs.versus.as_deref_mut() {
                                    v.stop();
                                }
                                if let Some(ex) = refs.extra.as_deref_mut() {
                                    ex.stop();
                                }
                                if let Some(ed) = refs.editor.as_deref_mut() {
                                    ed.stop_custom_play();
                                }
                                if let Some(n) = refs.net.as_deref_mut() {
                                    n.stop();
                                }
                                if let Some(ck) = refs.campaign_kind.as_deref_mut() {
                                    *ck = crate::level::CampaignKind::WorldMap;
                                }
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

    let cur_settings = refs.settings.as_deref().copied().unwrap_or_default();

    // 2) Spawn / despawn overlay entities when GameScreen or submenu changes.
    let want = match (*screen, state.controls_open) {
        (
            GameScreen::Online
            | GameScreen::ExtraModes
            | GameScreen::CustomCampaigns
            | GameScreen::Editor
            | GameScreen::Join
            | GameScreen::HeroSelect
            | GameScreen::Playing
            | GameScreen::Flight
            | GameScreen::Map
            | GameScreen::Credits,
            _,
        ) => None,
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
                SpawnedMenu::Main => {
                    spawn_main_menu_ui(&mut commands, cam, assets, &state, cur_settings);
                }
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
                        let lvl = refs.progress.as_deref().map_or(0, |p| p.arcade_level);
                        if lvl > 0 && lvl < crate::level::ARCADE_LEVEL_COUNT {
                            format!(
                                "ARCADE MODE ({}/{})",
                                lvl + 1,
                                crate::level::ARCADE_LEVEL_COUNT
                            )
                        } else {
                            "ARCADE MODE".to_string()
                        }
                    }
                    (SpawnedMenu::Main, 2) => "BOSS RUSH".to_string(),
                    (SpawnedMenu::Main, 3) => "VERSUS (DEATHMATCH)".to_string(),
                    (SpawnedMenu::Main, 4) => "VERSUS (RACE)".to_string(),
                    (SpawnedMenu::Main, 5) => "ONLINE MULTIPLAYER".to_string(),
                    (SpawnedMenu::Main, 6) => "EXTRA MODES".to_string(),
                    (SpawnedMenu::Main, 7) => format!("MODE: < {} >", cur_settings.mode.label()),
                    (SpawnedMenu::Main, 8) => {
                        format!("VOLUME: < {}% >", cur_settings.volume_pct)
                    }
                    (SpawnedMenu::Main, 9) => "CONTROLS".to_string(),
                    (SpawnedMenu::Main, 10) => reset_label(&state),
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
