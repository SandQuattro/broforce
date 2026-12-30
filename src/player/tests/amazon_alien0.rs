//! E2E verification for Amazon Mission 1 — `Alien0`
//! (`WM_AlienMission4(mouse)[0]` -> `level_amazon_alien0`, `197×37`,
//! `Territory::Amazon`, `stage: 0`):
//! Forest biome (`theme = 3`) with `HeroSpawnMode::Auto` (`spawn_mode = 0`),
//! `WeatherType::Day` (`weather = 6`), `AmbienceType::None` (`ambience = 1`),
//! `MusicType::Alien` (`music = 6`), bloom `(0.3942, 1.0)`, 6 `'DeadMook'`
//! entities silenced via multi-entity `ExecuteFunction("QuietDeath")`,
//! `Spawn 1` dual `AlienSpawn` melter waves (`direction = 5` Right & `4` Left),
//! `Drizzle` weather transition, `QuickTriggerAliens` (`Doodad72`) variations
//! 1/6/7/8, 12 `Zipline` posts (6 cables), `PureEvil` Satan finale at `(178, 31)`,
//! and stage 0 -> stage 1 (`level_alien1`) progression.

use std::collections::HashSet;
use std::time::Duration;

use super::*;
use crate::alarms::AlarmTower;
use crate::alien_earth::ALIEN_EARTH;
use crate::ambush::{Nest, Way};
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::cutscene::CutsceneState;
use crate::doodads::{
    Checkpoint, DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, PureEvil, Rescue,
    spawn_doodads,
};
use crate::doors::Door;
use crate::eggs::Egg;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::flow::MissionFail;
use crate::land_mine::LandMine;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::maggots::Maggot;
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{Player, SPRITE_OFFSET_Y};
use crate::save::CampaignProgress;
use crate::scenes::{Call, Role};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::weather::{Ambience, Sky, Weather};
use crate::world_map::progress::next_mission;
use crate::ziplines::{Ziplines, hang_ziplines};

const DEAD_MOOK_CELLS: [(i32, i32); 6] =
    [(36, 19), (49, 20), (41, 20), (12, 5), (109, 29), (106, 29)];

fn alien0_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_amazon_alien0")
        .expect("level_amazon_alien0 must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn amazon_alien0_loads_metadata_terrain_parallax_and_all_doodads() {
    let root = local_assets_dir();
    let idx = alien0_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Amazon);
    assert_eq!(mission.stage, 0);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (197, 37));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.spawn_mode, 0, "HeroSpawnMode::Auto");
    assert_eq!(level.meta.weather, 6, "WeatherType::Night/DarkForest");
    assert_eq!(level.meta.ambience, 1, "AmbienceType::None");
    assert_eq!(level.meta.music, 6, "MusicType::Alien");
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("Alien0 has bloom");
    assert!((bloom.0 - 0.3942).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

    // Terrain counts: 184 AlienEarth (FG 14) and 35 AlienEgg (FG 26).
    let alien_earth = level
        .raw_terrain
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&&c| c == ALIEN_EARTH)
        .count();
    let alien_eggs = level
        .raw_terrain
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&&c| c == 26)
        .count();
    assert_eq!(alien_earth, 184, "184 AlienEarth tiles in Alien0");
    assert_eq!(alien_eggs, 35, "35 AlienEgg tiles in Alien0");

    // CaveParallax1..3 pieces must all resolve in the Forest background cache.
    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    for d in level.doodads.iter().filter(|d| matches!(d.dtype, 60..=62)) {
        let key = format!("cave_{}_{}", d.dtype, d.variation);
        assert!(
            bg.by_name.contains_key(&key),
            "missing CaveParallax piece {key} at ({}, {})",
            d.x,
            d.y
        );
    }

    // Verify hard-only BruteCharge alien (var=2 at 146,22) and Doodad72 var=2 are filtered out.
    assert!(
        !level
            .doodads
            .iter()
            .any(|d| d.dtype == 6 && d.variation == 2),
        "hard-only AlienBrute must be excluded in normal mode"
    );
    assert!(
        !level
            .doodads
            .iter()
            .any(|d| d.dtype == 72 && d.variation == 2),
        "hard-only Doodad72 var=2 must be excluded in normal mode"
    );

    // Spawn all doodads and world hazards into a headless world.
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut world = World::new();
    {
        let mut cmds = world.commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut cmds, &sprites, None, &grid, &level);
    }
    world.flush();

    // 1 PureEvil (Satan at 178,31) guarding checkpoint (177,31), 7 checkpoints total.
    assert_eq!(world.query::<&PureEvil>().iter(&world).count(), 1);
    let checkpoints: Vec<_> = world.query::<&Checkpoint>().iter(&world).collect();
    assert_eq!(checkpoints.len(), 7, "7 CheckPoints in Alien0");
    assert_eq!(
        checkpoints.iter().filter(|cp| cp.is_final).count(),
        1,
        "checkpoint (177, 31) adjacent to Satan triggers extraction"
    );

    // 4 standard Cages + 1 AlienCage = 5 Rescue entities.
    assert_eq!(world.query::<&Rescue>().iter(&world).count(), 5);
    // 35 AlienEggs, 3 AlienSpawners (Nests), 7 Maggots (Doodad70 var 10),
    // 1 AlarmTower, 3 Doors, 4 LandMines (Trap var 1).
    assert_eq!(world.query::<&Egg>().iter(&world).count(), 35);
    assert_eq!(world.query::<&Nest>().iter(&world).count(), 3);
    assert_eq!(world.query::<&Maggot>().iter(&world).count(), 7);
    assert_eq!(world.query::<&AlarmTower>().iter(&world).count(), 1);
    assert_eq!(world.query::<&Door>().iter(&world).count(), 3);
    assert_eq!(world.query::<&LandMine>().iter(&world).count(), 4);

    // 24 human mooks + 7 alien melters = 31 total initial mook entities.
    let mut regular = 0;
    let mut suicide = 0;
    let mut big = 0;
    let mut scout = 0;
    let mut dog = 0;
    let mut bazooka = 0;
    let mut melters = 0;
    for extra in world.query::<&MookExtra>().iter(&world) {
        match extra.kind {
            MookKind::Regular => regular += 1,
            MookKind::Suicide => suicide += 1,
            MookKind::BigGuy => big += 1,
            MookKind::Scout => scout += 1,
            MookKind::Dog => dog += 1,
            MookKind::Bazooka => bazooka += 1,
            MookKind::AlienMelter => melters += 1,
            other => panic!("unexpected enemy kind in Alien0: {other:?}"),
        }
    }
    assert_eq!(
        (regular, suicide, big, scout, dog, bazooka),
        (17, 1, 2, 1, 2, 1)
    );
    assert_eq!(melters, 7, "7 Alien(3) melters in Alien0");

    // 41 Boulders + 5 Crates (var 0/1) -> wide/boulder blocks on TerrainGrid.
    assert_eq!(level.doodads.iter().filter(|d| d.dtype == 63).count(), 41);
    assert_eq!(level.doodads.iter().filter(|d| d.dtype == 46).count(), 5);
    assert_eq!(level.doodads.iter().filter(|d| d.dtype == 30).count(), 2);
}

#[test]
fn amazon_alien0_quiet_death_spawn1_melters_and_drizzle_trigger() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, alien0_index());

    // Verify all 6 QuietDeath actions exist on trigger 0 ("Silent Kill").
    let quiet_cells: HashSet<(i32, i32)> = level.triggers[0]
        .actions
        .iter()
        .filter_map(|a| match a {
            TriggerActionDef::Call {
                cell,
                function: Call::QuietDeath,
                ..
            } => Some(*cell),
            _ => None,
        })
        .collect();
    assert_eq!(
        quiet_cells,
        DEAD_MOOK_CELLS.into_iter().collect(),
        "all 6 DeadMook entities must be targeted by QuietDeath"
    );

    // Verify Spawn 1 trigger has both AlienSpawn melter actions (Right & Left).
    let spawn1_ambushes: Vec<_> = level.triggers[1]
        .actions
        .iter()
        .filter_map(|a| match a {
            TriggerActionDef::Ambush(ambush) => Some(*ambush),
            _ => None,
        })
        .collect();
    assert_eq!(spawn1_ambushes.len(), 2, "Spawn 1 has 2 AlienSpawn actions");
    assert_eq!(spawn1_ambushes[0].target, (70, 33));
    assert_eq!(spawn1_ambushes[0].kind, MookKind::AlienMelter);
    assert_eq!(spawn1_ambushes[0].way, Way::Right);
    assert_eq!(spawn1_ambushes[0].count, 2);
    assert!(!spawn1_ambushes[0].offscreen);
    assert_eq!(spawn1_ambushes[1].target, (77, 34));
    assert_eq!(spawn1_ambushes[1].kind, MookKind::AlienMelter);
    assert_eq!(spawn1_ambushes[1].way, Way::Left);
    assert_eq!(spawn1_ambushes[1].count, 1);
    assert!(!spawn1_ambushes[1].offscreen);

    // Verify BruteCharge (trigger 3) has zero normal-mode actions.
    assert!(
        level.triggers[3].actions.is_empty(),
        "hard-only BruteCharge action must be filtered out"
    );

    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let sprites = DoodadSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let weather = Weather::new(level.biome_theme(), &level.meta);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    {
        let mut cmds = app.world_mut().commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
    }
    app.world_mut().flush();

    // Before Silent Kill fires: all 31 mooks/aliens exist (24 human + 7 melters).
    assert_eq!(
        app.world_mut().query::<&Mook>().iter(app.world()).count(),
        31
    );

    app.insert_resource(sprites);
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(weather);
    app.insert_resource(ExtractionState::default());
    app.insert_resource(level.clone());
    app.insert_resource(TriggerRuntime::default());
    app.add_message::<LevelCue>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
            },
            update_triggers,
        )
            .chain(),
    );

    let init_cam = level.initial_camera();
    let cam = app
        .world_mut()
        .spawn((
            ParallaxCamera,
            Transform::from_xyz(init_cam.x, init_cam.y, 0.0),
        ))
        .id();
    let start = level.start_location();
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(start),
            Transform::from_xyz(start.x, start.y + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();

    // 1) Frame 1 at initial camera: Silent Kill (OnScreen [10,2]..[46,28]) fires and
    // quietly kills all 6 DeadMook entities into corpses.
    app.update();
    assert!(
        app.world().resource::<TriggerRuntime>().fired[0],
        "Silent Kill must fire on screen at mission start"
    );
    assert_eq!(
        app.world_mut()
            .query::<&MookCorpse>()
            .iter(app.world())
            .count(),
        6,
        "all 6 DeadMook entities must become silent corpses"
    );
    assert_eq!(
        app.world_mut().query::<&Mook>().iter(app.world()).count(),
        25,
        "18 living human mooks + 7 living alien melters remain"
    );
    for role in app.world_mut().query::<&Role>().iter(app.world()) {
        assert!(
            !DEAD_MOOK_CELLS.contains(&role.0),
            "DeadMook at {:?} must not remain alive",
            role.0
        );
    }

    // 2) Move hero into Spawn 1 Area [80,21]..[86,21] -> 3 melters spawn over 1.6 s:
    // 2 from (70, 33) facing right (+1.0) and 1 from (77, 34) facing left (-1.0).
    let melters_before = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|e| e.kind == MookKind::AlienMelter)
        .count();
    assert_eq!(melters_before, 7);

    // Stand on top of row 20 (`feet.y = 20.5 * TILE` -> `hero_cell.row == 21`).
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(82.0 * TILE, 20.5 * TILE + SPRITE_OFFSET_Y, 0.0);
    app.world_mut()
        .entity_mut(cam)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(82.0 * TILE, 21.0 * TILE, 0.0);

    // Step 1 frame -> immediate first melter from each action (2 melters).
    app.update();
    assert!(
        app.world().resource::<TriggerRuntime>().fired[1],
        "Spawn 1 must fire when hero enters [80,21]..[86,21]"
    );
    let mut newly_spawned: Vec<(f32, Vec2)> = app
        .world_mut()
        .query_filtered::<(&Mook, &MookExtra, &Transform), Without<Role>>()
        .iter(app.world())
        .filter(|(_, ex, _)| ex.kind == MookKind::AlienMelter)
        .map(|(m, _, tf)| (m.facing, tf.translation.truncate()))
        .collect();
    assert_eq!(
        newly_spawned.len(),
        2,
        "1st tick spawns 1 right-facing + 1 left-facing melter"
    );
    newly_spawned.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    assert_eq!(newly_spawned[0].0, 1.0, "(70,33) melter faces right");
    assert_eq!(newly_spawned[1].0, -1.0, "(77,34) melter faces left");

    // Advance 1.6 s -> second melter from action 0 spawns (total 3 from Spawn 1).
    for _ in 0..100 {
        app.update();
    }
    let spawned_total = app
        .world_mut()
        .query_filtered::<&MookExtra, Without<Role>>()
        .iter(app.world())
        .filter(|ex| ex.kind == MookKind::AlienMelter)
        .count();
    assert_eq!(
        spawned_total, 3,
        "Spawn 1 must spawn exactly 2 + 1 = 3 melters total"
    );

    // 3) Move hero into Drizzle Area [124,16]..[162,36] -> Overcast + Drizzle + Rain ambience.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(130.0 * TILE, 22.0 * TILE + SPRITE_OFFSET_Y, 0.0);
    app.world_mut()
        .entity_mut(cam)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(130.0 * TILE, 22.0 * TILE, 0.0);
    app.update();
    assert!(
        app.world().resource::<TriggerRuntime>().fired[2],
        "Drizzle trigger must fire in [124,16]..[162,36]"
    );
    let mut weather = app.world_mut().resource_mut::<Weather>();
    assert_eq!(weather.sky, Some(Sky::Overcast));
    assert_eq!(weather.ambience, Some(Ambience::Rain));
    weather.advance(2.0);
    assert!(
        weather.rain_amount() > 0.0,
        "Drizzle transition ramps rain intensity above zero"
    );
}

#[test]
fn amazon_alien0_quick_trigger_aliens_vars_1_6_7_8_work_with_exact_parity() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, alien0_index());

    // First 4 triggers come from the map (Silent Kill, Spawn 1, Drizzle, BruteCharge);
    // the remaining 8 come from QuickTriggerAliens (Doodad72) vars 1 (x5), 6, 7, 8.
    let quick = &level.triggers[4..];
    assert_eq!(quick.len(), 8, "8 non-hard Doodad72 triggers in Alien0");

    let count_kind = |way: Way, count: u32, offscreen: bool, trig_kind: TriggerKind| {
        quick
            .iter()
            .filter(|tr| {
                tr.kind == trig_kind
                    && matches!(
                        tr.actions[..],
                        [TriggerActionDef::Ambush(a)]
                            if a.kind == MookKind::AlienMelter
                                && a.way == way
                                && a.count == count
                                && a.offscreen == offscreen
                    )
            })
            .count()
    };
    assert_eq!(
        count_kind(Way::Up, 1, false, TriggerKind::Area),
        5,
        "5x var=1"
    );
    assert_eq!(
        count_kind(Way::Left, 8, true, TriggerKind::OnScreen),
        1,
        "1x var=6"
    );
    assert_eq!(
        count_kind(Way::Right, 4, true, TriggerKind::Area),
        1,
        "1x var=7"
    );
    assert_eq!(
        count_kind(Way::Left, 4, true, TriggerKind::OnScreen),
        1,
        "1x var=8"
    );

    // Verify offscreen spawning for var=7 (Right, Area at 126,21) and var=8 (Left, OnScreen at 142,21).
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(level);
    app.insert_resource(TriggerRuntime::default());
    app.add_message::<LevelCue>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
            },
            update_triggers,
        )
            .chain(),
    );

    // Place hero at (126, 21) and camera centered at x = 126*16 so var=7 (Area [125..127]) fires,
    // while var=8 (OnScreen [141..143]) is barely on-screen or off-screen: place cam at x=122*16
    // so col 141 (2256) > 122*16 + 227 + 16 = 2195 (var=8 stays unfired first).
    let cam_x = 122.0 * TILE;
    let cam = app
        .world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(cam_x, 21.0 * TILE, 0.0)))
        .id();
    app.world_mut().spawn((
        Player::standing(Vec2::new(126.0 * TILE, 21.0 * TILE)),
        Transform::from_xyz(126.0 * TILE, 21.0 * TILE + SPRITE_OFFSET_Y, 0.0),
    ));

    app.update();
    let spawned: Vec<(f32, f32)> = app
        .world_mut()
        .query::<(&Mook, &Transform)>()
        .iter(app.world())
        .map(|(m, tf)| (m.facing, tf.translation.x))
        .collect();
    assert_eq!(
        spawned.len(),
        1,
        "var=7 spawns 1st offscreen melter immediately"
    );
    assert_eq!(spawned[0].0, 1.0, "var=7 melter faces right");
    let expected_left_edge = cam_x - VIEW_HALF_WIDTH - 64.0;
    assert!(
        (spawned[0].1 - expected_left_edge).abs() < 1.0,
        "var=7 spawns at screenMinX - 64 ({expected_left_edge}), got {}",
        spawned[0].1
    );

    // Pan camera to x = 142*16 so var=8 (OnScreen [141..143]) fires and spawns at screenMaxX + 64.
    let cam_x2 = 142.0 * TILE;
    app.world_mut()
        .entity_mut(cam)
        .get_mut::<Transform>()
        .unwrap()
        .translation
        .x = cam_x2;
    app.update();
    let expected_right_edge = cam_x2 + VIEW_HALF_WIDTH + 64.0;
    let right_melter = app
        .world_mut()
        .query::<(&Mook, &Transform)>()
        .iter(app.world())
        .find(|(m, tf)| m.facing == -1.0 && (tf.translation.x - expected_right_edge).abs() < 1.0);
    assert!(
        right_melter.is_some(),
        "var=8 must spawn a left-facing melter at screenMaxX + 64 ({expected_right_edge})"
    );
}

#[test]
fn amazon_alien0_ziplines_music_satan_finale_and_stage_progression() {
    let root = local_assets_dir();
    let idx = alien0_index();
    let level = load_mission_level(&root, idx);
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let mut cmds = app.world_mut().commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
        hang_ziplines(&mut cmds, &sprites, &grid, &level.doodads);
    }
    app.world_mut().flush();

    // 12 Zipline doodads form 6 zipline cables spanning cols 134..169.
    let ziplines = app.world().resource::<Ziplines>();
    assert_eq!(
        ziplines.0.len(),
        6,
        "12 Zipline doodads in Alien0 pair into 6 zipline spans"
    );

    // MusicType::Alien (6) selects MusicTrack::Alien.
    app.add_systems(Update, update_music);
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien
    );

    // Satan stands at col 178 above solid ground next to the extraction checkpoint at (177, 31).
    let satan_tf = app
        .world_mut()
        .query_filtered::<&Transform, With<PureEvil>>()
        .single(app.world())
        .expect("Satan must spawn in Alien0");
    assert!(
        (satan_tf.translation.x - 178.0 * TILE).abs() < 1.0,
        "Satan x={}",
        satan_tf.translation.x
    );
    let finale_cp = app
        .world_mut()
        .query::<(&Checkpoint, &Transform)>()
        .iter(app.world())
        .find(|(cp, _)| cp.is_final)
        .expect("finale checkpoint must trigger extraction");
    assert!((finale_cp.1.translation.x - 177.0 * TILE).abs() < 1.0);
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Inactive
    );

    // World Map stage progression: Amazon stage 0 (level_amazon_alien0) -> stage 1 (level_alien1).
    let alien1 = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_alien1")
        .expect("level_alien1 must exist");
    let mut progress = CampaignProgress::default();
    assert_eq!(
        next_mission(Territory::Amazon, &progress),
        Some(idx),
        "Amazon starts at stage 0 (level_amazon_alien0)"
    );
    progress.mark_completed(idx);
    assert_eq!(
        next_mission(Territory::Amazon, &progress),
        Some(alien1),
        "completing stage 0 advances Amazon to stage 1 (level_alien1)"
    );
}
