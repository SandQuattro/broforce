//! E2E verification for Congo Mission 2 — `Cave Deeper`
//! (`WM_AlienMission2(mouse)[1]` -> `level_congo_deeper`, `195×32`,
//! `Territory::Congo`, `stage: 1`):
//! Jungle cave descent with `HeroSpawnMode::Truck` (`spawn_mode = 1`),
//! `DampCave` weather (`weather = 7` -> `Lut::DampCave`), `MusicType::Alien`
//! (`music = 6`), bloom `(1.1978, 1.1942)`, 251 `AlienEarth` (`FG 14`) tiles,
//! 16 `AlienEgg` (`FG 26`) tiles, 23 `TrapAlien` bone traps (14 vertical + 9
//! sideways), 60 boulders (42 small + 18 big), 7 cobwebs + 7 worms (`Doodad70`
//! vars 9 & 10), 3 slime-drip ceilings (`Doodad71` var 1), 4 `TerrainRotators`,
//! and Satan (`PureEvil`) standing on the exit `GiantElevator` deck (`Elevator`
//! var 1).

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::alien_earth::ALIEN_EARTH;
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::tests::silent_bank;
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::bone_trap::BoneTrap;
use crate::bosses::{GiantElevator, spawn_interactive_and_bosses};
use crate::cutscene::CutsceneState;
use crate::doodads::{
    Checkpoint, DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads,
    update_pure_evil,
};
use crate::drips::Drip;
use crate::eggs::Egg;
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory, load_mission_level};
use crate::maggots::Maggot;
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, SPRITE_OFFSET_Y};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatforms, TerrainGrid};
use crate::triggers::LevelCue;
use crate::vehicles::ride_roofs;
use crate::vfx::VfxEvent;
use crate::weather::{Sky, Weather};
use crate::world_map::progress::next_mission;

fn congo_deeper_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_congo_deeper")
        .expect("level_congo_deeper must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn congo_deeper_loads_cave_metadata_terrain_and_all_doodads() {
    let root = local_assets_dir();
    let idx = congo_deeper_index();
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Congo);
    assert_eq!(mission.stage, 1);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (195, 32));
    assert_eq!(level.biome_theme(), BiomeTheme::Jungle);
    assert_eq!(level.meta.spawn_mode, 1, "HeroSpawnMode::Truck");
    assert_eq!(level.meta.weather, 7, "WeatherType::DampCave");
    assert_eq!(level.meta.ambience, 1, "AmbienceType::None");
    assert_eq!(level.meta.music, 6, "MusicType::Alien");
    assert!(level.meta.ammo_crates);
    let bloom = level.meta.bloom.expect("Cave Deeper has bloom");
    assert!((bloom.0 - 1.1978).abs() < 0.001);
    assert!((bloom.1 - 1.1942).abs() < 0.001);

    // Jungle + DampCave resolves Lut::DampCave with zero weather asset errors.
    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::DampCave));
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::DampCave,
            Lut::DampCave,
            1.0,
            Vec3::ONE
        ))
    );
    assert!(weather.ambience.is_none());

    // Terrain counts: 251 AlienEarth (FG 14) and 16 AlienEgg (FG 26).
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
    assert_eq!(alien_earth, 251, "251 AlienEarth tiles in Cave Deeper");
    assert_eq!(alien_eggs, 16, "16 AlienEgg tiles in Cave Deeper");

    // CaveParallax1..3 pieces must all resolve in the Jungle background cache.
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

    // Spawn all doodads, hazards, and interactive entities into a headless world.
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::default();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    {
        let mut cmds = app.world_mut().commands();
        spawn_doodads(&mut cmds, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut cmds, &sprites, None, &grid, &level);
        spawn_interactive_and_bosses(&mut cmds, &interactive, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&GiantElevator>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
    assert_eq!(world.query::<&Checkpoint>().iter(world).count(), 6);
    assert_eq!(
        world.query::<&BoneTrap>().iter(world).count(),
        23,
        "14 vertical + 9 sideways TrapAlien bone traps"
    );
    assert_eq!(
        world.query::<&Maggot>().iter(world).count(),
        7,
        "7 Doodad70 var 10 crawling worms"
    );
    assert_eq!(
        world.query::<&Egg>().iter(world).count(),
        16,
        "16 AlienEgg entities"
    );
    assert!(
        world.query::<&Drip>().iter(world).count() > 0,
        "3 Doodad71 var 1 slime-drip doodads seed ceiling drips"
    );

    let facehuggers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienFaceHugger)
        .count();
    let xenomorphs = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::AlienXenomorph)
        .count();
    let regulars = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::Regular)
        .count();
    let suicides = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|e| e.kind == MookKind::Suicide)
        .count();
    assert_eq!(facehuggers, 15);
    assert_eq!(xenomorphs, 2);
    assert_eq!(regulars, 20);
    assert_eq!(suicides, 1);

    // 60 boulders (42 small + 18 big) + 1 wooden crate (Doodad Small Crate 1).
    let boulders = level.doodads.iter().filter(|d| d.dtype == 63).count();
    assert_eq!(boulders, 60);
    assert_eq!(grid.crates.len(), 61);
}

#[test]
fn congo_deeper_plays_alien_music_and_satan_stands_on_giant_elevator() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, congo_deeper_index());
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::default();

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneState::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.init_resource::<OneWayPlatforms>();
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
        spawn_interactive_and_bosses(&mut cmds, &interactive, &grid, &level);
    }
    app.world_mut().flush();

    // Place hero & camera near the start first: MusicType::Alien (6) plays Alien track.
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(10.0 * TILE, 14.0 * TILE)),
            Transform::from_xyz(10.0 * TILE, 14.0 * TILE, 0.0),
        ))
        .id();
    let cam = app
        .world_mut()
        .spawn((
            ParallaxCamera,
            Transform::from_xyz(10.0 * TILE, 14.0 * TILE, 0.0),
        ))
        .id();

    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
            },
            ride_roofs,
            update_pure_evil,
            update_music,
        )
            .chain(),
    );

    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien,
        "music=6 selects MusicTrack::Alien"
    );

    // Move hero and camera to the GiantElevator finale: Satan must stand on the
    // GiantElevator deck (y = 14*16 + 24 = 248), not drop 80 px onto the oil barrel below.
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(176.0 * TILE, 16.0 * TILE, 0.0);
    app.world_mut()
        .entity_mut(cam)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(182.0 * TILE, 16.0 * TILE, 0.0);

    for _ in 0..30 {
        app.update();
    }

    let world = app.world_mut();
    let satan_tf = world
        .query_filtered::<&Transform, With<PureEvil>>()
        .single(world)
        .unwrap();
    let satan_feet_y = satan_tf.translation.y - SPRITE_OFFSET_Y;
    assert!(
        (satan_feet_y - 248.0).abs() < 2.0,
        "Satan must remain standing on the GiantElevator deck (y=248), got y={satan_feet_y}"
    );
}

#[test]
fn congo_world_map_plays_all_five_missions_in_campaign_order() {
    let elevator = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_congo_elevator")
        .unwrap();
    let deeper = congo_deeper_index();
    let backtoback = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_congo_backtoback")
        .unwrap();
    let brute = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_congo_brute")
        .unwrap();
    let queen = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_alienqueen")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(next_mission(Territory::Congo, &progress), Some(elevator));
    progress.mark_completed(elevator);
    assert_eq!(next_mission(Territory::Congo, &progress), Some(deeper));
    progress.mark_completed(deeper);
    assert_eq!(next_mission(Territory::Congo, &progress), Some(backtoback));
    progress.mark_completed(backtoback);
    assert_eq!(next_mission(Territory::Congo, &progress), Some(brute));
    progress.mark_completed(brute);
    assert_eq!(next_mission(Territory::Congo, &progress), Some(queen));
    progress.mark_completed(queen);
    assert_eq!(next_mission(Territory::Congo, &progress), None);
}
