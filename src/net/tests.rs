use std::thread;
use std::time::Duration;

use bevy::prelude::*;
use platformer_core::net::NetRole;

use crate::audio::{Sfx, SfxAt};
use crate::coop::{CoopInputs, CoopRoster, PlayerSlot};
use crate::doodads::{
    Checkpoint, DoodadSprites, EnemyBullet, Mook, MookExtra, MookGun, MookKind, MookParachute,
    PureEvil, spawn_mook_entity,
};
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{CampaignKind, CampaignState, LevelData};
use crate::menu::{GameScreen, MissionStats};
use crate::parallax::ParallaxCamera;
use crate::player::{GunVisual, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainDirty, TerrainGrid};
use crate::versus::VersusState;
use crate::vfx::VfxEvent;

use super::protocol::{
    ACTOR_BOSS, ACTOR_HELI, EnemyBatchMsg, EnemySnapshot, PROJ_KIND_BULLET, SpriteFrame,
    decode_terrain_grid_rle, encode_terrain_grid_rle,
};
use super::sync::NetClientMook;
use super::*;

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
        scene_gen: 3,
        snap_seq: 99,
        timestamp: 12.5,
        time_scale: 1.0,
        host_paused: false,
        cam_pos: Vec2::new(320.0, 170.0),
        players: vec![PlayerSnapshot {
            slot: 1,
            pos: Vec2::new(280.0, 128.0),
            vel: Vec2::new(90.0, 0.0),
            facing: -1,
            dead: false,
            grounded: true,
            visible: true,
            intro_pending: false,
            predictable: true,
            boarded_heli: false,
            special_ammo: 3,
            lives: 5,
            bro_id: 7,
            body_sheet: 1,
            gun_sheet: 2,
            gun_color_rgb: [255, 220, 180],
            body_frame: SpriteFrame {
                col: 4,
                row: 1,
                w: 32,
                h: 32,
            },
            gun_frame_rect: SpriteFrame {
                col: 2,
                row: 0,
                w: 64,
                h: 64,
            },
            gun_hidden: false,
            gun_offset_x: -3,
            gun_offset_y: 2,
            gun_rot_mrad: 120,
            gun_anim_frame: 3,
            jump_hold_ms: 85,
            run_speed: 110,
            jump_force: 290,
            jump_time_ms: 123,
            last_input_seq: 42,
        }],
        projectiles: vec![ProjectileSnapshot {
            kind: PROJ_KIND_BULLET,
            owner_slot: 1,
            tex_kind: super::protocol::PROJ_TEX_PLAYER_PROJ,
            pos: Vec2::new(310.0, 134.0),
            rot_mrad: 150,
            flip_x: false,
            size_x: 16,
            size_y: 16,
            frame_col: 2,
            frame_row: 0,
            frame_w: 16,
            frame_h: 16,
            color_rgb: [255, 230, 90],
        }],
        versus_round_over: false,
        versus_winner: -1,
        versus_is_draw: false,
        versus_round_timer: 4.5,
        versus_brodown_tied: 0b0101,
        versus_kills: [2, 1, 0, 0],
        versus_suicides: [0, 1, 0, 0],
        versus_wins: [1, 0, 0, 0],
    });
    assert_eq!(NetMsg::decode(&ws.encode()).unwrap(), ws);

    let enemies_msg = NetMsg::WorldEnemies(EnemyBatchMsg {
        scene_gen: 3,
        seq: 7,
        batch_idx: 0,
        batch_total: 1,
        enemies: vec![EnemySnapshot {
            net_id: 101,
            kind: MookKind::BigGuy.to_u8(),
            pos: Vec2::new(400.0, 128.0),
            flip_x: true,
            body_frame: SpriteFrame {
                col: 3,
                row: 0,
                w: 36,
                h: 32,
            },
            has_gun: true,
            gun_dx: 4,
            gun_dy: -1,
            gun_flip_x: true,
            gun_visible: true,
            gun_frame: SpriteFrame {
                col: 1,
                row: 0,
                w: 36,
                h: 32,
            },
            has_parachute: true,
            para_dx: 0,
            para_dy: 14,
            para_visible: true,
        }],
    });
    assert_eq!(NetMsg::decode(&enemies_msg.encode()).unwrap(), enemies_msg);

    let despawn_msg = NetMsg::EntityDespawn {
        scene_gen: 3,
        ids: vec![101, 102],
    };
    assert_eq!(NetMsg::decode(&despawn_msg.encode()).unwrap(), despawn_msg);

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

    let actors_msg = NetMsg::WorldActors {
        scene_gen: 3,
        seq: 12,
        actors: vec![
            ActorSnapshot {
                family: ACTOR_BOSS,
                net_id: 0x4060_0001,
                pos: Vec2::new(520.0, 144.0),
                rot_mrad: -120,
                flip_x: true,
                visible: true,
                frame: SpriteFrame {
                    col: 2,
                    row: 1,
                    w: 64,
                    h: 64,
                },
                extra: 0,
                ladder_px: 0,
            },
            ActorSnapshot {
                family: ACTOR_HELI,
                net_id: 0x4070_0001,
                pos: Vec2::new(640.0, 210.0),
                rot_mrad: 45,
                flip_x: false,
                visible: true,
                frame: SpriteFrame::default(),
                extra: 0x16,
                ladder_px: -12,
            },
        ],
    };
    assert_eq!(NetMsg::decode(&actors_msg.encode()).unwrap(), actors_msg);

    let flow_msg = NetMsg::LevelFlow(LevelFlowState {
        scene_gen: 2,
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

    let scene_msg = NetMsg::SceneStart(SceneStartMsg {
        session_id: 3,
        scene_gen: 5,
        screen_code: 3,
        campaign_kind: 0,
        versus_kind: 0,
        level_index: 4,
        restart_gen: 2,
        joined_mask: 0b0101,
        level_seed: 987_654,
        restart_point: Some((42, 10)),
        selected_bros: [0, 1, 2, 3],
    });
    assert_eq!(NetMsg::decode(&scene_msg.encode()).unwrap(), scene_msg);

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
        app.insert_resource(Time::<Virtual>::default());
        app.insert_resource(Time::<Real>::default());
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
        app.insert_resource(OneWayPlatforms::default());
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
            Visibility::Inherited,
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
            Visibility::Inherited,
        ));
        let dummy_flag = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((
            Checkpoint {
                cell: Vec2::new(300.0, 64.0),
                is_final: false,
                is_super: false,
                drop: None,
                activated: false,
                rise: 0.0,
                anim_time: 0.0,
                flag: dummy_flag,
            },
            Transform::from_xyz(300.0, 64.0, 0.0),
        ));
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
                net_client_apply_pending_terrain,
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
        h.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<Real>>()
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

    // Clear the initial `SceneStart` `fail.restart` flag (headless harness has no `restart_level`).
    client_app.world_mut().resource_mut::<MissionFail>().restart = false;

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
    for _ in 0..35 {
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

    // 3. Host pausing and resuming must NEVER kick Client to MainMenu or trigger `fail.restart`.
    *host_app.world_mut().resource_mut::<GameScreen>() = GameScreen::Paused;
    for _ in 0..10 {
        step_both(&mut host_app, &mut client_app);
    }
    assert_eq!(
        *client_app.world().resource::<GameScreen>(),
        GameScreen::Playing,
        "Host pausing must not kick Client to MainMenu"
    );
    *host_app.world_mut().resource_mut::<GameScreen>() = GameScreen::Playing;
    for _ in 0..10 {
        step_both(&mut host_app, &mut client_app);
    }
    assert!(
        !client_app.world().resource::<MissionFail>().restart,
        "Host unpausing must not trigger level reload on Client"
    );

    // 4. Cross-screen transition: Host returns to World Map -> Client switches to GameScreen::Map!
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
fn mook_net_id_despawn_in_middle_keeps_other_mooks_intact_with_zero_floating_guns() {
    let mut host_app = App::new();
    let mut client_app = App::new();

    let mut host_net = NetSession::default();
    let host_addr = host_net.start_host(0).expect("bind host");
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", host_addr.port()))
        .expect("bind client");

    let setup = |app: &mut App, net: NetSession| {
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Time::<Virtual>::default());
        app.insert_resource(Time::<Real>::default());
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
        app.insert_resource(OneWayPlatforms::default());
        app.insert_resource(DoodadSprites::default());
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
            .spawn((ParallaxCamera, Transform::from_xyz(150.0, 100.0, 0.0)));
        app.add_systems(
            Update,
            (
                net_poll_and_dispatch,
                net_client_apply_pending_terrain,
                net_host_scene_sync,
                net_host_broadcast,
                net_client_apply,
            )
                .chain(),
        );
    };
    setup(&mut host_app, host_net);
    setup(&mut client_app, client_net);

    // Spawn 3 distinct Mooks on Host (including a parachute and a 36x32 BigGuy)
    // AND spawn an unrelated local Mook on Client that MUST be purged!
    let ds = DoodadSprites::default();
    let host_m0 = {
        let mut cmds = host_app.world_mut().commands();
        let e = spawn_mook_entity(
            &mut cmds,
            &ds,
            Vec2::new(100.0, 64.0),
            MookKind::Regular,
            true,
            false,
        );
        host_app.world_mut().flush();
        e
    };
    let host_m1 = {
        let mut cmds = host_app.world_mut().commands();
        let e = spawn_mook_entity(
            &mut cmds,
            &ds,
            Vec2::new(200.0, 64.0),
            MookKind::BigGuy,
            false,
            false,
        );
        host_app.world_mut().flush();
        e
    };
    let _host_m2 = {
        let mut cmds = host_app.world_mut().commands();
        let e = spawn_mook_entity(
            &mut cmds,
            &ds,
            Vec2::new(300.0, 64.0),
            MookKind::Dog,
            false,
            false,
        );
        host_app.world_mut().flush();
        e
    };
    {
        let mut cmds = client_app.world_mut().commands();
        let _ = spawn_mook_entity(
            &mut cmds,
            &ds,
            Vec2::new(50.0, 64.0),
            MookKind::Regular,
            true,
            false,
        );
        client_app.world_mut().flush();
    }

    let step = |h: &mut App, c: &mut App| {
        h.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.update();
        h.update();
        thread::sleep(Duration::from_millis(4));
    };

    for _ in 0..40 {
        step(&mut host_app, &mut client_app);
        client_app.world_mut().resource_mut::<MissionFail>().restart = false;
        if client_app
            .world()
            .resource::<NetSession>()
            .client_mooks
            .len()
            == 3
        {
            break;
        }
    }
    assert_eq!(
        client_app
            .world()
            .resource::<NetSession>()
            .client_mooks
            .len(),
        3,
        "Client must replicate all 3 Host Mooks by NetId"
    );
    // Client must have purged locally pre-spawned `Mook`/`MookGun`/`MookParachute` entities.
    assert_eq!(
        client_app
            .world_mut()
            .query::<&MookGun>()
            .iter(client_app.world())
            .count(),
        0,
        "Client must have zero orphaned local MookGun entities"
    );
    assert_eq!(
        client_app
            .world_mut()
            .query::<&MookParachute>()
            .iter(client_app.world())
            .count(),
        0,
        "Client must have zero orphaned local MookParachute entities"
    );

    // Kill and despawn Mook #0 (with gun + parachute) on Host, and move BigGuy (#1) right.
    let m0_gun = host_app.world().get::<Mook>(host_m0).unwrap().gun;
    let m0_para = host_app
        .world()
        .get::<MookExtra>(host_m0)
        .unwrap()
        .parachute;
    let m1_nid = host_app.world().get::<NetId>(host_m1).unwrap().0;
    host_app.world_mut().despawn(host_m0);
    host_app.world_mut().despawn(m0_gun);
    if let Some(p) = m0_para {
        host_app.world_mut().despawn(p);
    }
    host_app
        .world_mut()
        .get_mut::<Transform>(host_m1)
        .unwrap()
        .translation
        .x = 260.0;

    for _ in 0..30 {
        step(&mut host_app, &mut client_app);
    }
    let client_net = client_app.world().resource::<NetSession>();
    assert_eq!(
        client_net.client_mooks.len(),
        2,
        "Despawning Mook #0 on Host must remove it and its gun/parachute on Client"
    );
    let big_vis = client_net
        .client_mooks
        .get(&m1_nid)
        .copied()
        .expect("BigGuy NetId must survive Mook #0 death unchanged");
    assert_eq!(big_vis.kind, MookKind::BigGuy.to_u8());
    let big_x = client_app
        .world()
        .get::<Transform>(big_vis.body)
        .unwrap()
        .translation
        .x;
    assert!(
        big_x > 240.0,
        "BigGuy must smoothly track its own Host coordinates, got x={big_x}"
    );
    // Count total `NetClientMook` visual entities on Client: 2 surviving Mooks * (body + gun) = 4 (no floating parachute!).
    let visual_count = client_app
        .world_mut()
        .query::<&NetClientMook>()
        .iter(client_app.world())
        .count();
    assert_eq!(
        visual_count, 4,
        "Only surviving Mooks' body+gun sprites should exist (zero floating corpses/guns/parachutes)"
    );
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
fn net_session_stop_clears_stale_lobby_and_view_and_pending_terrain_waits_for_restart() {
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

    // Verify `pending_terrain_full` waits while `fail.restart == true` and applies once cleared.
    let mut app = App::new();
    let empty_lvl = LevelData {
        width: 8,
        height: 6,
        raw_terrain: vec![vec![1; 8]; 6],
        raw_back: vec![vec![0; 8]; 6],
        ..default()
    };
    app.insert_resource(TerrainGrid::from_level(&empty_lvl));
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(MissionFail {
        restart: true,
        ..default()
    });
    let mut carved = vec![vec![1u8; 8]; 6];
    carved[2][3] = 0;
    let client_net = NetSession {
        role: NetRole::Client,
        active_scene_gen: 4,
        pending_terrain_full: Some(PendingTerrainFull {
            scene_gen: 4,
            width: 8,
            height: 6,
            rle: encode_terrain_grid_rle(&carved),
            rolled: vec![],
        }),
        ..Default::default()
    };
    app.insert_resource(client_net);
    app.add_systems(Update, net_client_apply_pending_terrain);

    // While `fail.restart == true`, pending terrain must stay buffered!
    app.update();
    assert_eq!(app.world().resource::<TerrainGrid>().cells[2][3], 1);
    assert!(
        app.world()
            .resource::<NetSession>()
            .pending_terrain_full
            .is_some()
    );

    // Once `restart_level` clears `fail.restart`, pending terrain applies immediately!
    app.world_mut().resource_mut::<MissionFail>().restart = false;
    app.update();
    assert_eq!(app.world().resource::<TerrainGrid>().cells[2][3], 0);
    assert!(app.world().resource::<TerrainDirty>().0);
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

#[test]
fn round2_hud_lives_sprite_and_stale_mook_culling_and_no_despawn_resurrection() {
    use crate::assets::HudSprites;
    use crate::hud::HudLivesText;

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(Time::<Real>::default());
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(OneWayPlatforms::default());
    let mut images = Assets::<Image>::default();
    let lives_handles: Vec<Handle<Image>> = (0..10).map(|_| images.add(Image::default())).collect();
    let expected_lives_4 = lives_handles[4].clone();
    let hs = HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        lives: lives_handles,
        white: Handle::default(),
    };
    app.insert_resource(hs);
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
    app.world_mut().spawn((
        Player::standing(Vec2::new(64.0, 64.0)),
        PlayerSlot::P2,
        PlayerLife::default(),
        Sprite::default(),
        Transform::from_xyz(64.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
        Visibility::Inherited,
    ));
    let lives_entity = app
        .world_mut()
        .spawn((HudLivesText, PlayerSlot::P2, Sprite::default()))
        .id();

    let mut net = NetSession {
        role: NetRole::Client,
        local_slot: 1,
        active_scene_gen: 2,
        clock: 10.0,
        last_world_received_at: 10.0,
        client_mooks_cleared_gen: 2,
        ..Default::default()
    };
    let snap = PlayerSnapshot {
        slot: 1,
        pos: Vec2::new(64.0, 64.0),
        vel: Vec2::ZERO,
        facing: 1,
        dead: false,
        grounded: true,
        visible: true,
        intro_pending: false,
        predictable: false,
        boarded_heli: false,
        special_ammo: 3,
        lives: 4,
        bro_id: 0,
        body_sheet: 0,
        gun_sheet: 0,
        gun_color_rgb: [255, 255, 255],
        body_frame: SpriteFrame {
            col: 0,
            row: 0,
            w: 32,
            h: 32,
        },
        gun_frame_rect: SpriteFrame {
            col: 0,
            row: 0,
            w: 32,
            h: 32,
        },
        gun_hidden: false,
        gun_offset_x: 0,
        gun_offset_y: 0,
        gun_rot_mrad: 0,
        gun_anim_frame: 0,
        jump_hold_ms: 0,
        run_speed: 110,
        jump_force: 290,
        jump_time_ms: 123,
        last_input_seq: 1,
    };
    net.latest_world = Some(WorldSnapshot {
        scene_gen: 2,
        snap_seq: 1,
        timestamp: 10.0,
        time_scale: 1.0,
        host_paused: false,
        cam_pos: Vec2::ZERO,
        players: vec![snap],
        projectiles: vec![],
        versus_round_over: false,
        versus_winner: -1,
        versus_is_draw: false,
        versus_round_timer: 0.0,
        versus_brodown_tied: 0,
        versus_kills: [0; 4],
        versus_suicides: [0; 4],
        versus_wins: [0; 4],
    });
    let mk_enemy = |id: u32| EnemySnapshot {
        net_id: id,
        kind: MookKind::Regular.to_u8(),
        pos: Vec2::new(120.0, 64.0),
        flip_x: false,
        body_frame: SpriteFrame {
            col: 0,
            row: 0,
            w: 32,
            h: 32,
        },
        has_gun: true,
        gun_dx: 2,
        gun_dy: 0,
        gun_flip_x: false,
        gun_visible: true,
        gun_frame: SpriteFrame {
            col: 0,
            row: 0,
            w: 32,
            h: 32,
        },
        has_parachute: false,
        para_dx: 0,
        para_dy: 0,
        para_visible: false,
    };
    // Enemy 50 arrived at t=10.0; Enemy 51 is already in `client_despawned_ids`.
    net.latest_enemies.insert(50, (mk_enemy(50), 10.0));
    net.client_despawned_ids.insert(51);
    net.latest_enemies.insert(51, (mk_enemy(51), 10.0));
    app.insert_resource(net);
    app.add_systems(Update, net_client_apply);

    // Tick 1: HudLivesText Sprite swaps to lives[4], enemy 50 spawns, despawned enemy 51 does NOT resurrect!
    app.update();
    assert_eq!(
        app.world().get::<Sprite>(lives_entity).unwrap().image,
        expected_lives_4,
        "Client HudLivesText Sprite must update to Host lives digit"
    );
    assert!(
        app.world()
            .resource::<NetSession>()
            .client_mooks
            .contains_key(&50)
    );
    assert!(
        !app.world()
            .resource::<NetSession>()
            .client_mooks
            .contains_key(&51),
        "Despawned Mook NetId must never resurrect from delayed WorldEnemies"
    );

    // Advance Client clock by 2.0s WITHOUT any new network packet for enemy 50 -> must cull!
    app.world_mut().resource_mut::<NetSession>().clock = 12.0;
    app.update();
    assert!(
        !app.world()
            .resource::<NetSession>()
            .client_mooks
            .contains_key(&50),
        "Stale Mook unseen for >1.5s must be culled even when net_client_apply runs every frame"
    );
}

#[test]
fn round2_world_actor_despawn_rolled_propane_and_host_pause_freeze() {
    use crate::terrain::Rolled;

    let mut host_app = App::new();
    let mut client_app = App::new();
    let mut host_net = NetSession::default();
    let host_addr = host_net.start_host(0).expect("bind host");
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", host_addr.port()))
        .expect("bind client");

    let setup = |app: &mut App, net: NetSession| {
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Time::<Virtual>::default());
        app.insert_resource(Time::<Real>::default());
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
        app.insert_resource(OneWayPlatforms::default());
        let mut raw_terrain = vec![vec![0u8; 16]; 10];
        raw_terrain[2] = vec![1u8; 16];
        raw_terrain[3][6] = 28; // propane tank
        let lvl = LevelData {
            width: 16,
            height: 10,
            raw_terrain,
            raw_back: vec![vec![0; 16]; 10],
            ..default()
        };
        app.insert_resource(TerrainGrid::from_level(&lvl));
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(net);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(128.0, 80.0, 0.0)));
        app.world_mut().spawn((
            Player::standing(Vec2::new(64.0, 40.0)),
            PlayerSlot::P2,
            PlayerLife::default(),
            Sprite::default(),
            Transform::from_xyz(64.0, 40.0 + SPRITE_OFFSET_Y, 0.0),
            Visibility::Inherited,
        ));
        app.world_mut().spawn((
            PureEvil {
                health: 1,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(160.0, 48.0, 0.0),
            Visibility::Inherited,
        ));
        app.add_systems(
            Update,
            (
                net_poll_and_dispatch,
                net_client_apply_pending_terrain,
                net_apply_inputs,
                net_host_scene_sync,
                net_host_broadcast,
                net_host_world_broadcast,
                net_client_apply,
                net_client_apply_world,
            )
                .chain(),
        );
    };
    setup(&mut host_app, host_net);
    setup(&mut client_app, client_net);

    let step = |h: &mut App, c: &mut App| {
        h.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.update();
        h.update();
        thread::sleep(Duration::from_millis(4));
    };

    for _ in 0..40 {
        step(&mut host_app, &mut client_app);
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
            && client_app.world().resource::<NetSession>().active_scene_gen > 0
        {
            break;
        }
    }
    client_app.world_mut().resource_mut::<MissionFail>().restart = false;
    // Run 3 ticks so Host & Client bind deterministic NetIds after SceneStart.
    for _ in 0..5 {
        step(&mut host_app, &mut client_app);
    }

    // 1. Host rotates propane tank (`grid.rolled`) and despawns PureEvil -> Client must sync both!
    host_app
        .world_mut()
        .resource_mut::<TerrainGrid>()
        .rolled
        .insert(
            (6, 3),
            Rolled {
                variant: 1,
                turns: -1,
            },
        );
    let host_evil = host_app
        .world_mut()
        .query_filtered::<Entity, With<PureEvil>>()
        .iter(host_app.world())
        .next()
        .unwrap();
    host_app.world_mut().despawn(host_evil);

    for _ in 0..30 {
        step(&mut host_app, &mut client_app);
    }
    assert_eq!(
        client_app
            .world()
            .resource::<TerrainGrid>()
            .rolled
            .get(&(6, 3)),
        Some(&Rolled {
            variant: 1,
            turns: -1
        }),
        "Client must receive Host rolled propane orientation delta"
    );
    assert_eq!(
        client_app
            .world_mut()
            .query::<&PureEvil>()
            .iter(client_app.world())
            .count(),
        0,
        "Client must despawn PureEvil when Host destroys it"
    );

    // 2. Host enters `Paused` -> Client receives `host_paused = true` and freezes prediction!
    *host_app.world_mut().resource_mut::<GameScreen>() = GameScreen::Paused;
    client_app.world_mut().resource_mut::<PlayerInput>().move_x = 1.0;
    for _ in 0..25 {
        step(&mut host_app, &mut client_app);
    }
    let cnet = client_app.world().resource::<NetSession>();
    assert!(cnet.host_paused, "Client must observe Host pause flag");
    assert!(
        cnet.pred_state.is_none(),
        "Client prediction must stay frozen while Host is paused"
    );
    assert_eq!(
        cnet.input_history.len(),
        0,
        "Client input history must stay cleared while Host is paused"
    );
}

#[test]
fn round2_helicopter_signed_ladder_and_rotor_visual_sync() {
    use crate::extraction::{ExtractionSprites, HeliOrder};
    use crate::helicopter::{Helicopter, spawn_helicopter};

    let mut world = World::new();
    let lvl = LevelData {
        width: 16,
        height: 10,
        raw_terrain: vec![vec![0u8; 16]; 10],
        raw_back: vec![vec![0u8; 16]; 10],
        ..default()
    };
    let grid = TerrainGrid::from_level(&lvl);
    let sp = ExtractionSprites::default();
    let entity = {
        let mut cmds = world.commands();
        let e = spawn_helicopter(
            &mut cmds,
            &sp,
            &grid,
            HeliOrder {
                pickup: Vec2::new(128.0, 64.0),
                delay: 0.0,
                fake: false,
            },
            true,
        );
        world.flush();
        e
    };

    let mut heli = world.get_mut::<Helicopter>(entity).unwrap();
    heli.ladder = -12.0;
    let flags = heli.net_pack_flags();
    heli.ladder = 3.0;
    heli.net_apply_visual(-12.0, flags | 0x10, 0.05);
    assert!(
        (heli.ladder - (-12.0)).abs() < 1e-4,
        "Helicopter signed ladder_px (-12) must not be clamped to 0..1"
    );
    assert_eq!(
        heli.net_pack_flags() & 0x10,
        0x10,
        "Helicopter bloody flag must round-trip"
    );
}

#[test]
fn round3_late_joiner_despawns_actors_destroyed_before_first_client_connects() {
    let mut host_app = App::new();
    let mut client_app = App::new();
    let mut host_net = NetSession::default();
    let host_addr = host_net.start_host(0).expect("bind host");

    let setup = |app: &mut App, net: NetSession| {
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Time::<Virtual>::default());
        app.insert_resource(Time::<Real>::default());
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
        app.insert_resource(CoopRoster::with_players(1, 1));
        app.insert_resource(CoopInputs::<PlayerInput>::default());
        app.insert_resource(PlayerInput::default());
        app.insert_resource(OneWayPlatforms::default());
        let lvl = LevelData {
            width: 16,
            height: 10,
            raw_terrain: vec![vec![0u8; 16]; 10],
            raw_back: vec![vec![0; 16]; 10],
            ..default()
        };
        app.insert_resource(TerrainGrid::from_level(&lvl));
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(net);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(128.0, 80.0, 0.0)));
        app.world_mut().spawn((
            PureEvil {
                health: 1,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            Sprite::default(),
            Transform::from_xyz(200.0, 48.0, 0.0),
            Visibility::Inherited,
        ));
        app.add_systems(
            Update,
            (
                net_poll_and_dispatch,
                net_client_apply_pending_terrain,
                net_host_scene_sync,
                net_host_broadcast,
                net_host_world_broadcast,
                net_client_apply,
                net_client_apply_world,
            )
                .chain(),
        );
    };
    setup(&mut host_app, host_net);

    // 1. Host runs alone (zero clients connected!), binds actors, and destroys PureEvil BEFORE anyone joins.
    for _ in 0..4 {
        host_app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        host_app.update();
    }
    let host_evil = host_app
        .world_mut()
        .query_filtered::<Entity, With<PureEvil>>()
        .iter(host_app.world())
        .next()
        .unwrap();
    host_app.world_mut().despawn(host_evil);
    for _ in 0..3 {
        host_app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        host_app.update();
    }
    assert!(
        !host_app
            .world()
            .resource::<NetSession>()
            .host_despawned_actor_ids
            .is_empty(),
        "Host must record destroyed actor IDs even with 0 connected clients"
    );

    // 2. First Client late-joins AFTER PureEvil was already destroyed -> must despawn it cleanly!
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", host_addr.port()))
        .expect("bind client");
    setup(&mut client_app, client_net);

    for _ in 0..40 {
        host_app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        client_app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        client_app.update();
        host_app.update();
        client_app.world_mut().resource_mut::<MissionFail>().restart = false;
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(
        client_app
            .world_mut()
            .query::<&PureEvil>()
            .iter(client_app.world())
            .count(),
        0,
        "Late-joining Client must despawn actors destroyed before first client connected"
    );
}

#[test]
fn round3_world_actors_36_cap_and_hero_select_sync_round_trip() {
    use super::protocol::MAX_WORLD_ACTORS;

    let mut actors = Vec::with_capacity(MAX_WORLD_ACTORS);
    for i in 0..MAX_WORLD_ACTORS {
        actors.push(ActorSnapshot {
            family: if i + 1 == MAX_WORLD_ACTORS {
                ACTOR_HELI
            } else {
                ACTOR_BOSS
            },
            net_id: 0x4000_0000 + i as u32 + 1,
            pos: Vec2::new(i as f32 * 16.0, 64.0),
            rot_mrad: 0,
            flip_x: false,
            visible: true,
            frame: SpriteFrame::default(),
            extra: 0,
            ladder_px: if i + 1 == MAX_WORLD_ACTORS { -10 } else { 0 },
        });
    }
    let msg = NetMsg::WorldActors {
        scene_gen: 5,
        seq: 77,
        actors: actors.clone(),
    };
    let NetMsg::WorldActors {
        actors: decoded_actors,
        ..
    } = NetMsg::decode(&msg.encode()).unwrap()
    else {
        panic!("expected WorldActors");
    };
    assert_eq!(
        decoded_actors.len(),
        MAX_WORLD_ACTORS,
        "All 36 WorldActors including tail priority helicopter must round-trip without 32-cap truncation"
    );
    assert_eq!(decoded_actors.last().unwrap().family, ACTOR_HELI);
    assert_eq!(decoded_actors.last().unwrap().ladder_px, -10);

    let hs_msg = NetMsg::HeroSelectSync {
        pool: [0, 5, 12, 19, 27, 41],
        cursor: [0, 2, 4, 1],
        locked_mask: 0b0101,
    };
    assert_eq!(NetMsg::decode(&hs_msg.encode()).unwrap(), hs_msg);

    let corpse_msg = NetMsg::CorpseSpawn(vec![super::protocol::CorpseSpawnEvent {
        kind: MookKind::BigGuy.to_u8(),
        headless: true,
        pos: Vec2::new(180.0, 64.0),
        vel: Vec2::new(140.0, 95.0),
        facing: -1,
    }]);
    assert_eq!(NetMsg::decode(&corpse_msg.encode()).unwrap(), corpse_msg);
}

#[test]
fn r3_backlog_corpses_dynamic_ammo_and_tank_turret_replicate_to_client() {
    use crate::ammo_box::{AmmoBox, SupplyDrop};
    use crate::beheading::Victim;
    use crate::doodads::{MookCorpse, spawn_mook_corpse};
    use crate::exit_portal::ExitPortal;
    use crate::vehicles::tanks::{MookTank, TankKind};

    // 1. MookTank hull/turret/hurt state & ExitPortal open/blood round-trip cleanly.
    let mut tank = MookTank::new(TankKind::Rocket, (10, 4), Vec2::new(160.0, 64.0));
    tank.dead = true;
    tank.facing = 1.0;
    let (extra, frame_signed) = tank.net_pack_state();
    let mut client_tank = MookTank::new(TankKind::Rocket, (10, 4), Vec2::new(160.0, 64.0));
    client_tank.net_apply_state(extra, frame_signed, Vec2::new(220.0, 85.0));
    assert!(client_tank.dead);
    assert!((client_tank.feet.x - 220.0).abs() < 0.01);

    let mut portal = ExitPortal::default();
    portal.net_apply_state(0b11, 80, 0.25);
    assert!(portal.is_open());
    assert_eq!(portal.net_pack_state(), (0b11, 80));

    // 2. Host spawns a MookCorpse + mid-level AmmoBox -> Client spawns both cleanly!
    let mut host_app = App::new();
    let mut client_app = App::new();
    let mut host_net = NetSession::default();
    let host_addr = host_net.start_host(0).expect("bind host");
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", host_addr.port()))
        .expect("bind client");

    let setup = |app: &mut App, net: NetSession| {
        app.insert_resource(Time::<()>::default());
        app.insert_resource(Time::<Virtual>::default());
        app.insert_resource(Time::<Real>::default());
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
        app.insert_resource(OneWayPlatforms::default());
        app.insert_resource(DoodadSprites::default());
        let lvl = LevelData {
            width: 16,
            height: 10,
            raw_terrain: vec![vec![0u8; 16]; 10],
            raw_back: vec![vec![0; 16]; 10],
            ..default()
        };
        app.insert_resource(TerrainGrid::from_level(&lvl));
        app.insert_resource(TerrainDirty::default());
        app.insert_resource(net);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(128.0, 80.0, 0.0)));
        app.add_systems(
            Update,
            (
                net_poll_and_dispatch,
                net_client_apply_pending_terrain,
                net_host_scene_sync,
                net_host_broadcast,
                net_host_world_broadcast,
                net_client_apply,
                net_client_apply_world,
                net_client_apply_dynamic_actors,
            )
                .chain(),
        );
    };
    setup(&mut host_app, host_net);
    setup(&mut client_app, client_net);

    let step = |h: &mut App, c: &mut App| {
        h.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(20));
        c.update();
        h.update();
        thread::sleep(Duration::from_millis(4));
    };

    for _ in 0..35 {
        step(&mut host_app, &mut client_app);
        if host_app
            .world()
            .resource::<NetSession>()
            .lobby
            .player_count()
            == 2
            && client_app.world().resource::<NetSession>().active_scene_gen > 0
        {
            break;
        }
    }
    client_app.world_mut().resource_mut::<MissionFail>().restart = false;
    for _ in 0..4 {
        step(&mut host_app, &mut client_app);
    }

    // Host spawns a MookCorpse and a dynamic mid-level AmmoBox.
    let ds = DoodadSprites::default();
    {
        let mut cmds = host_app.world_mut().commands();
        let _ = spawn_mook_corpse(
            &mut cmds,
            Some(&ds),
            Vec2::new(140.0, 64.0),
            Vec2::new(90.0, 120.0),
            1.0,
            Victim::from(MookKind::Regular),
            None,
        );
        host_app.world_mut().flush();
    }
    let ammo_e = host_app
        .world_mut()
        .spawn((
            AmmoBox::test_stub(SupplyDrop::Airstrike, Vec2::new(180.0, 72.0)),
            Sprite::default(),
            Transform::from_xyz(180.0, 72.0, -87.0),
            Visibility::Inherited,
        ))
        .id();

    for _ in 0..30 {
        step(&mut host_app, &mut client_app);
    }
    assert_eq!(
        client_app
            .world_mut()
            .query::<&MookCorpse>()
            .iter(client_app.world())
            .count(),
        1,
        "Client must spawn cosmetic MookCorpse matching Host's killed Mook"
    );
    assert_eq!(
        client_app
            .world_mut()
            .query::<&super::world::NetClientDynamicActor>()
            .iter(client_app.world())
            .count(),
        1,
        "Client must dynamically spawn mid-level Host AmmoBox"
    );

    // Host picks up (despawns) the AmmoBox -> Client must despawn it cleanly!
    host_app.world_mut().despawn(ammo_e);
    for _ in 0..25 {
        step(&mut host_app, &mut client_app);
    }
    assert_eq!(
        client_app
            .world_mut()
            .query::<&super::world::NetClientDynamicActor>()
            .iter(client_app.world())
            .count(),
        0,
        "Client must despawn dynamic AmmoBox when picked up on Host"
    );
}

fn empty_test_grid(width: usize, height: usize) -> TerrainGrid {
    TerrainGrid::from_level(&LevelData {
        width,
        height,
        raw_terrain: vec![vec![0u8; width]; height],
        raw_back: vec![vec![0; width]; height],
        ..default()
    })
}

fn stub_hud_sprites(white: Handle<Image>) -> crate::assets::HudSprites {
    crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: Handle::default(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        lives: Vec::new(),
        white,
    }
}

#[test]
fn p2_client_can_push_and_roll_barrels_and_propane() {
    use crate::coop::{CoopInputs, PlayerSlot};
    use crate::doodads::update_rolling_barrels;
    use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
    use crate::terrain::{BarrelPushState, RollingBarrel, TerrainDirty, TerrainGrid};

    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<BarrelPushState>()
        .init_resource::<TerrainDirty>()
        .insert_resource(PlayerInput::default()) // P1 idle!
        .insert_resource(CoopInputs::<PlayerInput>::default());

    let mut grid = empty_test_grid(12, 8);
    grid.cells[1].fill(1); // solid floor
    grid.cells[2][5] = 16; // red barrel at col=5, row=2
    grid.cells[2][8] = 17; // propane tank at col=8, row=2
    app.insert_resource(grid);
    app.add_systems(Update, update_rolling_barrels);

    // P1 stands far left doing nothing.
    let mut p1_pl = Player::standing(Vec2::new(32.0, 24.0));
    p1_pl.grounded = true;
    app.world_mut().spawn((
        PlayerSlot::P1,
        p1_pl,
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Transform::from_xyz(32.0, 24.0 + SPRITE_OFFSET_Y, -90.0),
    ));
    // P2 stands right next to the red barrel at col=5 (x=80) and pushes right.
    let mut p2_pl = Player::standing(Vec2::new(68.0, 24.0));
    p2_pl.grounded = true;
    let p2 = app
        .world_mut()
        .spawn((
            PlayerSlot::P2,
            p2_pl,
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Transform::from_xyz(68.0, 24.0 + SPRITE_OFFSET_Y, -90.0),
        ))
        .id();
    app.world_mut()
        .resource_mut::<CoopInputs<PlayerInput>>()
        .get_mut(1)
        .move_x = 1.0;

    for _ in 0..12 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[2][5],
        0,
        "P2 pushing right must roll the red barrel off cell (5, 2)"
    );
    assert!(
        app.world_mut()
            .query::<&RollingBarrel>()
            .iter(app.world())
            .count()
            >= 1,
        "P2 push must spawn a RollingBarrel entity"
    );

    // Now move P2 next to the propane tank at col=8 (x=128) and push right.
    app.world_mut()
        .entity_mut(p2)
        .get_mut::<Transform>()
        .unwrap()
        .translation
        .x = 116.0;
    for _ in 0..12 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[2][8],
        0,
        "P2 pushing right must also roll propane tank off cell (8, 2)"
    );
}

#[test]
fn terrorcopter_and_boss_hp_bar_replicate_to_client_until_death() {
    use crate::enemies::{
        BossHpBarFill, BossHpBarRoot, KopterPhase, Terrorcopter, TerrorcopterMainRotor,
        TerrorcopterTailRotor, sync_terrorcopter_visuals, update_vehicles_and_bosses,
    };
    use crate::flow::MissionFail;
    use crate::level::{CampaignKind, CampaignState};
    use crate::menu::GameScreen;
    use crate::parallax::ParallaxCamera;
    use crate::player::{EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife};
    use crate::versus::VersusState;

    let mut host = App::new();
    let mut client = App::new();
    for app in [&mut host, &mut client] {
        app.init_resource::<Time<Real>>()
            .init_resource::<Time<Virtual>>()
            .init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .insert_resource(GameScreen::Playing)
            .insert_resource(CampaignState::default())
            .insert_resource(CampaignKind::WorldMap)
            .insert_resource(VersusState::default())
            .insert_resource(MissionFail::default())
            .insert_resource(empty_test_grid(32, 16))
            .add_message::<Explosion>()
            .add_message::<EnemyExplosion>();
        let white = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.insert_resource(stub_hud_sprites(white));
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(160.0, 120.0, 0.0)));
    }
    let mut host_net = NetSession::default();
    let addr = host_net.start_host(0).expect("host bind");
    host.insert_resource(host_net);
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", addr.port()))
        .expect("client connect");
    client.insert_resource(client_net);

    host.add_systems(
        Update,
        (
            net_poll_and_dispatch,
            net_host_scene_sync,
            update_vehicles_and_bosses,
            net_host_world_broadcast,
            net_host_broadcast_overlays,
        )
            .chain(),
    );
    client.add_systems(
        Update,
        (
            net_poll_and_dispatch,
            net_client_apply_dynamic_actors,
            sync_terrorcopter_visuals,
            net_client_apply_overlays,
        )
            .chain(),
    );

    // Spawn identical Terrorcopter + rotors on Host and Client, plus P2 near it on Host.
    let spawn_kopter = |app: &mut App| -> (Entity, Entity, Entity) {
        let mut main_r = Entity::PLACEHOLDER;
        let mut tail_r = Entity::PLACEHOLDER;
        let k = app
            .world_mut()
            .spawn((
                Terrorcopter {
                    hp: 100,
                    max_hp: 100,
                    dead: false,
                    crashed: false,
                    alerted: false,
                    vel: Vec2::ZERO,
                    target: Vec2::new(200.0, 120.0),
                    home: Vec2::new(200.0, 120.0),
                    facing: -1.0,
                    phase: KopterPhase::Hovering,
                    phase_timer: 0.6,
                    fire_timer: 0.5,
                    burst_left: 0,
                    bomb_timer: 0.5,
                    rotor_time: 0.0,
                    smoke_timer: 0.0,
                    death_blasts_left: 15,
                    death_blast_timer: 0.0,
                    hp_bar_spawned: false,
                    damage_cooldown: 0.0,
                    coop_scaled: true,
                },
                Sprite {
                    rect: Some(Rect::new(0.0, 0.0, 80.0, 64.0)),
                    custom_size: Some(Vec2::new(80.0, 64.0)),
                    ..default()
                },
                Transform::from_xyz(200.0, 120.0, -70.0),
                Visibility::Inherited,
            ))
            .with_children(|p| {
                main_r = p
                    .spawn((
                        Sprite::default(),
                        Transform::from_xyz(0.0, 21.0, 0.2),
                        Visibility::Inherited,
                        TerrorcopterMainRotor,
                    ))
                    .id();
                tail_r = p
                    .spawn((
                        Sprite::default(),
                        Transform::from_xyz(34.0, 11.0, 0.25),
                        Visibility::Inherited,
                        TerrorcopterTailRotor,
                    ))
                    .id();
            })
            .id();
        (k, main_r, tail_r)
    };
    let (host_kopter, ..) = spawn_kopter(&mut host);
    let (client_kopter, client_main_r, client_tail_r) = spawn_kopter(&mut client);

    // Put P1 far away and P2 near Terrorcopter so P2 proximity must trigger alert + HP bar!
    host.world_mut().spawn((
        crate::coop::PlayerSlot::P1,
        Player::standing(Vec2::new(800.0, 40.0)),
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Transform::from_xyz(800.0, 40.0, -90.0),
    ));
    host.world_mut().spawn((
        crate::coop::PlayerSlot::P2,
        Player::standing(Vec2::new(210.0, 40.0)),
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Transform::from_xyz(210.0, 40.0, -90.0),
    ));

    let step = |h: &mut App, c: &mut App| {
        for app in [h, c] {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    };

    for _ in 0..80 {
        step(&mut host, &mut client);
        if host.world().resource::<NetSession>().lobby.player_count() == 2
            && client.world().resource::<NetSession>().active_scene_gen > 0
        {
            break;
        }
    }
    client.world_mut().resource_mut::<MissionFail>().restart = false;

    // Damage Terrorcopter to 50% HP on Host and step until Client receives BossBarSync + WorldActors.
    host.world_mut()
        .entity_mut(host_kopter)
        .get_mut::<Terrorcopter>()
        .unwrap()
        .hp = 50;
    for _ in 0..40 {
        step(&mut host, &mut client);
    }

    assert!(
        host.world()
            .entity(host_kopter)
            .get::<Terrorcopter>()
            .unwrap()
            .alerted,
        "P2 approaching Terrorcopter must alert it even when P1 is far away"
    );
    assert_eq!(
        client
            .world_mut()
            .query::<&BossHpBarRoot>()
            .iter(client.world())
            .count(),
        1,
        "Client must display Terrorcopter Boss HP bar"
    );
    let (fill, fill_sp) = client
        .world_mut()
        .query::<(&BossHpBarFill, &Sprite)>()
        .single(client.world())
        .expect("Client BossHpBarFill");
    let ratio = fill_sp.custom_size.unwrap().x / fill.full_w;
    assert!(
        (ratio - 0.5).abs() < 0.05,
        "Client Boss HP bar fill must track Host 50% HP, got {ratio}"
    );
    let label = client
        .world_mut()
        .query_filtered::<&Text2d, With<super::world::NetClientBossBarLabel>>()
        .single(client.world())
        .expect("Client Boss HP bar label");
    assert_eq!(label.0, "TERRORCOPTER");

    // Kill Terrorcopter on Host -> Client must remove Boss HP bar, hide rotors, and show wreck frame!
    host.world_mut()
        .entity_mut(host_kopter)
        .get_mut::<Terrorcopter>()
        .unwrap()
        .hp = 0;
    for _ in 0..40 {
        step(&mut host, &mut client);
    }
    assert!(
        client
            .world()
            .entity(client_kopter)
            .get::<Terrorcopter>()
            .unwrap()
            .dead,
        "Client Terrorcopter must replicate dead state"
    );
    assert_eq!(
        client
            .world()
            .entity(client_kopter)
            .get::<Sprite>()
            .unwrap()
            .rect,
        Some(Rect::new(720.0, 0.0, 800.0, 64.0)),
        "Dead Client Terrorcopter must render wreck frame"
    );
    assert_eq!(
        *client
            .world()
            .entity(client_main_r)
            .get::<Visibility>()
            .unwrap(),
        Visibility::Hidden,
        "Dead Client Terrorcopter must hide main rotor"
    );
    assert_eq!(
        *client
            .world()
            .entity(client_tail_r)
            .get::<Visibility>()
            .unwrap(),
        Visibility::Hidden,
        "Dead Client Terrorcopter must hide tail rotor"
    );
    assert_eq!(
        client
            .world_mut()
            .query::<&BossHpBarRoot>()
            .iter(client.world())
            .count(),
        0,
        "Client must remove Boss HP bar once Terrorcopter dies"
    );
}

#[test]
fn cutscenes_bro_intro_and_boss_card_replicate_and_dismiss_on_client() {
    use crate::boss_cutscene::{BossCard, no_boss_card, start_boss_cutscene, update_boss_cutscene};
    use crate::cutscene::{
        CutsceneOverlay, CutsceneQueue, CutsceneState, start_cutscene, update_cutscene,
    };
    use crate::flow::MissionFail;
    use crate::level::{CampaignKind, CampaignState};
    use crate::menu::GameScreen;
    use crate::parallax::ParallaxCamera;
    use crate::versus::VersusState;

    let mut host = App::new();
    let mut client = App::new();
    for app in [&mut host, &mut client] {
        app.init_resource::<Time<Real>>()
            .init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<CutsceneState>()
            .init_resource::<BossCard>()
            .init_resource::<PlayerInput>()
            .insert_resource(GameScreen::Playing)
            .insert_resource(CampaignState::default())
            .insert_resource(CampaignKind::WorldMap)
            .insert_resource(VersusState::default())
            .insert_resource(MissionFail::default());
        let white = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        app.insert_resource(stub_hud_sprites(white));
        app.world_mut().spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
            Transform::default(),
        ));
    }
    let mut host_net = NetSession::default();
    let addr = host_net.start_host(0).expect("host bind");
    host.insert_resource(host_net);
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", addr.port()))
        .expect("client connect");
    client.insert_resource(client_net);

    host.add_systems(
        Update,
        (
            net_poll_and_dispatch,
            net_host_scene_sync,
            start_boss_cutscene,
            update_boss_cutscene,
            start_cutscene,
            update_cutscene.run_if(no_boss_card),
            net_host_broadcast_overlays,
        )
            .chain(),
    );
    client.add_systems(
        Update,
        (
            net_poll_and_dispatch,
            net_client_apply_overlays,
            start_boss_cutscene,
            update_boss_cutscene,
            start_cutscene,
            update_cutscene.run_if(no_boss_card),
        )
            .chain(),
    );

    let step = |h: &mut App, c: &mut App| {
        for app in [h, c] {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    };

    for _ in 0..80 {
        step(&mut host, &mut client);
        if host.world().resource::<NetSession>().lobby.player_count() == 2
            && client.world().resource::<NetSession>().active_scene_gen > 0
        {
            break;
        }
    }

    // 1. Trigger a Bro Intro cutscene (Rambro id=0) on Host.
    host.world_mut().resource_mut::<CutsceneQueue>().0 = Some(0);
    for _ in 0..30 {
        step(&mut host, &mut client);
    }
    if crate::assets::local_assets_dir()
        .join("cutscenes/boss")
        .exists()
    {
        assert!(
            client.world().resource::<CutsceneState>().active,
            "Client must start playing bro intro cutscene when Host triggers it"
        );
        assert!(
            client
                .world_mut()
                .query::<&CutsceneOverlay>()
                .iter(client.world())
                .count()
                > 0,
            "Client must spawn CutsceneOverlay entities for bro intro"
        );

        // Client pressing Fire must NOT locally desync/dismiss the cutscene.
        client
            .world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        for _ in 0..4 {
            step(&mut host, &mut client);
        }
        client
            .world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        assert!(
            client.world().resource::<CutsceneState>().active,
            "Client skip input must not dismiss cutscene independently of Host"
        );

        // Host dismisses bro intro -> Client must clear all CutsceneOverlay entities!
        host.world_mut().resource_mut::<CutsceneState>().timer = 1.0;
        host.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        step(&mut host, &mut client);
        host.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        for _ in 0..25 {
            step(&mut host, &mut client);
        }
        assert!(
            !client.world().resource::<CutsceneState>().active,
            "Client must end bro intro when Host dismisses it"
        );
        assert_eq!(
            client
                .world_mut()
                .query::<&CutsceneOverlay>()
                .iter(client.world())
                .count(),
            0,
            "Client must despawn all CutsceneOverlay entities when bro intro ends"
        );

        // 2. Trigger a Boss Cutscene (Heavy id=105) on Host -> Client must spawn BossCard & clear on Host skip!
        host.world_mut().resource_mut::<CutsceneQueue>().0 = Some(105);
        for _ in 0..30 {
            step(&mut host, &mut client);
        }
        assert_eq!(
            client.world().resource::<BossCard>().id(),
            Some(105),
            "Client must start playing BossCard 105 when Host triggers it"
        );
        assert!(
            client
                .world_mut()
                .query::<&CutsceneOverlay>()
                .iter(client.world())
                .count()
                > 0
        );

        host.world_mut().resource_mut::<CutsceneState>().active = false;
        for _ in 0..25 {
            step(&mut host, &mut client);
        }
        assert!(
            client.world().resource::<BossCard>().id().is_none(),
            "Client must dismiss BossCard when Host finishes/skips it"
        );
        assert_eq!(
            client
                .world_mut()
                .query::<&CutsceneOverlay>()
                .iter(client.world())
                .count(),
            0
        );
    }
}

#[test]
fn all_48_bros_weapon_firing_and_projectile_sprites_replicate_1_to_1() {
    use super::sync::{
        classify_projectile_tex, encode_body_sheet, encode_gun_sheet, resolve_body_sheet,
        resolve_gun_sheet, resolve_projectile_tex,
    };
    use crate::assets::{PlayerSprites, bro_defs, extra_sheets};
    use crate::coop::{CoopArt, CoopPendingSwitches, CoopRoster, PlayerSlot};
    use crate::doodads::DoodadSprites;
    use crate::menu::GameScreen;
    use crate::parallax::ParallaxCamera;
    use crate::player::{
        ActiveBroDef, ActiveSpecialBuffs, Bullet, CoopBuffs, Grenade, GunVisual, PendingBroSwitch,
        Player, PlayerIntro, PlayerLife, PlayerMelee, SPRITE_OFFSET_Y, update_player,
    };
    use crate::versus::VersusState;

    assert_eq!(bro_defs::BROS.len(), 48, "Must test every single bro 0..48");

    // 1. Verify sheet encoding/decoding (`body`, `alt_body`, `gun`, `alt_gun`, `extra[..]`)
    //    AND projectile texture classification/resolution (`projectile`, `special`, `alt_special`,
    //    `grenade`) for EVERY bro 0..48 with distinct Image handles.
    let mut imgs = Assets::<Image>::default();
    let mut next_img = || imgs.add(Image::default());
    let doodad = DoodadSprites {
        bullet: next_img(),
        enemy_rocket: next_img(),
        evil_grenade: [next_img(), next_img()],
        ..Default::default()
    };

    for def in bro_defs::BROS {
        let extra_len = extra_sheets(def.id).len();
        let sprites = PlayerSprites {
            body: next_img(),
            gun: next_img(),
            alt_body: matches!(def.id, 10 | 15 | 26).then(&mut next_img),
            alt_gun: matches!(def.id, 10 | 15 | 26).then(&mut next_img),
            extra: (0..extra_len).map(|_| next_img()).collect(),
            projectile: def.projectile.sprite.map(|_| next_img()),
            special: def.special.sprite.map(|_| next_img()),
            alt_special: matches!(def.id, 3 | 8 | 12 | 14 | 25 | 47).then(&mut next_img),
            indicator: next_img(),
            grenade: next_img(),
        };

        // Body & Gun sheet round-trip across default, alt, and every extra sheet.
        assert_eq!(encode_body_sheet(&sprites.body, &sprites), 0);
        assert_eq!(*resolve_body_sheet(0, &sprites), sprites.body);
        assert_eq!(encode_gun_sheet(&sprites.gun, &sprites), 0);
        assert_eq!(*resolve_gun_sheet(0, &sprites), sprites.gun);
        if let Some(ref ab) = sprites.alt_body {
            let code = encode_body_sheet(ab, &sprites);
            assert_eq!(code, 1, "bro {} alt_body code", def.name);
            assert_eq!(*resolve_body_sheet(code, &sprites), *ab);
        }
        if let Some(ref ag) = sprites.alt_gun {
            let code = encode_gun_sheet(ag, &sprites);
            assert_eq!(code, 1, "bro {} alt_gun code", def.name);
            assert_eq!(*resolve_gun_sheet(code, &sprites), *ag);
        }
        for (idx, ex) in sprites.extra.iter().enumerate() {
            let bcode = encode_body_sheet(ex, &sprites);
            let gcode = encode_gun_sheet(ex, &sprites);
            assert_eq!(bcode, (2 + idx) as u8, "bro {} extra body #{idx}", def.name);
            assert_eq!(gcode, (2 + idx) as u8, "bro {} extra gun #{idx}", def.name);
            assert_eq!(*resolve_body_sheet(bcode, &sprites), *ex);
            assert_eq!(*resolve_gun_sheet(gcode, &sprites), *ex);
        }

        // Projectile & special texture classification & resolution for both P1 (slot 0) & P2 (slot 1).
        let mut coop_art = CoopArt::default();
        coop_art.set_slot(
            1,
            *def,
            sprites.clone(),
            stub_hud_sprites(Handle::default()),
        );
        for (img_opt, expected_tex, label) in [
            (
                sprites.projectile.as_ref(),
                super::protocol::PROJ_TEX_PLAYER_PROJ,
                "projectile",
            ),
            (
                sprites.special.as_ref(),
                super::protocol::PROJ_TEX_PLAYER_SPECIAL,
                "special",
            ),
            (
                sprites.alt_special.as_ref(),
                super::protocol::PROJ_TEX_PLAYER_ALT_SPECIAL,
                "alt_special",
            ),
            (
                Some(&sprites.grenade),
                super::protocol::PROJ_TEX_PLAYER_GRENADE,
                "grenade",
            ),
        ] {
            let Some(img) = img_opt else { continue };
            // Slot 0
            let (slot0, tex0) = classify_projectile_tex(img, Some(&sprites), None, Some(&doodad));
            assert_eq!(
                (slot0, tex0),
                (0, expected_tex),
                "bro {} P1 {label}",
                def.name
            );
            assert_eq!(
                resolve_projectile_tex(slot0, tex0, Some(&sprites), None, Some(&doodad)),
                Some(img.clone()),
                "bro {} P1 {label} must resolve to exact handle (not Mook bullet!)",
                def.name
            );
            // Slot 1
            let (slot1, tex1) = classify_projectile_tex(img, None, Some(&coop_art), Some(&doodad));
            assert_eq!(
                (slot1, tex1),
                (1, expected_tex),
                "bro {} P2 {label}",
                def.name
            );
            assert_eq!(
                resolve_projectile_tex(slot1, tex1, None, Some(&coop_art), Some(&doodad)),
                Some(img.clone()),
                "bro {} P2 {label} must resolve to exact handle",
                def.name
            );
        }
    }

    // 2. End-to-end firing replication test across ALL 48 bros (`0..48`):
    //    Actually fire each bro's primary weapon via real `update_player` on Host,
    //    encode `WorldSnapshot` through `net_host_broadcast`, decode & apply via
    //    `net_client_apply` on Client, and assert 1:1 gun sheet, gun rect, gun size,
    //    gun visibility, gun offset, and spawned projectile sprite + frame parity!
    for def in bro_defs::BROS {
        let mut host = App::new();
        let mut client = App::new();

        let mut h_imgs = Assets::<Image>::default();
        let mut next_h = || h_imgs.add(Image::default());
        let extra_len = extra_sheets(def.id).len();
        let shared_doodad = DoodadSprites {
            bullet: next_h(),
            enemy_rocket: next_h(),
            evil_grenade: [next_h(), next_h()],
            ..Default::default()
        };
        let shared_sprites = PlayerSprites {
            body: next_h(),
            gun: next_h(),
            alt_body: matches!(def.id, 10 | 15 | 26).then(&mut next_h),
            alt_gun: matches!(def.id, 10 | 15 | 26).then(&mut next_h),
            extra: (0..extra_len).map(|_| next_h()).collect(),
            projectile: def.projectile.sprite.map(|_| next_h()),
            special: def.special.sprite.map(|_| next_h()),
            alt_special: matches!(def.id, 3 | 8 | 12 | 14 | 25 | 47).then(&mut next_h),
            indicator: next_h(),
            grenade: next_h(),
        };

        let mut grid = empty_test_grid(32, 12);
        grid.cells[2].fill(1);

        for app in [&mut host, &mut client] {
            app.init_resource::<Time<Real>>()
                .init_resource::<Time<Virtual>>()
                .init_resource::<Time>()
                .init_resource::<Assets<Image>>()
                .insert_resource(GameScreen::Playing)
                .insert_resource(CampaignState::default())
                .insert_resource(CampaignKind::WorldMap)
                .insert_resource(MissionFail::default())
                .insert_resource(VersusState::default())
                .insert_resource(CoopRoster::single_player(3))
                .insert_resource(ActiveBroDef(*def))
                .insert_resource(PendingBroSwitch::default())
                .insert_resource(CoopPendingSwitches::default())
                .insert_resource(CoopArt::default())
                .insert_resource(ActiveSpecialBuffs::default())
                .insert_resource(CoopBuffs::default())
                .insert_resource(OneWayPlatforms::default())
                .insert_resource(shared_sprites.clone())
                .insert_resource(shared_doodad.clone())
                .insert_resource(grid.clone())
                .insert_resource(PlayerInput {
                    fire_held: true,
                    fire_just_pressed: true,
                    ..default()
                });
            app.world_mut()
                .spawn((ParallaxCamera, Transform::from_xyz(128.0, 64.0, 0.0)));
        }

        let spawn_hero = |app: &mut App| -> (Entity, Entity) {
            let mut pl = Player::standing(Vec2::new(128.0, 40.0));
            pl.grounded = true;
            pl.special_ammo = def.special_ammo;
            let p = app
                .world_mut()
                .spawn((
                    PlayerSlot::P1,
                    pl,
                    PlayerIntro { pending: false },
                    PlayerLife::default(),
                    PlayerMelee::default(),
                    Sprite {
                        image: shared_sprites.body.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(128.0, 40.0 + SPRITE_OFFSET_Y, -90.0),
                    Visibility::Inherited,
                ))
                .id();
            let g = app
                .world_mut()
                .spawn((
                    PlayerSlot::P1,
                    GunVisual,
                    Sprite {
                        image: shared_sprites.gun.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(128.0, 40.0 + SPRITE_OFFSET_Y, -89.99),
                    Visibility::Inherited,
                ))
                .id();
            (p, g)
        };
        let (h_body, h_gun) = spawn_hero(&mut host);
        let (c_body, c_gun) = spawn_hero(&mut client);

        let mut host_net = NetSession::default();
        let addr = host_net.start_host(0).expect("host bind");
        host_net.active_scene_gen = 1;
        host.insert_resource(host_net);

        let mut client_net = NetSession::default();
        client_net
            .start_client(&format!("127.0.0.1:{}", addr.port()))
            .expect("client connect");
        client_net.active_scene_gen = 1;
        client_net.client_mooks_cleared_gen = 1;
        client.insert_resource(client_net);

        host.add_systems(
            Update,
            (net_poll_and_dispatch, update_player, net_host_broadcast).chain(),
        );
        client.add_systems(Update, (net_poll_and_dispatch, net_client_apply).chain());

        let step = |h: &mut App, c: &mut App| {
            for app in [h, c] {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(Duration::from_secs_f32(1.0 / 60.0));
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f32(1.0 / 60.0));
                app.update();
            }
            std::thread::sleep(Duration::from_millis(1));
        };

        // Wait for UDP handshake while holding Fire, then clear `fire_just_pressed` after first tick
        // and keep firing so we observe live gun firing animation + projectiles!
        for i in 0..80 {
            if i == 1 {
                host.world_mut()
                    .resource_mut::<PlayerInput>()
                    .fire_just_pressed = false;
            }
            step(&mut host, &mut client);
            if host.world().resource::<NetSession>().lobby.player_count() == 2
                && client
                    .world()
                    .resource::<NetSession>()
                    .latest_world
                    .is_some()
            {
                break;
            }
        }
        // Trigger a fresh fire press now that connection is live, and step 6 frames.
        host.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        step(&mut host, &mut client);
        host.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        for _ in 0..10 {
            step(&mut host, &mut client);
        }

        // Advance Client's local clock slightly so InterpBuffer samples the latest Host snapshot.
        let latest = client
            .world()
            .resource::<NetSession>()
            .latest_world
            .clone()
            .unwrap_or_else(|| panic!("bro #{} ({}) received no WorldSnapshot", def.id, def.name));
        let p_snap = latest
            .players
            .iter()
            .find(|p| p.slot == 0)
            .unwrap_or_else(|| panic!("bro #{} ({}) missing P1 snapshot", def.id, def.name));

        // Force Client to sample this exact snapshot by applying directly to local_slot=0.
        client.world_mut().resource_mut::<NetSession>().local_slot = 0;
        client.world_mut().resource_mut::<NetSession>().pred_state = None;
        client
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        client.update();

        let h_body_sp = host.world().entity(h_body).get::<Sprite>().unwrap();
        let c_body_sp = client.world().entity(c_body).get::<Sprite>().unwrap();
        assert_eq!(
            c_body_sp.image, h_body_sp.image,
            "bro #{} ({}) body sheet must match Host",
            def.id, def.name
        );

        let h_gun_sp = host.world().entity(h_gun).get::<Sprite>().unwrap();
        let c_gun_sp = client.world().entity(c_gun).get::<Sprite>().unwrap();
        let h_gun_vis = *host.world().entity(h_gun).get::<Visibility>().unwrap();
        let c_gun_vis = *client.world().entity(c_gun).get::<Visibility>().unwrap();
        assert_eq!(
            c_gun_sp.image, h_gun_sp.image,
            "bro #{} ({}) gun sheet must match Host",
            def.id, def.name
        );
        assert_eq!(
            c_gun_vis, h_gun_vis,
            "bro #{} ({}) gun visibility must match Host",
            def.id, def.name
        );
        if h_gun_vis != Visibility::Hidden {
            assert_eq!(
                c_gun_sp.rect,
                Some(p_snap.gun_frame_rect.to_rect()),
                "bro #{} ({}) gun rect must match Host firing frame",
                def.id,
                def.name
            );
            assert_eq!(
                c_gun_sp.custom_size,
                Some(p_snap.gun_frame_rect.size()),
                "bro #{} ({}) gun custom_size must match Host",
                def.id,
                def.name
            );
        }

        // Verify every visible projectile spawned by this bro on Host matches Client's pooled sprite!
        let host_projs: Vec<(Handle<Image>, Option<Rect>, Option<Vec2>)> = host
            .world_mut()
            .query_filtered::<&Sprite, Or<(With<Bullet>, With<Grenade>)>>()
            .iter(host.world())
            .filter(|sp| sp.color.alpha() > 0.01)
            .map(|sp| (sp.image.clone(), sp.rect, sp.custom_size))
            .collect();
        if !host_projs.is_empty() && !latest.projectiles.is_empty() {
            let client_projs: Vec<(Handle<Image>, Option<Rect>, Option<Vec2>)> = client
                .world_mut()
                .query::<(&super::sync::NetProjectileVisual, &Sprite, &Visibility)>()
                .iter(client.world())
                .filter(|(_, _, v)| **v != Visibility::Hidden)
                .map(|(_, sp, _)| (sp.image.clone(), sp.rect, sp.custom_size))
                .collect();
            assert!(
                !client_projs.is_empty(),
                "bro #{} ({}) spawned projectiles on Host but Client rendered none",
                def.id,
                def.name
            );
            // Every projectile texture shown on Client must match one of Host's live projectile textures
            // (and NEVER mistakenly substitute Mook's `shared_doodad.bullet` when the bro has its own!).
            for (c_img, c_rect, _) in &client_projs {
                assert!(
                    host_projs.iter().any(|(h_img, _, _)| h_img == c_img),
                    "bro #{} ({}) Client rendered wrong projectile texture (not matching Host)",
                    def.id,
                    def.name
                );
                if let Some(ref own_proj) = shared_sprites.projectile {
                    assert_ne!(
                        *c_img, shared_doodad.bullet,
                        "bro #{} ({}) must use its own projectile texture, not Mook's bullet!",
                        def.id, def.name
                    );
                    let _ = (own_proj, c_rect);
                }
            }
        }
    }
}

#[test]
fn propane_rocket_replicates_while_flying_on_client() {
    use crate::doodads::PropaneRocket;

    let mut host = App::new();
    let mut client = App::new();
    let mut imgs = Assets::<Image>::default();
    let propane_img = imgs.add(Image::default());
    let ds = DoodadSprites {
        propane_barrel: propane_img.clone(),
        ..Default::default()
    };

    for app in [&mut host, &mut client] {
        app.init_resource::<Time<Real>>()
            .init_resource::<Time>()
            .insert_resource(GameScreen::Playing)
            .insert_resource(CampaignState::default())
            .insert_resource(CampaignKind::WorldMap)
            .insert_resource(VersusState::default())
            .insert_resource(MissionFail::default())
            .insert_resource(ds.clone())
            .insert_resource(empty_test_grid(20, 12));
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(160.0, 96.0, 0.0)));
    }
    let mut host_net = NetSession::default();
    let addr = host_net.start_host(0).expect("host bind");
    host.insert_resource(host_net);
    let mut client_net = NetSession::default();
    client_net
        .start_client(&format!("127.0.0.1:{}", addr.port()))
        .expect("client connect");
    client.insert_resource(client_net);

    host.add_systems(
        Update,
        (
            net_poll_and_dispatch,
            net_host_scene_sync,
            net_host_world_broadcast,
        )
            .chain(),
    );
    client.add_systems(
        Update,
        (net_poll_and_dispatch, net_client_apply_dynamic_actors).chain(),
    );

    let step = |h: &mut App, c: &mut App| {
        for app in [h, c] {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        std::thread::sleep(Duration::from_millis(2));
    };

    for _ in 0..80 {
        step(&mut host, &mut client);
        if host.world().resource::<NetSession>().lobby.player_count() == 2
            && client.world().resource::<NetSession>().active_scene_gen > 0
        {
            break;
        }
    }
    client.world_mut().resource_mut::<MissionFail>().restart = false;
    for _ in 0..4 {
        step(&mut host, &mut client);
    }

    // Host launches a flying PropaneRocket rotated sideways (+90 deg).
    let rocket = host
        .world_mut()
        .spawn((
            PropaneRocket {
                speed: 120.0,
                timer: 1.0,
                smoke_tick: 0.0,
            },
            Sprite {
                image: propane_img.clone(),
                custom_size: Some(Vec2::new(16.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(140.0, 88.0, -78.0)
                .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
            Visibility::Inherited,
        ))
        .id();

    for _ in 0..25 {
        host.world_mut()
            .entity_mut(rocket)
            .get_mut::<Transform>()
            .unwrap()
            .translation
            .x -= 2.0;
        step(&mut host, &mut client);
    }

    let dyn_q: Vec<(Vec2, Handle<Image>, Option<Vec2>)> = client
        .world_mut()
        .query_filtered::<(&Transform, &Sprite), With<super::world::NetClientDynamicActor>>()
        .iter(client.world())
        .map(|(tf, sp)| (tf.translation.truncate(), sp.image.clone(), sp.custom_size))
        .collect();
    assert_eq!(
        dyn_q.len(),
        1,
        "Client must render Host's flying PropaneRocket instead of disappearing!"
    );
    assert_eq!(dyn_q[0].1, propane_img);
    assert_eq!(dyn_q[0].2, Some(Vec2::new(16.0, 32.0)));

    // Rocket explodes & despawns on Host -> Client must despawn it cleanly.
    host.world_mut().despawn(rocket);
    for _ in 0..25 {
        step(&mut host, &mut client);
    }
    assert_eq!(
        client
            .world_mut()
            .query::<&super::world::NetClientDynamicActor>()
            .iter(client.world())
            .count(),
        0,
        "Client must despawn flying PropaneRocket after it explodes on Host"
    );
}
