//! Headless e2e verification of Hell Mission 4 (`Tomb of unf Zip` -> `level_hell_tomb`,
//! `WM_Hell[3]`, `256×62`, `Territory::America`, `stage: 3`) and Hell Mission 6
//! (`Trench - no souls` -> `level_hell_trench`, `WM_Hell[5]`, `187×76`,
//! `Territory::America`, `stage: 5`).

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::boss_cutscene::{self, BossCard, start_boss_cutscene, update_boss_cutscene};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{
    DoodadSprites, MookExtra, MookKind, PureEvil, SatanAi, spawn_doodads, update_mooks,
    update_pure_evil,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::exit_portal::{ExitPortal, PLACE as PORTAL_PLACE};
use crate::extraction::{ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::hell_brute::raise_flames;
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player,
    PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::saw_blade::SawBlade;
use crate::scenes::{Acting, Order, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::warlock::cast_spells;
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

fn build_hell_app(mission_id: &str, hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index(mission_id));
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(ActiveBroDef(crate::assets::bro_defs::BROS[0]));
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
    app.init_resource::<BossCard>();
    app.insert_resource(ExtractionState::default());
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(2));
    app.insert_resource(crate::audio::tests::silent_bank());
    app.init_resource::<MusicState>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    let mut images = Assets::<Image>::default();
    // Give `saw_blade` and `saw_blade_hell` distinct handles so tests can verify Hell blade art.
    let sprites = DoodadSprites {
        saw_blade: images.add(Image::default()),
        saw_blade_hell: images.add(Image::default()),
        ..Default::default()
    };
    let terrain_sprites = L1TerrainSprites::load(&root, &mut images);
    app.insert_resource(images);
    app.insert_resource(sprites.clone());

    let (hero, cam) = {
        let world = app.world_mut();
        spawn_doodads(
            &mut world.commands(),
            &sprites,
            &terrain_sprites,
            &grid,
            &level,
        );
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        let hero = spawn_test_hero(world, hero_feet);
        let cam = world
            .spawn((
                ParallaxCamera,
                Projection::Orthographic(OrthographicProjection::default_2d()),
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
            start_boss_cutscene,
            update_boss_cutscene,
            update_pure_evil,
            update_mooks,
            raise_flames,
            cast_spells,
            update_extraction,
            update_music,
        )
            .chain(),
    );

    (app, hero, cam)
}

fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn move_hero(app: &mut App, hero: Entity, feet: Vec2) {
    let mut tf = app.world_mut().get_mut::<Transform>(hero).unwrap();
    tf.translation.x = feet.x;
    tf.translation.y = feet.y + SPRITE_OFFSET_Y;
}

fn move_cam(app: &mut App, cam: Entity, at: Vec2) {
    let mut tf = app.world_mut().get_mut::<Transform>(cam).unwrap();
    tf.translation.x = at.x;
    tf.translation.y = at.y;
}

fn dismiss_cutscene(app: &mut App) {
    // Wait past `skip_after` (1.0 s) and press fire to close the boss card.
    step(app, 36);
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = true;
    app.update();
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = false;
    app.update();
}

#[test]
fn hell_tomb_catalog_doodads_and_traps() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_tomb.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_tomb");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 3);

    let level: LevelData = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (256, 62));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.bloom, Some((1.2047, 1.0)));

    let count = |dt: u16, var: Option<i32>| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dt && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count(5, Some(12)), 19, "Mook(12) Skinless");
    assert_eq!(count(21, Some(2)), 4, "Trap(2) SawBlade Hell");
    assert_eq!(count(21, Some(3)), 3, "Trap(3) SawBladeReversed Hell");
    assert_eq!(count(21, Some(5)), 8, "Trap(5) Spikes Hell");
    assert_eq!(count(29, Some(2)), 2, "HangingDoodads(2)");
    assert_eq!(count(29, Some(3)), 3, "HangingDoodads(3)");
    assert_eq!(count(30, Some(0)), 1, "TerrainRotators(0)");
    assert_eq!(count(30, Some(1)), 1, "TerrainRotators(1)");
    assert_eq!(count(33, Some(0)), 1, "HorizontalCheckPoint(0)");
    assert_eq!(count(43, Some(0)), 6, "Zipline(0)");
    assert_eq!(count(77, Some(0)), 6, "VentDoodad(0)");
    assert_eq!(count(74, Some(5)), 32, "Doodad74(5) UndeadBomber");
    assert_eq!(count(74, Some(6)), 2, "Doodad74(6) HellBigGuy Executioner");
    assert_eq!(count(79, None), 2, "Fog(79)");
    assert_eq!(count(83, Some(1)), 3, "HellFog(83)");
    assert_eq!(count(80, Some(4)), 63, "Hell Blood Pool");
    assert_eq!(count(80, Some(5)), 3, "Hell Blood Pool With Skulls");

    // Cutscene 118 (`Executioner`) is extracted and wired into `BOSS_CUTSCENES`.
    let card = boss_cutscene::by_id(118).expect("CutsceneName.Executioner (118) must exist");
    assert_eq!(card.nodes.len(), 8);
    assert_eq!(card.sounds.len(), 2);

    // Spawn the level and confirm all 7 Hell saw blades use `saw_blade_hell` art.
    let (mut app, _, _) = build_hell_app("level_hell_tomb", Vec2::new(32.0, 384.0));
    let hell_blade_handle = app
        .world()
        .resource::<DoodadSprites>()
        .saw_blade_hell
        .clone();
    let regular_blade_handle = app.world().resource::<DoodadSprites>().saw_blade.clone();
    assert_ne!(hell_blade_handle, regular_blade_handle);
    let mut blades = app.world_mut().query::<(&SawBlade, &Sprite)>();
    let blade_sprites: Vec<_> = blades.iter(app.world()).collect();
    assert_eq!(
        blade_sprites.len(),
        7,
        "4 clockwise + 3 reversed Hell saw blades"
    );
    assert!(
        blade_sprites
            .iter()
            .all(|(_, s)| s.image == hell_blade_handle),
        "Hell saw blades must use SawBlades Hell sheet"
    );

    // Confirm HellEnemy spawns carry `Role` for both Executioners and HellCharge bombers.
    let mut roles = app.world_mut().query::<(&Role, &MookExtra)>();
    let mut has_role = |cell: (i32, i32), kind: MookKind| {
        roles
            .iter(app.world())
            .any(|(r, ex)| r.0 == cell && ex.kind == kind)
    };
    assert!(has_role((225, 30), MookKind::HellBigGuy));
    assert!(has_role((241, 31), MookKind::HellBigGuy));
    assert!(has_role((38, 9), MookKind::UndeadBomber));
    assert!(has_role((215, 17), MookKind::UndeadBomber));
}

#[test]
fn hell_tomb_executioner_intro_cutscene_118_orders_music_and_success() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_tomb.full").exists() {
        return;
    }
    let (mut app, hero, cam) = build_hell_app("level_hell_tomb", Vec2::new(32.0, 384.0));

    // 1) `Charge1` OnScreen trigger alerts `HellCharge1` bombers at (38, 9) and (39, 9).
    move_cam(&mut app, cam, Vec2::new(40.0 * TILE, 9.0 * TILE));
    step(&mut app, 6);
    {
        let mut q = app.world_mut().query::<(&Role, &MookExtra)>();
        let alerted = q
            .iter(app.world())
            .filter(|(r, ex)| matches!(r.0, (38, 9) | (39, 9)) && ex.mind.is_alert())
            .count();
        assert_eq!(
            alerted, 2,
            "HellCharge1 bombers must become alerted by Orders"
        );
    }

    // 2) `fade out` (194..201, 0..19) fades music out, then `OMinous` (213..218, 0..25) starts SatanChant.
    move_hero(&mut app, hero, Vec2::new(198.0 * TILE, 10.0 * TILE));
    step(&mut app, 3);
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "FadeOutMusic (12) must fade out music in Hell"
    );
    move_hero(&mut app, hero, Vec2::new(215.0 * TILE, 12.0 * TILE));
    step(&mut app, 3);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SatanChant,
        "SwitchToOminousMusic(10) must play SatanChant in Tomb of unf Zip"
    );

    // 3) `Executioner intro` (221..245, 16..27): CameraMove + Executioner1..2 Orders + Cutscene 118.
    let mut laugh_sounds = 0usize;
    let mut alert_bubbles = 0usize;
    move_hero(&mut app, hero, Vec2::new(225.0 * TILE, 20.0 * TILE));
    move_cam(&mut app, cam, Vec2::new(234.0 * TILE, 31.0 * TILE));
    app.update();

    // Immediately after trigger fires, camera targets (234, 31) and both Executioners are Acting.
    let cam_target = app
        .world()
        .resource::<TriggerRuntime>()
        .camera_target()
        .expect("Executioner intro must start CameraMove");
    assert!((cam_target.x - 234.0 * TILE).abs() < 16.0);
    {
        let mut q = app.world_mut().query::<(&Role, &Acting)>();
        let acting_execs: Vec<_> = q
            .iter(app.world())
            .filter(|(r, _)| matches!(r.0, (225, 30) | (241, 31)))
            .collect();
        assert_eq!(
            acting_execs.len(),
            2,
            "both Executioners receive scripted Orders"
        );
        assert!(matches!(acting_execs[0].1.front(), Some(Order::Move(_))));
    }

    // Advance up to t = 3.7 s: Executioner1 laughs around t ~ 1.2 s; at t = 3.5 s cutscene 118 activates.
    let mut saw_cutscene_118 = false;
    for _ in 0..120 {
        app.update();
        for s in app.world_mut().resource_mut::<Messages<Sfx>>().drain() {
            if s == Sfx::BigGuyMocks {
                laugh_sounds += 1;
            }
        }
        for v in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(v, VfxEvent::AlertBubble { .. }) {
                alert_bubbles += 1;
            }
        }
        if app.world().resource::<BossCard>().id() == Some(118) {
            saw_cutscene_118 = true;
            break;
        }
    }
    assert!(
        laugh_sounds >= 1 && alert_bubbles >= 1,
        "Executioner Laugh order (ai_cmd=20) must emit BigGuyMocks ({laugh_sounds}) and AlertBubble ({alert_bubbles})"
    );
    assert!(
        saw_cutscene_118,
        "CutsceneName.Executioner (118) must activate at t = 3.5 s"
    );
    dismiss_cutscene(&mut app);
    assert!(!app.world().resource::<CutsceneState>().active);

    // 4) `'Succcess'` area (250..254, 30..40) fires LevelEndSuccess (0.2 s) + explosions.
    move_hero(&mut app, hero, Vec2::new(252.0 * TILE, 33.0 * TILE));
    let mut booms = 0usize;
    for _ in 0..15 {
        app.update();
        booms += app
            .world_mut()
            .resource_mut::<Messages<Explosion>>()
            .drain()
            .count();
    }
    assert!(
        booms >= 1,
        "'Succcess' trigger must fire celebration explosions"
    );
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "'Succcess' LevelEvent(0) must complete Tomb of unf Zip"
    );
}

#[test]
fn hell_trench_catalog_doodads_and_cutscene_120() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_trench.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_trench");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 5);

    let level: LevelData = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (187, 76));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, 0);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.bloom, Some((1.2047, 2.0)));

    let count = |dt: u16, var: Option<i32>| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dt && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count(4, Some(0)), 1, "PureEvil Satan");
    assert_eq!(count(21, Some(5)), 44, "Trap(5) Spikes Hell");
    assert_eq!(count(22, Some(0)), 8, "Fence(0)");
    assert_eq!(count(26, Some(0)), 1, "Door(0)");
    assert_eq!(count(29, Some(2)), 3, "HangingDoodads(2)");
    assert_eq!(count(29, Some(3)), 6, "HangingDoodads(3)");
    assert_eq!(count(30, Some(0)), 2, "TerrainRotators(0)");
    assert_eq!(count(30, Some(1)), 3, "TerrainRotators(1)");
    assert_eq!(count(33, Some(0)), 1, "HorizontalCheckPoint(0)");
    assert_eq!(count(43, Some(0)), 4, "Zipline(0)");
    assert_eq!(count(74, Some(3)), 4, "Warlock");
    assert_eq!(count(74, Some(5)), 10, "UndeadBomber");
    assert_eq!(count(74, Some(6)), 1, "HellBigGuy");

    // Verify CallHellPortal and DamageUnit actions parsed from `Satan Dies Actions`.
    let has_damage_unit = level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::DamageUnit {
                cell: (166, 67),
                damage: 4,
                ..
            }
        )
    });
    let has_call_portal = level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::CallHellPortal {
                col: 163,
                row: 66,
                ..
            }
        )
    });
    assert!(has_damage_unit, "DamageUnit(166, 67, 4) must parse");
    assert!(has_call_portal, "CallHellPortal(163, 66) must parse");

    // Cutscene 120 (`BusinessSatan` -> `Intro_Boss_Satan`) is extracted and wired.
    let card = boss_cutscene::by_id(120).expect("CutsceneName.BusinessSatan (120) must exist");
    assert_eq!(card.nodes.len(), 7);
    assert_eq!(card.sounds.len(), 2);
}

#[test]
fn hell_trench_satan_dies_sequence_damage_unit_and_call_hell_portal() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_trench.full").exists() {
        return;
    }
    let (mut app, hero, cam) = build_hell_app("level_hell_trench", Vec2::new(16.0, 560.0));

    // 1) `Charge` OnScreen trigger alerts `Suicide1` bombers at (43, 14) and (45, 14).
    move_cam(&mut app, cam, Vec2::new(42.0 * TILE, 10.0 * TILE));
    step(&mut app, 6);
    {
        let mut q = app.world_mut().query::<(&Role, &MookExtra)>();
        let alerted = q
            .iter(app.world())
            .filter(|(r, ex)| matches!(r.0, (43, 14) | (45, 14)) && ex.mind.is_alert())
            .count();
        assert_eq!(alerted, 2, "Suicide1 bombers must become alerted by Orders");
    }

    // 2) `Fadeout` -> `Ominous` transitions music to `SatanChant`.
    move_hero(&mut app, hero, Vec2::new(160.0 * TILE, 42.0 * TILE));
    step(&mut app, 3);
    assert!(app.world().resource::<MusicState>().is_fading());
    move_hero(&mut app, hero, Vec2::new(160.0 * TILE, 52.0 * TILE));
    step(&mut app, 3);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SatanChant
    );

    // Record Warlock1 (158, 46) and Warlock2 (167, 45) starting X before `Satan Dies Actions`.
    let warlock_x = |app: &mut App, cell: (i32, i32)| -> Option<f32> {
        let mut q = app.world_mut().query::<(&Role, &Transform)>();
        q.iter(app.world())
            .find(|(r, _)| r.0 == cell)
            .map(|(_, tf)| tf.translation.x)
    };
    let w1_start_x = warlock_x(&mut app, (158, 46)).expect("Warlock1 spawned");
    let w2_start_x = warlock_x(&mut app, (167, 45)).expect("Warlock2 spawned");

    // 3) Enter `Satan Dies Actions` + `Camera to Satan` area [157..169, 55..58].
    move_hero(&mut app, hero, Vec2::new(163.0 * TILE, 56.0 * TILE));
    move_cam(&mut app, cam, Vec2::new(164.0 * TILE, 67.0 * TILE));
    app.update();

    // Confirm Satan and both Warlocks received scripted `Acting` orders.
    {
        let mut q = app.world_mut().query::<(&Role, &Acting)>();
        let mut has_acting = |cell: (i32, i32)| q.iter(app.world()).any(|(r, _)| r.0 == cell);
        assert!(has_acting((166, 67)), "Satan receives scripted Orders");
        assert!(has_acting((158, 46)), "Warlock1 receives scripted Orders");
        assert!(has_acting((167, 45)), "Warlock2 receives scripted Orders");
    }

    // Step through Satan's sequence up to Cutscene 120 (t = 4.1 s), then past DamageUnit (t = 5.0 s)
    // and CallHellPortal (t = 5.5 s).
    let mut saw_question = false;
    let mut saw_laugh = false;
    let mut saw_cutscene_120 = false;
    let mut saw_satan_death_sfx = false;
    let mut satan_disintegrated = false;
    let mut w1_moved_left = false;
    let mut w2_moved_right = false;

    for _ in 0..240 {
        app.update();
        if warlock_x(&mut app, (158, 46)).is_some_and(|x| x < w1_start_x - 8.0) {
            w1_moved_left = true;
        }
        if warlock_x(&mut app, (167, 45)).is_some_and(|x| x > w2_start_x + 8.0) {
            w2_moved_right = true;
        }
        for s in app.world_mut().resource_mut::<Messages<Sfx>>().drain() {
            if s == Sfx::SatanLaugh {
                saw_laugh = true;
            }
            if s == Sfx::SatanDeath {
                saw_satan_death_sfx = true;
            }
        }
        for v in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if matches!(v, VfxEvent::QuestionBubble { .. }) {
                saw_question = true;
            }
        }
        if !saw_cutscene_120 && app.world().resource::<BossCard>().id() == Some(120) {
            saw_cutscene_120 = true;
            dismiss_cutscene(&mut app);
            assert!(!app.world().resource::<CutsceneState>().active);
        }
        // Check Satan's disintegration state right after DamageUnit kills him.
        {
            let mut q = app.world_mut().query::<(&PureEvil, &SatanAi)>();
            if let Some((evil, _)) = q.iter(app.world()).next()
                && !evil.alive
            {
                satan_disintegrated = true;
            }
        }
        let has_portal = app
            .world_mut()
            .query::<&ExitPortal>()
            .iter(app.world())
            .count()
            > 0;
        if has_portal {
            break;
        }
    }

    assert!(
        saw_question,
        "Satan QuestionMark order (ai_cmd=5) must emit QuestionBubble"
    );
    assert!(
        saw_laugh,
        "Satan Fire order (ai_cmd=1) must trigger SatanLaugh"
    );
    assert!(
        saw_cutscene_120,
        "CutsceneName.BusinessSatan (120) must activate at t = 4.1 s"
    );
    assert!(
        saw_satan_death_sfx && satan_disintegrated,
        "DamageUnit (23, int1=4) must kill Satan via AnimateDeath disintegration at t = 5.0 s"
    );

    // Warlock1 moved left toward col 145, Warlock2 moved right toward col 178 (walking off the tower).
    assert!(w1_moved_left, "Warlock1 must move left toward col 145");
    assert!(w2_moved_right, "Warlock2 must move right toward col 178");

    // CallHellPortal (19) spawned ExitPortal at (163, 66) * TILE + PORTAL_PLACE.
    let mut portals = app.world_mut().query::<(&ExitPortal, &Transform)>();
    let (_, portal_tf) = portals
        .single(app.world())
        .expect("CallHellPortal (19) must spawn ExitPortal at t = 5.5 s");
    let expected = Vec2::new(163.0 * TILE, 66.0 * TILE) + PORTAL_PLACE;
    assert!(
        (portal_tf.translation.x - expected.x).abs() < 1.0
            && (portal_tf.translation.y - expected.y).abs() < 1.0,
        "ExitPortal must spawn at {expected:?}, got {:?}",
        portal_tf.translation.truncate()
    );
}
