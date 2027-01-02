//! The cables between two posts, and the hero on them (`ZiplinePoint`, `ZipLine`).

use std::collections::HashSet;

use super::acrobatics::{body_cell, gun_visible};
use super::city_props::doodad;
use super::hanging::furnish_all;
use super::*;
use crate::decor::layer;
use crate::doodads::DoodadSprites;
use crate::level::Doodad;
use crate::vehicles::{Engine, ride_roofs};
use crate::ziplines::{CablePiece, Cloth, Zipline, Ziplines, draw_ziplines};

/// What gravity takes in the frame in which he falls off, and what stays of a push.
const FALL: f32 = -1100.0 / 60.0;
const LASTS: f32 = 1.0 - 4.0 / 60.0;
const JUNGLE: u8 = 0;
pub(super) const CITY: u8 = 1;
const HELL: u8 = 4;
/// The kinds of the posts.
const POST: i32 = 0;
const TELEPHONE: i32 = 1;
pub(super) const WITH_BOX: i32 = 2;
const WASHING: i32 = 3;

/// A hero in a wide valley with stone in row 0, far below the cables.
pub(super) fn valley(id: usize, theme: u8, kind: i32, posts: &[(i32, i32)]) -> App {
    let mut app = bro_app(id);
    let mut cells = vec![vec![0; 40]; 24];
    cells[0].fill(2);
    app.insert_resource(TerrainGrid {
        width: 40,
        height: 24,
        back: cells.clone(),
        cells,
        ..default()
    });
    string(&mut app, theme, kind, posts);
    app.init_resource::<DoodadSprites>();
    app.add_systems(
        Update,
        (ride_roofs, draw_ziplines).chain().after(update_player),
    );
    app
}

/// Puts the posts into the valley as it is.
fn string(app: &mut App, theme: u8, kind: i32, posts: &[(i32, i32)]) {
    let posts: Vec<Doodad> = posts.iter().map(|&(x, y)| doodad(43, kind, x, y)).collect();
    furnish_all(app, theme, posts);
    let health = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(health);
}

/// From (64, 320) down to (384, 160): twice as long as high.
fn slope(id: usize) -> App {
    valley(id, JUNGLE, POST, &[(4, 20), (24, 10)])
}

fn lines(app: &App) -> &[Zipline] {
    &app.world().resource::<Ziplines>().0
}

/// How high the straight cable is.
fn height(line: &Zipline, x: f32) -> f32 {
    line.from.y + (line.to.y - line.from.y) * (x - line.from.x) / (line.to.x - line.from.x)
}

pub(super) fn put(app: &mut App, feet: Vec2, vel: Vec2) {
    let mut q = app
        .world_mut()
        .query_filtered::<(&mut Transform, &mut Player), Without<GunVisual>>();
    let (mut tf, mut player) = q.single_mut(app.world_mut()).unwrap();
    tf.translation = (feet + Vec2::Y * SPRITE_OFFSET_Y).extend(tf.translation.z);
    player.vel = vel;
    player.grounded = false;
    player.coyote = 0.0;
}

fn look_left(app: &mut App) {
    let mut q = app.world_mut().query::<&mut Player>();
    q.single_mut(app.world_mut()).unwrap().facing = -1.0;
}

fn add_ladder(app: &mut App, col: usize) {
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells.iter_mut().for_each(|row| row[col] = 6);
}

fn rides(app: &App) -> bool {
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    buffs.ride.is_some()
}

/// Lets the hero fall on the first cable `x` px from the left edge of the level.
fn catch(app: &mut App, x: f32) {
    let y = height(&lines(app)[0], x);
    put(app, Vec2::new(x, y - 14.0), Vec2::new(0.0, -100.0));
    step_app(app, PlayerInput::default());
    assert!(rides(app));
}

/// Steps until he lets go, and returns the speed that he has then.
fn thrown(app: &mut App, input: PlayerInput) -> (Vec2, f32) {
    for _ in 0..400 {
        step_app(app, input);
        if !rides(app) {
            let push = app.world().resource::<ActiveSpecialBuffs>().blast_x;
            return (player_full(app).0.vel, push);
        }
    }
    panic!("he still hangs on at {}", player_state(app).0);
}

fn left() -> PlayerInput {
    hold(false, false, true, false)
}

fn right() -> PlayerInput {
    hold(false, false, false, true)
}

fn assert_near(is: Vec2, should: Vec2) {
    assert!(is.distance(should) < 0.05, "{is} instead of {should}");
}

#[test]
fn every_second_post_is_joined_with_the_one_before_it() {
    let posts = [(4, 20), (24, 10), (30, 12), (10, 14)];
    let app = valley(0, JUNGLE, POST, &posts);
    let ends: Vec<_> = lines(&app)
        .iter()
        .map(|line| (line.from, line.to))
        .collect();
    let (high, low) = (Vec2::new(64.0, 320.0), Vec2::new(384.0, 160.0));
    let (left, right) = (Vec2::new(160.0, 224.0), Vec2::new(480.0, 192.0));
    assert_eq!(ends, [(high, low), (left, right)]);
}

/// `anchorXOffet` and `anchorYOffet`.
#[test]
fn the_cables_leave_their_posts_on_the_side_of_the_other_one() {
    let ends = |theme, kind, posts: &[(i32, i32)]| {
        let app = valley(0, theme, kind, posts);
        let line = lines(&app)[0];
        (line.from, line.to)
    };
    let telephone = ends(CITY, TELEPHONE, &[(20, 10), (8, 10)]);
    assert_eq!(
        telephone,
        (Vec2::new(134.0, 159.0), Vec2::new(314.0, 159.0))
    );
    let washing = ends(CITY, WASHING, &[(8, 10), (20, 12)]);
    assert_eq!(washing, (Vec2::new(313.0, 192.0), Vec2::new(135.0, 160.0)));
    // The lower one of Hell holds it 2 px lower.
    let hell = ends(HELL, POST, &[(20, 6), (8, 10)]);
    assert_eq!(hell, (Vec2::new(128.0, 165.0), Vec2::new(320.0, 99.0)));
}

/// `SetupZipline` runs on the second post.
#[test]
fn the_second_post_tells_what_kind_of_cable_it_is() {
    let mut app = valley(0, CITY, POST, &[]);
    let posts = vec![doodad(43, WASHING, 4, 10), doodad(43, TELEPHONE, 24, 10)];
    furnish_all(&mut app, CITY, posts);
    let line = lines(&app)[0];
    assert_eq!(
        (line.from, line.to),
        (Vec2::new(70.0, 159.0), Vec2::new(378.0, 159.0))
    );
}

/// `ZiplineFlip`: the second post tells for both ends.
#[test]
fn a_washing_line_hangs_between_its_walls() {
    let mut app = valley(0, CITY, WASHING, &[]);
    app.world_mut().resource_mut::<TerrainGrid>().cells[10][21] = 2;
    string(&mut app, CITY, WASHING, &[(8, 10), (20, 10)]);
    let line = lines(&app)[0];
    assert_eq!((line.from.x, line.to.x), (121.0, 327.0));
    let posts: Vec<_> = pictures(&mut app, WASHING_POST).into_iter().collect();
    let looks: Vec<_> = posts
        .iter()
        .map(|(at, mirrored)| (at.x, *mirrored))
        .collect();
    assert_eq!(looks, [(125.0, false), (323.0, true)]);
}

const WASHING_POST: ([f32; 4], f32) = ([0.0, 0.0, 16.0, 32.0], 6.0);
const TELEPHONE_HEAD: ([f32; 4], f32) = ([0.0, 40.0, 32.0, 72.0], 25.0);
const TELEPHONE_POLE: ([f32; 4], f32) = ([0.0, 80.0, 32.0, 96.0], 25.0);
const TELEPHONE_FOOT: ([f32; 4], f32) = ([0.0, 96.0, 32.0, 128.0], 25.0);

/// The places of a picture from the left to the right and from the top down, and if
/// it is mirrored.
fn pictures(app: &mut App, (rect, depth): ([f32; 4], f32)) -> Vec<(Vec2, bool)> {
    let [x0, y0, x1, y1] = rect;
    let rect = Rect::new(x0, y0, x1, y1);
    let world = app.world_mut();
    let mut all = world.query::<(&Transform, &Sprite)>();
    let is_it = |(tf, sprite): &(&Transform, &Sprite)| {
        sprite.rect == Some(rect) && (tf.translation.z - layer(depth)).abs() < 0.01
    };
    let found = all.iter(world).filter(is_it);
    let mut found: Vec<_> = found
        .map(|(tf, sprite)| (tf.translation.truncate(), sprite.flip_x))
        .collect();
    found.sort_by(|(a, _), (b, _)| a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y)));
    found
}

#[test]
fn every_kind_of_post_has_its_own_picture() {
    let mut app = valley(0, JUNGLE, POST, &[(4, 20), (24, 10)]);
    let post = ([0.0, 0.0, 16.0, 32.0], 5.0);
    let places = [
        (Vec2::new(64.0, 312.0), false),
        (Vec2::new(384.0, 152.0), false),
    ];
    assert_eq!(pictures(&mut app, post), places);

    let mut app = valley(0, CITY, WITH_BOX, &[(4, 3), (24, 3)]);
    let heads = [
        (Vec2::new(64.0, 56.0), false),
        (Vec2::new(384.0, 56.0), false),
    ];
    assert_eq!(pictures(&mut app, TELEPHONE_HEAD), heads);
    let boxes = pictures(&mut app, ([0.0, 128.0, 32.0, 160.0], 2.3));
    assert_eq!(boxes.len(), 2);
    assert_near(boxes[0].0, Vec2::new(63.0, 38.83));

    let mut app = valley(0, HELL, POST, &[(24, 6), (4, 10)]);
    let head = ([0.0, 0.0, 16.0, 32.0], 8.0);
    let heads = [
        (Vec2::new(64.0, 163.0), false),
        (Vec2::new(384.0, 99.0), true),
    ];
    assert_eq!(pictures(&mut app, head), heads);
}

#[test]
fn posts_in_one_place_do_not_share_a_depth() {
    let posts = [(4, 10), (24, 10), (24, 10), (36, 10)];
    let mut app = valley(0, CITY, TELEPHONE, &posts);
    let world = app.world_mut();
    let mut all = world.query::<(&Transform, &Sprite)>();
    let [x0, y0, x1, y1] = TELEPHONE_HEAD.0;
    let is_head = |sprite: &Sprite| sprite.rect == Some(Rect::new(x0, y0, x1, y1));
    let heads = all.iter(world).filter(|(_, sprite)| is_head(sprite));
    let depths: HashSet<_> = heads.map(|(tf, _)| tf.translation.z.to_bits()).collect();
    assert_eq!(depths.len(), 4);
}

/// `SeagullPerch` of the telephone poles.
#[test]
fn seagulls_sit_on_telephone_poles_only() {
    let posts: Vec<_> = (0..30).map(|x| (x + 4, 8 + x % 3)).collect();
    let gulls = |kind| {
        let mut app = valley(0, CITY, kind, &posts);
        let world = app.world_mut();
        world.query::<&crate::cross::Gull>().iter(world).count()
    };
    // Three places on each, every fifth is taken.
    assert!((8..30).contains(&gulls(TELEPHONE)), "{}", gulls(TELEPHONE));
    assert_eq!(gulls(POST), 0);
}

/// `GeneratePole`.
#[test]
fn a_pole_reaches_down_to_the_ground() {
    let mut app = valley(0, CITY, TELEPHONE, &[(4, 6), (24, 3)]);
    let of = |found: Vec<(Vec2, bool)>, x| {
        let column = found.into_iter().filter(|(at, _)| at.x == x);
        column.map(|(at, _)| at.y).collect::<Vec<_>>()
    };
    let poles = pictures(&mut app, TELEPHONE_POLE);
    assert_eq!(of(poles.clone(), 64.0), [80.0, 64.0, 48.0, 32.0]);
    assert_eq!(of(poles, 384.0), [32.0]);
    let feet = pictures(&mut app, TELEPHONE_FOOT);
    let foot = 16.0 - 8.0;
    assert_eq!(
        feet,
        [
            (Vec2::new(64.0, foot), false),
            (Vec2::new(384.0, foot), false)
        ]
    );

    // Over a pit it ends in the air, and a wooden post has none.
    let mut app = valley(0, CITY, TELEPHONE, &[]);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(0);
    string(&mut app, CITY, TELEPHONE, &[(4, 4), (24, 4)]);
    let poles = pictures(&mut app, TELEPHONE_POLE);
    assert_eq!(of(poles, 64.0), [48.0, 32.0, 16.0]);
    assert!(pictures(&mut app, TELEPHONE_FOOT).is_empty());
    let mut app = slope(0);
    assert!(pictures(&mut app, TELEPHONE_POLE).is_empty());
}

#[test]
fn one_can_stand_on_a_telephone_pole() {
    let mut app = valley(0, CITY, TELEPHONE, &[(4, 6), (24, 6)]);
    step_app(&mut app, PlayerInput::default());
    put(&mut app, Vec2::new(60.0, 120.0), Vec2::ZERO);
    run_for(&mut app, 0.6, PlayerInput::default());
    let (feet, is_grounded, _) = player_state(&mut app);
    assert!(is_grounded);
    assert!((feet.y - 95.9).abs() < 0.1, "{feet}");
}

/// `makeGroundUnderneathSteel` and `makeGroundAtSidesSteel`.
#[test]
fn the_ground_of_a_post_turns_to_steel() {
    let steel = |theme, kind, posts: &[(i32, i32)], walls: &[(usize, usize)]| {
        let mut app = valley(0, theme, kind, &[]);
        for &(x, y) in walls {
            app.world_mut().resource_mut::<TerrainGrid>().cells[y][x] = 2;
        }
        string(&mut app, theme, kind, posts);
        let grid = app.world().resource::<TerrainGrid>();
        let mut steel: Vec<_> = grid.steel_on_collapse.iter().copied().collect();
        steel.sort_unstable();
        steel
    };
    // Up to 96 px below it, and only the first one.
    let posts = [(4, 6), (24, 7)];
    assert_eq!(steel(JUNGLE, POST, &posts, &[]), [(4, 0)]);
    assert_eq!(steel(JUNGLE, POST, &posts, &[(4, 3), (5, 5)]), [(4, 3)]);
    assert_eq!(steel(HELL, POST, &posts, &[]), [(4, 0)]);
    assert_eq!(steel(CITY, TELEPHONE, &posts, &[]), []);
    let walls = [(3, 6), (5, 6), (4, 5), (25, 7)];
    assert_eq!(
        steel(CITY, WASHING, &posts, &walls),
        [(3, 6), (5, 6), (25, 7)]
    );
}

#[test]
fn a_falling_hero_is_caught_and_slides_down() {
    let mut app = slope(0);
    catch(&mut app, 100.0);
    let from = player_state(&mut app).0;
    run_for(&mut app, 0.5, PlayerInput::default());
    let (feet, is_grounded, _) = player_state(&mut app);
    assert!(rides(&app) && !is_grounded);
    // 200 px/s along the cable.
    let way = 200.0 * 0.5 * 2.0 / 5.0_f32.sqrt();
    assert!((feet.x - from.x - way).abs() < 0.01, "{from} {feet}");
    assert_eq!(player_full(&mut app).0.vel, Vec2::ZERO);

    let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
    catch(&mut app, 100.0);
    let from = player_state(&mut app).0.x;
    run_for(&mut app, 0.5, PlayerInput::default());
    let x = player_state(&mut app).0.x;
    assert!((x - from - 80.0).abs() < 0.01, "{from} {x}");
}

/// 16 px below the cable, and up to 16 px more in the middle.
#[test]
fn the_cable_sags_under_him() {
    let mut app = slope(0);
    catch(&mut app, 80.0);
    let line = lines(&app)[0];
    let mut last = 0.0;
    for x in [224.0, 300.0] {
        while player_state(&mut app).0.x < x {
            step_app(&mut app, PlayerInput::default());
        }
        let feet = player_state(&mut app).0;
        let part = (feet.x - line.from.x) / (line.to.x - line.from.x);
        let sag = 32.0 * (0.5 - (0.5 - part).abs());
        let hangs = height(&line, feet.x) - feet.y;
        // He follows the cable with a delay.
        assert!((hangs - 16.0 - sag).abs() < 4.0, "{hangs} {sag}");
        assert!(last == 0.0 || hangs < last - 4.0, "{last} {hangs}");
        last = hangs;
    }
}

#[test]
fn only_one_who_comes_from_above_is_caught() {
    let is_caught = |dx: f32, dy: f32, vel: Vec2, input| {
        let mut app = slope(0);
        let y = height(&lines(&app)[0], 200.0) - 16.0;
        put(&mut app, Vec2::new(200.0 + dx, y + dy), vel);
        step_app(&mut app, input);
        rides(&app)
    };
    let idle = PlayerInput::default();
    let falls = Vec2::new(0.0, -10.0);
    assert!(is_caught(0.0, 5.5, falls, idle));
    assert!(!is_caught(0.0, 6.5, falls, idle));
    assert!(!is_caught(0.0, -0.5, falls, idle));
    assert!(!is_caught(0.0, 5.5, Vec2::new(0.0, 10.0), idle));
    // He would miss it in the next frame.
    assert!(is_caught(0.0, 7.5, Vec2::new(0.0, -400.0), idle));
    assert!(!is_caught(0.0, 8.5, Vec2::new(0.0, -400.0), idle));
    // The cable comes up before him, or falls away.
    assert!(is_caught(0.0, 11.5, Vec2::new(-200.0, -500.0), idle));
    assert!(!is_caught(0.0, 12.5, Vec2::new(-200.0, -500.0), idle));
    assert!(is_caught(0.0, 7.5, Vec2::new(200.0, -500.0), idle));
    assert!(!is_caught(0.0, 8.5, Vec2::new(200.0, -500.0), idle));
    assert!(!is_caught(0.0, 5.5, falls, hold(false, true, false, false)));
    // Beyond the posts.
    assert!(is_caught(-135.0, 69.5, falls, idle));
    assert!(!is_caught(-137.0, 69.5, falls, idle));
    // At the lower one it throws him off at once.
    let speed = |x| {
        let mut app = slope(0);
        put(&mut app, Vec2::new(x, 146.5), falls);
        step_app(&mut app, idle);
        player_full(&mut app).0.vel.x
    };
    assert!(speed(383.0) > 50.0);
    assert_eq!(speed(385.0), 0.0);
}

/// Down keeps him from it: nothing slows him or throws him aside.
#[test]
fn he_falls_past_the_cable_with_down() {
    let mut app = slope(0);
    let y = height(&lines(&app)[0], 200.0) - 14.0;
    put(&mut app, Vec2::new(200.0, y), Vec2::new(0.0, -100.0));
    run_for(&mut app, 0.1, hold(false, true, false, false));
    let vel = player_full(&mut app).0.vel;
    assert!(vel.x == 0.0 && vel.y < -200.0, "{vel}");
}

/// What he did before is over.
#[test]
fn he_takes_hold_in_the_middle_of_a_flip() {
    let mut app = slope(0);
    let y = height(&lines(&app)[0], 200.0) - 14.0;
    put(&mut app, Vec2::new(200.0, y), Vec2::new(0.0, -100.0));
    add_ladder(&mut app, 13);
    let mut q = app.world_mut().query::<&mut Player>();
    let mut player = q.single_mut(app.world_mut()).unwrap();
    player.grounded = true;
    player.ducking = true;
    player.on_ladder = true;
    player.wall_dir = 1;
    player.coyote = 0.1;
    player.jump_buffer = 0.1;
    player.jump_hold = 0.1;
    player.frame = 9;
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    buffs.acrobatics.flipping = true;
    buffs.acrobatics.flip_frames = 9;
    step_app(&mut app, PlayerInput::default());
    assert!(rides(&app));
    let player = player_full(&mut app).0;
    assert!(!player.grounded && !player.ducking && !player.on_ladder);
    assert_eq!(player.wall_dir, 0);
    assert_eq!(
        (player.coyote, player.jump_buffer, player.jump_hold),
        (0.0, 0.0, 0.0)
    );
    assert_eq!(body_cell(&mut app), (23, 3));
}

/// `ZipLine.DetachUnit`: a third of the speed stays with him, two thirds die away.
#[test]
fn he_falls_off_before_the_lower_end() {
    let mut app = slope(0);
    catch(&mut app, 200.0);
    let (vel, push) = thrown(&mut app, PlayerInput::default());
    let along = 2.0 / 5.0_f32.sqrt() * 200.0;
    assert_near(vel, Vec2::new(along * 0.33, along * -0.5 + FALL));
    assert!((push - along * 0.66 * LASTS).abs() < 0.01, "{push}");
    let x = player_state(&mut app).0.x;
    // Within 16 px along the cable.
    assert!((369.0..373.0).contains(&x), "{x}");
    // He is still above it: it catches him and throws him once more.
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(!rides(&app));
    assert!((player_full(&mut app).0.vel.x - along * 0.66).abs() < 0.01);
    assert!(player_state(&mut app).0.x > x + 30.0);
}

/// `SetVelocity` keeps to 200 px/s.
#[test]
fn a_cable_does_not_throw_a_fast_hero_faster() {
    let mut app = slope(0);
    let y = height(&lines(&app)[0], 375.0) - 14.0;
    put(&mut app, Vec2::new(375.0, y), Vec2::new(190.0, -100.0));
    step_app(&mut app, PlayerInput::default());
    assert!(!rides(&app));
    let (player, _) = player_full(&mut app);
    assert!((190.0..=200.0).contains(&player.vel.x), "{}", player.vel);
}

#[test]
fn he_climbs_back_hand_over_hand() {
    let mut app = slope(0);
    catch(&mut app, 200.0);
    let from = player_state(&mut app).0.x;
    run_for(&mut app, 0.5, left());
    let x = player_state(&mut app).0.x;
    let way = 60.0 * 0.5 * 2.0 / 5.0_f32.sqrt();
    assert!((from - x - way).abs() < 0.01, "{from} {x}");
    assert_eq!(player_full(&mut app).0.facing, -1.0);
    let (col, row) = body_cell(&mut app);
    assert!(row == 3 && (11..23).contains(&col), "{col} {row}");
    assert!(!gun_visible(&mut app));
    let mut app = slope(0);
    catch(&mut app, 200.0);
    let cells = [0.05, 0.25, 0.5].map(|seconds| {
        run_for(&mut app, seconds, left());
        body_cell(&mut app)
    });
    // 12 frames of 0.0667 s.
    assert_eq!(cells, [(11, 3), (15, 3), (11, 3)]);

    // He lets go 8 px before the upper post, and has no speed then.
    let (vel, push) = thrown(&mut app, left());
    assert_eq!((vel.y, push), (FALL, 0.0));
    assert!(vel.x <= 0.0);
    let x = player_state(&mut app).0.x;
    assert!((70.0..73.0).contains(&x), "{x}");
}

/// On the way to the left it is the other way round.
#[test]
fn he_climbs_back_to_the_right_as_well() {
    let mut app = valley(0, JUNGLE, POST, &[(4, 10), (24, 20)]);
    catch(&mut app, 200.0);
    let from = player_state(&mut app).0.x;
    run_for(&mut app, 0.25, right());
    let above = player_state(&mut app).0.x;
    assert!((above - from - 13.4).abs() < 0.1, "{from} {above}");
    run_for(&mut app, 0.25, PlayerInput::default());
    let below = player_state(&mut app).0.x;
    assert!((above - below - 44.7).abs() < 0.1, "{above} {below}");
    let (vel, push) = thrown(&mut app, PlayerInput::default());
    assert_near(vel, Vec2::new(-59.03, -89.44 + FALL));
    assert!((push + 118.06 * LASTS).abs() < 0.1, "{push}");
    let x = player_state(&mut app).0.x;
    assert!((72.0..76.0).contains(&x), "{x}");

    // He climbs up to the upper post itself.
    let mut app = valley(0, JUNGLE, POST, &[(4, 10), (24, 20)]);
    catch(&mut app, 360.0);
    thrown(&mut app, right());
    let x = player_state(&mut app).0.x;
    assert!((384.0..386.0).contains(&x), "{x}");
}

/// `num5 > -16f`: near the lower end only `left` keeps him on a cable to the right.
/// On one to the left nothing does, and climbing takes him off even before
/// (`ziplineProgress > Mathf.Abs(fromAnchorPoint.x - toAnchorPoint.x) - 8f`).
#[test]
fn near_the_lower_end_he_can_still_climb_back_to_the_left() {
    let is_held = |posts: &[(i32, i32)], x, input| {
        let mut app = valley(0, JUNGLE, POST, posts);
        let y = height(&lines(&app)[0], x);
        put(&mut app, Vec2::new(x, y - 14.0), Vec2::new(0.0, -100.0));
        step_app(&mut app, input);
        rides(&app)
    };
    let to_the_right = [(4, 20), (24, 10)];
    assert!(is_held(&to_the_right, 374.0, left()));
    assert!(!is_held(&to_the_right, 374.0, right()));
    let to_the_left = [(4, 10), (24, 20)];
    assert!(is_held(&to_the_left, 110.0, right()));
    assert!(!is_held(&to_the_left, 100.0, right()));
    assert!(is_held(&to_the_left, 100.0, left()));
    assert!(!is_held(&to_the_left, 74.0, left()));
    let less_steep = [(4, 10), (24, 12)];
    assert!(is_held(&less_steep, 82.0, right()));
    assert!(!is_held(&less_steep, 77.0, right()));
}

/// `gunSpriteHangingFrame`.
#[test]
fn he_hangs_on_one_hand_and_shoots_with_the_other() {
    let mut app = slope(0);
    catch(&mut app, 150.0);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert_eq!(body_cell(&mut app), (25, 3));
    assert!(gun_visible(&mut app));
    assert_eq!(gun_cell(&mut app), (6, 0));
    run_for(&mut app, 0.4, PlayerInput::default());
    assert_eq!(body_cell(&mut app), (28, 3));

    let fires = PlayerInput {
        fire_held: true,
        ..left()
    };
    let x = player_state(&mut app).0.x;
    run_for(&mut app, 0.3, fires);
    assert_eq!(player_state(&mut app).0.x, x);
    assert_eq!(body_cell(&mut app), (28, 3));
    assert!(gun_cell(&mut app).0 > 6);
    let world = app.world_mut();
    assert!(world.query::<&Bullet>().iter(world).count() > 0);
}

/// `AnimateZipline` does not call `SetGunPosition`.
#[test]
fn the_gun_stays_where_it_was_in_the_fall() {
    for (speed, up) in [(-100.0, 2.0), (-20.0, 1.0)] {
        let mut app = slope(0);
        let y = height(&lines(&app)[0], 150.0) - 14.0;
        put(&mut app, Vec2::new(150.0, y), Vec2::new(0.0, speed));
        run_for(&mut app, 0.2, PlayerInput::default());
        assert!(rides(&app));
        let feet = player_state(&mut app).0;
        let world = app.world_mut();
        let mut guns = world.query_filtered::<&Transform, With<GunVisual>>();
        let gun = guns.single(world).unwrap().translation.y;
        assert!((gun - feet.y - SPRITE_OFFSET_Y - up).abs() < 0.01, "{gun}");
    }
}

/// With one hand on the cable there is no second gun: `gunFrame = 3` instead of 6,
/// or 5 of `ColJamesBrodock`.
#[test]
fn he_shoots_with_one_gun_only() {
    let frames = |id, on_cable: bool| {
        let mut app = slope(id);
        if on_cable {
            catch(&mut app, 100.0);
        } else {
            put(&mut app, Vec2::new(200.0, 8.0), Vec2::ZERO);
            run_for(&mut app, 0.1, PlayerInput::default());
        }
        let mut highest = 0;
        for n in 0..60 {
            let shot = PlayerInput {
                fire_held: n % 30 < 20,
                fire_just_pressed: n % 30 == 0,
                ..default()
            };
            step_app(&mut app, shot);
            assert_eq!(rides(&app), on_cable, "{id}");
            if on_cable {
                let buffs = app.world().resource::<ActiveSpecialBuffs>();
                assert!(!buffs.dual_muzzle_alt && !buffs.broney_ross.rear_hand);
                assert!(player_full(&mut app).0.gun_frame <= 3, "{id}");
            }
            highest = highest.max(gun_cell(&mut app).0);
        }
        highest
    };
    for (id, hand, two) in [(4, 9, 6), (9, 6, 6), (15, 9, 6), (41, 9, 6), (21, 6, 5)] {
        assert_eq!(frames(id, false), two, "{id}");
        assert_eq!(frames(id, true), hand + 3, "{id}");
    }
}

/// `Predabro.UseFire`: the spear in his free hand.
#[test]
fn brodator_draws_his_spear_on_the_cable() {
    let mut app = slope(26);
    catch(&mut app, 100.0);
    let fires = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.2, fires);
    assert!(rides(&app));
    assert_eq!(gun_cell(&mut app), (12, 0));
}

fn gun_cell(app: &mut App) -> (usize, usize) {
    let world = app.world_mut();
    let mut guns = world.query_filtered::<&Sprite, With<GunVisual>>();
    let corner = guns.single(world).unwrap().rect.unwrap().min;
    let size = guns.single(world).unwrap().custom_size.unwrap();
    ((corner.x / size.x) as usize, (corner.y / size.y) as usize)
}

#[test]
fn every_bro_hangs_on_with_his_own_hand() {
    for id in 0..bro_defs::BROS.len() {
        let mut app = slope(id);
        catch(&mut app, 150.0);
        run_for(&mut app, 0.6, PlayerInput::default());
        assert!(rides(&app), "{id}");
        assert_eq!(body_cell(&mut app), (28, 3), "{id}");
        assert!(gun_visible(&mut app), "{id}");
        let hand = match id {
            14 => (11, 1),
            4 | 15 | 35 | 41 => (9, 0),
            10 | 44 => (11, 0),
            16 | 42 => (12, 0),
            30 => (7, 0),
            _ => (6, 0),
        };
        assert_eq!(gun_cell(&mut app), hand, "{id}");
    }
}

#[test]
fn he_lets_go_with_down_and_jumps_off() {
    let mut app = slope(0);
    catch(&mut app, 150.0);
    let (vel, push) = thrown(&mut app, hold(false, true, false, false));
    let along = 2.0 / 5.0_f32.sqrt() * 200.0;
    assert_near(vel, Vec2::new(along * 0.33, along * -0.5));
    assert!((push - along * 0.66).abs() < 0.01, "{push}");

    let mut app = slope(0);
    catch(&mut app, 150.0);
    // Up does not jump.
    run_for(&mut app, 0.1, hold(true, false, false, false));
    let up = PlayerInput {
        jump_just_pressed: true,
        ..hold(true, false, false, false)
    };
    step_app(&mut app, up);
    assert!(rides(&app));
    let jump = PlayerInput {
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        jump_held: true,
        ..default()
    };
    let (vel, _) = thrown(&mut app, jump);
    assert_near(vel, Vec2::new(along * 0.33, bro_defs::BROS[0].jump_force));
}

/// `isTelephonePole`.
#[test]
fn a_telephone_line_throws_him_up() {
    let throw = |posts: &[(i32, i32)], input| {
        let mut app = valley(0, CITY, TELEPHONE, posts);
        catch(&mut app, 200.0);
        thrown(&mut app, input)
    };
    let steep = [(4, 20), (24, 10)];
    let dir = Vec2::new(308.0, -160.0).normalize();
    let along = 200.0 * dir.x;
    let (vel, push) = throw(&steep, PlayerInput::default());
    assert_near(vel, Vec2::new(along * 0.33, 280.0 + FALL));
    assert_eq!(push, 5.0 * LASTS);
    // Not when he lets go himself.
    let (vel, push) = throw(&steep, hold(false, true, false, false));
    assert_near(vel, Vec2::new(along * 0.33, 200.0 * dir.y));
    assert!((push - along * 0.66).abs() < 0.01, "{push}");
    // He flies where he looks.
    let (vel, push) = throw(&steep, left());
    assert!(vel.x <= -along * 0.33 && vel.y == 280.0 + FALL, "{vel}");
    assert_eq!(push, -5.0 * LASTS);
    let level = [(4, 10), (24, 10)];
    let (vel, push) = throw(&level, PlayerInput::default());
    assert_near(vel, Vec2::new(66.0, 280.0 + FALL));
    assert_eq!(push, 5.0 * LASTS);
    let mut app = valley(0, CITY, TELEPHONE, &level);
    look_left(&mut app);
    catch(&mut app, 200.0);
    let (vel, push) = thrown(&mut app, PlayerInput::default());
    assert_near(vel, Vec2::new(-66.0, 280.0 + FALL));
    assert_eq!(push, -5.0 * LASTS);
}

/// `IsHorizontalZipline`.
#[test]
fn on_a_level_cable_he_goes_where_he_looks() {
    let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
    let line = lines(&app)[0];
    look_left(&mut app);
    catch(&mut app, 250.0);
    let x = |app: &mut App| player_state(app).0.x;
    let from = x(&mut app);
    run_for(&mut app, 0.25, PlayerInput::default());
    let there = x(&mut app);
    assert!((from - there - 40.0).abs() < 0.01, "{from} {there}");
    // Against his way he climbs, and hangs still after it.
    run_for(&mut app, 0.25, right());
    let back = x(&mut app);
    assert!((back - there - 15.0).abs() < 0.01, "{there} {back}");
    run_for(&mut app, 0.25, PlayerInput::default());
    assert_eq!(x(&mut app), back);
    assert_eq!(body_cell(&mut app).1, 3);
    run_for(&mut app, 0.25, left());
    assert!((back - x(&mut app) - 15.0).abs() < 0.01);
    // He climbs up to 8 px before the post.
    let (vel, push) = thrown(&mut app, left());
    assert_eq!((vel.y, push), (FALL, 0.0));
    let off = x(&mut app) - line.from.x;
    assert!((7.0..9.0).contains(&off), "{off}");

    // Near the end he can still turn back.
    for (input, is_held) in [(left(), false), (right(), true)] {
        let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
        look_left(&mut app);
        catch(&mut app, line.from.x + 18.0);
        step_app(&mut app, input);
        assert_eq!(rides(&app), is_held);
    }

    // The same to the right. Before that he slides on with the key held.
    let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
    look_left(&mut app);
    catch(&mut app, 350.0);
    run_for(&mut app, 0.1, left());
    assert!(body_cell(&mut app).0 >= 23 && gun_visible(&mut app));
    let there = x(&mut app);
    assert!((330.0..333.0).contains(&there), "{there}");
    let (vel, push) = thrown(&mut app, right());
    assert_eq!((vel.y, push), (FALL, 0.0));
    let off = line.to.x - x(&mut app);
    assert!((5.0..9.0).contains(&off), "{off}");
}

/// While he hangs still, nothing flies off the cable, and it is silent.
#[test]
fn a_level_cable_is_silent_while_he_hangs_still() {
    let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
    catch(&mut app, 200.0);
    run_for(&mut app, 0.3, left());
    drained(&mut app);
    run_for(&mut app, 0.3, PlayerInput::default());
    assert!(rides(&app));
    assert!(body_cell(&mut app).0 >= 23 && gun_visible(&mut app));
    assert!(drained(&mut app).is_empty());
    assert!(!voice(&mut app).runs);
}

#[test]
fn a_slide_to_the_left_ends_before_the_post_as_well() {
    let mut app = valley(0, CITY, WASHING, &[(4, 20), (24, 20)]);
    let line = lines(&app)[0];
    look_left(&mut app);
    catch(&mut app, 200.0);
    let (vel, push) = thrown(&mut app, PlayerInput::default());
    assert_near(vel, Vec2::new(160.0 * 0.33, FALL));
    assert!((push + 160.0 * 0.66 * LASTS).abs() < 0.01, "{push}");
    let off = player_state(&mut app).0.x - line.from.x;
    assert!((13.0..16.0).contains(&off), "{off}");
}

#[test]
fn a_dead_hero_and_the_next_one_do_not_hang_on() {
    let mut app = slope(0);
    catch(&mut app, 150.0);
    let mut q = app.world_mut().query::<&mut PlayerLife>();
    q.single_mut(app.world_mut()).unwrap().dead = true;
    step_app(&mut app, PlayerInput::default());
    assert!(!rides(&app));
    step_app(&mut app, PlayerInput::default());
    assert!(!rides(&app));

    let mut app = slope(0);
    catch(&mut app, 150.0);
    app.insert_resource(ActiveBroDef(bro_defs::BROS[2]));
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    buffs.clear_modes();
    assert!(!rides(&app));
}

/// `attachedToZipline.DetachUnit` in `Blade`, `Broden`, `BrocSnipes`, and `TankBroTank`.
#[test]
fn a_dash_and_a_tank_take_him_off_the_cable() {
    for id in [6, 30, 45] {
        let mut app = slope(id);
        catch(&mut app, 150.0);
        run_for(&mut app, 0.1, PlayerInput::default());
        let special = PlayerInput {
            special_just_pressed: true,
            special_held: true,
            ..default()
        };
        run_for(&mut app, 0.5, special);
        assert!(!rides(&app), "{id}");
    }
    // The others hang on.
    let mut app = slope(0);
    catch(&mut app, 100.0);
    let special = PlayerInput {
        special_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.5, special);
    assert!(rides(&app));
}

/// `Nebro.FireWeapon`.
#[test]
fn anderbro_dashes_off_the_cable_when_he_strikes() {
    let mut app = slope(14);
    catch(&mut app, 150.0);
    run_for(&mut app, 0.2, PlayerInput::default());
    let fires = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.1, fires);
    assert!(!rides(&app));
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    assert_eq!(buffs.anderbro_airdash_dir, AirDashDir::Right);
    assert!(buffs.blast_x > 50.0, "{}", buffs.blast_x);

    let mut app = slope(14);
    look_left(&mut app);
    catch(&mut app, 150.0);
    // The dash button does nothing on a cable.
    let dashes = PlayerInput {
        dash_held: true,
        ..left()
    };
    run_for(&mut app, 0.2, dashes);
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    assert_eq!(buffs.anderbro_airdash_dir, AirDashDir::None);
    assert!(rides(&app));
    run_for(&mut app, 0.1, fires);
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    assert_eq!(buffs.anderbro_airdash_dir, AirDashDir::Left);
}

#[test]
fn he_does_not_grab_a_ladder_from_the_cable() {
    let mut app = slope(0);
    add_ladder(&mut app, 12);
    catch(&mut app, 150.0);
    let up = hold(true, false, false, false);
    while player_state(&mut app).0.x < 210.0 {
        step_app(&mut app, up);
        assert!(rides(&app) && !player_state(&mut app).2);
    }
}

/// `ShouldUnitAttach`: `BronanTheBrobarian.UsingSpecial`.
#[test]
fn a_slam_and_a_tank_go_past_the_cable() {
    let mut app = slope(17);
    let y = height(&lines(&app)[0], 200.0);
    put(&mut app, Vec2::new(200.0, y - 8.0), Vec2::ZERO);
    let special = PlayerInput {
        special_just_pressed: true,
        special_held: true,
        ..default()
    };
    step_app(&mut app, special);
    while !player_state(&mut app).1 {
        step_app(&mut app, PlayerInput::default());
        assert!(!rides(&app));
    }

    let mut app = slope(33);
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    buffs.tank_bro.piloting = Some(Entity::PLACEHOLDER);
    put(&mut app, Vec2::new(200.0, y - 14.0), Vec2::new(0.0, -100.0));
    step_app(&mut app, PlayerInput::default());
    assert!(!rides(&app));
}

fn drained(app: &mut App) -> Vec<VfxEvent> {
    let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    events.drain().collect()
}

/// `CreateGrindingSparkShower` and `CreateBloodParticlesSmall`.
#[test]
fn he_strikes_sparks_and_blood_out_of_the_cable() {
    let spray = |theme, input| {
        let mut app = valley(0, theme, POST, &[(4, 20), (24, 10)]);
        catch(&mut app, 150.0);
        run_for(&mut app, 0.3, PlayerInput::default());
        drained(&mut app);
        let (mut sparks, mut drops) = (0, 0);
        for _ in 0..27 {
            step_app(&mut app, input);
            let hand = player_state(&mut app).0 + Vec2::new(5.0, 18.0);
            for event in drained(&mut app) {
                match event {
                    VfxEvent::Dots { pos, count, .. } => {
                        assert_near(pos, hand);
                        sparks += usize::from(count);
                    }
                    VfxEvent::Blood { pos, count, .. } => {
                        assert_near(pos, hand);
                        drops += usize::from(count);
                    }
                    _ => {}
                }
            }
        }
        (sparks, drops)
    };
    // Every 0.075 s.
    assert_eq!(spray(JUNGLE, PlayerInput::default()), (24, 0));
    assert_eq!(spray(HELL, PlayerInput::default()), (0, 6));
    assert_eq!(spray(JUNGLE, left()), (0, 0));

    let mut app = valley(0, JUNGLE, POST, &[(4, 10), (24, 20)]);
    look_left(&mut app);
    catch(&mut app, 300.0);
    drained(&mut app);
    let mut places = vec![];
    while places.is_empty() {
        step_app(&mut app, PlayerInput::default());
        let feet = player_state(&mut app).0;
        let events = drained(&mut app).into_iter();
        places.extend(events.filter_map(|event| match event {
            VfxEvent::Dots { pos, vel, .. } => Some((pos - feet, vel)),
            _ => None,
        }));
    }
    assert_near(places[0].0, Vec2::new(-5.0, 18.0));
    assert_eq!(places[0].1, Vec2::new(-60.0, 0.0));
}

/// The two ends of every piece of the cable from the left to the right.
fn pieces(app: &mut App) -> Vec<(Vec2, Vec2)> {
    let world = app.world_mut();
    let mut halves = world.query_filtered::<(&Transform, &Sprite), With<CablePiece>>();
    let ends = halves.iter(world).map(|(tf, sprite)| {
        let half = sprite.custom_size.unwrap().x * 0.5;
        let end = |x| tf.transform_point(Vec3::X * x).truncate();
        (end(-half), end(half))
    });
    let mut ends: Vec<_> = ends.filter(|(a, b)| a != b).collect();
    ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    ends
}

#[test]
fn the_cable_runs_through_his_hand() {
    for posts in [[(4, 20), (24, 10)], [(4, 10), (24, 20)]] {
        let mut app = valley(0, JUNGLE, POST, &posts);
        step_app(&mut app, PlayerInput::default());
        let line = lines(&app)[0];
        let (left, right) = if line.from.x < line.to.x {
            (line.from, line.to)
        } else {
            (line.to, line.from)
        };
        let whole = pieces(&mut app);
        assert_eq!(whole.len(), 1);
        assert_near(whole[0].0, left);
        assert_near(whole[0].1, right);

        catch(&mut app, 224.0);
        run_for(&mut app, 0.2, PlayerInput::default());
        let hand = player_state(&mut app).0 + Vec2::new(4.0, 19.0);
        let bent = pieces(&mut app);
        assert_eq!(bent.len(), 2);
        assert_near(bent[0].0, left);
        assert_near(bent[0].1, hand);
        assert_near(bent[1].0, hand);
        assert_near(bent[1].1, right);

        run_for(&mut app, 1.0, hold(false, true, false, false));
        assert_eq!(pieces(&mut app).len(), 1);
    }
}

#[test]
fn only_the_cable_that_he_holds_bends_and_sings() {
    let posts = [(4, 14), (24, 4), (4, 10), (24, 20)];
    let mut app = valley(0, JUNGLE, POST, &posts);
    look_left(&mut app);
    let line = lines(&app)[1];
    let y = height(&line, 330.0) - 14.0;
    put(&mut app, Vec2::new(330.0, y), Vec2::new(0.0, -100.0));
    run_for(&mut app, 0.3, PlayerInput::default());
    assert!(rides(&app));
    let hand = player_state(&mut app).0 + Vec2::new(-4.0, 19.0);
    let ends = pieces(&mut app);
    assert_eq!(ends.len(), 3);
    let knots = ends.iter().filter(|(_, end)| end.distance(hand) < 0.05);
    assert_eq!(knots.count(), 1);
    let world = app.world_mut();
    let mut voices = world.query::<(&Transform, &Engine)>();
    let sings: Vec<_> = voices
        .iter(world)
        .filter(|(_, engine)| engine.runs)
        .map(|(tf, _)| tf.translation.truncate())
        .collect();
    assert_eq!(sings, [Vec2::new(224.0, 240.0)]);
}

/// While it still pulls him up, the cable is straight.
#[test]
fn a_hand_above_the_cable_does_not_lift_it() {
    let mut app = slope(0);
    let line = lines(&app)[0];
    put(
        &mut app,
        Vec2::new(200.0, height(&line, 200.0) - 10.5),
        Vec2::NEG_Y,
    );
    step_app(&mut app, PlayerInput::default());
    assert!(rides(&app));
    let feet = player_state(&mut app).0;
    let knot = pieces(&mut app)[0].1;
    assert_near(knot, Vec2::new(feet.x, height(&line, feet.x)));
}

/// `WashingLineHangingItem`: every column of the clothes, its middle and its height.
fn clothes(app: &mut App) -> Vec<(Vec2, f32)> {
    let world = app.world_mut();
    let mut all = world.query_filtered::<(&Transform, &Sprite), With<Cloth>>();
    let all = all.iter(world);
    let mut all: Vec<_> = all
        .map(|(tf, sprite)| {
            let rect = sprite.rect.unwrap();
            assert_eq!((rect.width(), rect.height()), (1.0, 14.0));
            let size = sprite.custom_size.unwrap();
            assert_eq!(size.x, 1.0);
            (tf.translation.truncate(), size.y)
        })
        .collect();
    all.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    all
}

#[test]
fn clothes_hang_on_a_washing_line() {
    let mut app = valley(0, CITY, WASHING, &[(4, 10), (24, 14)]);
    step_app(&mut app, PlayerInput::default());
    let line = lines(&app)[0];
    let columns = clothes(&mut app);
    assert!(columns.len() > 40, "{}", columns.len());
    for (at, tall) in &columns {
        assert!(at.x > line.to.x + 2.0 && at.x < line.from.x - 9.0, "{at}");
        let top = at.y + tall * 0.5;
        assert!(
            (top - height(&line, at.x) - 1.0).abs() < 0.01,
            "{at} {tall}"
        );
        assert!((tall - 14.0).abs() < 1.5, "{tall}");
    }
    // Each piece keeps its lower edge level.
    let mut edges: Vec<_> = columns.iter().map(|(at, tall)| at.y - tall * 0.5).collect();
    edges.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    assert!(edges.len() * 4 < columns.len(), "{}", edges.len());
    assert!(clothes(&mut slope(0)).is_empty());

    // They go down with it.
    catch(&mut app, 200.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    let below = clothes(&mut app);
    assert_eq!(below.len(), columns.len());
    let feet = player_state(&mut app).0;
    let near = |(at, _): &&(Vec2, f32)| (at.x - feet.x).abs() < 20.0;
    let sag = |all: &[(Vec2, f32)]| all.iter().filter(near).map(|(at, _)| at.y).sum::<f32>();
    assert!(sag(&below) < sag(&columns) - 50.0);
}

fn voice(app: &mut App) -> Engine {
    let world = app.world_mut();
    let mut voices = world.query::<&Engine>();
    voices.single(world).unwrap().clone()
}

/// `ZipLine.Update`: the coasting loop.
#[test]
fn the_cable_sings_while_he_slides() {
    let mut app = slope(0);
    step_app(&mut app, PlayerInput::default());
    assert!(!voice(&mut app).runs);
    catch(&mut app, 80.0);
    let first = voice(&mut app);
    assert!(first.runs);
    assert_eq!((first.volume, first.pitch), (0.0, 0.5));
    run_for(&mut app, 1.0, PlayerInput::default());
    let sings = voice(&mut app);
    assert!((0.3..0.35).contains(&sings.volume), "{sings:?}");
    assert!((0.75..0.8).contains(&sings.pitch), "{sings:?}");
    run_for(&mut app, 0.03, left());
    let fades = voice(&mut app);
    assert!(
        fades.runs && fades.volume < 0.1 && fades.pitch > 0.8,
        "{fades:?}"
    );
    run_for(&mut app, 0.1, left());
    assert!(!voice(&mut app).runs);
}

/// The hero of `level_hell1` comes into the level on its first cable.
#[test]
fn the_first_cable_of_hell_carries_the_hero_into_the_level() {
    let level = crate::level::load_mission_level(&local_assets_dir(), 14);
    let posts: Vec<_> = level.doodads.iter().filter(|d| d.dtype == 43).collect();
    let places: Vec<_> = posts.iter().map(|d| (d.x, d.y)).collect();
    assert_eq!(places, [(19, 11), (-4, 21), (196, 42), (220, 36)]);
    let mut app = valley(0, HELL, POST, &places[..2]);
    put(
        &mut app,
        Vec2::new(5.0, level.spawn_tile.1 as f32 * TILE - 8.0),
        Vec2::ZERO,
    );
    let (vel, _) = thrown_after_catch(&mut app);
    assert_eq!(vel.y, 280.0 + FALL);
    let x = player_state(&mut app).0.x;
    assert!((280.0..304.0).contains(&x), "{x}");
}

fn thrown_after_catch(app: &mut App) -> (Vec2, f32) {
    for _ in 0..60 {
        step_app(app, PlayerInput::default());
        if rides(app) {
            return thrown(app, PlayerInput::default());
        }
    }
    panic!("he fell past the cable");
}

#[test]
fn the_cables_of_the_city_follow_the_order_of_the_level() {
    let level = crate::level::load_mission_level(&local_assets_dir(), 12);
    let mut app = valley(0, CITY, POST, &[]);
    let grid = TerrainGrid::from_level(&level);
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    crate::ziplines::hang_ziplines(&mut world.commands(), &sprites, &grid, &level.doodads);
    world.flush();
    let columns = lines(&app)
        .iter()
        .map(|line| [line.from.x, line.to.x].map(|x| (x / TILE).round() as i32));
    let should = [
        [15, 22],
        [28, 22],
        [28, 34],
        [34, 41],
        [96, 100],
        [100, 96],
        [163, 171],
        [56, 52],
        [171, 179],
    ];
    let columns: Vec<_> = columns.collect();
    assert_eq!(columns.len(), should.len());
    for (is, should) in columns.iter().zip(should) {
        let off = is
            .iter()
            .zip(should)
            .map(|(a, b): (&i32, i32)| (a - b).abs());
        assert!(off.max().unwrap() <= 1, "{is:?} {should:?}");
    }
}
