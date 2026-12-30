//! Headless e2e verification of Hell Mission 1 (`Portal Intro Zip` ->
//! `level_hell_portal_intro`, `WM_Hell[0]`, `206×80`, `Territory::America`, `stage: 0`)
//! and Hell Mission 2 (`Intro  Zip` -> `level_hell_intro_zip`, `WM_Hell[1]`, `243×99`,
//! `Territory::America`, `stage: 1`):
//! - Metadata, terrain, doodads (`HellEnemy`, `HellDecoration`, `ParallaxDecoration`
//!   chains + denizens, `HellFog` including foreground fog, `BackgroundWindowStone`,
//!   `AlienTerrainDecoration(9)`, `Mook(12)` Skinless, `Zipline`, `Cage`, `CheckPoint`,
//!   `Crate`, `SpawnPoint(1)`).
//! - `HeroSpawnMode::Helicopter` (`spawn_mode = 2`) in `Portal Intro Zip`, `Instant`
//!   (`spawn_mode = 0` + `SpawnPoint(1)`) in `Intro  Zip`.
//! - `Ambience::Hell` (`ambience = 8`) in `Portal Intro Zip` -> silenced by `"Dog zoom"`
//!   `Weather(1, 1, 1)`.
//! - Scripted `Character` orders on `DoodadType.HellEnemy (74)` units with `Role`:
//!   - `Dog` `(120, 22)` (`HellDog`) running `path:114,21` during `"Dog zoom"`.
//!   - `Exploder` `(48, 17)` (`UndeadBomber`) running `path:47,17 face:41,0.5 face:38,1.0 alert sound`
//!     during `"CameraSuicide"` (including `Sfx::BomberCharge`).
//!   - Both `Warlocks` `(173, 23)` and `(178, 22)` running `face:164,0.3 greet wait:0.8`
//!     during `"Warlock"` (including `Sfx::WarlockAlert` + `VfxEvent::AlertBubble`).
//! - `"Silence"` (`FadeOutMusic(12)`) + `"Dog zoom"` (`FadeInMusic(11)`) music transitions.
//! - `"Success!!!"` and `"End Level"` (`LevelEvent(0)` `LevelEndSuccess` + 25/26 explosions)
//!   completing both missions cleanly via `ExtractionPhase::Won`.
//! - World Map stage progression in `Territory::America`: stage 0 -> stage 1 -> stage 2 (`level_hell1`).

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, Sfx, update_music};
use crate::blood_pool::Blood;
use crate::blows::DoodadBlow;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, spawn_doodads, update_mooks};
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::hearing::Whisper;
use crate::hell_air::Lantern;
use crate::intro::{AtOnce, IntroHeli, spawn_intro_for_level};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, load_mission_level};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, ParallaxLayer, TILE, spawn_background};
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player,
    PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::warlock::{Casting, cast_spells};
use crate::weather::{Ambience, Sky, Weather};
use crate::world_map::progress::next_mission;

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn spawn_test_hero(world: &mut World, feet: Vec2) -> Entity {
    world
        .spawn((
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Inherited,
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Player {
                spawn: feet,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        ))
        .id()
}

fn build_mission_app(id: &str, hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index(id));
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(ActiveBroDef(crate::assets::bro_defs::BROS[0]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(terrain_hp);
    app.init_resource::<TerrainDirty>();
    app.init_resource::<OneWayPlatforms>();
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(2));
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(crate::audio::tests::silent_bank());
    app.init_resource::<MusicState>();
    app.init_resource::<CameraShake>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<Whisper>();
    app.add_message::<LevelCue>();

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::default();
    let terrain_sprites = L1TerrainSprites::load(&root, &mut images);

    let (hero, cam) = {
        let world = app.world_mut();
        spawn_doodads(
            &mut world.commands(),
            &sprites,
            &terrain_sprites,
            &grid,
            &level,
        );
        let hero = spawn_test_hero(world, hero_feet);
        let cam = world
            .spawn((
                ParallaxCamera,
                Transform::from_xyz(hero_feet.x, hero_feet.y + 40.0, 0.0),
            ))
            .id();
        (hero, cam)
    };
    app.world_mut().flush();

    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_triggers,
            update_mooks,
            cast_spells,
            update_extraction,
            update_music,
        )
            .chain(),
    );

    (app, hero, cam)
}

#[test]
fn portal_intro_catalog_metadata_doodads_parallax_and_heli_spawn() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_portal_intro.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_portal_intro");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 0);

    let level: LevelData = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (206, 80));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, 2, "HeroSpawnMode::Helicopter");
    assert_eq!(level.meta.weather, 6, "Overcast");
    assert_eq!(level.meta.ambience, 8, "AmbienceType::Hell");

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::Overcast));
    assert_eq!(weather.ambience, Some(Ambience::Hell));

    // Helicopter insertion mode verification.
    let grid = TerrainGrid::from_level(&level);
    let mut images = Assets::<Image>::default();
    let terrain_art = L1TerrainSprites::load(&root, &mut images);
    let heli_art = ExtractionSprites::load(&root, &mut images);
    let mut world = World::new();
    spawn_intro_for_level(
        &mut world.commands(),
        &terrain_art,
        Some(&heli_art),
        &grid,
        &level,
    );
    world.flush();
    assert_eq!(world.query::<&IntroHeli>().iter(&world).count(), 1);

    // Background chains (81 var 0 & 1) and foreground hell fog (83 var 12) spawn cleanly.
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    assert!(bg.by_name.contains_key("chain_0_anchor"));
    assert!(bg.by_name.contains_key("chain_0_link1"));
    assert!(bg.by_name.contains_key("chain_1_anchor"));
    assert!(bg.by_name.contains_key("fog_83_6"));
    assert!(bg.by_name.contains_key("fog_83_7"));
    assert!(bg.by_name.contains_key("fog_83_12"));

    let mut bg_world = World::new();
    spawn_background(
        &mut bg_world.commands(),
        &bg,
        &level,
        level.initial_camera(),
    );
    bg_world.flush();
    let foreground_fogs = bg_world
        .query::<&ParallaxLayer>()
        .iter(&bg_world)
        .filter(|layer| layer.z > Z_PLAYER)
        .count();
    assert_eq!(
        foreground_fogs, 7,
        "all 7 HellFog var 12 blobs must render in front of terrain and units"
    );
    let chain_sprites = bg_world
        .query::<&ParallaxLayer>()
        .iter(&bg_world)
        .filter(|layer| {
            (layer.factor.x - 0.05).abs() < 0.01 || (layer.factor.x - 0.13).abs() < 0.01
        })
        .count();
    assert!(
        chain_sprites >= 20,
        "paired BackgroundChain anchors and links must spawn (got {chain_sprites})"
    );
}

#[test]
fn portal_intro_silence_dog_zoom_orders_and_success_finale() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_portal_intro.full").exists() {
        return;
    }

    // 1. Start near Silence trigger ([20..32, 21..24] OnScreen) -> FadeOutMusic(12).
    let (mut app, hero, cam) = build_mission_app(
        "level_hell_portal_intro",
        Vec2::new(26.0 * TILE, 18.0 * TILE),
    );
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::Hell)
    );
    for _ in 0..5 {
        app.update();
    }
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "Silence OnScreen trigger must fade out music"
    );

    // 2. Move hero into Dog zoom Area trigger ([99..102, 12..29]) -> FadeInMusic(11),
    //    Dog Role((120, 22)) receives Acting(path:114,21), Weather silences ambience at 1.0s.
    let dog_entity = app
        .world_mut()
        .query::<(Entity, &Role, &MookExtra)>()
        .iter(app.world())
        .find(|(_, role, ex)| role.0 == (120, 22) && ex.kind == MookKind::HellDog)
        .map(|(e, ..)| e)
        .expect("HellDog at (120, 22) must have Role((120, 22))");

    let start_x = app
        .world()
        .get::<Transform>(dog_entity)
        .unwrap()
        .translation
        .x;
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(100.0 * TILE, 20.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(100.0 * TILE, 20.0 * TILE, 0.0);

    app.update();
    assert!(
        app.world().get::<Acting>(dog_entity).is_some(),
        "Dog zoom must attach Acting to HellDog at (120, 22)"
    );
    assert!(
        !app.world().resource::<MusicState>().is_fading(),
        "Dog zoom FadeInMusic(11) must resume music"
    );

    // Run 1.5 seconds so the dog walks left toward col 114 and Weather(1,1,1) clears ambience.
    for _ in 0..45 {
        app.update();
    }
    let end_x = app
        .world()
        .get::<Transform>(dog_entity)
        .unwrap()
        .translation
        .x;
    assert!(
        end_x < start_x - 32.0,
        "HellDog must walk left toward (114, 21) (start={start_x}, end={end_x})"
    );
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        None,
        "Dog zoom Weather(1,1,1) at t=1.0s must silence Hell ambience"
    );

    // 3. Move hero into Success!!! Area trigger ([201..204, 12..23]) -> explosions + LevelEndSuccess.
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(202.0 * TILE, 16.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    let mut explosion_count = 0usize;
    let mut boom_cursor = bevy::ecs::message::MessageCursor::<Explosion>::default();
    for _ in 0..70 {
        app.update();
        let booms = app.world().resource::<Messages<Explosion>>();
        explosion_count += boom_cursor.read(booms).count();
    }
    assert!(
        explosion_count >= 5,
        "Success!!! must fire finale explosions (got {explosion_count})"
    );
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Won,
        "LevelEvent(0) LevelEndSuccess must complete Portal Intro Zip"
    );
}

#[test]
fn intro_zip_metadata_doodads_exploder_warlocks_and_end_level() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_intro_zip.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_intro_zip");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 1);

    let level: LevelData = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (243, 99));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, 0, "HeroSpawnMode::Auto");
    assert_eq!(level.meta.weather, 6, "Overcast");
    assert_eq!(level.meta.ambience, 1, "AmbienceType::None");
    assert_eq!(level.meta.bloom, Some((1.0, 2.0)));

    // Auto + SpawnPoint(1) -> Instant insertion (`AtOnce`).
    let grid = TerrainGrid::from_level(&level);
    let mut images = Assets::<Image>::default();
    let terrain_art = L1TerrainSprites::load(&root, &mut images);
    let mut world = World::new();
    spawn_intro_for_level(&mut world.commands(), &terrain_art, None, &grid, &level);
    world.flush();
    assert_eq!(world.query::<&AtOnce>().iter(&world).count(), 1);

    // Build real mission app and verify Hell decorations (blood pools + skulls, wall manacles)
    // and Mook(12) Skinless + HellEnemies with Role.
    let (mut app, hero, cam) =
        build_mission_app("level_hell_intro_zip", Vec2::new(2.0 * TILE, 16.0 * TILE));
    let blood_pieces = app.world_mut().query::<&Blood>().iter(app.world()).count();
    assert_eq!(
        blood_pieces,
        (18 + 2) * 4,
        "all 18 Hell Blood Pool (var 4) + 2 Hell Blood Pool With Skulls (var 5) cells must spawn"
    );
    let manacles = app
        .world_mut()
        .query::<&Lantern>()
        .iter(app.world())
        .count();
    assert_eq!(
        manacles, 4,
        "all 4 Wall Mannacle (var 10) doodads must spawn"
    );
    let skinless_count = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|ex| ex.kind == MookKind::Skinless)
        .count();
    assert_eq!(skinless_count, 1, "Mook(12) must spawn as Skinless");

    // 1. Trigger CameraSuicide ([25..30, 2..22]) -> Exploder (48, 17) executes orders & plays BomberCharge.
    let exploder = app
        .world_mut()
        .query::<(Entity, &Role, &MookExtra)>()
        .iter(app.world())
        .find(|(_, role, ex)| role.0 == (48, 17) && ex.kind == MookKind::UndeadBomber)
        .map(|(e, ..)| e)
        .expect("UndeadBomber at (48, 17) must have Role((48, 17))");

    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(27.0 * TILE, 17.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(27.0 * TILE, 17.0 * TILE, 0.0);

    let mut sfx_cursor = bevy::ecs::message::MessageCursor::<Sfx>::default();
    let mut vfx_cursor = bevy::ecs::message::MessageCursor::<VfxEvent>::default();
    let mut saw_acting = false;
    let mut saw_bomber_charge = false;
    for _ in 0..120 {
        app.update();
        saw_acting |= app.world().get::<Acting>(exploder).is_some();
        let sfx = app.world().resource::<Messages<Sfx>>();
        if sfx_cursor.read(sfx).any(|&s| s == Sfx::BomberCharge) {
            saw_bomber_charge = true;
        }
    }
    assert!(saw_acting, "CameraSuicide must attach Acting to Exploder");
    assert!(
        saw_bomber_charge,
        "Exploder Order::SpecialSound must emit Sfx::BomberCharge"
    );

    // 2. Trigger Warlock ([141..147, 13..23]) -> both Warlocks at (173, 23) and (178, 22)
    //    face left, greet (WarlockAlert + AlertBubble), and wait before autonomous casting.
    let warlocks: Vec<Entity> = [(173, 23), (178, 22)]
        .into_iter()
        .map(|cell| {
            app.world_mut()
                .query::<(Entity, &Role, &MookExtra)>()
                .iter(app.world())
                .find(|(_, role, ex)| role.0 == cell && ex.kind == MookKind::Warlock)
                .map(|(e, ..)| e)
                .unwrap_or_else(|| panic!("Warlock at {cell:?} must have Role"))
        })
        .collect();

    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(144.0 * TILE, 18.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(144.0 * TILE, 18.0 * TILE, 0.0);

    let mut warlock_alerts = 0usize;
    let mut alert_bubbles = 0usize;
    let mut both_acted = false;
    for _ in 0..80 {
        app.update();
        if warlocks
            .iter()
            .all(|&w| app.world().get::<Acting>(w).is_some())
        {
            both_acted = true;
            assert!(
                warlocks
                    .iter()
                    .all(|&w| app.world().get::<Casting>(w).is_none()),
                "Warlocks must not start autonomous Casting while Acting"
            );
        }
        let sfx = app.world().resource::<Messages<Sfx>>();
        warlock_alerts += sfx_cursor
            .read(sfx)
            .filter(|&&s| s == Sfx::WarlockAlert)
            .count();
        let vfx = app.world().resource::<Messages<VfxEvent>>();
        alert_bubbles += vfx_cursor
            .read(vfx)
            .filter(|e| matches!(e, VfxEvent::AlertBubble { .. }))
            .count();
    }
    assert!(
        both_acted,
        "Warlock trigger must attach Acting to both Warlocks"
    );
    assert!(
        warlock_alerts >= 2,
        "both Warlocks must emit Sfx::WarlockAlert on Order::Greet (got {warlock_alerts})"
    );
    assert!(
        alert_bubbles >= 2,
        "both Warlocks must emit AlertBubble on Order::Greet (got {alert_bubbles})"
    );
    for &w in &warlocks {
        assert_eq!(
            app.world().get::<Mook>(w).unwrap().facing,
            -1.0,
            "Warlocks must face left toward col 164"
        );
    }

    // 3. Trigger End Level ([237..241, 24..34]) -> explosions + immediate LevelEndSuccess.
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(239.0 * TILE, 28.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    let mut explosion_count = 0usize;
    let mut boom_cursor = bevy::ecs::message::MessageCursor::<Explosion>::default();
    for _ in 0..50 {
        app.update();
        let booms = app.world().resource::<Messages<Explosion>>();
        explosion_count += boom_cursor.read(booms).count();
    }
    assert!(
        explosion_count >= 4,
        "End Level must fire finale explosions (got {explosion_count})"
    );
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Won,
        "LevelEvent(0) LevelEndSuccess must complete Intro Zip"
    );
}

#[test]
fn america_hell_world_map_progresses_stage_0_to_1_to_2() {
    let mut progress = CampaignProgress::default();
    let stage0 = mission_index("level_hell_portal_intro");
    let stage1 = mission_index("level_hell_intro_zip");
    let stage2 = mission_index("level_hell1");

    assert_eq!(next_mission(Territory::America, &progress), Some(stage0));
    progress.mark_completed(stage0);
    assert_eq!(next_mission(Territory::America, &progress), Some(stage1));
    progress.mark_completed(stage1);
    assert_eq!(next_mission(Territory::America, &progress), Some(stage2));
}
