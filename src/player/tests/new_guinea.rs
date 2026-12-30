//! E2E verification for New Guinea (`Territory::NewGuinea`, `WM_Bombardment2(mouse)[0..=2]`):
//! - Mission 1: `0 A v1` -> `level_ng_bombardment` (`335x86`, `stage: 0`)
//! - Mission 2: `LevelScout1` -> `level_ng_scout` (`230x90`, `stage: 1`)
//! - Mission 3: `LevelTanks` -> `level_ng_tanks` (`160x120`, `stage: 2`)
//!
//! Verifies:
//! - 3D World Map territory metadata, unlock turn, burning state, and 3-stage progression.
//! - Clean loading of all 3 Burning Jungle missions, `caveFog[5]` (`Doodad79` var `5`),
//!   `Doodad80` (`Haze` + `Emitter`), `Vehicle(5)` (`MookArtilleryTruck`), `MookDoor(7)`,
//!   `Mook(6)` (`MookMech`), `HangingDoodads(0)` (`Beehive`), and `AlienTerrainDecoration(9)` web.
//! - Scripted `Character` orders for `DoodadType.Vehicle (7)`:
//!   - `DumpTruck` / `DumpTruck2` `Order::Alert` charging in `level_ng_bombardment`.
//!   - `Launcher` (`MookTankMookLauncher`) `Order::Face(57, 0.4)` + `Order::Alert` in `level_ng_tanks`.
//! - `BurnBridge` + `Collapse` bridge sequence in `level_ng_scout`.

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::world_map::{MISSING_TURNS, TERRITORIES};
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::beehive::Beehive;
use crate::bosses::{InteractiveSprites, MookMech, spawn_interactive_and_bosses};
use crate::cutscene::CutsceneState;
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::heat_haze::Haze;
use crate::hell_air::Emitter;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::mook_doors::MookDoor;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, WreckBlast};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Order, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::artillery::MookArtilleryTruck;
use crate::vehicles::dump_truck::{MookDumpTruck, drive_dump_trucks};
use crate::vehicles::tanks::{MookTank, TankKind, drive_tanks};
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};
use crate::world_map::progress::{State, next_mission, state};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn new_guinea_app(level: LevelData) -> App {
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let sprites = DoodadSprites::default();
    let interactive = InteractiveSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&local_assets_dir(), &mut images);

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
    app.insert_resource(DoodadSprites::default());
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
        (update_triggers, drive_dump_trucks, drive_tanks)
            .chain()
            .after(update_player),
    );
    app
}

fn move_camera(app: &mut App, pos: Vec2) {
    let mut cam = app
        .world_mut()
        .query_filtered::<&mut Transform, With<ParallaxCamera>>();
    let mut tf = cam.single_mut(app.world_mut()).unwrap();
    tf.translation.x = pos.x;
    tf.translation.y = pos.y;
}

#[test]
fn new_guinea_world_map_metadata_and_three_stage_progression() {
    assert_eq!(Territory::NewGuinea.theme(), BiomeTheme::BurningJungle);
    assert_eq!(Territory::NewGuinea.sky(), Sky::Burning);
    assert!(MISSING_TURNS.is_empty());

    let def = TERRITORIES
        .iter()
        .find(|d| d.territory == Territory::NewGuinea)
        .expect("Territory::NewGuinea must be present in TERRITORIES");
    assert_eq!(def.id, "newguinea");
    assert_eq!(def.turn, 6);
    assert_eq!(def.terror, 280);
    assert!(def.is_burning);
    assert!(!def.is_infested);
    assert_eq!(def.enemies.len(), 3);

    let m0 = mission_index("level_ng_bombardment");
    let m1 = mission_index("level_ng_scout");
    let m2 = mission_index("level_ng_tanks");
    let m3 = mission_index("level_ng_boss");
    assert_eq!(CAMPAIGN_MISSIONS[m0].territory, Territory::NewGuinea);
    assert_eq!(CAMPAIGN_MISSIONS[m0].stage, 0);
    assert_eq!(CAMPAIGN_MISSIONS[m1].territory, Territory::NewGuinea);
    assert_eq!(CAMPAIGN_MISSIONS[m1].stage, 1);
    assert_eq!(CAMPAIGN_MISSIONS[m2].territory, Territory::NewGuinea);
    assert_eq!(CAMPAIGN_MISSIONS[m2].stage, 2);
    assert_eq!(CAMPAIGN_MISSIONS[m3].territory, Territory::NewGuinea);
    assert_eq!(CAMPAIGN_MISSIONS[m3].stage, 3);

    // Liberating all territories before turn 6 opens New Guinea as Burning.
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
        ) {
            progress.mark_completed(idx);
        }
    }
    assert_eq!(state(def, &progress), State::Burning);

    assert_eq!(next_mission(Territory::NewGuinea, &progress), Some(m0));
    progress.mark_completed(m0);
    assert_eq!(next_mission(Territory::NewGuinea, &progress), Some(m1));
    progress.mark_completed(m1);
    assert_eq!(next_mission(Territory::NewGuinea, &progress), Some(m2));
    progress.mark_completed(m2);
    assert_eq!(next_mission(Territory::NewGuinea, &progress), Some(m3));
    progress.mark_completed(m3);
    assert_eq!(next_mission(Territory::NewGuinea, &progress), None);
    assert_eq!(state(def, &progress), State::Liberated);
}

#[test]
fn new_guinea_missions_1_to_3_load_with_burning_jungle_fog_decor_and_doodads() {
    let root = local_assets_dir();

    // Mission 1: `0 A v1` (`335x86`, `stage: 0`)
    let lvl0 = load_mission_level(&root, mission_index("level_ng_bombardment"));
    assert_eq!((lvl0.width, lvl0.height), (335, 86));
    assert_eq!(lvl0.biome_theme(), BiomeTheme::BurningJungle);
    assert_eq!(lvl0.meta.spawn_mode, 1);
    assert_eq!(lvl0.meta.weather, 1);
    assert_eq!(lvl0.meta.ambience, 1);
    assert!(lvl0.meta.bloom.is_some());
    assert_eq!(
        lvl0.doodads
            .iter()
            .filter(|d| d.dtype == 7 && d.variation == 11)
            .count(),
        4,
        "4 DumpTrucks in 0 A v1"
    );
    assert_eq!(
        lvl0.doodads
            .iter()
            .filter(|d| d.dtype == 79 && d.variation == 5)
            .count(),
        2,
        "2 caveFog(5) in 0 A v1"
    );
    assert_eq!(
        lvl0.doodads
            .iter()
            .filter(|d| d.dtype == 70 && d.variation == 9)
            .count(),
        1,
        "1 AlienTerrainDecoration(9) cobweb in 0 A v1"
    );

    // Confirm `fog_79_0`..=`fog_79_5` all load cleanly for BurningJungle.
    let mut images = Assets::<Image>::default();
    let bg0 = L1Background::load_for_level(&root, &lvl0, &mut images);
    for var in 0..=5 {
        assert!(
            bg0.by_name.contains_key(&format!("fog_79_{var}")),
            "BurningJungle background must include fog_79_{var}"
        );
    }

    // Confirm both DumpTruck triggers serialize `Orders` targeting (268, 14) and (251, 15).
    let truck_orders: Vec<(i32, i32)> = lvl0
        .triggers
        .iter()
        .flat_map(|tr| tr.actions.iter())
        .filter_map(|a| match a {
            TriggerActionDef::Orders { cell, orders, .. } if orders == &[Order::Alert] => {
                Some(*cell)
            }
            _ => None,
        })
        .collect();
    assert!(truck_orders.contains(&(268, 14)), "{truck_orders:?}");
    assert!(truck_orders.contains(&(251, 15)), "{truck_orders:?}");

    // Mission 2: `LevelScout1` (`230x90`, `stage: 1`)
    let lvl1 = load_mission_level(&root, mission_index("level_ng_scout"));
    assert_eq!((lvl1.width, lvl1.height), (230, 90));
    assert_eq!(lvl1.biome_theme(), BiomeTheme::BurningJungle);
    assert_eq!(lvl1.meta.spawn_mode, 0);
    assert_eq!(
        lvl1.doodads
            .iter()
            .filter(|d| d.dtype == 7 && d.variation == 5)
            .count(),
        2,
        "2 ArtilleryTrucks Vehicle(5) in LevelScout1"
    );
    assert_eq!(
        lvl1.doodads
            .iter()
            .filter(|d| d.dtype == 10 && d.variation == 7)
            .count(),
        2,
        "2 MookDoor(7) in LevelScout1"
    );

    // Mission 3: `LevelTanks` (`160x120`, `stage: 2`)
    let lvl2 = load_mission_level(&root, mission_index("level_ng_tanks"));
    assert_eq!((lvl2.width, lvl2.height), (160, 120));
    assert_eq!(lvl2.biome_theme(), BiomeTheme::BurningJungle);
    assert_eq!(lvl2.meta.spawn_mode, 0);
    assert_eq!(
        lvl2.doodads
            .iter()
            .filter(|d| d.dtype == 79 && d.variation == 5)
            .count(),
        3,
        "3 caveFog(5) in LevelTanks"
    );
    let has_launcher_orders = lvl2.triggers.iter().any(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::Orders {
                    cell: (71, 15),
                    orders,
                    ..
                } if orders == &[Order::Face(57, 0.4), Order::Alert]
            )
        })
    });
    assert!(
        has_launcher_orders,
        "LevelTanks must have Launcher Orders Face(57, 0.4) + Alert for (71, 15)"
    );
}

#[test]
fn dump_trucks_in_mission_1_charge_on_scripted_alert_order() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_ng_bombardment"));
    let mut app = new_guinea_app(level);

    // Place hero far away so DumpTrucks cannot alert via normal line-of-sight.
    place_hero(&mut app, Vec2::new(80.0, 200.0));

    let find_truck = |app: &mut App, target_cell: (i32, i32)| -> (Entity, f32) {
        let mut q = app
            .world_mut()
            .query::<(Entity, &Role, &MookDumpTruck, &Transform)>();
        q.iter(app.world())
            .find(|(_, role, _, _)| role.0 == target_cell)
            .map(|(e, _, _, tf)| (e, tf.translation.x))
            .unwrap_or_else(|| panic!("DumpTruck at {target_cell:?} must have Role"))
    };

    let (truck1, start_x1) = find_truck(&mut app, (268, 14));
    let (truck2, start_x2) = find_truck(&mut app, (251, 15));

    // Confirm trucks stay parked while their OnScreen triggers remain off-camera.
    for _ in 0..10 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(
        app.world().get::<Transform>(truck1).unwrap().translation.x,
        start_x1,
        "DumpTruck(268,14) must wait before its OnScreen trigger fires"
    );
    assert_eq!(
        app.world().get::<Transform>(truck2).unwrap().translation.x,
        start_x2,
        "DumpTruck2(251,15) must wait before its OnScreen trigger fires"
    );

    // Frame camera on both DumpTruck OnScreen triggers ([254,12]..[256,13] and [266,12]..[270,20]).
    // `update_triggers` attaches `Acting([Order::Alert])`, and `drive_dump_trucks` consumes it
    // immediately in the same chained tick so both trucks start charging left right away.
    move_camera(&mut app, Vec2::new(260.0 * TILE, 16.0 * TILE));
    for _ in 0..45 {
        step_app(&mut app, PlayerInput::default());
    }

    let x1 = app.world().get::<Transform>(truck1).unwrap().translation.x;
    let x2 = app.world().get::<Transform>(truck2).unwrap().translation.x;
    assert!(
        x1 < start_x1 - 30.0,
        "DumpTruck(268,14) must charge left after Order::Alert (start={start_x1}, now={x1})"
    );
    assert!(
        x2 < start_x2 - 30.0,
        "DumpTruck2(251,15) must charge left after Order::Alert (start={start_x2}, now={x2})"
    );
    assert!(
        app.world().get::<Acting>(truck1).is_none() && app.world().get::<Acting>(truck2).is_none(),
        "Acting must clear once Order::Alert hands control back to MookDumpTruck"
    );
}

#[test]
fn launcher_tank_in_mission_3_executes_scripted_face_and_alert_orders() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_ng_tanks"));
    let mut app = new_guinea_app(level);

    // Find Launcher (`MookTankMookLauncher`) at Role((71, 15)) and face it right (+1.0)
    // to prove `Order::Face(57, 0.4)` actively turns it left (-1.0).
    let launcher = {
        let mut q = app.world_mut().query::<(Entity, &Role, &mut MookTank)>();
        let (e, _, mut tank) = q
            .iter_mut(app.world_mut())
            .find(|(_, role, _)| role.0 == (71, 15))
            .expect("Launcher MookTank at (71, 15) must have Role");
        assert_eq!(tank.kind, TankKind::MookLauncher);
        assert!(!tank.is_alerted());
        tank.facing = 1.0;
        e
    };

    // Place camera & hero inside trigger [14] Area ([59, 13]..[63, 17]).
    move_camera(&mut app, Vec2::new(65.0 * TILE, 16.0 * TILE));
    place_hero(&mut app, Vec2::new(61.0 * TILE, 15.0 * TILE));

    step_app(&mut app, PlayerInput::default());
    assert!(
        app.world().get::<Acting>(launcher).is_some(),
        "Trigger [14] must attach Acting([Face(57, 0.4), Alert]) to Launcher"
    );

    // Step ~0.65 s so Face(57, 0.4 + 0.05) + Alert both complete.
    for _ in 0..42 {
        step_app(&mut app, PlayerInput::default());
    }

    let tank = app.world().get::<MookTank>(launcher).unwrap();
    assert_eq!(
        tank.facing, -1.0,
        "Order::Face(57, 0.4) must turn Launcher left toward col 57"
    );
    assert!(
        tank.is_alerted(),
        "Order::Alert must transition Launcher into alerted state"
    );
    assert!(
        app.world().get::<Acting>(launcher).is_none(),
        "Acting must clear after Face + Alert complete"
    );
}

#[test]
fn mission_2_spawns_artillery_mook_doors_mech_beehive_burning_decor_and_collapses_bridge() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_ng_scout"));
    let mut app = new_guinea_app(level);

    // Verify authentic entity spawning for Burning Jungle LevelScout1.
    assert_eq!(
        app.world_mut()
            .query::<&MookArtilleryTruck>()
            .iter(app.world())
            .count(),
        2,
        "2 MookArtilleryTrucks from Vehicle(5)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookDoor>()
            .iter(app.world())
            .count(),
        4,
        "4 MookDoors (vars 0, 1, 7, 7 -> DoodadMookDoor)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookMech>()
            .iter(app.world())
            .count(),
        1,
        "1 MookMech from Mook(6)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Beehive>()
            .iter(app.world())
            .count(),
        1,
        "1 Beehive from HangingDoodads(0)"
    );
    assert_eq!(
        app.world_mut().query::<&Haze>().iter(app.world()).count(),
        14,
        "14 Haze quads from Doodad80 vars 0..=3 (3+1+1+9)"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Emitter>()
            .iter(app.world())
            .count(),
        50,
        "50 Ember emitters from Doodad80 vars 4..=5 (12+38)"
    );

    // Bridge blocks at (18, 25), (21, 25), (23, 25) start intact (raw tile 4 = Bridge).
    {
        let grid = app.world().resource::<TerrainGrid>();
        for col in [18, 21, 23] {
            assert_eq!(grid.cells[25][col], 4, "bridge cell ({col}, 25) intact");
        }
    }

    // Trigger BurnBridge ([3,25]..[16,32]) then Collapse ([18,26]..[24,29]).
    move_camera(&mut app, Vec2::new(20.0 * TILE, 26.0 * TILE));
    place_hero(&mut app, Vec2::new(10.0 * TILE, 27.0 * TILE));
    step_app(&mut app, PlayerInput::default());

    place_hero(&mut app, Vec2::new(21.0 * TILE, 27.0 * TILE));
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[25][21],
        0,
        "Collapse at delay 0.0 must immediately break bridge cell (21, 25)"
    );

    // Advance 0.6 s so delayed Collapse actions at 0.5 s break (23, 25) and (18, 25).
    for _ in 0..38 {
        step_app(&mut app, PlayerInput::default());
    }
    let grid = app.world().resource::<TerrainGrid>();
    assert_eq!(grid.cells[25][23], 0, "bridge cell (23, 25) must collapse");
    assert_eq!(grid.cells[25][18], 0, "bridge cell (18, 25) must collapse");
}
