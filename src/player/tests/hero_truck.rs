//! The truck that brings the heroes (`HeroTransport`).

use super::trucks::empty_road;
use super::*;
use crate::doodads::{DoodadSprites, Mook, MookKind, spawn_mook_entity, update_enemy_bullets};
use crate::intro::update_intro;
use crate::level::{CampaignState, parse_level};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatform, OneWayPlatforms};
use crate::vehicles::hero_truck::{HeroTruck, drive_hero_truck, spawn_hero_truck, truck_platforms};

/// Where the truck stops, and the top of the earth.
const STOP: f32 = 80.0;
const GROUND: f32 = 56.0;

/// The hero waits in the truck, which starts at the height of `ground`.
fn wait_in_truck(app: &mut App, ground: f32) -> Entity {
    app.init_resource::<OneWayPlatforms>();
    app.add_systems(
        Update,
        (drive_hero_truck, update_intro)
            .chain()
            .before(update_player),
    );
    app.add_systems(Update, update_enemy_bullets.after(update_bullets));
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    let hero = heroes.single(world).unwrap();
    world
        .entity_mut(hero)
        .insert((PlayerIntro { pending: true }, Visibility::Hidden));
    let start = Vec2::new(STOP, ground);
    let truck = spawn_hero_truck(&mut world.commands(), default(), start);
    world.flush();
    truck
}

/// Four rows of earth.
fn earth() -> (App, Entity) {
    let mut app = empty_road(300.0, 227.0);
    fill(&mut app, 0..60, 0..4, 1);
    let truck = wait_in_truck(&mut app, GROUND);
    (app, truck)
}

pub(super) fn fill(
    app: &mut App,
    cols: std::ops::Range<usize>,
    rows: impl IntoIterator<Item = usize>,
    cell: u8,
) {
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in rows {
        grid.cells[row][cols.clone()].fill(cell);
    }
    let health = TerrainHealth::from_grid(&grid);
    app.insert_resource(health);
}

pub(super) fn soldier(app: &mut App, at: Vec2) -> Entity {
    let sprites = DoodadSprites::default();
    let world = app.world_mut();
    let kind = MookKind::Regular;
    let mook = spawn_mook_entity(&mut world.commands(), &sprites, at, kind, false, false);
    world.flush();
    mook
}

pub(super) fn is_alive(app: &App, mook: Entity) -> bool {
    app.world().get::<Mook>(mook).is_some_and(|mook| mook.alive)
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn feet(app: &App, truck: Entity) -> Vec2 {
    app.world().get::<HeroTruck>(truck).unwrap().feet
}

fn is_inside(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut heroes = world.query::<&PlayerIntro>();
    heroes.single(world).unwrap().pending
}

#[test]
fn the_truck_drives_in_from_the_edge_of_the_level_and_lets_the_hero_out() {
    let (mut app, truck) = earth();
    assert_eq!(feet(&app, truck), Vec2::new(-24.0, GROUND));
    // 130 px/s after a short start.
    wait(&mut app, 0.8);
    assert!(is_inside(&mut app));
    let x = feet(&app, truck).x;
    assert!((65.0..75.0).contains(&x), "{x}");
    while is_inside(&mut app) {
        wait(&mut app, 1.0 / 60.0);
    }
    assert_eq!(feet(&app, truck), Vec2::new(STOP, GROUND));
    let (at, ..) = player_state(&mut app);
    assert!((at.x - (STOP + 16.0)).abs() < 2.0, "{at}");
    assert!((at.y - (GROUND + 24.0)).abs() < 8.0, "{at}");
    let world = app.world_mut();
    let hero = world.query::<&Player>().single(world).unwrap();
    assert!((340.0..=430.0).contains(&hero.vel.y), "{}", hero.vel);
    // `SetCheckPoint`.
    assert_eq!(hero.spawn, Vec2::new(STOP + 32.0, GROUND + 16.0));
    wait(&mut app, 2.0);
    assert_eq!(feet(&app, truck), Vec2::new(STOP, GROUND), "it stands");
}

/// `DamageGround` and `HitLivingUnits`.
#[test]
fn the_truck_breaks_through_a_wall_and_kills_those_in_its_way() {
    let (mut app, truck) = earth();
    fill(&mut app, 4..6, 4..8, 1);
    let near = soldier(&mut app, Vec2::new(90.0, GROUND));
    let far = soldier(&mut app, Vec2::new(200.0, GROUND));
    wait(&mut app, 1.5);
    assert_eq!(feet(&app, truck), Vec2::new(STOP, GROUND));
    let grid = app.world().resource::<TerrainGrid>();
    for (row, cells) in grid.cells.iter().enumerate().take(8).skip(4) {
        assert_eq!(cells[4..6], [0, 0], "row {row}");
    }
    assert!(!is_alive(&app, near));
    assert!(is_alive(&app, far));
}

/// `Map.FindStartLocation` looks at the first column, and a bunker is on the
/// way.
#[test]
fn the_truck_of_the_fourth_level_ends_at_the_bottom() {
    let path = crate::assets::local_assets_dir().join("levels/level2.full");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return; // assets/local is a gitignored local cache
    };
    let level = parse_level(&text).expect("level2 parses");
    assert_eq!(level.start_location(), Vec2::new(80.0, 168.0));
    let mut app = empty_road(300.0, 227.0);
    let grid = TerrainGrid::from_level(&level);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    let truck = wait_in_truck(&mut app, 168.0);
    wait(&mut app, 3.0);
    assert!(!is_inside(&mut app));
    assert_eq!(feet(&app, truck), Vec2::new(80.0, 168.0));
}

/// `GetGroundHeight` and `RunFalling`.
#[test]
fn a_truck_on_one_edge_breaks_it_and_falls() {
    let (mut app, truck) = earth();
    wait(&mut app, 1.5);
    // The columns 3 to 7 are below the wheels.
    fill(&mut app, 4..9, 2..4, 0);
    wait(&mut app, 0.28);
    assert_eq!(feet(&app, truck).y, GROUND, "it shakes first");
    wait(&mut app, 0.6);
    assert_eq!(feet(&app, truck).y, GROUND - 32.0);
    let grid = app.world().resource::<TerrainGrid>();
    assert_eq!(grid.cells[3][3], 0, "its last support");
}

#[test]
fn a_truck_with_support_on_both_sides_stays() {
    let (mut app, truck) = earth();
    wait(&mut app, 1.5);
    fill(&mut app, 5..6, 2..4, 0);
    wait(&mut app, 1.0);
    assert_eq!(feet(&app, truck).y, GROUND);
}

/// `HitUnits`.
#[test]
fn a_falling_truck_crushes_those_below_it() {
    let (mut app, truck) = earth();
    wait(&mut app, 1.5);
    fill(&mut app, 2..10, 1..4, 0);
    let below = soldier(&mut app, Vec2::new(STOP, 8.0));
    let beside = soldier(&mut app, Vec2::new(STOP + 48.0, 8.0));
    wait(&mut app, 1.0);
    assert_eq!(feet(&app, truck).y, 8.0);
    assert!(!is_alive(&app, below));
    assert!(is_alive(&app, beside));
}

#[test]
fn a_truck_that_falls_out_of_the_level_lets_the_hero_out() {
    let (mut app, truck) = earth();
    fill(&mut app, 2..60, 0..4, 0);
    wait(&mut app, 2.0);
    assert!(feet(&app, truck).x < STOP);
    assert!(!is_inside(&mut app));
}

#[test]
fn the_truck_leaves_the_platforms_of_others_alone() {
    let (mut app, truck) = earth();
    let other = OneWayPlatform {
        min_x: 400.0,
        max_x: 440.0,
        top: 90.0,
        is_floor: false,
    };
    wait(&mut app, 0.1);
    app.world_mut().resource_mut::<OneWayPlatforms>().0 = vec![other];
    wait(&mut app, 1.5);
    let mut expected = vec![other];
    expected.extend(truck_platforms(feet(&app, truck)));
    let platforms = &app.world().resource::<OneWayPlatforms>().0;
    assert_eq!(platforms.len(), 4, "{platforms:?}");
    assert!(expected.iter().all(|platform| platforms.contains(platform)));
}

/// Heroes who already had `amount` missions in which the truck ran somebody
/// over play the mission `index`.
fn play_mission(app: &mut App, index: usize, amount: u32) {
    let mut progress = CampaignProgress::default();
    progress.truck.amount = amount;
    app.insert_resource(progress);
    app.insert_resource(CampaignState { index });
}

fn bloody_missions(app: &App) -> u32 {
    app.world().resource::<CampaignProgress>().truck.amount
}

/// `lastMissionThatBloodiedTheTruck`: two victims of one mission are one step.
#[test]
fn the_truck_gets_bloodier_when_it_runs_somebody_over() {
    let column = |app: &App, truck| {
        let sprite = app.world().get::<Sprite>(truck).unwrap();
        sprite.rect.unwrap().min.x / 96.0
    };
    let (mut app, truck) = earth();
    play_mission(&mut app, 3, 0);
    wait(&mut app, 0.1);
    assert_eq!((bloody_missions(&app), column(&app, truck)), (0, 10.0));
    for x in [60.0, 100.0] {
        soldier(&mut app, Vec2::new(x, GROUND));
    }
    wait(&mut app, 1.5);
    assert_eq!((bloody_missions(&app), column(&app, truck)), (1, 9.0));
    // `HitUnits` of a falling truck does not count.
    app.world_mut().resource_mut::<CampaignState>().index = 4;
    fill(&mut app, 2..10, 1..4, 0);
    let below = soldier(&mut app, Vec2::new(STOP, 8.0));
    wait(&mut app, 1.0);
    assert!(!is_alive(&app, below));
    assert_eq!(bloody_missions(&app), 1);
}

/// `bloodDrip1` and `bloodDrip2`.
#[test]
fn blood_drips_from_a_truck_after_ten_bloody_missions() {
    // The places and the times of the drops after the truck has stopped.
    let drops = |amount| {
        let (mut app, truck) = earth();
        play_mission(&mut app, 0, amount);
        wait(&mut app, 1.5);
        let feet = feet(&app, truck);
        let mut drops = [vec![], vec![]];
        for step in 0..12 * 60 {
            wait(&mut app, 1.0 / 60.0);
            let mut looks = app.world_mut().resource_mut::<Messages<VfxEvent>>();
            for look in looks.drain() {
                let VfxEvent::BloodDrip { kind, pos } = look else {
                    continue;
                };
                assert!(!kind.has_green_blood());
                let at = pos - feet;
                assert!((at.y - 18.47).abs() < 0.01, "{at}");
                let side = usize::from(at.x > 38.0);
                let aside = at.x - [32.94, 44.19][side];
                assert!(aside.abs() <= 3.0, "{at}");
                drops[side].push((aside, step as f32 / 60.0));
            }
        }
        drops
    };
    assert_eq!(drops(9), [vec![], vec![]]);
    for amount in [10, 25] {
        for drops in drops(amount) {
            assert_eq!(drops.len(), 4, "{drops:?}");
            for pair in drops.windows(2) {
                let [(aside, start), (other, end)] = [pair[0], pair[1]];
                assert!((end - start - 3.0).abs() < 0.04, "{drops:?}");
                assert_ne!(aside, other);
            }
        }
    }
}

/// `ParticleSpawner.Start`: the first drops fall while the truck drives in.
#[test]
fn the_first_drops_fall_within_the_first_second_or_so() {
    let (mut app, _) = earth();
    play_mission(&mut app, 0, 10);
    let mut times = vec![];
    for step in 0..90 {
        wait(&mut app, 1.0 / 60.0);
        let mut looks = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        let is_drip = |look: &VfxEvent| matches!(look, VfxEvent::BloodDrip { .. });
        let count = looks.drain().filter(is_drip).count();
        times.extend(vec![step as f32 / 60.0; count]);
    }
    assert_eq!(times.len(), 2, "{times:?}");
    assert!(
        times.iter().all(|time| (0.18..1.25).contains(time)),
        "{times:?}"
    );
    assert_ne!(times[0], times[1]);
}
