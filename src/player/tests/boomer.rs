//! The boomer of Hell (`MookHellBoomer`, `BoomerAI`, and `SlimeDrop`).

use super::blast_throws::last_units;
use super::hanging::{furnish, hall};
use super::*;
use crate::acid::Acid;
use crate::boomer::{Bursting, Vomit, burst_boomers, fly_vomit, vomit_at_hero, wobble_boomers};
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, ThrownMook, apply_explosions, spawn_mook_with_vel,
    update_mook_corpses, update_mooks, update_thrown_mooks,
};
use crate::level::Doodad;
use crate::maggots::Maggot;
use crate::player::bros::spawn_strike;
use crate::slime::SlimeSpill;

const HELL: u8 = 4;
const FLOOR: f32 = 8.0;
const CELL: f32 = 36.0;

fn crypt() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (
            vomit_at_hero,
            wobble_boomers,
            fly_vomit,
            update_thrown_mooks,
        )
            .chain()
            .after(update_mooks)
            .before(update_mook_corpses),
    );
    app.add_systems(Update, burst_boomers.after(update_mook_corpses));
    app
}

/// A boomer `dx` px from the hero who walks to `side`.
fn boomer(app: &mut App, dx: f32, side: f32) -> Entity {
    boomer_of(app, MookKind::HellBoomer, dx, side)
}

fn boomer_of(app: &mut App, kind: MookKind, dx: f32, side: f32) -> Entity {
    let sprites = DoodadSprites::default();
    let feet = Vec2::new(player_state(app).0.x + dx, FLOOR);
    let world = app.world_mut();
    let commands = &mut world.commands();
    let mook = spawn_mook_with_vel(commands, &sprites, feet, Vec2::ZERO, kind, false, false);
    world.flush();
    let mut state = world.get_mut::<Mook>(mook).unwrap();
    state.facing = side;
    let mut idle = world.get_mut::<crate::idle::Idle>(mook).unwrap();
    idle.walk_to(feet.x + side * 1000.0);
    mook
}

fn strike(app: &mut App, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 16.0), Vec2::new(160.0, 16.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, damage, 9, Vec2::ZERO);
}

fn cell(app: &App, entity: Entity) -> (usize, usize) {
    let sprite = app.world().get::<Sprite>(entity).unwrap();
    let corner = sprite.rect.unwrap().min / CELL;
    (corner.x as usize, corner.y as usize)
}

fn count<C: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&C>().iter(world).count()
}

fn body(app: &mut App) -> Entity {
    let world = app.world_mut();
    let mut found = world.query_filtered::<Entity, With<Bursting>>();
    found.single(world).unwrap()
}

/// Seconds up to the blast of the boomer.
fn blast(app: &mut App, seconds: f32) -> Option<(f32, EnemyExplosion)> {
    let mut cursor = app
        .world()
        .resource::<Messages<EnemyExplosion>>()
        .get_cursor_current();
    (1..=(seconds * 60.0) as u32).find_map(|frame| {
        step_app(app, PlayerInput::default());
        let blasts = app.world().resource::<Messages<EnemyExplosion>>();
        let blast = cursor.read(blasts).next().copied();
        blast.map(|blast| (frame as f32 / 60.0, blast))
    })
}

#[test]
fn hell_places_boomers() {
    let mut app = crypt();
    let doodad = Doodad {
        x: 12,
        y: 1,
        dtype: 74,
        variation: 4,
    };
    furnish(&mut app, HELL, doodad);
    let world = app.world_mut();
    let mut mooks = world.query::<(&MookExtra, &Transform, &Sprite)>();
    let (ex, tf, sprite) = mooks.single(world).unwrap();
    assert_eq!((ex.kind, ex.hp), (MookKind::HellBoomer, 25));
    assert_eq!(tf.translation.truncate(), Vec2::new(192.0, 8.0 + 15.0));
    assert_eq!(sprite.custom_size, Some(Vec2::splat(CELL)));
}

/// `AddSpeedLeft`: 20 px/s, and 6 px/s while he lifts his weight.
#[test]
fn a_boomer_waddles() {
    let mut app = crypt();
    let mook = boomer(&mut app, 60.0, 1.0);
    let mut speeds = vec![];
    for _ in 0..90 {
        step_app(&mut app, PlayerInput::default());
        let speed = app.world().get::<Mook>(mook).unwrap().vel.x;
        speeds.push((speed * 10.0).round() as i32);
    }
    speeds.sort();
    speeds.dedup();
    assert_eq!(speeds, [60, 200]);
}

/// `BoomerAI`: 0.2 s, a greeting, 0.8 s, and then 1.2 s of vomit, which flies
/// farther and farther.
#[test]
fn a_boomer_vomits_at_the_hero_he_sees() {
    let mut app = crypt();
    let mook = boomer(&mut app, 150.0, -1.0);
    let x = |app: &App| app.world().get::<Transform>(mook).unwrap().translation.x;
    let (mut starts, mut speeds, mut cells) = (vec![], vec![], vec![]);
    let mut seen = std::collections::HashSet::new();
    let mut stands_at = 0.0;
    for frame in 1..=150 {
        step_app(&mut app, PlayerInput::default());
        if frame == 20 {
            stands_at = x(&app);
        }
        let world = app.world_mut();
        for (drop, vomit) in world.query::<(Entity, &Vomit)>().iter(world) {
            if seen.insert(drop) {
                starts.push(frame as f32 / 60.0);
                speeds.push(vomit.vel.x);
            }
        }
        if !starts.is_empty() {
            cells.push(cell(&app, mook));
        }
    }
    // The mouth opens in six frames of 0.05 s.
    assert!((1.3..1.5).contains(&starts[0]), "{starts:?}");
    assert!((11..=14).contains(&starts.len()), "{starts:?}");
    assert!((-81.0..=-78.0).contains(&speeds[0]), "{speeds:?}");
    let gains: Vec<f32> = speeds.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gains.iter().all(|gain| (-16.0..-13.0).contains(gain)));
    assert!(cells[..40].iter().all(|cell| (7..=10).contains(&cell.0)));
    assert!(cells[..40].iter().all(|cell| cell.1 == 4), "{cells:?}");
    assert!((x(&app) - stands_at).abs() < 1.0 || starts.len() > 11);
}

/// `HeroController.CanSeePlayer` with the direction of his walk.
#[test]
fn a_boomer_does_not_see_behind_himself() {
    let mut app = crypt();
    boomer(&mut app, 60.0, 1.0);
    run_for(&mut app, 1.9, PlayerInput::default());
    assert_eq!(count::<Vomit>(&mut app), 0);
}

/// `SlimeDrop.trailColor` of `Slime Vomit Drop` is green.
#[test]
fn vomit_leaves_a_green_trail_and_no_blood() {
    let mut app = crypt();
    app.add_message::<VfxEvent>();
    boomer(&mut app, 60.0, -1.0);
    let (mut puffs, mut pops, mut blood) = (0, 0, 0);
    let mut cursor = app
        .world()
        .resource::<Messages<VfxEvent>>()
        .get_cursor_current();
    for _ in 0..150 {
        step_app(&mut app, PlayerInput::default());
        for event in cursor.read(app.world().resource::<Messages<VfxEvent>>()) {
            match event {
                VfxEvent::SlimeTrail { .. } => puffs += 1,
                VfxEvent::SlimePop { .. } => pops += 1,
                VfxEvent::BloodDrop { .. } => blood += 1,
                _ => {}
            }
        }
    }
    assert!(puffs > 40, "{puffs}");
    assert!((3..=14).contains(&pops), "{pops}");
    assert_eq!(blood, 0);
    let world = app.world_mut();
    let slime = Vec::from_iter(world.query::<&SlimeSpill>().iter(world).copied());
    assert_eq!(slime, vec![SlimeSpill::new(16.0, 1); pops]);
}

#[test]
fn vomit_covers_the_hero_in_acid() {
    let mut app = crypt();
    boomer(&mut app, 60.0, -1.0);
    assert_eq!(count::<Acid>(&mut app), 0);
    let hit = (0..150).find(|_| {
        step_app(&mut app, PlayerInput::default());
        count::<Acid>(&mut app) == 1
    });
    assert!(hit.is_some());
    assert!(!life(&mut app).dead);
}

fn life(app: &mut App) -> PlayerLife {
    let world = app.world_mut();
    let life = world.query::<&PlayerLife>().single(world).unwrap();
    PlayerLife {
        dead: life.dead,
        timer: life.timer,
        invuln: life.invuln,
        hit_applied: life.hit_applied,
    }
}

/// `MookHellBoomer.Death` and `CreateGibEffects`.
#[test]
fn a_dead_boomer_swells_and_bursts_into_bombers_and_maggots() {
    let mut app = crypt();
    boomer(&mut app, 100.0, 1.0);
    strike(&mut app, 24);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(count::<Bursting>(&mut app), 0);
    strike(&mut app, 2);
    run_for(&mut app, 0.05, PlayerInput::default());
    let body = body(&mut app);
    let place = app.world().get::<Transform>(body).unwrap().translation.x;
    assert_eq!(cell(&app, body).1, 5);

    let (time, blast) = blast(&mut app, 2.0).unwrap();
    assert!((1.1..1.3).contains(&time), "{time}");
    assert_eq!((blast.radius, blast.damage), (46.0, 9));
    let units = UnitBlast::new(57.5, 46.0, 460.0, 200.0).raised(-8.0);
    assert_eq!(last_units(&app), units);
    assert!((blast.pos - Vec2::new(place, FLOOR)).length() < 1.0);
    step_app(&mut app, PlayerInput::default());
    let world = app.world_mut();
    let mut thrown = world.query_filtered::<(&MookExtra, &Mook), With<ThrownMook>>();
    let mut speeds: Vec<i32> = thrown
        .iter(world)
        .map(|(ex, mook)| {
            assert_eq!(ex.kind, MookKind::UndeadBomber);
            mook.vel.x as i32
        })
        .collect();
    speeds.sort();
    assert_eq!(speeds, [-200, 0, 200]);
    assert_eq!(count::<Maggot>(&mut app), 16);
    assert_eq!(count::<Bursting>(&mut app), 0);
}

/// `SoulCatcherAI.GetInput`, `warningTime` of 0.4 s, `explosionRange` of 32, and
/// `MookHellSoulCatcher.SpawnMooksOnDeath`.
#[test]
fn a_soul_catcher_bursts_into_souls_at_the_sight_of_the_hero() {
    let mut app = crypt();
    let kind = MookKind::SoulCatcher;
    boomer_of(&mut app, kind, 60.0, 1.0);
    assert!(blast(&mut app, 1.9).is_none(), "he looks away");
    boomer_of(&mut app, kind, 200.0, -1.0);
    step_app(&mut app, PlayerInput::default());
    let body = body(&mut app);
    let place = app.world().get::<Transform>(body).unwrap().translation.x;

    let (time, blast) = blast(&mut app, 2.0).unwrap();
    assert!((0.3..0.5).contains(&time), "{time}");
    assert_eq!((blast.radius, blast.damage), (32.0, 9));
    let units = UnitBlast::new(40.0, 32.0, 460.0, 200.0).raised(-8.0);
    assert_eq!(last_units(&app), units);
    assert!((blast.pos - Vec2::new(place, FLOOR)).length() < 1.0);
    step_app(&mut app, PlayerInput::default());
    let world = app.world_mut();
    let mut thrown = world.query_filtered::<(&MookExtra, &Mook), With<ThrownMook>>();
    let mut speeds: Vec<i32> = thrown
        .iter(world)
        .map(|(ex, mook)| {
            assert_eq!(ex.kind, MookKind::LostSoul);
            mook.vel.x as i32
        })
        .collect();
    speeds.sort();
    assert_eq!(speeds, [-200, -100, 0, 100, 200]);
    assert_eq!(count::<Maggot>(&mut app), 16);
    assert_eq!(count::<Vomit>(&mut app), 0);
}

/// `MookHellBoomer.CreateGibEffects`: `CreateGibs` of a crushed one and twice
/// that of one who falls apart.
#[test]
fn the_burst_throws_three_sets_of_parts() {
    let mut app = crypt();
    app.add_message::<VfxEvent>();
    boomer(&mut app, 100.0, 1.0);
    let mut cursor = app
        .world()
        .resource::<Messages<VfxEvent>>()
        .get_cursor_current();
    strike(&mut app, 26);
    blast(&mut app, 2.0).unwrap();
    let mut sets = vec![];
    let mut floods = 0;
    for event in cursor.read(app.world().resource::<Messages<VfxEvent>>()) {
        match event {
            VfxEvent::Gibs { crushed, .. } => sets.push(*crushed),
            VfxEvent::BloodBlast { .. } => floods += 1,
            _ => {}
        }
    }
    sets.sort();
    assert_eq!(sets, [false, false, true]);
    assert_eq!(floods, 1);
}

/// `gibThreshold` of −25.
#[test]
fn a_swelling_boomer_bursts_early_when_he_is_hurt_more() {
    let mut app = crypt();
    boomer(&mut app, 100.0, 1.0);
    strike(&mut app, 25);
    run_for(&mut app, 0.1, PlayerInput::default());
    // He is safe for 0.2 s.
    strike(&mut app, 40);
    assert!(blast(&mut app, 0.3).is_none());
    strike(&mut app, 40);
    assert!(blast(&mut app, 0.1).is_some());
}

/// `Map.ExplodeUnits` of an enemy hurts the other ones too, but not the bombers
/// who come out after it.
#[test]
fn the_burst_hurts_the_enemies_around() {
    let mut app = crypt();
    app.init_resource::<crate::terrain::TerrainDirty>();
    app.add_systems(Update, apply_explosions.after(burst_boomers));
    boomer(&mut app, 100.0, 1.0);
    let hero = player_state(&mut app).0;
    let [near, far] = [130.0, 170.0].map(|dx| {
        let friend = spawn_mook(&mut app, hero + Vec2::new(dx, 0.0), 1);
        app.world_mut().get_mut::<Mook>(friend).unwrap().stun = 60.0;
        friend
    });
    let at = hero + Vec2::new(100.0, 8.0);
    let half = Vec2::new(4.0, 8.0);
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, half, 25, 1, Vec2::ZERO);
    blast(&mut app, 2.0).unwrap();
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(app.world().get::<Mook>(near).is_none());
    assert!(app.world().get::<Mook>(far).is_some());
    assert_eq!(count::<ThrownMook>(&mut app), 3);
}

/// `MookHellBoomer.Damage`: four frames of 0.033 s in the second row.
#[test]
fn a_hurt_boomer_wobbles() {
    let mut app = crypt();
    let mook = boomer(&mut app, 150.0, -1.0);
    run_for(&mut app, 0.5, PlayerInput::default());
    strike(&mut app, 5);
    let cells: Vec<_> = (0..12)
        .map(|_| {
            step_app(&mut app, PlayerInput::default());
            cell(&app, mook)
        })
        .collect();
    assert!(
        cells.contains(&(0, 1)) && cells.contains(&(3, 1)),
        "{cells:?}"
    );
    assert_eq!(cells[11], (0, 0), "{cells:?}");
}
