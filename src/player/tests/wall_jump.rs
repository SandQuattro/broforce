//! Jump pressed on a wall or right beside it.

use super::wall_attacks::{WALL_COL, climbers, hero, slide, wall_app};
use super::*;

/// Left face of the wall.
const WALL_X: f32 = WALL_COL as f32 * TILE - TILE * 0.5;

fn away() -> PlayerInput {
    hold(false, false, true, false)
}

/// The frame in which Jump goes down.
fn press_jump(held: PlayerInput) -> PlayerInput {
    PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..held
    }
}

fn hold_jump(held: PlayerInput) -> PlayerInput {
    PlayerInput {
        jump_held: true,
        ..held
    }
}

/// Up is the default Jump key of the original (`PlayerOptions.SetDefaultKeys`).
fn press_up(held: PlayerInput) -> PlayerInput {
    PlayerInput {
        jump_just_pressed: true,
        jump_held: true,
        move_y: 1.0,
        ..held
    }
}

/// Bro `id` on the wall, too late for a jump off the ground.
fn hanging(id: usize) -> App {
    let mut app = wall_app(id);
    let world = app.world_mut();
    world
        .query::<&mut Player>()
        .single_mut(world)
        .unwrap()
        .coyote = 0.0;
    app
}

/// Puts the falling hero `gap` px beside the wall with his feet at `y`.
fn place(app: &mut App, gap: f32, y: f32) {
    let world = app.world_mut();
    let (mut transform, mut player) = world
        .query::<(&mut Transform, &mut Player)>()
        .single_mut(world)
        .unwrap();
    transform.translation.x = WALL_X - TERRAIN_HALF.x - gap;
    transform.translation.y = y + SPRITE_OFFSET_Y;
    player.vel = Vec2::new(0.0, -50.0);
    player.wall_dir = 0;
    player.grounded = false;
    player.coyote = 0.0;
}

fn jumped(app: &mut App) -> bool {
    hero(app).0.vel.y > 200.0
}

#[test]
fn a_jump_towards_the_wall_goes_straight_up() {
    // `Jump(wallJump: true)`: `yI = jumpForce`, `xI = 0`, `jumpTime = 0`.
    for press in [press_jump, press_up] {
        for def in climbers() {
            let mut app = hanging(def.id);
            let start = hero(&mut app).1;
            let force = def.jump_force * super::super::bros::stat_scale(def.id, buffs(&app)).1;
            step_app(&mut app, press(slide()));
            let (player, _) = hero(&mut app);
            assert_eq!(player.vel.x, 0.0, "bro {}", def.id);
            assert_eq!(player.facing, 1.0, "bro {}", def.id);
            assert!(
                (player.vel.y - (force - GRAVITY / 60.0)).abs() < 0.1,
                "bro {} rises at {}",
                def.id,
                player.vel.y
            );
            run_for(&mut app, 0.1, hold_jump(slide()));
            let (player, feet) = hero(&mut app);
            assert!((feet.x - start.x).abs() < 0.1, "bro {}", def.id);
            assert!(feet.y - start.y > 20.0, "bro {}", def.id);
            assert!(
                player.vel.y < force - 50.0,
                "a held button does not lengthen a wall jump"
            );
        }
    }
}

#[test]
fn a_jump_away_from_the_wall_leaves_at_running_speed() {
    let mut app = hanging(0);
    let start = hero(&mut app).1;
    step_app(&mut app, press_jump(away()));
    let player = hero(&mut app).0;
    assert!(jumped(&mut app));
    assert_eq!((player.vel.x, player.facing), (0.0, -1.0));

    let mut speed = 0.0;
    for _ in 0..12 {
        step_app(&mut app, hold_jump(away()));
        let left = -hero(&mut app).0.vel.x;
        assert!(left >= speed, "he speeds up like in any jump");
        speed = left;
    }
    assert!(speed <= bro_defs::BROS[0].speed);
    assert!(start.x - hero(&mut app).1.x > 10.0);
}

#[test]
fn a_wall_within_four_pixels_is_enough_to_leave() {
    // `canTouchRightWalls && left`.
    for (gap, kicks) in [(0.5, true), (3.5, true), (5.0, false)] {
        let mut app = hanging(0);
        run_for(&mut app, 0.2, PlayerInput::default());
        place(&mut app, gap, 5.0 * TILE);
        step_app(&mut app, press_jump(away()));
        assert_eq!(jumped(&mut app), kicks, "{gap} px");
    }
}

#[test]
fn a_wall_jump_needs_a_direction() {
    let mut app = hanging(0);
    run_for(&mut app, 0.2, PlayerInput::default());
    place(&mut app, 0.5, 5.0 * TILE);
    step_app(&mut app, press_jump(PlayerInput::default()));
    assert!(!jumped(&mut app));
}

#[test]
fn a_rising_hero_jumps_again_only_after_a_moment() {
    // `yI < 25`, or `Time.time - lastJumpTime > 0.3` with more wall overhead.
    for (pause, again) in [(0.1, false), (0.35, true)] {
        let mut app = hanging(0);
        place(&mut app, 0.0, 2.0 * TILE);
        step_app(&mut app, slide());
        step_app(&mut app, press_jump(slide()));
        run_for(&mut app, pause, slide());
        let world = app.world_mut();
        let mut query = world.query::<&mut Player>();
        query.single_mut(world).unwrap().vel.y = 60.0;
        step_app(&mut app, press_jump(slide()));
        assert_eq!(jumped(&mut app), again, "after {pause} s");
    }
}

#[test]
fn a_hero_who_cannot_climb_still_kicks_off_the_wall() {
    // Only `WallDrag` asks for `canWallClimb`.
    let id = bro_defs::BROS
        .iter()
        .find(|def| !def.can_wall_climb)
        .unwrap()
        .id;
    for held in [slide(), away()] {
        let mut app = bro_app(id);
        run_for(&mut app, 0.1, PlayerInput::default());
        for row in 1..=8 {
            app.world_mut().resource_mut::<TerrainGrid>().cells[row][WALL_COL] = 2;
        }
        place(&mut app, 0.0, 5.0 * TILE);
        step_app(&mut app, press_jump(held));
        assert!(jumped(&mut app), "{held:?}");
    }
}

#[test]
fn desperabro_cannot_wall_jump_during_the_serenade() {
    // `Desperabro.Jump`.
    let mut app = hanging(40);
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .desperabro
        .serenading = true;
    for held in [slide(), away()] {
        step_app(&mut app, press_jump(held));
        assert!(!jumped(&mut app), "{held:?}");
        step_app(&mut app, held);
    }
}

#[test]
fn a_wall_jump_pulls_the_hero_up_on_his_knife() {
    // `AnimateWallAnticipation`: the arm stretches over 16 px, then the other
    // hand is ready.
    let mut app = hanging(0);
    let start = hero(&mut app).1.y;
    let cell = |app: &mut App| {
        let world = app.world_mut();
        let mut query = world.query_filtered::<&Sprite, With<Player>>();
        query.single(world).unwrap().rect.unwrap()
    };
    step_app(&mut app, press_jump(slide()));
    let hand = hero(&mut app).0.knife_hand.rem_euclid(2) as usize * 10;
    let mut stretched = 0;
    loop {
        let climbed = hero(&mut app).1.y - start;
        let column = if climbed < 16.0 {
            16 + hand + (climbed / 3.0) as usize
        } else {
            break;
        };
        assert_eq!(cell(&mut app), frame_rect(column, 2), "{climbed} px");
        stretched += 1;
        step_app(&mut app, hold_jump(slide()));
    }
    assert!(stretched > 2);
    let other = 10 - hand;
    assert!(
        [12, 13]
            .map(|col| frame_rect(col + other, 2))
            .contains(&cell(&mut app)),
        "the other hand is ready"
    );
}

#[test]
fn a_wall_jump_refills_the_hover_of_the_brocketeer() {
    // `TheBrocketeer.Jump`: `hoverTime = hoverDuration`.
    for held in [slide(), away()] {
        let mut app = hanging(27);
        assert_eq!(buffs(&app).brocketeer.hover_time, 0.0);
        step_app(&mut app, press_jump(held));
        assert!(buffs(&app).brocketeer.hover_time > 2.0, "{held:?}");
    }
}

#[test]
fn a_wall_jump_does_not_start_the_hover_of_seth_brondle() {
    // `CalculateMovement` calls `AirJump` only when no wall is in reach.
    for held in [slide(), away()] {
        let mut app = hanging(38);
        run_for(&mut app, 0.2, PlayerInput::default());
        place(&mut app, 0.5, 5.0 * TILE);
        step_app(&mut app, press_jump(held));
        assert!(jumped(&mut app), "{held:?}");
        assert!(!buffs(&app).seth_brondle.hovering, "{held:?}");
    }
}
