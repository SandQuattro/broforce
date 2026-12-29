//! The cars of the City (`DoodadDestroyable`), and what else carries the hero.

use super::beefy_satan::place_hero;
use super::blast_throws::wrecks;
use super::*;
use crate::assets::decor_prefabs::Bits;
use crate::cars::{Car, run_cars};
use crate::decor::{spawn_decor, strike_decor};
use crate::doodads::{DoodadSprites, Mook};
use crate::level::Doodad;
use crate::parallax::ParallaxCamera;
use crate::vehicles::{ride_roofs, wreck_at};

const EARTH: u8 = 1;
const OUTDOOR: u16 = 11;
const POLICE: i32 = 5;
const BIN: i32 = 6;
const TAXI: i32 = 11;
const VAN: i32 = 16;
/// The row of a street over the floor, and the place of a car on it.
const STREET: usize = 5;
const COL: usize = 9;
const AT: Vec2 = Vec2::new(COL as f32 * TILE, (STREET as f32 + 1.0) * TILE);
/// The columns under the four rays of a car.
const UNDER: std::ops::Range<usize> = COL - 1..COL + 3;

/// A street of earth with something on it, and the hero `hero` px from its middle.
fn street(variation: i32, hero: Vec2) -> App {
    let mut app = bro_app(0);
    let mut grid = app.world().resource::<TerrainGrid>().clone();
    grid.is_city = true;
    grid.cells[STREET].fill(EARTH);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    let doodad = Doodad {
        x: COL as i32,
        y: STREET as i32 + 1,
        dtype: OUTDOOR,
        variation,
    };
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, &[doodad]);
    world.flush();
    app.insert_resource(grid);
    app.add_systems(
        Update,
        (strike_decor, run_cars, ride_roofs)
            .chain()
            .before(update_bullets),
    );
    place_hero(&mut app, AT + hero);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// Which of its three looks the car has, and where it is from its first place.
fn car(app: &mut App) -> (usize, Vec2) {
    let world = app.world_mut();
    let mut cars = world.query_filtered::<(&Sprite, &Transform), With<Car>>();
    let (sprite, tf) = cars.single(world).unwrap();
    let rect = sprite.rect.unwrap();
    // The middle of the pictures is 8 px higher.
    let at = tf.translation.truncate() - AT - Vec2::new(0.0, 8.0);
    ((rect.min.x / rect.width()) as usize, at)
}

fn hero(app: &mut App) -> Option<Vec2> {
    let (feet, is_grounded, _) = player_state(app);
    is_grounded.then(|| feet - AT)
}

/// A shot from the left that flies through the car.
fn shoot(app: &mut App, damage: i32) {
    let def = bro_defs::ProjectileDef {
        damage,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 0.5,
        anim_time: 0.0,
        def,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let at = Transform::from_xyz(AT.x - 60.0, AT.y + 8.0, Z_BULLET);
    app.world_mut().spawn((bullet, Sprite::default(), at));
    wait(app, 0.5);
}

fn dig(app: &mut App, cols: impl IntoIterator<Item = usize>) {
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for col in cols {
        grid.cells[STREET][col] = 0;
    }
}

fn is_solid(app: &App, col: usize) -> bool {
    let grid = app.world().resource::<TerrainGrid>();
    grid.is_solid(col as i32, STREET as i32)
}

fn enemies(app: &mut App) -> usize {
    let world = app.world_mut();
    let mut mooks = world.query::<&Mook>();
    mooks.iter(world).filter(|mook| mook.alive).count()
}

/// `CollidersPristine`, `CollidersDamaged`, `CollidersDestroyed`.
#[test]
fn the_hero_stands_on_every_part_of_a_car() {
    for (variation, x, top) in [
        (POLICE, -24.0, 5.0),
        (POLICE, 0.0, 13.0),
        (TAXI, 26.0, 5.0),
        (VAN, 0.0, 24.1),
    ] {
        let mut app = street(variation, Vec2::new(x, 30.0));
        wait(&mut app, 0.6);
        let hero = hero(&mut app).unwrap();
        assert!(
            hero.distance(Vec2::new(x, top)) < 0.01,
            "{variation}: {hero}"
        );
    }
}

/// A dent makes it lower.
#[test]
fn the_hero_goes_down_with_the_roof_of_a_struck_car() {
    let mut app = street(TAXI, Vec2::new(0.0, 30.0));
    wait(&mut app, 0.6);
    shoot(&mut app, 1);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 9.0)));
}

/// `Projectile.damagedBackground`: a shot hurts it once on its way through.
#[test]
fn twelve_shots_wreck_a_car() {
    let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
    assert_eq!(car(&mut app).0, 0);
    for shot in 1..=12 {
        shoot(&mut app, 1);
        let look = if shot < 12 { 1 } else { 2 };
        assert_eq!(car(&mut app).0, look, "{shot}");
    }
    // A wreck lets the shots pass.
    shoot(&mut app, 12);
    assert_eq!(car(&mut app), (2, Vec2::ZERO));
}

/// `damageDelay`: soon after the first blow it takes no damage.
#[test]
fn a_car_is_safe_for_a_moment_after_the_first_blow() {
    let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
    let blast = |app: &mut App| {
        app.world_mut().write_message(Explosion {
            pos: AT,
            radius: 1.0,
            damage: 11,
            ..default()
        });
        wait(app, 0.1);
    };
    blast(&mut app);
    blast(&mut app);
    assert_eq!(car(&mut app).0, 1);
    wait(&mut app, 0.3);
    blast(&mut app);
    assert_eq!(car(&mut app).0, 2);
}

#[derive(Resource, Default)]
struct Shards(usize);

/// `MakeEffectsDamaged`, `CreateExplosion`: it does no harm to the hero.
#[test]
fn a_wrecked_car_blows_up_the_enemies_around() {
    let mut app = street(TAXI, Vec2::new(-40.0, -8.0));
    app.init_resource::<Shards>();
    let count = |mut seen: MessageReader<VfxEvent>, mut shards: ResMut<Shards>| {
        let is_glass = |event: &&VfxEvent| {
            matches!(
                event,
                VfxEvent::Bits {
                    bits: Bits::Shards,
                    ..
                }
            )
        };
        shards.0 += seen.read().filter(is_glass).count();
    };
    app.add_systems(Update, count.after(run_cars));
    spawn_mook(&mut app, AT + Vec2::new(40.0, -8.0), 3);
    spawn_mook(&mut app, AT + Vec2::new(90.0, -8.0), 3);
    shoot(&mut app, 1);
    assert_eq!(
        (enemies(&mut app), app.world().resource::<Shards>().0),
        (2, 1)
    );
    shoot(&mut app, 11);
    assert_eq!(
        (enemies(&mut app), app.world().resource::<Shards>().0),
        (1, 2)
    );
    let world = app.world_mut();
    assert!(!world.query::<&PlayerLife>().single(world).unwrap().dead);
}

/// `CreateExplosion`.
#[test]
fn the_end_of_a_car_throws_everybody() {
    let mut app = street(TAXI, Vec2::new(-80.0, -8.0));
    shoot(&mut app, 1);
    let place = AT + car(&mut app).1;
    app.world_mut().write_message(Explosion {
        pos: AT,
        radius: 1.0,
        damage: 11,
        ..default()
    });
    let wreck = WreckBlast {
        units: UnitBlast::new(48.0, 32.0, 200.0, 300.0),
        ..wreck_at(place)
    };
    assert_eq!(wrecks(&mut app, 0.5), [wreck]);
}

/// `StartFalling`, `Land`: it shakes for 0.3 s, and the fall wrecks it.
#[test]
fn a_car_falls_with_its_street() {
    let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
    wait(&mut app, 0.5);
    assert_eq!(car(&mut app), (0, Vec2::ZERO));
    spawn_mook(&mut app, Vec2::new(AT.x, 8.0), 3);
    dig(&mut app, UNDER);
    wait(&mut app, 0.25);
    let (look, at) = car(&mut app);
    assert_eq!((look, at.y), (0, 0.0));
    assert!(at.x != 0.0 && at.x.abs() <= 1.5, "{at}");
    wait(&mut app, 0.25);
    let (look, at) = car(&mut app);
    assert!(look == 0 && (-30.0..-5.0).contains(&at.y), "{look} {at}");
    wait(&mut app, 1.0);
    let floor = -(STREET as f32) * TILE;
    assert_eq!(car(&mut app), (2, Vec2::new(0.0, floor)));
    assert_eq!(enemies(&mut app), 0);
}

/// `HitUnits`: a wreck does not explode, but it crushes those below it.
#[test]
fn a_falling_wreck_crushes_those_below() {
    let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
    shoot(&mut app, 12);
    spawn_mook(&mut app, Vec2::new(AT.x, 8.0), 3);
    spawn_mook(&mut app, Vec2::new(AT.x + 40.0, 8.0), 3);
    dig(&mut app, UNDER);
    wait(&mut app, 1.5);
    assert_eq!(enemies(&mut app), 1);
}

/// `GroundBelowInadiquate`: half of the ground is not enough.
#[test]
fn a_car_breaks_the_ground_that_is_not_enough() {
    let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
    dig(&mut app, [COL - 1]);
    wait(&mut app, 0.5);
    assert!((COL..COL + 3).all(|col| is_solid(&app, col)));
    dig(&mut app, [COL]);
    wait(&mut app, 0.5);
    assert!(!is_solid(&app, COL + 1) && !is_solid(&app, COL + 2));
    assert!(car(&mut app).1.y < 0.0);
}

/// `SortOfFollow.IsItSortOfVisible(X, Y, 160, 128)`.
#[test]
fn a_car_far_from_the_picture_does_not_fall() {
    for (away, falls) in [(1000.0, false), (300.0, true)] {
        let mut app = street(TAXI, Vec2::new(-100.0, -8.0));
        let camera = Transform::from_xyz(AT.x + away, AT.y, 0.0);
        app.world_mut().spawn((ParallaxCamera, camera));
        dig(&mut app, UNDER);
        wait(&mut app, 1.0);
        assert_eq!(car(&mut app).1.y < 0.0, falls, "{away}");
    }
}

/// The colliders of the layer `Platform`.
#[test]
fn the_hero_stands_on_a_bin() {
    let mut app = street(BIN, Vec2::new(0.0, 30.0));
    wait(&mut app, 0.6);
    assert_eq!(hero(&mut app), Some(Vec2::new(0.0, 6.0)));
    dig(&mut app, [COL]);
    wait(&mut app, 0.1);
    assert_eq!(hero(&mut app), None);
}

#[test]
fn a_melee_dents_a_car() {
    let furnish = || street(TAXI, Vec2::new(-100.0, -8.0));
    let middle = AT + Vec2::Y * 8.0;
    let half = Vec2::new(21.0, 10.0);
    assert_melee_strikes(furnish, middle, half, |app| car(app).0 == 1);
    // Four blows are its 12 points of health.
    let mut app = furnish();
    for blow in 1..=4 {
        app.world_mut().write_message(DoodadBlow(middle));
        wait(&mut app, 0.4);
        assert_eq!(car(&mut app).0, if blow < 4 { 1 } else { 2 }, "{blow}");
    }
}
