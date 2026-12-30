//! E2E verification for Wave B Part 2:
//! - Muscle Temples 3–4 (`MuscleTemple_3`: `level_temple3_approach`, `level_temple3_caves`;
//!   `MuscleTemple_4`: `level_temple4_dig`, `level_temple4_caves`),
//! - `TriggerKind::EnemyDeath` (`TriggerType.EnemyDeath = 6`),
//! - `Call::Launch` on `RollingBoulder` (`DoodadType.Trap = 21`, vars `13` Left / `14` Right),
//! - `LevelEventActionType.CameraShake (35)`,
//! - Cutscenes `272` (`CutsceneAirFlex`) & `273` (`CutsceneTeleportFlex`).

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, Sfx, tests::silent_bank, update_music};
use crate::boss_cutscene::{
    self, BossCard, BossCutscene, Visual, start_boss_cutscene, update_boss_cutscene,
};
use crate::bosses::{InteractiveSprites, spawn_interactive_and_bosses};
use crate::cutscene::{CutsceneOverlay, CutsceneQueue, CutsceneState};
use crate::decor::spawn_decor;
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_doodads, spawn_mook_entity};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionSprites, ExtractionState};
use crate::flow::MissionFail;
use crate::level::{
    CAMPAIGN_MISSIONS, CampaignState, LevelData, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::rolling_boulder::{
    LAUNCH_SPEED_LEFT, LAUNCH_SPEED_RIGHT, MAX_ROLL_TIME, RollingBoulder, spawn_rolling_boulder,
    update_rolling_boulders,
};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Call, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::weather::Weather;

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn temple_app(mission_id: &str) -> (App, LevelData) {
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
    app.insert_resource(CameraShake::default());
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
            update_rolling_boulders,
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
fn temple3_approach_loads_shakes_camera_and_launches_tagged_boulders() {
    let (mut app, level) = temple_app("level_temple3_approach");
    assert_eq!((level.width, level.height), (256, 33));
    assert_eq!(level.meta.theme, 6);
    assert!(level.meta.only_triggers_win);

    // Verify LevelEvent(35) CameraShake and Call::Launch for Boulder1 & Boulder2 parsed cleanly.
    let has_shake = level.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::CameraShake { amount, .. } if (*amount - 0.67).abs() < 1e-3
            )
        })
    });
    assert!(
        has_shake,
        "level_temple3_approach must parse LevelEvent(35) CameraShake(0.67, 1.0)"
    );
    let has_boulder1 = level.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::Call {
                    cell: (220, 28),
                    function: Call::Launch,
                    ..
                }
            )
        })
    });
    let has_boulder2 = level.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::Call {
                    cell: (215, 15),
                    function: Call::Launch,
                    ..
                }
            )
        })
    });
    assert!(has_boulder1, "Boulder1 Call::Launch at (220, 28)");
    assert!(has_boulder2, "Boulder2 Call::Launch at (215, 15)");

    // Both RollingBoulders must spawn with their Role cells and stay stationary before launch.
    let boulders: Vec<((i32, i32), f32, bool)> = app
        .world_mut()
        .query::<(&Role, &RollingBoulder)>()
        .iter(app.world())
        .map(|(r, b)| (r.0, b.launch_direction, b.has_launched))
        .collect();
    assert_eq!(boulders.len(), 2, "must spawn 2 RollingBoulders");
    assert!(boulders.contains(&((220, 28), -1.0, false)));
    assert!(boulders.contains(&((215, 15), 1.0, false)));

    // Move camera near Boulder1 so rolling gravity & visibility run cleanly.
    {
        let mut cam = app
            .world_mut()
            .query_filtered::<&mut Transform, With<ParallaxCamera>>()
            .single_mut(app.world_mut())
            .unwrap();
        cam.translation.x = 212.0 * TILE;
        cam.translation.y = 24.0 * TILE;
    }

    // Enter trigger T6 ('Boulder', [202, 20]..[203, 29]):
    // 1) CameraShake (0.67) applies trauma immediately.
    assert_eq!(app.world().resource::<CameraShake>().trauma, 0.0);
    place_hero(&mut app, Vec2::new(202.5 * TILE, 24.0 * TILE));
    step_frame(&mut app);
    let trauma = app.world().resource::<CameraShake>().trauma;
    assert!(
        (trauma - 0.67).abs() < 1e-3,
        "CameraShake(0.67) must add 0.67 trauma, got {trauma}"
    );

    // 2) At t = 0.2 s, Call::Launch launches Boulder1 left at -200 px/s.
    let b1_start_x = 220.0 * TILE;
    step_seconds(&mut app, 0.35);
    let b1 = app
        .world_mut()
        .query::<(&Role, &RollingBoulder)>()
        .iter(app.world())
        .find(|(r, _)| r.0 == (220, 28))
        .map(|(_, b)| b.clone())
        .expect("Boulder1 must still exist after 0.35 s");
    assert!(b1.has_launched, "Boulder1 must be launched by Call::Launch");
    assert!(
        b1.vel.x < -100.0,
        "Boulder1 must roll left, got vel.x={}",
        b1.vel.x
    );
    assert!(
        b1.pos.x < b1_start_x - 16.0,
        "Boulder1 must travel left from {b1_start_x}, got {}",
        b1.pos.x
    );
    assert_ne!(
        b1.rolling_frame, 0,
        "Boulder1 rolling animation frame must advance"
    );

    // 3) Enter trigger T8 ('Boulder 2', [225, 15]..[247, 17]): launches Boulder2 right at +250 px/s.
    place_hero(&mut app, Vec2::new(230.0 * TILE, 16.0 * TILE));
    step_frame(&mut app);
    let b2 = app
        .world_mut()
        .query::<(&Role, &RollingBoulder)>()
        .iter(app.world())
        .find(|(r, _)| r.0 == (215, 15))
        .map(|(_, b)| b.clone())
        .expect("Boulder2 must exist");
    assert!(b2.has_launched, "Boulder2 must be launched by Call::Launch");
    assert!(
        (b2.vel.x - LAUNCH_SPEED_RIGHT).abs() < 1e-3,
        "Boulder2 must launch right at {LAUNCH_SPEED_RIGHT}, got {}",
        b2.vel.x
    );
}

#[test]
fn rolling_boulder_smashes_blocks_crushes_mooks_bounces_off_steel_and_expires() {
    let mut grid = TerrainGrid {
        width: 40,
        height: 12,
        cells: vec![vec![0; 40]; 12],
        back: vec![vec![0; 40]; 12],
        ..default()
    };
    // Solid floor at row 2.
    grid.cells[2].fill(2);
    // Destructible dirt wall at col 14, rows 3..=4.
    grid.cells[3][14] = 1;
    grid.cells[4][14] = 1;
    // Indestructible steel wall (raw 13) at col 20, rows 3..=5.
    grid.cells[3][20] = 13;
    grid.cells[4][20] = 13;
    grid.cells[5][20] = 13;

    let health = TerrainHealth::from_grid(&grid);
    let mut app = bro_app(0);
    app.insert_resource(grid);
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(CameraShake::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<crate::blows::DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_rolling_boulders.after(update_player));

    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);

    let boulder_ent = {
        let world = app.world_mut();
        // Place hero safely out of the way.
        let b = spawn_rolling_boulder(&mut world.commands(), Some(&sprites), (8, 3), true, 1.0);
        // Place a mook at col 11, row 3 right in the boulder's path.
        spawn_mook_entity(
            &mut world.commands(),
            &sprites,
            Vec2::new(11.0 * TILE, 2.5 * TILE),
            MookKind::Regular,
            false,
            false,
        );
        world.flush();
        b
    };
    place_hero(&mut app, Vec2::new(2.0 * TILE, 2.5 * TILE));

    // Launch boulder right (`+250 px/s`).
    app.world_mut()
        .entity_mut(boulder_ent)
        .get_mut::<RollingBoulder>()
        .unwrap()
        .launch();

    // Advance 0.6 s: must crush mook at col 11 and smash dirt wall at col 14!
    step_seconds(&mut app, 0.6);
    let alive_mooks = app
        .world_mut()
        .query::<&Mook>()
        .iter(app.world())
        .filter(|m| m.alive)
        .count();
    assert_eq!(alive_mooks, 0, "rolling boulder must crush mook in path");
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(14, 3),
        "rolling boulder must smash destructible dirt block at (14, 3)"
    );

    // Advance another 0.6 s: hits steel wall at col 20 and reverses direction!
    step_seconds(&mut app, 0.6);
    let b = app
        .world()
        .entity(boulder_ent)
        .get::<RollingBoulder>()
        .unwrap();
    assert!(
        b.vel.x < 0.0,
        "rolling boulder must reverse off indestructible steel wall (vel.x={})",
        b.vel.x
    );
    assert!(
        app.world().resource::<TerrainGrid>().is_solid(20, 3),
        "indestructible steel block must remain intact"
    );

    // Advance past `MAX_ROLL_TIME` (6.0 s): boulder shatters and despawns.
    step_seconds(&mut app, MAX_ROLL_TIME);
    assert!(
        app.world().get_entity(boulder_ent).is_err(),
        "rolling boulder must shatter and despawn after MAX_ROLL_TIME"
    );
    let _ = LAUNCH_SPEED_LEFT;
}

#[test]
fn temple3_caves_loads_and_triggers_air_flex_cutscene_272() {
    let (mut app, level) = temple_app("level_temple3_caves");
    assert_eq!((level.width, level.height), (256, 33));
    assert_eq!(level.meta.theme, 6);
    assert!(level.meta.only_triggers_win);

    // Enter End Level Area trigger [249, 20]..[254, 25]:
    // emits VictorySting (17, 14) immediately and Cutscene 272 (CutsceneAirFlex) at t = 3.0 s.
    place_hero(&mut app, Vec2::new(251.0 * TILE, 22.0 * TILE));
    step_frame(&mut app);
    let cues: Vec<LevelCue> = app
        .world_mut()
        .resource_mut::<Messages<LevelCue>>()
        .drain()
        .collect();
    assert!(
        cues.contains(&LevelCue { kind: 17, arg: 14 }),
        "End Level trigger must emit VictorySting (17, 14): {cues:?}"
    );
    step_seconds(&mut app, 3.1);
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(272),
        "level_temple3_caves End Level must launch Cutscene 272 (CutsceneAirFlex)"
    );
    assert!(app.world().resource::<CutsceneState>().active);
}

#[test]
fn temple4_dig_loads_and_executes_scripted_orders() {
    let (mut app, level) = temple_app("level_temple4_dig");
    assert_eq!((level.width, level.height), (73, 83));
    assert_eq!(level.meta.theme, 6);
    assert!(level.meta.only_triggers_win);

    // Bridge Scout trigger [11, 59]..[15, 62] gives Scout at (20, 60) Acting orders.
    place_hero(&mut app, Vec2::new(13.0 * TILE, 60.0 * TILE));
    step_frame(&mut app);
    let scout_acting = app
        .world_mut()
        .query::<(&Role, Option<&Acting>)>()
        .iter(app.world())
        .any(|(r, a)| r.0 == (20, 60) && a.is_some());
    assert!(
        scout_acting,
        "Bridge Scout trigger must give Scout at (20, 60) scripted Acting orders"
    );
}

#[test]
fn temple4_caves_enemy_death_trigger_collapses_at_frequency_4_and_triggers_273() {
    let (mut app, level) = temple_app("level_temple4_caves");
    assert_eq!((level.width, level.height), (247, 41));
    assert_eq!(level.meta.theme, 6);
    assert!(level.meta.only_triggers_win);

    // Verify TriggerKind::EnemyDeath { frequency: 4 } ('Crush big mook') parsed cleanly.
    let has_enemy_death = level.triggers.iter().any(|tr| {
        tr.kind == TriggerKind::EnemyDeath { frequency: 4 }
            && tr.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::Collapse {
                        col: 87,
                        row: 27,
                        ..
                    }
                )
            })
    });
    assert!(
        has_enemy_death,
        "level_temple4_caves must contain EnemyDeath(freq=4) collapsing (87, 27)"
    );

    // Cell (87, 27) starts solid (raw 43).
    assert!(
        app.world().resource::<TerrainGrid>().is_solid(87, 27),
        "target cell (87, 27) must start solid"
    );

    // Prime TriggerRuntime enemy tracker with one frame.
    step_frame(&mut app);

    // Collect 4 alive mooks in the level.
    let mook_ents: Vec<Entity> = app
        .world_mut()
        .query::<(Entity, &Mook)>()
        .iter(app.world())
        .filter(|(_, m)| m.alive)
        .take(4)
        .map(|(e, _)| e)
        .collect();
    assert_eq!(
        mook_ents.len(),
        4,
        "level_temple4_caves must have >= 4 mooks"
    );

    // Kill first 3 mooks: EnemyDeath(freq=4) must NOT fire yet!
    for &me in &mook_ents[..3] {
        app.world_mut()
            .entity_mut(me)
            .get_mut::<Mook>()
            .unwrap()
            .alive = false;
        step_frame(&mut app);
    }
    assert!(
        app.world().resource::<TerrainGrid>().is_solid(87, 27),
        "(87, 27) must remain solid after only 3 enemy deaths"
    );

    // Kill 4th mook: EnemyDeath(freq=4) fires immediately and collapses (87, 27)!
    app.world_mut()
        .entity_mut(mook_ents[3])
        .get_mut::<Mook>()
        .unwrap()
        .alive = false;
    step_frame(&mut app);
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(87, 27),
        "4th enemy death must fire EnemyDeath(freq=4) and collapse (87, 27)"
    );

    // Verify Helicopter trigger [222, 26]..[232, 40] activates dormant EndLevel [232, 32]..[239, 39],
    // which launches Cutscene 273 (CutsceneTeleportFlex) after 3.0 s.
    place_hero(&mut app, Vec2::new(226.0 * TILE, 30.0 * TILE));
    step_seconds(&mut app, 0.2);
    place_hero(&mut app, Vec2::new(235.0 * TILE, 35.0 * TILE));
    step_seconds(&mut app, 3.1);
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(273),
        "level_temple4_caves EndLevel must launch Cutscene 273 (CutsceneTeleportFlex)"
    );
    assert!(app.world().resource::<CutsceneState>().active);
}

fn check_flex_cutscene_assets(card: &BossCutscene) {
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
                    "flex cutscene {} must use US flag (flagus.rgba)",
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
fn flex_cutscenes_272_and_273_load_play_and_finish_mission_on_skip() {
    for id in [272usize, 273] {
        let card = boss_cutscene::by_id(id)
            .unwrap_or_else(|| panic!("cutscene {id} must exist in BOSS_CUTSCENES"));
        assert!((card.hold_at - 3.0).abs() < 1e-3);
        assert!((card.slowdown - 0.5).abs() < 1e-3);
        assert!((card.skip_after - 2.0).abs() < 1e-3);
        assert!(card.pause_music);
        assert!(!card.auto_end);
        assert!(
            card.finish_mission,
            "cutscene {id} has CutsceneFinishCampaign and must set finish_mission = true"
        );
        check_flex_cutscene_assets(card);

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

        // Input before `skip_after` (2.0 s) is ignored.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        step_frame(&mut app);
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = false;
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene {id} must ignore skip before skip_after=2.0"
        );

        // Advance past `hold_at` (3.0 s): holds until skipped.
        step_seconds(&mut app, 3.5);
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene {id} must hold at FadeoutFrame until skipped"
        );

        // Skip after `skip_after`: ends cleanly and emits LevelCue(7, 1).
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
