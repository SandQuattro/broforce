//! `AlienSpawner` and `AlienTriggerSpawnDoodad`: aliens that nobody sees coming.

use super::barrels::{count, wait_until};
use super::beefy_satan::place_hero;
use super::climbers::{at, cave, feet, hold_of, hunts, idle, long_hall, mook};
use super::*;
use crate::alien_ai::Climber;
use crate::ambush::{Ambush, NEST, Nest, Way, dig_nest, run_nests};
use crate::climbers::Hold;
use crate::doodads::{DoodadSprites, MookExtra, MookKind};
use crate::level::{
    Doodad, LevelData, TriggerActionDef, TriggerDef, TriggerKind, load_mission_level,
};
use crate::parallax::ParallaxCamera;
use crate::scout::Led;
use crate::terrain::TerrainDirty;
use crate::triggers::{TriggerRuntime, update_triggers};

/// `level_alien1` among the missions.
const ALIENS: usize = 15;

fn doodad(dtype: u16, x: i32, y: i32, variation: i32) -> Doodad {
    Doodad {
        x,
        y,
        dtype,
        variation,
    }
}

fn aliens(app: &mut App) -> Vec<(Entity, MookKind)> {
    let mut mooks = app.world_mut().query::<(Entity, &MookExtra)>();
    let kinds = mooks.iter(app.world()).map(|(mook, ex)| (mook, ex.kind));
    kinds.collect()
}

/// The camera looks at this place.
fn look_at(app: &mut App, middle: Vec2) {
    let world = app.world_mut();
    let mut cameras = world.query_filtered::<&mut Transform, With<ParallaxCamera>>();
    if let Ok(mut camera) = cameras.single_mut(world) {
        camera.translation = middle.extend(0.0);
    } else {
        world.spawn((
            ParallaxCamera,
            Transform::from_translation(middle.extend(0.0)),
        ));
    }
}

/// A nest on the floor of a hall, and the hero.
fn nest(variation: i32) -> (App, Vec2) {
    let mut app = long_hall(5, at(8, 1));
    let place = Vec2::new(30.0, 1.0) * TILE;
    app.add_systems(Update, run_nests);
    let world = app.world_mut();
    dig_nest(
        &mut world.commands(),
        &doodad(NEST, 30, 1, variation),
        place,
    );
    world.flush();
    (app, place)
}

/// `AlienSpawner.Update` and `ReleaseAlien`.
#[test]
fn a_nest_beside_the_picture_sends_aliens() {
    for (variation, kind) in [
        (0, MookKind::AlienXenomorph),
        (1, MookKind::AlienFaceHugger),
    ] {
        let (mut app, place) = nest(variation);
        look_at(&mut app, place - Vec2::new(227.0 + 40.0, 0.0));
        let first = wait_until(&mut app, "the first", |app| aliens(app).len() == 1);
        assert!((12..=14).contains(&first), "{kind:?}: {first}");
        let (alien, comes) = aliens(&mut app)[0];
        assert_eq!(comes, kind);
        assert!((feet(&app, alien) - place).abs().max_element() < 8.0);
        assert!(hunts(&app, alien), "{kind:?}: it knows of the hero");
        let next = wait_until(&mut app, "the next", |app| aliens(app).len() == 2);
        assert!((71..=73).contains(&next), "{kind:?}: {next}");
        run_for(&mut app, 0.5, idle());
        assert!(mook(&app, alien).vel.x < 0.0, "{kind:?}: it runs to him");
    }
}

#[test]
fn a_nest_that_is_seen_or_far_away_sleeps() {
    for (away, wakes) in [
        (Vec2::new(-(227.0 + 7.0), 0.0), false),
        (Vec2::new(-(227.0 + 9.0), 0.0), true),
        (Vec2::new(-(227.0 + 79.0), 0.0), true),
        (Vec2::new(-(227.0 + 81.0), 0.0), false),
        (Vec2::new(0.0, 135.0 + 31.0), true),
        (Vec2::new(0.0, 135.0 + 33.0), false),
    ] {
        let (mut app, place) = nest(0);
        place_hero(&mut app, at(20, 1));
        look_at(&mut app, place + away);
        run_for(&mut app, 0.5, idle());
        assert_eq!(!aliens(&mut app).is_empty(), wakes, "{away}");
    }
}

/// `HeroController.GetNearestPlayer`.
#[test]
fn a_nest_sends_nobody_to_a_hero_who_is_far() {
    for (col, comes) in [(4, false), (6, true)] {
        let (mut app, place) = nest(0);
        place_hero(&mut app, at(col, 1));
        look_at(&mut app, place - Vec2::new(227.0 + 40.0, 0.0));
        run_for(&mut app, 0.5, idle());
        assert_eq!(!aliens(&mut app).is_empty(), comes, "{col}");
    }
}

/// `AlienSpawner.Collapse`.
#[test]
fn a_nest_is_gone_with_its_ground() {
    let (mut app, place) = nest(0);
    look_at(&mut app, place - Vec2::new(227.0 + 40.0, 0.0));
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][30] = 0;
    run_for(&mut app, 1.0, idle());
    assert!(aliens(&mut app).is_empty());
    assert_eq!(count::<Nest>(&mut app), 0);
}

/// `AlienTriggerSpawnDoodad.Setup`.
#[test]
fn the_levels_have_quick_triggers() {
    let trigger = |variation| Ambush::trigger(&doodad(72, 20, 10, variation)).unwrap();
    let expected = |kind, way, count, rate, col, half: (i32, i32), offscreen| {
        let ambush = Ambush {
            delay: 0.0,
            target: (col, 10),
            kind,
            way,
            count,
            rate,
            wait: 0.0,
            check_screen: false,
            offscreen,
        };
        TriggerDef {
            kind: if way == Way::Left {
                TriggerKind::OnScreen
            } else {
                TriggerKind::Area
            },
            bottom_left: (20 - half.0, 10 - half.1),
            upper_right: (20 + half.0, 10 + half.1),
            only_once: false,
            needs_brotality: false,
            start_enabled: true,
            actions: vec![TriggerActionDef::Ambush(ambush)],
        }
    };
    let (hugger, melter) = (MookKind::AlienFaceHugger, MookKind::AlienMelter);
    assert_eq!(
        trigger(0),
        expected(hugger, Way::Up, 2, 1.5, 20, (3, 2), false)
    );
    assert_eq!(
        trigger(1),
        expected(melter, Way::Up, 1, 1.5, 20, (3, 2), false)
    );
    assert_eq!(
        trigger(2),
        expected(melter, Way::Left, 1, 0.5, 22, (3, 2), false)
    );
    assert_eq!(Ambush::trigger(&doodad(72, 20, 10, 3)), None);
    assert_eq!(Ambush::trigger(&doodad(72, 20, 10, 4)), None);
    assert_eq!(
        trigger(5),
        expected(melter, Way::Right, 12, 0.5, 4, (1, 5), true)
    );
    assert_eq!(
        trigger(6),
        expected(melter, Way::Left, 8, 0.5, 38, (1, 5), true)
    );
    assert_eq!(
        trigger(7),
        expected(melter, Way::Right, 4, 0.5, 4, (1, 6), true)
    );
    assert_eq!(
        trigger(8),
        expected(melter, Way::Left, 4, 0.5, 38, (1, 6), true)
    );
    assert_eq!(Ambush::trigger(&doodad(45, 20, 10, 0)), None);

    let level = load_mission_level(&crate::assets::local_assets_dir(), ALIENS);
    let is_ambush = |tr: &TriggerDef| matches!(tr.actions[..], [TriggerActionDef::Ambush(_)]);
    let quick = level.triggers.iter().filter(|tr| is_ambush(tr)).count();
    assert_eq!(quick, 6);
    let last = &level.triggers[level.triggers.len() - quick..];
    assert!(last.iter().all(is_ambush), "the others keep their numbers");
}

/// A cave with a shaft in its floor, whose lower part the camera does not show, and an
/// attack out of it.
fn shaft(kind: MookKind, count: u32, target: i32, hero: Vec2) -> App {
    let mut rows = vec!["#".repeat(40)];
    rows.extend(vec![format!("#{}#", ".".repeat(38)); 5]);
    rows.extend(vec![format!("{}..{}", "#".repeat(13), "#".repeat(25)); 8]);
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let mut app = cave(&rows, hero);
    let ambush = Ambush {
        delay: 0.0,
        target: (target, 8),
        kind,
        way: Way::Up,
        count,
        rate: 1.5,
        wait: 0.0,
        check_screen: false,
        offscreen: false,
    };
    let trigger = TriggerDef {
        kind: TriggerKind::Time,
        bottom_left: (0, 0),
        upper_right: (0, 0),
        only_once: false,
        needs_brotality: false,
        start_enabled: true,
        actions: vec![TriggerActionDef::Ambush(ambush)],
    };
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(LevelData {
        triggers: vec![trigger],
        ..default()
    });
    app.add_systems(Update, update_triggers);
    // The lowest row in the picture is 5.
    look_at(&mut app, Vec2::new(14.0 * TILE, 5.0 * TILE + 135.0));
    app
}

/// `CreateAlienSpawnAttack` has sent it on its way.
fn is_led(app: &App, alien: Entity) -> bool {
    app.world().get::<Led>(alien).unwrap().keys.is_some()
}

/// `AlienSpawnAction` and `CreateAlienSpawnAttack`.
#[test]
fn aliens_climb_out_of_the_ground_below_the_picture() {
    let mut app = shaft(MookKind::AlienFaceHugger, 2, 16, at(30, 8));
    wait_until(&mut app, "the first", |app| aliens(app).len() == 1);
    let (alien, kind) = aliens(&mut app)[0];
    assert_eq!(kind, MookKind::AlienFaceHugger);
    let start = feet(&app, alien);
    assert!(
        (start - Vec2::new(14.0, 4.0) * TILE).length() < 4.0,
        "{start}"
    );
    wait_until(&mut app, "it climbs", |app| {
        hold_of(app, alien) == Some(Hold::Right)
    });
    assert!(!hunts(&app, alien), "it does not know of the hero yet");
    let next = wait_until(&mut app, "the next", |app| aliens(app).len() == 2);
    assert!((60..=91).contains(&next), "{next}");
    wait_until(&mut app, "it is out", |app| mook(app, alien).grounded);
    assert_eq!(feet(&app, alien).y, at(0, 8).y);
    wait_until(&mut app, "it sees him", |app| hunts(app, alien));
    run_for(&mut app, 2.0, idle());
    assert_eq!(aliens(&mut app).len(), 2, "no more come");
}

#[test]
fn an_alien_on_its_way_is_calm_at_the_end() {
    let hidden = at(3, 8);
    let mut app = shaft(MookKind::AlienFaceHugger, 1, 17, hidden);
    wait_until(&mut app, "it comes", |app| aliens(app).len() == 1);
    let alien = aliens(&mut app)[0].0;
    wait_until(&mut app, "it is there", |app| !is_led(app, alien));
    let there = feet(&app, alien);
    assert!(
        (there.x - 17.0 * TILE).abs() <= 8.0 && there.y == at(0, 8).y,
        "{there}"
    );
    assert!(!hunts(&app, alien));

    // It is too far for it.
    let mut app = long_hall(5, at(38, 1));
    let start = at(35, 1);
    let alien = climbers::alien(&mut app, MookKind::AlienFaceHugger, start, false);
    let mind = Climber::sent(MookKind::AlienFaceHugger, start, (2, 1));
    app.world_mut().entity_mut(alien).insert(mind);
    run_for(&mut app, 4.9, idle());
    assert!(is_led(&app, alien));
    run_for(&mut app, 0.2, idle());
    assert!(!is_led(&app, alien) && !hunts(&app, alien));
}

/// A melter goes on its feet as well, and curls up when it sees the hero.
#[test]
fn a_melter_comes_and_rolls_at_the_hero() {
    let mut app = shaft(MookKind::AlienMelter, 1, 20, at(34, 8));
    wait_until(&mut app, "it comes", |app| aliens(app).len() == 1);
    let alien = aliens(&mut app)[0].0;
    let is_ball = |app: &App| {
        let ex = app.world().get::<MookExtra>(alien);
        ex.is_none_or(|ex| ex.suicide_armed)
    };
    wait_until(&mut app, "it is out", |app| mook(app, alien).grounded);
    assert!(is_led(&app, alien));
    wait_until(&mut app, "it rolls", |app| is_ball(app));
    step_app(&mut app, idle());
    assert!(!is_led(&app, alien));
}

#[test]
fn a_melter_that_is_about_to_burst_rolls_on_its_way() {
    let mut app = shaft(MookKind::AlienMelter, 1, 20, at(3, 8));
    wait_until(&mut app, "it comes", |app| aliens(app).len() == 1);
    let alien = aliens(&mut app)[0].0;
    wait_until(&mut app, "it is out", |app| mook(app, alien).grounded);
    assert!(is_led(&app, alien));
    let mut ex = app.world_mut().get_mut::<MookExtra>(alien).unwrap();
    (ex.suicide_armed, ex.suicide_timer) = (true, 5.0);
    step_app(&mut app, idle());
    assert!(!is_led(&app, alien));
}

/// `DirectionEnum.Left`: it knows of the hero at once.
#[test]
fn a_melter_rolls_down_at_the_hero() {
    let mut app = long_hall(5, at(10, 1));
    let ambush = Ambush {
        delay: 0.0,
        target: (30, 4),
        kind: MookKind::AlienMelter,
        way: Way::Left,
        count: 1,
        rate: 0.5,
        wait: 0.0,
        check_screen: false,
        offscreen: false,
    };
    let world = app.world_mut();
    world.resource_scope(|world, grid: Mut<TerrainGrid>| {
        let sprites = DoodadSprites::default();
        let mut rng = 0;
        ambush.send(
            &mut world.commands(),
            &sprites,
            &grid,
            &Transform::IDENTITY,
            &mut rng,
        );
    });
    world.flush();
    let (alien, kind) = aliens(&mut app)[0];
    assert_eq!(kind, MookKind::AlienMelter);
    assert_eq!(feet(&app, alien), Vec2::new(29.5 * TILE, at(0, 1).y));
    assert_eq!(mook(&app, alien).facing, -1.0);
    run_for(&mut app, 0.1, idle());
    assert!(app.world().get::<MookExtra>(alien).unwrap().suicide_armed);
}

/// The attack of `level_alien1` at (130, 13): the hole is under a ledge.
#[test]
fn an_alien_climbs_around_the_ledge_above_its_hole() {
    let rows = [
        "############",
        "#..........#",
        "#..........#",
        "####...#####",
        "####...#####",
        "####....####",
        "###......###",
        "###......###",
        "###......###",
    ];
    let mut app = cave(&rows, at(10, 6));
    let ambush = Ambush {
        delay: 0.0,
        target: (7, 6),
        kind: MookKind::AlienMelter,
        way: Way::Up,
        count: 1,
        rate: 1.5,
        wait: 0.0,
        check_screen: false,
        offscreen: false,
    };
    let world = app.world_mut();
    world.resource_scope(|world, grid: Mut<TerrainGrid>| {
        let sprites = DoodadSprites::default();
        // The lowest row in the picture is 3.
        let view = Transform::from_xyz(0.0, 3.0 * TILE + 135.0, 0.0);
        let mut rng = 0;
        ambush.send(&mut world.commands(), &sprites, &grid, &view, &mut rng);
    });
    world.flush();
    let alien = aliens(&mut app)[0].0;
    assert!((feet(&app, alien) - Vec2::new(8.0, 2.0) * TILE).length() < TILE * 0.5);
    let hangs = |app: &mut App| hold_of(app, alien) == Some(Hold::Roof);
    assert!(wait_until(&mut app, "it hangs", hangs) < 6);
    let climbs = |app: &mut App| hold_of(app, alien) == Some(Hold::Right);
    wait_until(&mut app, "it climbs", climbs);
    wait_until(&mut app, "it is out", |app| mook(app, alien).grounded);
    assert_eq!(feet(&app, alien).y, at(0, 6).y);
}

/// `ForceClimbing`: for 0.4 s it climbs what it would jump over.
#[test]
fn an_alien_climbs_a_step_right_after_it_came() {
    let rows = [
        "################",
        "#..............#",
        "#..............#",
        "#..............#",
        "#.....##########",
        "################",
    ];
    for (col, climbs) in [(3, false), (4, true)] {
        let mut app = cave(&rows, at(14, 2));
        let (hugger, start) = (MookKind::AlienFaceHugger, at(col, 1));
        let alien = climbers::alien(&mut app, hugger, start, false);
        let mind = Climber::sent(hugger, start, (9, 2));
        app.world_mut().entity_mut(alien).insert(mind);
        wait_until(&mut app, "it is at the step", |app| {
            feet(app, alien).y > start.y
        });
        assert_eq!(hold_of(&app, alien).is_some(), climbs, "{col}");
    }
}
