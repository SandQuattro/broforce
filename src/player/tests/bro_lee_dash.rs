//! The air dash of Bro Lee (`BroLee.PressHighFiveMelee`, `TestVanDammeAnim.Airdash`).

use super::acrobatics::jump;
use super::sprint::track;
use super::*;
use crate::player::bros::broc_snipes::AttackDir;

const RIGHT: Vec2 = Vec2::X;
const LEFT: Vec2 = Vec2::NEG_X;
const UP: Vec2 = Vec2::Y;
const DOWN: Vec2 = Vec2::NEG_Y;

fn held(directions: Vec2) -> PlayerInput {
    PlayerInput {
        move_x: directions.x,
        move_y: directions.y,
        ..default()
    }
}

fn melee(directions: Vec2) -> PlayerInput {
    PlayerInput {
        melee_just_pressed: true,
        ..held(directions)
    }
}

/// Direction of the running dash as a unit vector.
fn direction(app: &App) -> Option<Vec2> {
    let dash = &buffs(app).bro_lee.airdash;
    dash.dir.map(|dir| match dir {
        AttackDir::Up => UP,
        AttackDir::Down => DOWN,
        _ if dash.left => LEFT,
        _ => RIGHT,
    })
}

/// Bro Lee high above the floor of a long track.
fn airborne() -> App {
    let mut app = track(34);
    run_for(&mut app, 0.1, jump(0.0));
    let world = app.world_mut();
    world
        .query_filtered::<&mut Transform, With<Player>>()
        .single_mut(world)
        .unwrap()
        .translation
        .y += 60.0;
    app
}

#[test]
fn melee_with_a_direction_dashes_from_the_ground() {
    // `CanAirDash` holds while `CanTouchGround`.
    for dir in [LEFT, RIGHT, UP, DOWN] {
        let mut app = track(34);
        step_app(&mut app, melee(dir));
        assert_eq!(direction(&app), Some(dir));
        assert!(!buffs(&app).rambro_knife_active, "{dir:?}");
    }
    let mut app = track(34);
    step_app(&mut app, melee(Vec2::ZERO));
    assert_eq!(direction(&app), None);
    assert!(buffs(&app).rambro_knife_active);
}

#[test]
fn a_side_dash_skims_the_floor() {
    // `ConstrainToFloor` does not call `Land` during a side dash.
    let mut app = track(34);
    let start = player_state(&mut app).0;
    step_app(&mut app, melee(RIGHT));
    let (mut back, mut flight) = (0, 0);
    while direction(&app).is_some() {
        step_app(&mut app, PlayerInput::default());
        let (player, ..) = player_full(&mut app);
        back += i32::from(player.vel.x == -50.0);
        flight += i32::from((player.vel.x - 120.0 * 2.3).abs() < 0.1);
        assert!(back + flight < 60, "the dash never ends");
    }
    // `defaultAirdashDelay = 0.075`, `airdashMaxTime = 0.225`.
    assert!((3..=6).contains(&back), "{back} frames back");
    assert!((12..=15).contains(&flight), "{flight} frames of flight");
    let end = player_state(&mut app).0;
    assert!((50.0..=70.0).contains(&(end.x - start.x)), "{start} {end}");
    assert_eq!(end.y, start.y);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(player_state(&mut app).1, "he stands again");
}

#[test]
fn a_side_goes_before_down_and_up() {
    // `Airdash`: right, left, down, up; a used direction is skipped in the air.
    for vertical in [UP, DOWN] {
        for side in [RIGHT, LEFT] {
            let mut app = airborne();
            step_app(&mut app, melee(side + vertical));
            assert_eq!(direction(&app), Some(side));
            step_app(&mut app, held(side + vertical));
            step_app(&mut app, melee(side + vertical));
            assert_eq!(direction(&app), Some(vertical));
        }
    }
}

#[test]
fn a_side_dash_gives_the_dive_back() {
    // `AirDashRight`: `airdashDownAvailable = true`.
    let mut app = airborne();
    for dir in [DOWN, RIGHT, DOWN] {
        step_app(&mut app, melee(dir));
        assert_eq!(direction(&app), Some(dir));
        step_app(&mut app, held(dir));
    }
}

#[test]
fn only_a_side_dash_repeats_above_the_floor() {
    // `Airdash` asks for `airdashUpAvailable` and `airdashDownAvailable`, too.
    for (dir, repeats) in [(RIGHT, true), (LEFT, true), (UP, false), (DOWN, false)] {
        let mut app = track(34);
        step_app(&mut app, melee(RIGHT));
        let world = app.world_mut();
        world
            .resource_mut::<ActiveSpecialBuffs>()
            .bro_lee
            .airdash
            .used = [true; 4];
        step_app(&mut app, melee(dir));
        let expected = if repeats { dir } else { RIGHT };
        assert_eq!(direction(&app), Some(expected), "{dir:?}");
    }
}

/// Drift of every `AirDashPoof` and number of dash sounds after `press`.
fn blast(app: &mut App, seconds: f32, press: PlayerInput) -> (Vec<Vec2>, usize) {
    let (mut poofs, mut sounds) = (Vec::new(), 0);
    for i in 0..(seconds * 60.0).round() as usize {
        let input = PlayerInput {
            melee_just_pressed: i == 0,
            ..press
        };
        step_app(app, input);
        let world = app.world_mut();
        let mut events = world.resource_mut::<Messages<VfxEvent>>();
        poofs.extend(events.drain().filter_map(|ev| match ev {
            VfxEvent::AirDashPoof { vel, .. } => Some(vel),
            _ => None,
        }));
        let mut played = world.resource_mut::<Messages<Sfx>>();
        sounds += played.drain().filter(|&s| s == Sfx::BroSpecial).count();
    }
    (poofs, sounds)
}

#[test]
fn a_dash_starts_with_a_poof_and_the_dash_sound() {
    // `CreateAirDashPoofEffect` and `PlayAidDashSound`.
    for (press, wait, vel) in [
        (RIGHT, 0.15, RIGHT),
        (LEFT, 0.15, RIGHT),
        (UP, 0.1, DOWN),
        (DOWN, 0.35, UP),
    ] {
        let mut app = airborne();
        assert_eq!(blast(&mut app, wait, melee(press)), (vec![vel * 100.0], 1));
    }
    // `AirDashLeft` and `AirDashRight` out of another dash.
    for (first, second) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
        let mut app = airborne();
        blast(&mut app, 0.2, melee(first));
        assert_eq!(
            blast(&mut app, 0.1, melee(second)),
            (vec![second * -100.0], 1)
        );
    }
}
