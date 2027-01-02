use std::thread;
use std::time::Duration;

use bevy::prelude::*;

use super::ground::Ground;
use super::mirror::store::Receipt;
use super::parity::Pair;
use super::protocol::{HeroSnapshot, SceneStartMsg, WorldSnapshot};
use super::*;
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::menu::GameScreen;
use crate::terrain::{OneWayPlatform, TerrainGrid};

#[test]
fn net_protocol_messages_round_trip_cleanly() {
    let input = PlayerInput {
        move_x: -0.75,
        move_y: 1.0,
        jump_just_pressed: true,
        fire_held: true,
        special_just_pressed: true,
        dash_held: true,
        ..default()
    };
    let m1 = NetMsg::ClientInput {
        slot: 2,
        seq: 42,
        input,
    };
    let NetMsg::ClientInput {
        slot,
        seq,
        input: decoded,
    } = NetMsg::decode(&m1.encode()).unwrap()
    else {
        panic!("expected ClientInput");
    };
    assert_eq!(slot, 2);
    assert_eq!(seq, 42);
    assert!((decoded.move_x - (-0.75)).abs() < 0.02);
    assert!((decoded.move_y - 1.0).abs() < 0.02);
    assert!(decoded.jump_just_pressed && decoded.fire_held && decoded.special_just_pressed);
    assert!(decoded.dash_held && !decoded.melee_held);

    let grid = TerrainGrid::from_level(&LevelData {
        width: 4,
        height: 3,
        raw_terrain: vec![vec![1; 4]; 3],
        raw_back: vec![vec![0; 4]; 3],
        ..default()
    });
    let hero = HeroSnapshot {
        pos: Vec2::new(120.5, 64.0),
        vel: Vec2::new(-110.0, 12.5),
        faces_left: true,
        grounded: false,
        jump_hold_ms: 90,
        run_speed: 110,
        jump_force: 290,
        jump_time_ms: 123,
        last_input_seq: 42,
        ground: Ground::around(&grid, Vec2::new(16.0, 16.0)),
        platforms: vec![OneWayPlatform {
            min_x: 32.0,
            max_x: 128.0,
            top: 88.0,
            is_floor: true,
        }],
    };
    for nonsense in [Vec2::INFINITY, Vec2::NAN, Vec2::splat(1e30)] {
        let hero = Some(HeroSnapshot {
            vel: nonsense,
            ..hero.clone()
        });
        let world = WorldSnapshot { hero, ..default() };
        assert_eq!(
            NetMsg::decode(&NetMsg::WorldSnapshot(world).encode()),
            None,
            "{nonsense}"
        );
    }
    for message in [
        NetMsg::SceneStart(SceneStartMsg {
            session_id: 3,
            scene_gen: 5,
            screen_code: 3,
        }),
        NetMsg::WorldSnapshot(WorldSnapshot {
            scene_gen: 5,
            snap_seq: 77,
            timestamp: 300.25,
            time_scale: 0.5,
            host_paused: true,
            hero: Some(hero),
        }),
        NetMsg::ChatMsg {
            slot: Some(1),
            sender: "P2".into(),
            text: "BROFORCE ONLINE".into(),
        },
        NetMsg::Mirror(vec![1, 2, 3]),
        NetMsg::MirrorReceipt(Receipt {
            last: 9,
            mask: [5, 0, 7, u64::MAX],
        }),
    ] {
        assert_eq!(NetMsg::decode(&message.encode()), Some(message));
    }
}

#[test]
fn the_client_follows_the_chat_and_the_screens_of_the_host() {
    let mut pair = Pair::on_level(0);
    pair.run(20);
    let says = |app: &mut App, text: &str| {
        app.world_mut()
            .resource_mut::<NetSession>()
            .send_chat(text.into());
    };
    says(&mut pair.host, "GO");
    says(&mut pair.client, "READY");
    pair.run(20);
    for app in [&pair.host, &pair.client] {
        let chat = &app.world().resource::<NetSession>().chat;
        for text in ["GO", "READY"] {
            let lines = chat.entries.iter().filter(|line| line.text == text);
            assert_eq!(lines.count(), 1, "{text}");
        }
    }
    // The client stays in the level while the host pauses, and nothing starts anew.
    let scene = |pair: &Pair| {
        let world = pair.client.world();
        let scene = world.resource::<NetSession>().active_scene_gen;
        (*world.resource::<GameScreen>(), scene)
    };
    let before = scene(&pair);
    assert_eq!(before.0, GameScreen::Playing);
    for screen in [GameScreen::Paused, GameScreen::Playing] {
        pair.host.insert_resource(screen);
        pair.run(20);
        assert_eq!(scene(&pair), before, "while the host is at {screen:?}");
    }
    pair.host.insert_resource(GameScreen::Map);
    pair.run(20);
    assert_eq!(scene(&pair).0, GameScreen::Map);
}

#[test]
fn client_side_prediction_handles_one_way_platforms_jump_hold_seq_zero_and_wall_clamp() {
    use super::predict::{
        PredictedState, reconcile_local_bro, safe_visual_pos, step_predicted_bro,
        tick_visual_offset,
    };
    use platformer_core::net::InputHistory;

    // Flat solid floor on row 2 (y_top = 40.0) + vertical wall at col 12.
    let mut raw_terrain = vec![vec![0u8; 24]; 16];
    raw_terrain[2] = vec![1u8; 24];
    for row in &mut raw_terrain[3..10] {
        row[12] = 1;
    }
    let lvl = LevelData {
        width: 24,
        height: 16,
        raw_terrain,
        raw_back: vec![vec![0; 24]; 16],
        ..default()
    };
    let grid = TerrainGrid::from_level(&lvl);

    // 1. OneWayPlatform (e.g. HeroTruck roof at y=88) keeps bro grounded instead of falling through!
    let truck_plat = [OneWayPlatform {
        min_x: 32.0,
        max_x: 128.0,
        top: 88.0,
        is_floor: false,
    }];
    let mut on_truck = PredictedState {
        pos: Vec2::new(64.0, 88.0),
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        jump_hold: 0.0,
    };
    for _ in 0..15 {
        step_predicted_bro(
            &mut on_truck,
            &grid,
            &truck_plat,
            &PlayerInput::default(),
            110.0,
            290.0,
            0.123,
            0.0166,
        );
    }
    assert!(
        on_truck.grounded && (on_truck.pos.y - 88.0).abs() < 0.5,
        "Bro standing on HeroTruck one-way platform must not fall through, got {on_truck:?}"
    );

    // 2. Variable jump hold (`jump_time = 0.123`) jumps significantly higher than tap jump.
    let start = Vec2::new(64.0, 40.0);
    let mut held = PredictedState {
        pos: start,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        jump_hold: 0.0,
    };
    let mut tap = held;
    for i in 0..25 {
        let j_held = PlayerInput {
            jump_just_pressed: i == 0,
            jump_held: true,
            ..default()
        };
        let j_tap = PlayerInput {
            jump_just_pressed: i == 0,
            jump_held: false,
            ..default()
        };
        step_predicted_bro(&mut held, &grid, &[], &j_held, 110.0, 290.0, 0.123, 0.0166);
        step_predicted_bro(&mut tap, &grid, &[], &j_tap, 110.0, 290.0, 0.123, 0.0166);
    }
    assert!(
        held.pos.y > tap.pos.y + 20.0,
        "Held jump must clear ~3.5 tiles unlike tap jump: held={} tap={}",
        held.pos.y,
        tap.pos.y
    );

    // 3. `last_input_seq == 0` must NOT replay accumulated unacked history and fling the bro!
    let mut pred = Some(PredictedState {
        pos: start,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        jump_hold: 0.0,
    });
    let mut visual_offset = Vec2::ZERO;
    let mut history: InputHistory<PlayerInput> = InputHistory::default();
    let run_right = PlayerInput {
        move_x: 1.0,
        ..default()
    };
    for _ in 0..60 {
        history.push(0.0166, run_right);
    }
    reconcile_local_bro(
        &mut pred,
        &mut visual_offset,
        &mut history,
        &grid,
        &[],
        start,
        Vec2::ZERO,
        1.0,
        true,
        0.0,
        0,
        110.0,
        290.0,
        0.123,
    );
    assert_eq!(history.len(), 0, "seq==0 must clear stale history");
    assert_eq!(pred.unwrap().pos, start, "seq==0 must not teleport the bro");

    // 4. Normal reconciliation + smooth visual offset decay + solid-wall clamping.
    let mut seqs = Vec::new();
    for _ in 0..10 {
        seqs.push(history.push(0.0166, run_right));
        step_predicted_bro(
            pred.as_mut().unwrap(),
            &grid,
            &[],
            &run_right,
            110.0,
            290.0,
            0.123,
            0.0166,
        );
    }
    let predicted_after_10 = pred.unwrap().pos;
    let mut auth = PredictedState {
        pos: start,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        jump_hold: 0.0,
    };
    for _ in 0..5 {
        step_predicted_bro(
            &mut auth,
            &grid,
            &[],
            &run_right,
            110.0,
            290.0,
            0.123,
            0.0166,
        );
    }
    reconcile_local_bro(
        &mut pred,
        &mut visual_offset,
        &mut history,
        &grid,
        &[],
        auth.pos - Vec2::new(6.0, 0.0),
        auth.vel,
        auth.facing,
        auth.grounded,
        auth.jump_hold,
        seqs[4],
        110.0,
        290.0,
        0.123,
    );
    assert_eq!(history.len(), 5);
    assert!(((pred.unwrap().pos + visual_offset) - predicted_after_10).length() < 0.05);
    assert!(tick_visual_offset(visual_offset, 0.08).length() < visual_offset.length());

    // Visual offset pushing into col-12 wall (x_min = 12*16 - 8 = 184) must clamp cleanly outside wall!
    let clamped = safe_visual_pos(&grid, Vec2::new(178.0, 50.0), Vec2::new(30.0, 0.0));
    assert!(
        clamped.x <= 184.0,
        "Visual offset must never clip sprite into solid wall, got x={}",
        clamped.x
    );
}

#[test]
fn a_session_that_stops_forgets_its_lobby() {
    let mut session = NetSession {
        tailscale_probed: true,
        ..Default::default()
    };
    let _ = session.start_host(0).unwrap();
    assert_eq!(session.view, OnlineView::Hosting);
    assert_eq!(session.lobby.player_count(), 1);
    session.stop();
    assert_eq!(session.view, OnlineView::Root);
    assert_eq!(session.lobby.player_count(), 0);
    assert_eq!(
        session.lobby,
        platformer_core::net::NetLobbyState::default()
    );
}

#[test]
fn net_session_connects_by_room_code_and_discovers_unicast_tailscale_probe() {
    use platformer_core::net::{DEFAULT_GAME_PORT, UdpNetPeer, encode_room_code};
    use std::net::{Ipv4Addr, SocketAddr};

    let mut host = NetSession {
        tailscale_probed: true,
        ..Default::default()
    };
    let host_addr = host.start_host(0).expect("bind host");
    let code = encode_room_code(Ipv4Addr::LOCALHOST, host_addr.port(), DEFAULT_GAME_PORT);

    // Connect client using the checksummed Room Code instead of raw IP:port.
    let mut client = NetSession {
        tailscale_probed: true,
        ..Default::default()
    };
    let resolved = client
        .start_client(&code)
        .expect("room code must resolve and connect");
    assert_eq!(
        resolved,
        SocketAddr::from(([127, 0, 0, 1], host_addr.port()))
    );

    // Verify handshake succeeds over the resolved Room Code address.
    let mut connected = false;
    let mut now = 0.0;
    for _ in 0..20 {
        now += 0.1;
        let _ = client.peer.as_mut().unwrap().poll(now);
        let _ = host.peer.as_mut().unwrap().poll(now);
        thread::sleep(Duration::from_millis(5));
        let _ = client.peer.as_mut().unwrap().poll(now);
        if client.peer.as_ref().unwrap().is_connected() {
            connected = true;
            break;
        }
    }
    assert!(connected, "Client must connect to Host via Room Code");

    // Verify unicast Tailscale-style LanProbe discovers Host without LAN broadcast.
    let mut browser = UdpNetPeer::lan_browser(0).unwrap();
    browser.set_probe_targets(vec![SocketAddr::from(([127, 0, 0, 1], host_addr.port()))]);
    let mut discovered = false;
    for _ in 0..20 {
        now += 0.1;
        let _ = browser.poll(now);
        let _ = host.peer.as_mut().unwrap().poll(now);
        thread::sleep(Duration::from_millis(5));
        let _ = browser.poll(now);
        if browser
            .lan_rooms()
            .iter()
            .any(|r| r.game_port == host_addr.port())
        {
            discovered = true;
            break;
        }
    }
    assert!(
        discovered,
        "Unicast Tailscale probe must discover active Host"
    );
}

#[test]
fn net_session_connects_client_to_host_through_ws_bridge() {
    use platformer_core::net::WsHostBridge;
    use std::net::SocketAddr;

    let mut host = NetSession {
        tailscale_probed: true,
        ..Default::default()
    };
    let host_addr = host.start_host(0).expect("bind host");
    let host_udp = SocketAddr::from(([127, 0, 0, 1], host_addr.port()));
    let host_bridge = WsHostBridge::start(0, host_udp).expect("start ws host bridge");
    let ws_url = format!(
        "ws://127.0.0.1:{}/broforce",
        host_bridge.local_addr().port()
    );
    host.ws_host_bridge = Some(host_bridge);

    let mut client = NetSession {
        tailscale_probed: true,
        ..Default::default()
    };
    client
        .start_client(&ws_url)
        .expect("start client over ws:// bridge");
    assert!(client.ws_client_bridge.is_some());

    let mut now = 0.0;
    let mut connected = false;
    for _ in 0..80 {
        now += 0.05;
        let _ = client.peer.as_mut().unwrap().poll(now);
        let _ = host.peer.as_mut().unwrap().poll(now);
        thread::sleep(Duration::from_millis(5));
        let _ = client.peer.as_mut().unwrap().poll(now);
        if client.peer.as_ref().unwrap().is_connected()
            && !host.peer.as_ref().unwrap().connected_peers().is_empty()
        {
            connected = true;
            break;
        }
    }
    assert!(
        connected,
        "Client must connect to Host through WsClientBridge + WsHostBridge"
    );
}
