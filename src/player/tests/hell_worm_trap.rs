//! Headless e2e verification of Hell Mission 11 (`Worm Trap Mouse` ->
//! `level_hell_worm_trap`, `WM_Hell[10]`, `217×90`, `Territory::America`,
//! `stage: 10`).

use std::time::Duration;

use bevy::prelude::*;

use crate::ammo_box::{AmmoBox, run_ammo_boxes};
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::bone_worm::{BoneWorm, raise_bone_worms, strike_bone_worms};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{
    CrateCanopy, CrateParachute, DoodadSprites, spawn_doodads, spawn_parachuted_ammo_crate,
    strike_canopies, update_falling_blocks,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::exit_portal::{ExitPortal, PLACE as PORTAL_PLACE};
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, LevelMeta, PORTAL, Territory, TriggerActionDef,
    TriggerDef, TriggerKind, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player,
    PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::scenes::{Call, Role};
use crate::terrain::{
    AMMO_CRATE, FallingBlock, OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth,
};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::weather::{Ambience, Weather};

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

fn build_worm_trap_app(hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index("level_hell_worm_trap"));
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
    let sprites = DoodadSprites::default();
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
    app.insert_resource(terrain_sprites);
    app.world_mut().flush();

    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_triggers,
            raise_bone_worms,
            strike_bone_worms,
            strike_canopies,
            update_falling_blocks,
            run_ammo_boxes,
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

fn worm_at(app: &mut App, cell: (i32, i32)) -> Option<&BoneWorm> {
    let world = app.world_mut();
    let mut q = world.query::<(&BoneWorm, &Role)>();
    q.iter(world)
        .find_map(|(worm, role)| (role.0 == cell).then_some(worm))
}

#[test]
fn level_hell_worm_trap_loads_with_expected_meta_doodads_and_triggers() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_worm_trap.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_worm_trap");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 10);

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (217, 90));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.spawn_mode, PORTAL);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.ambience, 1);
    assert!(level.meta.ammo_crates);
    assert_eq!(level.meta.bloom, Some((0.8227, 1.1625)));

    let count_doodad = |dtype: u16, var: i32| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dtype && d.variation == var)
            .count()
    };
    assert_eq!(count_doodad(1, 0), 4, "4 Cages");
    assert_eq!(count_doodad(3, 0), 4, "4 CheckPoints");
    assert_eq!(count_doodad(33, 0), 1, "1 HorizontalCheckPoint");
    assert_eq!(count_doodad(75, 0), 2, "2 CheckPointAirdrop High");
    assert_eq!(count_doodad(75, 1), 1, "1 CheckPointAirdrop Low");
    assert_eq!(count_doodad(5, 12), 2, "2 Skinless Mooks");
    assert_eq!(count_doodad(21, 2), 3, "3 SawBlades");
    assert_eq!(count_doodad(21, 3), 1, "1 SawBladeReversed");
    assert_eq!(count_doodad(21, 5), 9, "9 Hell Spikes");
    assert_eq!(count_doodad(30, 1), 1, "1 TerrainRotator");
    assert_eq!(count_doodad(46, 1), 2, "2 WideCrates");
    assert_eq!(count_doodad(55, 7), 2, "2 AirdropTriggerObjects");
    assert_eq!(count_doodad(74, 0), 4, "4 HellDogs");
    assert_eq!(count_doodad(74, 2), 3, "3 Laying Undead");
    assert_eq!(count_doodad(74, 3), 2, "2 Warlocks");
    assert_eq!(count_doodad(74, 4), 1, "1 HellBoomer");
    assert_eq!(count_doodad(74, 6), 1, "1 HellBigGuy");
    assert_eq!(count_doodad(74, 9), 23, "23 LostSouls");
    assert_eq!(count_doodad(74, 12), 1, "1 BoneWorm (Worm2)");
    assert_eq!(count_doodad(74, 13), 1, "1 BoneWorm Behind (Worm1)");
    assert_eq!(count_doodad(80, 4), 22, "22 BloodPool tiles");

    // 6 level triggers + 2 QuickTrigger (55, 7) AmmoCrate triggers = 8 triggers.
    assert_eq!(level.triggers.len(), 8);

    // Activate Worms
    assert_eq!(level.triggers[0].kind, TriggerKind::Area);
    assert_eq!(
        (level.triggers[0].bottom_left, level.triggers[0].upper_right),
        ((166, 0), (187, 44))
    );
    assert!(level.triggers[0].actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::Call {
            cell: (157, 22),
            function: Call::Activate,
            ..
        }
    )));
    assert!(level.triggers[0].actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::Call {
            cell: (192, 22),
            function: Call::Activate,
            ..
        }
    )));

    // Deactivate Worms
    assert_eq!(
        (level.triggers[1].bottom_left, level.triggers[1].upper_right),
        ((142, 0), (144, 40))
    );
    assert!(level.triggers[1].actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::LevelEvent {
            action_type: 17,
            cutscene: 9,
            ..
        }
    )));

    // WormDeath 1 & 2 Entity triggers
    assert_eq!(level.triggers[2].kind, TriggerKind::Entity(vec![(157, 22)]));
    assert_eq!(level.triggers[3].kind, TriggerKind::Entity(vec![(192, 22)]));

    // Portal Variable trigger
    assert_eq!(
        level.triggers[4].kind,
        TriggerKind::Variable {
            name: "WormDeath".to_string(),
            value: 2.0,
            smaller: false,
        }
    );
    assert!(level.triggers[4].actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::CallHellPortal {
            col: 189,
            row: 24,
            ..
        }
    )));

    // Silence trigger
    assert!(
        level.triggers[5]
            .actions
            .iter()
            .any(|a| matches!(a, TriggerActionDef::Weather { ambience: 11, .. }))
    );

    // 2x QuickTrigger(55, 7) AmmoCrate drops
    let ammo_drops: Vec<(i32, i32)> = level
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter_map(|a| match *a {
            TriggerActionDef::AmmoCrate { col, row, .. } => Some((col, row)),
            _ => None,
        })
        .collect();
    assert_eq!(ammo_drops, vec![(181, 58), (170, 60)]);
}

#[test]
fn silence_and_deactivate_worms_drive_ambience_music_and_worm_dormancy() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_worm_trap.full").exists() {
        return;
    }
    let (mut app, hero, cam) = build_worm_trap_app(Vec2::new(10.0 * TILE, 22.0 * TILE));
    step(&mut app, 2);

    // Both BoneWorms spawned with their Role cells and distinct prefab configs.
    let w1 = worm_at(&mut app, (157, 22)).expect("Worm1 (var 13) spawned with Role");
    assert!(w1.is_behind());
    assert_eq!(w1.hp(), 150);
    assert!(w1.is_enabled() && !w1.is_awake());

    let w2 = worm_at(&mut app, (192, 22)).expect("Worm2 (var 12) spawned with Role");
    assert!(!w2.is_behind());
    assert_eq!(w2.hp(), 125);
    assert!(w2.is_enabled() && !w2.is_awake());

    // Enter Silence trigger ([117,10]..[124,28]): fades out music + Ambience::HellFire (11).
    move_hero(&mut app, hero, Vec2::new(120.0 * TILE, 20.0 * TILE));
    step(&mut app, 3);
    assert!(app.world().resource::<MusicState>().is_fading());
    assert_eq!(
        app.world().resource::<Weather>().ambience,
        Some(Ambience::HellFire)
    );

    // Enter Deactivate Worms ([142,0]..[144,40]): disables both worms + HellPulse music (17, 9).
    move_hero(&mut app, hero, Vec2::new(143.0 * TILE, 20.0 * TILE));
    step(&mut app, 2);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::HellPulse
    );
    assert!(!worm_at(&mut app, (157, 22)).unwrap().is_enabled());
    assert!(!worm_at(&mut app, (192, 22)).unwrap().is_enabled());

    // Panning camera directly over both worms must NOT wake them while deactivated.
    move_cam(&mut app, cam, Vec2::new(175.0 * TILE, 22.0 * TILE));
    step(&mut app, 30);
    assert!(!worm_at(&mut app, (157, 22)).unwrap().is_awake());
    assert!(!worm_at(&mut app, (192, 22)).unwrap().is_awake());

    // 3.0s delayed Weather(ambience=1) silences ambience ("No Ambience").
    step(&mut app, 70);
    assert_eq!(app.world().resource::<Weather>().ambience, None);
}

#[test]
fn activate_worms_and_killing_both_triggers_variable_portal() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_worm_trap.full").exists() {
        return;
    }
    let (mut app, hero, cam) = build_worm_trap_app(Vec2::new(143.0 * TILE, 20.0 * TILE));
    step(&mut app, 3);
    assert!(!worm_at(&mut app, (157, 22)).unwrap().is_enabled());
    assert!(!worm_at(&mut app, (192, 22)).unwrap().is_enabled());

    // Enter Activate Worms ([166,0]..[187,44]).
    move_hero(&mut app, hero, Vec2::new(175.0 * TILE, 22.0 * TILE));
    move_cam(&mut app, cam, Vec2::new(175.0 * TILE, 22.0 * TILE));
    step(&mut app, 3);
    assert_eq!(
        app.world()
            .resource::<TriggerRuntime>()
            .variable("WormDeath"),
        Some(0.0)
    );
    // Still dormant before the 1.0s Activate delay elapses.
    assert!(!worm_at(&mut app, (157, 22)).unwrap().is_awake());
    assert!(!worm_at(&mut app, (192, 22)).unwrap().is_awake());

    // Advance past 1.0s -> both worms activate and rise out of the ground!
    step(&mut app, 60);
    assert!(worm_at(&mut app, (157, 22)).unwrap().is_enabled());
    assert!(worm_at(&mut app, (157, 22)).unwrap().is_awake());
    assert!(worm_at(&mut app, (192, 22)).unwrap().is_enabled());
    assert!(worm_at(&mut app, (192, 22)).unwrap().is_awake());

    // Kill Worm1 at (157, 22) via explosion at its head.
    let w1_head = worm_at(&mut app, (157, 22)).unwrap().pose()[0].0;
    app.world_mut().write_message(Explosion {
        pos: w1_head,
        radius: 64.0,
        damage: 200,
        ..default()
    });
    step(&mut app, 3);
    assert!(!worm_at(&mut app, (157, 22)).unwrap().is_alive());
    assert_eq!(
        app.world()
            .resource::<TriggerRuntime>()
            .variable("WormDeath"),
        Some(1.0)
    );
    // Only 1 worm dead -> Portal Variable trigger (WormDeath >= 2.0) must NOT fire yet.
    step(&mut app, 90);
    let portal_count = app
        .world_mut()
        .query::<&ExitPortal>()
        .iter(app.world())
        .count();
    assert_eq!(portal_count, 0);

    // Kill Worm2 at (192, 22) via explosion at its head.
    let w2_head = worm_at(&mut app, (192, 22)).unwrap().pose()[0].0;
    app.world_mut().write_message(Explosion {
        pos: w2_head,
        radius: 64.0,
        damage: 200,
        ..default()
    });
    step(&mut app, 3);
    assert!(!worm_at(&mut app, (192, 22)).unwrap().is_alive());
    assert_eq!(
        app.world()
            .resource::<TriggerRuntime>()
            .variable("WormDeath"),
        Some(2.0)
    );

    // Portal trigger fires -> after 2.5s CallHellPortal spawns ExitPortal at (189, 24) + PORTAL_PLACE!
    step(&mut app, 85);
    let portals: Vec<Vec2> = app
        .world_mut()
        .query_filtered::<&Transform, With<ExitPortal>>()
        .iter(app.world())
        .map(|tf| tf.translation.truncate())
        .collect();
    let expected = Vec2::new(189.0 * TILE, 24.0 * TILE) + PORTAL_PLACE;
    assert_eq!(portals, vec![expected]);
}

#[test]
fn quick_trigger_55_7_drops_parachuted_ammo_crate_and_broken_canopy_spills_ammo() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_worm_trap.full").exists() {
        return;
    }
    let (mut app, hero, _) = build_worm_trap_app(Vec2::new(10.0 * TILE, 22.0 * TILE));
    step(&mut app, 2);

    // Enter QuickTrigger (55, 7) at (170, 34) -> Area [169,30]..[171,46] spawns AmmoCrate at (170, 60).
    move_hero(&mut app, hero, Vec2::new(170.0 * TILE, 34.0 * TILE));
    step(&mut app, 2);
    // Move hero out of the drop column so the crate lands cleanly on the floor, not on the hero.
    move_hero(&mut app, hero, Vec2::new(164.0 * TILE, 22.0 * TILE));

    let falling_chutes = app
        .world_mut()
        .query_filtered::<&FallingBlock, With<CrateParachute>>()
        .iter(app.world())
        .count();
    assert_eq!(falling_chutes, 1, "parachuted AmmoCrate must spawn");

    // Verify fall speed is capped at CrateBlock.parachhuteFallSpeed (-110 px/s).
    step(&mut app, 15);
    let vel_y = app
        .world_mut()
        .query_filtered::<&FallingBlock, With<CrateParachute>>()
        .single(app.world())
        .unwrap()
        .vel_y;
    assert!(
        (vel_y + 110.0).abs() < 1.0,
        "parachuted crate fall speed should cap at -110, got {vel_y}"
    );

    // Advance until it lands intact on the arena floor in col 170.
    step(&mut app, 200);
    assert_eq!(
        app.world_mut()
            .query::<&FallingBlock>()
            .iter(app.world())
            .count(),
        0
    );
    let grid = app.world().resource::<TerrainGrid>();
    let landed_row = (0..grid.height)
        .find(|&r| {
            grid.cells[r][170] == 18
                && grid
                    .rolled
                    .get(&(170, r))
                    .is_some_and(|rolled| rolled.variant == AMMO_CRATE)
        })
        .expect("parachuted AmmoCrate must land intact as AMMO_CRATE on col 170");
    assert!(grid.is_solid(170, landed_row as i32 - 1));

    // Now test a crate whose canopy is destroyed mid-air: it smashes on impact and spills an AmmoBox!
    {
        let world = app.world_mut();
        spawn_parachuted_ammo_crate(&mut world.commands(), None, None, true, 172, 34);
    }
    app.world_mut().flush();
    let canopies: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<CrateCanopy>>()
        .iter(app.world())
        .collect();
    assert_eq!(canopies.len(), 1);
    app.world_mut().entity_mut(canopies[0]).despawn();
    step(&mut app, 60);
    let ammo_boxes = app
        .world_mut()
        .query::<&AmmoBox>()
        .iter(app.world())
        .count();
    assert_eq!(
        ammo_boxes, 1,
        "ammo crate without canopy must smash and spill AmmoBox"
    );
}

#[test]
fn variable_trigger_matches_original_comparison_semantics() {
    let level = LevelData {
        width: 16,
        height: 16,
        spawn_tile: (2, 2),
        meta: LevelMeta::default(),
        raw_terrain: vec![vec![0; 16]; 16],
        raw_back: vec![vec![0; 16]; 16],
        triggers: vec![
            // >= 2.0
            TriggerDef {
                kind: TriggerKind::Variable {
                    name: "Score".into(),
                    value: 2.0,
                    smaller: false,
                },
                bottom_left: (0, 0),
                upper_right: (0, 0),
                only_once: false,
                needs_brotality: false,
                start_enabled: true,
                actions: vec![TriggerActionDef::Lives {
                    delay: 0.0,
                    count: 7,
                }],
            },
            // <= 1.0
            TriggerDef {
                kind: TriggerKind::Variable {
                    name: "Timer".into(),
                    value: 1.0,
                    smaller: true,
                },
                bottom_left: (0, 0),
                upper_right: (0, 0),
                only_once: false,
                needs_brotality: false,
                start_enabled: true,
                actions: vec![TriggerActionDef::Lives {
                    delay: 0.0,
                    count: 9,
                }],
            },
            // Unset variable with !smaller && value < 0.0 fires immediately.
            TriggerDef {
                kind: TriggerKind::Variable {
                    name: "Unset".into(),
                    value: -1.0,
                    smaller: false,
                },
                bottom_left: (0, 0),
                upper_right: (0, 0),
                only_once: false,
                needs_brotality: false,
                start_enabled: true,
                actions: vec![],
            },
        ],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .insert_resource(level)
        .insert_resource(grid)
        .insert_resource(hp)
        .init_resource::<TerrainDirty>()
        .init_resource::<TriggerRuntime>()
        .insert_resource(PlayerLives(2))
        .add_systems(Update, update_triggers);

    app.update();
    let rt = app.world().resource::<TriggerRuntime>();
    assert_eq!(rt.fired, vec![false, false, true]);

    // Set Score=1.5 and Timer=2.0 -> neither >=2 nor <=1 fires.
    app.world_mut()
        .resource_mut::<LevelData>()
        .triggers
        .push(TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![
                TriggerActionDef::Variable {
                    delay: 0.0,
                    manipulation: 2,
                    amount: 1.5,
                    name: "Score".into(),
                },
                TriggerActionDef::Variable {
                    delay: 0.0,
                    manipulation: 2,
                    amount: 2.0,
                    name: "Timer".into(),
                },
            ],
        });
    app.update();
    app.update();
    assert_eq!(
        &app.world().resource::<TriggerRuntime>().fired[..2],
        &[false, false]
    );

    // Increment Score +0.5 -> 2.0 (>= 2.0 fires), Decrement Timer -1.0 -> 1.0 (<= 1.0 fires).
    app.world_mut()
        .resource_mut::<LevelData>()
        .triggers
        .push(TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![
                TriggerActionDef::Variable {
                    delay: 0.0,
                    manipulation: 0,
                    amount: 0.5,
                    name: "Score".into(),
                },
                TriggerActionDef::Variable {
                    delay: 0.0,
                    manipulation: 1,
                    amount: 1.0,
                    name: "Timer".into(),
                },
            ],
        });
    app.update();
    app.update();
    assert_eq!(
        &app.world().resource::<TriggerRuntime>().fired[..2],
        &[true, true]
    );
}
