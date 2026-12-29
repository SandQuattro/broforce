//! `Villager`, `TorturedVillager` and their `MobileSwitch`.

use super::hanging::{furnish, hall};
use super::*;
use crate::doodads::{
    Checkpoint, EnemyBullet, Foe, Mook, MookCorpse, MookExtra, MookKind, Nature, Stray,
    update_enemy_bullets,
};
use crate::level::Doodad;
use crate::pathing::tests::{map, spot};
use crate::villagers::{
    Captive, Villager, arm_villagers, run_bubbles, run_villagers, strike_villagers,
};

const CITY: u8 = 1;
pub(super) const VILLAGER: u16 = 42;
const CAPTIVE: u16 = 57;
/// `delay` of the switch.
const TAKES_GUN: f32 = 0.3;

const STREET: [&str; 4] = [
    "....................",
    "....................",
    "..h.v...............",
    "####################",
];

pub(super) fn place(cell: (i32, i32)) -> Vec2 {
    Vec2::new(cell.0 as f32 * TILE, cell.1 as f32 * TILE - 8.0)
}

/// The hero at `h` and a villager at `v`. `c` is a checkpoint.
fn village(rows: &[&str]) -> App {
    settle(rows, 'v', VILLAGER, 2)
}

pub(super) fn settle(rows: &[&str], mark: char, dtype: u16, variation: i32) -> App {
    let mut app = hall(0, None);
    app.add_systems(Update, arm_villagers.before(update_player));
    app.add_systems(
        Update,
        (
            strike_villagers,
            update_enemy_bullets,
            run_villagers,
            run_bubbles,
        )
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app.insert_resource(map(rows));
    let (x, y) = spot(rows, mark);
    let doodad = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, CITY, doodad);
    let hero = place(spot(rows, 'h'));
    move_hero(&mut app, hero);
    if rows.iter().any(|row| row.contains('c')) {
        let (col, row) = spot(rows, 'c');
        let flag = app.world_mut().spawn_empty().id();
        app.world_mut().spawn(Checkpoint {
            cell: Vec2::new(col as f32, row as f32) * TILE,
            is_final: false,
            is_super: false,
            drop: None,
            activated: false,
            rise: 0.0,
            anim_time: 0.0,
            flag,
        });
    }
    wait(&mut app, 0.1);
    app
}

pub(super) fn move_hero(app: &mut App, feet: Vec2) {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    let mut hero = heroes.single_mut(world).unwrap();
    hero.translation.x = feet.x;
    hero.translation.y = feet.y + SPRITE_OFFSET_Y;
}

pub(super) fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// A press of the melee button.
pub(super) fn press(app: &mut App) {
    let press = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(app, press);
}

fn has_knife_out(app: &App) -> bool {
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    buffs.rambro_knife_active
}

fn arm(app: &mut App) {
    press(app);
    wait(app, TAKES_GUN);
    assert_eq!(armed(app), [true]);
}

pub(super) fn feet(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut villagers = world.query_filtered::<&Transform, With<Villager>>();
    let feet = |tf: &Transform| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    villagers.iter(world).map(feet).collect()
}

fn armed(app: &mut App) -> Vec<bool> {
    let world = app.world_mut();
    let mut villagers = world.query::<&Villager>();
    villagers.iter(world).map(Villager::is_armed).collect()
}

pub(super) fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

fn shoot_from_afar(app: &mut App, at: Vec2) {
    let vel = Vec2::new(-300.0, 0.0);
    app.world_mut().spawn((
        EnemyBullet { vel, life: 1.0 },
        Sprite::default(),
        Transform::from_xyz(at.x + 30.0, at.y, 0.0),
    ));
}

/// An enemy who stands still.
fn enemy(app: &mut App, feet: Vec2, hp: i32) -> Entity {
    let mook = spawn_mook(app, feet, hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 600.0;
    mook
}

#[test]
fn he_walks_about_and_stays_on_his_floor() {
    let mut app = village(&[
        "....................",
        "..........v.........",
        ".........###........",
        "....................",
        "..h.................",
        "####################",
    ]);
    let mut xs = Vec::new();
    for _ in 0..200 {
        wait(&mut app, 0.1);
        let at = feet(&mut app)[0];
        assert_eq!(at.y, 56.0);
        xs.push(at.x);
    }
    let [min, max] = [f32::min, f32::max].map(|pick| xs.iter().copied().reduce(pick).unwrap());
    assert!(min < 152.0 && max > 168.0, "{min}..{max}");
    assert_eq!(armed(&mut app), [false]);
}

#[test]
fn the_hero_does_not_hurt_him_but_the_enemies_do() {
    let mut app = village(&STREET);
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.5, fire);
    assert!(!bullets(&mut app).is_empty());
    let at = feet(&mut app)[0];
    let blast = Explosion {
        pos: at + Vec2::new(0.0, 12.0),
        radius: 8.0,
        damage: 5,
        ..default()
    };
    app.world_mut().write_message(blast);
    wait(&mut app, 0.5);
    let at = feet(&mut app)[0];
    shoot_from_afar(&mut app, at + Vec2::new(0.0, 8.0));
    wait(&mut app, 0.2);
    assert!(feet(&mut app).is_empty());
    assert_eq!(count::<EnemyBullet>(&mut app), 0);
    let world = app.world_mut();
    let body = world.query::<&MookCorpse>().single(world).unwrap();
    assert!(matches!(body.kind, MookKind::Villager(_)));
}

#[test]
fn a_blast_of_the_enemies_kills_him() {
    let mut app = village(&STREET);
    let at = feet(&mut app)[0];
    let blast = |x: f32| EnemyExplosion {
        pos: at + Vec2::new(x, 3.0),
        radius: 20.0,
        damage: 5,
    };
    app.world_mut().write_message(blast(21.0));
    wait(&mut app, 0.1);
    assert_eq!(feet(&mut app).len(), 1);
    app.world_mut().write_message(blast(19.0));
    wait(&mut app, 0.1);
    assert!(feet(&mut app).is_empty());
}

/// `PressHighFiveMelee`: the switch takes the press.
#[test]
fn the_melee_button_arms_him() {
    let mut app = village(&STREET);
    let beside = feet(&mut app)[0] - Vec2::new(10.0, 0.0);
    move_hero(&mut app, beside);
    press(&mut app);
    assert!(!has_knife_out(&app));
    assert_eq!(armed(&mut app), [false]);
    let mut top = 0.0_f32;
    for _ in 0..20 {
        wait(&mut app, 0.02);
        top = top.max(feet(&mut app)[0].y);
    }
    assert_eq!(armed(&mut app), [true]);
    assert!(top > 14.0, "he hops: {top}");
    // The button is a knife again.
    press(&mut app);
    assert!(has_knife_out(&app));
}

#[test]
fn he_has_to_be_near() {
    let mut app = village(&STREET);
    let at = feet(&mut app)[0];
    move_hero(&mut app, at - Vec2::new(24.0, 0.0));
    press(&mut app);
    wait(&mut app, TAKES_GUN);
    assert_eq!(armed(&mut app), [false]);
}

/// Puts the hero beside the villager and arms him.
pub(super) fn recruit(app: &mut App) {
    let at = feet(app)[0];
    move_hero(app, at);
    arm(app);
}

/// Up a ladder and a wall.
pub(super) const WAY: [&str; 13] = [
    "....................",
    "....................",
    "....................",
    "..............c.....",
    ".........###########",
    ".........###########",
    ".........###########",
    ".........###########",
    "#####o##############",
    ".....o..............",
    ".....o..............",
    "..hv.o..............",
    "####################",
];

#[test]
fn he_goes_to_the_next_checkpoint() {
    let mut app = village(&WAY);
    recruit(&mut app);
    let goal = place(spot(&WAY, 'c'));
    let arrives = (0..200).any(|_| {
        wait(&mut app, 0.1);
        let left = goal - feet(&mut app)[0];
        left.y.abs() < 1.0 && (-8.0..=40.0).contains(&left.x)
    });
    assert!(arrives, "{:?}", feet(&mut app));
}

/// `maxDistanceFromLeader` and `broCatchupDistance`.
#[test]
fn he_waits_for_the_hero() {
    let row = |cells: &str| format!("{cells:.<60}");
    let rows = [
        row(""),
        row(""),
        format!("{}c.", row("..hv").split_at(58).0),
        "#".repeat(60),
    ];
    let mut app = village(&rows.each_ref().map(String::as_str));
    recruit(&mut app);
    let hero = player_state(&mut app).0;
    let mut farthest = 0.0_f32;
    for _ in 0..200 {
        wait(&mut app, 0.1);
        farthest = farthest.max(feet(&mut app)[0].x - hero.x);
    }
    assert!((13.0..21.0).contains(&(farthest / TILE)), "{farthest}");
    move_hero(&mut app, hero + Vec2::new(40.0 * TILE, 0.0));
    wait(&mut app, 25.0);
    let at = feet(&mut app)[0].x / TILE;
    assert!((55.0..59.0).contains(&at), "{at}");
}

#[test]
fn he_shoots_at_an_enemy_in_sight() {
    let mut app = village(&STREET);
    recruit(&mut app);
    let at = feet(&mut app)[0];
    let victim = enemy(&mut app, Vec2::new(at.x - 36.0, 8.0), 5);
    wait(&mut app, 1.5);
    let left = app.world().get::<MookExtra>(victim).unwrap().hp;
    assert!((1..5).contains(&left), "{left}");
    wait(&mut app, 4.0);
    assert!(app.world().get_entity(victim).is_err());
}

#[test]
fn a_wall_hides_an_enemy() {
    let mut app = village(&[
        "....................",
        "......#.............",
        "..h.v.#.............",
        "####################",
    ]);
    recruit(&mut app);
    enemy(&mut app, Vec2::new(124.0, 8.0), 5);
    wait(&mut app, 3.0);
    assert!(bullets(&mut app).is_empty());
}

/// `YouKilledMe`: `Bullet Villager Upgrade`.
#[test]
fn the_first_kill_makes_his_bullets_stronger() {
    let mut app = village(&STREET);
    recruit(&mut app);
    let x = feet(&mut app)[0].x + 50.0;
    enemy(&mut app, Vec2::new(x, 8.0), 1);
    let mut damage = Vec::new();
    for shot in 0..400 {
        wait(&mut app, 0.02);
        if shot == 100 {
            enemy(&mut app, Vec2::new(x, 8.0), 9);
        }
        damage.extend(
            bullets(&mut app)
                .iter()
                .map(|(bullet, _)| bullet.def.damage),
        );
    }
    damage.dedup();
    assert_eq!(damage, [1, 3]);
}

#[test]
fn a_tied_citizen_is_freed_with_a_gun() {
    let mut app = settle(&STREET, 'v', CAPTIVE, 9);
    assert_eq!((count::<Captive>(&mut app), armed(&mut app).len()), (1, 0));
    move_hero(&mut app, Vec2::new(60.0, 8.0));
    arm(&mut app);
    assert_eq!(count::<Captive>(&mut app), 0);
}

#[test]
fn a_shot_of_an_enemy_unties_a_citizen() {
    let mut app = settle(&STREET, 'v', CAPTIVE, 7);
    let fire = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..default()
    };
    run_for(&mut app, 0.5, fire);
    assert_eq!(count::<Captive>(&mut app), 1);
    // `firingPlayerNum` of a blind one.
    shoot_from_afar(&mut app, Vec2::new(64.0, 16.0));
    let world = app.world_mut();
    let mut shots = world.query_filtered::<Entity, With<EnemyBullet>>();
    let shot = shots.single(world).unwrap();
    world.entity_mut(shot).insert(Stray(shot));
    wait(&mut app, 0.2);
    assert_eq!(count::<Captive>(&mut app), 1);
    shoot_from_afar(&mut app, Vec2::new(64.0, 16.0));
    wait(&mut app, 0.2);
    assert_eq!(count::<Captive>(&mut app), 0);
    assert_eq!(armed(&mut app), [false]);
}

/// From above: the middle of a citizen is 3 px below that of the picture.
#[test]
fn a_blast_of_the_enemies_unties_a_citizen() {
    let mut app = settle(&STREET, 'v', CAPTIVE, 7);
    let world = app.world_mut();
    let mut captives = world.query_filtered::<&Transform, With<Captive>>();
    let at = captives.single(world).unwrap().translation.truncate();
    for (height, left) in [(18.0, 1), (16.0, 0)] {
        app.world_mut().write_message(EnemyExplosion {
            pos: at + Vec2::Y * height,
            radius: 20.0,
            damage: 5,
        });
        wait(&mut app, 0.1);
        assert_eq!(count::<Captive>(&mut app), left, "{height}");
    }
}

#[test]
fn a_hanged_villager_is_cut_down() {
    let mut app = settle(
        &["...v......", "..........", "...h......", "##########"],
        'v',
        CAPTIVE,
        4,
    );
    let ropes = count::<Sprite>(&mut app);
    arm(&mut app);
    assert_eq!(count::<Captive>(&mut app), 0);
    assert!(count::<Sprite>(&mut app) >= ropes);
    wait(&mut app, 1.0);
    assert_eq!(feet(&mut app)[0].y, 8.0);
}

/// `Map.CanSeeNPCEnemyUnit`.
#[test]
fn the_enemies_shoot_at_him() {
    let mut app = village(&[
        "..............................",
        "..............................",
        "..h.................v.........",
        "##############################",
    ]);
    assert_eq!(feet(&mut app).len(), 1);
    spawn_mook(&mut app, Vec2::new(390.0, 8.0), 3);
    for _ in 0..600 {
        wait(&mut app, 0.02);
        if feet(&mut app).is_empty() {
            return;
        }
    }
    panic!("he is still alive");
}

/// `SuicideAI.GetInput`: `Map.IsEnemyUnitNearby` is for one who has seen no player,
/// and `Map.CanSeeNPCEnemyUnit` gives a villager the number of one.
#[test]
fn a_bomber_blows_himself_up_with_him_behind_his_back() {
    let mut app = village(&[
        ".......####.........",
        ".......#..#.........",
        "..h....#v.#.........",
        "####################",
    ]);
    let at = place((9, 1));
    let bomber = super::climbers::alien(&mut app, MookKind::Suicide, at, false);
    let mut ex = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
    let nature = Nature::of(ex.kind, false).unwrap();
    ex.mind
        .alert(&nature, at, at + Vec2::X * 50.0, Foe::Nobody, 0.0);
    // 0.8 s up to his first step, and half a second of the fuse.
    wait(&mut app, 1.2);
    assert_eq!(feet(&mut app).len(), 1);
    wait(&mut app, 0.4);
    assert!(app.world().get::<MookExtra>(bomber).is_none());
    assert!(feet(&mut app).is_empty(), "the blast kills him");
}
