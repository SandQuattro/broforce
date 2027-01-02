//! Headless e2e tests for Kazakhstan Mission 4 (`Boss Fight Vertical New` ->
//! `level_kz_boss`) and its Rail Fortress boss (`Vertical Boss Machine` /
//! `ExperimentalTerrainBoss (54, 0)` + `ExpendabrosBoss (49, 4)` rail segments).

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{bro_defs, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::blows::DoodadBlow;
use crate::boss_cutscene;
use crate::boss_strikes::strike_bulks;
use crate::bosses::{
    BossRailSegment, InteractiveSprites, RailBoss, WEAK_SPOT_MAX_HP, WallOfGunsTurret,
    spawn_interactive_and_bosses, update_rail_boss,
};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::DoodadSprites;
use crate::enemies::EnemyRocket;
use crate::extraction::{ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::health_bar::{HealthBar, SHOW_BAR, update_health_bar};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
    StrikeBox, update_bullets,
};
use crate::saw_blade::{SawBlade, run_saw_blades, strike_saw_blades};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::weather::{Sky, Weather};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn spawn_test_hero(world: &mut World, feet: Vec2) -> Entity {
    world
        .spawn((
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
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
                frame_rate: 0.0667,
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

fn rail_boss_app(level: LevelData, hero_feet: Vec2) -> App {
    let mut app = App::new();
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let weather = Weather::new(level.biome_theme(), &level.meta);
    let mut rt = TriggerRuntime::default();
    rt.reset(&level.triggers, false);

    app.insert_resource(Time::<()>::default())
        .insert_resource(level)
        .insert_resource(grid)
        .insert_resource(terrain_hp)
        .insert_resource(TerrainDirty::default())
        .insert_resource(weather)
        .insert_resource(rt)
        .init_resource::<InteractiveSprites>()
        .init_resource::<DoodadSprites>()
        .init_resource::<CutsceneState>()
        .init_resource::<CutsceneQueue>()
        .init_resource::<MissionFail>()
        .init_resource::<ExtractionState>()
        .init_resource::<MusicState>()
        .init_resource::<CameraShake>()
        .insert_resource(crate::audio::tests::silent_bank())
        .add_message::<Explosion>()
        .add_message::<EnemyExplosion>()
        .add_message::<DoodadBlow>()
        .add_message::<Sfx>()
        .add_message::<VfxEvent>()
        .add_message::<LevelCue>();

    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(hero_feet.x, hero_feet.y + 40.0, 0.0),
    ));
    spawn_test_hero(app.world_mut(), hero_feet);

    {
        let world = app.world_mut();
        let sprites = world.resource::<InteractiveSprites>().clone();
        let grid = world.resource::<TerrainGrid>().clone();
        let level = world.resource::<LevelData>().clone();
        spawn_interactive_and_bosses(&mut world.commands(), &sprites, &grid, &level);
        world.flush();
    }

    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_triggers,
            strike_saw_blades,
            strike_bulks(),
            update_bullets,
            update_rail_boss,
            run_saw_blades,
            update_health_bar,
            update_music,
            update_extraction,
        )
            .chain(),
    );
    app
}

fn step(app: &mut App, seconds: f32) {
    let frames = (seconds * 60.0).ceil() as usize;
    for _ in 0..frames {
        app.update();
    }
}

fn spawn_bullet(world: &mut World, pos: Vec2, vel: Vec2, damage: i32) {
    world.spawn((
        Bullet {
            vel,
            life: 2.0,
            anim_time: 0.0,
            def: bro_defs::ProjectileDef {
                damage,
                ..bro_defs::BROS[0].projectile
            },
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_xyz(pos.x, pos.y, 0.0),
    ));
}

#[test]
fn level_kz_boss_loads_with_authentic_metadata_doodads_and_triggers() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let idx = mission_index("level_kz_boss");
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (187, 111));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.music, 9);
    assert_eq!(level.meta.weather, 4);
    assert_eq!(level.meta.ambience, 1);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::Burning));

    let count = |dtype: u16, var: Option<i32>| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dtype && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count(54, Some(0)), 1, "ExperimentalTerrainBoss (54, 0)");
    assert_eq!(count(49, Some(4)), 6, "6 ExpendabrosBoss(4) rail segments");
    assert_eq!(count(47, None), 4, "4 WallOfGuns");
    assert_eq!(count(43, Some(0)), 10, "10 Ziplines");
    assert_eq!(count(1, Some(0)), 6, "6 Cages");
    assert_eq!(count(3, Some(0)), 8, "8 CheckPoints");
    assert_eq!(count(26, Some(0)), 11, "11 Doors");
    assert_eq!(count(30, None), 4, "4 TerrainRotators");
    assert_eq!(count(55, Some(8)), 1, "1 QuickTrigger(55, 8) cage airdrop");

    // Verify QuickTrigger (55, 8) at (30, 77) compiled into Area(29, 73..32, 89) -> Cage(30, 103).
    let has_cage_airdrop = level.triggers.iter().any(|t| {
        t.kind == TriggerKind::Area
            && t.bottom_left == (29, 73)
            && t.upper_right == (32, 89)
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::Cage {
                        col: 30,
                        row: 103,
                        ..
                    }
                )
            })
    });
    assert!(
        has_cage_airdrop,
        "QuickTrigger(55, 8) must compile to Area(29,73..32,89) -> ACTION Cage 0.0 30 103"
    );

    // Cutscene 102 (`CutsceneName.Elevator` -> `Intro_Boss_Elevator`) must exist.
    let card = boss_cutscene::by_id(102).expect("cutscene 102 (Intro_Boss_Elevator) must exist");
    assert!(card.hold_at > 0.0);
    assert!(!card.nodes.is_empty());
    assert!(!card.sounds.is_empty());

    // `Camera` trigger must call cutscene 102 and SwitchToBossMusic(4).
    let has_camera_intro = level.triggers.iter().any(|t| {
        t.kind == TriggerKind::Area
            && t.bottom_left == (23, 8)
            && t.upper_right == (65, 21)
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::LevelEvent {
                        action_type: 2,
                        cutscene: 102,
                        ..
                    }
                )
            })
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::LevelEvent {
                        action_type: 3,
                        cutscene: 4,
                        ..
                    }
                )
            })
    });
    assert!(
        has_camera_intro,
        "Camera trigger must fire Cutscene(102) and SwitchToBossMusic(4)"
    );
}

#[test]
fn rail_boss_spawns_moves_along_rails_and_carries_attached_saws_and_hero() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_kz_boss"));
    // Place hero at col 5, row 15 (far left, outside boss mover's xSensitivityRange=330).
    let mut app = rail_boss_app(level, Vec2::new(5.0 * TILE, 15.0 * TILE));
    step(&mut app, 0.05);

    {
        let world = app.world_mut();
        let mut rail_cells: Vec<(i32, i32)> = world
            .query::<&BossRailSegment>()
            .iter(world)
            .map(|r| r.cell)
            .collect();
        rail_cells.sort();
        assert_eq!(
            rail_cells,
            vec![(47, 4), (47, 20), (47, 36), (47, 52), (47, 68), (47, 80)],
            "6 vertical rail track segments must spawn along col 47"
        );
        assert_eq!(
            world.query::<&WallOfGunsTurret>().iter(world).count(),
            4,
            "4 WallOfGuns turrets must spawn"
        );
        assert_eq!(
            world.query::<&SawBlade>().iter(world).count(),
            4,
            "4 top SawBlades must spawn with Vertical Boss Machine"
        );
        let boss = world
            .query::<&RailBoss>()
            .single(world)
            .expect("RailBoss must spawn at (47, 21)");
        assert_eq!(boss.pos, Vec2::new(47.0 * TILE, 21.0 * TILE));
        assert_eq!(boss.intact_solid_count(), 54);
        assert_eq!(boss.intact_battery_count(), 6);
        assert_eq!(boss.weak_hp, WEAK_SPOT_MAX_HP);
        assert!(
            !world.resource::<TerrainGrid>().caged.is_empty(),
            "intact boss hull blocks must occupy grid.caged"
        );
    }

    // Move hero onto the boss's upper deck (`(47*16, 21*16 + 136)`) to trigger ascent & riding.
    let start_boss_y = 21.0 * TILE;
    let start_hero_y = start_boss_y + 136.0;
    {
        let world = app.world_mut();
        let mut pq = world.query_filtered::<&mut Transform, With<Player>>();
        let mut ptf = pq.single_mut(world).unwrap();
        ptf.translation.x = 47.0 * TILE;
        ptf.translation.y = start_hero_y + SPRITE_OFFSET_Y;
    }

    // `thinkRate = 0.333 s` + `pauseBeforeMoving = 1.0 s` + ~0.5 s of climb at 128 px/s.
    step(&mut app, 2.1);

    let world = app.world_mut();
    let boss_y = world.query::<&RailBoss>().single(world).unwrap().pos.y;
    assert!(
        boss_y >= start_boss_y + 64.0 - 0.5,
        "BossBlocksMover must climb by 64 px step (start={start_boss_y}, now={boss_y})"
    );
    let climbed = boss_y - start_boss_y;
    let hero_y = world
        .query_filtered::<&Transform, With<Player>>()
        .single(world)
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(
        hero_y >= start_hero_y + climbed - 2.0,
        "hero standing on boss deck must ride upward cleanly (hero_y={hero_y}, expected >= {})",
        start_hero_y + climbed - 2.0
    );
    // Attached SawBlades must move up with the boss too.
    let min_saw_y = world
        .query_filtered::<&Transform, With<SawBlade>>()
        .iter(world)
        .map(|t| t.translation.y)
        .fold(f32::INFINITY, f32::min);
    assert!(
        min_saw_y >= boss_y + 158.0,
        "attached top SawBlades must climb with RailBoss (min_saw_y={min_saw_y}, boss_y={boss_y})"
    );
}

#[test]
fn rail_boss_rocket_batteries_fire_and_break_into_chain_collapsible_rubble() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_kz_boss"));
    // Place hero right of the Right Lower Rocket Battery `(47*16 + 88, 21*16 + 8)` so it spots hero & fires.
    let boss_pos = Vec2::new(47.0 * TILE, 21.0 * TILE);
    let hero_feet = boss_pos + Vec2::new(165.0, 8.0);
    let mut app = rail_boss_app(level, hero_feet);
    // Lock boss mover off for stationary weapons test.
    app.world_mut()
        .query::<&mut RailBoss>()
        .single_mut(app.world_mut())
        .unwrap()
        .mover_enabled = false;

    // Wait for reveal (8 * 0.045 s) + think (0.5 s) + fire barrage.
    let mut saw_rocket = false;
    for _ in 0..140 {
        app.update();
        if app
            .world_mut()
            .query::<&EnemyRocket>()
            .iter(app.world())
            .count()
            > 0
        {
            saw_rocket = true;
            break;
        }
    }
    assert!(
        saw_rocket,
        "outer BossBlockRocketBattery must reveal and launch seeking EnemyRockets at visible hero"
    );

    // Destroy the Right Lower Rocket Battery (`40 HP` at `boss_pos + (88, 8)`) with bullets.
    let bat_pos = boss_pos + Vec2::new(88.0, 8.0);
    for _ in 0..4 {
        spawn_bullet(
            app.world_mut(),
            bat_pos + Vec2::new(26.0, 0.0),
            Vec2::new(-400.0, 0.0),
            12,
        );
        step(&mut app, 0.1);
    }
    {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(
            boss.intact_battery_count(),
            5,
            "Right Lower Rocket Battery must be destroyed after 48 damage (>40 HP)"
        );
        assert_eq!(
            boss.broken_battery_block_count(),
            4,
            "destroying a rocket battery must activate its 4 BrokenState rubble blocks"
        );
    }

    // Shoot one of the 4 BrokenState blocks (`5 HP`) -> chains to collapse all 4!
    spawn_bullet(
        app.world_mut(),
        bat_pos + Vec2::new(18.0, 8.0),
        Vec2::new(-400.0, 0.0),
        8,
    );
    step(&mut app, 1.0);
    let boss = app
        .world_mut()
        .query::<&RailBoss>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        boss.broken_battery_block_count(),
        0,
        "breaking one BrokenState block must chain-collapse all 4 blocks"
    );
}

#[test]
fn rail_boss_dual_buttons_unsheath_hidden_batteries_and_sheathed_blocks() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_kz_boss"));
    let mut app = rail_boss_app(level, Vec2::new(5.0 * TILE, 15.0 * TILE));
    app.world_mut()
        .query::<&mut RailBoss>()
        .single_mut(app.world_mut())
        .unwrap()
        .mover_enabled = false;
    step(&mut app, 0.05);

    let (left_btn, right_btn) = {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(boss.unsheathed_block_count(), 0);
        assert_eq!(boss.hidden_batteries_unsheathed(), 0);
        (boss.left_button_world(), boss.right_button_world())
    };

    // Destroy ONLY the left button (`12 HP` at `(-64, 48)` / `(-64, 64)`).
    app.world_mut().write_message(Explosion {
        pos: left_btn,
        radius: 36.0,
        damage: 25,
        ..default()
    });
    step(&mut app, 1.0);
    {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(
            boss.hidden_batteries_unsheathed(),
            0,
            "destroying only 1 button must NOT unsheath hidden batteries (req=2)"
        );
        assert_eq!(
            boss.unsheathed_block_count(),
            0,
            "destroying only 1 button must NOT unsheath sheathed panels (req=2)"
        );
    }

    // Now destroy the right button as well -> satisfies req=2!
    app.world_mut().write_message(Explosion {
        pos: right_btn,
        radius: 36.0,
        damage: 25,
        ..default()
    });
    // Hidden batteries unsheath after 0.3 s + 8*0.045 s (~0.7 s); sheathed blocks after 3.8 s + 0.36 s (~4.3 s).
    step(&mut app, 1.2);
    {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(
            boss.hidden_batteries_unsheathed(),
            2,
            "both hidden Rocket Batteries must unsheath once both buttons are destroyed"
        );
    }
    step(&mut app, 3.6);
    {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(
            boss.unsheathed_block_count(),
            8,
            "all 8 BossBlockPieceSheathed panels must unsheath after ~3.8 s + 8 frames"
        );
    }
}

#[test]
fn rail_boss_weak_spot_destruction_triggers_victory_and_stops_mover() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_kz_boss"));
    let mut app = rail_boss_app(level, Vec2::new(5.0 * TILE, 15.0 * TILE));
    step(&mut app, 0.05);

    // Show HealthBar via LevelCue(SHOW_BAR) to verify health_bar.rs integration.
    app.world_mut().write_message(LevelCue {
        kind: SHOW_BAR,
        arg: 0,
    });
    step(&mut app, 0.1);
    assert_eq!(
        app.world_mut()
            .query::<&HealthBar>()
            .iter(app.world())
            .count(),
        1,
        "HealthBar must bind to RailBoss when SHOW_BAR is emitted"
    );

    let core = app
        .world_mut()
        .query::<&RailBoss>()
        .single(app.world())
        .unwrap()
        .weak_spot_world();

    // Melee StrikeBox inside core chamber deals 4 damage -> core still alive (6 HP).
    let strike_e = app
        .world_mut()
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: 0.05,
                anim_time: 0.0,
                def: bro_defs::ProjectileDef {
                    damage: 4,
                    ..bro_defs::BROS[0].projectile
                },
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            StrikeBox {
                hero: default(),
                half: Vec2::new(14.0, 14.0),
                force: Vec2::ZERO,
                tag: "knife",
            },
            Sprite::default(),
            Transform::from_xyz(core.x, core.y, 0.0),
        ))
        .id();
    app.update();
    if let Ok(e) = app.world_mut().get_entity_mut(strike_e) {
        e.despawn();
    }
    {
        let world = app.world_mut();
        let boss = world.query::<&RailBoss>().single(world).unwrap();
        assert_eq!(boss.weak_hp, WEAK_SPOT_MAX_HP - 4);
        assert!(!boss.weak_dead);
        assert!(!world.resource::<ExtractionState>().is_over());
    }

    // Finish core with explosion -> stops mover, triggers victory, spawns chain explosions.
    app.world_mut().write_message(Explosion {
        pos: core,
        radius: 28.0,
        damage: 10,
        ..default()
    });
    step(&mut app, 0.5);

    let world = app.world_mut();
    let boss = world.query::<&RailBoss>().single(world).unwrap();
    assert!(boss.weak_dead, "Weak Spot must die when HP reaches 0");
    assert!(
        !boss.mover_enabled,
        "BossBlocksMover must stop on core death"
    );
    assert_eq!(boss.health_percentage(), 0.0);
    assert!(
        boss.victory_triggered && world.resource::<ExtractionState>().is_over(),
        "destroying BossWeakSpot must immediately trigger mission victory"
    );
}

#[test]
fn kazakhstan_boss_triggers_switch_to_swiss_army_pulse_cutscene_102_and_forest_boss_music() {
    let root = local_assets_dir();
    if !root.join("levels/level_kz_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_kz_boss"));
    // Start inside `OMinous` trigger ([2, 3]..[11, 24]).
    let mut app = rail_boss_app(level, Vec2::new(6.0 * TILE, 14.0 * TILE));
    step(&mut app, 0.1);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SwissArmyPulse,
        "OMinous trigger must start SwissArmyPulse"
    );

    // Move hero into `Camera` trigger ([23, 8]..[65, 21]).
    {
        let world = app.world_mut();
        let mut pq = world.query_filtered::<&mut Transform, With<Player>>();
        let mut ptf = pq.single_mut(world).unwrap();
        ptf.translation.x = 30.0 * TILE;
        ptf.translation.y = 14.0 * TILE + SPRITE_OFFSET_Y;
    }
    step(&mut app, 2.65);

    assert_eq!(
        app.world().resource::<CutsceneQueue>().0,
        Some(102),
        "Camera trigger at 2.5 s must queue CutsceneName.Elevator (102)"
    );
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::ForestBoss,
        "Camera trigger at 2.54 s must switch to MusicTrack::ForestBoss (BossMusicType.Forest = 4)"
    );
}
