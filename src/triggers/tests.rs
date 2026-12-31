use std::time::Duration;

use bevy::prelude::*;

use super::runtime::needed_brotality;
use super::*;
use crate::bombardment::Bomb;
use crate::brotality::Brotality;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, MookKind};
use crate::enemies::EnemyRocket;
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CameraLeg, LevelData, LevelMeta, TriggerActionDef, TriggerDef, TriggerKind,
};
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::player::{Player, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, follow_camera};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::vehicles::trucks::MookTruck;
use crate::weather::{Ambience, Sky, Weather};

#[test]
fn area_trigger_collapses_blocks_with_delay() {
    let mut cells = vec![vec![0u8; 30]; 24];
    cells[18][22] = 4; // bridge block
    cells[18][19] = 1; // dirt block
    let level = LevelData {
        width: 30,
        height: 24,
        spawn_tile: (5, 19),
        meta: LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: cells.clone(),
        raw_back: vec![vec![0; 30]; 24],
        doodads: vec![],
        triggers: vec![TriggerDef {
            kind: TriggerKind::Area,
            bottom_left: (17, 16),
            upper_right: (22, 22),
            only_once: true,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![
                TriggerActionDef::Collapse {
                    delay: 0.0,
                    col: 22,
                    row: 18,
                },
                TriggerActionDef::Collapse {
                    delay: 0.2,
                    col: 19,
                    row: 18,
                },
            ],
        }],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(level);
    app.insert_resource(grid);
    app.insert_resource(hp);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(0.05)),
            update_triggers,
        )
            .chain(),
    );
    // Spawn player inside [17,16]..[22,22]
    app.world_mut().spawn((
        hero(),
        Transform::from_xyz(19.0 * TILE, 19.0 * TILE + SPRITE_OFFSET_Y, 0.0),
    ));

    app.update();
    assert_eq!(
        app.world().resource::<TerrainGrid>().cells[18][22],
        0,
        "immediate Collapse action destroys bridge cell (22, 18)"
    );
    assert!(app.world().resource::<TerrainDirty>().0);
    let dirt = |app: &App| app.world().resource::<TerrainGrid>().cells[18][19];
    assert_eq!(dirt(&app), 1, "the delayed action waits");
    for _ in 0..8 {
        app.update();
    }
    assert_eq!(dirt(&app), 0);
}

/// `Trigger.SingleConditionEvaluation`.
#[test]
fn a_trigger_sees_beyond_the_picture() {
    let fires = |corner: (i32, i32), far: (i32, i32)| {
        let mut app = trigger_app(vec![boss_camera(false)]);
        let mut level = app.world_mut().resource_mut::<LevelData>();
        let trigger = &mut level.triggers[0];
        trigger.kind = TriggerKind::OnScreen;
        (trigger.bottom_left, trigger.upper_right) = (corner, far);
        app.update();
        runtime(&app).fired[0]
    };
    // The picture: 141..595 by 329..599. The corners are those of the cells.
    let row = 29;
    assert!(fires((38, row), (50, row)), "600 < 595 + 16");
    assert!(!fires((39, row), (50, row)), "616 > 595 + 16");
    assert!(fires((0, row), (9, row)), "136 > 141 - 16");
    assert!(!fires((0, row), (8, row)), "120 < 141 - 16");
    assert!(fires((23, 39), (23, 50)), "616 < 599 + 32");
    assert!(!fires((23, 40), (23, 50)), "632 > 599 + 32");
    assert!(fires((23, 0), (23, 18)), "280 > 329 - 64");
    assert!(!fires((23, 0), (23, 17)), "264 < 329 - 64");
}

/// `character.collumn` and `character.row`.
#[test]
fn an_area_asks_for_the_cell_of_the_hero() {
    let fires = |feet: Vec2| {
        let mut app = trigger_app(vec![boss_camera(false)]);
        let mut level = app.world_mut().resource_mut::<LevelData>();
        let trigger = &mut level.triggers[0];
        trigger.kind = TriggerKind::Area;
        (trigger.bottom_left, trigger.upper_right) = ((20, 10), (21, 11));
        let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
        app.world_mut()
            .spawn((hero(), Transform::from_translation(at.extend(0.0))));
        app.update();
        runtime(&app).fired[0]
    };
    assert!(fires(Vec2::new(312.0, 144.0)));
    assert!(!fires(Vec2::new(311.9, 144.0)));
    assert!(fires(Vec2::new(343.9, 175.9)));
    assert!(!fires(Vec2::new(344.0, 175.9)));
    assert!(!fires(Vec2::new(320.0, 176.0)));
}

fn hero() -> Player {
    Player {
        spawn: Vec2::new(304.0, 288.0),
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        ducking: false,
        on_ladder: false,
        wall_dir: 0,
        action: crate::player::Action::Idle,
        frame: 0,
        frame_counter: 0.0,
        frame_rate: 0.1,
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
    }
}

/// Level with a single trigger that fires at once.
fn level_with(actions: Vec<TriggerActionDef>) -> LevelData {
    let cells = vec![vec![0u8; 100]; 60];
    LevelData {
        width: 100,
        height: 60,
        spawn_tile: (5, 19),
        meta: LevelMeta::default(),
        fg_lines: vec![],
        bg_lines: vec![],
        raw_terrain: cells.clone(),
        raw_back: cells,
        doodads: vec![],
        triggers: vec![TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once: true,
            needs_brotality: false,
            start_enabled: true,
            actions,
        }],
        ..default()
    }
}

const STEP: f64 = 0.025;

/// Headless app that advances by [`STEP`] per update.
fn trigger_app(actions: Vec<TriggerActionDef>) -> App {
    let level = level_with(actions);
    let grid = TerrainGrid::from_level(&level);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .insert_resource(TerrainHealth::from_grid(&grid))
        .insert_resource(level)
        .insert_resource(grid)
        .init_resource::<TerrainDirty>()
        .init_resource::<TriggerRuntime>()
        .init_resource::<CutsceneQueue>()
        .init_resource::<CutsceneState>()
        .init_resource::<PlayerInput>()
        .add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(STEP)),
                hold_players_still,
                walk_hero,
                update_triggers,
                follow_camera,
            )
                .chain(),
        );
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(368.0, 464.0, 0.0)));
    app
}

#[test]
fn an_event_changes_the_weather() {
    let mut app = trigger_app(vec![
        TriggerActionDef::Weather {
            delay: 0.1,
            weather: 6,
            rain: 2,
            ambience: 0,
        },
        TriggerActionDef::Bloom {
            delay: 0.1,
            intensity: 1.5,
            threshold: 1.0,
        },
    ]);
    app.insert_resource(Weather::new(BiomeTheme::Forest, &LevelMeta::default()));
    run(&mut app, 0.05);
    assert_eq!(app.world().resource::<Weather>().sky, Some(Sky::Day));
    run(&mut app, 0.1);
    let weather = app.world().resource::<Weather>();
    assert_eq!(weather.sky, Some(Sky::Overcast));
    assert_eq!(weather.ambience, Some(Ambience::HeavyRain));
    assert!(weather.glow.is_some());
}

fn run(app: &mut App, seconds: f32) {
    for _ in 0..(f64::from(seconds) / STEP).round() as u32 {
        app.update();
    }
}

/// `SpawnMooksAction` at column `col` over a floor whose top is at 360.
fn reinforcements(col: i32, truck: bool) -> App {
    let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
        delay: 0.0,
        col,
        row: 23,
        mooks: 0,
        suicide_mooks: 1,
        parachute: false,
        x_range: 0.0,
        y_range: 0.0,
        alert: !truck,
        truck,
        undead: false,
        boomer: false,
        satan: false,
    }]);
    app.init_resource::<DoodadSprites>();
    app.world_mut().resource_mut::<TerrainGrid>().cells[22].fill(2);
    app
}

/// The feet of those who come from the sky, `(mooks, bombers)`.
fn landing(mooks: u32, suicide_mooks: u32, x_range: f32, y_range: f32) -> [Vec<Vec2>; 2] {
    let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
        delay: 0.0,
        col: 30,
        row: 44,
        mooks,
        suicide_mooks,
        parachute: true,
        x_range,
        y_range,
        alert: false,
        truck: false,
        undead: false,
        boomer: false,
        satan: false,
    }]);
    app.init_resource::<DoodadSprites>();
    app.update();
    let world = app.world_mut();
    let mut all = world.query::<(&crate::doodads::MookExtra, &Transform)>();
    [MookKind::Regular, MookKind::Suicide].map(|kind| {
        let those = all.iter(world).filter(|(ex, _)| ex.kind == kind);
        let mut feet: Vec<_> = those
            .map(|(_, tf)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y))
            .collect();
        feet.sort_by(|a, b| a.x.total_cmp(&b.x));
        feet
    })
}

/// `SpawnMooksAction.Start`.
#[test]
fn reinforcements_land_side_by_side() {
    // `Map.GetBlocksX(30)` and `GetBlocksY(44)`.
    let corner = Vec2::new(472.0, 696.0);
    let [mooks, bombers] = landing(4, 2, 80.0, 0.0);
    // `80 / 3` is 26 there.
    let across = |shifts: &[f32]| -> Vec<Vec2> {
        let place = |&x: &f32| corner + Vec2::new(x, 0.0);
        shifts.iter().map(place).collect()
    };
    assert_eq!(mooks, across(&[-40.0, -14.0, 12.0, 38.0]));
    assert_eq!(bombers, across(&[-40.0, 40.0]));

    // The heights and the place of a single one are random.
    let [mooks, bombers] = landing(3, 1, 48.0, 32.0);
    assert!(mooks.iter().all(|at| (at.y - corner.y).abs() <= 16.0));
    assert!(mooks.iter().any(|at| at.y != mooks[0].y));
    assert_eq!(bombers.len(), 1);
    assert!((bombers[0].x - corner.x).abs() <= 24.0);
}

/// `Trigger.PassesBrotalityCheck`.
#[test]
fn reinforcements_come_only_to_a_brutal_hero() {
    let mooks = |suicide_mooks, parachute, alert, truck| TriggerActionDef::SpawnMooks {
        delay: 0.0,
        col: 30,
        row: 34,
        mooks: 1,
        suicide_mooks,
        parachute,
        x_range: 0.0,
        y_range: 0.0,
        alert,
        truck,
        undead: false,
        boomer: false,
        satan: false,
    };
    let levels = [
        (mooks(0, false, false, false), 1),
        (mooks(2, true, true, false), 1),
        (mooks(2, false, false, false), 2),
        (mooks(0, false, true, false), 2),
        (mooks(0, true, false, true), 2),
        (boss_camera(false), 0),
    ];
    for (action, level) in levels {
        assert_eq!(needed_brotality(&action), level, "{action:?}");
    }

    // Too early is too late: the second chance never comes.
    let mut app = trigger_app(vec![mooks(0, true, false, false), boss_camera(false)]);
    app.init_resource::<DoodadSprites>()
        .init_resource::<Brotality>();
    app.world_mut().resource_mut::<LevelData>().triggers[0].needs_brotality = true;
    run(&mut app, 0.1);
    assert_eq!(runtime(&app).cameras.len(), 1, "the other actions run");
    app.world_mut().resource_mut::<Brotality>().gain(13.0, 1.0);
    run(&mut app, 0.1);
    let count = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&crate::doodads::Mook>().iter(world).count()
    };
    assert_eq!(count(&mut app), 0);
    app.world_mut().resource_mut::<TriggerRuntime>().fired[0] = false;
    run(&mut app, 0.1);
    assert_eq!(count(&mut app), 1);
}

#[test]
fn the_first_levels_have_their_events() {
    let level = |id: &str| {
        let path = crate::assets::local_assets_dir().join(format!("levels/{id}.full"));
        crate::level::parse_level(&std::fs::read_to_string(path).unwrap()).unwrap()
    };
    let reinforced = ["level1", "level2b", "level2", "level3b"].map(|id| {
        let triggers = level(id).triggers;
        triggers.iter().filter(|t| t.needs_brotality).count()
    });
    assert_eq!(reinforced, [0, 2, 3, 7]);
}

/// `BombardmentRepeat`: again after 3 to 4.5 s, up to 5 blocks aside.
#[test]
fn shells_fall_again_and_again_while_the_place_is_seen() {
    let shells = |repeat, col, seconds: f32| {
        let mut app = trigger_app(vec![TriggerActionDef::Bombardment {
            delay: 0.0,
            col,
            row: 29,
            repeat,
            bomb: Bomb::Shell,
        }]);
        run(&mut app, seconds);
        let world = app.world_mut();
        let mut shells = world.query_filtered::<&Transform, With<EnemyRocket>>();
        let places = shells.iter(world).map(|tf| tf.translation.x - 300.0);
        places.collect::<Vec<_>>()
    };
    // Nothing moves them in this test.
    let there = corner((23, 29)).x;
    assert_eq!(shells(false, 23, 30.0), [there]);
    assert_eq!(shells(true, 23, 2.9), [there]);
    assert_eq!(shells(true, 23, 3.2).len(), 2);
    let all = shells(true, 23, 60.0);
    assert!((13..=20).contains(&all.len()), "{}", all.len());
    let asides: Vec<_> = all.iter().map(|x| (x - there) / TILE).collect();
    assert!(
        asides
            .iter()
            .all(|a| (-5.0..=5.0).contains(a) && a.fract() == 0.0)
    );
    assert!(asides.iter().any(|a| a.abs() > 2.0));

    // The picture ends at 595, and the camera never goes there.
    assert_eq!(shells(true, 38, 30.0).len(), shells(true, 23, 30.0).len());
    assert_eq!(shells(true, 40, 30.0).len(), 1);
}

/// `Mook.Start`.
#[test]
fn paratroopers_come_from_above_the_picture() {
    let feet = |row, col, parachute| {
        let mut app = trigger_app(vec![TriggerActionDef::SpawnMooks {
            delay: 0.0,
            col,
            row,
            mooks: 1,
            suicide_mooks: 0,
            parachute,
            x_range: 0.0,
            y_range: 0.0,
            alert: false,
            truck: false,
            undead: false,
            boomer: false,
            satan: false,
        }]);
        app.init_resource::<DoodadSprites>();
        run(&mut app, 0.1);
        let world = app.world_mut();
        let mut mooks = world.query_filtered::<&Transform, With<crate::doodads::Mook>>();
        mooks.single(world).unwrap().translation.y - SPRITE_OFFSET_Y
    };
    let top = 464.0 + VIEW_HALF_HEIGHT;
    assert_eq!(feet(30, 23, true), top + 4.0);
    assert_eq!(feet(65, 23, true), 1032.0);
    assert_eq!(feet(30, 23, false), 472.0);
    assert_eq!(feet(30, 45, true), 472.0, "nobody sees him there");
}

fn trucks(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut trucks = world.query_filtered::<&Transform, With<MookTruck>>();
    trucks.iter(world).map(MookTruck::feet).collect()
}

/// `SpawnMooksAction.SpawnTruck`.
#[test]
fn a_truck_of_reinforcements_comes_from_beyond_the_picture() {
    let edge = 368.0 + VIEW_HALF_WIDTH;
    let mut app = reinforcements(30, true);
    run(&mut app, 0.1);
    assert_eq!(trucks(&mut app), [Vec2::new(edge + 24.0, 360.0)]);
    let world = app.world_mut();
    let mooks = world.query::<&crate::doodads::Mook>().iter(world).count();
    assert_eq!(mooks, 0, "nobody comes on foot");

    // A place beyond the picture is as good.
    let mut app = reinforcements(45, true);
    run(&mut app, 0.1);
    assert_eq!(trucks(&mut app), [Vec2::new(712.0, 360.0)]);

    // The road is lower at the edge.
    let mut app = reinforcements(30, true);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[22][37..42].fill(0);
    grid.cells[20].fill(2);
    run(&mut app, 0.1);
    assert_eq!(trucks(&mut app), []);
}

#[test]
fn an_event_alerts_its_bombers() {
    let mut app = reinforcements(30, false);
    run(&mut app, 0.1);
    let world = app.world_mut();
    let mut bombers = world.query::<&crate::doodads::MookExtra>();
    assert!(bombers.single(world).unwrap().mind.is_busy());
    assert_eq!(trucks(&mut app), []);
}

#[test]
fn cutscene_event_queues_the_boss_card_once() {
    let mut app = trigger_app(vec![TriggerActionDef::LevelEvent {
        delay: 0.2,
        action_type: 2,
        cutscene: 105,
    }]);
    run(&mut app, 0.15);
    assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
    run(&mut app, 0.15);
    let queued = app.world_mut().resource_mut::<CutsceneQueue>().0.take();
    assert_eq!(queued, Some(105));
    run(&mut app, 1.0);
    assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
}

#[test]
fn deactivated_trigger_does_not_fire() {
    let mut app = trigger_app(vec![TriggerActionDef::LevelEvent {
        delay: 0.0,
        action_type: 5,
        cutscene: 1,
    }]);
    // As in `level_beefysatan`: the camera of the second try.
    app.world_mut()
        .resource_mut::<LevelData>()
        .triggers
        .push(TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (1, 0),
            upper_right: (0, 0),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![boss_camera(false)],
        });
    run(&mut app, 1.5);
    assert!(runtime(&app).cameras.is_empty());
}

/// Moves without bars to (column 63, row 29), out of the first view.
fn camera(delay: f32, legs: &[(f32, f32)]) -> TriggerActionDef {
    let leg = |&(seconds, zoom)| CameraLeg {
        col: 63,
        row: 29,
        seconds,
        zoom,
    };
    TriggerActionDef::CameraMove {
        delay,
        hold: false,
        letterbox: None,
        lock_zoom: false,
        lock_x: false,
        lock_y: false,
        legs: legs.iter().map(leg).collect(),
    }
}

/// The way of the `level_hell_portal` camera, shortened.
fn boss_camera(held: bool) -> TriggerActionDef {
    let mut action = camera(0.0, &[(1.0, 1.0), (2.0, 1.0), (0.5, 1.0)]);
    if let TriggerActionDef::CameraMove {
        hold,
        letterbox,
        legs,
        ..
    } = &mut action
    {
        *hold = held;
        *letterbox = Some(1.0);
        legs[2].row = 39;
    }
    action
}

fn runtime(app: &App) -> &TriggerRuntime {
    app.world().resource::<TriggerRuntime>()
}

#[test]
fn camera_move_runs_through_all_legs_at_constant_speed() {
    let mut app = trigger_app(vec![boss_camera(true)]);
    let target = |app: &App| runtime(app).camera_target();
    run(&mut app, 0.55);
    // Starts at x 368 and needs one second to 1008.
    let half_way = target(&app).unwrap();
    assert!((half_way.x - 688.0).abs() < 40.0, "{half_way}");
    assert_eq!(half_way.y, 464.0);
    run(&mut app, 2.0);
    assert_eq!(target(&app), Some(Vec2::new(1008.0, 464.0)), "it waits");
    run(&mut app, 0.75);
    let up = target(&app).unwrap();
    assert!(up.y > 480.0 && up.y < 624.0, "{up}");
    run(&mut app, 0.4);
    assert_eq!(target(&app), None, "the hero has the camera back");
}

#[test]
fn held_hero_ignores_input_and_enemies_until_the_camera_returns() {
    let mut app = trigger_app(vec![boss_camera(true)]);
    let hero = (hero(), PlayerLife::default(), Transform::default());
    let hero = app.world_mut().spawn(hero).id();
    let press = |app: &mut App| {
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        app.update();
        app.world().resource::<PlayerInput>().fire_held
    };
    run(&mut app, 0.1);
    assert!(!press(&mut app), "held");
    let life = app.world().get::<PlayerLife>(hero).unwrap();
    assert!(life.invuln > 1.0);
    // The card itself still has to see the button.
    app.world_mut().resource_mut::<CutsceneState>().active = true;
    assert!(press(&mut app));
    app.world_mut().resource_mut::<CutsceneState>().active = false;
    run(&mut app, 4.0);
    assert!(press(&mut app), "released");
}

#[test]
fn camera_move_without_hold_protects_only_a_hero_out_of_view() {
    let mut app = trigger_app(vec![boss_camera(false)]);
    let mut spawn = |x: f32| {
        let at = Transform::from_xyz(x, 464.0, 0.0);
        app.world_mut()
            .spawn((hero(), PlayerLife::default(), at))
            .id()
    };
    let (seen, unseen) = (spawn(400.0), spawn(1200.0));
    app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
    run(&mut app, 0.1);
    assert!(app.world().resource::<PlayerInput>().fire_held);
    let invuln = |e| app.world().get::<PlayerLife>(e).unwrap().invuln;
    assert_eq!(invuln(seen), 0.0);
    assert_eq!(invuln(unseen), 1.5);
}

#[test]
fn letterbox_slides_in_with_the_camera_and_out_after_it() {
    let mut app = trigger_app(vec![boss_camera(true)]);
    let bars = |app: &App| runtime(app).letterbox.amount();
    run(&mut app, 0.55);
    assert!((bars(&app) - 0.5).abs() < 0.06, "{}", bars(&app));
    assert!(runtime(&app).hud_hidden);
    run(&mut app, 2.0);
    assert_eq!(bars(&app), 1.0);
    run(&mut app, 1.2);
    assert!(!runtime(&app).hud_hidden);
    assert!(bars(&app) > 0.5);
    run(&mut app, 1.3);
    assert_eq!(bars(&app), 0.0);
}

#[test]
fn bars_stay_when_the_next_move_follows_at_once() {
    // `level_skyfortress`: the second move starts in the last frame of the first.
    let mut moves = [camera(0.0, &[(1.0, 1.0)]), camera(1.0, &[(1.0, 1.0)])];
    for action in &mut moves {
        if let TriggerActionDef::CameraMove { letterbox, .. } = action {
            *letterbox = Some(0.6);
        }
    }
    let mut app = trigger_app(moves.to_vec());
    run(&mut app, 1.5);
    assert!((runtime(&app).letterbox.amount() - 0.6).abs() < 0.001);
    assert!(runtime(&app).hud_hidden);
    run(&mut app, 2.0);
    assert_eq!(runtime(&app).letterbox.amount(), 0.0);
    assert!(!runtime(&app).hud_hidden);
}

#[test]
fn view_zooms_with_the_legs_and_returns_in_a_second() {
    let mut app = trigger_app(vec![camera(0.0, &[(1.0, 0.5), (1.0, 0.5), (1.0, 0.8)])]);
    let view = |app: &App| runtime(app).view.size;
    run(&mut app, 0.5);
    assert!((view(&app) - 0.75).abs() < 0.02, "{}", view(&app));
    run(&mut app, 1.0);
    assert_eq!(view(&app), 0.5);
    run(&mut app, 1.0);
    assert!((view(&app) - 0.65).abs() < 0.02, "{}", view(&app));
    run(&mut app, 1.0);
    assert!((view(&app) - 0.9).abs() < 0.02, "{}", view(&app));
    run(&mut app, 0.6);
    assert_eq!(view(&app), 1.0);
}

#[test]
fn zoom_holds_through_consecutive_moves() {
    // `level_kopterboss`.
    let mut app = trigger_app(vec![
        camera(0.0, &[(1.0, 0.7)]),
        camera(1.0, &[(1.0, 0.7)]),
        camera(2.0, &[(1.0, 0.7)]),
    ]);
    run(&mut app, 1.0);
    for _ in 0..70 {
        app.update();
        let size = runtime(&app).view.size;
        assert!((size - 0.7).abs() < 0.001, "{size}");
    }
    run(&mut app, 1.5);
    assert_eq!(runtime(&app).view.size, 1.0);
}

#[test]
fn older_of_two_moves_keeps_the_camera() {
    // `level_beefysatan`: the second move takes over when the first one ends.
    let mut app = trigger_app(vec![
        camera(2.0, &[(2.0, 1.3)]),
        camera(0.0, &[(1.0, 0.5), (2.0, 0.5)]),
    ]);
    run(&mut app, 2.8);
    assert_eq!(runtime(&app).view.size, 0.5);
    run(&mut app, 1.1);
    let size = runtime(&app).view.size;
    assert!(size > 1.0 && size < 1.3, "{size}");
}

#[test]
fn locked_zoom_stays_until_a_zoom_event() {
    let mut lock = camera(0.0, &[(0.5, 1.3)]);
    if let TriggerActionDef::CameraMove { lock_zoom, .. } = &mut lock {
        *lock_zoom = true;
    }
    let mut app = trigger_app(vec![
        lock,
        TriggerActionDef::CameraZoom {
            delay: 3.0,
            zoom: 2.0,
            seconds: 1.0,
        },
    ]);
    run(&mut app, 2.9);
    assert_eq!(runtime(&app).view.size, 1.3);
    run(&mut app, 0.6);
    let size = runtime(&app).view.size;
    assert!((size - 1.65).abs() < 0.05, "{size}");
    run(&mut app, 0.6);
    assert_eq!(runtime(&app).view.size, 2.0);
}

/// Where the camera looks.
fn picture(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&Transform, With<ParallaxCamera>>();
    cameras.single(world).unwrap().translation.truncate()
}

/// `level_beefysatan`: the arena keeps its middle in the picture.
#[test]
fn a_camera_locked_in_x_follows_the_hero_only_up_and_down() {
    let mut lock = camera(0.0, &[(0.5, 1.0)]);
    if let TriggerActionDef::CameraMove { lock_x, .. } = &mut lock {
        *lock_x = true;
    }
    let mut app = trigger_app(vec![lock]);
    let at = Transform::from_xyz(700.0, 600.0 + SPRITE_OFFSET_Y, 0.0);
    app.world_mut().spawn((hero(), at));
    run(&mut app, 3.0);
    let at = picture(&mut app);
    assert!(at.distance(Vec2::new(1008.0, 600.0)) < 1.0, "{at}");
    // The next move without the lock gives him the camera back.
    let mut rt = app.world_mut().resource_mut::<TriggerRuntime>();
    rt.view
        .release(Vec2::new(1008.0, 600.0), 1.0, false, false, false);
    run(&mut app, 2.0);
    let at = picture(&mut app);
    assert!((at.x - 700.0).abs() < 1.0, "{at}");
}

/// `SatanMiniboss.ForceCameraToFollow` and `SortOfFollow.ReturnToNormal`.
#[test]
fn a_boss_draws_the_camera_slowly_and_gives_it_back() {
    let mut app = trigger_app(vec![]);
    let at = Transform::from_xyz(368.0, 464.0 + SPRITE_OFFSET_Y, 0.0);
    app.world_mut().spawn((hero(), at));
    run(&mut app, 0.5);
    let boss = Vec2::new(1008.0, 464.0);
    for _ in 0..80 {
        app.world_mut().resource_mut::<TriggerRuntime>().boss_view = Some(boss);
        app.update();
    }
    // A half of the way each 2 * ln 2 seconds.
    let seen = picture(&mut app);
    assert!((seen.x - 772.0).abs() < 8.0, "{seen}");
    let mut rt = app.world_mut().resource_mut::<TriggerRuntime>();
    rt.release_boss_view(seen);
    assert_eq!(rt.view.lock_x, None);
    app.update();
    let back = picture(&mut app);
    assert!(back.x < seen.x && back.x > seen.x - 40.0, "{back}");
    run(&mut app, 1.1);
    let at = picture(&mut app);
    assert!((at.x - 368.0).abs() < 4.0, "{at}");
}

/// `TestVanDammeAnim.RunMovingCommand`.
#[test]
fn an_event_leads_the_hero() {
    let walk = |seconds| TriggerActionDef::Walk {
        delay: 0.0,
        col: 30,
        row: 23,
        seconds,
    };
    let start = |action: TriggerActionDef| {
        let mut app = trigger_app(vec![action]);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[22].fill(2);
        let at = Transform::from_xyz(320.0, 360.0 + SPRITE_OFFSET_Y, 0.0);
        let hero = app.world_mut().spawn((hero(), at)).id();
        app.update();
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        app.update();
        (app, hero)
    };
    let input = |app: &App| *app.world().resource::<PlayerInput>();
    let (mut app, hero) = start(walk(3.0));
    let right = PlayerInput {
        move_x: 1.0,
        ..default()
    };
    assert_eq!(input(&app), right, "nothing else counts");

    // A block in his way.
    app.world_mut().resource_mut::<TerrainGrid>().cells[23][21] = 2;
    app.update();
    let seen = input(&app);
    assert!(seen.jump_just_pressed && seen.jump_held && seen.move_x == 1.0);

    // A gap in his way.
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[23][21] = 0;
    grid.cells[22][21] = 0;
    app.update();
    assert!(input(&app).jump_held);

    // There: he is his own master.
    let mut at = app.world_mut().get_mut::<Transform>(hero).unwrap();
    at.translation.x = 480.0;
    app.update();
    app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
    app.update();
    assert!(input(&app).fire_held);

    // Or he has not come there in time.
    let (mut app, _) = start(walk(0.5));
    run(&mut app, 0.6);
    app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
    app.update();
    assert!(input(&app).fire_held);
}

#[test]
fn events_for_the_boss_and_the_lives() {
    let event = |action_type, cutscene| TriggerActionDef::LevelEvent {
        delay: 0.0,
        action_type,
        cutscene,
    };
    let lives = TriggerActionDef::Lives {
        delay: 0.0,
        count: 1,
    };
    let mut app = trigger_app(vec![event(23, 2000), event(2, 105), lives]);
    app.init_resource::<Messages<LevelCue>>();
    app.insert_resource(PlayerLives(4));
    run(&mut app, 0.1);
    let mut cues = app.world_mut().resource_mut::<Messages<LevelCue>>();
    let cue = LevelCue {
        kind: 23,
        arg: 2000,
    };
    assert_eq!(
        cues.drain().collect::<Vec<_>>(),
        [cue],
        "the card is not for the boss"
    );
    // `HeroController.SetLives`.
    assert_eq!(app.world().resource::<PlayerLives>().0, 1);
}

/// `TriggerManager.alreadyTriggeredTriggerOnceTriggers`.
#[test]
fn a_boss_is_introduced_once_a_level() {
    let trigger = |only_once| TriggerDef {
        kind: TriggerKind::Area,
        bottom_left: (0, 0),
        upper_right: (0, 0),
        only_once,
        needs_brotality: false,
        start_enabled: true,
        actions: vec![],
    };
    let triggers = [trigger(true), trigger(true), trigger(false)];
    let mut rt = TriggerRuntime {
        fired: vec![true, false, true],
        ..default()
    };
    rt.reset(&triggers, true);
    assert_eq!(rt.fired, [true, false, false], "the hero tries again");
    rt.reset(&triggers, false);
    assert_eq!(rt.fired, [false; 3], "a new game");
}

#[test]
fn camera_shows_the_zoomed_view_and_glides_back() {
    let mut app = trigger_app(vec![camera(0.0, &[(1.0, 2.0)])]);
    // Level of 1600 x 960, hero near its lower left corner.
    let at = Transform::from_xyz(368.0, 300.0 + SPRITE_OFFSET_Y, 0.0);
    app.world_mut().spawn((hero(), at));
    let camera = |app: &mut App| {
        *app.world_mut()
            .query_filtered::<&Transform, With<ParallaxCamera>>()
            .single(app.world())
            .unwrap()
    };
    run(&mut app, 0.95);
    let tf = camera(&mut app);
    assert!((tf.scale - Vec3::new(1.95, 1.95, 1.0)).length() < 0.03);
    // The way ends at x 1008 and the view reaches 443 units to each side.
    assert!((tf.translation.x - 976.0).abs() < 20.0, "{tf:?}");
    run(&mut app, 0.55);
    let tf = camera(&mut app);
    assert!((tf.translation.x - 688.0).abs() < 30.0, "{tf:?}");
    assert!((tf.scale.x - 1.5).abs() < 0.06, "{tf:?}");
    run(&mut app, 0.7);
    let tf = camera(&mut app);
    assert!((tf.translation.x - 368.0).abs() < 1.0, "{tf:?}");
    assert_eq!(tf.scale, Vec3::ONE);
}

#[test]
fn wide_view_sees_triggers_farther_away() {
    let mut app = trigger_app(vec![]);
    // 300 units to the right of the camera.
    let mut level = app.world_mut().resource_mut::<LevelData>();
    level.triggers[0].kind = TriggerKind::OnScreen;
    level.triggers[0].bottom_left = (42, 29);
    level.triggers[0].upper_right = (43, 30);
    run(&mut app, 0.1);
    assert!(!runtime(&app).fired[0]);
    let mut cameras = app
        .world_mut()
        .query_filtered::<&mut Transform, With<ParallaxCamera>>();
    cameras.single_mut(app.world_mut()).unwrap().scale = Vec3::new(1.5, 1.5, 1.0);
    run(&mut app, 0.1);
    assert!(runtime(&app).fired[0]);
}

#[test]
fn fire_button_speeds_up_a_held_camera_move() {
    let mut app = trigger_app(vec![boss_camera(true)]);
    let hold_fire = |app: &mut App, seconds: f32| {
        for _ in 0..(f64::from(seconds) / STEP).round() as u32 {
            app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
            app.update();
        }
        runtime(app).time_scale
    };
    assert_eq!(
        hold_fire(&mut app, 0.4),
        1.0,
        "not in the first half second"
    );
    let speed = hold_fire(&mut app, 0.5);
    assert!(speed > 2.5 && speed <= 3.0, "{speed}");
    app.update();
    assert_eq!(runtime(&app).time_scale, 1.0, "released");
    hold_fire(&mut app, 0.3);
    app.world_mut().resource_mut::<CutsceneState>().active = true;
    assert_eq!(
        hold_fire(&mut app, 0.1),
        1.0,
        "a card plays at its own speed"
    );
    app.world_mut().resource_mut::<CutsceneState>().active = false;
    assert_eq!(hold_fire(&mut app, 4.0), 1.0, "over");
}

#[test]
fn fire_button_does_not_speed_up_a_free_hero() {
    let mut app = trigger_app(vec![boss_camera(false)]);
    for _ in 0..40 {
        app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
        app.update();
    }
    assert_eq!(runtime(&app).time_scale, 1.0);
}

/// `TriggerFactory.CreateTrigger` + `Trigger.SingleConditionEvaluation(CheckTerrain)`:
/// `is_terrain_empty = true` fires once an initially solid cell becomes empty;
/// `is_terrain_empty = false` fires once an initially empty cell becomes solid.
#[test]
fn check_terrain_trigger_detects_solid_state_flip() {
    let mut app = trigger_app(vec![TriggerActionDef::Collapse {
        delay: 0.0,
        col: 5,
        row: 2,
    }]);
    {
        let mut level = app.world_mut().resource_mut::<LevelData>();
        level.triggers[0].kind = TriggerKind::CheckTerrain {
            is_terrain_empty: true,
        };
        level.triggers[0].bottom_left = (4, 2);
        level.triggers[0].upper_right = (4, 2);
        level.triggers.push(TriggerDef {
            kind: TriggerKind::CheckTerrain {
                is_terrain_empty: false,
            },
            bottom_left: (6, 4),
            upper_right: (6, 4),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![],
        });
    }
    // Make (4, 2) and (5, 2) solid, (6, 4) empty.
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[2][4] = 3;
        grid.cells[2][5] = 1;
        grid.cells[4][6] = 0;
    }
    run(&mut app, 0.05);
    assert!(
        !runtime(&app).fired[0],
        "CheckTerrain(empty) must not fire while (4, 2) is still solid"
    );
    assert!(
        !runtime(&app).fired[1],
        "CheckTerrain(solid) must not fire while (6, 4) is still empty"
    );

    // Destroy (4, 2) -> trigger 0 fires and collapses (5, 2).
    app.world_mut().resource_mut::<TerrainGrid>().cells[2][4] = 0;
    run(&mut app, 0.05);
    assert!(
        runtime(&app).fired[0],
        "CheckTerrain(empty) must fire when initially solid (4, 2) becomes empty"
    );
    assert!(
        !app.world().resource::<TerrainGrid>().is_solid(5, 2),
        "Collapse action from CheckTerrain must destroy (5, 2)"
    );
    assert!(!runtime(&app).fired[1]);

    // Fill (6, 4) -> trigger 1 fires.
    app.world_mut().resource_mut::<TerrainGrid>().cells[4][6] = 1;
    run(&mut app, 0.05);
    assert!(
        runtime(&app).fired[1],
        "CheckTerrain(solid) must fire when initially empty (6, 4) becomes solid"
    );
}
