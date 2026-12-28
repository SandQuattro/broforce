//! `XenomorphAI` and `FacehuggerAI`: how the aliens that climb hunt the hero.

use super::barrels::wait_until;
use super::beefy_satan::place_hero;
use super::hanging::hall;
use super::spikes::count_lives;
use super::*;
use crate::alarms::{Alert, heed_alerts};
use crate::alien_ai::run_climbers;
use crate::climbers::{Dangling, Hold, cling};
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, feet_of, spawn_mook_with_vel, update_mooks,
};
use crate::face_hugger::{Leap, leap_face_huggers};
use crate::hearing::hear_sounds;
use crate::parallax::ParallaxCamera;
use crate::pathing::tests::map;
use crate::scout::Led;
use crate::undead_bomber::burn_fuses;
use bevy::sprite::Anchor;

const HUGGER: MookKind = MookKind::AlienFaceHugger;
const XENOMORPH: MookKind = MookKind::AlienXenomorph;
const MELTER: MookKind = MookKind::AlienMelter;

/// The feet on the floor of a cell.
pub(super) fn at(col: i32, row: i32) -> Vec2 {
    Vec2::new(col as f32 * TILE, row as f32 * TILE - 8.0)
}

/// The hero in a cave.
pub(super) fn cave(rows: &[&str], hero: Vec2) -> App {
    let mut app = hall(0, None);
    count_lives(&mut app);
    let grid = map(rows);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.add_message::<Alert>();
    app.add_systems(
        Update,
        (
            hear_sounds
                .after(crate::doodads::resolve_doodad_hits)
                .before(update_mooks),
            run_climbers.after(update_mooks),
            (heed_alerts, leap_face_huggers, burn_fuses).chain(),
        )
            .chain(),
    );
    place_hero(&mut app, hero);
    app
}

/// A long hall that is `height` cells high.
pub(super) fn long_hall(height: usize, hero: Vec2) -> App {
    let (rock, air) = ("#".repeat(40), format!("#{}#", ".".repeat(38)));
    let mut rows = vec![rock.as_str()];
    rows.extend(vec![air.as_str(); height]);
    rows.push(&rock);
    cave(&rows, hero)
}

pub(super) fn alien(app: &mut App, kind: MookKind, feet: Vec2, alerted: bool) -> Entity {
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let commands = &mut world.commands();
    let alien = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, alerted);
    world.flush();
    alien
}

/// An alien that hangs under the ceiling above `feet`.
pub(super) fn hanging(app: &mut App, kind: MookKind, feet: Vec2) -> Entity {
    let alien = alien(app, kind, feet, false);
    let world = app.world_mut();
    world.resource_scope(|world, grid: Mut<TerrainGrid>| {
        cling(&mut world.commands(), &grid, alien, feet);
    });
    world.flush();
    assert_eq!(hold_of(app, alien), Some(Hold::Roof));
    alien
}

pub(super) fn feet(app: &App, alien: Entity) -> Vec2 {
    let world = app.world();
    let kind = world.get::<MookExtra>(alien).unwrap().kind;
    feet_of(world.get::<Transform>(alien).unwrap(), kind.frame_dims().2)
}

pub(super) fn mook(app: &App, alien: Entity) -> &Mook {
    app.world().get::<Mook>(alien).unwrap()
}

pub(super) fn hold_of(app: &App, alien: Entity) -> Option<Hold> {
    let grip = app.world().get::<Dangling>(alien);
    grip.map(|grip| grip.hold)
}

pub(super) fn hunts(app: &App, alien: Entity) -> bool {
    app.world().get::<Led>(alien).unwrap().hurries
}

pub(super) fn cell(app: &App, alien: Entity) -> (usize, usize) {
    let sprite = app.world().get::<Sprite>(alien).unwrap();
    let rect = sprite.rect.unwrap();
    let corner = rect.min / rect.width();
    (corner.x as usize, corner.y as usize)
}

fn hugged(app: &App) -> bool {
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    buffs.hug.hugger.is_some()
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

pub(super) fn sounds(app: &App, sfx: Sfx) -> usize {
    let sounds = app.world().resource::<Messages<Sfx>>();
    let new = sounds.iter_current_update_messages();
    new.filter(|&&sound| sound == sfx).count()
}

pub(super) fn idle() -> PlayerInput {
    PlayerInput::default()
}

/// `LookForEnemy`, `FullyAlert`, and `AnimateRunning`.
#[test]
fn a_climber_cries_and_then_runs_at_the_hero() {
    for (kind, cry, top, cols, rate) in [
        (XENOMORPH, Sfx::XenoAlert, 120.0, 12, 0.02225),
        (HUGGER, Sfx::HuggerAlert, 135.0, 8, 0.025),
    ] {
        let mut app = long_hall(5, at(3, 1));
        let alien = alien(&mut app, kind, at(17, 1), false);
        wait_until(&mut app, "it sees him", |app| hunts(app, alien));
        let start = feet(&app, alien);
        let cries = wait_until(&mut app, "it cries", |app| sounds(app, cry) > 0);
        assert!((11..=14).contains(&cries), "{kind:?}: {cries}");
        run_for(&mut app, 0.18, idle());
        let moved = (feet(&app, alien).x - start.x).abs();
        assert!(moved < 6.0, "{kind:?}: {moved}");
        assert!(hunts(&app, alien));
        run_for(&mut app, 0.6, idle());
        let vel = mook(&app, alien).vel;
        assert_eq!(vel.x, -top, "{kind:?}");
        let mut cells = vec![];
        for _ in 0..10 {
            step_app(&mut app, idle());
            cells.push(cell(&app, alien));
        }
        assert!(cells.iter().all(|&(col, row)| col < cols && row == 3));
        let steps = (cells[9].0 + cols - cells[0].0) % cols;
        let expected = 9.0 / 60.0 / rate;
        assert!(
            (steps as f32 - expected).abs() <= 1.0,
            "{kind:?}: {cells:?}"
        );
    }
}

/// `LookForEnemy` only looks ahead, and `AnimateActualUnawareRunningFrames`.
#[test]
fn a_calm_climber_does_not_see_what_is_behind_it() {
    let mut app = long_hall(5, at(30, 1));
    let alien = alien(&mut app, XENOMORPH, at(17, 1), false);
    // It looks to the left.
    for _ in 0..300 {
        step_app(&mut app, idle());
        let mook = mook(&app, alien);
        if mook.facing > 0.0 {
            break;
        }
        assert!(!hunts(&app, alien));
        let (col, row) = cell(&app, alien);
        match mook.vel.x.abs() {
            0.0..5.0 => assert!((19..26).contains(&col) && row == 0, "{col} {row}"),
            _ => assert!(col < 12 && row == 1, "{col} {row}"),
        }
    }
    wait_until(&mut app, "it turns round", |app| hunts(app, alien));
}

/// `IsEnemyNearbyInAttackRange`, `StartAttackingInput`, and `RunFiring`.
#[test]
fn a_xenomorph_lunges_and_bites() {
    let mut app = long_hall(5, at(3, 1));
    let alien = alien(&mut app, XENOMORPH, at(9, 1), false);
    wait_until(&mut app, "it lunges", |app| mook(app, alien).vel.y > 50.0);
    let gap = feet(&app, alien).x - at(3, 1).x;
    assert!((26.0..34.0).contains(&gap), "{gap}");
    let mut top: f32 = 0.0;
    let mut bites = None;
    let (from, mut held) = (feet(&app, alien).x, 0);
    for frame in 0..40 {
        top = top.max(feet(&app, alien).y - 8.0);
        held += usize::from(app.world().get::<Led>(alien).unwrap().bites);
        assert!(mook(&app, alien).vel.y <= 120.0);
        if bites.is_none() && is_dead(&mut app) {
            bites = Some(frame);
            assert_eq!(sounds(&app, Sfx::XenoBite), 1);
        }
        step_app(&mut app, idle());
    }
    // Not in the first 0.08 s.
    let bites = bites.expect("it bites him");
    assert!((3..15).contains(&bites), "{bites}");
    assert!((12.0..20.0).contains(&top), "{top}");
    assert!((29..=31).contains(&held), "for 0.5 s: {held}");
    let way = from - feet(&app, alien).x;
    assert!((60.0..90.0).contains(&way), "it runs on: {way}");
}

/// `RunFiring` stops with everything else.
#[test]
fn a_stunned_climber_does_not_bite() {
    let mut app = long_hall(5, at(3, 1));
    let alien = alien(&mut app, XENOMORPH, at(9, 1), false);
    let bites = |app: &App| app.world().get::<Led>(alien).unwrap().bites;
    wait_until(&mut app, "it bites", |app| bites(app));
    app.world_mut().get_mut::<Mook>(alien).unwrap().stun = 0.3;
    for _ in 0..15 {
        step_app(&mut app, idle());
        assert!(!bites(&app));
    }
}

/// `Attract`: it forgets the hero.
#[test]
fn a_climber_that_something_attracts_is_calm() {
    let mut app = long_hall(5, at(3, 1));
    let alien = alien(&mut app, XENOMORPH, at(30, 1), true);
    run_for(&mut app, 0.2, idle());
    assert!(hunts(&app, alien));
    let mut ex = app.world_mut().get_mut::<MookExtra>(alien).unwrap();
    ex.attracted = true;
    step_app(&mut app, idle());
    assert!(!hunts(&app, alien));
}

const TOWER: [&str; 12] = [
    "####################",
    "#..................#",
    "#..................#",
    "#..................#",
    "#.........####.....#",
    "#.........####.....#",
    "#.........####.....#",
    "#.........####.....#",
    "#.........####.....#",
    "#.........####.....#",
    "#.........####.....#",
    "####################",
];

/// `RunWallClimbMovement` on the way of a `PathAgent`.
#[test]
fn climbers_get_up_a_tower_to_the_hero() {
    for kind in [HUGGER, XENOMORPH] {
        let mut app = cave(&TOWER, at(12, 8));
        let alien = alien(&mut app, kind, at(5, 1), true);
        let mut climbed = vec![];
        let mut time = 0;
        while time < 200 {
            time += 1;
            step_app(&mut app, idle());
            climbed.push(hold_of(&app, alien));
            if feet(&app, alien).y > at(0, 8).y - 1.0 && mook(&app, alien).grounded {
                break;
            }
        }
        climbed.dedup();
        assert_eq!(climbed, [None, Some(Hold::Right), None], "{kind:?}");
        let world = app.world();
        let tf = world.get::<Transform>(alien).unwrap();
        let sprite = world.get::<Sprite>(alien).unwrap();
        let anchor = *world.get::<Anchor>(alien).unwrap();
        assert_eq!((tf.rotation, sprite.flip_y), (Quat::IDENTITY, false));
        assert_eq!(anchor, Anchor::CENTER);
        assert!(time < 200, "{time}");
        assert_eq!(world.get::<Led>(alien).unwrap().gait.jump_time, 0.215);
    }
}

/// `canUseLadders`: it finds another way.
#[test]
fn ladders_are_not_for_climbers() {
    let tower = TOWER.map(|row| row.replacen(".####", "o####", 1));
    let mut app = cave(&tower.each_ref().map(String::as_str), at(12, 8));
    let alien = alien(&mut app, XENOMORPH, at(5, 1), true);
    let mut time = 0;
    while !is_dead(&mut app) {
        step_app(&mut app, idle());
        assert!(!app.world().get::<Led>(alien).unwrap().climbs());
        time += 1;
        assert!(time < 420, "it comes over the ceiling");
    }
    // One beside a step does not stop it.
    let rows = [
        "####################",
        "#..................#",
        "#..................#",
        "#........o.........#",
        "#........o#........#",
        "####################",
    ];
    let mut app = cave(&rows, at(16, 1));
    let alien = self::alien(&mut app, XENOMORPH, at(4, 1), true);
    wait_until(&mut app, "it is over the step", |app| {
        assert!(!app.world().get::<Led>(alien).unwrap().climbs());
        feet(app, alien).x > at(11, 1).x
    });
}

/// `AdjustForCeilingPreference` and `IsAboveAnEnemy`.
#[test]
fn a_facehugger_comes_along_a_low_ceiling_and_drops() {
    let mut app = long_hall(2, at(3, 1));
    let alien = alien(&mut app, HUGGER, at(16, 1), false);
    wait_until(&mut app, "it climbs", |app| {
        hold_of(app, alien) == Some(Hold::Roof)
    });
    let up = feet(&app, alien);
    assert!(up.x > at(8, 1).x, "{up}");
    wait_until(&mut app, "it drops", |app| hold_of(app, alien).is_none());
    assert_eq!(sounds(&app, Sfx::HuggerDrop), 1);
    let gap = feet(&app, alien).x - at(3, 1).x;
    assert!((0.0..=16.0).contains(&gap), "{gap}");
    let falls = wait_until(&mut app, "it takes hold", hugged_mut);
    assert!(falls < 20, "{falls}");
    // A xenomorph has no love for ceilings.
    let mut app = long_hall(2, at(3, 1));
    let alien = self::alien(&mut app, XENOMORPH, at(16, 1), false);
    for _ in 0..180 {
        step_app(&mut app, idle());
        assert_eq!(hold_of(&app, alien), None);
    }
}

fn hugged_mut(app: &mut App) -> bool {
    hugged(app)
}

/// `isOnRoof` of a calm `FacehuggerAI`, and `SetupAvailableGridPoints`.
#[test]
fn calm_crawlers_creep_under_the_ceiling() {
    for kind in [HUGGER, MELTER] {
        // The hero is too far below.
        let mut app = long_hall(14, at(35, 1));
        let start = at(20, 14);
        let alien = hanging(&mut app, kind, start);
        let (mut left, mut right) = (0.0f32, 0.0f32);
        let mut rows = std::collections::BTreeSet::new();
        for _ in 0..60 * 20 {
            step_app(&mut app, idle());
            assert_eq!(hold_of(&app, alien), Some(Hold::Roof));
            let now = feet(&app, alien);
            assert_eq!(now.y, 14.5 * TILE - 12.0);
            let x = now.x - start.x;
            (left, right) = (left.min(x), right.max(x));
            rows.insert(cell(&app, alien).1);
        }
        assert!(left < -20.0 && left > -40.0, "{kind:?} {left}");
        assert!(right > 20.0 && right < 40.0, "{kind:?} {right}");
        assert_eq!(rows.into_iter().collect::<Vec<_>>(), [0, 1]);
    }
}

/// `GetInputDropDownHoldFire` of an `AlienMelterAI`.
#[test]
fn a_melter_drops_on_the_hero_and_bursts() {
    let mut app = long_hall(5, at(10, 1));
    let alien = hanging(&mut app, MELTER, at(10, 5));
    let bursts = |app: &mut App| !app.world().resource::<Messages<AcidExplosion>>().is_empty();
    wait_until(&mut app, "it drops", |app| hold_of(app, alien).is_none());
    assert_eq!(sounds(&app, Sfx::MelterDrop), 1);
    let time = wait_until(&mut app, "it bursts", bursts);
    assert!((10..40).contains(&time), "{time}");
}

/// `hasLitFuse`: on the ground a melter that hunts becomes a ball.
#[test]
fn a_melter_that_comes_down_rolls() {
    let mut app = long_hall(2, at(3, 1));
    let alien = hanging(&mut app, MELTER, at(16, 2));
    wait_until(&mut app, "it hunts", |app| hunts(app, alien));
    // It does not see him any more, but it knows of him.
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    (grid.cells[1][8], grid.cells[2][8]) = (1, 1);
    app.world_mut().get_mut::<MookExtra>(alien).unwrap().hp -= 1;
    step_app(&mut app, idle());
    assert_eq!(hold_of(&app, alien), None, "a blow shakes it off");
    assert!(mook(&app, alien).stun > 0.2);
    wait_until(&mut app, "it curls up", |app| {
        let ex = app.world().get::<MookExtra>(alien).unwrap();
        ex.suicide_armed
    });
    assert!(mook(&app, alien).grounded);
    assert!((10..21).contains(&cell(&app, alien).0));
}

/// `climbStunTime`, and nothing holds one who panics.
#[test]
fn a_blow_and_a_panic_shake_a_climber_off() {
    for panics in [false, true] {
        let mut app = cave(&TOWER, at(12, 8));
        let alien = alien(&mut app, XENOMORPH, at(8, 1), true);
        wait_until(&mut app, "it climbs", |app| feet(app, alien).y > 40.0);
        let mut ex = app.world_mut().get_mut::<MookExtra>(alien).unwrap();
        if panics {
            (ex.panic, ex.panic_dir) = (0.5, -1.0);
        } else {
            ex.hp -= 2;
        }
        let mut free = 0;
        for _ in 0..60 {
            step_app(&mut app, idle());
            free += usize::from(hold_of(&app, alien).is_none());
            if free > 0 && hold_of(&app, alien).is_some() {
                break;
            }
        }
        // 0.1 s, and 0.2 for each point of damage.
        assert!(free >= 29, "{panics}: {free}");
        wait_until(&mut app, "it climbs on", |app| {
            hold_of(app, alien).is_some()
        });
    }
}

/// `thoughtsSincePlayerSeen` and `BecomeIdle`.
#[test]
fn a_climber_gives_up_a_hero_it_can_not_reach() {
    let rows = [
        "################",
        "#..........#...#",
        "#..........#...#",
        "################",
    ];
    let mut app = cave(&rows, at(13, 1));
    let alien = alien(&mut app, XENOMORPH, at(5, 1), true);
    // Seven thoughts, each with several ways to and fro before the wall.
    run_for(&mut app, 3.0, idle());
    assert!(hunts(&app, alien));
    wait_until(&mut app, "it calms down", |app| !hunts(app, alien));
    // `ForgetPlayer`.
    let mut app = long_hall(5, at(3, 1));
    let alien = self::alien(&mut app, XENOMORPH, at(32, 1), false);
    run_for(&mut app, 0.5, idle());
    app.world_mut().write_message(Alert {
        at: at(32, 1),
        reach: Vec2::splat(64.0),
        hero: Some(at(3, 1)),
    });
    wait_until(&mut app, "it is far from its place", |app| {
        feet(app, alien).x < at(20, 1).x
    });
    assert!(hunts(&app, alien));
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    (buffs.lies_in_grass, buffs.has_just_hid) = (true, true);
    step_app(&mut app, idle());
    assert!(!hunts(&app, alien));
    // `Reassess`: it stays there.
    let there = feet(&app, alien).x;
    for _ in 0..60 * 12 {
        step_app(&mut app, idle());
        let way = (feet(&app, alien).x - there).abs();
        assert!(way < 5.0 * TILE, "{way}");
    }
}

/// `RunFacing` of one that hangs.
#[test]
fn a_climber_looks_where_it_runs() {
    let mut app = long_hall(2, at(30, 1));
    let alien = hanging(&mut app, HUGGER, at(12, 2));
    assert_eq!(mook(&app, alien).facing, -1.0);
    app.world_mut().write_message(Alert {
        at: at(12, 2),
        reach: Vec2::splat(64.0),
        hero: Some(at(30, 1)),
    });
    wait_until(&mut app, "it runs", |app| feet(app, alien).x > at(13, 1).x);
    app.world_mut().get_mut::<Mook>(alien).unwrap().facing = -1.0;
    step_app(&mut app, idle());
    assert_eq!(hold_of(&app, alien), Some(Hold::Roof));
    assert_eq!(mook(&app, alien).facing, 1.0);
    // `Reassess`: calm again, it does not go back.
    wait_until(&mut app, "it is there", |app| {
        feet(app, alien).x > at(18, 1).x
    });
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    (buffs.lies_in_grass, buffs.has_just_hid) = (true, true);
    for _ in 0..60 * 8 {
        step_app(&mut app, idle());
        assert!(!hunts(&app, alien));
        let way = (feet(&app, alien).x - at(18, 1).x).abs();
        assert!(way < 2.5 * TILE, "{way}");
    }
}

/// `Launch`: whom an egg throws out does not think before it is on the ground, and
/// a leaping one does not catch hold of a wall.
#[test]
fn a_flying_facehugger_only_flies() {
    for alerted in [false, true] {
        let mut app = cave(&TOWER, at(3, 6));
        let alien = alien(&mut app, HUGGER, at(9, 6), alerted);
        app.world_mut().entity_mut(alien).insert(Leap::launched());
        for _ in 0..20 {
            step_app(&mut app, idle());
            assert_eq!(hunts(&app, alien), alerted);
            assert_eq!(hold_of(&app, alien), None, "{alerted}");
        }
    }
}

/// `Map.AlertNearbyMooks`.
#[test]
fn an_alarm_sends_a_climber_to_the_hero() {
    let mut app = cave(&TOWER, at(17, 1));
    let alien = alien(&mut app, XENOMORPH, at(5, 1), false);
    run_for(&mut app, 0.3, idle());
    assert!(!hunts(&app, alien));
    app.world_mut().write_message(Alert {
        at: at(5, 1),
        reach: Vec2::splat(64.0),
        hero: Some(at(17, 1)),
    });
    wait_until(&mut app, "it hunts", |app| hunts(app, alien));
    wait_until(&mut app, "it climbs", |app| hold_of(app, alien).is_some());
}

/// `DisableWhenOffCamera`.
#[test]
fn a_climber_far_from_the_camera_sleeps() {
    let mut app = long_hall(5, at(35, 1));
    let alien = hanging(&mut app, HUGGER, at(4, 5));
    let far = (ParallaxCamera, Transform::from_xyz(1200.0, 50.0, 0.0));
    let camera = app.world_mut().spawn(far).id();
    let start = feet(&app, alien);
    run_for(&mut app, 3.0, idle());
    assert_eq!(feet(&app, alien), start);
    app.world_mut().despawn(camera);
    wait_until(&mut app, "it creeps", |app| {
        feet(app, alien).distance(start) > 5.0
    });
}

/// `PerformMediumRangeAttack`: a lunge follows a leap that is less than 1.5 s
/// ago, and `fire` takes hold.
#[test]
fn a_facehugger_beside_the_hero_takes_hold_before_it_leaps() {
    let mut app = long_hall(5, at(3, 1));
    let alien = alien(&mut app, HUGGER, at(3, 1) + Vec2::X * 10.0, false);
    wait_until(&mut app, "it winds up", |app| {
        app.world().get::<Leap>(alien).is_some()
    });
    let time = wait_until(&mut app, "it takes hold", hugged_mut);
    assert!((28..=32).contains(&time), "{time}");
}

/// `InitialSetup`.
#[test]
fn one_placed_near_a_ceiling_hangs() {
    let shaft = [
        "####", //
        "#..#", "#..#", "#..#", "#..#", "#..#", "####",
    ];
    let low = ["####", "#..#", "####"];
    for (rows, feet, hangs) in [
        (&shaft[..], 5.5 * TILE - 17.0, true),
        (&shaft, 5.5 * TILE - 30.0, false),
        (&low, 8.0, false),
    ] {
        let mut app = cave(rows, at(2, 1));
        let feet = Vec2::new(TILE, feet);
        let alien = alien(&mut app, HUGGER, feet, false);
        let world = app.world_mut();
        world.resource_scope(|world, grid: Mut<TerrainGrid>| {
            cling(&mut world.commands(), &grid, alien, feet);
        });
        world.flush();
        assert_eq!(hold_of(&app, alien).is_some(), hangs, "{feet}");
    }
}

/// `Alien.FallDamage` only makes them wait.
#[test]
fn a_fall_does_not_hurt_a_climber() {
    let rows = [&["####"][..], &["#..#"; 24], &["####"]].concat();
    for kind in [HUGGER, XENOMORPH, MELTER] {
        let mut app = cave(&rows, at(2, 1));
        place_hero(&mut app, Vec2::new(-500.0, 0.0));
        let alien = alien(&mut app, kind, at(1, 22), false);
        wait_until(&mut app, "it falls", |app| mook(app, alien).vel.y < -300.0);
        wait_until(&mut app, "it lands", |app| mook(app, alien).grounded);
        run_for(&mut app, 0.2, idle());
        assert!(mook(&app, alien).alive, "{kind:?}");
    }
}

/// `AnimateActualIdleFrames` and `AnimateActualUnawareRunningFrames`.
#[test]
fn a_calm_climber_rests_and_runs() {
    let rows = [
        "############################",
        "#.....................#....#",
        "#.....................#....#",
        "#.....................#....#",
        "############################",
    ];
    for (kind, rest, cols, rate) in [
        (XENOMORPH, 19..26, 12, 0.045),
        (HUGGER, 0..1, 8, 0.033),
        (MELTER, 0..1, 8, 0.033),
    ] {
        let mut app = cave(&rows, at(25, 1));
        let alien = alien(&mut app, kind, at(11, 1), false);
        let mut rests = std::collections::BTreeSet::new();
        // The frames of the run while its speed stays the same.
        let mut run: Vec<usize> = vec![];
        let mut runs = 0;
        for _ in 0..60 * 20 {
            let before = mook(&app, alien).vel.x;
            step_app(&mut app, idle());
            assert!(!hunts(&app, alien));
            let (col, row) = cell(&app, alien);
            let vel = mook(&app, alien).vel.x;
            if vel.abs() <= 5.0 {
                assert_eq!(row, 0, "{kind:?}");
                rests.insert(col);
                run.clear();
                continue;
            }
            assert_eq!(row, 1, "{kind:?}");
            if vel != before {
                run.clear();
            }
            run.push(col);
            if run.len() == 13 {
                let steps = (run[12] + cols - run[0]) % cols;
                let expected = 12.0 / 60.0 / rate;
                assert!((steps as f32 - expected).abs() <= 1.0, "{kind:?}: {run:?}");
                runs += 1;
                run.clear();
            }
        }
        assert!(runs > 2, "{kind:?}: {runs}");
        assert_eq!(
            rests.into_iter().collect::<Vec<_>>(),
            rest.collect::<Vec<_>>()
        );
    }
}

/// `AlienFaceHugger.Jump` and `AnimateActualJumpingFrames`.
#[test]
fn a_small_alien_begins_its_jump_anew() {
    let mut late = 0;
    for col in 12..18 {
        let mut app = long_hall(2, at(3, 1));
        let alien = alien(&mut app, HUGGER, at(col, 1), true);
        let mut last = 0;
        while mook(&app, alien).grounded || mook(&app, alien).vel.y == 0.0 {
            last = cell(&app, alien).0;
            step_app(&mut app, idle());
        }
        assert_eq!(cell(&app, alien), (0, 2), "after {last}");
        late += usize::from(last > 1);
    }
    assert!(late > 0);
    // Then it stretches, and stays so until it lands.
    let mut app = long_hall(12, at(35, 1));
    let alien = alien(&mut app, HUGGER, at(4, 12), false);
    wait_until(&mut app, "it falls", |app| !mook(app, alien).grounded);
    let mut cols = vec![];
    while !mook(&app, alien).grounded {
        cols.push(cell(&app, alien).0);
        step_app(&mut app, idle());
        assert!(cols.len() < 200);
    }
    cols.dedup();
    assert_eq!(cols, [0, 1, 2, 3, 4, 5, 6, 7]);
}

/// `headHeight` of an `AlienClimber`.
#[test]
fn climbers_fit_into_low_tunnels() {
    let rows = [
        "####################",
        "#....##########....#",
        "#..................#",
        "####################",
    ];
    for kind in [HUGGER, XENOMORPH] {
        let mut app = cave(&rows, at(17, 1));
        let hunter = alien(&mut app, kind, at(3, 1), true);
        let calm = alien(&mut app, kind, at(8, 1), false);
        run_for(&mut app, 0.1, idle());
        assert_eq!(feet(&app, calm).y, at(8, 1).y, "{kind:?}");
        wait_until(&mut app, "it gets through", |app| {
            feet(app, hunter).x > at(14, 1).x
        });
    }
}

/// `hasLitFuse` needs the ground.
#[test]
fn a_falling_melter_does_not_turn_to_the_hero() {
    let mut app = long_hall(8, at(35, 1));
    let alien = alien(&mut app, MELTER, at(6, 6), false);
    wait_until(&mut app, "it falls", |app| !mook(app, alien).grounded);
    let mut falls = 0;
    while !mook(&app, alien).grounded {
        assert_eq!(mook(&app, alien).facing, -1.0);
        assert!(!app.world().get::<MookExtra>(alien).unwrap().suicide_armed);
        let behind = feet(&app, alien) + Vec2::X * 4.0 * TILE;
        place_hero(&mut app, behind);
        step_app(&mut app, idle());
        falls += 1;
    }
    assert!(falls > 10);
}
