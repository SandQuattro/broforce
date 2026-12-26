//! The dash of every bro (`StartDashing`, `CheckDashing`, `BroBase.Update`).

use super::acrobatics::{body_cell, jump, land, run};
use super::*;
use crate::vfx::DustKind;

/// `dashSpeedM`.
const DASH: f32 = 1.33;

fn speed(id: usize) -> f32 {
    bro_defs::by_id(id).unwrap().speed
}

/// Direction and the dash button.
pub(super) fn dash(dir: f32) -> PlayerInput {
    PlayerInput {
        dash_held: true,
        ..run(dir)
    }
}

/// A standing bro on a floor that is long enough for a whole sprint.
pub(super) fn track(id: usize) -> App {
    let mut app = bro_app(id);
    let mut grid = TerrainGrid {
        width: 120,
        height: 9,
        cells: vec![vec![0; 120]; 9],
        back: vec![vec![0; 120]; 9],
        ..default()
    };
    grid.cells[0].fill(2);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    watch(&mut app, 0.3, PlayerInput::default());
    app
}

/// What the dash showed and played.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    /// `flip` of every dash puff.
    puffs: Vec<bool>,
    strides: usize,
    sounds: usize,
    sweat: usize,
}

fn drain(app: &mut App, seen: &mut Seen) {
    let world = app.world_mut();
    for ev in world.resource_mut::<Messages<VfxEvent>>().drain() {
        match ev {
            VfxEvent::Dust { kind, flip, .. } => match kind {
                DustKind::Dash => seen.puffs.push(flip),
                DustKind::Foot => seen.strides += 1,
                _ => {}
            },
            VfxEvent::Sweat { .. } => seen.sweat += 1,
            _ => {}
        }
    }
    for sound in world.resource_mut::<Messages<Sfx>>().drain() {
        seen.sounds += usize::from(sound == Sfx::BroDash);
    }
}

/// [`run_for`] that collects the messages of every frame.
fn watch(app: &mut App, seconds: f32, input: PlayerInput) -> Seen {
    let mut seen = Seen::default();
    for i in 0..(seconds * 60.0).round() as usize {
        let held = PlayerInput {
            jump_just_pressed: false,
            jump_button_just_pressed: false,
            ..input
        };
        step_app(app, if i == 0 { input } else { held });
        drain(app, &mut seen);
    }
    seen
}

/// Presses the direction for two frames, releases it, and presses it again so
/// that the presses are `gap` seconds apart.
fn double_tap(app: &mut App, dir: f32, gap: f32) -> Seen {
    watch(app, 2.0 / 60.0, run(dir));
    watch(app, gap - 2.0 / 60.0, PlayerInput::default());
    watch(app, 1.0 / 60.0, run(dir))
}

fn action(app: &mut App) -> Action {
    player_full(app).0.action
}

fn vel_x(app: &mut App) -> f32 {
    player_full(app).0.vel.x
}

#[test]
fn a_double_tap_starts_a_sprint() {
    for dir in [1.0, -1.0] {
        let mut app = track(0);
        let seen = double_tap(&mut app, dir, 0.1);
        assert_eq!((seen.puffs, seen.sounds), (vec![dir < 0.0], 1));
        let seen = watch(&mut app, 0.4, run(dir));
        assert_eq!((seen.puffs, seen.sounds), (vec![], 0));
        assert_eq!(action(&mut app), Action::Sprint);
        assert!((vel_x(&mut app) - dir * speed(0) * DASH).abs() < 0.01);
        assert_eq!(body_cell(&mut app).1, 3);
    }
}

#[test]
fn two_slow_taps_or_taps_in_opposite_directions_only_run() {
    let mut app = track(0);
    double_tap(&mut app, 1.0, 0.36);
    let mut turned = track(0);
    run_for(&mut turned, 0.1, run(-1.0));
    step_app(&mut turned, run(1.0));
    for app in [&mut app, &mut turned] {
        let seen = watch(app, 0.4, run(1.0));
        assert_eq!((seen.puffs, seen.sounds), (vec![], 0));
        assert_eq!(action(app), Action::Run);
        assert_eq!(vel_x(app), speed(0));
    }
}

#[test]
fn the_dash_button_sprints_until_it_is_released() {
    let mut app = track(0);
    // From a standstill the puff keeps its own direction.
    let seen = watch(&mut app, 0.4, dash(-1.0));
    assert_eq!((seen.puffs, seen.sounds), (vec![false], 1));
    assert_eq!(action(&mut app), Action::Sprint);
    assert!((vel_x(&mut app) + speed(0) * DASH).abs() < 0.01);
    step_app(&mut app, run(-1.0));
    assert_eq!(action(&mut app), Action::Run);
    assert_eq!(vel_x(&mut app), -speed(0));

    let mut idle = track(0);
    let held = PlayerInput {
        dash_held: true,
        ..Default::default()
    };
    assert_eq!(watch(&mut idle, 0.2, held), Seen::default());
    assert_eq!(action(&mut idle), Action::Idle);
}

#[test]
fn a_sprint_gains_speed_twice_as_fast() {
    let gain = |input: PlayerInput| {
        let mut app = track(0);
        run_for(&mut app, 0.1, input);
        let from = vel_x(&mut app);
        run_for(&mut app, 0.1, input);
        vel_x(&mut app) - from
    };
    let (walk, sprint) = (gain(run(1.0)), gain(dash(1.0)));
    assert!((sprint - 2.0 * walk).abs() < 0.01, "{walk} {sprint}");
}

#[test]
fn letting_go_of_the_direction_ends_the_sprint() {
    let mut app = track(0);
    double_tap(&mut app, 1.0, 0.3);
    run_for(&mut app, 0.5, run(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, run(1.0));
    run_for(&mut app, 0.3, run(1.0));
    assert_eq!(action(&mut app), Action::Run);
    assert_eq!(vel_x(&mut app), speed(0));
}

#[test]
fn strides_of_a_sprint_raise_foot_dust() {
    let mut app = track(0);
    watch(&mut app, 0.3, dash(1.0));
    let strides = Seen {
        strides: 4,
        ..Default::default()
    };
    assert_eq!(watch(&mut app, 0.4, dash(1.0)), strides);
}

#[test]
fn a_dash_in_the_air_waits_for_the_landing() {
    let mut app = track(0);
    run_for(&mut app, 0.1, jump(0.0));
    // The second press is still in the air.
    let mut seen = double_tap(&mut app, 1.0, 0.1);
    assert!(!player_full(&mut app).0.grounded);
    while !player_full(&mut app).0.grounded {
        assert_eq!((seen.puffs, seen.sounds), (vec![], 0));
        assert!(vel_x(&mut app) <= speed(0));
        seen = watch(&mut app, 1.0 / 60.0, run(1.0));
    }
    assert_eq!((seen.puffs, seen.sounds), (vec![false], 1));
    run_for(&mut app, 0.3, run(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
}

#[test]
fn a_sprinter_keeps_the_speed_in_a_jump_and_lands_in_a_new_puff() {
    let mut app = track(0);
    run_for(&mut app, 0.5, dash(1.0));
    let leap = PlayerInput {
        dash_held: true,
        ..jump(1.0)
    };
    run_for(&mut app, 0.2, leap);
    assert_eq!(action(&mut app), Action::Air);
    assert!((vel_x(&mut app) - speed(0) * DASH).abs() < 0.01);
    land(&mut app, 100.0, dash(1.0));
    let mut seen = Seen::default();
    drain(&mut app, &mut seen);
    // `StartDashing` plays the sound only when the bro was not dashing.
    assert_eq!((seen.puffs, seen.sounds), (vec![false], 0));
}

#[test]
fn a_long_sprint_exhausts_the_bro() {
    let mut app = track(0);
    let seen = watch(&mut app, 2.4, dash(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    assert_eq!((seen.sounds, seen.sweat), (1, 0));
    watch(&mut app, 0.2, dash(1.0));
    // `exhaustedTime` = 2.3 s at 75 % of the speed, a drop every 0.0667 s.
    assert_eq!(action(&mut app), Action::Run);
    assert!((vel_x(&mut app) - speed(0) * 0.75).abs() < 0.01);
    let drops = watch(&mut app, 1.0, dash(1.0)).sweat;
    assert!((14..=15).contains(&drops), "{drops}");
    run_for(&mut app, 0.9, dash(1.0));
    assert_eq!(action(&mut app), Action::Run);
    // Rested: the held button starts the next sprint.
    let seen = watch(&mut app, 0.7, dash(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    assert_eq!((seen.puffs, seen.sounds), (vec![false], 1));
}

#[test]
fn a_rest_restores_the_breath() {
    let mut app = track(0);
    run_for(&mut app, 2.0, dash(1.0));
    run_for(&mut app, 1.0, PlayerInput::default());
    // One of the two seconds is left, so the bro tires after 1.5 s more.
    run_for(&mut app, 1.4, dash(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    run_for(&mut app, 0.2, dash(1.0));
    assert_eq!(action(&mut app), Action::Run);
}

#[test]
fn brominator_never_tires() {
    // `Brominator.BecomeExhausted` is empty.
    let mut app = track(10);
    let seen = watch(&mut app, 4.0, dash(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    assert_eq!(seen.sweat, 0);
}

#[test]
fn a_ducking_bro_does_not_sprint() {
    let mut app = track(0);
    let duck = PlayerInput {
        move_y: -1.0,
        ..dash(1.0)
    };
    run_for(&mut app, 0.5, duck);
    assert_eq!(action(&mut app), Action::DuckRun);
    assert_eq!(vel_x(&mut app), speed(0));
    run_for(&mut app, 0.3, dash(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
}

/// Gun of the frame: offset from the body, sheet row, and visibility.
fn gun(app: &mut App) -> (f32, i32, bool) {
    let mut body = app
        .world_mut()
        .query_filtered::<&Transform, (With<Player>, Without<GunVisual>)>();
    let x = body.single(app.world()).unwrap().translation.x;
    let mut q = app
        .world_mut()
        .query_filtered::<(&Transform, &Sprite, &Visibility), With<GunVisual>>();
    let (tf, sprite, vis) = q.single(app.world()).unwrap();
    let row = sprite.rect.map_or(-1, |r| (r.min.y / r.height()) as i32);
    (tf.translation.x - x, row, *vis != Visibility::Hidden)
}

#[test]
fn every_bro_sprints_with_the_running_gun_ahead_of_the_body() {
    for def in bro_defs::BROS {
        let mut runner = track(def.id);
        let mut sprinter = track(def.id);
        // A fresh button press is an air dash for Anderbro.
        step_app(&mut sprinter, dash(0.0));
        // Long enough for the end of Desperabro's slide.
        run_for(&mut runner, 1.2, run(1.0));
        run_for(&mut sprinter, 1.2, dash(1.0));
        assert_eq!(action(&mut runner), Action::Run, "{}", def.name);
        assert_eq!(action(&mut sprinter), Action::Sprint, "{}", def.name);
        assert_eq!(body_cell(&mut runner).1, 1, "{}", def.name);
        assert_eq!(body_cell(&mut sprinter).1, 3, "{}", def.name);
        let (walk, fast) = (gun(&mut runner), gun(&mut sprinter));
        assert_eq!((walk.1, walk.2), (fast.1, fast.2), "{}", def.name);
        // `TankBro.AnimateActualNewRunningFrames`.
        let ahead = if def.id == 33 { 2.0 } else { 1.0 };
        assert!(
            !fast.2 || (fast.0 - walk.0 - ahead).abs() < 0.01,
            "{}: {walk:?} {fast:?}",
            def.name
        );
    }
}

#[test]
fn a_dash_makes_desperabro_slide() {
    let mut app = track(40);
    run_for(&mut app, 0.1, dash(1.0));
    let st = &buffs(&app).desperabro;
    assert!(st.rolling_frames > 0 && st.slide_extra_speed > 0.0);
    let mut tapped = track(40);
    double_tap(&mut tapped, -1.0, 0.25);
    run_for(&mut tapped, 0.1, run(-1.0));
    assert!(buffs(&tapped).desperabro.rolling_frames > 0);
    let mut runner = track(40);
    run_for(&mut runner, 0.3, run(1.0));
    assert_eq!(buffs(&runner).desperabro.rolling_frames, 0);
}

#[test]
fn a_sprinting_bronan_leaps_farther() {
    // `BronanTheBrobarian.PressSpecial`.
    for (input, launch) in [
        (run(1.0), Vec2::new(90.0, 210.0)),
        (dash(1.0), Vec2::new(200.0, 280.0)),
    ] {
        let mut app = track(17);
        run_for(&mut app, 0.5, input);
        let leap = PlayerInput {
            special_just_pressed: true,
            special_held: true,
            ..input
        };
        run_for(&mut app, 1.0 / 60.0, leap);
        for _ in 0..5 {
            if player_full(&mut app).0.vel.y > 0.0 {
                break;
            }
            step_app(&mut app, input);
        }
        assert_eq!(player_full(&mut app).0.vel, launch);
    }
}

#[test]
fn a_fresh_dash_button_with_a_direction_is_anderbros_air_dash() {
    // `Nebro.PressDashButton`; `CanAirDash` holds on the ground too.
    for airborne in [false, true] {
        let mut app = track(14);
        if airborne {
            run_for(&mut app, 0.15, jump(1.0));
        }
        step_app(&mut app, dash(1.0));
        assert_eq!(buffs(&app).anderbro_airdash_dir, AirDashDir::Right);
        run_for(&mut app, 1.0, dash(1.0));
        assert_eq!(buffs(&app).anderbro_airdash_dir, AirDashDir::None);
        assert_eq!(action(&mut app), Action::Sprint);
    }
    let mut app = track(14);
    step_app(&mut app, dash(0.0));
    step_app(&mut app, dash(1.0));
    assert_eq!(buffs(&app).anderbro_airdash_dir, AirDashDir::None);
}

#[test]
fn a_reset_forgets_the_sprint() {
    let mut app = track(0);
    run_for(&mut app, 2.6, dash(1.0));
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .clear_modes();
    run_for(&mut app, 0.4, run(1.0));
    assert_eq!(vel_x(&mut app), speed(0));
}

#[test]
fn the_trailing_boondock_bro_sprints_along() {
    let mut app = track(15);
    let mut gap = 0.0_f32;
    for _ in 0..120 {
        step_app(&mut app, dash(1.0));
        let lead = player_full(&mut app).1.x;
        let mut q = app
            .world_mut()
            .query_filtered::<&Transform, With<BoondockCompanion>>();
        if let Ok(tf) = q.single(app.world()) {
            gap = gap.max(lead - tf.translation.x);
        }
    }
    // He copies the lead 0.15 s later and keeps 6 px behind.
    assert!((20.0..40.0).contains(&gap), "{gap} px behind");
    let mut q = app
        .world_mut()
        .query_filtered::<&Sprite, With<BoondockCompanion>>();
    let sprite = q.single(app.world()).unwrap();
    assert_eq!(sprite.rect.unwrap().min.y, 3.0 * BODY_SIZE);
}

#[test]
fn the_alternate_sheets_draw_the_sprint_too() {
    // Double Bro Seven's balaclava and Brodator's stealth.
    for id in [25, 26] {
        let mut app = track(id);
        {
            let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
            b.double_bro_seven.gadget = super::super::bros::double_bro_seven::Gadget::Balaclava;
            b.double_bro_seven.balaclava_time = 5.0;
            b.brodator.stealth_time = 5.0;
        }
        run_for(&mut app, 0.4, dash(1.0));
        assert_eq!(body_cell(&mut app).1, 3, "id {id}");
    }
}

#[test]
fn a_teleport_ends_the_sprint_of_brofessional() {
    let mut app = track(29);
    double_tap(&mut app, 1.0, 0.1);
    run_for(&mut app, 0.3, run(1.0));
    assert_eq!(action(&mut app), Action::Sprint);
    run_for(
        &mut app,
        1.5,
        PlayerInput {
            melee_just_pressed: true,
            ..run(1.0)
        },
    );
    assert_eq!(action(&mut app), Action::Run);
}

#[test]
fn a_bro_who_steers_something_else_does_not_dash() {
    // Bronnar Jensen's toy car takes the directions and the dash button.
    let mut app = track(43);
    let state = &mut app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    state.bronnar_jensen.lock_time = 5.0;
    let seen = double_tap(&mut app, 1.0, 0.1);
    assert_eq!(seen, Seen::default());
    assert_eq!(watch(&mut app, 0.5, dash(1.0)), Seen::default());
}
