//! End-to-end tests for South Korea Mission 2 (`BigSuicideIntro`,
//! `WM_City2(mouse)[1]` -> `level_big_suicide`), `MookKind::SuicideBig`
//! (`ZMookSuicideBigGuy`), Desert/Bathroom background sets, `FadeInMusic`/`FadeOutMusic`
//! cues, and South Korea stage-ordered progression.

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, tests::silent_bank, update_music};
use crate::blood_pool::Blood;
use crate::bosses::spawn_interactive_and_bosses;
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads, spawn_mook_entity,
    update_mooks,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory, load_mission_level};
use crate::player::{EnemyExplosion, Explosion};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatforms, TerrainGrid};
use crate::triggers::LevelCue;
use crate::vehicles::blimp::Blimp;
use crate::vehicles::dump_truck::MookDumpTruck;
use crate::vehicles::gun_placement::MookGunplacement;
use crate::vehicles::motorbike::MotorBike;
use crate::weather::Weather;
use crate::world_map::progress::next_mission;
use crate::ziplines::Ziplines;

fn big_suicide_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_big_suicide")
        .expect("level_big_suicide must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_big_suicide_loads_and_spawns_suicide_big_vehicles_and_bgs() {
    let root = local_assets_dir();
    let idx = big_suicide_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (252, 51));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.bloom, Some((0.4952, 1.0)));
    assert!(level.meta.ammo_crates);
    assert_eq!(
        level.triggers.len(),
        7,
        "3 authored triggers + 4 QuickTriggers"
    );

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::DampCaveCity,
            Lut::DampCaveCity,
            1.0,
            Vec3::ONE
        ))
    );

    let grid = TerrainGrid::from_level(&level);
    let mut bg_24 = 0usize;
    let mut bg_66 = 0usize;
    let mut bg_68 = 0usize;
    for y in 0..grid.height {
        for x in 0..grid.width {
            match grid.back_raw(x as i32, y as i32) {
                24 => bg_24 += 1,
                66 => bg_66 += 1,
                68 => bg_68 += 1,
                _ => {}
            }
        }
    }
    assert_eq!(bg_24, 44, "BackgroundBathroom cells");
    assert_eq!(bg_66, 524, "DesertBackgroundEarth cells");
    assert_eq!(bg_68, 30, "DesertBackgroundBrick cells");

    let explosive_crates: Vec<(usize, usize)> = grid
        .crates
        .iter()
        .filter(|c| c.is_explosive())
        .map(|c| (c.col, c.row))
        .collect();
    assert_eq!(explosive_crates, vec![(24, 33), (154, 11)]);

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::load(&root, &mut images);
    let mut app = App::new();
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
        spawn_interactive_and_bosses(&mut commands, &interactive, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    let big_suicides: Vec<&MookExtra> = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::SuicideBig)
        .collect();
    assert_eq!(big_suicides.len(), 7, "7 MookSuicideBig bruisers");
    assert!(big_suicides.iter().all(|ex| ex.hp == 25));

    assert_eq!(world.query::<&MookDumpTruck>().iter(world).count(), 1);
    assert_eq!(world.query::<&MookGunplacement>().iter(world).count(), 1);
    assert_eq!(world.query::<&Blimp>().iter(world).count(), 1);
    assert_eq!(world.query::<&MotorBike>().iter(world).count(), 1);
    assert_eq!(world.resource::<Ziplines>().0.len(), 5);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(
        world.query::<&Blood>().iter(world).count(),
        16,
        "4 PoopWater cells x 4 pieces"
    );
}

#[test]
fn suicide_big_explodes_on_hard_landing_with_60px_radius() {
    assert!(MookKind::SuicideBig.is_bomber());
    assert!(MookKind::SuicideBig.is_heavy());
    assert!(!MookKind::SuicideBig.can_be_thrown());
    assert_eq!(MookKind::SuicideBig.health(), 25);
    assert_eq!(
        MookKind::SuicideBig.frame_dims(),
        (36.0, 32.0, SPRITE_OFFSET_Y)
    );

    let make_app = |vy: f32| {
        let mut raw = vec![vec![0u8; 20]; 12];
        raw[0].fill(1);
        raw[1].fill(1);
        let grid = TerrainGrid::from_level(&crate::level::LevelData {
            width: 20,
            height: 12,
            raw_terrain: raw,
            raw_back: vec![vec![0u8; 20]; 12],
            ..default()
        });
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(grid)
            .insert_resource(DoodadSprites::default())
            .init_resource::<OneWayPlatforms>()
            .add_message::<Explosion>()
            .add_message::<EnemyExplosion>()
            .add_message::<crate::audio::Sfx>()
            .add_message::<crate::vfx::VfxEvent>()
            .add_systems(Update, update_mooks);

        let entity = {
            let mut commands = app.world_mut().commands();
            spawn_mook_entity(
                &mut commands,
                &DoodadSprites::default(),
                Vec2::new(128.0, 26.0),
                MookKind::SuicideBig,
                false,
                false,
            )
        };
        app.world_mut().flush();
        {
            let mut mook = app.world_mut().get_mut::<Mook>(entity).unwrap();
            mook.grounded = false;
            mook.vel = Vec2::new(0.0, vy);
        }
        let mut blasts = Vec::new();
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
            blasts.extend(
                app.world_mut()
                    .resource_mut::<Messages<Explosion>>()
                    .drain(),
            );
        }
        (app, entity, blasts)
    };

    // Gentle drop (vy = -100) must NOT explode.
    let (app_soft, e_soft, soft_blasts) = make_app(-100.0);
    assert!(
        soft_blasts.is_empty(),
        "gentle landing must not trigger explodeOnLand"
    );
    assert!(app_soft.world().get_entity(e_soft).is_ok());

    // Hard drop (vy = -260 < -220) MUST detonate with range = 60, force = 1200!
    let (_app_hard, _e_hard, hard_blasts) = make_app(-260.0);
    assert_eq!(
        hard_blasts.len(),
        1,
        "hard landing (yI < -220) must trigger MookSuicide.MakeEffects"
    );
    assert_eq!(hard_blasts[0].radius, 60.0);
    assert_eq!(hard_blasts[0].units.force, 1200.0);
}

#[test]
fn fade_out_and_fade_in_music_cues_work_on_big_suicide_intro() {
    let level = load_mission_level(&local_assets_dir(), big_suicide_index());
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f32(0.1));
    app.insert_resource(time)
        .insert_resource(level)
        .insert_resource(silent_bank())
        .init_resource::<MusicState>()
        .init_resource::<MissionFail>()
        .init_resource::<ExtractionState>()
        .add_message::<LevelCue>()
        .add_systems(Update, update_music);

    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Action
    );
    assert_eq!(app.world().resource::<MusicState>().hush(), 0.0);

    // Trigger [2] Ambience: LevelEvent(12) fades music out.
    app.world_mut().write_message(LevelCue { kind: 12, arg: 0 });
    for _ in 0..25 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().hush() >= 0.99,
        "FadeOutMusic (12) must hush action music on BigSuicideIntro"
    );

    // Trigger [1] Back to music: LevelEvent(11) fades music back in.
    app.world_mut().write_message(LevelCue { kind: 11, arg: 0 });
    for _ in 0..15 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().hush() <= 0.01,
        "FadeInMusic (11) must restore music volume"
    );
}

#[test]
fn south_korea_world_map_plays_ziplines_then_big_suicide_then_sky_fortress() {
    let ziplines = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_korea_ziplines")
        .unwrap();
    let big_suicide = big_suicide_index();
    let grenadier_pit = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_grenadier_pit")
        .unwrap();
    let quiet_city = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_quiet_city")
        .unwrap();
    let boss = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_skyfortress")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(ziplines)
    );
    progress.mark_completed(ziplines);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(big_suicide)
    );
    progress.mark_completed(big_suicide);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(grenadier_pit)
    );
    progress.mark_completed(grenadier_pit);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(quiet_city)
    );
    progress.mark_completed(quiet_city);
    assert_eq!(next_mission(Territory::SouthKorea, &progress), Some(boss));
    progress.mark_completed(boss);
    assert_eq!(next_mission(Territory::SouthKorea, &progress), None);
}
