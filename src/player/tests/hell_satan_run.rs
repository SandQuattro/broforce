//! Headless e2e verification of Hell Mission 13 (`Satan Run` -> `level_hell_satan_run`,
//! `WM_Hell[12]`, `241×44`, `Territory::America`, `stage: 12`):
//! - Metadata (`theme = Hell`, `spawn_mode = 0`, `music = 9`, `weather = 4`, `ambience = 1`,
//!   `bloom = (0.8324, 1.0)`, `only_triggers_win = true`), terrain, and all doodads
//!   (64 boulders across Hell vars 0..=3, 38 HellDecoration vars 22..=26, 1 ForceFieldHell,
//!   10 UndeadTrapTriggerObject `(82, 0)`, 15 QuickTriggerHell bombardments, ziplines,
//!   checkpoints, spawn points, terrain rotators).
//! - `ForceFieldHell (87)` (`forceFieldWorldDestroyer`): immediate spawn at `(-14, 24)`
//!   with `scale = 5.0`, `grow = 3.0`, devouring terrain, killing a caught hero, and
//!   shifting forward on `HorizontalCheckPoint` restart (`Map.cs:5144-5154`).
//! - `Spawn Start` -> `DeactivateTrigger(5)` disabling `ChaseMusic2` + `LevelEvent(17, 13)`
//!   playing `MusicTrack::HellChase` without a `BeefySatan` entity + `Zoom` (`CameraZoom`).
//! - `start_enabled = false` dormancy + `ActivateTrigger(4)` dynamic enablement.
//! - Fake extraction helicopter shoot-down sequence: `Call fake heli` (`CallHelicopter(8)`
//!   and `ActivateTrigger('LaserBeamHelicopter')`) -> boarding as `ExtractionPhase::FakeRide`
//!   (no victory screen!) -> `LaserBeamHelicopter` (`CallLaserBeam(21)` destroying the
//!   helicopter, `ActivateTrigger('MissionTransition')`, and `SatanLaugh(30)`) ->
//!   `MissionTransition` (`CallBros(SetImmuneToOutOfBounds)` preventing pit death and
//!   `GoToLevelSilent(6)` advancing silently to `level_megasatan`).
//! - `Territory::America` stage progression: `11 (level_beefysatan) -> 12 (level_hell_satan_run) -> 13 (level_megasatan)`.

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, PlayerSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::extraction::{
    ExtractionPhase, ExtractionSprites, ExtractionState, leave_level, update_extraction,
};
use crate::flow::MissionFail;
use crate::force_field::{ForceField, grow_fields, spawn_level_force_fields};
use crate::heat_haze::Haze;
use crate::helicopter::{Helicopter, board_helicopters, carry_hero, fly_helicopters};
use crate::hell_air::Emitter;
use crate::input::PlayerInput;
use crate::laser_beam::{LaserBeam, LaserPhase, update_laser_beams};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, CampaignState, Territory, load_mission_level};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::parachute::Parachute;
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE,
    ImmuneToOutOfBounds, Player, PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
    update_player,
};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::warlock::Portal;
use crate::weather::Weather;
use crate::world_map::progress::{Journey, next_mission};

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
            Parachute::default(),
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

fn build_satan_run_app(hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let idx = mission_index("level_hell_satan_run");
    let level = load_mission_level(&root, idx);
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    let mut progress = CampaignProgress::default();
    for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if m.territory == Territory::America && m.stage < 12 {
            progress.mark_completed(i);
        }
    }

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CampaignState { index: idx });
    app.insert_resource(Journey {
        is_on: true,
        ..default()
    });
    app.insert_resource(progress);
    let bro = crate::assets::bro_defs::BROS[0];
    app.insert_resource(ActiveBroDef(bro));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(terrain_hp);
    app.init_resource::<TerrainDirty>();
    app.init_resource::<OneWayPlatforms>();
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(ExtractionSprites::default());
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(2));
    app.insert_resource(DoodadSprites::default());
    app.insert_resource(crate::audio::tests::silent_bank());
    app.init_resource::<MusicState>();
    app.init_resource::<CameraShake>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    let mut images = Assets::<Image>::default();
    let player_sprites = PlayerSprites::load(&root, &mut images, &bro);
    app.insert_resource(player_sprites);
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
        spawn_level_force_fields(&mut world.commands(), None, &level, false);
        let hero = spawn_test_hero(world, hero_feet);
        let cam = world
            .spawn((
                ParallaxCamera,
                Transform::from_xyz(hero_feet.x, hero_feet.y, 0.0),
            ))
            .id();
        world.flush();
        (hero, cam)
    };
    (app, hero, cam)
}

fn step_dt(app: &mut App, dt: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(dt));
    app.update();
}

#[test]
fn satan_run_metadata_doodads_and_triggers_match_original() {
    let root = local_assets_dir();
    let idx = mission_index("level_hell_satan_run");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 12);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (241, 44));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.music, 9);
    assert_eq!(level.meta.weather, 4);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.only_triggers_win);
    let bloom = level.meta.bloom.expect("Satan Run has bloom enabled");
    assert!((bloom.0 - 0.8324).abs() < 0.001);
    assert!((bloom.1 - 1.0).abs() < 0.001);

    // 64 boulders across all 4 Hell variations (`0`: 19, `1`: 21, `2`: 13, `3`: 11).
    let grid = TerrainGrid::from_level(&level);
    let mut boulder_vars = [0usize; 4];
    for (i, d) in level.doodads.iter().enumerate() {
        if d.dtype == 63 {
            assert!((0..=3).contains(&d.variation));
            boulder_vars[d.variation as usize] += 1;
            let wc = grid
                .crates
                .iter()
                .find(|c| c.doodad == i)
                .expect("every Hell boulder must spawn as a solid WideCrate");
            let expected_side = if d.variation <= 1 { 1 } else { 2 };
            assert_eq!(wc.width(), expected_side);
            assert!(grid.is_solid(d.x, d.y));
        }
    }
    assert_eq!(boulder_vars, [19, 21, 13, 11]);

    // 38 HellDecoration (`Doodad80`) vars 22..=26 -> Haze (14) + Emitter (24).
    let decor_80 = level.doodads.iter().filter(|d| d.dtype == 80).count();
    assert_eq!(decor_80, 38);
    let (mut app, _, _) = build_satan_run_app(Vec2::new(16.0, 31.0 * TILE));
    let haze_count = app.world_mut().query::<&Haze>().iter(app.world()).count();
    let emitter_count = app
        .world_mut()
        .query::<&Emitter>()
        .iter(app.world())
        .count();
    assert_eq!(
        haze_count, 14,
        "vars 22 (7) + 23 (7) spawn 14 Haze entities"
    );
    assert_eq!(
        emitter_count, 24,
        "vars 24 (5) + 25 (7) + 26 (12) spawn 24 Emitter entities"
    );

    // 7 level triggers + 25 QuickTriggerHell (10 undead traps + 15 bombardments) = 32.
    assert_eq!(level.triggers.len(), 32);
    assert!(level.triggers[0].start_enabled);
    assert!(level.triggers[1].start_enabled);
    assert!(
        !level.triggers[2].start_enabled,
        "LaserBeamHelicopter starts disabled"
    );
    assert!(
        !level.triggers[3].start_enabled,
        "MissionTransition starts disabled"
    );
    assert!(level.triggers[4].start_enabled);
    assert!(level.triggers[5].start_enabled);
    assert!(level.triggers[6].start_enabled);
}

#[test]
fn force_field_hell_chases_eats_terrain_kills_hero_and_shifts_on_super_checkpoint() {
    let (mut app, hero, _) = build_satan_run_app(Vec2::new(8.0 * TILE, 24.0 * TILE));
    app.add_systems(
        Update,
        (grow_fields, crate::doodads::update_enemy_bullets).chain(),
    );

    // Verify immediate spawn at (-14, 24) with `forceFieldWorldDestroyer` prefab constants.
    let (pos, start_scale, grow) = {
        let mut q = app.world_mut().query::<(&ForceField, &Transform)>();
        let (field, tf) = q.single(app.world()).expect("ForceFieldHell must spawn");
        (tf.translation.truncate(), field.scale(), field.grow)
    };
    assert_eq!(pos, Vec2::new(-14.0 * TILE, 24.0 * TILE));
    assert!((start_scale - 5.0).abs() < 1e-4);
    assert!((grow - 3.0).abs() < 1e-4);

    // Count solid blocks in the first 10 columns before the sphere reaches them.
    let count_left_solid = |app: &App| {
        let grid = app.world().resource::<TerrainGrid>();
        (0..grid.height)
            .flat_map(|r| (0..10).map(move |c| (c, r)))
            .filter(|&(c, r)| grid.is_solid(c, r as i32))
            .count()
    };
    let solid_before = count_left_solid(&app);
    assert!(solid_before > 0);

    // Advance 4.0 seconds (edge grows from -74 px to +286 px, devouring columns 0..=10 and killing hero at x = 128).
    for _ in 0..160 {
        step_dt(&mut app, 0.025);
    }
    let after_scale = app
        .world_mut()
        .query::<&ForceField>()
        .single(app.world())
        .unwrap()
        .scale();
    assert!(
        after_scale > 16.0,
        "world destroyer grows at 3.0/s (scale={after_scale})"
    );
    let solid_after = count_left_solid(&app);
    assert!(
        solid_after < solid_before,
        "ForceFieldHell must consume terrain ({solid_after} < {solid_before})"
    );
    assert!(
        app.world().get::<PlayerLife>(hero).unwrap().dead,
        "ForceFieldHell must kill the hero when the sphere overtakes them"
    );

    // Verify HorizontalCheckPoint restart (`Map.cs:5144-5154`) shifts ForceFieldHell forward.
    let root = local_assets_dir();
    let mut level = load_mission_level(&root, mission_index("level_hell_satan_run"));
    level.start_from((129, 15));
    let mut world = World::new();
    spawn_level_force_fields(&mut world.commands(), None, &level, false);
    world.flush();
    let mut q = world.query::<(&ForceField, &Transform)>();
    let (_, tf) = q.single(&world).expect("shifted ForceFieldHell must spawn");
    // first_col = 129 - 6 = 123; col = -14 + 123 - 8 = 101.
    assert_eq!(
        tf.translation.truncate(),
        Vec2::new(101.0 * TILE, 24.0 * TILE)
    );
}

#[test]
fn spawn_start_plays_hell_chase_music_and_deactivates_chase_music_2() {
    let (mut app, hero, _) = build_satan_run_app(Vec2::new(5.0 * TILE, 25.0 * TILE));
    app.add_systems(Update, (update_triggers, update_music).chain());

    // Entering `Spawn Start` [3,0]..[11,38] immediately deactivates `ChaseMusic2` (index 5).
    step_dt(&mut app, 0.025);
    {
        let rt = app.world().resource::<TriggerRuntime>();
        assert!(rt.fired[0], "Spawn Start must fire");
        assert!(
            !rt.enabled[5],
            "Spawn Start must deactivate ChaseMusic2 (index 5)"
        );
    }

    // After 2.5 s delay, `LevelEvent(17, 13)` switches music to `HellChase` even with no Satan entity.
    for _ in 0..110 {
        step_dt(&mut app, 0.025);
    }
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::HellChase,
        "LevelEvent(17, 13) must play HellChase music in Satan Run"
    );

    // Move hero into `Zoom` [52,0]..[61,43] -> camera zoom eases toward 1.2 over 1.5 s.
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(55.0 * TILE, 26.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    for _ in 0..70 {
        step_dt(&mut app, 0.025);
    }
    let zoom = app.world().resource::<TriggerRuntime>().view.size;
    assert!(
        (zoom - 1.2).abs() < 0.05,
        "Zoom trigger must ease camera zoom to 1.2 (got {zoom})"
    );
}

#[test]
fn fake_heli_laser_shootdown_and_abyss_transition_advance_to_megasatan() {
    // Start hero inside `LaserBeamHelicopter` [215, 29]..[239, 42] while it is still disabled!
    let (mut app, hero, _) = build_satan_run_app(Vec2::new(220.0 * TILE, 32.0 * TILE));
    app.add_systems(
        Update,
        (
            update_triggers,
            update_laser_beams,
            board_helicopters,
            fly_helicopters,
            carry_hero,
            update_extraction,
            leave_level,
        )
            .chain(),
    );

    step_dt(&mut app, 0.025);
    {
        let rt = app.world().resource::<TriggerRuntime>();
        assert!(!rt.enabled[2], "LaserBeamHelicopter must start disabled");
        assert!(!rt.fired[2], "disabled LaserBeamHelicopter must not fire");
        assert!(!rt.enabled[3], "MissionTransition must start disabled");
    }
    assert_eq!(
        app.world_mut()
            .query::<&LaserBeam>()
            .iter(app.world())
            .count(),
        0
    );

    // 1) Move hero into `Call fake heli` [202, 0]..[204, 42].
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(203.0 * TILE, 24.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    for _ in 0..25 {
        step_dt(&mut app, 0.025);
    }
    assert_eq!(
        app.world().resource::<ExtractionState>().phase,
        ExtractionPhase::Called
    );
    assert!(
        app.world().resource::<TriggerRuntime>().enabled[2],
        "Call fake heli must activate LaserBeamHelicopter after 0.5 s"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Helicopter>()
            .iter(app.world())
            .count(),
        1
    );

    // Let the helicopter fly near its pickup hover at (216, 23) + 70 px.
    for _ in 0..60 {
        step_dt(&mut app, 0.025);
    }

    // 2) Move hero onto the helicopter's ladder to board it as a fake ride!
    let heli_pos = app
        .world_mut()
        .query::<(&Helicopter, &Transform)>()
        .single(app.world())
        .unwrap()
        .1
        .translation
        .truncate();
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(
        heli_pos.x + 3.0,
        heli_pos.y - 18.0 + SPRITE_OFFSET_Y,
        Z_PLAYER,
    );
    step_dt(&mut app, 0.025);
    {
        let ext = app.world().resource::<ExtractionState>();
        assert_eq!(
            ext.phase,
            ExtractionPhase::FakeRide,
            "boarding helicopter in only_triggers_win level must use FakeRide"
        );
        assert!(ext.is_boarded());
        assert!(
            !ext.is_over(),
            "fake extraction ride must NOT end the level or show AREA LIBERATED"
        );
    }

    // 3) Let the helicopter climb carrying the hero into `LaserBeamHelicopter` [215, 29]..[239, 42],
    //    wait for the laser beam to spawn, charge (1.0 s), fire, shoot down the helicopter,
    //    activate `MissionTransition`, and play `SatanLaugh` at 3.0 s!
    let mut saw_beam_charging = false;
    let mut saw_beam_firing = false;
    let mut saw_heli_crashing = false;
    let mut saw_satan_laugh = false;
    for _ in 0..220 {
        step_dt(&mut app, 0.025);
        for beam in app.world_mut().query::<&LaserBeam>().iter(app.world()) {
            if beam.phase == LaserPhase::Charging {
                saw_beam_charging = true;
            }
            if beam.phase == LaserPhase::Firing {
                saw_beam_firing = true;
            }
        }
        for heli in app.world_mut().query::<&Helicopter>().iter(app.world()) {
            if heli.is_crashing() {
                saw_heli_crashing = true;
            }
        }
        let sfx_msgs = app.world().resource::<Messages<Sfx>>();
        let mut cursor = sfx_msgs.get_cursor();
        for &s in cursor.read(sfx_msgs) {
            if s == Sfx::AnnouncerSatanLaugh {
                saw_satan_laugh = true;
            }
        }
    }
    assert!(
        app.world().resource::<TriggerRuntime>().fired[2],
        "LaserBeamHelicopter must fire once the ascending helicopter enters [215,29]..[239,42]"
    );
    assert!(
        saw_beam_charging,
        "CallLaserBeam must charge up before firing"
    );
    assert!(
        saw_beam_firing,
        "CallLaserBeam must fire after 1.0 s charge-up"
    );
    assert!(
        saw_heli_crashing,
        "BossLaserBeam must shoot down the extraction helicopter"
    );
    assert!(
        !app.world().resource::<ExtractionState>().is_boarded(),
        "crashing helicopter must detach the hero into free fall"
    );
    assert!(
        !app.world().resource::<ExtractionState>().is_over(),
        "shooting down the fake helicopter must NOT trigger victory overlay"
    );
    assert!(
        app.world().resource::<TriggerRuntime>().enabled[3],
        "LaserBeamHelicopter must activate MissionTransition"
    );
    assert!(
        saw_satan_laugh,
        "LevelEvent(30) must emit Sfx::AnnouncerSatanLaugh at 3.0 s"
    );

    // 4) Drop hero into `MissionTransition` [199, 0]..[239, 4]:
    //    `SetImmuneToOutOfBounds` protects hero below -TILE * 3.0 while `GoToLevelSilent`
    //    fades to black at 3.0 s and advances silently to `level_megasatan`!
    app.add_systems(Update, update_player.before(update_triggers));
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(220.0 * TILE, 2.0 * TILE + SPRITE_OFFSET_Y, Z_PLAYER);
    step_dt(&mut app, 0.025);
    assert!(
        app.world().resource::<TriggerRuntime>().fired[3],
        "MissionTransition must fire when hero falls through [199,0]..[239,4]"
    );
    assert!(
        app.world().get::<ImmuneToOutOfBounds>(hero).is_some(),
        "ExecuteFunction(SetImmuneToOutOfBounds) must make hero immune to pit death"
    );

    // Place hero deep below the abyss (-120 px < -48 px): must stay alive!
    app.world_mut()
        .get_mut::<Transform>(hero)
        .unwrap()
        .translation = Vec3::new(220.0 * TILE, -120.0 + SPRITE_OFFSET_Y, Z_PLAYER);
    for _ in 0..10 {
        step_dt(&mut app, 0.025);
    }
    assert!(
        !app.world().get::<PlayerLife>(hero).unwrap().dead,
        "hero with SetImmuneToOutOfBounds must survive plummeting below -TILE * 3.0"
    );

    // Advance past the 3.0 s `GoToLevelSilent` delay + 0.5 s black fade (2.0/s).
    for _ in 0..160 {
        step_dt(&mut app, 0.025);
    }
    assert_eq!(
        app.world().resource::<CampaignState>().index,
        mission_index("level_megasatan"),
        "GoToLevelSilent must silently advance from Satan Run to Mega Satan Final"
    );
    assert!(
        app.world().resource::<MissionFail>().restart,
        "silent transition must trigger level reload"
    );
}

#[test]
fn undead_trap_quick_trigger_spawns_warlock_portals() {
    // `(82, 0)` at `(64, 28)` sits 4 tiles above the floor at row 24 (`row ± 5` catches row 25).
    let (mut app, _, _) = build_satan_run_app(Vec2::new(64.0 * TILE, 25.0 * TILE));
    app.add_systems(Update, update_triggers);

    step_dt(&mut app, 0.025);
    let portals = app.world_mut().query::<&Portal>().iter(app.world()).count();
    assert!(
        portals > 0,
        "QuickTriggerHell (82, 0) UndeadTrapTriggerObject must spawn warlock portals from floor height"
    );
}

#[test]
fn america_campaign_progression_links_beefysatan_satan_run_megasatan() {
    let beefy = mission_index("level_beefysatan");
    let satan_run = mission_index("level_hell_satan_run");
    let megasatan = mission_index("level_megasatan");
    assert_eq!(CAMPAIGN_MISSIONS[beefy].stage, 11);
    assert_eq!(CAMPAIGN_MISSIONS[satan_run].stage, 12);
    assert_eq!(CAMPAIGN_MISSIONS[megasatan].stage, 13);

    let mut progress = CampaignProgress::default();
    for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if m.territory == Territory::America && m.stage < 11 {
            progress.mark_completed(i);
        }
    }
    assert_eq!(next_mission(Territory::America, &progress), Some(beefy));
    progress.mark_completed(beefy);
    assert_eq!(next_mission(Territory::America, &progress), Some(satan_run));
    progress.mark_completed(satan_run);
    assert_eq!(next_mission(Territory::America, &progress), Some(megasatan));
}
