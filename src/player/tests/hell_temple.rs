//! Headless e2e verification of Hell Mission 5 (`Temple` -> `level_hell_temple`,
//! `WM_Hell[4]`, `229×38`, `theme=4`, `weather=6`, `ambience=1`, `spawn_mode=0`):
//! - `HellCrushingWall` (`DoodadType.Trap = 21`, `var = 6`) x20: direction discovery,
//!   line-of-sight trigger, neighbor cascade, crushing units, stop/reset/return, destruction
//! - `Blood Altar` (`DoodadType.Switch = 24`, `var = 1`) x1: blood splatter intake,
//!   skull ritual progress, base animation, `TriggerKind::Altar` firing `WarlockPortal`s
//! - `Hell Chandelier 1` (`DoodadType.Boulder = 63`, `var = 4`) x3: 3×1 `WideCrate`
//!   suspended on `ChainAnchor` until snapped, then drops & crushes below
//! - `Brazier` (`DoodadType.HangingDoodads = 29`, `var = 1`) x4 & `HangingCorpseCage`
//!   (`var = 2, 3`) x2: chain drop & `40 px` fire blast burning units & terrain
//! - `Success` Area `[225, 15]..[227, 20]` -> `LevelEvent(0)` (`LevelEndSuccess`) +
//!   33 `Explosion`s & Hell campaign progression order.

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::blows::DoodadBlow;
use crate::corpse_cages::{CorpseCage, strike_cages, update_cages};
use crate::doodads::{
    DoodadSprites, Mook, MookKind, spawn_doodads, spawn_mook_entity, update_falling_blocks,
};
use crate::extraction::{ExtractionState, update_extraction};
use crate::hell_temple::{
    ALTAR_BLOOD_REQUIRED, AltarBloodAnim, BloodAltar, Brazier, ChandelierChain, CrushDir,
    CrushingWall, update_blood_altars, update_braziers, update_chandelier_chains,
    update_crushing_walls,
};
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, TriggerKind,
    load_mission_level,
};
use crate::maggots::Maggot;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::terrain::{
    HELL_CHANDELIER, TerrainDirty, TerrainGrid, TerrainHealth, update_block_collapse,
};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::warlock::{Portal, run_portals};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn temple_app() -> Option<App> {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_temple.full").exists() {
        return None;
    }
    let level = load_mission_level(&root, mission_index("level_hell_temple"));
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.init_resource::<Assets<Image>>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(CameraShake::default());
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<crate::flow::MissionFail>();
    app.insert_resource(TriggerRuntime::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();
    let (sprites, terrain_art) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        (
            DoodadSprites::load(&root, &mut images),
            L1TerrainSprites::load(&root, &mut images),
        )
    };
    app.insert_resource(sprites);
    app.insert_resource(terrain_art);
    app.insert_resource(hp);
    app.insert_resource(grid);
    app.insert_resource(level);
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(320.0, 200.0, 0.0),
        Projection::Orthographic(OrthographicProjection::default_2d()),
    ));
    let spawn_pos = {
        let lvl = app.world().resource::<LevelData>();
        lvl.start_location()
    };
    app.world_mut().spawn((
        Sprite::default(),
        Transform::from_xyz(spawn_pos.x, spawn_pos.y + SPRITE_OFFSET_Y, Z_PLAYER),
        Visibility::Inherited,
        PlayerIntro { pending: false },
        PlayerLife::default(),
        Player {
            spawn: spawn_pos,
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
    ));
    app.world_mut()
        .resource_scope(|world, level: Mut<LevelData>| {
            world.resource_scope(|world, grid: Mut<TerrainGrid>| {
                world.resource_scope(|world, sprites: Mut<DoodadSprites>| {
                    world.resource_scope(|world, terrain_art: Mut<L1TerrainSprites>| {
                        let mut commands = world.commands();
                        spawn_doodads(&mut commands, &sprites, &terrain_art, &grid, &level);
                    });
                });
            });
        });
    app.world_mut().flush();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
            },
            update_crushing_walls,
            update_blood_altars,
            update_braziers,
            update_chandelier_chains,
            strike_cages,
            update_cages,
            update_block_collapse,
            update_falling_blocks,
            update_triggers,
            run_portals,
            update_extraction,
        )
            .chain(),
    );
    Some(app)
}

fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn move_hero(app: &mut App, feet: Vec2) {
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, With<Player>>();
    for mut tf in q.iter_mut(app.world_mut()) {
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + SPRITE_OFFSET_Y;
    }
}

#[test]
fn hell_temple_loads_all_doodads_triggers_and_hell_progression() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_temple.full").exists() {
        return;
    }
    let idx = mission_index("level_hell_temple");
    let mission = &CAMPAIGN_MISSIONS[idx];
    assert_eq!(mission.territory, Territory::America);
    assert_eq!(mission.stage, 4);

    // Hell progression order on Territory::America.
    let hell_stages: Vec<(&str, u8)> = {
        let mut v: Vec<_> = CAMPAIGN_MISSIONS
            .iter()
            .filter(|m| m.territory == Territory::America)
            .map(|m| (m.id, m.stage))
            .collect();
        v.sort_by_key(|&(_, s)| s);
        v
    };
    let pos_hell1 = hell_stages
        .iter()
        .position(|&(id, _)| id == "level_hell1")
        .unwrap();
    let pos_temple = hell_stages
        .iter()
        .position(|&(id, _)| id == "level_hell_temple")
        .unwrap();
    let pos_portal = hell_stages
        .iter()
        .position(|&(id, _)| id == "level_hell_portal")
        .unwrap();
    assert!(
        pos_hell1 < pos_temple && pos_temple < pos_portal,
        "Temple (stage 4) must sit between Gates of Hell (stage 2) and Hell Portal (stage 7): {hell_stages:?}"
    );

    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (229, 38));
    assert_eq!(level.biome_theme(), BiomeTheme::Hell);
    assert_eq!(level.meta.weather, 6);
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.spawn_mode, 0);

    let count_doodad = |dtype: u16, var: Option<i32>| {
        level
            .doodads
            .iter()
            .filter(|d| d.dtype == dtype && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count_doodad(21, Some(6)), 20, "20 HellCrushingWalls");
    assert_eq!(count_doodad(24, Some(1)), 1, "1 Blood Altar");
    assert_eq!(count_doodad(63, Some(4)), 3, "3 Hell Chandeliers");
    assert_eq!(count_doodad(29, Some(1)), 4, "4 Braziers");
    assert_eq!(count_doodad(29, Some(2)), 1, "1 HangingCorpseCage var 2");
    assert_eq!(count_doodad(29, Some(3)), 1, "1 HangingCorpseCage var 3");
    assert_eq!(count_doodad(5, Some(12)), 11, "11 SkinnedMooks");
    assert_eq!(count_doodad(12, Some(4)), 1, "1 Hell indoor Maggot");
    assert_eq!(count_doodad(79, None), 25, "25 CaveFog doodads");

    // 2 triggers: Area 'Success' ([225,15]..[227,20]) and Altar at (136, 10).
    assert_eq!(level.triggers.len(), 2);
    let success = &level.triggers[0];
    assert_eq!(success.kind, TriggerKind::Area);
    assert_eq!(
        (success.bottom_left, success.upper_right),
        ((225, 15), (227, 20))
    );
    assert_eq!(
        success
            .actions
            .iter()
            .filter(|a| matches!(a, TriggerActionDef::Explosion { .. }))
            .count(),
        33
    );
    assert!(
        success
            .actions
            .iter()
            .any(|a| matches!(a, TriggerActionDef::LevelEvent { action_type: 0, .. }))
    );
    let altar_tr = &level.triggers[1];
    assert_eq!(altar_tr.kind, TriggerKind::Altar((136, 10)));
    assert!(altar_tr.actions.iter().any(|a| matches!(
        a,
        TriggerActionDef::SpawnMooks {
            col: 137,
            row: 12,
            suicide_mooks: 8,
            undead: true,
            ..
        }
    )));

    // Verify all entities spawn cleanly in the real ECS world.
    let mut app = temple_app().unwrap();
    step(&mut app, 2);
    assert_eq!(
        app.world_mut()
            .query::<&CrushingWall>()
            .iter(app.world())
            .count(),
        20
    );
    assert_eq!(
        app.world_mut()
            .query::<&BloodAltar>()
            .iter(app.world())
            .count(),
        1
    );
    assert_eq!(
        app.world_mut()
            .query::<&Brazier>()
            .iter(app.world())
            .count(),
        4
    );
    assert_eq!(
        app.world_mut()
            .query::<&ChandelierChain>()
            .iter(app.world())
            .count(),
        3
    );
    assert_eq!(
        app.world_mut()
            .query::<&CorpseCage>()
            .iter(app.world())
            .count(),
        2
    );
    assert!(
        app.world_mut().query::<&Maggot>().iter(app.world()).count() >= 9,
        "HellDecoration maggots (3+5) + IndoorDoodad(4) maggot (1) must all spawn"
    );
}

#[test]
fn hell_temple_crushing_walls_detect_cascade_crush_return_and_break() {
    let Some(mut app) = temple_app() else {
        return;
    };
    step(&mut app, 2);

    // Verify auto-detected directions for all four orientations in Temple.
    let dirs: Vec<((i32, i32), Option<CrushDir>, f32)> = app
        .world_mut()
        .query::<&CrushingWall>()
        .iter(app.world())
        .map(|w| ((w.col, w.row), w.dir, w.original_crush_distance))
        .collect();
    let find = |c, r| {
        dirs.iter()
            .find(|&&(p, _, _)| p == (c, r))
            .copied()
            .unwrap()
    };
    assert_eq!(find(60, 26).1, Some(CrushDir::Down));
    assert_eq!(find(60, 22).1, Some(CrushDir::Up));
    assert_eq!(find(70, 15).1, Some(CrushDir::Right));
    assert_eq!(find(77, 15).1, Some(CrushDir::Left));
    assert_eq!(find(70, 15).2, 80.0, "5 open columns between 71 and 77");

    // Place hero inside the horizontal crusher pit between (70,15) and (77,15)
    // and spawn a mook next to the hero to verify crushing.
    move_hero(&mut app, Vec2::new(74.0 * TILE, 15.0 * TILE));
    let victim = {
        let sprites = app.world().resource::<DoodadSprites>().clone();
        let mut commands = app.world_mut().commands();
        spawn_mook_entity(
            &mut commands,
            &sprites,
            Vec2::new(74.0 * TILE, 15.0 * TILE),
            MookKind::Regular,
            false,
            false,
        )
    };
    app.world_mut().flush();

    // After 1 frame both opposing walls detect the hero and start their 0.4 s shake delay.
    step(&mut app, 2);
    let (w70_crushing, w77_crushing) = {
        let mut q = app.world_mut().query::<&CrushingWall>();
        let mut a = false;
        let mut b = false;
        for w in q.iter(app.world()) {
            if (w.col, w.row) == (70, 15) {
                a = w.crushing;
            }
            if (w.col, w.row) == (77, 15) {
                b = w.crushing;
            }
        }
        (a, b)
    };
    assert!(
        w70_crushing && w77_crushing,
        "both opposing walls must start crushing"
    );

    // Advance 2.0 s: walls close in at 40 px/s, meet in the middle, crush the mook, and slam shut.
    step(&mut app, 120);
    assert!(
        app.world().get::<Mook>(victim).is_none_or(|m| !m.alive),
        "mook caught between opposing CrushingWalls must be crushed"
    );

    // Move hero away, wait 3.5 s for reset_delay + return trip, verify walls flip and start returning.
    move_hero(&mut app, Vec2::new(10.0 * TILE, 10.0 * TILE));
    step(&mut app, 220);
    let states: Vec<_> = app
        .world_mut()
        .query::<&CrushingWall>()
        .iter(app.world())
        .filter(|w| w.row == 15)
        .map(|w| {
            (
                w.col,
                w.pos.x,
                w.dir,
                w.crushing,
                w.returning,
                w.reset_delay,
                w.crush_distance,
            )
        })
        .collect();
    let any_returning_or_back = states
        .iter()
        .any(|&(_, x, _, _, ret, _, _)| ret || (x - 70.0 * TILE).abs() < 4.0);
    assert!(
        any_returning_or_back,
        "crushing wall must return after 3 s delay; row-15 states={states:?}"
    );

    // Test neighbor wakeup cascade on row 26: trigger (60,26), verify (62,26) wakes after 0.4 s.
    move_hero(&mut app, Vec2::new(60.5 * TILE, 24.0 * TILE));
    step(&mut app, 2);
    move_hero(&mut app, Vec2::new(10.0 * TILE, 10.0 * TILE));
    step(&mut app, 28);
    let w62_awake = app
        .world_mut()
        .query::<&CrushingWall>()
        .iter(app.world())
        .any(|w| w.col == 62 && w.row == 26 && w.crushing);
    assert!(
        w62_awake,
        "NotifyNearbyWalls must wake adjacent wall (62, 26)"
    );

    // Destroy wall at (158, 18) with a tight 30-damage blast and verify its 2x2 cells open up.
    assert!(app.world().resource::<TerrainGrid>().is_solid(158, 18));
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(158.0 * TILE + 8.0, 18.0 * TILE + 8.0),
        radius: 8.0,
        damage: 30,
        ..default()
    });
    step(&mut app, 2);
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(158, 18),
        "destroyed CrushingWall must clear its 2x2 cells from TerrainGrid"
    );
    assert_eq!(
        app.world_mut()
            .query::<&CrushingWall>()
            .iter(app.world())
            .count(),
        19
    );
}

#[test]
fn hell_temple_blood_altar_fills_animates_and_spawns_undead_portals() {
    let Some(mut app) = temple_app() else {
        return;
    };
    step(&mut app, 2);

    // Blood Altar at (136, 10) occupies 2x2 solid cells.
    {
        let grid = app.world().resource::<TerrainGrid>();
        for dx in 0..=1 {
            for dy in 0..=1 {
                assert!(
                    grid.is_solid(136 + dx, 10 + dy),
                    "altar cell ({},{})",
                    136 + dx,
                    10 + dy
                );
            }
        }
    }

    // Feed 30 blood splatters onto the altar via VfxEvent::StainBlock.
    for _ in 0..ALTAR_BLOOD_REQUIRED {
        app.world_mut().write_message(VfxEvent::StainBlock {
            cell: (136, 11),
            side: crate::stains::Side::Top,
            kind: MookKind::Regular,
            fully: false,
            drop: None,
        });
    }
    step(&mut app, 2);
    {
        let altar = app
            .world_mut()
            .query::<&BloodAltar>()
            .single(app.world())
            .unwrap();
        assert_eq!(altar.blood_amount, ALTAR_BLOOD_REQUIRED);
        assert!(
            !altar.triggered,
            "must wait for blood animations and base anim 0..27 first"
        );
        assert_eq!(altar.pending_anims.len(), ALTAR_BLOOD_REQUIRED as usize);
    }
    assert_eq!(
        app.world_mut()
            .query::<&AltarBloodAnim>()
            .iter(app.world())
            .count(),
        ALTAR_BLOOD_REQUIRED as usize
    );

    // Advance 1.8 s so the 32-frame (1.6 s) blood animations complete and head_frame reaches 13.
    step(&mut app, 110);
    {
        let altar = app
            .world_mut()
            .query::<&BloodAltar>()
            .single(app.world())
            .unwrap();
        assert!(altar.pending_anims.is_empty());
        assert!(
            altar.base_frame > 0,
            "ritual base animation must begin once blood anims finish"
        );
    }

    // Advance another 2.2 s so base_frame reaches 27, triggers the Altar entity trigger,
    // and WarlockPortalController spawns portals around (137, 12)!
    step(&mut app, 135);
    {
        let altar = app
            .world_mut()
            .query::<&BloodAltar>()
            .single(app.world())
            .unwrap();
        assert!(
            altar.triggered,
            "Blood Altar must trigger after base_frame reaches 27"
        );
        assert!(altar.base_frame >= 27);
    }
    assert!(
        app.world().resource::<TriggerRuntime>().fired[1],
        "Altar entity trigger at index 1 must fire"
    );
    let portals = app.world_mut().query::<&Portal>().iter(app.world()).count();
    assert!(
        portals >= 1,
        "Blood Altar SpawnMooks(undead=true, suicide=8) must spawn WarlockPortals (got {portals})"
    );
}

#[test]
fn hell_temple_chandeliers_and_braziers_hang_until_snapped_then_fall_and_burn() {
    let Some(mut app) = temple_app() else {
        return;
    };
    step(&mut app, 10);

    // All 3 Hell Chandeliers are 3x1 WideCrates suspended in chained_crates and still hanging.
    {
        let grid = app.world().resource::<TerrainGrid>();
        let chandeliers: Vec<_> = grid
            .crates
            .iter()
            .filter(|c| c.look == HELL_CHANDELIER)
            .collect();
        assert_eq!(
            chandeliers.len(),
            3,
            "3 Hell Chandeliers must stand in grid.crates"
        );
        for ch in chandeliers {
            assert_eq!(ch.width(), 3);
            assert!(grid.chained_crates.contains(&ch.doodad));
            for dx in 0..3 {
                assert!(grid.is_solid(ch.col as i32 + dx, ch.row as i32));
            }
        }
        // Brazier at (111, 21) is solid while hanging.
        assert!(grid.is_solid(111, 21));
    }

    // Spawn a mook beneath chandelier (119, 22) on the cathedral floor at row 16.
    let under_chand = {
        let sprites = app.world().resource::<DoodadSprites>().clone();
        let mut commands = app.world_mut().commands();
        spawn_mook_entity(
            &mut commands,
            &sprites,
            Vec2::new(120.0 * TILE, 15.5 * TILE),
            MookKind::Regular,
            false,
            false,
        )
    };
    // Spawn a mook beneath brazier (111, 21) on the floor at row 16.
    let under_brazier = {
        let sprites = app.world().resource::<DoodadSprites>().clone();
        let mut commands = app.world_mut().commands();
        spawn_mook_entity(
            &mut commands,
            &sprites,
            Vec2::new(111.0 * TILE, 15.5 * TILE),
            MookKind::Regular,
            false,
            false,
        )
    };
    app.world_mut().flush();

    // Blast the chain above chandelier (119, 22) at (120, 24) and above brazier (111, 21) at (111, 23).
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(120.0 * TILE, 24.0 * TILE),
        radius: 16.0,
        damage: 10,
        ..default()
    });
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(111.0 * TILE, 23.0 * TILE),
        radius: 16.0,
        damage: 10,
        ..default()
    });

    // Advance 2.0 s for chain cascade, 0.5 s shake, fall, crush, and impact.
    step(&mut app, 120);

    // Chandelier (119, 22) fell from row 22 and crushed the mook beneath it.
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(119, 22),
        "snapped chandelier must leave its starting row 22"
    );
    assert!(
        app.world()
            .get::<Mook>(under_chand)
            .is_none_or(|m| !m.alive),
        "falling Hell Chandelier must crush enemy underneath"
    );

    // Brazier (111, 21) fell, burst into fire, and killed the mook beneath it.
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(111, 21),
        "snapped brazier must leave cell (111, 21)"
    );
    assert!(
        app.world()
            .get::<Mook>(under_brazier)
            .is_none_or(|m| !m.alive),
        "falling/bursting Brazier must kill enemy beneath it"
    );
    assert_eq!(
        app.world_mut()
            .query::<&Brazier>()
            .iter(app.world())
            .filter(|b| b.is_whole())
            .count(),
        3,
        "burst brazier must transition to Gone leaving 3 whole braziers"
    );
}

#[test]
fn hell_temple_success_trigger_ends_mission_cleanly_with_explosions() {
    let Some(mut app) = temple_app() else {
        return;
    };
    step(&mut app, 2);
    assert!(!app.world().resource::<TriggerRuntime>().fired[0]);
    assert!(!app.world().resource::<ExtractionState>().is_over());

    // Enter Area 'Success' [225, 15]..[227, 20].
    move_hero(&mut app, Vec2::new(226.0 * TILE, 17.0 * TILE));
    step(&mut app, 25); // ~0.42 s (> 0.22 s delay on LevelEvent(0))

    assert!(
        app.world().resource::<TriggerRuntime>().fired[0],
        "Success Area trigger must fire"
    );
    assert!(
        app.world().resource::<ExtractionState>().is_over(),
        "LevelEvent(0) (LevelEndSuccess) must transition ExtractionState to Leaving/Won cleanly"
    );
}
