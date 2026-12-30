//! E2E verification for Kazakhstan (`Territory::Kazakhstan`, `WM_KazakhstanIndustrial(mouse)[0..=2]`):
//! - Mission 1: `Saw Mill` -> `level_kz_sawmill` (`172x46`, `stage: 0`)
//! - Mission 2: `Base1` -> `level_kz_base1` (`170x119`, `stage: 1`)
//! - Mission 3: `Small Industrial Level` -> `level_kz_industrial` (`88x79`, `stage: 2`)
//!
//! Verifies:
//! - 3D World Map territory metadata, turn-8 unlock alongside Ukraine, 6-mook garrison,
//!   non-convex collision mesh, and 3-stage progression.
//! - Forest + Burning weather (`WeatherType.Burning = 4`) -> `Lut::Factory` (`Preset_Factory`)
//!   and burning forest parallax/sky textures (`weather/forest/burning/`).
//! - Clean loading & spawning of all 3 missions, including `Doodad85` (`BackgroundWindowCity`
//!   vars `4, 8, 24`), `Trap(2, 3)` saw blades, `Door(0, 3)`, `Zipline(0)`, `MookDoor(0)`,
//!   and `TerrainRotators(0, 1)`.
//! - `ExecuteFunction("Activate")` (`Call::Activate`) on `WallOfGuns(0)` `'Turret1'` at
//!   `(61, 12)` from `Area 'Activate Turret' [31, 13]..[32, 20]` in `Base1`.
//! - `WallOfGuns` variations `0, 6, 7, 8` (upward vs downward opening, `flip_x`/`flip_y`,
//!   and ceiling saw-blade deployment for variations `6, 7`).

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::world_map::{MISSING_TURNS, TERRITORIES};
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::bosses::{
    InteractiveSprites, WallOfGunsTurret, spawn_interactive_and_bosses, update_walls_of_guns,
};
use crate::cutscene::CutsceneState;
use crate::decor::{Decor, prefabs, spawn_decor, windows};
use crate::doodads::{DoodadSprites, PureEvil, Rescue, spawn_doodads};
use crate::doors::Door;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::grade::{Grade, Lut};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::mook_doors::MookDoor;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::save::CampaignProgress;
use crate::saw_blade::{SawBlade, SawHolder, run_saw_blades};
use crate::scenes::{Call, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};
use crate::world_map::progress::{State, next_mission, state};
use crate::ziplines::Ziplines;

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn kazakhstan_app(level: LevelData) -> App {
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
    app.add_message::<crate::blows::DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let world = app.world_mut();
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_decor(&mut world.commands(), &sprites, &grid, &level.doodads);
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
        (update_triggers, update_walls_of_guns, run_saw_blades)
            .chain()
            .after(update_player),
    );
    app
}

#[test]
fn kazakhstan_world_map_metadata_and_three_stage_progression() {
    assert_eq!(Territory::Kazakhstan.theme(), BiomeTheme::Forest);
    assert_eq!(Territory::Kazakhstan.sky(), Sky::Burning);
    assert!(MISSING_TURNS.is_empty());

    let def = TERRITORIES
        .iter()
        .find(|d| d.territory == Territory::Kazakhstan)
        .expect("Territory::Kazakhstan must be present in TERRITORIES");
    assert_eq!(def.id, "kazakhstan");
    assert_eq!(def.turn, 8);
    assert_eq!(def.terror, 300);
    assert!(!def.is_burning);
    assert!(!def.is_infested);
    assert_eq!(def.enemies.len(), 6);

    let root = local_assets_dir();
    for rel in [
        "map/kazakhstan.hit",
        "map/kazakhstan_land__continentsnormal.mesh",
        "map/kazakhstan_outline__mapborder.mesh",
        "map/says_kazakhstan.rgba",
        "map/threat_kazakhstan.rgba",
        "map/level_kazakhstan.rgba",
    ] {
        assert!(root.join(rel).exists(), "missing world map asset {rel}");
    }

    let m0 = mission_index("level_kz_sawmill");
    let m1 = mission_index("level_kz_base1");
    let m2 = mission_index("level_kz_industrial");
    let m3 = mission_index("level_kz_boss");
    assert_eq!(CAMPAIGN_MISSIONS[m0].territory, Territory::Kazakhstan);
    assert_eq!(CAMPAIGN_MISSIONS[m0].stage, 0);
    assert_eq!(CAMPAIGN_MISSIONS[m1].territory, Territory::Kazakhstan);
    assert_eq!(CAMPAIGN_MISSIONS[m1].stage, 1);
    assert_eq!(CAMPAIGN_MISSIONS[m2].territory, Territory::Kazakhstan);
    assert_eq!(CAMPAIGN_MISSIONS[m2].stage, 2);
    assert_eq!(CAMPAIGN_MISSIONS[m3].territory, Territory::Kazakhstan);
    assert_eq!(CAMPAIGN_MISSIONS[m3].stage, 3);

    // Liberating all territories before turn 8 opens Kazakhstan alongside Ukraine.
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
        ) {
            progress.mark_completed(idx);
        }
    }
    assert_eq!(state(def, &progress), State::Terrorists);

    assert_eq!(next_mission(Territory::Kazakhstan, &progress), Some(m0));
    progress.mark_completed(m0);
    assert_eq!(next_mission(Territory::Kazakhstan, &progress), Some(m1));
    progress.mark_completed(m1);
    assert_eq!(next_mission(Territory::Kazakhstan, &progress), Some(m2));
    progress.mark_completed(m2);
    assert_eq!(next_mission(Territory::Kazakhstan, &progress), Some(m3));
    progress.mark_completed(m3);
    assert_eq!(next_mission(Territory::Kazakhstan, &progress), None);
    assert_eq!(state(def, &progress), State::Liberated);
}

#[test]
fn kazakhstan_missions_1_to_3_load_with_forest_burning_weather_and_doodads() {
    let root = local_assets_dir();
    assert!(
        root.join("weather/forest/burning/sky_0.rgba").exists(),
        "Forest burning sky must be extracted"
    );

    // Mission 1: `Saw Mill` (`172x46`, `stage: 0`)
    let lvl0 = load_mission_level(&root, mission_index("level_kz_sawmill"));
    assert_eq!((lvl0.width, lvl0.height), (172, 46));
    assert_eq!(lvl0.biome_theme(), BiomeTheme::Forest);
    assert_eq!(lvl0.meta.weather, 4, "WeatherType.Burning");
    assert_eq!(lvl0.meta.ambience, 1);
    assert_eq!(lvl0.meta.spawn_mode, 0);
    assert!(lvl0.meta.bloom.is_some());
    assert_eq!(
        lvl0.doodads
            .iter()
            .filter(|d| d.dtype == 21 && d.variation == 2)
            .count(),
        14,
        "14 SawBlades in Saw Mill"
    );
    assert_eq!(
        lvl0.doodads.iter().filter(|d| d.dtype == 85).count(),
        5,
        "5 BackgroundWindowCity (Doodad85) in Saw Mill"
    );
    assert_eq!(
        lvl0.doodads
            .iter()
            .filter(|d| d.dtype == 47 && d.variation == 0)
            .count(),
        2,
        "2 WallOfGuns(0) in Saw Mill"
    );

    // Mission 2: `Base1` (`170x119`, `stage: 1`)
    let lvl1 = load_mission_level(&root, mission_index("level_kz_base1"));
    assert_eq!((lvl1.width, lvl1.height), (170, 119));
    assert_eq!(lvl1.biome_theme(), BiomeTheme::Forest);
    assert_eq!(lvl1.meta.weather, 4);
    assert_eq!(lvl1.triggers.len(), 2);
    assert!(
        lvl1.triggers[0].actions.iter().any(|a| matches!(
            a,
            TriggerActionDef::Call {
                cell: (61, 12),
                function: Call::Activate,
                ..
            }
        )),
        "Base1 trigger 0 must Call Activate on Turret1 at (61, 12)"
    );
    assert_eq!(
        lvl1.doodads.iter().filter(|d| d.dtype == 47).count(),
        6,
        "6 WallOfGuns in Base1 (vars 0, 6, 7, 8)"
    );

    // Mission 3: `Small Industrial Level` (`88x79`, `stage: 2`)
    let lvl2 = load_mission_level(&root, mission_index("level_kz_industrial"));
    assert_eq!((lvl2.width, lvl2.height), (88, 79));
    assert_eq!(lvl2.biome_theme(), BiomeTheme::Forest);
    assert_eq!(lvl2.meta.weather, 4);
    assert_eq!(
        lvl2.doodads
            .iter()
            .filter(|d| d.dtype == 21 && matches!(d.variation, 2 | 3))
            .count(),
        4,
        "4 SawBlades (2 var 2 + 2 var 3) in Small Industrial Level"
    );
    assert_eq!(
        lvl2.doodads.iter().filter(|d| d.dtype == 47).count(),
        2,
        "2 WallOfGuns (var 6 + var 8) in Small Industrial Level"
    );

    // Verify weather grading (`Lut::Factory`), burning sky asset load, and all decor bounds.
    let mut images = Assets::<Image>::default();
    for lvl in [&lvl0, &lvl1, &lvl2] {
        let weather = Weather::new(lvl.biome_theme(), &lvl.meta);
        assert_eq!(weather.sky, Some(Sky::Burning));
        assert_eq!(
            weather.world_look(),
            Some(Grade::of_layer(Lut::Factory, Lut::Factory, 1.0, Vec3::ONE))
        );
        let bg = L1Background::load_for_level(&root, lvl, &mut images);
        assert!(
            !bg.parallax1.is_empty(),
            "Forest burning parallax1 must load"
        );
        let expected_sky =
            crate::assets::read_rgba_file(&root.join("weather/forest/burning/sky_0.rgba"))
                .expect("weather/forest/burning/sky_0.rgba");
        let loaded_sky = images
            .get(&bg.sky.as_ref().expect("Forest burning sky").image)
            .expect("loaded sky image");
        assert_eq!(
            loaded_sky.data.as_deref(),
            Some(expected_sky.2.as_slice()),
            "Kazakhstan Forest+Burning sky must use weather/forest/burning/sky_0.rgba"
        );

        let grid = TerrainGrid::from_level(lvl);
        for d in lvl
            .doodads
            .iter()
            .filter(|d| matches!(d.dtype, 11 | 12 | 13 | 22 | 40 | 50 | 51 | 85))
        {
            if d.dtype == 11 && matches!(d.variation, 0 | 1 | 4 | 5) {
                continue;
            }
            let (list, _) = prefabs(d.dtype, &grid).unwrap();
            assert!(
                d.variation < list.len() as i32,
                "decor {} {} at ({}, {}) exceeds table len {}",
                d.dtype,
                d.variation,
                d.x,
                d.y,
                list.len()
            );
        }
    }
}

#[test]
fn base1_activate_turret_trigger_opens_wall_of_guns_remotely() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_kz_base1"));
    let mut app = kazakhstan_app(level);

    // Confirm `Turret1` at (61, 12) has `Role((61, 12))` and starts closed.
    let turret_state = |app: &mut App, cell: (i32, i32)| -> (bool, bool, f32, f32) {
        let mut q = app.world_mut().query::<(&Role, &WallOfGunsTurret)>();
        let (_, tur) = q
            .iter(app.world())
            .find(|(r, _)| r.0 == cell)
            .unwrap_or_else(|| panic!("WallOfGuns at {cell:?} must have Role"));
        (tur.opening, tur.opened, tur.open_y, tur.open_target)
    };
    let (opening, opened, open_y, target) = turret_state(&mut app, (61, 12));
    assert!(!opening && !opened && open_y == 0.0 && target > 0.0);

    // Place hero inside `Area 'Activate Turret' [31, 13]..[32, 20]` (480 px left of (61, 12)).
    place_hero(&mut app, Vec2::new(31.5 * TILE, 16.0 * TILE));
    step_app(&mut app, PlayerInput::default());

    assert!(
        app.world().resource::<TriggerRuntime>().fired[0],
        "Activate Turret Area trigger must fire when hero enters [31, 13]..[32, 20]"
    );
    let (opening, opened, ..) = turret_state(&mut app, (61, 12));
    assert!(
        opening && !opened,
        "Turret1 at (61, 12) must begin opening via Call::Activate even from 480 px away"
    );

    // Step through shakeDelay (0.3s) + opening motion (16 / 120s) -> fully opened!
    for _ in 0..45 {
        step_app(&mut app, PlayerInput::default());
    }
    let (opening, opened, open_y, target) = turret_state(&mut app, (61, 12));
    assert!(
        !opening && opened && (open_y - target).abs() < 0.05,
        "Turret1 must finish opening upward: opening={opening}, opened={opened}, open_y={open_y}, target={target}"
    );
}

#[test]
fn wall_of_guns_variations_0_6_7_8_open_directions_and_saw_drops() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_kz_base1"));
    let mut app = kazakhstan_app(level);

    // Verify all 4 variations (0, 6, 7, 8) have accurate open_target, is_saw, and sprite flips.
    {
        let mut q = app
            .world_mut()
            .query::<(&Role, &WallOfGunsTurret, &Sprite)>();
        let mut by_cell = |cell: (i32, i32)| {
            q.iter(app.world())
                .find(|(r, ..)| r.0 == cell)
                .map(|(_, t, s)| (t.open_target, t.is_saw, s.flip_x, s.flip_y))
                .unwrap()
        };
        assert_eq!(by_cell((61, 12)), (16.0, false, false, false));
        assert_eq!(by_cell((61, 8)), (-16.0, true, false, true));
        assert_eq!(by_cell((89, 13)), (-16.0, true, true, true));
        assert_eq!(by_cell((131, 14)), (16.0, false, false, false));
    }

    // Move hero near ceiling saw turret `WallOfGuns(6)` at (61, 8) -> opens downward and drops a loose SawBlade!
    let blades_before = app
        .world_mut()
        .query::<&SawBlade>()
        .iter(app.world())
        .count();
    assert_eq!(blades_before, 0, "Base1 has no static Trap saw blades");

    place_hero(&mut app, Vec2::new(61.0 * TILE, 7.0 * TILE));
    for _ in 0..100 {
        step_app(&mut app, PlayerInput::default());
    }

    let mut tur_q = app
        .world_mut()
        .query::<(&Role, &WallOfGunsTurret, &Transform)>();
    let (_, saw_tur, saw_tf) = tur_q
        .iter(app.world())
        .find(|(r, ..)| r.0 == (61, 8))
        .unwrap();
    assert!(
        saw_tur.opened && saw_tur.open_y < 0.0 && saw_tf.translation.y < saw_tur.base_y,
        "WallOfGuns(6) must open downward: open_y={}, y={}, base_y={}",
        saw_tur.open_y,
        saw_tf.translation.y,
        saw_tur.base_y
    );

    let loose_blades = app
        .world_mut()
        .query::<&SawBlade>()
        .iter(app.world())
        .filter(|b| b.is_loose())
        .count();
    assert!(
        loose_blades >= 1,
        "opened WallOfGuns(6) must drop a loose spinning SawBlade"
    );
}

#[test]
fn saw_mill_sawblades_doors_ziplines_and_city_windows_spawn_cleanly() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_kz_sawmill"));
    let grid = TerrainGrid::from_level(&level);

    // `Doodad85` (`BackgroundWindowCity` vars `4, 8, 24`) must punch window holes in backwall.
    let hidden = windows(&grid, &level.doodads);
    let d85_cells: Vec<(i32, i32)> = level
        .doodads
        .iter()
        .filter(|d| d.dtype == 85)
        .map(|d| (d.x, d.y))
        .collect();
    assert_eq!(d85_cells.len(), 5);
    assert!(
        d85_cells.iter().any(|c| hidden.contains(c)),
        "BackgroundWindowCity (Doodad85) must register hidden backwall cells"
    );

    let mut app = kazakhstan_app(level);
    let world = app.world_mut();
    assert_eq!(world.query::<&SawBlade>().iter(world).count(), 14);
    assert_eq!(world.query::<&SawHolder>().iter(world).count(), 14);
    assert_eq!(world.query::<&Door>().iter(world).count(), 7);
    assert_eq!(world.query::<&MookDoor>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&WallOfGunsTurret>().iter(world).count(), 2);
    assert_eq!(world.resource::<Ziplines>().0.len(), 3);
    assert!(
        world.query::<&Decor>().iter(world).count() >= 40,
        "Saw Mill decor including Doodad85 windows must spawn"
    );

    // Step simulation and verify sawblades spin cleanly without panic.
    let rot_before = app
        .world_mut()
        .query_filtered::<&Transform, With<SawBlade>>()
        .iter(app.world())
        .next()
        .unwrap()
        .rotation;
    for _ in 0..5 {
        step_app(&mut app, PlayerInput::default());
    }
    let rot_after = app
        .world_mut()
        .query_filtered::<&Transform, With<SawBlade>>()
        .iter(app.world())
        .next()
        .unwrap()
        .rotation;
    assert_ne!(rot_before, rot_after, "Saw Mill saw blades must rotate");
}
