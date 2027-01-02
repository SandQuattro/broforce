//! Headless e2e tests for New Guinea Mission 4 (`LevelBossTest` ->
//! `level_ng_boss`) and its boss `Boss/Boss_Tank` (GR666 / Swiss Army Tank).

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{bro_defs, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::blows::DoodadBlow;
use crate::boss_cutscene;
use crate::boss_strikes::strike_bulks;
use crate::bosses::{
    BossAirstrikeRocket, BossTankBoss, BossTankPart, BossTankPartKind, BossTankPattern,
    CENTER_MAX_HP, InteractiveSprites, LEFT_SIDE_MAX_HP, RIGHT_SIDE_MAX_HP, spawn_boss_tank,
    update_boss_airstrike_rockets, update_boss_tank,
};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, Mook};
use crate::enemies::EnemyRocket;
use crate::extraction::{ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::health_bar::{HealthBar, update_health_bar};
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
    StrikeBox, update_bullets,
};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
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

fn boss_app(level: LevelData, hero_feet: Vec2) -> App {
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

    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_triggers,
            strike_bulks(),
            update_bullets,
            update_boss_tank,
            update_boss_airstrike_rockets,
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

fn flat_arena_level() -> LevelData {
    let width = 80;
    let height = 40;
    let mut cells = vec![vec![0u8; width]; height];
    for row in cells.iter_mut().take(10) {
        row.fill(1);
    }
    LevelData {
        width,
        height,
        spawn_tile: (10, 11),
        meta: crate::level::LevelMeta {
            theme: 2,
            music: 9,
            weather: 1,
            ambience: 5,
            ..default()
        },
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: cells,
        raw_back: vec![vec![0; width]; height],
        doodads: vec![],
        triggers: vec![],
        start: None,
        first_col: 0,
    }
}

#[test]
fn level_ng_boss_loads_metadata_doodads_and_triggers() {
    let root = local_assets_dir();
    if !root.join("levels/level_ng_boss.full").exists() {
        return;
    }
    let idx = mission_index("level_ng_boss");
    assert_eq!(CAMPAIGN_MISSIONS[idx].stage, 3);
    let level = load_mission_level(&root, idx);

    assert_eq!((level.width, level.height), (190, 90));
    assert_eq!(level.biome_theme(), BiomeTheme::BurningJungle);
    assert_eq!(level.meta.theme, 2);
    assert_eq!(level.meta.music, 9);
    assert_eq!(level.meta.weather, 1);
    assert_eq!(level.meta.ambience, 5);
    assert!(level.meta.ammo_crates);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.ambience, Some(Ambience::BurningJungle));

    // Verify Boss Spawn, Cutscene 111, Ominous (17, 6), Boss Music (3, 0), and 6 OnScreen ambushes.
    assert_eq!(level.triggers.len(), 10);
    let has_boss_spawn = level.triggers.iter().any(|t| {
        t.kind == TriggerKind::Area
            && t.bottom_left == (12, 0)
            && t.upper_right == (16, 33)
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::SpawnBossTank {
                        col: 29,
                        row: 28,
                        ..
                    }
                )
            })
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::LevelEvent {
                        action_type: 10,
                        ..
                    }
                )
            })
    });
    assert!(
        has_boss_spawn,
        "Boss Spawn trigger with SpawnBossTank(29,28) and ShowHealthBar(10) missing"
    );

    let has_cutscene_111 = level.triggers.iter().any(|t| {
        t.only_once
            && t.actions.iter().any(|a| {
                matches!(
                    a,
                    TriggerActionDef::LevelEvent {
                        action_type: 2,
                        cutscene: 111,
                        ..
                    }
                )
            })
    });
    assert!(has_cutscene_111, "Cutscene 111 (SwissArmy) trigger missing");
    assert!(
        boss_cutscene::by_id(111).is_some(),
        "Cutscene 111 (Intro_Boss_SwissArmy) must be extracted"
    );

    let on_screen_count = level
        .triggers
        .iter()
        .filter(|t| t.kind == TriggerKind::OnScreen)
        .count();
    assert_eq!(on_screen_count, 6);

    let has_truck_ambush = level.triggers.iter().any(|t| {
        t.actions
            .iter()
            .any(|a| matches!(a, TriggerActionDef::SpawnMooks { truck: true, .. }))
    });
    assert!(
        has_truck_ambush,
        "Suic 7 OS truck ambush should be extracted"
    );

    // Doodad audit: Cage, CheckPoint, Door, Vehicle, Mook, Crate, OutdoorDoodad, IndoorDoodad, Cloud.
    for dtype in [1u16, 3, 5, 7, 11, 12, 18, 26, 46] {
        assert!(
            level.doodads.iter().any(|d| d.dtype == dtype),
            "expected doodad type {dtype} in level_ng_boss"
        );
    }
}

#[test]
fn boss_spawn_trigger_spawns_gr666_cutscene_and_health_bar() {
    let root = local_assets_dir();
    if !root.join("levels/level_ng_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_ng_boss"));
    // Place hero inside the Boss Spawn / Cutscene trigger zone [12..16, 0..33].
    let hero_feet = Vec2::new(14.0 * TILE, 18.0 * TILE);
    let mut app = boss_app(level, hero_feet);

    // Frame 1: Boss Spawn fires immediately, spawning BossTankBoss at (29, 28) in ComingDown.
    step(&mut app, 0.05);
    {
        let world = app.world_mut();
        let mut q = world.query::<&BossTankBoss>();
        let boss = q.single(world).expect("BossTankBoss should spawn");
        assert_eq!(boss.pattern, BossTankPattern::ComingDown);
        assert!((boss.pos.x - 29.0 * TILE).abs() < 1.0);
        assert_eq!(boss.health_percentage(), 1.0);

        let mut parts = world.query::<&BossTankPart>();
        assert_eq!(parts.iter(world).count(), 7);
    }

    // At t = 4.0 s: Cutscene 111 (`SwissArmy`) is queued.
    step(&mut app, 4.1);
    assert_eq!(app.world().resource::<CutsceneQueue>().0, Some(111));
    app.world_mut().resource_mut::<CutsceneQueue>().0 = None;

    // At t = 6.0 s: `ShowHealthBar` (`LevelEvent 10`) spawns the top-screen HealthBar.
    step(&mut app, 2.2);
    let world = app.world_mut();
    assert_eq!(world.query::<&HealthBar>().iter(world).count(), 1);
    let boss = world.query::<&BossTankBoss>().single(world).unwrap();
    assert_eq!(
        boss.pattern,
        BossTankPattern::Standing,
        "BossTank should have descended and landed"
    );
}

#[test]
fn boss_tank_weapons_damage_phase2_and_victory_sequence() {
    let level = flat_arena_level();
    // Arena floor is rows 0..10 (top of row 9 = 9*16 + 8 = 152). Put floor higher so Y >= 160 (MIN_Y_VALUE).
    let mut level = level;
    for row in level.raw_terrain.iter_mut().take(12) {
        row.fill(1);
    }
    let hero_feet = Vec2::new(15.0 * TILE, 12.0 * TILE);
    let mut app = boss_app(level, hero_feet);

    // Spawn BossTank high above floor at col 28, row 20 (320 px vs floor top 184 px -> ComingDown).
    {
        let grid = app.world().resource::<TerrainGrid>().clone();
        let sprites = app.world().resource::<InteractiveSprites>().clone();
        spawn_boss_tank(
            &mut app.world_mut().commands(),
            Some(&sprites),
            &grid,
            28,
            20,
        );
        app.world_mut().flush();
    }

    // 1. Descends from ComingDown -> crushes top dirt row on impact -> settles on Standing.
    step(&mut app, 4.5);
    {
        let world = app.world_mut();
        let boss = world.query::<&BossTankBoss>().single(world).unwrap();
        assert_eq!(boss.pattern, BossTankPattern::Standing);
        assert!(boss.settled);
        // Row 11 (top at 184 px) is dirt and gets crushed on impact, settling onto row 10 (~168 px).
        assert!(
            (164.0..=186.0).contains(&boss.pos.y),
            "unexpected landed y={}",
            boss.pos.y
        );
        let grid = world.resource::<TerrainGrid>();
        assert!(
            !grid.is_solid(28, 11),
            "CrushGround on landing should crush dirt row 11"
        );
    }

    // 2. Fires seeking rockets in Standing state 1.
    step(&mut app, 3.5);
    let seeking_count = {
        let world = app.world_mut();
        world
            .query::<&EnemyRocket>()
            .iter(world)
            .filter(|r| r.seek.is_some())
            .count()
    };
    assert!(
        seeking_count >= 1,
        "BossTank should fire seeking rockets while standing"
    );

    // 3. Test bullet, melee StrikeBox, and explosion damage + center immortality while sides exist.
    let boss_pos = {
        let world = app.world_mut();
        world.query::<&BossTankBoss>().single(world).unwrap().pos
    };

    // Bullet aimed at center while sides are alive: center stays immortal (140 HP).
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(200.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def: bro_defs::BROS[0].projectile,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_translation((boss_pos + Vec2::new(0.0, 50.0)).extend(0.0)),
    ));
    // Melee StrikeBox hitting left side (-41, 58).
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::ZERO,
            life: 0.05,
            anim_time: 0.0,
            def: bro_defs::ProjectileDef {
                damage: 25,
                ..bro_defs::BROS[0].projectile
            },
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        StrikeBox {
            hero: default(),
            half: Vec2::new(16.0, 16.0),
            force: Vec2::ZERO,
            tag: "knife",
        },
        Sprite::default(),
        Transform::from_translation((boss_pos + Vec2::new(-41.0, 58.0)).extend(0.0)),
    ));
    // Explosion hitting right side (+41, 58).
    app.world_mut().write_message(Explosion {
        pos: boss_pos + Vec2::new(41.0, 58.0),
        radius: 28.0,
        damage: 30,
        ..default()
    });
    step(&mut app, 0.05);

    {
        let world = app.world_mut();
        let boss = world.query::<&BossTankBoss>().single(world).unwrap();
        assert_eq!(
            boss.center_hp, CENTER_MAX_HP,
            "center must remain immortal while sides are attached"
        );
        assert!(
            boss.left_hp < LEFT_SIDE_MAX_HP,
            "melee StrikeBox must damage left side (hp={})",
            boss.left_hp
        );
        assert!(
            boss.right_hp < RIGHT_SIDE_MAX_HP,
            "explosion must damage right side (hp={})",
            boss.right_hp
        );
        assert!(boss.health_percentage() < 1.0);
    }

    // 4. Advance into upward airstrike launch (state 5) and verify upward rocket -> falling bombardment shell.
    {
        let world = app.world_mut();
        let mut q = world.query::<&mut BossTankBoss>();
        let mut boss = q.single_mut(world).unwrap();
        boss.pattern = BossTankPattern::Standing;
        boss.think_state = 4;
        boss.think_counter = 0.01;
        boss.rocket_fire_counter = 0.0;
    }
    step(&mut app, 0.4);
    let airstrikes = {
        let world = app.world_mut();
        world.query::<&BossAirstrikeRocket>().iter(world).count()
    };
    assert!(
        airstrikes >= 1,
        "BossTank state 5 must launch upward BossAirstrikeRocket"
    );
    // Let airstrike rocket expire (0.8 s) and spawn falling shell.
    step(&mut app, 0.9);
    let shells = {
        let world = app.world_mut();
        world
            .query::<&EnemyRocket>()
            .iter(world)
            .filter(|r| r.is_shell && r.vel.y < -200.0)
            .count()
    };
    assert!(
        shells >= 1,
        "Expired BossAirstrikeRocket must spawn downward bombardment shell"
    );

    // 5. Destroy both sides -> triggers DropSides -> Phase 2 (Flying, center mortal, sides hidden).
    {
        let world = app.world_mut();
        let mut q = world.query::<&mut BossTankBoss>();
        let mut boss = q.single_mut(world).unwrap();
        boss.left_hp = 0;
        boss.right_hp = 0;
        boss.pattern = BossTankPattern::Standing;
        boss.think_state = -1;
        boss.think_counter = 0.01;
    }
    step(&mut app, 0.4);
    {
        let world = app.world_mut();
        let boss = world.query::<&BossTankBoss>().single(world).unwrap();
        assert!(!boss.has_sides, "both sides at 0 HP must drop sides");
        assert!(
            !boss.center_immortal,
            "center must become mortal in Phase 2"
        );
        assert_eq!(boss.pattern, BossTankPattern::Flying);
        assert!(
            boss.no_sides_y_offset <= -15.9,
            "center core must drop to -16 px offset (got {})",
            boss.no_sides_y_offset
        );
        let mut pq = world.query::<(&BossTankPart, &Visibility)>();
        let hidden_sides = pq
            .iter(world)
            .filter(|(p, v)| {
                matches!(
                    p.kind,
                    BossTankPartKind::LeftSide
                        | BossTankPartKind::RightSide
                        | BossTankPartKind::TreadLeft
                        | BossTankPartKind::TreadRight
                ) && **v == Visibility::Hidden
            })
            .count();
        assert_eq!(hidden_sides, 4);
    }

    // 6. Destroy center via Explosion -> Dying -> 7 s explosion chain + 2 s pan -> Mission Victory!
    let center_pos = {
        let world = app.world_mut();
        let boss = world.query::<&BossTankBoss>().single(world).unwrap();
        boss.pos + Vec2::new(0.0, 50.0 + boss.no_sides_y_offset)
    };
    app.world_mut().write_message(Explosion {
        pos: center_pos,
        radius: 60.0,
        damage: 200,
        ..default()
    });
    step(&mut app, 0.1);
    {
        let world = app.world_mut();
        let boss = world.query::<&BossTankBoss>().single(world).unwrap();
        assert_eq!(boss.center_hp, 0);
        assert_eq!(boss.pattern, BossTankPattern::Dying);
        assert_eq!(boss.health_percentage(), 0.0);
        let hero_life = world.query::<&PlayerLife>().single(world).unwrap();
        assert!(
            hero_life.invuln > 20.0,
            "hero must be invulnerable during boss death sequence"
        );
    }

    // Step through 7.0 s dying explosion chain + 2.0 s upward camera pan -> mission victory!
    step(&mut app, 9.5);
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "killing GR666 center core must complete the mission"
    );
    let world = app.world_mut();
    assert!(
        world.query::<&Mook>().iter(world).count() >= 1,
        "Dying BossTank should eject mooks"
    );
}

#[test]
fn ominous_to_boss_music_transitions_on_level_ng_boss() {
    let root = local_assets_dir();
    if !root.join("levels/level_ng_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_ng_boss"));
    // Start hero inside Ominous trigger [1..13, 7..30], outside Boss Music [12..16, 1..35].
    let mut app = boss_app(level, Vec2::new(6.0 * TILE, 18.0 * TILE));

    // Starts silent (`music == 9`).
    step(&mut app, 0.2);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Silent
    );

    // At t = 1.2 s: `Ominous` (`LevelEvent(17, 6)`) switches to `MusicTrack::SwissArmyPulse`.
    step(&mut app, 1.3);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SwissArmyPulse
    );

    // Move hero into `Boss Music` trigger [12..16, 1..35] -> at +4.04 s switches to `MusicTrack::Boss`.
    {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&mut Transform, With<Player>>();
        q.single_mut(world).unwrap().translation.x = 14.0 * TILE;
    }
    step(&mut app, 4.3);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Boss
    );
}
