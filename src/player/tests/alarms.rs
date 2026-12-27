//! `Alarm Tower`, `AlarmWaveExplosion`, and `Map.AlertNearbyMooks`.

use super::barrels::count;
use super::beefy_satan::place_hero;
use super::hanging::{furnish, hall};
use super::*;
use crate::alarm_wave::{AlarmWave, Ripple, RippleArt, run_alarm_waves};
use crate::alarms::{ALARM, AlarmTower, Alert, ON_TOWER, heed_alerts, run_alarms, touch_alarms};
use crate::decor::{Decor, crumble, drop_pieces, strike_decor};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, spawn_mook_entity, update_mooks};
use crate::level::Doodad;
use crate::parallax::ParallaxCamera;
use crate::villagers::{Villager, run_villagers};

const JUNGLE: u8 = 0;
const COL: i32 = 14;
const TOWER_X: f32 = COL as f32 * TILE;

/// A tower on the floor of a hall, and the camera before it. The hero stands far
/// from it, and he is dead for the enemies.
fn yard(ceiling: Option<usize>) -> App {
    let mut app = hall(0, ceiling);
    app.add_message::<Alert>();
    app.init_resource::<RippleArt>();
    app.add_systems(Update, touch_alarms.before(update_player));
    app.add_systems(
        Update,
        (
            heed_alerts,
            run_alarms,
            run_alarm_waves,
            strike_decor,
            crumble,
            drop_pieces,
            run_villagers,
        )
            .chain()
            .after(update_mooks),
    );
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(TOWER_X, 130.0, 0.0)));
    let tower = Doodad {
        x: COL,
        y: 1,
        dtype: ALARM,
        variation: ON_TOWER,
    };
    furnish(&mut app, JUNGLE, tower);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn tower(app: &mut App) -> Mut<'_, AlarmTower> {
    let world = app.world_mut();
    let mut towers = world.query::<&mut AlarmTower>();
    towers.single_mut(world).unwrap()
}

fn is_on(app: &mut App) -> bool {
    tower(app).is_on()
}

/// The hero presses the melee button `dx` px beside the tower.
fn press(app: &mut App, dx: f32) {
    place_hero(app, Vec2::new(TOWER_X + dx, 8.0));
    let press = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(app, press);
}

/// `AnimateRunning` of a scout beside the switch.
fn press_as_scout(app: &mut App) {
    let system = |mut towers: Query<&mut AlarmTower>, mut fb: PlayerFeedback| {
        towers.single_mut().unwrap().press(false, &mut fb);
    };
    bevy::ecs::system::RunSystemOnce::run_system_once(app.world_mut(), system).unwrap();
}

fn sounds(app: &mut App, sound: Sfx) -> usize {
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    sounds.drain().filter(|sfx| *sfx == sound).count()
}

/// The feet of the mooks.
fn mooks(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut mooks = world.query_filtered::<&Transform, With<Mook>>();
    let feet = mooks.iter(world).map(|tf| tf.translation.truncate());
    feet.map(|at| at - Vec2::new(0.0, SPRITE_OFFSET_Y))
        .collect()
}

#[test]
fn the_tower_is_silent_until_somebody_switches_it_on() {
    let mut app = yard(None);
    for _ in 0..600 {
        wait(&mut app, 1.0 / 60.0);
        assert_eq!(sounds(&mut app, Sfx::Siren), 0);
    }
    assert_eq!(count::<Mook>(&mut app), 0);
    press(&mut app, 20.0);
    assert!(!is_on(&mut app), "the switch is 16 px away at most");
    press(&mut app, 12.0);
    assert!(is_on(&mut app));
}

/// `alarmRate`.
#[test]
fn the_siren_howls_every_three_seconds() {
    let mut app = yard(None);
    press_as_scout(&mut app);
    let mut at = vec![];
    for step in 1..=400 {
        step_app(&mut app, PlayerInput::default());
        if sounds(&mut app, Sfx::Siren) > 0 {
            at.push(step as f32 / 60.0);
        }
    }
    let expected = [0.25, 3.25, 6.25];
    assert_eq!(at.len(), 3, "{at:?}");
    let is_near = |(at, expected): (&f32, f32)| (at - expected).abs() < 0.05;
    assert!(at.iter().zip(expected).all(is_near), "{at:?}");
}

/// `CallInParatroopers`.
#[test]
fn four_mooks_float_down_every_nine_seconds() {
    let mut app = yard(None);
    press_as_scout(&mut app);
    wait(&mut app, 2.9);
    assert_eq!(count::<Mook>(&mut app), 0);
    wait(&mut app, 0.2);
    let start = mooks(&mut app);
    let mut cols: Vec<f32> = start.iter().map(|feet| feet.x - TOWER_X).collect();
    cols.sort_by(f32::total_cmp);
    assert_eq!(cols, [-48.0, -16.0, 16.0, 48.0]);
    assert!(start.iter().all(|feet| feet.y > 260.0), "{start:?}");
    wait(&mut app, 1.0);
    let now = mooks(&mut app);
    let fell = start[0].y - now[0].y;
    assert!((35.0..50.0).contains(&fell), "{fell}");
    wait(&mut app, 7.7);
    assert_eq!(count::<Mook>(&mut app), 4);
    wait(&mut app, 0.5);
    assert_eq!(count::<Mook>(&mut app), 8);
}

#[test]
fn nobody_comes_through_a_roof() {
    let mut app = yard(Some(8));
    press_as_scout(&mut app);
    wait(&mut app, 4.0);
    assert_eq!(count::<Mook>(&mut app), 0);
}

/// `activatedPlayerNum`: the villagers come to the hero, and only once.
#[test]
fn the_hero_calls_four_villagers() {
    let mut app = yard(None);
    press(&mut app, 0.0);
    wait(&mut app, 3.2);
    assert_eq!(
        (count::<Mook>(&mut app), count::<Villager>(&mut app)),
        (0, 4)
    );
    let world = app.world_mut();
    let mut villagers = world.query_filtered::<&Transform, With<Villager>>();
    let height = villagers.iter(world).map(|tf| tf.translation.y);
    let highest = height.fold(0.0, f32::max);
    wait(&mut app, 1.0);
    let world = app.world_mut();
    let height = villagers.iter(world).map(|tf| tf.translation.y);
    let fell = highest - height.fold(0.0, f32::max);
    assert!((40.0..50.0).contains(&fell), "{fell}");

    wait(&mut app, 9.5);
    assert_eq!(count::<Villager>(&mut app), 4, "all of them are alive");
    press(&mut app, 0.0);
    assert!(!is_on(&mut app));
    press(&mut app, 0.0);
    wait(&mut app, 10.0);
    assert_eq!(count::<Villager>(&mut app), 4);
}

#[test]
fn the_hero_switches_off_what_a_scout_has_switched_on() {
    let mut app = yard(None);
    press_as_scout(&mut app);
    wait(&mut app, 1.0);
    press(&mut app, 0.0);
    sounds(&mut app, Sfx::Siren);
    wait(&mut app, 4.0);
    assert_eq!(sounds(&mut app, Sfx::Siren), 0);
    assert_eq!(count::<Mook>(&mut app), 0);
}

/// `Doodad.immuneToHeroDamage`, but it stands on a block (`attatchedToBlock`).
#[test]
fn only_the_loss_of_its_ground_brings_it_down() {
    let mut app = yard(None);
    app.world_mut().write_message(Explosion {
        pos: Vec2::new(TOWER_X, 30.0),
        radius: 12.0,
        damage: 25,
    });
    wait(&mut app, 0.5);
    assert_eq!(count::<AlarmTower>(&mut app), 1);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0][COL as usize] = 0;
    wait(&mut app, 0.5);
    assert_eq!(count::<AlarmTower>(&mut app), 0);
    assert_eq!(count::<Decor>(&mut app), 0);
}

/// The regular mooks at these places, without a hero in sight.
fn guards(app: &mut App, places: &[Vec2]) -> Vec<Entity> {
    let world = app.world_mut();
    let mut life = world.query::<&mut PlayerLife>();
    life.single_mut(world).unwrap().dead = true;
    let sprites = DoodadSprites::default();
    let spawn = |&feet: &Vec2| {
        let commands = &mut world.commands();
        spawn_mook_entity(commands, &sprites, feet, MookKind::Regular, false, false)
    };
    let mooks = places.iter().map(spawn).collect();
    world.flush();
    mooks
}

fn is_guard(app: &App, mook: Entity) -> bool {
    let extra = app.world().get::<MookExtra>(mook).unwrap();
    extra.guard.is_some()
}

/// `AlarmWaveExplosion.AddFlashBangPoint`: the howl flows round the walls.
#[test]
fn the_howl_alerts_whomever_it_reaches() {
    let mut app = yard(None);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells {
        row[COL as usize - 3] = 1;
    }
    let [near, behind] = [2.0, -5.0].map(|cols| Vec2::new(TOWER_X + cols * TILE, 8.0));
    let mooks = guards(&mut app, &[near, behind]);
    press_as_scout(&mut app);
    wait(&mut app, 0.2);
    assert!(!is_guard(&app, mooks[0]));
    let mut most = 0;
    for _ in 0..150 {
        step_app(&mut app, PlayerInput::default());
        most = most.max(count::<Ripple>(&mut app));
    }
    assert!((12..=60).contains(&most), "{most}");
    let alerted: Vec<bool> = mooks.iter().map(|&mook| is_guard(&app, mook)).collect();
    assert_eq!(alerted, [true, false]);
    assert_eq!(count::<AlarmWave>(&mut app), 0, "it has taken its 52 cells");
}

/// `Map.AlertNearbyMooks`.
#[test]
fn an_alert_reaches_only_those_near() {
    let mut app = yard(None);
    let places = [0.0, 60.0, 80.0].map(|dx| Vec2::new(TOWER_X + dx, 8.0));
    let mooks = guards(&mut app, &places);
    let scared = app.world_mut().get_mut::<MookExtra>(mooks[0]);
    let mut scared = scared.unwrap();
    (scared.panic, scared.panic_dir) = (1.0, -1.0);
    app.world_mut().write_message(Alert {
        at: Vec2::new(TOWER_X, 8.0),
        reach: Vec2::new(64.0, 40.0),
        hero: Some(Vec2::new(TOWER_X + 300.0, 8.0)),
    });
    step_app(&mut app, PlayerInput::default());
    let alerted: Vec<bool> = mooks.iter().map(|&mook| is_guard(&app, mook)).collect();
    assert_eq!(alerted, [false, true, false]);
    let extra = app.world().get::<MookExtra>(mooks[1]).unwrap();
    assert_eq!(extra.guard.unwrap().side, 1.0);
}

/// `DoAlertedThink`: so many shots at nobody, and when he calms down.
#[test]
fn an_alerted_enemy_shoots_at_nobody() {
    use crate::alarms::{Guard, Thought};
    for (kind, first, shots, calms_at) in [
        (MookKind::Regular, 1.86, 6, None),
        (MookKind::BigGuy, 0.867, 6, Some(21.27)),
        (MookKind::Grenadier, 0.7, 1, Some(2.45)),
        (MookKind::Bazooka, 1.86, 1, Some(3.92)),
        (MookKind::Jetpack, 0.8, 50, None),
    ] {
        let mut guard = Guard::new(kind, -1.0).unwrap();
        let mut fired = vec![];
        let mut calm = None;
        for step in 1..=2000 {
            let time = step as f32 * 0.01;
            match guard.think(kind, [1.0, 1.0], 0.01) {
                Some(Thought::Fire) => fired.push((time, guard.side)),
                Some(Thought::CalmDown) => {
                    calm = Some(time);
                    break;
                }
                None => {}
            }
        }
        if kind == MookKind::BigGuy {
            // The twenty seconds are not enough for him.
            assert_eq!(calm, None);
        } else {
            let gap = calm.unwrap_or(0.0) - calms_at.unwrap_or(0.0);
            assert!(gap.abs() < 0.03, "{kind:?}: {calm:?}");
        }
        assert!((fired[0].0 - first).abs() < 0.03, "{kind:?}: {fired:?}");
        assert_eq!(fired.len(), shots, "{kind:?}");
        // He looks around after his second shot.
        let sides: Vec<f32> = fired.iter().take(3).map(|shot| shot.1).collect();
        assert_eq!(sides, [-1.0, -1.0, 1.0][..sides.len()], "{kind:?}");
    }
    for kind in [MookKind::RiotShield, MookKind::Scout, MookKind::Dog] {
        assert!(Guard::new(kind, 1.0).is_none(), "{kind:?}");
    }
}
