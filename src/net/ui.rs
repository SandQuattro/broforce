//! Online Multiplayer menu (`GameScreen::Online`) for LAN discovery, Direct-IP
//! connect, and Host room management, plus the fading in-game `ChatSystem` HUD.

use bevy::prelude::*;
use bevy::text::FontSize;
use platformer_core::coop::DEFAULT_COOP_COLORS;
use platformer_core::net::{
    DEFAULT_GAME_PORT, copy_to_clipboard, is_tailscale_addr, paste_from_clipboard,
};

use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopRoster, LocalInputSlots, MAX_LOCAL_PLAYERS};
use crate::flow::MissionFail;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::{GameScreen, MenuAssets};
use crate::parallax::ParallaxCamera;
use crate::versus::VersusState;

use super::mirror::Private;
use super::{NetSession, OnlineHostMode, OnlineView};

const SHADOW_TILE_W: f32 = 512.0;
const WORLD_W: f32 = 454.0;
const WORLD_H: f32 = 260.0;

#[derive(Component)]
pub struct OnlineOverlay;

#[derive(Component)]
pub(crate) enum OnlineVisual {
    FlagShadow(usize),
    Subtitle,
    Body,
    Status,
    Footer,
}

#[derive(Component)]
#[require(Private)]
pub struct NetChatHud;

#[derive(Component)]
pub(crate) enum ChatHudVisual {
    Badge,
    Lines,
    Input,
}

fn spawn_online_overlay(commands: &mut Commands, cam: Entity, assets: &MenuAssets) {
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Sprite {
                image: assets.flag.clone(),
                custom_size: Some(Vec2::new(WORLD_W * 1.12, WORLD_H * 1.12)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 700.0),
            OnlineOverlay,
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
                OnlineOverlay,
                OnlineVisual::FlagShadow(idx),
            ));
        }
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.02, 0.03, 0.08, 0.72),
                custom_size: Some(Vec2::new(WORLD_W + 120.0, WORLD_H + 120.0)),
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 702.0),
            OnlineOverlay,
        ));
        p.spawn((
            Sprite {
                image: assets.white.clone(),
                color: Color::srgba(0.01, 0.02, 0.07, 0.90),
                custom_size: Some(Vec2::new(360.0, 152.0)),
                ..default()
            },
            Transform::from_xyz(0.0, -8.0, 704.0),
            OnlineOverlay,
        ));
        p.spawn((
            Text2d::new("ONLINE MULTIPLAYER"),
            TextFont {
                font_size: FontSize::Px(30.0),
                ..default()
            },
            TextColor(Color::srgb(1.0, 0.88, 0.22)),
            Transform::from_xyz(0.0, 98.0, 706.0).with_scale(Vec3::splat(0.56)),
            OnlineOverlay,
        ));
        p.spawn((
            Text2d::new("LAN / DIRECT-IP UDP"),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgb(0.75, 0.86, 0.98)),
            Transform::from_xyz(0.0, 78.0, 706.2).with_scale(Vec3::splat(0.42)),
            OnlineOverlay,
            OnlineVisual::Subtitle,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::srgb(0.95, 0.96, 1.0)),
            Transform::from_xyz(0.0, 0.0, 707.0).with_scale(Vec3::splat(0.44)),
            OnlineOverlay,
            OnlineVisual::Body,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::srgb(0.42, 0.95, 0.56)),
            Transform::from_xyz(0.0, -72.0, 707.5).with_scale(Vec3::splat(0.40)),
            OnlineOverlay,
            OnlineVisual::Status,
        ));
        p.spawn((
            Text2d::new(""),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.76, 0.82, 0.92)),
            Transform::from_xyz(0.0, -112.0, 708.0).with_scale(Vec3::splat(0.36)),
            OnlineOverlay,
            OnlineVisual::Footer,
        ));
    });
}

fn sanitize_pasted_addr(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_' | '/'))
        .take(120)
        .collect()
}

fn read_addr_typing(keys: &ButtonInput<KeyCode>, buf: &mut String) -> Option<&'static str> {
    let mod_held = keys.any_pressed([
        KeyCode::SuperLeft,
        KeyCode::SuperRight,
        KeyCode::ControlLeft,
        KeyCode::ControlRight,
    ]);
    // On wasm32, browser DOM `paste` events can arrive asynchronously from KeyV
    // (or via Edit -> Paste), so drain any queued paste payload every frame.
    #[cfg(target_arch = "wasm32")]
    if let Some(pasted) = paste_from_clipboard() {
        let clean = sanitize_pasted_addr(&pasted);
        if !clean.is_empty() {
            *buf = clean;
            return Some("PASTED FROM CLIPBOARD");
        }
    }
    if mod_held && keys.just_pressed(KeyCode::KeyV) {
        if let Some(pasted) = paste_from_clipboard() {
            let clean = sanitize_pasted_addr(&pasted);
            if !clean.is_empty() {
                *buf = clean;
                return Some("PASTED FROM CLIPBOARD");
            }
        }
        return None;
    }
    if mod_held && keys.just_pressed(KeyCode::KeyU) {
        buf.clear();
        return Some("CLEARED");
    }
    if mod_held {
        return None;
    }
    if keys.just_pressed(KeyCode::Backspace) {
        buf.pop();
        return None;
    }
    if buf.len() >= 120 {
        return None;
    }
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let digits = [
        (KeyCode::Digit0, '0'),
        (KeyCode::Digit1, '1'),
        (KeyCode::Digit2, '2'),
        (KeyCode::Digit3, '3'),
        (KeyCode::Digit4, '4'),
        (KeyCode::Digit5, '5'),
        (KeyCode::Digit6, '6'),
        (KeyCode::Digit7, '7'),
        (KeyCode::Digit8, '8'),
        (KeyCode::Digit9, '9'),
    ];
    for (code, ch) in digits {
        if keys.just_pressed(code) {
            buf.push(ch);
        }
    }
    let letters = [
        (KeyCode::KeyA, 'a'),
        (KeyCode::KeyB, 'b'),
        (KeyCode::KeyC, 'c'),
        (KeyCode::KeyD, 'd'),
        (KeyCode::KeyE, 'e'),
        (KeyCode::KeyF, 'f'),
        (KeyCode::KeyG, 'g'),
        (KeyCode::KeyH, 'h'),
        (KeyCode::KeyI, 'i'),
        (KeyCode::KeyJ, 'j'),
        (KeyCode::KeyK, 'k'),
        (KeyCode::KeyL, 'l'),
        (KeyCode::KeyM, 'm'),
        (KeyCode::KeyN, 'n'),
        (KeyCode::KeyO, 'o'),
        (KeyCode::KeyP, 'p'),
        (KeyCode::KeyQ, 'q'),
        (KeyCode::KeyR, 'r'),
        (KeyCode::KeyS, 's'),
        (KeyCode::KeyT, 't'),
        (KeyCode::KeyU, 'u'),
        (KeyCode::KeyV, 'v'),
        (KeyCode::KeyW, 'w'),
        (KeyCode::KeyX, 'x'),
        (KeyCode::KeyY, 'y'),
        (KeyCode::KeyZ, 'z'),
    ];
    for (code, ch) in letters {
        if keys.just_pressed(code) {
            buf.push(if shift { ch.to_ascii_uppercase() } else { ch });
        }
    }
    if keys.just_pressed(KeyCode::Period) {
        buf.push('.');
    }
    if keys.just_pressed(KeyCode::Minus) {
        buf.push(if shift { '_' } else { '-' });
    }
    if keys.just_pressed(KeyCode::Semicolon) && shift {
        buf.push(':');
    }
    if keys.just_pressed(KeyCode::Slash) && !shift {
        buf.push('/');
    }
    None
}

fn read_chat_typing(keys: &ButtonInput<KeyCode>, buf: &mut String) {
    if keys.just_pressed(KeyCode::Backspace) {
        buf.pop();
        return;
    }
    if buf.len() >= 48 {
        return;
    }
    if keys.just_pressed(KeyCode::Space) {
        buf.push(' ');
    }
    let letters = [
        (KeyCode::KeyA, 'A'),
        (KeyCode::KeyB, 'B'),
        (KeyCode::KeyC, 'C'),
        (KeyCode::KeyD, 'D'),
        (KeyCode::KeyE, 'E'),
        (KeyCode::KeyF, 'F'),
        (KeyCode::KeyG, 'G'),
        (KeyCode::KeyH, 'H'),
        (KeyCode::KeyI, 'I'),
        (KeyCode::KeyJ, 'J'),
        (KeyCode::KeyK, 'K'),
        (KeyCode::KeyL, 'L'),
        (KeyCode::KeyM, 'M'),
        (KeyCode::KeyN, 'N'),
        (KeyCode::KeyO, 'O'),
        (KeyCode::KeyP, 'P'),
        (KeyCode::KeyQ, 'Q'),
        (KeyCode::KeyR, 'R'),
        (KeyCode::KeyS, 'S'),
        (KeyCode::KeyT, 'T'),
        (KeyCode::KeyU, 'U'),
        (KeyCode::KeyV, 'V'),
        (KeyCode::KeyW, 'W'),
        (KeyCode::KeyX, 'X'),
        (KeyCode::KeyY, 'Y'),
        (KeyCode::KeyZ, 'Z'),
        (KeyCode::Digit0, '0'),
        (KeyCode::Digit1, '1'),
        (KeyCode::Digit2, '2'),
        (KeyCode::Digit3, '3'),
        (KeyCode::Digit4, '4'),
        (KeyCode::Digit5, '5'),
        (KeyCode::Digit6, '6'),
        (KeyCode::Digit7, '7'),
        (KeyCode::Digit8, '8'),
        (KeyCode::Digit9, '9'),
        (KeyCode::Period, '.'),
        (KeyCode::Slash, '?'),
    ];
    for (code, ch) in letters {
        if keys.just_pressed(code) {
            buf.push(ch);
        }
    }
}

/// Interactive [`GameScreen::Online`] menu: Host LAN/IP, LAN Room Browser,
/// Direct-IP Connect, and live Host/Client lobby launch.
#[allow(clippy::too_many_arguments)]
pub fn update_online_menu(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<GameScreen>,
    mut net: ResMut<NetSession>,
    mut campaign: ResMut<CampaignState>,
    mut campaign_kind: ResMut<CampaignKind>,
    mut versus: ResMut<VersusState>,
    mut fail: ResMut<MissionFail>,
    mut roster: Option<ResMut<CoopRoster>>,
    mut input_slots: Option<ResMut<LocalInputSlots>>,
    assets: Option<Res<MenuAssets>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    overlays: Query<Entity, With<OnlineOverlay>>,
    mut visuals: Query<(&OnlineVisual, &mut Transform, Option<&mut Text2d>)>,
) {
    if *screen != GameScreen::Online {
        if net.overlay_spawned {
            for e in &overlays {
                commands.entity(e).try_despawn();
            }
            net.overlay_spawned = false;
        }
        return;
    }

    if (!net.overlay_spawned || overlays.is_empty())
        && let (Some(assets), Ok(cam)) = (assets.as_deref(), cam_q.single())
    {
        spawn_online_overlay(&mut commands, cam, assets);
        net.overlay_spawned = true;
    }
    if !net.tailscale_probed {
        net.refresh_tailscale();
    }

    let dt = time.delta_secs().clamp(0.0, 0.05);
    net.anim_time += dt;

    // Ignore the key press that just transitioned onto this screen in the same frame.
    let allow_input = !screen.is_changed();
    let up =
        allow_input && (keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::KeyW));
    let down =
        allow_input && (keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::KeyS));
    let left =
        allow_input && (keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::KeyA));
    let right =
        allow_input && (keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::KeyD));
    let confirm = allow_input
        && (keys.just_pressed(KeyCode::Enter)
            || keys.just_pressed(KeyCode::KeyZ)
            || keys.just_pressed(KeyCode::Space));
    let esc = allow_input && keys.just_pressed(KeyCode::Escape);

    match net.view {
        OnlineView::Root => {
            let item_count = if cfg!(target_arch = "wasm32") { 4 } else { 6 };
            if net.selected >= item_count {
                net.selected = 0;
            }
            if esc {
                net.stop();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
                *screen = GameScreen::MainMenu;
                return;
            }
            if up {
                net.selected = (net.selected + item_count - 1) % item_count;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if down {
                net.selected = (net.selected + 1) % item_count;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
            if net.selected == 0 && (left || right) {
                net.host_mode = if right {
                    net.host_mode.next()
                } else {
                    net.host_mode.prev()
                };
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
            if confirm {
                emit_sfx(&mut sfx, Sfx::TargetLock);
                if cfg!(target_arch = "wasm32") {
                    match net.selected {
                        0 => {
                            net.host_mode = net.host_mode.next();
                        }
                        1 => {
                            if let Err(err) = net.start_cloud_host(None) {
                                net.status_msg = err;
                            }
                        }
                        2 => {
                            net.view = OnlineView::DirectIp;
                            net.status_msg =
                                "ENTER 4-CHAR CODE (K7Q2) OR WSS:// URL  |  CMD+V PASTE"
                                    .to_string();
                        }
                        _ => {
                            net.stop();
                            *screen = GameScreen::MainMenu;
                            return;
                        }
                    }
                } else {
                    match net.selected {
                        0 => {
                            net.host_mode = net.host_mode.next();
                        }
                        1 => {
                            if let Err(err) = net.start_cloud_host(None) {
                                net.status_msg = err;
                            }
                        }
                        2 => {
                            if let Err(err) = net.start_host(DEFAULT_GAME_PORT) {
                                net.status_msg = err;
                            }
                        }
                        3 => {
                            net.open_lan_browser();
                        }
                        4 => {
                            net.view = OnlineView::DirectIp;
                            net.status_msg =
                                "4-CHAR CLOUD CODE, TAILSCALE CODE, IP, OR WSS:// URL".to_string();
                        }
                        _ => {
                            net.stop();
                            *screen = GameScreen::MainMenu;
                            return;
                        }
                    }
                }
            }
        }
        OnlineView::Hosting => {
            if let Some(res) = net.poll_funnel_status() {
                emit_sfx(
                    &mut sfx,
                    if res.is_ok() {
                        Sfx::TargetLock
                    } else {
                        Sfx::TargetBeep
                    },
                );
            }
            if esc {
                net.stop();
                net.view = OnlineView::Root;
                net.status_msg.clear();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if left || right {
                net.host_mode = if right {
                    net.host_mode.next()
                } else {
                    net.host_mode.prev()
                };
                net.lobby.mode_tag = net.host_mode.label().to_string();
                let bytes = super::protocol::NetMsg::LobbySync(net.lobby.clone()).encode();
                let now = net.clock;
                if let Some(ref mut peer) = net.peer {
                    peer.broadcast_reliable(&bytes, true, now);
                }
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if allow_input && keys.just_pressed(KeyCode::KeyF) && net.cloud_code.is_none() {
                if net.funnel_url.is_some() || net.funnel_pending.is_some() {
                    net.disable_public_funnel();
                    net.status_msg = "PUBLIC FUNNEL DISABLED".to_string();
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                } else {
                    match net.enable_public_funnel() {
                        Ok(()) => emit_sfx(&mut sfx, Sfx::TargetBeep),
                        Err(err) => {
                            net.status_msg = err;
                            emit_sfx(&mut sfx, Sfx::TargetBeep);
                        }
                    }
                }
            } else if allow_input && keys.just_pressed(KeyCode::KeyC) {
                let port = net
                    .peer
                    .as_ref()
                    .map_or(DEFAULT_GAME_PORT, |p| p.local_addr().port());
                let to_copy = net
                    .cloud_code
                    .clone()
                    .or_else(|| net.funnel_url.clone())
                    .or_else(|| net.tailscale.host_room_code(port, DEFAULT_GAME_PORT))
                    .or_else(|| net.tailscale.host_endpoint(port))
                    .unwrap_or_else(|| format!("127.0.0.1:{port}"));
                if copy_to_clipboard(&to_copy) {
                    net.status_msg = format!("COPIED TO CLIPBOARD: {to_copy}");
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                } else {
                    net.status_msg = format!("SHARE CODE: {to_copy}");
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                }
            } else if confirm {
                // Launch the hosted game across all occupied lobby slots (preserving sparse slot indices)!
                emit_sfx(&mut sfx, Sfx::TargetLock);
                let mut mask = [false; MAX_LOCAL_PLAYERS];
                for (i, slot) in net.lobby.slots.iter().enumerate() {
                    mask[i] = slot.occupied;
                }
                mask[0] = true;
                let mode = net.host_mode;
                match mode {
                    OnlineHostMode::Campaign => {
                        versus.stop();
                        *campaign_kind = CampaignKind::WorldMap;
                        campaign.index = 0;
                    }
                    OnlineHostMode::Arcade => {
                        versus.stop();
                        *campaign_kind = CampaignKind::Arcade;
                        campaign.index = 0;
                    }
                    OnlineHostMode::BossRush => {
                        versus.stop();
                        *campaign_kind = CampaignKind::BossRush;
                        campaign.index = 0;
                    }
                    OnlineHostMode::Deathmatch => {
                        *campaign_kind = CampaignKind::WorldMap;
                        versus.start_session(0);
                        if mask.iter().filter(|&&b| b).count() < 2 {
                            mask[1] = true;
                        }
                        versus.reset_round(crate::versus::VersusKind::Deathmatch, mask);
                    }
                    OnlineHostMode::Race => {
                        *campaign_kind = CampaignKind::WorldMap;
                        versus.start_race_session(0);
                        if mask.iter().filter(|&&b| b).count() < 2 {
                            mask[1] = true;
                        }
                        versus.reset_round(crate::versus::VersusKind::Race, mask);
                    }
                }
                let lives = if versus.is_active() {
                    versus.starting_lives()
                } else {
                    1
                };
                if let Some(r) = roster.as_deref_mut() {
                    let mut built = CoopRoster::single_player(lives);
                    built.leave(0);
                    for (slot, &occupied) in mask.iter().enumerate() {
                        if occupied {
                            built.join(slot as u8, lives);
                        }
                    }
                    *r = built;
                }
                if let Some(slots) = input_slots.as_deref_mut() {
                    *slots = LocalInputSlots::single_player();
                }
                fail.restart = true;
                *screen = GameScreen::Playing;
                return;
            }
        }
        OnlineView::LanBrowser => {
            let room_count = net.peer.as_ref().map_or(0, |p| p.lan_rooms().len());
            if esc {
                net.stop();
                net.view = OnlineView::Root;
                net.status_msg.clear();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if allow_input && keys.just_pressed(KeyCode::KeyR) {
                net.refresh_tailscale();
                let ts_peers = net.tailscale.online_peer_count();
                net.status_msg = if net.tailscale.running {
                    format!("REFRESHED: LAN + {} TAILSCALE PEER(S)", ts_peers)
                } else {
                    "REFRESHED LAN SCAN (TAILSCALE OFF)".to_string()
                };
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if room_count > 0 {
                if up {
                    net.selected = (net.selected + room_count - 1) % room_count;
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                } else if down {
                    net.selected = (net.selected + 1) % room_count;
                    emit_sfx(&mut sfx, Sfx::TargetBeep);
                } else if confirm
                    && let Some(addr) = net
                        .peer
                        .as_ref()
                        .and_then(|p| p.lan_rooms().get(net.selected))
                        .map(|r| r.connect_addr().to_string())
                {
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                    if let Err(err) = net.start_client(&addr) {
                        net.status_msg = err;
                        net.view = OnlineView::LanBrowser;
                    }
                }
            }
        }
        OnlineView::DirectIp => {
            if esc {
                net.view = OnlineView::Root;
                net.status_msg.clear();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if keys.just_pressed(KeyCode::Enter) {
                emit_sfx(&mut sfx, Sfx::TargetLock);
                let addr = net.direct_ip.clone();
                if let Err(err) = net.start_client(&addr) {
                    net.status_msg = err;
                    net.view = OnlineView::DirectIp;
                }
            } else if let Some(msg) = read_addr_typing(&keys, &mut net.direct_ip) {
                net.status_msg = msg.to_string();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
        }
        OnlineView::ConnectedClient => {
            if let Some(err) = net.ws_client_bridge.as_ref().and_then(|b| b.last_error()) {
                net.stop();
                net.status_msg = err;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if esc {
                net.stop();
                net.view = OnlineView::Root;
                net.status_msg.clear();
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            }
        }
    }

    // Build live overlay text for the active OnlineView.
    let (subtitle, body, footer) = match net.view {
        OnlineView::Root => {
            let rows: Vec<String> = if cfg!(target_arch = "wasm32") {
                vec![
                    format!("HOST MODE: < {} >", net.host_mode.label()),
                    "HOST CLOUD ROOM (4-CHAR CODE)".to_string(),
                    "JOIN BY 4-CHAR CODE / WSS URL".to_string(),
                    "BACK".to_string(),
                ]
            } else {
                vec![
                    format!("HOST MODE: < {} >", net.host_mode.label()),
                    "HOST CLOUD ROOM (4-CHAR CODE)".to_string(),
                    "HOST LAN / TAILSCALE / FUNNEL".to_string(),
                    "BROWSE LAN & TAILSCALE".to_string(),
                    "JOIN BY CODE / IP / WSS URL".to_string(),
                    "BACK".to_string(),
                ]
            };
            let text = rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    if i == net.selected {
                        format!(">  {r}  <")
                    } else {
                        r.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            let sub = if cfg!(target_arch = "wasm32") {
                "CLOUD ROOMS (BROWSER <-> BROWSER / DESKTOP)".to_string()
            } else if let Some(ip) = net.tailscale.self_ip.filter(|_| net.tailscale.running) {
                let peers = net.tailscale.online_peer_count();
                format!("CLOUD ROOMS  |  TAILSCALE ({ip}, {peers} PEER(S))")
            } else {
                "CLOUD ROOMS / LAN / DIRECT-IP UDP".to_string()
            };
            (
                sub,
                text,
                "ARROWS: SELECT   |   ENTER / Z: CONFIRM   |   [ESC] BACK".to_string(),
            )
        }
        OnlineView::Hosting => {
            let port = net
                .peer
                .as_ref()
                .map_or(DEFAULT_GAME_PORT, |p| p.local_addr().port());
            let mut lines = vec![format!("MODE: < {} >", net.host_mode.label())];
            if let Some(ref cloud_code) = net.cloud_code {
                let relay_ready = net.peer.as_ref().is_some_and(|p| p.is_connected());
                let state = if relay_ready {
                    "CLOUD RELAY LIVE"
                } else {
                    "CONNECTING TO CLOUD..."
                };
                lines.push(format!("CLOUD CODE: {cloud_code}   [{state}]"));
                lines.push(format!("INVITE LINK: /play?code={cloud_code}"));
            } else if net.tailscale.running
                && let Some(ip) = net.tailscale.self_ip
            {
                let code = net
                    .tailscale
                    .host_room_code(port, DEFAULT_GAME_PORT)
                    .unwrap_or_default();
                lines.push(format!("ROOM CODE: {code}   |   TS: {ip}:{port}"));
                if let Some(ref url) = net.funnel_url {
                    lines.push(format!("PUBLIC WSS: {url}"));
                } else if !net.tailscale.self_dns.is_empty() {
                    lines.push(format!(
                        "DNS: {}  ([F] PUBLIC FUNNEL)",
                        net.tailscale.self_dns
                    ));
                }
            }
            lines.push(String::new());
            for (i, slot) in net.lobby.slots.iter().enumerate() {
                if slot.occupied {
                    let ping = if i == 0 {
                        "HOST".to_string()
                    } else {
                        format!("{}MS", slot.ping_ms)
                    };
                    lines.push(format!("P{}: {}  [{}]", i + 1, slot.name, ping));
                } else {
                    lines.push(format!("P{}: OPEN SLOT", i + 1));
                }
            }
            let footer = if net.cloud_code.is_some() {
                if cfg!(target_arch = "wasm32") {
                    "L/R: MODE  |  ENTER: START MATCH  |  [ESC] CLOSE ROOM".to_string()
                } else {
                    "L/R: MODE  |  [C] COPY CODE  |  ENTER: START  |  [ESC] STOP".to_string()
                }
            } else {
                let funnel_btn = if net.funnel_url.is_some() {
                    "[F] FUNNEL OFF"
                } else {
                    "[F] PUBLIC FUNNEL"
                };
                format!("L/R: MODE | {funnel_btn} | [C] COPY | ENTER: START | [ESC] STOP")
            };
            (
                format!("HOST LOBBY - {}", net.lobby.room_name),
                lines.join("\n"),
                footer,
            )
        }
        OnlineView::LanBrowser => {
            let rooms = net.peer.as_ref().map(|p| p.lan_rooms()).unwrap_or(&[]);
            let ts_peers = net.tailscale.online_peer_count();
            let body = if rooms.is_empty() {
                if net.tailscale.running {
                    format!(
                        "NO LAN OR TAILSCALE ROOMS DETECTED YET...\n\nPROBING LAN + {ts_peers} ONLINE TAILSCALE PEER(S)\nOR USE JOIN BY ROOM CODE / IP / DNS"
                    )
                } else {
                    "NO LAN ROOMS DETECTED YET...\n\nSTART A HOST ON ANOTHER MACHINE\nOR CONNECT TAILSCALE / JOIN BY CODE".to_string()
                }
            } else {
                rooms
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let tag = if is_tailscale_addr(r.connect_addr()) {
                            "TS"
                        } else {
                            "LAN"
                        };
                        let line = format!(
                            "[{tag}] {}  [{}]  {}/{}  {}",
                            r.room_name,
                            r.mode_tag,
                            r.player_count,
                            r.max_players,
                            r.connect_addr()
                        );
                        if i == net.selected {
                            format!("> {line} <")
                        } else {
                            line
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            (
                "LAN & TAILSCALE BROWSER".to_string(),
                body,
                "ARROWS: SELECT  |  ENTER: JOIN  |  [R] REFRESH  |  [ESC] BACK".to_string(),
            )
        }
        OnlineView::DirectIp => {
            if cfg!(target_arch = "wasm32") {
                (
                    "JOIN CLOUD ROOM OR WSS:// HOST".to_string(),
                    format!(
                        "ENTER 4-CHAR CLOUD CODE (K7Q2) OR WSS:// URL:\n\n[ {}_ ]",
                        net.direct_ip
                    ),
                    "TYPE OR CMD+V PASTE  |  CTRL+U CLEAR  |  ENTER: JOIN  |  [ESC] BACK"
                        .to_string(),
                )
            } else {
                (
                    "JOIN BY CLOUD CODE / IP / DNS / WSS URL".to_string(),
                    format!(
                        "4-CHAR CLOUD CODE, TS CODE, IP, OR WSS:// URL:\n\n[ {}_ ]",
                        net.direct_ip
                    ),
                    "TYPE OR CMD+V PASTE  |  CTRL+U CLEAR  |  ENTER: JOIN  |  [ESC] BACK"
                        .to_string(),
                )
            }
        }
        OnlineView::ConnectedClient => {
            let is_connected = net.peer.as_ref().is_some_and(|p| p.is_connected());
            if !is_connected {
                let elapsed = (net.clock - net.connect_started_at).max(0.0);
                let target = if net.connect_target.is_empty() {
                    "HOST"
                } else {
                    net.connect_target.as_str()
                };
                let mut lines = vec![
                    format!("TARGET: {target}"),
                    String::new(),
                    format!("WAITING FOR HANDSHAKE... ({:.0}S)", elapsed),
                ];
                if elapsed >= 4.0 {
                    lines.push(String::new());
                    lines.push("NO RESPONSE YET - CHECK HOST IS OPEN,".to_string());
                    lines.push("SAME LAN / SHARED TAILNET, OR WSS:// FUNNEL".to_string());
                }
                (
                    "CONNECTING TO HOST...".to_string(),
                    lines.join("\n"),
                    "[ESC] CANCEL".to_string(),
                )
            } else {
                let mut lines = vec![
                    format!("ROOM: {}  [{}]", net.lobby.room_name, net.lobby.mode_tag),
                    String::new(),
                ];
                for (i, slot) in net.lobby.slots.iter().enumerate() {
                    if slot.occupied {
                        let tag = if i as u8 == net.local_slot {
                            " (YOU)"
                        } else {
                            ""
                        };
                        lines.push(format!("P{}: {}{}", i + 1, slot.name, tag));
                    } else {
                        lines.push(format!("P{}: OPEN", i + 1));
                    }
                }
                lines.push(String::new());
                lines.push("WAITING FOR HOST TO START...".to_string());
                (
                    "CONNECTED TO HOST".to_string(),
                    lines.join("\n"),
                    "[ESC] DISCONNECT".to_string(),
                )
            }
        }
    };

    let scroll = (net.anim_time * 180.0).rem_euclid(SHADOW_TILE_W);
    for (vis, mut tf, text) in &mut visuals {
        match *vis {
            OnlineVisual::FlagShadow(idx) => {
                tf.translation.x = scroll - SHADOW_TILE_W + idx as f32 * SHADOW_TILE_W;
            }
            OnlineVisual::Subtitle => {
                if let Some(mut t) = text {
                    t.0 = subtitle.clone();
                }
            }
            OnlineVisual::Body => {
                if let Some(mut t) = text {
                    t.0 = body.clone();
                }
            }
            OnlineVisual::Status => {
                if let Some(mut t) = text {
                    t.0 = net.status_msg.clone();
                }
            }
            OnlineVisual::Footer => {
                if let Some(mut t) = text {
                    t.0 = footer.clone();
                }
            }
        }
    }
}

/// Renders the compact online badge (`HOST :7777` / `CLIENT P2`) and fading
/// `ChatSystem` overlay while playing online (`F1` opens/closes chat typing).
#[allow(clippy::too_many_arguments)]
pub fn update_net_chat_hud(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<GameScreen>,
    mut net: ResMut<NetSession>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    huds: Query<Entity, With<NetChatHud>>,
    mut visuals: Query<(&ChatHudVisual, &mut Text2d, &mut TextColor)>,
) {
    let show = net.is_online() && *screen == GameScreen::Playing;
    if !show {
        if net.chat_hud_spawned {
            for e in &huds {
                commands.entity(e).try_despawn();
            }
            net.chat_hud_spawned = false;
        }
        net.chat.typing = false;
        net.chat.draft.clear();
        return;
    }

    if (!net.chat_hud_spawned || huds.is_empty())
        && let Ok(cam) = cam_q.single()
    {
        commands.entity(cam).with_children(|p| {
            p.spawn((
                Text2d::new(""),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.45, 0.96, 0.60)),
                Transform::from_xyz(0.0, 118.0, 615.0).with_scale(Vec3::splat(0.36)),
                NetChatHud,
                ChatHudVisual::Badge,
            ));
            p.spawn((
                Text2d::new(""),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.95, 0.96, 1.0)),
                Transform::from_xyz(0.0, 96.0, 615.2).with_scale(Vec3::splat(0.34)),
                NetChatHud,
                ChatHudVisual::Lines,
            ));
            p.spawn((
                Text2d::new(""),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.90, 0.25)),
                Transform::from_xyz(0.0, 72.0, 615.4).with_scale(Vec3::splat(0.38)),
                NetChatHud,
                ChatHudVisual::Input,
            ));
        });
        net.chat_hud_spawned = true;
    }

    // `F1` toggles in-game chat input (`ChatSystem`).
    if keys.just_pressed(KeyCode::F1) {
        net.chat.typing = !net.chat.typing;
        if !net.chat.typing {
            net.chat.draft.clear();
        }
    } else if net.chat.typing {
        if keys.just_pressed(KeyCode::Escape) {
            net.chat.typing = false;
            net.chat.draft.clear();
        } else if keys.just_pressed(KeyCode::Enter) {
            let msg = std::mem::take(&mut net.chat.draft);
            net.chat.typing = false;
            net.send_chat(msg);
        } else {
            read_chat_typing(&keys, &mut net.chat.draft);
        }
    }

    let badge = if net.is_host() {
        if let Some(ref code) = net.cloud_code {
            format!(
                "CLOUD HOST {}  ({}/4)   [F1] CHAT",
                code,
                net.lobby.player_count().max(1)
            )
        } else {
            let port = net
                .peer
                .as_ref()
                .map_or(DEFAULT_GAME_PORT, |p| p.local_addr().port());
            format!(
                "ONLINE HOST :{}  ({}/4)   [F1] CHAT",
                port,
                net.lobby.player_count().max(1)
            )
        }
    } else {
        let ping = net
            .peer
            .as_ref()
            .map_or(0, |p| p.peer_rtt_ms(platformer_core::net::PeerId::HOST));
        let tag = match net.cloud_code.as_deref() {
            Some(code) => format!("CLOUD {code} P{}", net.local_slot + 1),
            None => format!("ONLINE CLIENT P{}", net.local_slot + 1),
        };
        if net.host_paused {
            format!("HOST PAUSED  |  {tag}  ({ping}MS)   [F1] CHAT")
        } else {
            format!("{tag}  ({ping}MS)   [F1] CHAT")
        }
    };
    let lines = net
        .chat
        .entries
        .iter()
        .rev()
        .take(4)
        .rev()
        .map(|e| format!("{}: {}", e.sender_name, e.text))
        .collect::<Vec<_>>()
        .join("\n");
    let input_line = if net.chat.typing {
        format!("SAY: {}_", net.chat.draft)
    } else {
        String::new()
    };
    let badge_col = DEFAULT_COOP_COLORS[net.local_slot as usize % MAX_LOCAL_PLAYERS];

    for (vis, mut text, mut color) in &mut visuals {
        match *vis {
            ChatHudVisual::Badge => {
                if text.0 != badge {
                    text.0 = badge.clone();
                }
                if color.0 != badge_col {
                    color.0 = badge_col;
                }
            }
            ChatHudVisual::Lines => {
                if text.0 != lines {
                    text.0 = lines.clone();
                }
            }
            ChatHudVisual::Input => {
                if text.0 != input_line {
                    text.0 = input_line.clone();
                }
            }
        }
    }
}
