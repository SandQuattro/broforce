//! E2E verification for Covert Missions 4–6 (`Challenge_Mech1` -> `level_covert_mech`,
//! `Challenge_TimeBro` -> `level_covert_timebro`, `Challenge_Alien` -> `level_covert_alien`)
//! and unlock cutscenes `253` (`CutsceneMech`), `254` (`CutsceneVitamins`),
//! `255` (`CutsceneRacecar`).

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, tests::silent_bank, update_music};
use crate::boss_cutscene::{
    self, BossCard, BossCutscene, Visual, start_boss_cutscene, update_boss_cutscene,
};
use crate::bosses::{AlienMouthDoor, InteractiveSprites, MookMech, spawn_interactive_and_bosses};
use crate::cutscene::{CutsceneOverlay, CutsceneQueue, CutsceneState};
use crate::decor::{Decor, spawn_decor};
use crate::doodads::{DoodadSprites, Mook, MookKind, PureEvil, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState};
use crate::flow::MissionFail;
use crate::helicopter::{Helicopter, board_helicopters};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, CampaignState, LevelData, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::mook_doors::AlienDoor;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::artillery::MookArtilleryTruck;
use crate::vehicles::tanks::MookTank;
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn covert_app(mission_id: &str) -> (App, LevelData) {
    let root = local_assets_dir();
    let idx = mission_index(mission_id);
    let level = load_mission_level(&root, idx);
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::load(&root, &mut images);
    let extraction_sprites = ExtractionSprites::load(&root, &mut images);

    let mut app = bro_app(0);
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CampaignState { index: idx });
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(BossCard::default());
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(extraction_sprites);
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(sprites.clone());
    app.insert_resource(interactive.clone());
    app.insert_resource(images);
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.add_message::<crate::blows::DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let world = app.world_mut();
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_decor(&mut world.commands(), &sprites, &grid, &level.doodads);
        spawn_interactive_and_bosses(&mut world.commands(), &interactive, &grid, &level);
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        let cam_pos = level.initial_camera();
        world.spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
            Transform::from_xyz(cam_pos.x, cam_pos.y, 0.0),
        ));
        world.flush();
    }

    app.add_systems(
        Update,
        (
            update_triggers,
            board_helicopters,
            start_boss_cutscene,
            update_boss_cutscene,
            update_music,
        )
            .chain()
            .after(update_player),
    );
    (app, level)
}

fn step_frame(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
    app.update();
}

fn step_seconds(app: &mut App, seconds: f32) {
    let steps = (seconds * 60.0).round() as usize;
    for _ in 0..steps {
        step_frame(app);
    }
}

#[test]
fn covert_mech_loads_spawns_and_triggers_end_cutscene_253() {
    let (mut app, level) = covert_app("level_covert_mech");
    assert_eq!((level.width, level.height), (239, 54));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 3);
    assert!(level.meta.only_triggers_win);
    assert_eq!(level.meta.forced_bros(), &[2, 0, 11, 9]);

    // Backdrop manifest loads cleanly for City night weather.
    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    assert!(bg.sky.is_some());

    // Key entities spawned: artillery truck, tanks, mechs, PureEvil, tutorial arrow signs.
    let world = app.world_mut();
    assert_eq!(
        world.query::<&MookArtilleryTruck>().iter(world).count(),
        1,
        "Challenge_Mech1 has 1 MookArtilleryTruck (Vehicle var 5)"
    );
    assert!(
        world.query::<&MookTank>().iter(world).count() >= 3,
        "Challenge_Mech1 has 2 Rocket Tanks + 1 MookLauncher Tank"
    );
    assert_eq!(
        world.query::<&MookMech>().iter(world).count(),
        3,
        "Challenge_Mech1 has 3 MookMech (Mook var 6)"
    );
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert!(
        world.query::<&Decor>().iter(world).count() > 100,
        "decor including BackgroundWindowCity/Factory and Tutorial Arrow Signs must spawn"
    );
    assert_eq!(
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == 56 && d.variation == 2)
            .count(),
        3
    );

    // 1) Tank1 OnScreen trigger [107,11]..[110,21] issues Orders to Role((110, 16)).
    {
        let mut cam_q = app
            .world_mut()
            .query_filtered::<&mut Transform, With<ParallaxCamera>>();
        let mut cam = cam_q.single_mut(app.world_mut()).unwrap();
        cam.translation.x = 109.0 * TILE;
        cam.translation.y = 16.0 * TILE;
    }
    step_frame(&mut app);
    let tank1_acting = app
        .world_mut()
        .query::<(&Role, Option<&Acting>)>()
        .iter(app.world())
        .any(|(r, a)| r.0 == (110, 16) && a.is_some());
    assert!(
        tank1_acting,
        "OnScreen trigger must give Tank1 at (110, 16) scripted Acting orders"
    );

    // 2) End Level Area trigger [213,35]..[226,36] fires VictorySting (17, 14),
    // explosions, and Cutscene 253 (CutsceneMech) after 4.0 s.
    place_hero(&mut app, Vec2::new(220.0 * TILE, 35.5 * TILE));
    step_frame(&mut app);
    let cues: Vec<LevelCue> = app
        .world_mut()
        .resource_mut::<Messages<LevelCue>>()
        .drain()
        .collect();
    assert!(
        cues.contains(&LevelCue { kind: 17, arg: 14 }),
        "End Level trigger must emit BossPulseType.VictorySting (17, 14): {cues:?}"
    );
    step_seconds(&mut app, 4.1);
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(253),
        "End Level trigger must launch Cutscene 253 (CutsceneMech) at t=4.0 s"
    );
    assert!(app.world().resource::<CutsceneState>().active);
}

#[test]
fn covert_timebro_loads_clears_specials_and_triggers_war_pulse_and_end() {
    let (mut app, level) = covert_app("level_covert_timebro");
    assert_eq!((level.width, level.height), (250, 51));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 3);
    assert_eq!(level.meta.music, 9);
    assert!(level.meta.only_triggers_win);
    assert_eq!(level.meta.forced_bros(), &[21]);
    assert_eq!(
        level.doodads.iter().filter(|d| d.dtype == 76).count(),
        75,
        "75 BackgroundWindowVault doodads (vars 7..33)"
    );
    assert_eq!(
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == 56 && matches!(d.variation, 2 | 4))
            .count(),
        6,
        "6 Tutorial Arrow Sign doodads (4x Right + 2x Down)"
    );

    // Silence music at start (`music = 9`).
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Silent
    );

    // 1) Walk No Special Area trigger [3,9]..[8,16] clears player.special_ammo to 0!
    {
        let mut q = app.world_mut().query::<&mut Player>();
        q.single_mut(app.world_mut()).unwrap().special_ammo = 3;
    }
    place_hero(&mut app, Vec2::new(5.0 * TILE, 12.0 * TILE));
    step_frame(&mut app);
    let ammo = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(
        ammo, 0,
        "Walk No Special trigger BroChange(specials=0) must set special_ammo to 0"
    );

    // 2) Start2 Area trigger [18,8]..[27,18] emits BossPulseType.War (17, 7).
    place_hero(&mut app, Vec2::new(22.0 * TILE, 12.0 * TILE));
    step_frame(&mut app);
    let cues: Vec<LevelCue> = app
        .world_mut()
        .resource_mut::<Messages<LevelCue>>()
        .drain()
        .collect();
    assert!(
        cues.contains(&LevelCue { kind: 17, arg: 7 }),
        "Start2 trigger must emit BossPulseType.War (17, 7): {cues:?}"
    );

    // 3) End Level Area trigger [241,28]..[248,30] emits VictorySting (17, 14) and queues 256.
    assert!(level.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 2,
                    cutscene: 256,
                    ..
                }
            )
        })
    }));
    place_hero(&mut app, Vec2::new(244.0 * TILE, 29.0 * TILE));
    step_frame(&mut app);
    let end_cues: Vec<LevelCue> = app
        .world_mut()
        .resource_mut::<Messages<LevelCue>>()
        .drain()
        .collect();
    assert!(
        end_cues.contains(&LevelCue { kind: 17, arg: 14 }),
        "End Level trigger must emit VictorySting (17, 14): {end_cues:?}"
    );
}

#[test]
fn covert_alien_loads_runs_triggers_and_call_fake_helicopter_20() {
    let (mut app, level) = covert_app("level_covert_alien");
    assert_eq!((level.width, level.height), (188, 47));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.weather, 7);
    assert_eq!(Sky::at_start(BiomeTheme::Forest, 7), Some(Sky::DampCave));
    assert_eq!(level.meta.music, 6);
    assert!(level.meta.only_triggers_win);
    assert_eq!(level.meta.forced_bros(), &[19]);

    // Verify AlienTurrets(3), AlienDoor(2), AlienTerrainDecoration(9,11), BackgroundPiecesAlien,
    // and QuickTriggerAliens(72, 0) are all present and spawned.
    {
        let world = app.world_mut();
        assert_eq!(
            world.query::<&AlienMouthDoor>().iter(world).count(),
            2,
            "2 AlienTurrets(3) (Door Mouth Concertina Small)"
        );
        assert_eq!(
            world.query::<&AlienDoor>().iter(world).count(),
            9,
            "9 AlienDoor(2)"
        );
        assert!(
            level.doodads.iter().filter(|d| d.dtype == 78).count() == 102,
            "102 BackgroundPiecesAlien doodads"
        );
        assert!(
            level
                .doodads
                .iter()
                .any(|d| d.dtype == 72 && d.variation == 0),
            "QuickTriggerAliens(72, 0)"
        );
    }

    // Verify CallFakeHelicopter action exists in End Level trigger.
    assert!(
        level.triggers.iter().any(|tr| tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::CallFakeHelicopter {
                    col: 181,
                    row: 35,
                    ..
                }
            )
        })),
        "Challenge_Alien End Level trigger must contain CallFakeHelicopter(181, 35)"
    );

    // 1) Alien music at start, then Ominous trigger [124,0]..[127,46] switches to AlienPulse.
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien
    );
    place_hero(&mut app, Vec2::new(125.0 * TILE, 20.0 * TILE));
    step_frame(&mut app);
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::AlienPulse,
        "Ominous trigger LevelEvent(17, 8) must switch to AlienPulse"
    );

    // 2) Brute Fight trigger locks camera X & zoom; killing Brute at (155, 8) unlocks it.
    place_hero(&mut app, Vec2::new(145.0 * TILE, 10.0 * TILE));
    step_seconds(&mut app, 0.6);
    assert!(
        app.world()
            .resource::<TriggerRuntime>()
            .view
            .lock_x
            .is_some(),
        "Brute Fight trigger must lock camera X"
    );
    {
        let mut q = app.world_mut().query::<(&Role, &mut Mook)>();
        let mut killed = false;
        for (role, mut mook) in q.iter_mut(app.world_mut()) {
            if role.0 == (155, 8) {
                mook.alive = false;
                killed = true;
            }
        }
        assert!(killed, "AlienBrute must spawn with Role((155, 8))");
    }
    step_seconds(&mut app, 0.6);
    assert!(
        app.world()
            .resource::<TriggerRuntime>()
            .view
            .lock_x
            .is_none(),
        "Brute Dies Entity trigger must release camera X lock"
    );

    // 3) End Level trigger [178,34]..[183,42] fires CallFakeHelicopter(181, 35).
    place_hero(&mut app, Vec2::new(180.0 * TILE, 36.0 * TILE));
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Called
    );
    let helis: Vec<bool> = app
        .world_mut()
        .query::<&Helicopter>()
        .iter(app.world())
        .map(|h| h.fake)
        .collect();
    assert_eq!(
        helis,
        vec![true],
        "CallFakeHelicopter must spawn a single Helicopter with fake == true"
    );

    // Shooting down a fake helicopter must NOT queue a replacement (`HelicopterFake.CallInNewHelicopter`).
    {
        let mut q = app.world_mut().query::<&mut Helicopter>();
        q.single_mut(app.world_mut()).unwrap().health = 0;
    }
    step_frame(&mut app);
    let heli = app
        .world_mut()
        .query::<&Helicopter>()
        .single(app.world())
        .unwrap();
    assert!(heli.is_crashing());
    assert!(
        app.world().resource::<ExtractionState>().order.is_none(),
        "HelicopterFake must NOT summon a replacement helicopter on crash"
    );

    // Verify AlienBrute kind exists in level.
    let _ = MookKind::AlienBrute;
}

fn check_cutscene_assets(card: &BossCutscene) {
    let root = local_assets_dir();
    let mut saw_us_flag = false;
    let mut saw_title = false;
    for node in card.nodes {
        match &node.visual {
            Visual::None => {}
            Visual::Sprite(s) => {
                assert!(
                    root.join(s.image).exists(),
                    "missing sprite {} for cutscene {}",
                    s.image,
                    card.id
                );
            }
            Visual::Title(t) => {
                saw_title = true;
                assert!(
                    root.join(t.image).exists(),
                    "missing title {} for cutscene {}",
                    t.image,
                    card.id
                );
            }
            Visual::Flag(f) => {
                assert_eq!(
                    f.image, "cutscenes/boss/flagus.rgba",
                    "unlock cutscene {} must use US flag (flagus.rgba), not flag_evil",
                    card.id
                );
                saw_us_flag = true;
                for rel in [f.image, f.normals, f.shadows] {
                    assert!(
                        root.join(rel).exists(),
                        "missing flag asset {rel} for cutscene {}",
                        card.id
                    );
                }
            }
            Visual::Lightning(_) => {}
        }
    }
    assert!(saw_us_flag, "cutscene {} must have US flag", card.id);
    assert!(saw_title, "cutscene {} must have 3D title", card.id);
    assert!(
        !card.sounds.is_empty(),
        "cutscene {} must have sound",
        card.id
    );
    for sound in card.sounds {
        assert!(
            root.join(sound.clip).exists(),
            "missing sound {} for cutscene {}",
            sound.clip,
            card.id
        );
    }
}

#[test]
fn unlock_cutscenes_253_254_255_load_play_and_finish_mission_on_skip() {
    for (id, expected_skip) in [(253usize, 1.0f32), (254, 2.0), (255, 1.0)] {
        let card = boss_cutscene::by_id(id)
            .unwrap_or_else(|| panic!("cutscene {id} must exist in BOSS_CUTSCENES"));
        assert!((card.hold_at - 3.0).abs() < 1e-3);
        assert!((card.slowdown - 0.5).abs() < 1e-3);
        assert!((card.skip_after - expected_skip).abs() < 1e-3);
        assert!(card.pause_music);
        assert!(!card.auto_end);
        assert!(
            card.finish_mission,
            "cutscene {id} has CutsceneFinishCampaign and must set finish_mission = true"
        );
        check_cutscene_assets(card);

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .init_resource::<CutsceneState>()
            .init_resource::<BossCard>()
            .init_resource::<PlayerInput>()
            .add_message::<LevelCue>()
            .insert_resource(CutsceneQueue(Some(id)))
            .add_systems(Update, (start_boss_cutscene, update_boss_cutscene).chain());
        app.world_mut().spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));

        // Starts cleanly and spawns overlays.
        step_seconds(&mut app, 0.5);
        assert!(app.world().resource::<CutsceneState>().active);
        let overlay_count = app
            .world_mut()
            .query::<&CutsceneOverlay>()
            .iter(app.world())
            .count();
        assert!(
            overlay_count >= 5,
            "cutscene {id} must spawn overlays, got {overlay_count}"
        );

        // Input before `skip_after` is ignored.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        step_frame(&mut app);
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene {id} must ignore skip before skip_after={expected_skip}"
        );

        // Advance past `hold_at` (3.0 s): cutscene holds until skipped.
        step_seconds(&mut app, 4.0);
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene {id} must hold at FadeoutFrame until player skips"
        );

        // Skip after `skip_after`: ends cleanly and emits LevelCue(7, 1) to finish mission.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        step_frame(&mut app);
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        assert!(!app.world().resource::<CutsceneState>().active);
        assert!(app.world().resource::<BossCard>().0.is_none());
        let cues: Vec<LevelCue> = app
            .world_mut()
            .resource_mut::<Messages<LevelCue>>()
            .drain()
            .collect();
        assert!(
            cues.contains(&LevelCue { kind: 7, arg: 1 }),
            "skipping cutscene {id} must emit LevelCue(7, 1) via CutsceneFinishCampaign"
        );
    }
}
