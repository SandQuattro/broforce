//! The tanks of the mooks (`Tank`, `TankWeapon`, `TankPolyAI`): how they patrol,
//! turn, fire, and die, and what carries the hero on them.

use super::blast_throws::wrecks;
use super::hero_truck::{fill, is_alive, soldier};
use super::trucks::{FLOOR, empty_road};
use super::*;
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, ThrownMook};
use crate::enemies::EnemyRocket;
use crate::save::{GameMode, GameSettings};
use crate::terrain::OneWayPlatforms;
use crate::vehicles::tanks::{
    MookTank, RocketHole, TankKind, TankTurret, dress_tanks, drive_tanks, spawn_tank, strike_tanks,
};
use crate::vehicles::{ride_roofs, wreck_at};

/// The middle of a road of 60 cells.
const TANK: f32 = 640.0;

/// A road with a tank and the hero in the air at `hero` from it.
fn road(kind: TankKind, hero: Vec2) -> (App, Entity) {
    let mut app = empty_road(TANK + hero.x, TANK);
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(
        Update,
        (strike_tanks, drive_tanks, dress_tanks, ride_roofs)
            .chain()
            .before(update_bullets),
    );
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.y = FLOOR + hero.y + SPRITE_OFFSET_Y;
    let sprites = DoodadSprites::default();
    let tank = MookTank::new(kind, (40, 1), Vec2::new(TANK, FLOOR));
    let tank = spawn_tank(&mut world.commands(), &sprites, tank, 0.0);
    world.flush();
    (app, tank)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The feet of the hero from the ground below the middle of the tank, if he
/// stands.
fn hero(app: &mut App) -> Option<Vec2> {
    let (feet, is_grounded, _) = player_state(app);
    is_grounded.then(|| feet - Vec2::new(TANK, FLOOR))
}

fn state(app: &App, tank: Entity) -> &MookTank {
    app.world().get::<MookTank>(tank).unwrap()
}

fn change(app: &mut App, tank: Entity, change: impl Fn(&mut MookTank)) {
    change(&mut app.world_mut().get_mut::<MookTank>(tank).unwrap());
}

/// Its picture from the place where it began.
fn tank_at(app: &App, tank: Entity) -> Vec2 {
    let at = app.world().get::<Transform>(tank).unwrap().translation;
    at.truncate() - Vec2::new(TANK, FLOOR + 21.0)
}

fn wreck(app: &mut App, tank: Entity) {
    change(app, tank, |tank| tank.hull.hp = 0);
}

fn healths(app: &App, tank: Entity) -> [i32; 2] {
    let tank = state(app, tank);
    [tank.hull.hp, tank.turret.hp]
}

/// The column of the sheet of the hull.
fn hull_cell(app: &App, tank: Entity) -> usize {
    let hull = app.world().get::<Sprite>(tank).unwrap();
    (hull.rect.unwrap().min.x / 64.0) as usize
}

fn turret_cell(app: &mut App) -> usize {
    (turret(app).rect.unwrap().min.x / 64.0) as usize
}

fn shoot(app: &mut App, tank: Entity, y: f32) -> [i32; 2] {
    let before = healths(app, tank);
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 0.25,
        anim_time: 0.0,
        def: bro_defs::ProjectileDef {
            damage: 10,
            ..bro_defs::BROS[0].projectile
        },
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let at = Transform::from_xyz(TANK - 60.0, FLOOR + y, Z_BULLET);
    app.world_mut().spawn((bullet, Sprite::default(), at));
    wait(app, 0.3);
    let after = healths(app, tank);
    [before[0] - after[0], before[1] - after[1]]
}

/// The mooks that the gun has thrown: the step, the place, and the speed.
fn thrown(app: &mut App, seconds: f32) -> Vec<(i32, Vec2, Vec2)> {
    let mut found = vec![];
    for step in 0..(seconds * 60.0) as i32 {
        wait(app, 1.0 / 60.0);
        let world = app.world_mut();
        let mut mooks = world.query::<(Entity, &Mook, &MookExtra, &ThrownMook, &Transform)>();
        let new: Vec<_> = mooks
            .iter(world)
            .map(|(e, mook, ex, _, tf)| (e, mook.vel, ex.kind, tf.translation.truncate()))
            .collect();
        for (mook, vel, kind, at) in new {
            assert_eq!(kind, MookKind::Suicide);
            let feet = at - Vec2::new(TANK, FLOOR + kind.frame_dims().2);
            found.push((step, feet, vel));
            world.despawn(mook);
        }
    }
    found
}

fn turret(app: &mut App) -> Sprite {
    let world = app.world_mut();
    let mut turrets = world.query_filtered::<&Sprite, With<TankTurret>>();
    turrets.single(world).unwrap().clone()
}

/// The hull is 58 px wide and the turret stands to one side of its middle.
#[test]
fn the_hull_and_the_turret_of_a_tank_carry_the_hero() {
    use TankKind::{MookLauncher, Rocket};
    for (kind, x, height) in [
        (Rocket, 0.0, 54.0),
        (Rocket, -20.0, 54.0),
        (Rocket, 20.0, 24.0),
        (Rocket, -27.0, 24.0),
        (Rocket, 27.0, 24.0),
        (Rocket, -40.0, 0.0),
        (MookLauncher, 0.0, 55.25),
        (MookLauncher, -20.0, 24.0),
        (MookLauncher, 20.0, 55.25),
        (MookLauncher, 40.0, 0.0),
    ] {
        let (mut app, _) = road(kind, Vec2::new(x, 62.0));
        wait(&mut app, 0.6);
        let at = hero(&mut app);
        assert_eq!(at, Some(Vec2::new(x, height)), "{kind:?} at {x}");
    }
}

/// `GetGroundLayer`: Down leads through both of them.
#[test]
fn the_hero_drops_through_a_tank() {
    let (mut app, _) = road(TankKind::Rocket, Vec2::new(0.0, 62.0));
    wait(&mut app, 0.6);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 54.0)));
    run_for(&mut app, 0.7, super::hold(false, true, false, false));
    assert_eq!(hero(&mut app), Some(Vec2::ZERO));
}

/// `ShiftUnitWithParent` looks at the place of the turret, which stays the same
/// when the tank turns.
#[test]
fn a_turn_of_the_tank_does_not_shift_the_hero() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(0.0, 62.0));
    wait(&mut app, 0.6);
    for facing in [1.0, -1.0] {
        change(&mut app, tank, |tank| tank.facing = facing);
        wait(&mut app, 0.6);
        assert_eq!(turret(&mut app).flip_x, facing > 0.0);
        assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 55.25)));
    }
}

#[test]
fn the_hero_goes_down_with_a_tank() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(0.0, 142.0));
    fill(&mut app, 0..60, 0..6, 1);
    change(&mut app, tank, |tank| tank.feet.y += 80.0);
    wait(&mut app, 0.6);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 134.0)));
    fill(&mut app, 36..45, 3..6, 0);
    wait(&mut app, 0.32);
    for _ in 0..30 {
        wait(&mut app, 1.0 / 60.0);
        let above = tank_at(&app, tank).y + 54.0;
        let at = hero(&mut app).expect("he stands");
        assert!((at.y - above).abs() < 0.1, "{at}, the turret at {above}");
    }
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 86.0)));
}

/// `Tank.Death` and `TankWeapon.DeathAtDelay`: the hull and then the turret blow
/// up. They hurt only the enemies, and the wreck still carries the hero.
#[test]
fn a_wreck_stays_where_it_is_and_carries_the_hero() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(0.0, 62.0));
    let near = soldier(&mut app, Vec2::new(TANK - 30.0, FLOOR));
    let far = soldier(&mut app, Vec2::new(TANK - 70.0, FLOOR));
    wait(&mut app, 0.6);
    let ground = app.world().resource::<TerrainGrid>().cells.clone();
    wreck(&mut app, tank);
    wait(&mut app, 0.1);
    assert!(state(&app, tank).dead);
    assert!(!is_alive(&app, near));
    assert!(is_alive(&app, far));
    assert_eq!(turret_cell(&mut app), 0);
    assert_eq!(hull_cell(&app, tank), 8);
    for _ in 0..8 {
        wait(&mut app, 0.1);
        assert_eq!(tank_at(&app, tank), Vec2::ZERO);
        assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 54.0)));
    }
    assert_eq!(turret_cell(&mut app), 5);
    assert_eq!(app.world().resource::<TerrainGrid>().cells, ground);
}

/// `TankPolyAI.DoIdleThink`: it drives at most two blocks away, and turns before
/// it drives the other way.
#[test]
fn an_idle_tank_patrols_near_its_place() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-400.0, 0.0));
    let (mut left, mut right) = (0.0_f32, 0.0_f32);
    let mut hulls = std::collections::BTreeSet::new();
    for _ in 0..40 * 60 {
        let before = tank_at(&app, tank).x;
        wait(&mut app, 1.0 / 60.0);
        let at = tank_at(&app, tank);
        (left, right) = (left.min(at.x), right.max(at.x));
        hulls.insert(hull_cell(&app, tank));
        let step = (at.x - before) * 60.0;
        assert!(step.abs() < 81.0, "{step}");
        if step.abs() > 1.0 {
            let looks_right = app.world().get::<Sprite>(tank).unwrap().flip_x;
            assert_eq!(looks_right, step > 0.0);
        }
    }
    assert!(left > -37.0 && right < 37.0, "{left} {right}");
    assert!(right - left > 26.0, "{left} {right}");
    assert_eq!(
        hulls.into_iter().collect::<Vec<_>>(),
        (0..8).collect::<Vec<_>>()
    );
    assert!(thrown(&mut app, 5.0).is_empty());
}

/// `Tank.RunAnimations`: also in the air.
#[test]
fn a_rolling_tank_stops_when_it_dies() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(-400.0, 0.0));
    let rolls = |app: &App| state(app, tank).chassis.vel.x != 0.0;
    while !rolls(&app) {
        wait(&mut app, 1.0 / 60.0);
    }
    fill(&mut app, 30..51, 0..1, 0);
    wreck(&mut app, tank);
    wait(&mut app, 0.35);
    let stopped = tank_at(&app, tank);
    wait(&mut app, 0.1);
    let fallen = tank_at(&app, tank);
    assert_eq!(fallen.x, stopped.x);
    assert!(fallen.y < stopped.y);
}

/// `TankPolyAI.FullyAlert` and `DoAlertedThink`: a mark over the tank, and then it
/// fires and never drives.
#[test]
fn an_alerted_tank_stands_and_throws_bombers() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-200.0, 0.0));
    let found = thrown(&mut app, 12.0);
    assert_eq!(tank_at(&app, tank), Vec2::ZERO);
    // `mookWaveCount`, `fireRate`, and `fireDelay`.
    assert!(found.len() >= 9, "{}", found.len());
    let gap = |i: usize| found[i + 1].0 - found[i].0;
    for salvo in 0..2 {
        for shot in [salvo * 3, salvo * 3 + 1] {
            assert!((22..=26).contains(&gap(shot)), "{}", gap(shot));
        }
        assert!(gap(salvo * 3 + 2) > 120, "{}", gap(salvo * 3 + 2));
    }
    // It waits for 1 to 2 s, for 0.75 s after it has seen him, and for 0.275 s.
    assert!((120..200).contains(&found[0].0), "{}", found[0].0);
    for (_, at, vel) in found {
        assert_eq!(at, Vec2::new(-11.0, 36.0));
        // 0.2 and one for every 200 px, with a scatter of a tenth.
        assert!((-303.7..=-248.3).contains(&vel.x), "{vel}");
        assert!((vel.y - 312.0).abs() < 0.1, "{vel}");
    }
}

/// `TankMookLauncher.RunFiring`: columns 6 to 12.
#[test]
fn the_gun_glows_before_it_throws() {
    let (mut app, _) = road(TankKind::MookLauncher, Vec2::new(-200.0, 0.0));
    let mut cells = vec![];
    while cells.len() < 8 {
        wait(&mut app, 1.0 / 60.0);
        let cell = turret_cell(&mut app);
        if cells.last() != Some(&cell) {
            cells.push(cell);
        }
        let is_empty = thrown_count(&mut app) == 0;
        assert_eq!(is_empty, !cells.contains(&10), "{cells:?}");
    }
    assert_eq!(cells, [0, 6, 7, 8, 9, 10, 11, 12]);
}

fn thrown_count(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&ThrownMook>().iter(world).count()
}

/// `HeroController.CanSeePlayer`: 300 px ahead, and 20 px around its middle.
#[test]
fn a_tank_sees_only_what_is_level_with_it_and_before_it() {
    for (hero, sees) in [
        (Vec2::new(-280.0, 0.0), true),
        (Vec2::new(-320.0, 0.0), false),
        (Vec2::new(150.0, 0.0), false),
    ] {
        let (mut app, tank) = road(TankKind::MookLauncher, hero);
        // Up to the end of the first look around.
        wait(&mut app, 2.1);
        assert_eq!(state(&app, tank).is_alerted(), sees, "{hero}");
    }
}

/// `Tank.AnimateTurning` and `CanFire`: eight steps of 0.067 s.
#[test]
fn a_tank_turns_slowly_and_does_not_fire_meanwhile() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-200.0, 0.0));
    while turret_cell(&mut app) != 7 {
        wait(&mut app, 1.0 / 60.0);
    }
    change(&mut app, tank, |tank| tank.facing = 1.0);
    let mut cells = vec![];
    while cells.last() != Some(&(3, 0, true)) {
        wait(&mut app, 1.0 / 60.0);
        let looks_right = app.world().get::<Sprite>(tank).unwrap().flip_x;
        let cell = (hull_cell(&app, tank), turret_cell(&mut app), looks_right);
        if cells.last() != Some(&cell) {
            cells.push(cell);
        }
    }
    let turn = [
        (4, 1, false),
        (5, 2, false),
        (6, 3, false),
        (7, 4, false),
        (6, 3, true),
        (5, 2, true),
        (4, 1, true),
        (3, 0, true),
    ];
    assert_eq!(cells[1..], turn);
    assert_eq!(thrown_count(&mut app), 0);
}

/// The hull and the turret are two units (`Tank`, `TankWeapon`).
#[test]
fn a_shot_hurts_the_hull_or_the_turret() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(-400.0, 0.0));
    assert_eq!(healths(&app, tank), [48, 40]);
    for (y, damage) in [
        (5.0, [10, 0]),
        (30.0, [0, 10]),
        (53.0, [0, 10]),
        (57.0, [0, 0]),
    ] {
        assert_eq!(shoot(&mut app, tank, y), damage, "{y}");
    }
}

/// `Tank.RunCheckDeath`.
#[test]
fn the_hull_blows_up_after_the_turret() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-400.0, 0.0));
    change(&mut app, tank, |tank| tank.turret.hp = 0);
    wait(&mut app, 0.55);
    assert_eq!((hull_cell(&app, tank), turret_cell(&mut app)), (0, 5));
    assert!(!state(&app, tank).dead);
    wait(&mut app, 0.1);
    assert!(state(&app, tank).dead);
    assert_eq!(hull_cell(&app, tank), 8);
}

/// `Tank.Land`: 15 damage above 210 px/s and 40 above 340 px/s.
#[test]
fn a_fall_hurts_the_hull() {
    for (rows, damage) in [(1, 5), (3, 15), (5, 40)] {
        let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-400.0, 0.0));
        fill(&mut app, 0..60, 0..8, 1);
        change(&mut app, tank, |tank| tank.feet.y += 7.0 * 16.0);
        wait(&mut app, 0.1);
        fill(&mut app, 36..45, 8 - rows..8, 0);
        wait(&mut app, 0.9);
        assert_eq!(healths(&app, tank), [80 - damage, 72], "{rows} blocks");
    }
}

/// `TankMookLauncher.Start`: the doodad with the tag `Boss`, and the hard mode.
#[test]
fn the_boss_has_more_health() {
    for (hard, is_boss, expected) in [
        (false, false, [80, 72]),
        (false, true, [160, 144]),
        (true, false, [106, 96]),
        (true, true, [213, 192]),
    ] {
        let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-400.0, 0.0));
        app.insert_resource(GameSettings {
            mode: if hard {
                GameMode::Hard
            } else {
                GameMode::Normal
            },
            ..default()
        });
        change(&mut app, tank, |tank| tank.is_boss = is_boss);
        wait(&mut app, 0.1);
        assert_eq!(healths(&app, tank), expected, "{hard} {is_boss}");
    }
}

/// `Tank.MakeEffectsDeath` and `TankWeapon.MakeEffectsDeath`.
#[test]
fn the_ends_of_the_hull_and_of_the_turret_throw_everybody() {
    let (mut app, tank) = road(TankKind::Rocket, Vec2::new(-200.0, 0.0));
    wreck(&mut app, tank);
    let place = Vec2::new(TANK, FLOOR);
    let turret = WreckBlast {
        units: UnitBlast::new(32.0, 16.0, 200.0, 300.0),
        ..wreck_at(place + Vec2::Y * 31.0)
    };
    let hull = wreck_at(place).giving_grace();
    assert_eq!(wrecks(&mut app, 0.8), [hull, turret]);
}

/// The turret is 31 px above the ground and reaches 32 px to the sides and 16 px
/// up.
#[test]
fn the_turret_blows_up_after_the_hull() {
    let (mut app, tank) = road(TankKind::MookLauncher, Vec2::new(-200.0, 0.0));
    wreck(&mut app, tank);
    wait(&mut app, 0.3);
    let above = soldier(&mut app, Vec2::new(TANK, FLOOR + 40.0));
    let beside = soldier(&mut app, Vec2::new(TANK - 45.0, FLOOR + 40.0));
    wait(&mut app, 0.25);
    assert!(is_alive(&app, above));
    wait(&mut app, 0.1);
    assert!(!is_alive(&app, above));
    assert!(is_alive(&app, beside));
}

/// `TankrocketBattery.rocketHoles` and `TankRocketHole.Animate`.
#[test]
fn each_rocket_leaves_its_own_hole() {
    let (mut app, _) = road(TankKind::Rocket, Vec2::new(-200.0, 0.0));
    let mut found = vec![];
    let mut frames = vec![];
    while found.len() < 4 || frames.last() != Some(&0) {
        assert!(frames.len() < 300, "{found:?} {frames:?}");
        wait(&mut app, 1.0 / 60.0);
        let world = app.world_mut();
        let mut rockets = world.query::<(Entity, &EnemyRocket, &Transform)>();
        let new: Vec<_> = rockets
            .iter(world)
            .map(|(e, rocket, tf)| {
                assert!(rocket.seek.is_some());
                assert_eq!(rocket.vel, Vec2::new(-90.0, 0.0));
                (e, tf.translation.truncate())
            })
            .collect();
        for (rocket, at) in new {
            found.push(at - Vec2::new(TANK, FLOOR));
            world.despawn(rocket);
        }
        if found.is_empty() {
            continue;
        }
        let mut holes = world.query::<(&RocketHole, &Sprite)>();
        let first = holes.iter(world).find(|(hole, _)| hole.0 == 0).unwrap().1;
        frames.push((first.rect.unwrap().min.x / 16.0) as usize);
    }
    assert_eq!(
        found,
        [(-19.0, 45.0), (-10.0, 45.0), (-19.0, 34.0), (-10.0, 34.0)].map(Vec2::from)
    );
    let lasts = |frame: usize| frames.iter().filter(|&&f| f == frame).count() as i32;
    for (frame, steps) in [(1, 12), (2, 4), (3, 4), (4, 34), (5, 4), (6, 4), (7, 4)] {
        let lasted = lasts(frame);
        assert!((lasted - steps).abs() <= 1, "{frame}: {lasted}");
    }
}
