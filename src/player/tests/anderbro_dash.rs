//! The air dash of Anderbro (`Nebro`, `TestVanDammeAnim.Airdash`).

use super::acrobatics::{body_cell, gun_visible, jump};
use super::bros::press_melee;
use super::sprint::{dash, track};
use super::wall_attacks::{WALL_COL, slide, wall_app};
use super::*;

const LEFT: Vec2 = Vec2::NEG_X;
const RIGHT: Vec2 = Vec2::X;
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

fn direction(app: &App) -> AirDashDir {
    buffs(app).anderbro_airdash_dir
}

/// Anderbro high above the floor of a long track.
fn airborne() -> App {
    let mut app = track(14);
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

/// Speed of the hero in every frame until the dash ends.
fn dash_speeds(app: &mut App) -> Vec<Vec2> {
    let mut speeds = Vec::new();
    while direction(app) != AirDashDir::None {
        step_app(app, PlayerInput::default());
        speeds.push(player_full(app).0.vel);
        assert!(speeds.len() < 200, "the dash never ends");
    }
    speeds
}

#[test]
fn melee_with_a_direction_dashes_from_the_ground() {
    // `CanAirDash` holds while `CanTouchGround`.
    for (input, dir) in [
        (LEFT, AirDashDir::Left),
        (RIGHT, AirDashDir::Right),
        (UP, AirDashDir::Up),
        (DOWN, AirDashDir::Down),
    ] {
        let mut app = track(14);
        step_app(&mut app, melee(input));
        assert_eq!(direction(&app), dir);
        assert!(!buffs(&app).rambro_knife_active, "{dir:?}");
    }
    let mut app = track(14);
    step_app(&mut app, press_melee());
    assert_eq!(direction(&app), AirDashDir::None);
    assert!(buffs(&app).rambro_knife_active);
}

#[test]
fn a_side_dash_leans_back_before_it_flies() {
    // `defaultAirdashDelay = 0.15` at 50 px/s backwards, then
    // `airdashMaxTime = 0.3` at 2.3 times the running speed.
    for (input, sign) in [(LEFT, -1.0), (RIGHT, 1.0)] {
        for mut app in [track(14), airborne()] {
            step_app(&mut app, melee(input));
            let speeds = dash_speeds(&mut app);
            let back = speeds.iter().filter(|v| v.x * sign == -50.0).count();
            let flight = speeds
                .iter()
                .filter(|v| (v.x * sign - 122.0 * 2.3).abs() < 0.1)
                .count();
            assert!((8..=10).contains(&back), "{back} frames back");
            assert!((16..=18).contains(&flight), "{flight} frames of flight");
            assert!((26..=28).contains(&speeds.len()), "0.45 s in all");
            assert!(speeds.iter().all(|v| v.y == 0.0));
            assert_eq!(speeds.last().unwrap().x * sign, 122.0, "`Clamp(xI, speed)`");
        }
    }
}

#[test]
fn a_dash_up_ends_in_a_normal_rise() {
    // `airdashMaxTime * 0.8`, then `yI = jumpForce * 0.8`.
    let mut app = airborne();
    step_app(&mut app, melee(UP));
    let speeds = dash_speeds(&mut app);
    let rise = speeds.iter().filter(|v| v.y == 260.0 * 1.5).count();
    assert!((12..=15).contains(&rise), "{rise} frames");
    assert_eq!(speeds.last().unwrap().y, 260.0 * 0.8);
}

#[test]
fn a_side_goes_before_down_and_up() {
    // `Airdash`: right, left, down, up; a used direction is skipped in the air.
    for (move_y, second) in [(1.0, AirDashDir::Up), (-1.0, AirDashDir::Down)] {
        let mut app = airborne();
        let input = Vec2::new(1.0, move_y);
        step_app(&mut app, melee(input));
        assert_eq!(direction(&app), AirDashDir::Right);
        step_app(&mut app, held(input));
        step_app(&mut app, melee(input));
        assert_eq!(direction(&app), second);
    }
}

#[test]
fn every_direction_works_once_in_the_air() {
    let mut app = airborne();
    for input in [RIGHT, LEFT, UP] {
        step_app(&mut app, melee(input));
        assert_ne!(direction(&app), AirDashDir::None, "{input:?}");
        dash_speeds(&mut app);
        step_app(&mut app, melee(input));
        assert_eq!(direction(&app), AirDashDir::None, "{input:?}");
        step_app(&mut app, held(input));
    }
    // Above the ground there is no limit.
    let mut app = track(14);
    for _ in 0..3 {
        step_app(&mut app, melee(RIGHT));
        assert_eq!(direction(&app), AirDashDir::Right);
        run_for(&mut app, 0.3, held(RIGHT));
    }
}

#[test]
fn a_dash_out_of_a_dash_does_not_lean_back() {
    // `AirDashLeft` with `airdashTime > 0`.
    let mut app = airborne();
    step_app(&mut app, melee(RIGHT));
    run_for(&mut app, 0.25, held(RIGHT));
    step_app(&mut app, melee(LEFT));
    assert!((player_full(&mut app).0.vel.x + 122.0 * 2.3).abs() < 0.1);
    let flight = dash_speeds(&mut app).len();
    assert!((16..=19).contains(&flight), "{flight} frames");
}

#[test]
fn the_slam_starts_with_a_hop() {
    // `AirDashDown`: `yI = jumpForce * 0.8`.
    for (start, press) in [
        (track(14), melee(DOWN)),
        (
            track(14),
            PlayerInput {
                move_y: -1.0,
                ..dash(0.0)
            },
        ),
        (airborne(), melee(DOWN)),
    ] {
        let mut app = start;
        let y = player_state(&mut app).0.y;
        step_app(&mut app, press);
        let mut top = y;
        let mut fastest: f32 = 0.0;
        for _ in 0..90 {
            if direction(&app) == AirDashDir::None {
                break;
            }
            step_app(&mut app, PlayerInput::default());
            top = top.max(player_state(&mut app).0.y);
            fastest = fastest.min(player_full(&mut app).0.vel.y);
        }
        assert!((10.0..30.0).contains(&(top - y)), "hop of {} px", top - y);
        assert!(fastest >= -500.0, "`maxFallSpeed * 1.25`");
        assert!(player_state(&mut app).1);
        assert!(buffs(&app).anderbro_stamp_timer > 0.3, "the stamp pose");
    }
}

#[test]
fn only_the_lean_back_protects_a_side_dash() {
    // `SetInvulnerable(airDashDelay + 0.02)`.
    let mut app = airborne();
    let world = app.world_mut();
    let hero = world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .unwrap();
    app.world_mut().get_mut::<PlayerLife>(hero).unwrap().invuln = 0.0;
    step_app(&mut app, melee(RIGHT));
    let left = app.world().get::<PlayerLife>(hero).unwrap().invuln;
    assert!((0.14..=0.17).contains(&left), "{left} s");
    assert!(!buffs(&app).is_invulnerable());
}

#[test]
fn every_dash_has_its_own_frames() {
    // `AnimateAirdash`, row 7. Only `Up` and the dive call `DeactivateGun`.
    for (input, wait, columns, hands) in [
        (RIGHT, 0.05, 13..16, true),
        (RIGHT, 0.25, 0..3, true),
        (UP, 0.05, 10..13, false),
        (DOWN, 0.4, 3..6, false),
    ] {
        let mut app = airborne();
        step_app(&mut app, melee(input));
        run_for(&mut app, wait, held(input));
        let (column, row) = body_cell(&mut app);
        assert!(
            row == 7 && columns.contains(&column),
            "({column}, {row}) after {wait} s of {input:?}"
        );
        assert_eq!(gun_visible(&mut app), hands, "{input:?}");
    }
}

#[test]
fn the_direction_to_the_wall_wins_over_up() {
    // `HitRightWall`: the dash ends in a blast.
    let mut app = wall_app(14);
    step_app(&mut app, melee(Vec2::ONE));
    assert_eq!(direction(&app), AirDashDir::Right);
    run_for(&mut app, 0.3, slide());
    assert_eq!(direction(&app), AirDashDir::None);
    let hp = &app.world().resource::<TerrainHealth>().hp;
    assert!((1..=8).any(|row| hp[row][WALL_COL] < 100), "no blast");
}

/// Drift of every `AirDashPoof` raised by `input` in the next `seconds`.
fn poofs(app: &mut App, seconds: f32, input: PlayerInput) -> Vec<Vec2> {
    let mut seen = Vec::new();
    for i in 0..(seconds * 60.0).round() as usize {
        let press = PlayerInput {
            melee_just_pressed: i == 0 && input.melee_just_pressed,
            ..input
        };
        step_app(app, press);
        let mut messages = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        seen.extend(messages.drain().filter_map(|ev| match ev {
            VfxEvent::AirDashPoof { vel, .. } => Some(vel),
            _ => None,
        }));
    }
    seen
}

#[test]
fn a_dash_starts_with_a_poof() {
    // `RunRightAirDash` and `RunLeftAirDash` share one velocity.
    for (input, wait, vel) in [
        (RIGHT, 0.2, RIGHT),
        (LEFT, 0.2, RIGHT),
        (UP, 0.1, DOWN),
        (DOWN, 0.35, UP),
    ] {
        let mut app = airborne();
        assert_eq!(poofs(&mut app, wait, melee(input)), [vel * 100.0]);
    }
    // `AirDashLeft` and `AirDashRight` out of another dash.
    for (first, second) in [(LEFT, RIGHT), (RIGHT, LEFT)] {
        let mut app = airborne();
        poofs(&mut app, 0.25, melee(first));
        assert_eq!(poofs(&mut app, 0.1, melee(second)), [second * -100.0]);
    }
}

#[test]
fn a_trail_is_a_pale_copy_of_the_body() {
    // `HeroFaderSprite`: white, `fadeM = 0.25`, `maxLife = 0.3`;
    // `BroLee.CreateFaderTrailInstance` sets both to 0.15.
    let fire = PlayerInput {
        fire_just_pressed: true,
        ..held(RIGHT)
    };
    let special = PlayerInput {
        special_just_pressed: true,
        ..default()
    };
    for (id, press, alpha, life) in [
        (14, melee(RIGHT), 0.25, 0.3),
        (6, special, 0.25, 0.3),
        (34, fire, 0.15, 0.15),
    ] {
        let mut app = track(id);
        step_app(&mut app, press);
        // Shades of every ghost from its first frame to the last one.
        let mut ghosts = std::collections::BTreeMap::<Entity, Vec<LinearRgba>>::new();
        for _ in 0..120 {
            let world = app.world_mut();
            let mut query = world.query_filtered::<(Entity, &Sprite), With<BradeAfterimage>>();
            for (ghost, sprite) in query.iter(world) {
                ghosts
                    .entry(ghost)
                    .or_default()
                    .push(sprite.color.to_linear());
            }
            step_app(&mut app, PlayerInput::default());
        }
        assert!(!ghosts.is_empty(), "bro {id}");
        for shades in ghosts.values() {
            for (frame, shade) in shades.iter().enumerate() {
                let left = 1.0 - frame as f32 / 60.0 / life;
                assert_eq!(shade.with_alpha(1.0), LinearRgba::WHITE, "bro {id}");
                assert!(
                    (shade.alpha - alpha * left).abs() < 0.03,
                    "bro {id}: {shade:?}"
                );
            }
            let frames = (life * 60.0) as usize;
            assert!(
                (frames - 1..=frames + 1).contains(&shades.len()),
                "bro {id}"
            );
        }
    }
}
