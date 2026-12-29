//! Drill carriers that come up out of the ground (`DrillCarrier`).

use super::blast_throws::wrecks;
use super::trucks::empty_road;
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookKind, ThrownMook, spawn_mook_entity, update_enemy_bullets,
    update_mooks, update_thrown_mooks,
};
use crate::vehicles::drill_carrier::{
    DrillCarrier, run_drill_carriers, spawn_drill_carrier, strike_drill_carriers,
};
use crate::vehicles::wreck_at;

/// The column of the carrier and its middle.
const COL: usize = 40;
const DRILL: f32 = 640.0;
/// Four rows of earth, and where the carrier stands then.
const GROUND: f32 = 56.0;
const STOP: f32 = GROUND - 12.0;
/// From 64 px below the level with 40 px/s.
const RISE: f32 = (STOP + 64.0) / 40.0;

fn earth(hero: f32, camera: f32) -> App {
    let mut app = empty_road(hero, camera);
    dig(&mut app, 0..60, 0..4, 1);
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.y = GROUND + SPRITE_OFFSET_Y;
    app.add_systems(
        Update,
        (strike_drill_carriers, run_drill_carriers)
            .chain()
            .before(update_bullets),
    );
    app
}

fn bury(app: &mut App) -> Entity {
    let world = app.world_mut();
    let grid = world.resource::<TerrainGrid>().clone();
    let feet = Vec2::new(DRILL, GROUND);
    let sprites = DoodadSprites::default();
    let drill = spawn_drill_carrier(&mut world.commands(), &sprites, &grid, feet, 0.0);
    world.flush();
    drill
}

fn dig(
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

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn height(app: &App, drill: Entity) -> f32 {
    app.world().get::<DrillCarrier>(drill).unwrap().feet.y
}

fn troopers(app: &mut App) -> Vec<Vec2> {
    let world = app.world_mut();
    let mut troopers = world.query_filtered::<&Mook, With<ThrownMook>>();
    troopers.iter(world).map(|mook| mook.vel).collect()
}

/// `ActivateUnitWhenOnScreen`.
#[test]
fn a_drill_carrier_waits_until_it_is_in_the_picture() {
    // The picture ends 227 px from the camera, and it is 16 px wide.
    for (gap, rises) in [(10.0, true), (25.0, false)] {
        let mut app = earth(48.0, DRILL - 227.0 - gap);
        let drill = bury(&mut app);
        wait(&mut app, 1.0);
        let y = height(&app, drill);
        let expected = if rises { -24.0 } else { -64.0 };
        assert!((y - expected).abs() < 1.5, "{gap} px off: {y}");
    }
}

#[test]
fn a_drill_carrier_digs_a_shaft_and_stands_in_it() {
    let mut app = earth(48.0, 600.0);
    let drill = bury(&mut app);
    wait(&mut app, RISE - 0.1);
    assert!(height(&app, drill) < STOP);
    wait(&mut app, 0.2);
    assert_eq!(height(&app, drill), STOP);
    let grid = app.world().resource::<TerrainGrid>();
    for row in &grid.cells[..4] {
        let dug: Vec<_> = (36..45).filter(|&col| row[col] == 0).collect();
        assert_eq!(dug, [COL - 1, COL, COL + 1]);
    }
    // Its floor and its roof.
    for col in COL as i32 - 1..=COL as i32 + 1 {
        let solid: Vec<_> = (3..8).filter(|&row| grid.is_solid(col, row)).collect();
        assert_eq!(solid, [3, 6], "column {col}");
    }
}

/// `CheckTargetY`.
#[test]
fn a_drill_carrier_stops_at_the_lower_one_of_its_sides() {
    let mut app = earth(48.0, 600.0);
    let drill = bury(&mut app);
    dig(&mut app, COL + 2..60, [3], 0);
    wait(&mut app, RISE + 0.2);
    assert_eq!(height(&app, drill), STOP - 16.0);
}

/// `FireWeapon`.
#[test]
fn eight_troopers_jump_out_in_turn_to_both_sides() {
    let mut app = earth(48.0, 600.0);
    bury(&mut app);
    wait(&mut app, RISE + 0.45);
    assert!(troopers(&mut app).is_empty());
    wait(&mut app, 0.1);
    assert_eq!(troopers(&mut app), [Vec2::new(125.0, 150.0)]);
    wait(&mut app, 5.0);
    let speeds: Vec<_> = troopers(&mut app).iter().map(|vel| vel.x).collect();
    let expected = [125.0, -150.0, 175.0, -200.0, 100.0, -125.0, 150.0, -175.0];
    assert_eq!(speeds, expected);
}

/// A wall 64 px away or nearer turns the leap.
#[test]
fn the_troopers_jump_out_at_the_free_side() {
    let mut app = earth(48.0, 600.0);
    bury(&mut app);
    dig(&mut app, COL + 3..60, [4, 5], 2);
    wait(&mut app, RISE + 1.1);
    let speeds: Vec<_> = troopers(&mut app).iter().map(|vel| vel.x).collect();
    assert_eq!(speeds, [-125.0, -150.0]);
}

#[test]
fn the_troopers_get_out_alive() {
    let mut app = earth(48.0, 600.0);
    bury(&mut app);
    app.add_systems(
        Update,
        (update_mooks, update_thrown_mooks)
            .chain()
            .before(update_bullets),
    );
    wait(&mut app, RISE);
    let mut out = std::collections::HashSet::new();
    for _ in 0..60 {
        wait(&mut app, 0.1);
        let world = app.world_mut();
        let mut mooks = world.query::<(Entity, &Mook, &Transform)>();
        let gone = mooks.iter(world).filter(|(_, mook, tf)| {
            let at = tf.translation;
            mook.alive && (at.x - DRILL).abs() > 16.0 && at.y > GROUND
        });
        out.extend(gone.map(|(entity, ..)| entity));
    }
    assert_eq!(out.len(), 8);
}

#[test]
fn a_drill_crushes_those_above_it() {
    let mut app = earth(DRILL + 10.0, 600.0);
    bury(&mut app);
    app.add_systems(Update, update_enemy_bullets.after(update_bullets));
    let world = app.world_mut();
    let at = Vec2::new(DRILL - 10.0, GROUND);
    let kind = MookKind::Regular;
    let sprites = DoodadSprites::default();
    spawn_mook_entity(&mut world.commands(), &sprites, at, kind, false, false);
    world.flush();
    wait(&mut app, RISE - 0.1);
    let world = app.world_mut();
    let mut mooks = world.query::<&Mook>();
    assert!(!mooks.iter(world).any(|mook| mook.alive));
    let life = world.query::<&PlayerLife>().single(world).unwrap();
    assert!(life.dead);
}

/// `CheckDislodged`.
#[test]
fn a_drill_carrier_falls_when_the_ground_beside_it_is_gone() {
    let cases: [(&[usize], &[usize], bool); 3] =
        [(&[3], &[], false), (&[3], &[3], true), (&[2, 3], &[], true)];
    for (left, right, falls) in cases {
        let mut app = earth(48.0, 600.0);
        let drill = bury(&mut app);
        wait(&mut app, RISE + 0.7);
        dig(&mut app, COL - 3..COL - 1, left.iter().copied(), 0);
        dig(&mut app, COL + 2..COL + 4, right.iter().copied(), 0);
        wait(&mut app, 0.3);
        assert_eq!(height(&app, drill) < STOP, falls, "{left:?} {right:?}");
        let is_empty = app.world().resource::<TerrainGrid>().caged.is_empty();
        assert_eq!(is_empty, falls, "{left:?} {right:?}");
        wait(&mut app, 0.7);
        let count = if falls { 1 } else { 3 };
        assert_eq!(troopers(&mut app).len(), count, "{left:?} {right:?}");
    }
}

/// `Tank.MakeEffectsDeath`.
#[test]
fn a_drill_carrier_blows_up() {
    let mut app = earth(48.0, 600.0);
    let drill = bury(&mut app);
    wait(&mut app, RISE + 0.1);
    let mut carrier = app.world_mut().get_mut::<DrillCarrier>(drill).unwrap();
    carrier.armor.hp = 0;
    assert_eq!(wrecks(&mut app, 0.1), [wreck_at(Vec2::new(DRILL, STOP))]);
}

#[test]
fn shots_at_its_roof_destroy_a_drill_carrier() {
    let mut app = earth(48.0, 600.0);
    let drill = bury(&mut app);
    wait(&mut app, RISE + 0.1);
    let shoot = |app: &mut App, damage: i32| {
        let shot = Bullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def: bro_defs::ProjectileDef {
                damage,
                ..bro_defs::BROS[0].projectile
            },
            pierce_left: 1,
            hit_cooldown: 0.0,
        };
        let at = Transform::from_xyz(DRILL - 40.0, STOP + 52.0, 0.0);
        app.world_mut().spawn((shot, Sprite::default(), at));
        wait(app, 0.2);
    };
    shoot(&mut app, 39);
    assert_eq!(height(&app, drill), STOP);
    shoot(&mut app, 1);
    let grid = app.world().resource::<TerrainGrid>();
    assert!(grid.caged.is_empty(), "it is no obstacle any more");
    // It jumps once and falls out of the level through its shaft.
    assert!(height(&app, drill) > STOP);
    wait(&mut app, 2.0);
    assert!(app.world().get_entity(drill).is_err());
    assert!(troopers(&mut app).is_empty());
}
