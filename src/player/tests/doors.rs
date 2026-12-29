//! `DoorDoodad`: the doors of the houses.

use super::hanging::{furnish, hall, set_trap, stab};
use super::*;
use crate::doodads::{EnemyBullet, Mook, MookCorpse, MookExtra, update_enemy_bullets};
use crate::doors::{Door, run_doors};
use crate::enemies::EnemyRocket;
use crate::level::Doodad;
use crate::villagers::run_villagers;

const JUNGLE: u8 = 0;
const RAMBRO: usize = 0;
const FLOOR: f32 = 8.0;
/// Column 8, and the row of its lintel.
const DOOR_X: f32 = 128.0;
const DOOR_COL: usize = 8;
const LINTEL: usize = 3;

/// How the door looks: the cells of its sheet, and the sides to which it opens.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Closed,
    Open(f32),
    Broken,
}

/// Rambro at `hero_x` near a door in row 1. `furnish` changes the house first.
fn house_with(hero_x: f32, furnish: impl FnOnce(&mut TerrainGrid)) -> App {
    let mut app = hall(RAMBRO, None);
    app.add_systems(
        Update,
        (
            run_doors
                .after(update_player)
                .before(crate::doodads::resolve_doodad_hits),
            update_enemy_bullets.after(update_bullets),
        ),
    );
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells[LINTEL][DOOR_COL] = 1;
    furnish(&mut grid);
    let door = Doodad {
        x: DOOR_COL as i32,
        y: 1,
        dtype: 26,
        variation: 0,
    };
    set_trap(&mut app, JUNGLE, door);
    move_hero(&mut app, hero_x);
    run_for(&mut app, 0.05, PlayerInput::default());
    app
}

fn house(hero_x: f32) -> App {
    house_with(hero_x, |_| {})
}

fn move_hero(app: &mut App, x: f32) {
    let world = app.world_mut();
    let mut hero = world.query_filtered::<&mut Transform, With<Player>>();
    hero.single_mut(world).unwrap().translation.x = x;
}

/// The door and the x of its picture. `None` when it has fallen.
fn door(app: &mut App) -> Option<(Look, f32)> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<(&Transform, &Sprite), With<Door>>();
    let (tf, sprite) = q.single(world).ok()?;
    let x = tf.translation.x;
    let side = if sprite.flip_x { 1.0 } else { -1.0 };
    let look = match sprite.rect.unwrap().min.x {
        0.0 => Look::Closed,
        16.0 => Look::Open(side),
        32.0 => Look::Broken,
        x => panic!("no such cell: {x}"),
    };
    Some((look, x))
}

fn look(app: &mut App) -> Look {
    door(app).expect("the door has fallen").0
}

/// A bullet of an enemy at breast height.
fn enemy_shot(app: &mut App, x: f32, vel_x: f32) -> Entity {
    let vel = Vec2::new(vel_x, 0.0);
    let tf = Transform::from_xyz(x, FLOOR + 9.0, 0.0);
    let world = app.world_mut();
    let bullet = EnemyBullet { vel, life: 1.0 };
    world.spawn((bullet, Sprite::default(), tf)).id()
}

fn hero_shot(app: &mut App, x: f32, def: bro_defs::ProjectileDef) -> Entity {
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 1.0,
        anim_time: 0.0,
        def,
        pierce_left: 9,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_xyz(x, FLOOR + 9.0, 0.0);
    let world = app.world_mut();
    world.spawn((bullet, Sprite::default(), tf)).id()
}

fn is_there(app: &App, entity: Entity) -> bool {
    app.world().get_entity(entity).is_ok()
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn x_of(app: &App, entity: Entity) -> f32 {
    app.world().get::<Transform>(entity).unwrap().translation.x
}

fn walk(side: f32) -> PlayerInput {
    PlayerInput {
        move_x: side,
        ..Default::default()
    }
}

/// `Projectile.HitFragile`: the shot of an enemy ends in the door, which breaks
/// at once. The next one flies through.
#[test]
fn a_shot_of_an_enemy_ends_in_a_closed_door() {
    let mut app = house(100.0);
    let first = enemy_shot(&mut app, 170.0, -300.0);
    run_for(&mut app, 0.25, PlayerInput::default());
    assert!(!is_there(&app, first), "it flies on");
    assert_eq!(look(&mut app), Look::Broken);
    assert!(!hero_is_dead(&mut app), "it got through the door");

    enemy_shot(&mut app, 170.0, -300.0);
    run_for(&mut app, 0.25, PlayerInput::default());
    assert!(hero_is_dead(&mut app), "a broken door stops shots");
}

/// The door has no health, and even a shot that goes through units ends in it.
#[test]
fn the_first_bullet_of_the_hero_breaks_the_door() {
    let mut app = house(60.0);
    let def = bro_defs::ProjectileDef {
        damage: 1,
        ..bro_defs::BROS[RAMBRO].projectile
    };
    let first = hero_shot(&mut app, 90.0, def);
    run_for(&mut app, 0.15, PlayerInput::default());
    assert!(!is_there(&app, first));
    assert_eq!(look(&mut app), Look::Broken);

    let second = hero_shot(&mut app, 90.0, def);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(x_of(&app, second) > DOOR_X + 10.0, "a broken door stops it");
}

/// A shot so fast that it is never near the door in a frame.
#[test]
fn a_fast_shot_does_not_skip_the_door() {
    let mut app = house(100.0);
    enemy_shot(&mut app, 175.0, -3000.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(look(&mut app), Look::Broken);
    assert!(!hero_is_dead(&mut app));
}

/// `HitFragile` of a missile: it explodes in front of the door.
#[test]
fn a_missile_ends_at_the_door() {
    let mut app = house(40.0);
    let rocket = EnemyRocket::new(Vec2::new(-120.0, 0.0), 5.0);
    let tf = Transform::from_xyz(160.0, FLOOR + 9.0, 0.0);
    let rocket = app.world_mut().spawn((rocket, tf)).id();
    // [`update_rockets`], which flies it, is not in this app.
    for _ in 0..30 {
        let mut tf = app.world_mut().get_mut::<Transform>(rocket).unwrap();
        tf.translation.x -= 2.0;
        step_app(&mut app, PlayerInput::default());
        if look(&mut app) == Look::Broken {
            break;
        }
    }
    assert_eq!(look(&mut app), Look::Broken);
    assert!(x_of(&app, rocket) > DOOR_X);
    assert!(app.world().get::<EnemyRocket>(rocket).unwrap().life <= 0.0);
}

/// `Rocket.Death`.
#[test]
fn a_rocket_of_the_hero_explodes_at_the_door() {
    let mut app = house(60.0);
    let def = bro_defs::ProjectileDef {
        explode_range: 35.0,
        ..bro_defs::BROS[RAMBRO].projectile
    };
    hero_shot(&mut app, 90.0, def);
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .clear();
    let mut blasts = vec![];
    for _ in 0..15 {
        step_app(&mut app, PlayerInput::default());
        let mut booms = app.world_mut().resource_mut::<Messages<Explosion>>();
        blasts.extend(booms.drain().map(|boom| boom.pos.x));
    }
    assert_eq!(blasts.len(), 1, "{blasts:?}");
    assert!((DOOR_X - 16.0..DOOR_X).contains(&blasts[0]), "{blasts:?}");
}

/// `isDamageable` is off, and blasts do not look for `fragileLayer`.
#[test]
fn a_blast_does_nothing_to_a_door() {
    let steel = 13;
    let mut app = house_with(40.0, |grid| {
        grid.cells[0].fill(steel);
        grid.cells[LINTEL].fill(steel);
    });
    let pos = Vec2::new(DOOR_X + 10.0, FLOOR + 10.0);
    let (radius, damage) = (40.0, 20);
    app.world_mut().write_message(Explosion {
        pos,
        radius,
        damage,
        ..default()
    });
    app.world_mut().write_message(EnemyExplosion {
        pos,
        radius,
        damage,
    });
    run_for(&mut app, 0.2, PlayerInput::default());
    assert_eq!(look(&mut app), Look::Closed);
}

/// `Grenade.Bounce`: it knocks the door open and flies on.
#[test]
fn a_grenade_opens_the_door() {
    let mut app = house(60.0);
    let grenade = Grenade {
        vel: Vec2::new(200.0, 0.0),
        life: 1.0,
        spin: 0.0,
        def: bro_defs::BROS[RAMBRO].special,
        stuck: false,
    };
    let tf = Transform::from_xyz(100.0, FLOOR + 14.0, 0.0);
    let grenade = app.world_mut().spawn((grenade, Sprite::default(), tf)).id();
    run_for(&mut app, 0.25, PlayerInput::default());
    assert_eq!(door(&mut app), Some((Look::Open(1.0), DOOR_X + 6.0)));
    assert!(x_of(&app, grenade) > DOOR_X + 8.0);
}

/// `HeroController.CanSeePlayer`.
#[test]
fn enemies_do_not_see_the_hero_through_a_closed_door() {
    let mut app = house(80.0);
    let mook = spawn_mook(&mut app, Vec2::new(180.0, FLOOR), 3);
    run_for(&mut app, 12.0, PlayerInput::default());
    let ex = app.world().get::<MookExtra>(mook).unwrap();
    assert!(!ex.mind.is_alert(), "he sees through the door");
    assert_eq!(look(&mut app), Look::Closed, "he shoots at the door");

    // The same enemy sees him as soon as the door is broken.
    enemy_shot(&mut app, 150.0, -300.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(look(&mut app), Look::Broken);
    run_for(&mut app, 12.0, PlayerInput::default());
    assert!(hero_is_dead(&mut app), "he does not see him");
}

/// `Mook.ConstrainToFragileBarriers`: he stops in front of the door.
#[test]
fn a_calm_enemy_does_not_walk_through_a_closed_door() {
    let mut app = house(20.0);
    app.world_mut().resource_mut::<TerrainGrid>().cells[2][4] = 1;
    app.world_mut().resource_mut::<TerrainGrid>().cells[1][4] = 1;
    let mook = spawn_mook(&mut app, Vec2::new(DOOR_X + 14.0, FLOOR), 3);
    let mut nearest = f32::MAX;
    for _ in 0..(30 * 60) {
        step_app(&mut app, PlayerInput::default());
        nearest = nearest.min(x_of(&app, mook) - DOOR_X);
    }
    assert_eq!(look(&mut app), Look::Closed);
    assert!((9.0..9.5).contains(&nearest), "{nearest}");
}

/// `Mook.CanPassThroughBarriers`.
#[test]
fn a_scared_enemy_runs_the_door_open() {
    let mut app = house(20.0);
    let mook = spawn_mook(&mut app, Vec2::new(DOOR_X + 30.0, FLOOR), 3);
    let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
    (ex.panic, ex.panic_dir) = (2.0, -1.0);
    run_for(&mut app, 0.8, PlayerInput::default());
    assert_eq!(door(&mut app), Some((Look::Open(-1.0), DOOR_X - 6.0)));
    assert!(x_of(&app, mook) < DOOR_X - 10.0);
}

/// A villager is no enemy: he opens the door even on a stroll.
#[test]
fn a_villager_opens_the_door() {
    let mut app = house(20.0);
    app.add_systems(Update, run_villagers.after(update_bullets));
    let villager = Doodad {
        x: DOOR_COL as i32 + 1,
        y: 1,
        dtype: 42,
        variation: 2,
    };
    furnish(&mut app, JUNGLE, villager);
    let mut steps = 0;
    while look(&mut app) == Look::Closed {
        step_app(&mut app, PlayerInput::default());
        steps += 1;
        assert!(steps < 30 * 60, "he has not opened it in half a minute");
    }
    assert_eq!(look(&mut app), Look::Open(-1.0));
}

/// `DoorDoodad.Open`: 8 damage to those behind the door.
#[test]
fn the_hero_runs_the_door_open_and_into_the_enemy_behind_it() {
    let mut app = house(80.0);
    let near = spawn_mook(&mut app, Vec2::new(DOOR_X + 12.0, FLOOR), 3);
    let far = spawn_mook(&mut app, Vec2::new(DOOR_X + 50.0, FLOOR), 3);
    for mook in [near, far] {
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    }
    run_for(&mut app, 0.6, walk(1.0));
    assert_eq!(door(&mut app), Some((Look::Open(1.0), DOOR_X + 6.0)));
    assert!(player_state(&mut app).0.x > DOOR_X, "the door stops him");
    assert!(!is_there(&app, near) && is_there(&app, far));
    let world = app.world_mut();
    let body = world.query::<&MookCorpse>().single(world).unwrap();
    assert!(body.vel.x > 0.0, "{:?}", body.vel);
}

/// `DoorDoodad.Use`: he pulls it shut on his way back, and it hides him again.
#[test]
fn the_hero_closes_the_door_when_he_goes_back() {
    let mut app = house(100.0);
    run_for(&mut app, 0.5, walk(1.0));
    assert_eq!(look(&mut app), Look::Open(1.0));
    assert!(player_state(&mut app).0.x > DOOR_X + 10.0);
    run_for(&mut app, 0.8, walk(-1.0));
    assert!(player_state(&mut app).0.x < DOOR_X - 10.0);
    assert_eq!(door(&mut app), Some((Look::Closed, DOOR_X)));

    enemy_shot(&mut app, 170.0, -300.0);
    run_for(&mut app, 0.25, PlayerInput::default());
    assert_eq!(look(&mut app), Look::Broken);
    assert!(!hero_is_dead(&mut app));
}

/// `SpriteSM.offset.z`: -12 of a closed door and 10 of an open one, from 5.
#[test]
fn a_closed_door_covers_the_hero_and_an_open_one_lies_behind_the_blocks() {
    let mut app = house(100.0);
    let depth = |app: &mut App| {
        let mut q = app.world_mut().query_filtered::<&Transform, With<Door>>();
        q.single(app.world()).unwrap().translation.z
    };
    assert!(depth(&mut app) > Z_PLAYER);
    run_for(&mut app, 0.5, walk(1.0));
    assert_eq!(look(&mut app), Look::Open(1.0));
    assert!(depth(&mut app) < crate::terrain::Z_TERRAIN);
}

/// `BroBase.KickDoors`: open and broken at once.
#[test]
fn a_blow_kicks_the_door_in() {
    let mut app = house(DOOR_X - 14.0);
    let mook = spawn_mook(&mut app, Vec2::new(DOOR_X + 12.0, FLOOR), 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    assert_eq!(look(&mut app), Look::Closed);
    stab(&mut app);
    assert_eq!(door(&mut app), Some((Look::Broken, DOOR_X + 6.0)));
    assert!(!is_there(&app, mook), "the door does not hit him");
}

/// `DoodadDestroyable.Collapse`.
#[test]
fn a_door_falls_with_the_block_that_holds_it() {
    for row in [0, LINTEL] {
        let mut app = house(40.0);
        run_for(&mut app, 0.1, PlayerInput::default());
        assert!(door(&mut app).is_some());
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][DOOR_COL] = 0;
        run_for(&mut app, 0.1, PlayerInput::default());
        assert_eq!(door(&mut app), None, "row {row}");
        let grid = app.world().resource::<TerrainGrid>();
        assert!(grid.barriers.is_empty(), "it is still in the way");
    }
}

/// `DoorDoodad.Start`: it stands on the outer edge of the wall.
#[test]
fn a_door_stands_at_the_outer_edge_of_its_wall() {
    let brick = 7;
    let place = |left: u8, right: u8| {
        let mut app = house_with(20.0, |grid| {
            grid.back[1][DOOR_COL - 1] = left;
            grid.back[1][DOOR_COL + 1] = right;
        });
        door(&mut app).unwrap().1 - DOOR_X
    };
    assert_eq!(place(brick, 0), 4.0);
    assert_eq!(place(0, brick), -4.0);
    assert_eq!(place(brick, brick), 0.0);
    assert_eq!(place(0, 0), 0.0);
}

/// Dredd does not call `KickDoors`.
#[test]
fn the_baton_opens_no_door() {
    let mut app = house(DOOR_X - 14.0);
    let commands = &mut app.world_mut().commands();
    let half = Vec2::new(13.0, 24.0);
    let at = Vec2::new(DOOR_X, FLOOR + 8.0);
    crate::player::bros::spawn_strike(commands, TAZER, at, half, 1, 1, Vec2::ZERO);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert_eq!(look(&mut app), Look::Closed);
}
