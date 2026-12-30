//! Headless e2e verification of Amazon Mission 5 (`Mosquito Boss` -> `level_amazon_boss`,
//! `WM_AlienMission4(mouse)[4]`, `172×32`, `Territory::Amazon`, `stage: 4`):
//! - Helicopter insertion (`hero_spawn_mode = 2`) and `SpawnPoint(1)`
//! - `AlienHeartBoss` (`DoodadType.AlienBoss = 67`, `var = 1`): wakeup, heartbeat SFX,
//!   spine motor destruction -> rubble -> gravity collapse, heart kill -> 6 s chain explosions
//!   -> mission victory
//! - `AlienTurrets` (`DoodadType.AlienTurrets = 65`, `vars = 1, 2, 3, 4`): upward & downward
//!   `AlienMosquitoHive` firing & destruction, large & small `AlienMouthDoor` clamping & destruction
//! - Boss intro cutscene `CutsceneName.AlienHeart = 114` (`CutsceneHeart`)
//! - Music transitions: `Silence` (`FadeOutMusic`), `Ominous` (`SwitchToOminousMusic(12)` ->
//!   `MusicTrack::AlienCreepy`), and `Camera pan` (`SwitchToBossMusic(0)` -> `MusicTrack::AlienBoss`)
//! - `Melters` boss-arena `AlienSpawn` reinforcement trigger

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::blows::DoodadBlow;
use crate::boss_cutscene;
use crate::bosses::{
    AlienHeartBoss, AlienMosquitoHive, AlienMouthDoor, HEART_MAX_HP, InteractiveSprites,
    spawn_interactive_and_bosses, strike_alien_heart, strike_alien_turrets, update_alien_heart,
    update_alien_turrets,
};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, spawn_doodads};
use crate::extraction::{ExtractionSprites, ExtractionState, update_extraction};
use crate::final_bosses::{FinalBoss, FinalBossSprites, spawn_final_bosses};
use crate::flow::MissionFail;
use crate::intro::{IntroHeli, spawn_intro_for_level};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player,
    PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
};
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

fn build_boss_app(hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_amazon_boss"));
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
    app.insert_resource(InteractiveSprites::default());
    app.insert_resource(crate::audio::tests::silent_bank());
    app.init_resource::<MusicState>();
    app.init_resource::<CameraShake>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::default();
    let terrain_sprites = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::default();
    let final_sprites = FinalBossSprites::default();

    let (hero, cam) = {
        let world = app.world_mut();
        spawn_doodads(
            &mut world.commands(),
            &sprites,
            &terrain_sprites,
            &grid,
            &level,
        );
        spawn_interactive_and_bosses(&mut world.commands(), &interactive, &grid, &level);
        spawn_final_bosses(
            &mut world.commands(),
            &final_sprites,
            &sprites,
            None,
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
            strike_alien_turrets,
            strike_alien_heart,
            update_alien_turrets,
            update_alien_heart,
            update_extraction,
            update_music,
        )
            .chain(),
    );

    (app, hero, cam)
}

#[test]
fn amazon_boss_catalog_metadata_doodads_and_helicopter_insertion() {
    let root = local_assets_dir();
    if !root.join("levels/level_amazon_boss.full").exists() {
        return;
    }
    let idx = mission_index("level_amazon_boss");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::Amazon);
    assert_eq!(mission.stage, 4);

    let level: LevelData = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (172, 32));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.spawn_mode, 2, "HeroSpawnMode::Helicopter");
    assert_eq!(level.meta.music, 6, "MusicType::Alien");
    assert_eq!(level.meta.weather, 1);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.bloom.is_some());

    // Helicopter insertion mode verification (`HeroSpawnMode::Helicopter` -> spawns `IntroHeli`).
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
    assert_eq!(
        world.query::<&IntroHeli>().iter(&world).count(),
        1,
        "spawn_mode = 2 must spawn IntroHeli insertion"
    );

    // Key doodads & counts.
    let count = |dt: u16, var: Option<i32>| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dt && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count(67, Some(1)), 1, "AlienHeartBoss");
    assert_eq!(count(65, Some(1)), 2, "Upward AlienMosquitoHive");
    assert_eq!(count(65, Some(2)), 2, "Large AlienMouthDoor");
    assert_eq!(count(65, Some(3)), 4, "Small AlienMouthDoor");
    assert_eq!(count(65, Some(4)), 2, "Downward AlienMosquitoHive");
    assert_eq!(count(58, Some(0)), 78, "TrapAlien(0)");
    assert_eq!(count(58, Some(1)), 13, "TrapAlien(1)");
    assert_eq!(count(33, Some(0)), 1, "HorizontalCheckPoint(0)");
    assert_eq!(count(35, Some(1)), 1, "SpawnPoint(1)");
    assert_eq!(count(69, Some(0)), 1, "AlienCage(0)");
    assert_eq!(count(70, Some(11)), 23, "AlienTerrainDecoration(11)");

    // Cutscene 114 (`CutsceneHeart`) is extracted and wired into `BOSS_CUTSCENES`.
    let card = boss_cutscene::by_id(114).expect("CutsceneName.AlienHeart (114) must exist");
    assert_eq!(card.nodes.len(), 10);
    assert_eq!(card.sounds.len(), 3);

    // `Melters` trigger parsed all 3 `AlienSpawn` actions.
    let alien_spawns: usize = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| matches!(a, TriggerActionDef::Ambush(_)))
        .count();
    assert_eq!(alien_spawns, 3, "Melters trigger has 3 AlienSpawn actions");
}

#[test]
fn alien_heart_boss_wakeup_heartbeat_collapse_and_kill_to_victory() {
    let root = local_assets_dir();
    if !root.join("levels/level_amazon_boss.full").exists() {
        return;
    }
    // Position hero inside the boss arena facing the Alien Heart Boss at (155, 4).
    let arena_hero = Vec2::new(148.0 * TILE, 8.0 * TILE + 8.0);
    let (mut app, _hero, cam) = build_boss_app(arena_hero);

    // Must spawn `AlienHeartBoss` and ZERO `FinalBoss` (`AlienQueen` is variation 0 only).
    assert_eq!(
        app.world_mut()
            .query::<&FinalBoss>()
            .iter(app.world())
            .count(),
        0,
        "variation 1 must not spawn AlienQueen"
    );
    assert_eq!(
        app.world_mut()
            .query::<&AlienHeartBoss>()
            .iter(app.world())
            .count(),
        1
    );

    // Center camera on the heart so visibility + heartbeat SFX trigger.
    let heart_pos = app
        .world_mut()
        .query::<&AlienHeartBoss>()
        .single(app.world())
        .unwrap()
        .heart_world_pos();
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = heart_pos.extend(0.0);

    // Step 1.5 s: boss opens (`WallOfGunStacks`) and plays `Sfx::HeartBeat`.
    let mut heard_heartbeat = false;
    for _ in 0..45 {
        app.update();
        let msgs = app.world().resource::<Messages<Sfx>>();
        let mut cursor = msgs.get_cursor();
        if cursor.read(msgs).any(|&s| s == Sfx::HeartBeat) {
            heard_heartbeat = true;
        }
    }
    let (opened, init_crown_y, intact_before) = {
        let boss = app
            .world_mut()
            .query::<&AlienHeartBoss>()
            .single(app.world())
            .unwrap();
        (boss.opened, boss.crown_y, boss.intact_motors())
    };
    assert!(opened, "WallOfGunStacks must open when hero approaches");
    assert!(
        heard_heartbeat,
        "BossSlugHeart must play Sfx::HeartBeat on frame 1"
    );
    assert_eq!(intact_before, 9, "Stack 0..=8 motors intact initially");

    // Blast Stack 1..=3 motors (`x = 155*16 + 24 = 2504`, `y = 64..180`) into rubble, then clear rubble.
    let cx = 155.0 * TILE + 24.0;
    for y in [72.0_f32, 104.0, 136.0] {
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(cx, y),
            radius: 36.0,
            damage: 100,
            ..default()
        });
    }
    app.update();
    let (intact_after, rubble_after) = {
        let boss = app
            .world_mut()
            .query::<&AlienHeartBoss>()
            .single(app.world())
            .unwrap();
        (boss.intact_motors(), boss.rubble_count())
    };
    assert!(
        intact_after < intact_before,
        "explosions must break spine motors (before={intact_before}, after={intact_after})"
    );
    assert!(
        rubble_after > 0,
        "broken motors must spawn BrokenState rubble"
    );

    // Clear the rubble so the upper spine + Heart crown collapse downward under gravity!
    for y in [72.0_f32, 104.0, 136.0, 168.0] {
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(cx, y),
            radius: 40.0,
            damage: 40,
            ..default()
        });
    }
    for _ in 0..35 {
        app.update();
    }
    let fell_crown_y = app
        .world_mut()
        .query::<&AlienHeartBoss>()
        .single(app.world())
        .unwrap()
        .crown_y;
    assert!(
        fell_crown_y < init_crown_y - 16.0,
        "crown must drop under gravity after lower stacks are destroyed (was {init_crown_y}, now {fell_crown_y})"
    );

    // Now blast `BossSlugHeart` (`60 HP`) to death -> starts 6.0 s death sequence -> mission victory!
    let kill_pos = app
        .world_mut()
        .query::<&AlienHeartBoss>()
        .single(app.world())
        .unwrap()
        .heart_shell()
        .center;
    app.world_mut().write_message(Explosion {
        pos: kill_pos,
        radius: 36.0,
        damage: HEART_MAX_HP + 10,
        ..default()
    });
    app.update();
    assert!(
        app.world_mut()
            .query::<&AlienHeartBoss>()
            .single(app.world())
            .unwrap()
            .dead,
        "BossSlugHeart must die when HP reaches 0"
    );
    assert!(
        !app.world().resource::<ExtractionState>().is_over(),
        "levelFinishDelay = 6.0 s must delay immediate victory"
    );

    // Advance 6.5 s of death rattle explosions -> mission completes!
    for _ in 0..200 {
        app.update();
    }
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "mission must finish after BossSlugHeart 6.0 s levelFinishDelay"
    );
}

#[test]
fn alien_turrets_mosquito_hives_and_concertina_doors_work_and_break() {
    let root = local_assets_dir();
    if !root.join("levels/level_amazon_boss.full").exists() {
        return;
    }
    // Position hero in the hive chamber (`cols 58..62, row 13`) seeing both
    // upward hive `(63, 9)` and downward hive `(63, 19)`!
    let chamber_hero = Vec2::new(60.0 * TILE, 13.0 * TILE);
    let (mut app, hero, cam) = build_boss_app(chamber_hero);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(64.0 * TILE, 14.0 * TILE, 0.0);

    assert_eq!(
        app.world_mut()
            .query::<&AlienMosquitoHive>()
            .iter(app.world())
            .count(),
        4,
        "2 upward + 2 downward mosquito hives"
    );
    assert_eq!(
        app.world_mut()
            .query::<&AlienMouthDoor>()
            .iter(app.world())
            .count(),
        6,
        "2 large + 4 small concertina doors"
    );

    // Step 2.5 s so upward & downward hives at col 63 reveal and fire mosquitoes.
    for _ in 0..75 {
        app.update();
    }
    let (up_fired, down_fired) = {
        let mut q = app.world_mut().query::<&AlienMosquitoHive>();
        let mut up = 0;
        let mut down = 0;
        for h in q.iter(app.world()) {
            if h.downward {
                down += h.fired_count;
            } else {
                up += h.fired_count;
            }
        }
        (up, down)
    };
    assert!(up_fired > 0, "upward AlienMosquitoHive must fire");
    assert!(down_fired > 0, "downward AlienMosquitoHive must fire");
    let mosquitoes = app
        .world_mut()
        .query::<(&Mook, &MookExtra)>()
        .iter(app.world())
        .filter(|(_, ex)| ex.kind == MookKind::AlienMosquito)
        .count();
    assert!(
        mosquitoes >= 2,
        "hives must spawn real AlienMosquito mooks (got {mosquitoes})"
    );

    // Destroy upward hive at (63, 9) via explosion.
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(63.0 * TILE + 8.0, 9.0 * TILE + 38.0),
        radius: 36.0,
        damage: 25,
        ..default()
    });
    app.update();
    let destroyed_hives = app
        .world_mut()
        .query::<&AlienMosquitoHive>()
        .iter(app.world())
        .filter(|h| h.destroyed)
        .count();
    assert!(destroyed_hives >= 1, "hive must break when HP reaches 0");

    // Now move hero right in front of the Large Concertina Mouth Door at (75, 4).
    let door_hero = Vec2::new(72.0 * TILE, 10.0 * TILE);
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(door_hero.x, door_hero.y + SPRITE_OFFSET_Y, Z_PLAYER);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(74.0 * TILE, 12.0 * TILE, 0.0);

    for _ in 0..45 {
        app.update();
    }
    let (opened_large, bot_ext, top_ext, motors_before) = {
        let mut q = app.world_mut().query::<&AlienMouthDoor>();
        let door = q
            .iter(app.world())
            .find(|d| d.large && (d.root.x - 75.0 * TILE).abs() < 4.0)
            .expect("Large AlienMouthDoor at col 75");
        (
            door.opened,
            door.bottom_extension(),
            door.top_extension(),
            door.intact_motors(),
        )
    };
    assert!(
        opened_large,
        "Large AlienMouthDoor must activate when hero approaches"
    );
    assert!(
        bot_ext > 0.0,
        "bottom jaw must extend upward (got {bot_ext})"
    );
    assert!(
        top_ext < 0.0,
        "top jaw must extend downward (got {top_ext})"
    );

    // Blast the bottom jaw motors -> breaks motors (`hp = 25`).
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(75.0 * TILE + 24.0, 4.0 * TILE + 60.0),
        radius: 64.0,
        damage: 40,
        ..default()
    });
    app.update();
    let motors_after = app
        .world_mut()
        .query::<&AlienMouthDoor>()
        .iter(app.world())
        .find(|d| d.large && (d.root.x - 75.0 * TILE).abs() < 4.0)
        .unwrap()
        .intact_motors();
    assert!(
        motors_after < motors_before,
        "explosions must destroy AlienMouthDoor motors"
    );
}

#[test]
fn amazon_boss_triggers_music_cutscene_114_and_melter_ambush() {
    let root = local_assets_dir();
    if !root.join("levels/level_amazon_boss.full").exists() {
        return;
    }
    // Start in tunnel before Silence/Ominous/Cutscene triggers.
    let (mut app, hero, cam) = build_boss_app(Vec2::new(50.0 * TILE, 10.0 * TILE));
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Alien,
        "level starts with MusicType::Alien"
    );

    // 1. Cross `Silence` trigger `[66, 3]..[99, 25]` -> `FadeOutMusic` (`12`).
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(70.0 * TILE, 10.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.update();
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "Silence trigger must fade out music"
    );

    // 2. Cross `Ominous` trigger `[103, 3]..[109, 23]` -> `SwitchToOminousMusic(12)` (`AlienCreepy`).
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(105.0 * TILE, 10.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::AlienCreepy,
        "Ominous trigger (17, 12) must play BossPulseType.AlienCreepy"
    );

    // 3. Cross `Cutscene` (`[127, 6]..[131, 23]`) + `Camera pan` (`[127, 7]..[131, 23]`).
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(129.0 * TILE, 14.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    app.world_mut()
        .get_mut::<Transform>(cam)
        .unwrap()
        .translation = Vec3::new(140.0 * TILE, 15.0 * TILE, 0.0);

    // Advance 3.2 s: cutscene `114` queues at `t = 2.9 s`, boss music switches at `t = 3.0 s`.
    let mut saw_cutscene_114 = false;
    for _ in 0..100 {
        app.update();
        if app.world().resource::<CutsceneQueue>().0 == Some(114) {
            saw_cutscene_114 = true;
            app.world_mut().resource_mut::<CutsceneQueue>().0 = None;
        }
    }
    assert!(
        saw_cutscene_114,
        "Cutscene trigger must queue CutsceneName.AlienHeart (114)"
    );
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::AlienBoss,
        "Camera pan SwitchToBossMusic(0) on Alien level must play MusicTrack::AlienBoss"
    );

    // 4. Cross `Melters` trigger `[138, 6]..[152, 18]` -> spawns AlienMelter wave after 8..12 s.
    let melters_before = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|e| e.kind == MookKind::AlienMelter)
        .count();
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(145.0 * TILE, 10.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    for _ in 0..320 {
        app.update();
    }
    let melters_after = app
        .world_mut()
        .query::<&MookExtra>()
        .iter(app.world())
        .filter(|e| e.kind == MookKind::AlienMelter)
        .count();
    assert!(
        melters_after > melters_before,
        "Melters AlienSpawn trigger must spawn AlienMelter reinforcements (before={melters_before}, after={melters_after})"
    );
}
