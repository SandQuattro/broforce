//! E2E verification for Philippines (`Territory::Philippines`, `WM_Village1(mouse)[0..=3]`):
//! - Mission 1: `LevelVillage` -> `level_ph_village` (`132x92`, `stage: 0`)
//! - Mission 2: `2 tier 5-6 mook door` -> `level_ph_mookdoor` (`210x84`, `stage: 1`)
//! - Mission 3: `Knife Suicide` -> `level_ph_knife_suicide` (`256x64`, `stage: 2`)
//! - Mission 4: `DolphBossShort` -> `level_ph_dolph_boss` (`189x44`, `stage: 3`)
//!
//! Verifies:
//! - 3D World Map `Territory::Philippines` metadata (`turn: 5`, `terror: 300`,
//!   `MISSING_TURNS == []`) and 4-stage progression.
//! - Clean loading & spawning of all 4 MS-NRBF-extracted Philippines missions.
//! - Cutscenes `101` (`Intro_Boss_Dolf`) and `300` (`SuicideMookCutscene` with `alpha_keys`
//!   and `auto_end`).
//! - `LevelEventActionType.TimeSlowdown` (9) smooth slowdown & recovery.
//! - `SpawnMooks` with `spawnSatan && mooksCount > 0` spawning `MookKind::BigGuy`.
//! - `DolfBoss` (`DolphLundrenSoldier` / `DolfLundgrenAI`): scripted `Orders`, health bar
//!   percentage, invincible revive loop, siege combat, and pit-fall permanent victory.

use std::time::Duration;

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::world_map::{MISSING_TURNS, TERRITORIES};
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::boss_cutscene::{BossCard, by_id, start_boss_cutscene, update_boss_cutscene};
use crate::bosses::{
    DOLF_INITIAL_HP, DOLF_REVIVE_HP, DolfBoss, InteractiveSprites, spawn_interactive_and_bosses,
    strike_dolf, update_dolf,
};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{BlindPulse, DoodadSprites, MookExtra, MookKind, spawn_doodads};
use crate::enemies::{Terrorcopter, spawn_world_hazards_and_bosses};
use crate::extraction::{ExtractionState, update_extraction};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};
use crate::world_map::progress::{State, next_mission, state};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn philippines_app(level: LevelData) -> App {
    let root = local_assets_dir();
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = bro_app(0);
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(BossCard::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<crate::flow::MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(sprites.clone());
    app.insert_resource(interactive.clone());
    app.insert_resource(images);
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.add_message::<BlindPulse>();
    app.add_message::<crate::blows::DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let world = app.world_mut();
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        spawn_interactive_and_bosses(&mut world.commands(), &interactive, &grid, &level);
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
        (strike_dolf, update_dolf, update_triggers, update_extraction)
            .chain()
            .after(update_player),
    );
    app
}

fn step_frames(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
}

fn set_camera(app: &mut App, pos: Vec2) {
    let mut cam = app
        .world_mut()
        .query_filtered::<&mut Transform, With<ParallaxCamera>>();
    let mut tf = cam.single_mut(app.world_mut()).unwrap();
    tf.translation.x = pos.x;
    tf.translation.y = pos.y;
}

#[test]
fn philippines_world_map_metadata_and_four_stage_progression() {
    assert_eq!(Territory::Philippines.theme(), BiomeTheme::Jungle);
    assert_eq!(Territory::Philippines.sky(), Sky::Day);
    assert!(
        MISSING_TURNS.is_empty(),
        "all 15 turn-gated story territories are now ported"
    );

    let def = TERRITORIES
        .iter()
        .find(|d| d.territory == Territory::Philippines)
        .expect("Philippines must be registered in world_map::TERRITORIES");
    assert_eq!(def.id, "philippines");
    assert_eq!(def.turn, 5);
    assert_eq!(def.terror, 300);
    assert!(!def.is_burning);
    assert!(!def.is_infested);
    assert_eq!(def.enemies.len(), 3);

    let m0 = mission_index("level_ph_village");
    let m1 = mission_index("level_ph_mookdoor");
    let m2 = mission_index("level_ph_knife_suicide");
    let m3 = mission_index("level_ph_dolph_boss");

    // Liberating the 5 pre-turn-5 territories opens Philippines at turn 5.
    let mut progress = CampaignProgress::default();
    for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if matches!(
            m.territory,
            Territory::Vietnam
                | Territory::Cambodia
                | Territory::Indonesia
                | Territory::HongKong
                | Territory::India
        ) {
            progress.mark_completed(idx);
        }
    }
    assert_eq!(state(def, &progress), State::Terrorists);
    assert_eq!(next_mission(Territory::Philippines, &progress), Some(m0));
    progress.mark_completed(m0);
    assert_eq!(next_mission(Territory::Philippines, &progress), Some(m1));
    progress.mark_completed(m1);
    assert_eq!(next_mission(Territory::Philippines, &progress), Some(m2));
    progress.mark_completed(m2);
    assert_eq!(next_mission(Territory::Philippines, &progress), Some(m3));
    progress.mark_completed(m3);
    assert_eq!(next_mission(Territory::Philippines, &progress), None);
    assert_eq!(state(def, &progress), State::Liberated);
}

#[test]
fn all_four_philippines_missions_load_and_spawn_cleanly() {
    let expected = [
        ("level_ph_village", 132, 92, 0),
        ("level_ph_mookdoor", 210, 84, 0),
        ("level_ph_knife_suicide", 256, 64, 0),
        ("level_ph_dolph_boss", 189, 44, 1),
    ];

    let root = local_assets_dir();
    for (id, w, h, expected_dolfs) in expected {
        let idx = mission_index(id);
        let level = load_mission_level(&root, idx);
        assert_eq!((level.width, level.height), (w, h), "{id} dimensions");
        assert_eq!(level.biome_theme(), BiomeTheme::Jungle, "{id} biome");

        let mut app = philippines_app(level);
        step_frames(&mut app, 10);

        let dolf_count = app
            .world_mut()
            .query::<&DolfBoss>()
            .iter(app.world())
            .count();
        assert_eq!(dolf_count, expected_dolfs, "{id} DolfBoss count");

        if expected_dolfs > 0 {
            let kopter_count = app
                .world_mut()
                .query::<&Terrorcopter>()
                .iter(app.world())
                .count();
            assert_eq!(
                kopter_count, 0,
                "DolphBossShort Miniboss var 2 must spawn DolfBoss, never Terrorcopter"
            );
        }
    }
}

#[test]
fn philippines_cutscenes_101_and_300_work_end_to_end() {
    // 101: Intro_Boss_Dolf card exists.
    let dolf_card = by_id(101).expect("Cutscene 101 (Intro_Boss_Dolf) must be extracted");
    assert!(!dolf_card.auto_end);
    assert!(!dolf_card.nodes.is_empty());

    // 300: SuicideMookCutscene has alpha fade curves, 0.95x speed, and auto-ends.
    let suicide_cut = by_id(300).expect("Cutscene 300 (SuicideMookCutscene) must be extracted");
    assert!(suicide_cut.auto_end);
    assert!((suicide_cut.speed - 0.95).abs() < 0.01);
    assert!(
        suicide_cut.nodes.iter().any(|n| !n.color_keys.is_empty()),
        "SuicideMookCutscene must have color.a fade curves"
    );

    // Run cutscene 300 to completion and verify it auto-ends cleanly.
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<Assets<Image>>()
        .init_resource::<CutsceneState>()
        .init_resource::<BossCard>()
        .init_resource::<PlayerInput>()
        .insert_resource(CutsceneQueue(Some(300)))
        .add_systems(Update, (start_boss_cutscene, update_boss_cutscene).chain());
    app.world_mut().spawn((
        ParallaxCamera,
        Projection::Orthographic(OrthographicProjection::default_2d()),
    ));

    step_frames(&mut app, 60);
    assert!(app.world().resource::<CutsceneState>().active);
    // 25.17s / 0.95 ~= 26.5s -> 1700 frames (~28.3s) finishes it automatically.
    step_frames(&mut app, 1700);
    assert!(
        !app.world().resource::<CutsceneState>().active,
        "SuicideMookCutscene must auto-finish once its clip ends"
    );
}

#[test]
fn knife_suicide_time_slowdown_and_big_guy_spawn() {
    let idx = mission_index("level_ph_knife_suicide");
    let level = load_mission_level(&local_assets_dir(), idx);
    assert!(
        level.triggers.iter().any(|t| t
            .actions
            .iter()
            .any(|a| matches!(a, TriggerActionDef::TimeSlowdown { .. }))),
        "Knife Suicide must parse TimeSlowdown trigger action"
    );

    let mut app = philippines_app(level);

    // 1. Trigger T[13] "Big Guys" (`bl=[178,6] ur=[181,24]`: `SpawnMooks ... mooks=1 satan=1`).
    let big_before = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|m| m.kind == MookKind::BigGuy)
        .count();
    place_hero(&mut app, Vec2::new(179.0 * TILE, 14.0 * TILE));
    set_camera(&mut app, Vec2::new(179.0 * TILE, 14.0 * TILE));
    step_frames(&mut app, 5);
    let big_after = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|m| m.kind == MookKind::BigGuy)
        .count();
    assert!(
        big_after > big_before,
        "SpawnMooks with spawnSatan && mooksCount > 0 must spawn MookKind::BigGuy"
    );

    // 2. Trigger T[12] "Suicide FlashBack" (`bl=[124,17] ur=[127,24]`):
    //    TimeSlowdown fires at delay 3.75s (scale=0.25, duration=0.5s).
    place_hero(&mut app, Vec2::new(125.0 * TILE, 20.0 * TILE));
    set_camera(&mut app, Vec2::new(125.0 * TILE, 20.0 * TILE));
    let mut saw_slow = false;
    for _ in 0..300 {
        step_frames(&mut app, 1);
        let scale = app.world().resource::<TriggerRuntime>().time_scale;
        if scale < 0.8 {
            saw_slow = true;
            break;
        }
    }
    assert!(
        saw_slow,
        "TimeSlowdown action must reduce TriggerRuntime.time_scale"
    );
    // Advance until recovery finishes.
    step_frames(&mut app, 120);
    assert!(
        (app.world().resource::<TriggerRuntime>().time_scale - 1.0).abs() < 0.01,
        "TimeSlowdown must smoothly recover time_scale back to 1.0"
    );
}

#[test]
fn dolf_boss_orders_revive_loop_and_pit_victory() {
    let idx = mission_index("level_ph_dolph_boss");
    let level = load_mission_level(&local_assets_dir(), idx);
    let mut app = philippines_app(level);

    // Locate Dolf spawned at (99, 22).
    let (dolf_entity, initial_hp, role_cell) = {
        let mut q = app.world_mut().query::<(Entity, &DolfBoss, &Role)>();
        let (e, d, r) = q
            .single(app.world())
            .expect("DolphBossShort must spawn 1 DolfBoss");
        (e, d.hp, r.0)
    };
    assert_eq!(initial_hp, DOLF_INITIAL_HP);
    assert_eq!(role_cell, (99, 22));

    // Walk hero into T[1] "Camera" (`bl=[79,0] ur=[84,41]`) to fire Orders targeting Dolf.
    place_hero(&mut app, Vec2::new(82.0 * TILE, 22.0 * TILE));
    set_camera(&mut app, Vec2::new(92.0 * TILE, 22.0 * TILE));
    step_frames(&mut app, 5);
    assert!(
        app.world().get::<Acting>(dolf_entity).is_some(),
        "CharacterAction targeting 'Boss' must attach Acting orders to DolfBoss"
    );

    // Damage Dolf down to <= 0 HP on solid ground -> downed, then revives after 2.0 s.
    {
        let mut dolf = app.world_mut().get_mut::<DolfBoss>(dolf_entity).unwrap();
        dolf.damage(DOLF_INITIAL_HP + 10, 0.0, 0.0);
        assert!(dolf.is_downed());
        assert_eq!(dolf.health_percentage(), 0.0);
    }
    step_frames(&mut app, 150); // 2.5 s -> crosses 2.0 s revive threshold.
    {
        let dolf = app.world().get::<DolfBoss>(dolf_entity).unwrap();
        assert_eq!(dolf.hp, DOLF_REVIVE_HP, "Dolf must revive with 120 HP");
        assert!(dolf.is_reviving(), "Dolf must enter revive animation");
        assert_eq!(dolf.health_percentage(), 1.0);
    }

    // Knock Dolf into the pit below the level -> permanent death & mission victory.
    {
        let mut dolf = app.world_mut().get_mut::<DolfBoss>(dolf_entity).unwrap();
        dolf.feet = Vec2::new(99.0 * TILE, -60.0);
        dolf.vel = Vec2::new(0.0, -300.0);
    }
    step_frames(&mut app, 4);
    assert!(
        app.world().get::<DolfBoss>(dolf_entity).is_none(),
        "Dolf must despawn permanently after falling into the pit"
    );
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "Dolf pit death must trigger level victory (DolphLundrenSoldier.Gib)"
    );
}
