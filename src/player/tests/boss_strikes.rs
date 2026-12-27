//! The blows of the heroes at the vehicles, the machines and the bosses, in the
//! order in which the game runs its systems.

use super::explosive_shots::target;
use super::*;
use crate::boss_strikes::strike_bulks;
use crate::bosses::*;
use crate::enemies::*;
use crate::final_bosses::{FinalBoss, update_final_bosses};
use crate::trucks::MookTruck;

const AT: Vec2 = Vec2::new(200.0, 100.0);

pub(super) fn arena(name: &str) -> (App, Entity) {
    let mut app = bro_app(0);
    app.init_resource::<PilotedMech>();
    let early = (
        update_vehicles_and_bosses,
        strike_bulks(),
        update_tanks_and_ziplines,
    )
        .chain();
    let late = (
        update_elevators_alarms_and_turrets,
        update_pilotable_mechs,
        update_sandworm_and_mammoth_bosses,
        update_final_bosses,
    )
        .chain();
    app.add_systems(
        Update,
        early
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    app.add_systems(Update, late.after(update_bullets));
    let target = target(&mut app, name);
    (app, target)
}

pub(super) fn hp(app: &App, target: Entity) -> i32 {
    let e = app.world().entity(target);
    None.or(e.get::<MookTruck>().map(|t| t.hp))
        .or(e.get::<Terrorcopter>().map(|t| t.hp))
        .or(e.get::<MookTank>().map(|t| t.hp))
        .or(e.get::<AlarmEntity>().map(|t| t.hp))
        .or(e.get::<WallOfGunsTurret>().map(|t| t.hp))
        .or(e.get::<MookMech>().map(|t| t.hp))
        .or(e.get::<AlienSandwormBoss>().map(|t| t.hp))
        .or(e.get::<FinalBoss>().map(|t| t.hp))
        .unwrap()
}

fn strike(app: &mut App, center: Vec2) {
    let mut commands = app.world_mut().commands();
    let (half, force) = (Vec2::new(14.0, 24.0), Vec2::ZERO);
    crate::player::bros::spawn_strike(&mut commands, "test", center, half, 4, 1, force);
    app.world_mut().flush();
}

#[test]
fn a_strike_hurts_every_machine_and_boss_once() {
    for (name, half) in [
        ("truck", 33.0),
        ("terrorcopter", 36.0),
        ("tank", 30.0),
        ("alarm", 18.0),
        ("turret", 28.0),
        ("mech", 20.0),
        ("sandworm", 36.0),
        ("goliath", 50.0),
    ] {
        // Its box reaches 14 px further than its middle.
        for (gap, left) in [(-half, 86), (10.0, 86), (18.0, 90)] {
            let (mut app, target) = arena(name);
            strike(&mut app, AT - Vec2::new(half + gap, 0.0));
            step_app(&mut app, PlayerInput::default());
            let struck: Vec<_> = (app.world().resource::<StrikeHits>().hits.iter())
                .map(|hit| (hit.tag, hit.target))
                .collect();
            let expected = if left < 90 {
                vec![("test", target)]
            } else {
                vec![]
            };
            assert_eq!(struck, expected, "{name}, {gap} px off");
            for _ in 0..3 {
                step_app(&mut app, PlayerInput::default());
            }
            assert_eq!(hp(&app, target), left, "{name}, {gap} px off");
        }
    }
}

/// The strikes of grenades and cars come after the turn of the shots.
#[test]
fn a_late_strike_hurts_a_boss_once() {
    let (mut app, target) = arena("goliath");
    let late = |mut commands: Commands, mut done: Local<bool>| {
        if !std::mem::replace(&mut *done, true) {
            let (half, force) = (Vec2::splat(8.0), Vec2::ZERO);
            crate::player::bros::spawn_strike(&mut commands, "late", AT, half, 4, 1, force);
        }
    };
    let turn = late.after(update_bullets).before(update_final_bosses);
    app.add_systems(Update, turn);
    for _ in 0..4 {
        step_app(&mut app, PlayerInput::default());
    }
    assert_eq!(hp(&app, target), 86);
}

#[test]
fn a_blow_that_kills_the_pilot_leaves_an_empty_mech() {
    let (mut app, target) = arena("mech");
    app.world_mut().get_mut::<MookMech>(target).unwrap().hp = 3;
    strike(&mut app, AT);
    step_app(&mut app, PlayerInput::default());
    let mech = app.world().get::<MookMech>(target).unwrap();
    assert_eq!((mech.state, mech.hp), (MechState::Empty, 35));
}
