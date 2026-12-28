//! Foot dust, landing rolls, and chimney flips.

use super::*;
use crate::vfx::DustKind;

const FLOOR: f32 = 8.0;

#[derive(Debug)]
struct Dust {
    kind: DustKind,
    pos: Vec2,
    vel: Vec2,
    flip: bool,
}

fn drain_dust(app: &mut App) -> Vec<Dust> {
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .drain()
        .filter_map(|ev| match ev {
            VfxEvent::Dust {
                kind,
                pos,
                vel,
                flip,
                bloody: false,
            } => Some(Dust {
                kind,
                pos,
                vel,
                flip,
            }),
            _ => None,
        })
        .collect()
}

fn of_kind(dust: &[Dust], kind: DustKind) -> Vec<&Dust> {
    dust.iter().filter(|d| d.kind == kind).collect()
}

pub(super) fn run(dir: f32) -> PlayerInput {
    PlayerInput {
        move_x: dir,
        ..Default::default()
    }
}

pub(super) fn jump(dir: f32) -> PlayerInput {
    PlayerInput {
        move_x: dir,
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..Default::default()
    }
}

/// [`run_for`] that returns the dust of every frame.
fn dust_of(app: &mut App, seconds: f32, input: PlayerInput) -> Vec<Dust> {
    let mut dust = vec![];
    for i in 0..(seconds * 60.0).round() as usize {
        let held = PlayerInput {
            jump_just_pressed: false,
            jump_button_just_pressed: false,
            melee_just_pressed: false,
            ..input
        };
        step_app(app, if i == 0 { input } else { held });
        dust.extend(drain_dust(app));
    }
    dust
}

/// A bro that stands on the floor with an empty message queue.
fn standing(id: usize) -> App {
    let mut app = bro_app(id);
    run_for(&mut app, 0.3, PlayerInput::default());
    drain_dust(&mut app);
    app
}

/// Drops the bro so that it meets the floor at `speed` px/s with `input` held
/// and steps until the landing frame.
pub(super) fn land(app: &mut App, speed: f32, input: PlayerInput) {
    let mut q = app
        .world_mut()
        .query_filtered::<(&mut Transform, &mut Player), Without<GunVisual>>();
    let (mut tf, mut p) = q.single_mut(app.world_mut()).unwrap();
    tf.translation.y = FLOOR + 1.0 + SPRITE_OFFSET_Y;
    p.vel = Vec2::new(input.move_x * 100.0, -speed);
    p.grounded = false;
    p.coyote = 0.0;
    for _ in 0..10 {
        step_app(app, input);
        if player_full(app).0.grounded {
            return;
        }
    }
    panic!("the bro did not land");
}

/// Body sheet cell `(col, row)` drawn for the bro.
pub(super) fn body_cell(app: &mut App) -> (usize, usize) {
    let mut q = app
        .world_mut()
        .query_filtered::<&Sprite, (With<Player>, Without<GunVisual>)>();
    let rect = q.single(app.world()).unwrap().rect.unwrap();
    (
        (rect.min.x / BODY_SIZE) as usize,
        (rect.min.y / BODY_SIZE) as usize,
    )
}

pub(super) fn gun_visible(app: &mut App) -> bool {
    let mut q = app
        .world_mut()
        .query_filtered::<&Visibility, With<GunVisual>>();
    *q.single(app.world()).unwrap() != Visibility::Hidden
}

fn rolling(app: &mut App) -> bool {
    matches!(body_cell(app), (19..=31, 1))
}

fn flipping(app: &mut App) -> bool {
    matches!(body_cell(app), (11..=22, 6))
}

/// Whether a bro jumps from the floor who pressed Jump `early` seconds before he was there
/// and lets it go `held` seconds later.
fn jumps_at_once(early: f32, held: f32) -> bool {
    const SPEED: f32 = 400.0;
    let mut app = standing(0);
    let mut q = app
        .world_mut()
        .query_filtered::<(&mut Transform, &mut Player), Without<GunVisual>>();
    let (mut tf, mut hero) = q.single_mut(app.world_mut()).unwrap();
    tf.translation.y = FLOOR + SPEED * (early - 0.5 / 60.0) + SPRITE_OFFSET_Y;
    hero.vel.y = -SPEED;
    hero.grounded = false;
    hero.coyote = 0.0;
    let mut keys = jump(0.0);
    for frame in 1..=(early * 60.0).round() as i32 + 2 {
        step_app(&mut app, keys);
        keys.jump_just_pressed = false;
        keys.jump_button_just_pressed = false;
        keys.jump_held = (frame as f32) < held * 60.0;
        if player_full(&mut app).0.vel.y > 0.0 {
            return true;
        }
    }
    assert!(player_full(&mut app).0.grounded);
    false
}

/// `pressedJumpInAirSoJumpIfTouchGroundGrace`.
#[test]
fn a_jump_pressed_up_to_a_fifth_of_a_second_early_counts() {
    for early in [0.05, 0.12, 0.15, 0.18] {
        assert!(jumps_at_once(early, 1.0), "{early}");
        assert!(!jumps_at_once(early, early - 0.03), "{early}");
    }
    assert!(!jumps_at_once(0.24, 1.0));
}

#[test]
fn running_kicks_dust_backwards_twice_per_stride_cycle() {
    for dir in [1.0, -1.0] {
        let mut app = standing(0);
        run_for(&mut app, 0.2, run(1.0));
        run_for(&mut app, 0.1, run(dir));
        drain_dust(&mut app);
        let dust = dust_of(&mut app, 0.4, run(dir));
        // Frames 0 and 4 of the 8-frame cycle at 0.025 s: one puff per 0.1 s.
        assert_eq!(dust.len(), 4, "{dust:?}");
        for d in &dust {
            assert_eq!(d.kind, DustKind::Foot);
            assert!((d.pos.y - (FLOOR + 2.0)).abs() < 0.01, "{d:?}");
            assert_eq!(d.vel, Vec2::new(-60.5 * dir, 1.0));
        }
    }
}

#[test]
fn duck_run_kicks_dust_and_standing_still_does_not() {
    let mut app = standing(0);
    assert!(dust_of(&mut app, 0.5, PlayerInput::default()).is_empty());
    let duck_run = PlayerInput {
        move_y: -1.0,
        ..run(1.0)
    };
    assert!(dust_of(&mut app, 0.4, duck_run).len() >= 3);
}

#[test]
fn a_special_or_a_melee_on_the_run_kicks_no_dust() {
    for id in [0, 7] {
        let mut app = standing(id);
        run_for(&mut app, 0.3, run(1.0));
        drain_dust(&mut app);
        let melee = PlayerInput {
            melee_just_pressed: true,
            ..run(1.0)
        };
        let dust = dust_of(&mut app, 0.2, melee);
        assert!(dust.is_empty(), "id {id}: {dust:?}");
    }
}

#[test]
fn jump_and_landing_raise_their_own_dust() {
    let mut app = standing(0);
    step_app(&mut app, jump(0.0));
    let dust = drain_dust(&mut app);
    assert_eq!(dust.len(), 1, "{dust:?}");
    assert_eq!(dust[0].kind, DustKind::Jump);
    assert_eq!(dust[0].pos, Vec2::new(48.0, FLOOR));
    assert!(
        !dust[0].flip,
        "a jump on the spot keeps the sheet direction"
    );

    let dust = dust_of(&mut app, 1.0, PlayerInput::default());
    assert_eq!(dust.len(), 1, "{dust:?}");
    assert_eq!(dust[0].kind, DustKind::Land);
    assert!((dust[0].pos.y - FLOOR).abs() < 0.01);
}

#[test]
fn a_running_jump_flips_the_dust_against_the_motion() {
    for (dir, flip) in [(1.0, true), (-1.0, false)] {
        let mut app = standing(0);
        run_for(&mut app, 0.3, run(1.0));
        run_for(&mut app, 0.2, run(dir));
        drain_dust(&mut app);
        step_app(&mut app, jump(dir));
        let dust = drain_dust(&mut app);
        let jumps = of_kind(&dust, DustKind::Jump);
        assert_eq!(jumps.len(), 1);
        assert_eq!(jumps[0].flip, flip);
    }
}

#[test]
fn landing_dust_needs_70_px_per_second() {
    let mut app = standing(0);
    land(&mut app, 20.0, PlayerInput::default());
    assert!(drain_dust(&mut app).is_empty());
    land(&mut app, 120.0, PlayerInput::default());
    let dust = drain_dust(&mut app);
    assert_eq!(of_kind(&dust, DustKind::Land).len(), 1, "{dust:?}");
    assert!(of_kind(&dust, DustKind::Foot).is_empty(), "{dust:?}");
    land(&mut app, 120.0, run(1.0));
    let dust = drain_dust(&mut app);
    assert_eq!(of_kind(&dust, DustKind::Land).len(), 1, "{dust:?}");
    assert!(
        of_kind(&dust, DustKind::Foot)
            .iter()
            .any(|d| d.vel == Vec2::Y && (d.pos.y - (FLOOR + 1.0)).abs() < 0.01),
        "{dust:?}"
    );
}

#[test]
fn sliding_down_a_wall_scrapes_dust_at_the_knife() {
    let mut app = standing(0);
    for row in 1..9 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][5] = 2;
    }
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, (With<Player>, Without<GunVisual>)>();
    q.single_mut(app.world_mut()).unwrap().translation =
        Vec3::new(67.0, 90.0 + SPRITE_OFFSET_Y, Z_PLAYER);
    let dust = dust_of(&mut app, 0.5, run(1.0));
    let (player, feet) = player_full(&mut app);
    assert_eq!(player.action, Action::WallDrag);
    assert!(dust.len() > 3, "{dust:?}");
    let last = dust.last().unwrap();
    assert_eq!(last.kind, DustKind::Foot);
    assert_eq!(last.vel, Vec2::Y);
    assert!((last.pos.x - (feet.x + 6.0)).abs() < 0.01);
    assert!((last.pos.y - (feet.y + 16.0)).abs() < 2.0);
}

#[test]
fn a_hard_landing_on_the_run_rolls_through_thirteen_cells() {
    let mut app = standing(0);
    land(&mut app, 400.0, run(1.0));
    assert_eq!(body_cell(&mut app), (19, 1));
    drain_dust(&mut app);
    let mut cells = vec![];
    while rolling(&mut app) {
        assert!(!gun_visible(&mut app), "the gun is away during a roll");
        cells.push(body_cell(&mut app).0);
        step_app(&mut app, run(1.0));
        assert!(cells.len() < 60);
    }
    // 13 frames at 0.025 s.
    assert!((18..=21).contains(&cells.len()), "{cells:?}");
    assert!(cells.is_sorted());
    assert_eq!(cells.last(), Some(&31));
    assert!(gun_visible(&mut app));
}

#[test]
fn a_roll_needs_speed_a_direction_and_the_prefab_flag() {
    let mut app = standing(0);
    land(&mut app, 300.0, run(1.0));
    assert!(!rolling(&mut app), "300 px/s is too slow");
    land(&mut app, 400.0, PlayerInput::default());
    assert!(!rolling(&mut app), "no direction is held");
    for def in bro_defs::BROS {
        let mut app = standing(def.id);
        land(&mut app, 390.0, run(1.0));
        // Desperabro slides on his own row, one frame later.
        let rolls = if def.id == 40 {
            step_app(&mut app, run(1.0));
            body_cell(&mut app).1 == 10
        } else {
            rolling(&mut app)
        };
        assert_eq!(rolls, def.roll_on_land, "{}", def.name);
    }
}

#[test]
fn fire_a_jump_and_a_melee_stop_the_roll() {
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..run(1.0)
    };
    let melee = PlayerInput {
        melee_just_pressed: true,
        ..run(1.0)
    };
    for input in [fire, jump(1.0), melee] {
        let mut app = standing(0);
        land(&mut app, 400.0, run(1.0));
        assert!(rolling(&mut app));
        step_app(&mut app, input);
        step_app(&mut app, input);
        assert!(!rolling(&mut app));
        assert_eq!(buffs(&app).acrobatics.roll_frames, 0);
    }
}

#[test]
fn a_released_direction_lets_the_roll_slide() {
    let mut app = standing(0);
    land(&mut app, 400.0, run(1.0));
    run_for(&mut app, 0.1, PlayerInput::default());
    // Friction 5/s instead of 25/s.
    assert!(rolling(&mut app));
    let vx = player_full(&mut app).0.vel.x;
    assert!((50.0..100.0).contains(&vx), "vx={vx}");
}

#[test]
fn a_roll_without_a_direction_stops_at_an_edge() {
    let mut app = standing(0);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        // The bro lands at x = 48 and the floor ends at x = 56.
        grid.cells[0][4..].fill(0);
    }
    land(&mut app, 400.0, run(1.0));
    run_for(&mut app, 0.2, PlayerInput::default());
    let (player, feet) = player_full(&mut app);
    assert!(player.grounded, "{feet}");
    assert!(!rolling(&mut app));
}

#[test]
fn cherry_rolls_when_down_is_pressed_on_the_run() {
    let mut app = standing(22);
    let down = PlayerInput {
        move_y: -1.0,
        ..run(1.0)
    };
    run_for(&mut app, 0.3, run(1.0));
    step_app(&mut app, down);
    assert!(rolling(&mut app), "{:?}", body_cell(&mut app));
    // Holding Down does not restart the roll.
    run_for(&mut app, 0.5, down);
    assert!(!rolling(&mut app));

    land(&mut app, 100.0, down);
    assert!(rolling(&mut app), "a landing with Down held rolls too");
}

/// Ceiling two tiles above the floor that ends at x = 88.
fn ceiling_app(id: usize, x: f32) -> App {
    let mut app = standing(id);
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells[3][..=5].fill(2);
    }
    let mut q = app
        .world_mut()
        .query_filtered::<&mut Transform, (With<Player>, Without<GunVisual>)>();
    q.single_mut(app.world_mut()).unwrap().translation.x = x;
    app
}

/// Holds `input` after its first frame and returns the peak feet height and
/// whether a flip was drawn.
fn peak(app: &mut App, input: PlayerInput) -> (f32, bool) {
    let held = PlayerInput {
        jump_just_pressed: false,
        jump_button_just_pressed: false,
        ..input
    };
    let (mut top, mut flipped) = (f32::MIN, false);
    for i in 0..45 {
        step_app(app, if i == 0 { input } else { held });
        top = top.max(player_full(app).1.y);
        if flipping(app) {
            flipped = true;
            assert!(!gun_visible(app), "the gun is away during a flip");
        }
    }
    (top, flipped)
}

const UNDER_CEILING: f32 = 40.0 - 2.0 * TERRAIN_HALF.y;

#[test]
fn a_jump_at_a_ceiling_edge_flips_the_bro_round_it() {
    for id in [0, 10, 45] {
        let mut app = ceiling_app(id, 78.0);
        let (top, flipped) = peak(&mut app, jump(1.0));
        assert!(flipped, "id {id}");
        // The block top is at y = 56.
        assert!(top > 56.0, "id {id}: top={top}");
    }
}

#[test]
fn a_flip_without_a_direction_leaves_by_the_free_side() {
    // Faces right with the left foot under the ceiling and the right side free.
    let mut app = ceiling_app(0, 85.0);
    let (top, flipped) = peak(&mut app, jump(0.0));
    assert!(flipped);
    assert!(top > 56.0, "top={top}");
    assert!(player_full(&mut app).1.x > 92.0);
}

#[test]
fn no_flip_under_a_long_ceiling_or_without_jump_held() {
    let mut app = ceiling_app(0, 40.0);
    let (top, flipped) = peak(&mut app, jump(0.0));
    assert!(!flipped);
    assert!((top - UNDER_CEILING).abs() < 0.01, "top={top}");

    let mut app = ceiling_app(0, 85.0);
    step_app(&mut app, jump(0.0));
    let (top, flipped) = peak(&mut app, PlayerInput::default());
    assert!(!flipped);
    assert!(top <= UNDER_CEILING + 0.01, "top={top}");
}

#[test]
fn a_flip_needs_free_space_beyond_the_edge() {
    let mut app = ceiling_app(0, 78.0);
    // A wall two tiles right of the bro closes the gap.
    for row in 1..9 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][6] = 2;
    }
    let (top, flipped) = peak(&mut app, jump(1.0));
    assert!(!flipped, "top={top}");
}

#[test]
fn a_flip_plays_the_dash_sound_and_keeps_the_facing() {
    let mut app = ceiling_app(0, 85.0);
    let mut held = jump(0.0);
    let (mut seen, mut dashes) = (0, 0);
    for _ in 0..40 {
        step_app(&mut app, held);
        held.jump_just_pressed = false;
        held.jump_button_just_pressed = false;
        if flipping(&mut app) {
            // Left would turn an ordinary bro around.
            held.move_x = -1.0;
            seen += 1;
            assert_eq!(player_full(&mut app).0.facing, 1.0);
        }
        dashes += app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .filter(|s| *s == Sfx::BroDash)
            .count();
    }
    assert!(seen > 10, "seen={seen}");
    assert_eq!(dashes, 1);
}

#[test]
fn the_alternate_sheets_draw_rolls_and_flips_too() {
    // Double Bro Seven's balaclava and Brodator's stealth redraw every frame on
    // another sheet.
    for id in [25, 26] {
        let mut app = standing(id);
        {
            let mut b = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
            b.double_bro_seven.gadget = super::super::bros::double_bro_seven::Gadget::Balaclava;
            b.double_bro_seven.balaclava_time = 5.0;
            b.brodator.stealth_time = 5.0;
        }
        land(&mut app, 390.0, run(1.0));
        assert!(rolling(&mut app), "id {id}: {:?}", body_cell(&mut app));
        assert!(!gun_visible(&mut app));
    }
}

#[test]
fn broctor_death_draws_the_flip_over_a_combo_attack() {
    // `BrocSnipes.ChangeFrame` checks `chimneyFlip` before the attacks.
    let mut app = ceiling_app(45, 78.0);
    let mut held = jump(1.0);
    for _ in 0..40 {
        step_app(&mut app, held);
        held.jump_just_pressed = false;
        held.jump_button_just_pressed = false;
        if flipping(&mut app) {
            let combo = &mut app
                .world_mut()
                .resource_mut::<ActiveSpecialBuffs>()
                .broc_snipes
                .combo;
            combo.attack = Some(super::super::bros::broc_snipes::AttackDir::Up);
            step_app(&mut app, held);
            assert!(buffs(&app).broc_snipes.combo.attack.is_some());
            assert!(flipping(&mut app), "{:?}", body_cell(&mut app));
            return;
        }
    }
    panic!("no flip");
}
