use std::thread;
use std::time::Duration;

use bevy::prelude::*;
use platformer_core::net::{NetRole, PeerId};

use crate::audio::{Sfx, SfxAt};
use crate::coop::{CoopInputs, CoopRoster, PlayerSlot};
use crate::doodads::EnemyBullet;
use crate::level::LevelData;

use super::protocol::{
    ACTOR_BOSS, ACTOR_HELI, PROJ_KIND_BULLET, decode_terrain_grid_rle, encode_terrain_grid_rle,
};
use super::*;
use crate::doodads::{Checkpoint, PureEvil};
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{CampaignKind, CampaignState};
use crate::menu::{GameScreen, MissionStats};
use crate::parallax::ParallaxCamera;
use crate::player::{GunVisual, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{TerrainDirty, TerrainGrid};
use crate::versus::VersusState;
use crate::vfx::VfxEvent;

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

    let ws = NetMsg::WorldSnapshot(WorldSnapshot {
        timestamp: 12.5,
        cam_pos: Vec2::new(320.0, 170.0),
        players: vec![PlayerSnapshot {
            slot: 1,
            pos: Vec2::new(280.0, 128.0),
            vel: Vec2::new(90.0, 0.0),
            facing: -1,
            dead: false,
            grounded: true,
            special_ammo: 3,
            lives: 5,
            bro_id: 7,
            body_col: 4,
            body_row: 1,
            gun_col: 2,
            gun_row: 0,
            gun_hidden: false,
            gun_offset_x: -3,
            gun_offset_y: 2,
            last_input_seq: 42,
        }],
        enemies: vec![EnemySnapshot {
            index: 4,
            pos: Vec2::new(400.0, 128.0),
            facing: 1,
            alive: true,
        }],
        projectiles: vec![ProjectileSnapshot {
            kind: PROJ_KIND_BULLET,
            pos: Vec2::new(310.0, 134.0),
            rot_mrad: 150,
            flip_x: false,
            size_x: 10,
            size_y: 3,
            color_rgb: [255, 230, 90],
        }],
        versus_round_over: false,
        versus_winner: -1,
        versus_is_draw: false,
        versus_kills: [2, 1, 0, 0],
        versus_wins: [1, 0, 0, 0],
    });
    assert_eq!(NetMsg::decode(&ws.encode()).unwrap(), ws);

    let vfx_batch = NetMsg::VfxBatch(vec![
        NetVfxEvent::Explosion {
            pos: Vec2::new(150.0, 90.0),
            radius: 36.0,
        },
        NetVfxEvent::MuzzleFlash {
            pos: Vec2::new(120.0, 96.0),
            facing: 1,
        },
    ]);
    assert_eq!(NetMsg::decode(&vfx_batch.encode()).unwrap(), vfx_batch);

    let sfx_batch = NetMsg::SfxBatch(vec![
        NetSfxEvent::from_sfx(Sfx::Rifle, None),
        NetSfxEvent::from_sfx(Sfx::Explosion, Some(Vec2::new(150.0, 90.0))),
    ]);
    assert_eq!(NetMsg::decode(&sfx_batch.encode()).unwrap(), sfx_batch);

    let actors_msg = NetMsg::WorldActors(vec![
        ActorSnapshot {
            family: ACTOR_BOSS,
            index: 0,
            pos: Vec2::new(520.0, 144.0),
            rot_mrad: -120,
            flip_x: true,
            visible: true,
        },
        ActorSnapshot {
            family: ACTOR_HELI,
            index: 0,
            pos: Vec2::new(640.0, 210.0),
            rot_mrad: 45,
            flip_x: false,
            visible: true,
        },
    ]);
    assert_eq!(NetMsg::decode(&actors_msg.encode()).unwrap(), actors_msg);

    let flow_msg = NetMsg::LevelFlow(LevelFlowState {
        extraction_phase: 1,
        extraction_timer: 2.5,
        extraction_flights: 1,
        extraction_order: Some(Vec2::new(610.0, 128.0)),
        extraction_order_fake: false,
        mission_fail_active: false,
        stats_elapsed: 42.25,
        stats_kills: 19,
        stats_rescues: 3,
        stats_satan_killed: true,
        ready_players: [true, true, false, false],
        activated_checkpoints: 0b101,
        broken_cages: 0b11,
    });
    assert_eq!(NetMsg::decode(&flow_msg.encode()).unwrap(), flow_msg);

    // Every `Sfx` discriminant round-trips cleanly through `Sfx::from_u16`.
    let mut id = 0u16;
    while let Some(s) = Sfx::from_u16(id) {
        assert_eq!(s as u16, id);
        id += 1;
    }
    assert_eq!(id as usize, Sfx::HeartBeat as usize + 1);
    assert!(Sfx::from_u16(id).is_none());

    let grid = vec![vec![1u8, 1, 0, 0, 2], vec![0, 0, 0, 3, 3]];
    let rle = encode_terrain_grid_rle(&grid);
    assert_eq!(decode_terrain_grid_rle(5, 2, &rle).unwrap(), grid);
}

#[test]
fn localhost_host_and_client_sync_inputs_terrain_deltas_snapshots_and_chat() {
    let mut host_app = App::new();
    let mut client_app = App::new();

    // Simulate a Host that has been running for 5 minutes before Client joins!
    let mut host_net = NetSession {
        clock: 300.0,
        ..Default::default()
    };
    let host_addr = host_net.start_host(0).expect("bind host");
    let connect_str = format!("127.0.0.1:{}", host_addr.port());
    let mut client_net = NetSession::default();
    client_net.start_client(&connect_str).expect("bind client");

    let setup_app = |app: &mut App, net: NetSession| {
        app.insert_resource(Time::<()>::default());
        app.add_message::<VfxEvent>();
        app.add_message::<Sfx>();
        app.add_message::<SfxAt>();
        app.insert_resource(GameScreen::Playing);
        app.insert_resource(CampaignState::default());
        app.insert_resource(CampaignKind::WorldMap);
        app.insert_resource(VersusState::default());
        app.insert_resource(MissionFail::default());
        app.insert_resource(ExtractionState::default());
        app.insert_resource(MissionStats::default());
        app.insert_resource(CoopRoster::with_players(2, 1));
        app.insert_resource(CoopInputs::<PlayerInput>::default());
        app.insert_resource(PlayerInput::default());
        let empty_lvl = LevelData {
            width: 16,
            height: 10,
            raw_terrain: vec![vec![0; 16]; 10],
            raw_back: vec![vec![0; 16]; 10],
            ..default()
        };
        app.insert_resource(TerrainGrid::from_level(&empty_lvl));
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(net);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(200.0, 140.0, 0.0)));
        app.world_mut().spawn((
            Player::standing(Vec2::new(100.0, 64.0)),
            PlayerSlot::P1,
            PlayerLife::default(),
            Sprite {
                rect: Some(Rect::new(96.0, 32.0, 128.0, 64.0)),
                ..default()
            },
            Transform::from_xyz(100.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.world_mut().spawn((
            GunVisual,
            PlayerSlot::P1,
            Sprite {
                rect: Some(Rect::new(64.0, 0.0, 96.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(103.0, 64.0 + SPRITE_OFFSET_Y, 0.1),
            Visibility::Inherited,
        ));
        app.world_mut().spawn((
            Player::standing(Vec2::new(120.0, 64.0)),
            PlayerSlot::P2,
            PlayerLife::default(),
            Sprite::default(),
            Transform::from_xyz(120.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        let dummy_flag = app.world_mut().spawn_empty().id();
        app.world_mut().spawn(Checkpoint {
            cell: Vec2::new(300.0, 64.0),
            is_final: false,
            is_super: false,
            drop: None,
            activated: false,
            rise: 0.0,
            anim_time: 0.0,
            flag: dummy_flag,
        });
        app.world_mut().spawn((
            PureEvil {
                health: 1,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(420.0, 64.0, 10.0),
            Visibility::Inherited,
        ));
        app.add_systems(
            Update,
            (
                net_poll_and_dispatch,
                net_apply_inputs,
                net_host_scene_sync,
                net_host_broadcast,
                net_host_world_broadcast,
                net_capture_combat_events,
                net_client_apply,
                net_client_apply_world,
            )
                .chain(),
        );
    };

    setup_app(&mut host_app, host_net);
    setup_app(&mut client_app, client_net);

    let step_both = |h: &mut App, c: &mut App| {
        h.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(Duration::from_millis(20));
        c.update();
        h.update();
        thread::sleep(Duration::from_millis(4));
    };

    // 1. Handshake completes over localhost UDP.
    for _ in 0..30 {
        step_both(&mut host_app, &mut client_app);
        if host_app
            .world()
            .resource::<NetSession>()
            .lobby
            .player_count()
            == 2
            && client_app
                .world()
                .resource::<NetSession>()
                .peer
                .as_ref()
                .is_some_and(|p| p.is_connected())
        {
            break;
        }
    }
    assert_eq!(
        host_app
            .world()
            .resource::<NetSession>()
            .lobby
            .player_count(),
        2
    );
    assert_eq!(
        client_app.world().resource::<NetSession>().role,
        NetRole::Client
    );
    assert_eq!(client_app.world().resource::<NetSession>().local_slot, 1);

    // 2. Client sends input -> Host receives it in `CoopInputs` slot 1.
    client_app.world_mut().resource_mut::<PlayerInput>().move_x = 1.0;
    client_app
        .world_mut()
        .resource_mut::<PlayerInput>()
        .fire_held = true;
    // Host carves a crater at (5, 4) and moves P1 to x=240.
    host_app.world_mut().resource_mut::<TerrainGrid>().cells[4][5] = 7;
    {
        let mut q = host_app
            .world_mut()
            .query::<(&PlayerSlot, &mut Transform)>();
        for (slot, mut tf) in q.iter_mut(host_app.world_mut()) {
            if *slot == PlayerSlot::P1 {
                tf.translation.x = 240.0;
            }
        }
    }
    // Host spawns an enemy bullet and emits combat VFX + SFX.
    host_app.world_mut().spawn((
        EnemyBullet {
            vel: Vec2::new(-300.0, 0.0),
            life: 1.0,
        },
        Sprite {
            custom_size: Some(Vec2::new(8.0, 3.0)),
            ..default()
        },
        Transform::from_xyz(260.0, 80.0, 15.0),
    ));
    host_app
        .world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .write(VfxEvent::Explosion {
            pos: Vec2::new(260.0, 80.0),
            radius: 32.0,
        });
    host_app
        .world_mut()
        .resource_mut::<Messages<Sfx>>()
        .write(Sfx::Rifle);
    host_app
        .world_mut()
        .resource_mut::<Messages<SfxAt>>()
        .write(SfxAt {
            sfx: Sfx::Explosion,
            at: Vec2::new(260.0, 80.0),
        });

    // Host activates checkpoint, kills PureEvil, triggers extraction, and moves PureEvil.
    for mut cp in host_app
        .world_mut()
        .query::<&mut Checkpoint>()
        .iter_mut(host_app.world_mut())
    {
        cp.activated = true;
    }
    for (mut pe, mut tf, mut vis) in host_app
        .world_mut()
        .query::<(&mut PureEvil, &mut Transform, &mut Visibility)>()
        .iter_mut(host_app.world_mut())
    {
        pe.alive = false;
        tf.translation.x = 460.0;
        *vis = Visibility::Hidden;
    }
    {
        let mut ex = host_app.world_mut().resource_mut::<ExtractionState>();
        ex.phase = ExtractionPhase::Called;
        ex.ready_players[0] = true;
        let mut st = host_app.world_mut().resource_mut::<MissionStats>();
        st.kills = 12;
        st.satan_killed = true;
    }

    // Host sends chat message.
    host_app
        .world_mut()
        .resource_mut::<NetSession>()
        .send_chat("BROFORCE ONLINE".into());

    let mut host_got_input = false;
    let mut client_got_vfx = false;
    let mut client_got_sfx = false;
    let mut client_got_sfx_at = false;
    for _ in 0..30 {
        step_both(&mut host_app, &mut client_app);
        let p2_in = *host_app
            .world()
            .resource::<CoopInputs<PlayerInput>>()
            .get(1);
        if p2_in.move_x > 0.5 && p2_in.fire_held {
            host_got_input = true;
        }
        if !client_app
            .world()
            .resource::<Messages<VfxEvent>>()
            .is_empty()
        {
            client_got_vfx = true;
        }
        if !client_app.world().resource::<Messages<Sfx>>().is_empty() {
            client_got_sfx = true;
        }
        if !client_app.world().resource::<Messages<SfxAt>>().is_empty() {
            client_got_sfx_at = true;
        }
    }
    assert!(host_got_input, "Host must receive Client P2 input");
    assert!(client_got_vfx, "Client must receive Host VfxEvent batch");
    assert!(client_got_sfx, "Client must receive Host Sfx batch");
    assert!(
        client_got_sfx_at,
        "Client must receive Host spatial SfxAt batch"
    );
    assert!(
        client_app
            .world()
            .resource::<NetSession>()
            .latest_world
            .as_ref()
            .is_some_and(|ws| ws.projectiles.len() == 1),
        "Client WorldSnapshot must contain Host projectile"
    );
    assert_eq!(
        client_app.world().resource::<TerrainGrid>().cells[4][5],
        7,
        "Client TerrainGrid must receive Host tile delta"
    );
    assert!(
        client_app
            .world()
            .resource::<NetSession>()
            .chat
            .entries
            .iter()
            .any(|e| e.text == "BROFORCE ONLINE"),
        "Client chat log must receive Host chat message"
    );
    // Client P1 interpolated toward Host's x = 240 and replicated exact body & gun frames.
    let mut p1_x = 0.0;
    let mut p1_rect = None;
    let mut p1_gun_rect = None;
    {
        let mut q = client_app
            .world_mut()
            .query_filtered::<(&PlayerSlot, &Transform, &Sprite), Without<GunVisual>>();
        for (slot, tf, sp) in q.iter(client_app.world()) {
            if *slot == PlayerSlot::P1 {
                p1_x = tf.translation.x;
                p1_rect = sp.rect;
            }
        }
        let mut gq = client_app
            .world_mut()
            .query_filtered::<(&PlayerSlot, &Sprite), With<GunVisual>>();
        for (slot, sp) in gq.iter(client_app.world()) {
            if *slot == PlayerSlot::P1 {
                p1_gun_rect = sp.rect;
            }
        }
    }
    assert!(
        p1_x > 200.0,
        "Client P1 transform must track Host snapshot, got x={p1_x}"
    );
    assert_eq!(
        p1_rect,
        Some(Rect::new(96.0, 32.0, 128.0, 64.0)),
        "Client must replicate Host exact body frame cell"
    );
    assert_eq!(
        p1_gun_rect,
        Some(Rect::new(64.0, 0.0, 96.0, 32.0)),
        "Client must replicate Host exact gun frame cell"
    );
    assert!(
        host_app
            .world()
            .resource::<NetSession>()
            .peer
            .as_ref()
            .unwrap()
            .connected_peers()
            .contains(&PeerId(1))
    );
    // Verify checkpoint activation, extraction state, stats, and PureEvil replication on Client.
    assert!(
        client_app
            .world_mut()
            .query::<&Checkpoint>()
            .iter(client_app.world())
            .next()
            .is_some_and(|cp| cp.activated),
        "Client Checkpoint must activate when Host activates it"
    );
    assert_eq!(
        client_app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Called
    );
    assert_eq!(client_app.world().resource::<MissionStats>().kills, 12);
    assert!(
        client_app
            .world_mut()
            .query::<&PureEvil>()
            .iter(client_app.world())
            .next()
            .is_some_and(|pe| !pe.alive),
        "Client PureEvil must mark dead when Host hides it"
    );

    // 3. Cross-screen transition: Host returns to World Map -> Client switches to GameScreen::Map!
    *host_app.world_mut().resource_mut::<GameScreen>() = GameScreen::Map;
    for _ in 0..20 {
        step_both(&mut host_app, &mut client_app);
        if *client_app.world().resource::<GameScreen>() == GameScreen::Map {
            break;
        }
    }
    assert_eq!(
        *client_app.world().resource::<GameScreen>(),
        GameScreen::Map,
        "Client must follow Host transition to World Map"
    );
}

#[test]
fn client_side_prediction_moves_immediately_and_reconciles_under_latency() {
    use super::predict::{
        PredictedState, reconcile_local_bro, step_predicted_bro, tick_visual_offset,
    };
    use platformer_core::net::InputHistory;

    // Flat solid floor on row 2 (y_top = 2*16 + 8 = 40.0), empty air above.
    let mut raw_terrain = vec![vec![0u8; 24]; 12];
    raw_terrain[2] = vec![1u8; 24];
    let lvl = LevelData {
        width: 24,
        height: 12,
        raw_terrain,
        raw_back: vec![vec![0; 24]; 12],
        ..default()
    };
    let grid = TerrainGrid::from_level(&lvl);

    let start = Vec2::new(64.0, 40.0);
    let mut pred = Some(PredictedState {
        pos: start,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
    });
    let mut visual_offset = Vec2::ZERO;
    let mut history: InputHistory<PlayerInput> = InputHistory::default();

    let run_right = PlayerInput {
        move_x: 1.0,
        ..default()
    };
    // Simulate 10 frames (~166 ms) of local running BEFORE Host responds!
    for _ in 0..10 {
        history.push(0.0166, run_right);
        step_predicted_bro(
            pred.as_mut().unwrap(),
            &grid,
            &run_right,
            110.0,
            290.0,
            0.0166,
        );
    }
    let predicted_after_10 = pred.unwrap().pos;
    assert!(
        predicted_after_10.x > start.x + 8.0,
        "Local bro must move immediately with 0ms latency, got x={}",
        predicted_after_10.x
    );
    assert!(
        pred.unwrap().grounded,
        "Predicted bro must stay grounded on floor"
    );

    // Host finally confirms up to seq 5 with a small 6 px bump (e.g. knockback/jitter).
    let mut auth = PredictedState {
        pos: start,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
    };
    for _ in 0..5 {
        step_predicted_bro(&mut auth, &grid, &run_right, 110.0, 290.0, 0.0166);
    }
    let auth_shifted = auth.pos - Vec2::new(6.0, 0.0);

    reconcile_local_bro(
        &mut pred,
        &mut visual_offset,
        &mut history,
        &grid,
        auth_shifted,
        auth.vel,
        auth.facing,
        auth.grounded,
        5,
        110.0,
        290.0,
    );
    assert_eq!(
        history.len(),
        5,
        "Inputs 1..=5 must be acknowledged and pruned"
    );
    assert!(
        visual_offset.length() > 3.0 && visual_offset.length() < 10.0,
        "Medium mismatch should be smoothly absorbed into visual_offset, got {visual_offset:?}"
    );
    // Visual position stays continuous at the moment of reconciliation!
    assert!(
        ((pred.unwrap().pos + visual_offset) - predicted_after_10).length() < 0.05,
        "Visual position must remain continuous across reconciliation"
    );
    // Visual offset decays smoothly toward zero over subsequent frames.
    let decayed = tick_visual_offset(visual_offset, 0.08);
    assert!(decayed.length() < visual_offset.length());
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
