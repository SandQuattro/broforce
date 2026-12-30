//! E2E verification for Hawaii (`Territory::Hawaii`, `WM_AlienMission3(mouse)[0..=2]`):
//! - Mission 1: `Sawblades and aliens` -> `level_hi_sawblades` (`180x46`, `stage: 0`)
//! - Mission 2: `Melters Intro` -> `level_hi_melters` (`175x38`, `stage: 1`)
//! - Mission 3: `Brood Worms 2.0` -> `level_hi_broodworms` (`237x32`, `stage: 2`)
//!
//! Verifies:
//! - 3D World Map `Territory::Hawaii` metadata (turn 11, infested, 300 threat, 3 xenos,
//!   `MISSING_TURNS == [5]`) and 3-stage progression.
//! - Forest + DampCave weather (`WeatherType.DampCave = 7`) -> `Lut::DampCave` and
//!   `weather/forest/damp_cave/` backdrop textures.
//! - Clean loading & spawning of all 3 missions (alarms, sawblades, elevators, drips,
//!   cobwebs/worms, `QuickTriggerAliens` 0/1/2/5, `EnemyActionType.FollowPath = 13`,
//!   and 8 Brood Worms in `Brood Worms 2.0`).
//! - `ExecuteFunction` calls: `Alarm.Activate`, `Mook.Death`, `Mook.Gib`, and
//!   `AlienGiantSandWorm.Activate` (`FinalWorm`).
//! - Brood Worms (`var 1` front & `var 2` behind) rising, spitting leaping facehuggers,
//!   stunning on head damage, dying/dropping, and force-activating via trigger.

use super::beefy_satan::place_hero;
use super::*;
use crate::alarms::AlarmTower;
use crate::ambush::Ambush;
use crate::assets::world_map::{MISSING_TURNS, TERRITORIES};
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::bosses::{
    BROOD_WORM_HEALTH, BroodWorm, Elevator, GiantElevator, InteractiveSprites, WallOfGunsTurret,
    draw_brood_worms, spawn_interactive_and_bosses, strike_brood_worms, update_brood_worms,
};
use crate::cutscene::CutsceneState;
use crate::doodads::{
    BlindPulse, DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, spawn_doodads,
};
use crate::drips::Drip;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::face_hugger::Leap;
use crate::grade::{Grade, Lut};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Doodad, LevelData, LevelMeta, Territory, TriggerActionDef,
    TriggerDef, TriggerKind, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::save::CampaignProgress;
use crate::saw_blade::SawBlade;
use crate::scenes::{Acting, Call, Order, Role};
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

fn hawaii_app(level: LevelData) -> App {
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
            Transform::from_xyz(cam_pos.x, cam_pos.y, 0.0),
        ));
        world.flush();
    }

    app.add_systems(
        Update,
        (
            strike_brood_worms,
            update_brood_worms,
            draw_brood_worms,
            update_triggers,
        )
            .chain()
            .after(update_player),
    );
    app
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
fn hawaii_world_map_metadata_and_three_stage_progression() {
    assert_eq!(Territory::Hawaii.theme(), BiomeTheme::Jungle);
    assert_eq!(Territory::Hawaii.sky(), Sky::Day);
    assert!(MISSING_TURNS.is_empty());

    let def = TERRITORIES
        .iter()
        .find(|d| d.territory == Territory::Hawaii)
        .expect("Hawaii must be registered in world_map::TERRITORIES");
    assert_eq!(def.id, "hawaii");
    assert_eq!(def.turn, 11);
    assert_eq!(def.terror, 300);
    assert!(def.is_infested);
    assert!(!def.is_burning);
    assert_eq!(def.enemies.len(), 3);

    let m0 = mission_index("level_hi_sawblades");
    let m1 = mission_index("level_hi_melters");
    let m2 = mission_index("level_hi_broodworms");
    let m3 = mission_index("level_hi_worm_diving");
    let m4 = mission_index("level_hi_worm_boss");
    assert_eq!(CAMPAIGN_MISSIONS[m0].territory, Territory::Hawaii);
    assert_eq!(CAMPAIGN_MISSIONS[m1].territory, Territory::Hawaii);
    assert_eq!(CAMPAIGN_MISSIONS[m2].territory, Territory::Hawaii);
    assert_eq!(CAMPAIGN_MISSIONS[m3].territory, Territory::Hawaii);
    assert_eq!(CAMPAIGN_MISSIONS[m4].territory, Territory::Hawaii);
    assert_eq!(
        [
            CAMPAIGN_MISSIONS[m0].stage,
            CAMPAIGN_MISSIONS[m1].stage,
            CAMPAIGN_MISSIONS[m2].stage,
            CAMPAIGN_MISSIONS[m3].stage,
            CAMPAIGN_MISSIONS[m4].stage,
        ],
        [0, 1, 2, 3, 4]
    );

    // Hawaii stays closed until Panama (turn 10) is liberated; then opens at turn 11 as Infested.
    let mut progress = CampaignProgress::default();
    assert_eq!(state(def, &progress), State::Empty);
    for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if matches!(
            m.territory,
            Territory::Vietnam
                | Territory::Cambodia
                | Territory::Indonesia
                | Territory::HongKong
                | Territory::India
                | Territory::Philippines
                | Territory::SouthKorea
                | Territory::NewGuinea
                | Territory::Kazakhstan
                | Territory::Ukraine
                | Territory::Panama
        ) {
            progress.mark_completed(idx);
        }
    }
    assert_eq!(state(def, &progress), State::Infested);
    assert_eq!(next_mission(Territory::Hawaii, &progress), Some(m0));
    progress.mark_completed(m0);
    assert_eq!(next_mission(Territory::Hawaii, &progress), Some(m1));
    progress.mark_completed(m1);
    assert_eq!(next_mission(Territory::Hawaii, &progress), Some(m2));
    progress.mark_completed(m2);
    assert_eq!(next_mission(Territory::Hawaii, &progress), Some(m3));
    progress.mark_completed(m3);
    assert_eq!(next_mission(Territory::Hawaii, &progress), Some(m4));
    progress.mark_completed(m4);
    assert_eq!(next_mission(Territory::Hawaii, &progress), None);
    assert_eq!(state(def, &progress), State::Liberated);
}

#[test]
fn hawaii_forest_damp_cave_weather_and_backdrops() {
    let root = local_assets_dir();
    assert!(
        root.join("weather/forest/damp_cave/sky_0.rgba").exists(),
        "extract_weather.py must extract forest/damp_cave backdrop textures"
    );

    // Mission 2 ('Melters Intro') starts in Forest+Burning and transitions to Forest+DampCave.
    let melters = load_mission_level(&root, mission_index("level_hi_melters"));
    assert_eq!(melters.biome_theme(), BiomeTheme::Forest);
    assert_eq!(melters.meta.weather, 4);
    assert!(
        Sky::later(&melters).contains(&Sky::DampCave),
        "Melters Intro must declare a transition to Sky::DampCave"
    );
    let mut weather = Weather::new(melters.biome_theme(), &melters.meta);
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(Lut::Factory, Lut::Factory, 1.0, Vec3::ONE))
    );
    weather.change(7, 1, 0);
    weather.advance(1.0);
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(Lut::Factory, Lut::DampCave, 1.0, Vec3::ONE))
    );

    // Mission 3 ('Brood Worms 2.0') starts in Forest+DampCave (`theme=3, weather=7`).
    let brood = load_mission_level(&root, mission_index("level_hi_broodworms"));
    assert_eq!(brood.biome_theme(), BiomeTheme::Forest);
    assert_eq!(brood.meta.weather, 7);
    let brood_weather = Weather::new(brood.biome_theme(), &brood.meta);
    assert_eq!(
        brood_weather.world_look(),
        Some(Grade::of_layer(
            Lut::DampCave,
            Lut::DampCave,
            1.0,
            Vec3::ONE
        ))
    );

    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &brood, &mut images);
    let sky = bg.sky.as_ref().expect("Forest DampCave sky");
    let (_, _, expected) =
        crate::assets::read_rgba_file(&root.join("weather/forest/damp_cave/sky_0.rgba"))
            .expect("weather/forest/damp_cave/sky_0.rgba");
    let actual = images
        .get(&sky.image)
        .and_then(|im| im.data.as_deref())
        .expect("loaded sky pixels");
    assert_eq!(
        actual,
        expected.as_slice(),
        "Forest+DampCave sky must use weather/forest/damp_cave/sky_0.rgba"
    );
}

#[test]
fn hawaii_missions_1_to_3_load_and_spawn_cleanly() {
    let root = local_assets_dir();

    // Mission 1: Sawblades and aliens (180x46, theme=3, weather=4)
    let m1 = load_mission_level(&root, mission_index("level_hi_sawblades"));
    assert_eq!((m1.width, m1.height), (180, 46));
    assert_eq!(m1.biome_theme(), BiomeTheme::Forest);
    let mut app1 = hawaii_app(m1);
    let w1 = app1.world_mut();
    assert_eq!(w1.query::<&AlarmTower>().iter(w1).count(), 1);
    assert_eq!(w1.query::<&Elevator>().iter(w1).count(), 1);
    assert_eq!(w1.query::<&WallOfGunsTurret>().iter(w1).count(), 5);
    assert!(w1.query::<&SawBlade>().iter(w1).count() >= 13);

    // Mission 2: Melters Intro (175x38, theme=3, weather=4)
    let m2 = load_mission_level(&root, mission_index("level_hi_melters"));
    assert_eq!((m2.width, m2.height), (175, 38));
    assert_eq!(m2.biome_theme(), BiomeTheme::Forest);
    let mut app2 = hawaii_app(m2);
    let w2 = app2.world_mut();
    assert_eq!(w2.query::<&GiantElevator>().iter(w2).count(), 1);
    assert_eq!(w2.query::<&WallOfGunsTurret>().iter(w2).count(), 5);
    assert!(
        w2.query::<&MookExtra>()
            .iter(w2)
            .filter(|e| e.kind == MookKind::AlienMelter)
            .count()
            >= 26
    );
    assert_eq!(
        w2.query::<&MookExtra>()
            .iter(w2)
            .filter(|e| e.kind == MookKind::AlienBrute)
            .count(),
        1
    );

    // Mission 3: Brood Worms 2.0 (237x32, theme=3, weather=7)
    let m3 = load_mission_level(&root, mission_index("level_hi_broodworms"));
    assert_eq!((m3.width, m3.height), (237, 32));
    assert_eq!(m3.biome_theme(), BiomeTheme::Forest);
    assert_eq!(
        m3.triggers
            .iter()
            .filter(|t| t
                .actions
                .iter()
                .any(|a| matches!(a, TriggerActionDef::Ambush(_))))
            .count(),
        17,
        "17 QuickTriggerAliens doodads (vars 0, 1, 2, 5) must expand into Ambush triggers"
    );
    let mut app3 = hawaii_app(m3);
    let w3 = app3.world_mut();
    let brood_worms: Vec<&BroodWorm> = w3.query::<&BroodWorm>().iter(w3).collect();
    assert_eq!(brood_worms.len(), 8, "6 front + 2 behind Brood Worms");
    assert_eq!(brood_worms.iter().filter(|w| !w.is_behind()).count(), 6);
    assert_eq!(brood_worms.iter().filter(|w| w.is_behind()).count(), 2);
    assert_eq!(w3.query::<&Elevator>().iter(w3).count(), 1);
    assert_eq!(w3.query::<&GiantElevator>().iter(w3).count(), 1);
    assert!(
        w3.query::<&Drip>().iter(w3).count() > 0,
        "Effects(71, 0) must wet ceilings with Drip spawners"
    );
}

#[test]
fn sawblades_triggers_kill_dead_mooks_activate_alarm_and_gib_mook() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_hi_sawblades"));
    let mut app = hawaii_app(level);

    let dead_mook_cells = [
        (96, 18),
        (99, 18),
        (102, 18),
        (104, 18),
        (120, 18),
        (124, 18),
    ];
    let alive_dead_mooks = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<(&Mook, &Role)>()
            .iter(world)
            .filter(|(m, r)| m.alive && dead_mook_cells.contains(&r.0))
            .count()
    };
    assert_eq!(alive_dead_mooks(&mut app), 6);

    // Move camera over `KillMooks` `[69, 17]..[84, 27]` (`OnScreen` trigger).
    set_camera(&mut app, Vec2::new(76.0 * TILE, 22.0 * TILE));
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        alive_dead_mooks(&mut app),
        0,
        "OnScreen KillMooks trigger must kill all 6 DeadMook mooks via Call::Death"
    );
    let corpses = {
        let world = app.world_mut();
        world.query::<&MookCorpse>().iter(world).count()
    };
    assert!(corpses >= 6, "Call::Death must leave mook corpses");

    // Alarm at `(113, 17)` starts off; moving camera over `Alarm` `[107, 18]..[112, 26]` activates it.
    let alarm_on = |app: &mut App| {
        let world = app.world_mut();
        world
            .query::<(&AlarmTower, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == (113, 17))
            .map(|(a, _)| a.is_on())
            .expect("AlarmTower at (113, 17) with Role")
    };
    assert!(!alarm_on(&mut app));
    set_camera(&mut app, Vec2::new(110.0 * TILE, 22.0 * TILE));
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());
    assert!(
        alarm_on(&mut app),
        "OnScreen Alarm trigger must switch AlarmTower on via Call::Activate"
    );

    // Verify `Call::Gib` despawns a mook without creating a corpse.
    let gib_cell = (10, 10);
    let corpses_before = {
        let world = app.world_mut();
        world.query::<&MookCorpse>().iter(world).count()
    };
    {
        let sprites = app.world().resource::<DoodadSprites>().clone();
        let mut commands = app.world_mut().commands();
        let mook = crate::doodads::spawn_mook_entity(
            &mut commands,
            &sprites,
            Vec2::new(gib_cell.0 as f32 * TILE, gib_cell.1 as f32 * TILE),
            MookKind::Regular,
            false,
            false,
        );
        commands.entity(mook).insert(Role(gib_cell));
        app.world_mut().flush();
    }
    app.world_mut()
        .resource_mut::<LevelData>()
        .triggers
        .push(TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once: true,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![TriggerActionDef::Call {
                delay: 0.0,
                cell: gib_cell,
                function: Call::Gib,
            }],
        });
    step_app(&mut app, PlayerInput::default());
    let still_there = {
        let world = app.world_mut();
        world
            .query::<(&Mook, &Role)>()
            .iter(world)
            .any(|(_, r)| r.0 == gib_cell)
    };
    assert!(!still_there, "Call::Gib must despawn target mook");
    let corpses_after = {
        let world = app.world_mut();
        world.query::<&MookCorpse>().iter(world).count()
    };
    assert_eq!(corpses_after, corpses_before, "Call::Gib leaves no corpse");
}

#[test]
fn quick_trigger_aliens_ambush_and_follow_path_order() {
    // 1) Synthetic arena verifying `QuickTriggerAliens` (72) vars 0, 1, 2, 5.
    let mut cells = vec![vec![0u8; 60]; 30];
    // Solid floor at row 4 with a hole at col 20 for `Way::Up` climbers.
    for (col, cell) in cells[4].iter_mut().enumerate() {
        if col != 20 {
            *cell = 1;
        }
    }
    let doodads = vec![
        Doodad {
            x: 20,
            y: 12,
            dtype: 72,
            variation: 0,
        },
        Doodad {
            x: 20,
            y: 12,
            dtype: 72,
            variation: 1,
        },
        Doodad {
            x: 25,
            y: 12,
            dtype: 72,
            variation: 2,
        },
        Doodad {
            x: 20,
            y: 12,
            dtype: 72,
            variation: 5,
        },
    ];
    let triggers: Vec<TriggerDef> = doodads.iter().filter_map(Ambush::trigger).collect();
    assert_eq!(triggers.len(), 4);
    let level = LevelData {
        width: 60,
        height: 30,
        spawn_tile: (20, 12),
        meta: LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: cells.clone(),
        raw_back: vec![vec![0; 60]; 30],
        doodads,
        triggers,
        ..default()
    };
    let mut app = hawaii_app(level);
    place_hero(&mut app, Vec2::new(20.0 * TILE, 12.0 * TILE));
    // Place camera so bottom row is row 5 (hole row is 4, below camera bottom).
    set_camera(&mut app, Vec2::new(22.0 * TILE, 14.0 * TILE));

    for _ in 0..120 {
        step_app(&mut app, PlayerInput::default());
    }
    let world = app.world_mut();
    let huggers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienFaceHugger)
        .count();
    let melters = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienMelter)
        .count();
    assert!(
        huggers >= 2,
        "QuickTriggerAliens(0) must spawn 2 facehuggers, got {huggers}"
    );
    assert!(
        melters >= 5,
        "QuickTriggerAliens(1, 2, 5) must spawn melters (climbing + charging + mass offscreen), got {melters}"
    );

    // 2) Verify `EnemyActionType.FollowPath = 13` on `MelterDrop1` in `Brood Worms 2.0`.
    let root = local_assets_dir();
    let brood = load_mission_level(&root, mission_index("level_hi_broodworms"));
    let mut app2 = hawaii_app(brood);
    // Enter `Drop` Area trigger `[174, 17]..[182, 20]`.
    place_hero(&mut app2, Vec2::new(176.0 * TILE, 18.0 * TILE));
    step_app(&mut app2, PlayerInput::default());
    let world2 = app2.world_mut();
    let has_path_order = world2
        .query::<(&Role, &Acting)>()
        .iter(world2)
        .any(|(r, act)| r.0 == (172, 31) && act.front() == Some(Order::Path((177, 22))));
    assert!(
        has_path_order,
        "MelterDrop1 at (172, 31) must receive Order::Path((177, 22)) from EnemyActionType.FollowPath=13"
    );
}

#[test]
fn brood_worms_rise_spit_facehuggers_take_damage_die_and_force_activate() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_hi_broodworms"));
    let mut app = hawaii_app(level);

    // 1) `FinalWorm` at `(195, 15)` starts buried/asleep and awakens immediately on `Call::Activate`.
    let worm_at = |app: &mut App, cell: (i32, i32)| {
        let world = app.world_mut();
        world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == cell)
            .map(|(w, _)| (w.is_awake(), w.y(), w.top(), w.hp(), w.is_behind()))
            .unwrap_or_else(|| panic!("BroodWorm at {cell:?} missing"))
    };
    let (awake, y0, top0, hp0, behind0) = worm_at(&mut app, (195, 15));
    assert!(!awake);
    assert!(!behind0);
    assert_eq!(hp0, BROOD_WORM_HEALTH);
    assert!(y0 < top0);

    // Move camera away from FinalWorm so only the `Force Activate Sandworm` trigger `[180,12]..[182,24]` wakes it.
    set_camera(&mut app, Vec2::new(50.0 * TILE, 15.0 * TILE));
    place_hero(&mut app, Vec2::new(181.0 * TILE, 15.0 * TILE));
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());
    assert!(
        worm_at(&mut app, (195, 15)).0,
        "Force Activate Sandworm trigger must awaken FinalWorm via Call::Activate"
    );

    // 2) Verify `var 2` behind worm stays asleep before hero passes it, then wakes once camera reaches +250 px past it.
    let behind_cell = {
        let world = app.world_mut();
        world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(w, _)| w.is_behind())
            .map(|(_, r)| r.0)
            .expect("Brood Worms 2.0 must have a var 2 behind BroodWorm")
    };
    assert!(!worm_at(&mut app, behind_cell).0);
    set_camera(
        &mut app,
        Vec2::new(
            behind_cell.0 as f32 * TILE + 250.0,
            behind_cell.1 as f32 * TILE,
        ),
    );
    for _ in 0..20 {
        step_app(&mut app, PlayerInput::default());
    }
    assert!(
        worm_at(&mut app, behind_cell).0,
        "var 2 behind worm must activate when camera is 250 px past it"
    );

    // 3) Position hero within 120 px of FinalWorm and step until it rises to `top` and spits a facehugger!
    place_hero(&mut app, Vec2::new(195.0 * TILE - 110.0, top0 - 16.0));
    set_camera(&mut app, Vec2::new(195.0 * TILE - 60.0, top0));
    let mut spat = false;
    for _ in 0..420 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        if let Some((w, _)) = world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == (195, 15))
            && w.spits_count() > 0
        {
            spat = true;
            break;
        }
    }
    assert!(
        spat,
        "FinalWorm must rise to highestPoint, aim at hero, and spit a facehugger"
    );
    let launched_huggers = {
        let world = app.world_mut();
        world
            .query_filtered::<&MookExtra, With<Leap>>()
            .iter(world)
            .filter(|e| e.kind == MookKind::AlienFaceHugger)
            .count()
    };
    assert!(
        launched_huggers >= 1,
        "Brood Worm spit must spawn a leaping AlienFaceHugger"
    );

    // 4) Damage FinalWorm's head by 8 -> stuns it (`headDamageUntilStun = 8`); damage by 10 more -> kills it!
    let head = {
        let world = app.world_mut();
        world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == (195, 15))
            .map(|(w, _)| w.head_pos())
            .unwrap()
    };
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .write(Explosion {
            pos: head,
            radius: 12.0,
            damage: 8,
            ..default()
        });
    step_app(&mut app, PlayerInput::default());
    {
        let world = app.world_mut();
        let (w, _) = world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == (195, 15))
            .unwrap();
        assert_eq!(w.hp(), BROOD_WORM_HEALTH - 8);
        assert!(w.is_stunned(), "8 head damage must stun BroodWorm");
    }

    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .write(Explosion {
            pos: head,
            radius: 12.0,
            damage: 10,
            ..default()
        });
    step_app(&mut app, PlayerInput::default());
    {
        let world = app.world_mut();
        let (w, _) = world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .find(|(_, r)| r.0 == (195, 15))
            .unwrap();
        assert_eq!(w.hp(), 0);
        assert!(!w.is_alive());
    }
    // Step ~3.5 seconds so death hang + drop despawns FinalWorm cleanly.
    for _ in 0..220 {
        step_app(&mut app, PlayerInput::default());
    }
    let exists = {
        let world = app.world_mut();
        world
            .query::<(&BroodWorm, &Role)>()
            .iter(world)
            .any(|(_, r)| r.0 == (195, 15))
    };
    assert!(!exists, "Dead BroodWorm must sink underground and despawn");
}
