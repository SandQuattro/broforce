//! The ceiling hang of Seth Brondle (`BrondleFly.CanCheckClimbAlongCeiling`,
//! `TestVanDammeAnim.RunHanging`). Every other bro needs the `Hanging` layer of
//! the vine doodad, which no level of the port has.

use super::acrobatics::{body_cell, gun_visible, jump, run};
use super::*;
use crate::player::bros::seth_brondle::SlimeShot;
use bevy::sprite::Anchor;

const SETH: usize = 38;
/// Row of the ceiling in [`under_ceiling`]; the floor is row 0.
const CEILING: usize = 3;

/// Feet of a bro whose head touches the underside of `row`.
fn feet_under(row: usize) -> f32 {
    row as f32 * TILE - TILE * 0.5 - 2.0 * TERRAIN_HALF.y
}

/// Bro `id` in a room of 40 x 12 cells with a floor and the given solid cells.
fn room(id: usize, feet: Vec2, solid: impl Fn(usize, usize) -> bool) -> App {
    let mut app = bro_app(id);
    let cell = |row, col| u8::from(row == 0 || solid(row, col)) * 2;
    let grid = TerrainGrid {
        width: 40,
        height: 12,
        cells: (0..12)
            .map(|row| (0..40).map(|col| cell(row, col)).collect())
            .collect(),
        back: vec![vec![0; 40]; 12],
        ..default()
    };
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.add_systems(Update, lower_hanging_body.after(update_player));
    let world = app.world_mut();
    world
        .query_filtered::<&mut Transform, With<Player>>()
        .single_mut(world)
        .unwrap()
        .translation = (feet + Vec2::Y * SPRITE_OFFSET_Y).extend(Z_PLAYER);
    app
}

/// Bro `id` on the floor under a ceiling that ends at x = 312.
fn under_ceiling(id: usize) -> App {
    let feet = Vec2::new(160.0, TILE * 0.5);
    let mut app = room(id, feet, |row, col| row == CEILING && col < 20);
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

/// Seth, who has jumped to the ceiling and let go of the keys.
fn hanging_seth() -> App {
    let mut app = under_ceiling(SETH);
    hold(&mut app, 0.5, jump(0.0));
    assert!(hangs(&mut app));
    app
}

/// Presses the keys of `input` once and holds them.
fn hold(app: &mut App, seconds: f32, input: PlayerInput) {
    step_app(app, input);
    let held = PlayerInput {
        jump_just_pressed: false,
        jump_button_just_pressed: false,
        fire_just_pressed: false,
        ..input
    };
    run_for(app, seconds - 1.0 / 60.0, held);
}

fn hangs(app: &mut App) -> bool {
    app.world()
        .resource::<ActiveSpecialBuffs>()
        .seth_brondle
        .hanging
}

fn feet(app: &mut App) -> Vec2 {
    player_full(app).1
}

/// How far below its place the body is drawn, in pixels.
fn drawn_lower(app: &mut App) -> f32 {
    let world = app.world_mut();
    let mut anchors = world.query_filtered::<&Anchor, With<Player>>();
    anchors.single(world).unwrap().0.y * BODY_SIZE
}

fn shots(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    world
        .query_filtered::<&Bullet, With<SlimeShot>>()
        .iter(world)
        .map(|b| b.vel)
        .collect()
}

#[test]
fn only_seth_hangs_and_only_with_up_or_jump_held() {
    let up = PlayerInput {
        move_y: 1.0,
        ..jump(0.0)
    };
    for (id, input, expected) in [(SETH, jump(0.0), true), (SETH, up, true), (0, up, false)] {
        let mut app = under_ceiling(id);
        hold(&mut app, 0.5, input);
        assert_eq!(hangs(&mut app), expected, "id {id}");
        // The hands stay on the ceiling without the key.
        run_for(&mut app, 1.0, PlayerInput::default());
        assert_eq!(hangs(&mut app), expected, "id {id}");
        let y = if expected {
            feet_under(CEILING)
        } else {
            TILE * 0.5
        };
        assert!((feet(&mut app).y - y).abs() < 0.1, "id {id}");
    }

    // The jump is released on the way: Seth only bumps his head.
    let mut app = under_ceiling(SETH);
    hold(&mut app, 0.05, jump(0.0));
    let mut top = 0.0_f32;
    for _ in 0..40 {
        step_app(&mut app, PlayerInput::default());
        assert!(!hangs(&mut app));
        top = top.max(feet(&mut app).y);
    }
    assert!((top - feet_under(CEILING)).abs() < 0.1, "top={top}");
}

#[test]
fn down_lets_go_of_the_ceiling_and_jump_does_not() {
    let mut app = hanging_seth();
    // `SetSpriteOffset(0, -2)`, and the head of the port is 1 px lower.
    assert_eq!(drawn_lower(&mut app), 3.0);
    for _ in 0..3 {
        hold(&mut app, 0.2, jump(0.0));
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(hangs(&mut app));
        assert!((feet(&mut app).y - feet_under(CEILING)).abs() < 0.1);
    }
    let down = PlayerInput {
        move_y: -1.0,
        ..default()
    };
    run_for(&mut app, 0.1, down);
    assert!(!hangs(&mut app));
    assert!(feet(&mut app).y < feet_under(CEILING) - 1.0);
    assert_eq!(drawn_lower(&mut app), 0.0);
}

#[test]
fn seth_falls_when_the_ceiling_is_gone() {
    let mut app = hanging_seth();
    app.world_mut().resource_mut::<TerrainGrid>().cells[CEILING].fill(0);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(!hangs(&mut app));

    // He also crawls off the end of it.
    let mut app = hanging_seth();
    run_for(&mut app, 8.0, run(1.0));
    assert!(!hangs(&mut app));
    assert!(feet(&mut app).x > 312.0);
    assert!((feet(&mut app).y - TILE * 0.5).abs() < 0.1);
}

#[test]
fn seth_crawls_in_pulls() {
    let mut app = hanging_seth();
    let speed = bro_defs::by_id(SETH).unwrap().speed;
    let from = feet(&mut app).x;
    let (mut stops, mut cells) = (0, Vec::new());
    for _ in 0..120 {
        step_app(&mut app, run(1.0));
        stops += usize::from(player_full(&mut app).0.vel.x == 0.0);
        cells.push(body_cell(&mut app));
        assert!(!gun_visible(&mut app));
    }
    // One frame of six stands still, so the crawl is far slower than a run.
    let crawled = (feet(&mut app).x - from) / 2.0;
    assert!((0.2..0.35).contains(&(crawled / speed)), "{crawled} px/s");
    assert!((15..=25).contains(&stops), "stops={stops}");
    cells.sort_unstable();
    cells.dedup();
    assert_eq!(cells, (11..=22).map(|col| (col, 3)).collect::<Vec<_>>());

    // Standing still plays 23..28 once.
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(matches!(body_cell(&mut app), (23..=26, 3)));
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(body_cell(&mut app), (28, 3));
}

#[test]
fn a_dash_starts_at_once_on_the_ceiling() {
    let mut app = hanging_seth();
    let dash = PlayerInput {
        dash_held: true,
        ..run(1.0)
    };
    step_app(&mut app, dash);
    let sprint = &app.world().resource::<ActiveSpecialBuffs>().sprint;
    assert!(sprint.active, "only a jumping bro has to land first");
}

#[test]
fn fire_stops_the_crawl_and_a_direction_throws_the_slime_forward() {
    for (dir, forward) in [(1.0, true), (-1.0, true), (0.0, false)] {
        let mut app = hanging_seth();
        let from = feet(&mut app).x;
        hold(
            &mut app,
            0.1,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: true,
                ..run(dir)
            },
        );
        let vel = shots(&mut app)[0];
        assert_eq!(vel.x > 60.0, forward, "dir {dir}: {vel}");
        assert!(hangs(&mut app));
        assert!((feet(&mut app).x - from).abs() < 1.0);
        // The keys do not turn him either.
        assert_eq!(player_full(&mut app).0.facing, 1.0);
        assert!(!gun_visible(&mut app));
    }
}

#[test]
fn seth_climbs_from_a_wall_onto_the_ceiling() {
    // A wall right of the hero that meets the ceiling.
    let feet_x = 16.0 * TILE - TILE * 0.5 - TERRAIN_HALF.x;
    let mut app = room(SETH, Vec2::new(feet_x, 40.0), |row, col| {
        row == 8 || col >= 16
    });
    let climb = PlayerInput {
        move_y: 1.0,
        jump_held: true,
        ..run(1.0)
    };
    run_for(&mut app, 2.5, climb);
    assert!(hangs(&mut app));
    run_for(&mut app, 0.5, run(1.0));
    assert!(hangs(&mut app), "the wall does not take him back");
    assert!((feet(&mut app).y - feet_under(8)).abs() < 0.1);
}

#[test]
fn seth_swings_under_the_lower_edge_of_a_wall() {
    for down in [false, true] {
        let feet_x = 16.0 * TILE - TILE * 0.5 - TERRAIN_HALF.x;
        let mut app = room(SETH, Vec2::new(feet_x, 104.0), |row, col| {
            row >= 6 && col >= 16
        });
        let slide = PlayerInput {
            move_y: if down { -1.0 } else { 0.0 },
            ..run(1.0)
        };
        run_for(&mut app, 2.0, slide);
        assert_eq!(hangs(&mut app), !down);
        if !down {
            assert!((feet(&mut app).y - feet_under(6)).abs() < 0.1);
            assert!(feet(&mut app).x > feet_x + 4.0);
        }
    }
}

#[test]
fn up_takes_seth_round_the_end_of_the_ceiling() {
    let mut app = hanging_seth();
    let mut top = 0.0_f32;
    let held = PlayerInput {
        move_y: 1.0,
        jump_held: true,
        ..run(1.0)
    };
    for _ in 0..480 {
        step_app(&mut app, held);
        top = top.max(feet(&mut app).y);
    }
    // The upper side of the ceiling.
    assert!(top > CEILING as f32 * TILE + TILE * 0.5, "top={top}");
}
