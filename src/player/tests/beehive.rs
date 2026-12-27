//! Beehives (`DoodadBeehive` and `RealisticAngryBeeSimulator`).

use super::hanging::{furnish, hall};
use super::*;
use crate::beehive::{Bee, Beehive, HiveRope, fly_bees, run_beehives, strike_beehives};
use crate::doodads::{Mook, MookExtra, update_enemy_bullets};
use crate::level::Doodad;
use crate::player::bros::spawn_strike;

const JUNGLE: u8 = 0;
const CEILING: usize = 7;
const HIVE: Vec2 = Vec2::new(160.0, 80.0);

/// A hall with a hive in column 10. The hero stands in column 3.
fn apiary() -> App {
    let mut app = hall(0, Some(CEILING));
    app.add_systems(
        Update,
        (run_beehives, fly_bees, update_enemy_bullets)
            .chain()
            .after(update_bullets),
    );
    let strikes = strike_beehives.after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, strikes.before(update_bullets));
    let hive = Doodad {
        x: 10,
        y: 5,
        dtype: 29,
        variation: 0,
    };
    furnish(&mut app, JUNGLE, hive);
    wait(&mut app, 0.1);
    assert_eq!(self::hive(&mut app), Some(HIVE));
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

/// Its place, or none after it has burst.
fn hive(app: &mut App) -> Option<Vec2> {
    let world = app.world_mut();
    let mut hives = world.query::<&Beehive>();
    let hive = hives.iter(world).next()?;
    hive.is_whole().then_some(hive.pos)
}

fn strike(app: &mut App, damage: i32) {
    let commands = &mut app.world_mut().commands();
    let half = Vec2::splat(2.0);
    spawn_strike(commands, "", HIVE, half, damage, 9, Vec2::ZERO);
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn victim(app: &mut App, x: f32, hp: i32) -> Entity {
    let mook = spawn_mook(app, Vec2::new(x, 8.0), hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

#[test]
fn a_hive_hangs_on_a_rope_and_is_solid() {
    let mut app = apiary();
    wait(&mut app, 1.0);
    assert_eq!(hive(&mut app), Some(HIVE));
    assert_eq!(count::<HiveRope>(&mut app), 1);
    assert!(app.world().resource::<TerrainGrid>().is_solid(10, 5));
    let world = app.world_mut();
    let mut bees = world.query_filtered::<&Visibility, With<Bee>>();
    let is_seen = |bee: &&Visibility| **bee != Visibility::Hidden;
    let seen = bees.iter(world).filter(is_seen).count();
    assert_eq!(seen, 6);
}

/// `DamageInternal`: a blow above its health shakes it off.
#[test]
fn a_shot_hive_shakes_falls_and_bursts() {
    let mut app = apiary();
    strike(&mut app, 1);
    wait(&mut app, 0.6);
    assert_eq!(hive(&mut app), Some(HIVE));
    assert_eq!(count::<HiveRope>(&mut app), 1);
    strike(&mut app, 1);
    wait(&mut app, 0.2);
    assert_eq!(hive(&mut app).map(|at| at.y), Some(HIVE.y));
    assert_eq!(count::<HiveRope>(&mut app), 0);
    wait(&mut app, 0.3);
    assert!(hive(&mut app).is_some_and(|at| at.y < HIVE.y - 5.0));
    assert!(!app.world().resource::<TerrainGrid>().is_solid(10, 5));
    wait(&mut app, 1.0);
    assert_eq!(hive(&mut app), None);
    assert_eq!(count::<Bee>(&mut app), 18);
}

/// Its `SoundHolder` has the sounds of the slabs.
#[test]
fn a_hive_groans_thuds_and_breaks() {
    let mut app = apiary();
    let sounds = |app: &mut App| -> Vec<Sfx> {
        let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
        sounds.drain().collect()
    };
    strike(&mut app, 2);
    let mut heard = vec![];
    for _ in 0..90 {
        app.update();
        heard.extend(sounds(&mut app));
    }
    let mut own: Vec<_> = heard
        .into_iter()
        .filter(|sound| matches!(sound, Sfx::SlabShake | Sfx::SlabHit | Sfx::BeehiveBurst))
        .collect();
    own.dedup();
    assert_eq!(own, [Sfx::SlabShake, Sfx::SlabHit, Sfx::BeehiveBurst]);
}

/// `collapseHealthPoint`.
#[test]
fn a_mighty_blow_bursts_a_hive_at_once() {
    let mut app = apiary();
    strike(&mut app, 120);
    wait(&mut app, 0.05);
    assert_eq!(hive(&mut app), None);
}

#[test]
fn a_hive_falls_without_its_ceiling() {
    let mut app = apiary();
    app.world_mut().resource_mut::<TerrainGrid>().cells[CEILING][10] = 0;
    wait(&mut app, 0.6);
    assert!(hive(&mut app).is_none_or(|at| at.y < HIVE.y));
}

/// They take the nearest unit within 80 px and sting harder every time.
#[test]
fn the_bees_sting_whoever_is_near() {
    let mut app = apiary();
    let near = victim(&mut app, 200.0, 3);
    strike(&mut app, 2);
    wait(&mut app, 1.4);
    assert_eq!(app.world().get::<MookExtra>(near).unwrap().hp, 3);
    wait(&mut app, 0.9);
    assert_eq!(app.world().get::<MookExtra>(near).unwrap().hp, 2);
    wait(&mut app, 1.5);
    assert!(app.world().get_entity(near).is_err());
    assert!(!hero_is_dead(&mut app));
}

#[test]
fn the_bees_kill_the_hero_too() {
    let mut app = apiary();
    let run = PlayerInput {
        move_x: 1.0,
        ..Default::default()
    };
    run_for(&mut app, 0.7, run);
    let at = player_state(&mut app).0.x;
    assert!((110.0..150.0).contains(&at), "{at}");
    strike(&mut app, 2);
    wait(&mut app, 2.8);
    assert!(hero_is_dead(&mut app));
}

/// `life`.
#[test]
fn the_swarm_goes_out_after_seven_seconds() {
    let mut app = apiary();
    strike(&mut app, 120);
    wait(&mut app, 6.0);
    let left = count::<Bee>(&mut app);
    assert!((1..18).contains(&left), "{left}");
    wait(&mut app, 1.3);
    assert_eq!(count::<Bee>(&mut app), 0);
    assert_eq!(count::<Beehive>(&mut app), 0);
}
