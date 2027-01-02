//! End-to-end tests for Hong Kong Mission 2 (`Grenadier Intro`,
//! `WM_City1(mouse)[1]` -> `level_grenadier`) and its two new unit types:
//! `MookDumpTruck` (`Vehicle` var 11) and `MookGunplacement` (`Mook` var 13).

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::brotality::{Brotality, run_brotality};
use crate::doodads::{
    BlindPulse, DoodadSprites, EnemyBullet, Mook, MookExtra, MookKind, PureEvil, Rescue,
    spawn_doodads, spawn_mook_entity,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, load_mission_level};
use crate::menu::MissionStats;
use crate::parallax::ParallaxCamera;
use crate::player::bros::StrikeBox;
use crate::save::CampaignProgress;
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::vehicles::dump_truck::{
    MookDumpTruck, drive_dump_trucks, spawn_dump_truck, strike_dump_trucks,
};
use crate::vehicles::gun_placement::{
    MookGunplacement, run_gun_placements, spawn_gun_placement, strike_gun_placements,
};
use crate::world_map::progress::next_mission;

fn grenadier_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_grenadier")
        .expect("level_grenadier must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_grenadier_loads_and_spawns_dump_truck_gun_placement_and_grenadiers() {
    let idx = grenadier_index();
    let level = load_mission_level(&local_assets_dir(), idx);
    assert_eq!((level.width, level.height), (195, 92));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.ambience, 1);

    let grid = TerrainGrid::from_level(&level);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&local_assets_dir(), &mut images);
    let terrain = L1TerrainSprites::load(&local_assets_dir(), &mut images);
    let mut app = App::new();
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    let grenadiers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::Grenadier)
        .count();
    assert_eq!(grenadiers, 6, "Grenadier Intro has 6 MookGrenadiers");

    let dump_trucks: Vec<Vec2> = world
        .query_filtered::<&Transform, With<MookDumpTruck>>()
        .iter(world)
        .map(MookDumpTruck::feet)
        .collect();
    assert_eq!(dump_trucks.len(), 1, "one MookDumpTruck at (99, 16)");
    assert!((dump_trucks[0].x - 99.0 * 16.0).abs() < 1.0);
    assert!((dump_trucks[0].y - (14.0 * 16.0 + 8.0)).abs() < 1.0);

    let gun_placements: Vec<Vec2> = world
        .query_filtered::<&Transform, With<MookGunplacement>>()
        .iter(world)
        .map(MookGunplacement::feet)
        .collect();
    assert_eq!(gun_placements.len(), 1, "one MookGunplacement at (169, 19)");
    assert!((gun_placements[0].x - 169.0 * 16.0).abs() < 1.0);
    assert!((gun_placements[0].y - (18.0 * 16.0 + 8.0)).abs() < 1.0);

    assert_eq!(
        world.query::<&PureEvil>().iter(world).count(),
        1,
        "Satan exit present"
    );
    assert!(
        world.query::<&Rescue>().iter(world).count() >= 2,
        "rescue cages present"
    );
}

#[test]
fn hong_kong_world_map_advances_from_city_intro_to_grenadier_intro_then_liberates() {
    let city1 = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_city1")
        .unwrap();
    let grenadier = grenadier_index();
    let city_demo = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_city_demo")
        .unwrap();
    let city_ziplines = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_city_ziplines")
        .unwrap();
    let mut progress = CampaignProgress::default();
    assert_eq!(next_mission(Territory::HongKong, &progress), Some(city1));
    progress.mark_completed(city1);
    assert_eq!(
        next_mission(Territory::HongKong, &progress),
        Some(grenadier)
    );
    progress.mark_completed(grenadier);
    assert_eq!(
        next_mission(Territory::HongKong, &progress),
        Some(city_demo)
    );
    progress.mark_completed(city_demo);
    assert_eq!(
        next_mission(Territory::HongKong, &progress),
        Some(city_ziplines)
    );
    progress.mark_completed(city_ziplines);
    assert_eq!(next_mission(Territory::HongKong, &progress), None);
}

#[test]
fn dump_truck_digger_shreds_mook_and_turns_bloody() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.init_resource::<DoodadSprites>();
    let mut raw = vec![vec![0u8; 40]; 12];
    raw[0].fill(2);
    let level = LevelData {
        width: 40,
        height: 12,
        raw_terrain: raw,
        raw_back: vec![vec![0u8; 40]; 12],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    app.insert_resource(grid)
        .insert_resource(hp)
        .insert_resource(TerrainDirty(false))
        .add_message::<Sfx>()
        .add_message::<crate::vfx::VfxEvent>()
        .add_message::<Explosion>()
        .add_message::<EnemyExplosion>()
        .add_message::<crate::player::WreckBlast>()
        .add_message::<crate::blows::DoodadBlow>()
        .add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                },
                strike_dump_trucks,
                drive_dump_trucks,
            )
                .chain(),
        );
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(280.0, 64.0, 0.0)));
    app.world_mut().spawn((
        Player::standing(Vec2::new(80.0, 8.0)),
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Transform::from_xyz(80.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    let sprites = DoodadSprites::default();
    let victim = spawn_mook_entity(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(260.0, 8.0),
        MookKind::Regular,
        false,
        false,
    );
    let truck = spawn_dump_truck(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(320.0, 8.0),
        crate::vehicles::trucks::Z_TRUCK,
    );
    app.world_mut().flush();

    for _ in 0..45 {
        app.update();
    }
    let mook_dead = app.world().get::<Mook>(victim).is_none_or(|m| !m.alive);
    assert!(mook_dead, "digger must shred mook standing ahead of truck");
    let digger_e = app
        .world()
        .get::<MookDumpTruck>(truck)
        .unwrap()
        .digger_visual
        .unwrap();
    let digger_rect = app.world().get::<Sprite>(digger_e).unwrap().rect.unwrap();
    assert!(
        digger_rect.min.x >= 240.0,
        "digger roller switches to bloody frames after shredding: {digger_rect:?}"
    );
}

#[test]
fn gun_placement_melee_ejects_driver_blind_stuns_and_undermining_drops_it() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.init_resource::<DoodadSprites>();
    let mut raw = vec![vec![0u8; 30]; 12];
    raw[0].fill(2);
    // Elevated ledge at row 4 (`y = 4*16+8 = 72.0`) under col 15 (`x = 240.0`).
    raw[4][14] = 1;
    raw[4][15] = 1;
    raw[4][16] = 1;
    let level = LevelData {
        width: 30,
        height: 12,
        raw_terrain: raw,
        raw_back: vec![vec![0u8; 30]; 12],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    app.insert_resource(grid)
        .insert_resource(hp)
        .insert_resource(TerrainDirty(false))
        .add_message::<Sfx>()
        .add_message::<crate::vfx::VfxEvent>()
        .add_message::<Explosion>()
        .add_message::<BlindPulse>()
        .add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                },
                strike_gun_placements,
                run_gun_placements,
            )
                .chain(),
        );
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(240.0, 80.0, 0.0)));
    app.world_mut().spawn((
        Player::standing(Vec2::new(120.0, 72.0)),
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Transform::from_xyz(120.0, 72.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    let sprites = DoodadSprites::default();
    let gp = spawn_gun_placement(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(240.0, 72.0),
        crate::doodads::Z_ENEMY,
    );
    app.world_mut().flush();

    // 1) BlindPulse stuns emplacement and prevents chaingun firing.
    app.world_mut().write_message(BlindPulse {
        pos: Vec2::new(240.0, 84.0),
        reach: 48.0,
    });
    for _ in 0..40 {
        app.update();
    }
    assert!(app.world().get::<MookGunplacement>(gp).unwrap().stun > 0.0);
    assert_eq!(
        app.world_mut()
            .query::<&EnemyBullet>()
            .iter(app.world())
            .count(),
        0,
        "stunned gun placement must not fire"
    );

    // 2) Melee StrikeBox from the front ejects driver and hides driver visual.
    let strike = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 0.1,
                anim_time: 0.0,
                def: crate::assets::bro_defs::BROS[0].projectile,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            StrikeBox {
                hero: default(),
                half: Vec2::splat(10.0),
                force: Vec2::ZERO,
                tag: "knife",
            },
            Transform::from_xyz(236.0, 84.0, 0.0),
        ))
        .id();
    app.update();
    app.world_mut().despawn(strike);
    let state = app.world().get::<MookGunplacement>(gp).unwrap();
    assert!(state.mook_killed, "melee must eject driver");
    let driver_vis = *app
        .world()
        .get::<Visibility>(state.driver.unwrap())
        .unwrap();
    assert_eq!(driver_vis, Visibility::Hidden);
    assert_eq!(
        app.world_mut().query::<&Mook>().iter(app.world()).count(),
        1,
        "ejected driver spawned as Mook"
    );

    // 3) Undermining the tile directly under the emplacement drops it onto row 0 floor.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[4][15] = 0;
    }
    for _ in 0..60 {
        app.update();
    }
    let y = MookGunplacement::feet(app.world().get::<Transform>(gp).unwrap()).y;
    assert!(
        (y - 8.0).abs() < 1.0,
        "undermined gun placement must drop onto lower floor: y={y}"
    );
}

#[test]
fn brotality_counts_dump_truck_and_gun_placement_deaths() {
    let mut raw = vec![vec![0u8; 20]; 6];
    raw[0].fill(2);
    let level = LevelData {
        width: 20,
        height: 6,
        raw_terrain: raw,
        raw_back: vec![vec![0u8; 20]; 6],
        ..default()
    };
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .insert_resource(TerrainGrid::from_level(&level))
        .init_resource::<DoodadSprites>()
        .init_resource::<crate::cutscene::CutsceneState>()
        .init_resource::<Brotality>()
        .init_resource::<MissionStats>()
        .init_resource::<ExtractionState>()
        .add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(std::time::Duration::from_secs_f32(0.05)),
                run_brotality,
            )
                .chain(),
        );
    let sprites = DoodadSprites::default();
    let truck = spawn_dump_truck(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(80.0, 8.0),
        0.0,
    );
    let gp = spawn_gun_placement(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(140.0, 8.0),
        0.0,
    );
    app.world_mut().flush();
    app.update();

    app.world_mut()
        .get_mut::<MookDumpTruck>(truck)
        .unwrap()
        .armor
        .hp = 0;
    app.update();
    assert_eq!(
        app.world().resource::<Brotality>().level(),
        0,
        "dump truck gives 5.0 brotality (below level 1 threshold 12.0)"
    );

    app.world_mut().get_mut::<MookGunplacement>(gp).unwrap().hp = 0;
    app.update();
    assert_eq!(
        app.world().resource::<Brotality>().level(),
        1,
        "dump truck (+5) + gun placement (+10) = 15.0 -> brotality level 1"
    );
}
