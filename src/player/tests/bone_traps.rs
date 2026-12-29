//! `ProctolSpike`: bones that shoot out of the flesh of the aliens.

use super::barrels::{count, wait_until};
use super::beefy_satan::place_hero;
use super::climbers::alien;
use super::hanging::{furnish_all, hall};
use super::spikes::count_lives;
use super::*;
use crate::acid::Acid;
use crate::bone_trap::{
    BONE_TRAP, Bone, BoneTrap, Stain, crumble_bone_traps, run_bones, stop_at_bones, strike_bones,
};
use crate::decor::layer;
use crate::doodads::{
    Mook, MookCorpse, MookExtra, MookKind, resolve_doodad_hits, update_enemy_bullets,
    update_mook_corpses,
};
use crate::level::{Doodad, load_mission_level};
use crate::pathing::tests::map;
use crate::player::bros::spawn_strike;
use crate::spikes::{Impaled, impale};
use crate::vfx::{Breakable, DebrisParticle, VfxEvent};
use std::f32::consts::{FRAC_PI_2, PI};

/// The cells of the traps in the floor, in the ceiling, and in the walls.
const FLOOR: (i32, i32, i32) = (12, 2, 0);
const CEILING: (i32, i32, i32) = (12, 7, 0);
const LEFT_WALL: (i32, i32, i32) = (2, 2, 1);
const RIGHT_WALL: (i32, i32, i32) = (21, 2, 1);

/// The feet of whoever stands on the floor.
const GROUND: f32 = 24.0;
/// The middle of the hidden bone in the floor.
const HOME: Vec2 = Vec2::new(12.0 * TILE + 4.3, 8.0);
const LENGTH: f32 = 28.0;
/// The feet of whoever hangs on the bone in the floor.
const POINT: Vec2 = Vec2::new(HOME.x, HOME.y + LENGTH + 5.0);
const FAR: Vec2 = Vec2::new(300.0, GROUND);

const CLEAN: f32 = 34.0;
const RED: f32 = 50.0;
const GREEN: f32 = 66.0;

/// A hall with walls of two blocks and these traps. The hero is far from them.
fn den(traps: &[(i32, i32, i32)]) -> App {
    let (rock, air) = ("#".repeat(24), format!("##{}##", ".".repeat(20)));
    let mut rows = vec![rock.as_str(); 2];
    rows.extend([air.as_str(); 6]);
    rows.extend([rock.as_str(); 2]);
    let mut app = hall(0, None);
    count_lives(&mut app);
    app.insert_resource(map(&rows));
    let trap = |&(x, y, variation): &(i32, i32, i32)| Doodad {
        x,
        y,
        dtype: BONE_TRAP,
        variation,
    };
    furnish_all(&mut app, 3, traps.iter().map(trap).collect());
    let strikes = strike_bones.after(resolve_doodad_hits);
    app.add_systems(Update, strikes.before(update_bullets));
    app.add_systems(
        Update,
        (
            impale,
            update_enemy_bullets,
            (crumble_bone_traps, run_bones, stop_at_bones).chain(),
            update_player_life,
        )
            .chain()
            .after(update_mook_corpses)
            .after(update_player),
    );
    place_hero(&mut app, FAR);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The place of the only bone and the left edge of its picture.
fn bone(app: &mut App) -> (Vec2, f32) {
    let world = app.world_mut();
    let mut bones = world.query_filtered::<(&Transform, &Sprite), With<Bone>>();
    let (tf, sprite) = bones.single(world).unwrap();
    (tf.translation.truncate(), sprite.rect.unwrap().min.x)
}

fn is_out(app: &mut App) -> bool {
    bone(app).0 == HOME + Vec2::Y * LENGTH
}

/// The hero steps over the trap for a moment, and the bone comes out behind him.
fn lure(app: &mut App) {
    let feet = player_state(app).0;
    place_hero(app, Vec2::new(HOME.x, GROUND));
    step_app(app, PlayerInput::default());
    place_hero(app, feet);
    wait_until(app, "it is out", is_out);
}

/// An enemy who stays where he is.
fn stand(app: &mut App, feet: Vec2, hp: i32) -> Entity {
    let mook = spawn_mook(app, feet, hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

fn drop_body(app: &mut App, feet: Vec2, hp: i32) -> Entity {
    let corpse = MookCorpse {
        kind: MookKind::Regular,
        headless: false,
        vel: Vec2::ZERO,
        life: 12.0,
        grounded: true,
        blow: Vec2::ZERO,
        hp,
        time: 0.0,
        is_hurt: false,
        shock: default(),
    };
    let sprite = Sprite {
        rect: Some(Rect::new(160.0, 0.0, 192.0, 32.0)),
        ..default()
    };
    let tf = Transform::from_translation((feet + Vec2::Y * SPRITE_OFFSET_Y).extend(0.0));
    app.world_mut().spawn((corpse, sprite, tf)).id()
}

/// The feet of the only dead enemy, and whether a bone holds him.
fn body(app: &mut App) -> (Vec2, bool) {
    let world = app.world_mut();
    let mut bodies = world.query::<(&MookCorpse, &Transform, Has<Impaled>)>();
    let (corpse, tf, held) = bodies.single(world).unwrap();
    (corpse.feet(tf), held)
}

fn hp(app: &App, mook: Entity) -> i32 {
    app.world().get::<MookExtra>(mook).unwrap().hp
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// The hero is in the air and moves up or down.
fn throw_hero(app: &mut App, feet: Vec2, vel: Vec2) {
    place_hero(app, feet);
    let world = app.world_mut();
    let mut player = world.query::<&mut Player>().single_mut(world).unwrap();
    player.grounded = false;
    player.vel = vel;
    step_app(app, PlayerInput::default());
}

/// A blow at the middle of the only bone.
fn strike(app: &mut App, damage: i32) {
    let at = bone(app).0;
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, "", at, Vec2::splat(2.0), damage, 9, Vec2::ZERO);
    wait(app, 0.1);
}

fn sounds(app: &App, sfx: Sfx) -> usize {
    let sounds = app.world().resource::<Messages<Sfx>>();
    let new = sounds.iter_current_update_messages();
    new.filter(|&&sound| sound == sfx).count()
}

/// `rotate90` and `flipToClosestSurface`.
#[test]
fn bones_wait_in_the_floor_the_ceiling_and_the_walls() {
    for (trap, turn, home) in [
        (FLOOR, 0.0, HOME),
        (CEILING, PI, Vec2::new(12.0 * TILE - 4.3, 136.0)),
        (LEFT_WALL, -FRAC_PI_2, Vec2::new(8.0, 32.0 - 4.3)),
        (RIGHT_WALL, FRAC_PI_2, Vec2::new(360.0, 32.0 + 4.3)),
    ] {
        let mut app = den(&[trap]);
        let center = Vec2::new(trap.0 as f32, trap.1 as f32) * TILE;
        let hole = home - Rot2::radians(turn) * Vec2::new(0.3, 0.0);
        let world = app.world_mut();
        let mut parts = world.query::<(&Transform, &Sprite, Has<BoneTrap>, Has<Bone>)>();
        let mut parts: Vec<_> = (parts.iter(world))
            .filter(|(tf, sprite, ..)| {
                sprite.custom_size.is_none() && tf.translation.truncate().distance(center) < 25.0
            })
            .collect();
        parts.sort_by(|a, b| a.0.translation.z.total_cmp(&b.0.translation.z));
        let [back, bone, front] = parts[..] else {
            panic!("{trap:?}: {} parts", parts.len());
        };
        assert!(bone.3 && front.2);
        for (part, at, left, right) in [
            (back, hole, 0.0, 16.0),
            (bone, home, 34.0, 44.0),
            (front, hole, 16.0, 32.0),
        ] {
            let tf = part.0;
            let there = tf.translation.truncate();
            assert!(there.distance(at) < 0.01, "{trap:?}: {there}");
            let rotation = Quat::from_rotation_z(turn);
            assert!(tf.rotation.abs_diff_eq(rotation, 1e-3), "{trap:?}");
            assert_eq!(part.1.rect, Some(Rect::new(left, 0.0, right, 32.0)));
            // Before the blocks and behind the units.
            assert!((layer(6.8)..layer(0.0)).contains(&tf.translation.z));
        }
    }
}

/// The rows of `level_alienqueen` with traps.
#[test]
fn the_queen_has_bones_of_all_kinds() {
    let level = load_mission_level(&local_assets_dir(), 21);
    let mut app = hall(0, None);
    app.insert_resource(TerrainGrid::from_level(&level));
    let traps = level.doodads.into_iter().filter(|d| d.dtype == BONE_TRAP);
    furnish_all(&mut app, 3, traps.collect());
    let world = app.world_mut();
    let mut bones = world.query_filtered::<&Transform, With<Bone>>();
    let ways: Vec<Vec2> = bones
        .iter(world)
        .map(|tf| (tf.rotation * Vec3::Y).truncate().round())
        .collect();
    let of = |way: Vec2| ways.iter().filter(|&&other| other == way).count();
    let all = [Vec2::Y, Vec2::NEG_Y, Vec2::NEG_X, Vec2::X].map(of);
    assert_eq!(all, [7, 8, 3, 0]);
}

/// The ray of `State.Armed` up to 48 px.
#[test]
fn a_bone_shoots_at_whoever_comes_onto_its_line() {
    for (ahead, up, comes) in [
        (0.0, 0.0, true),
        (4.5, 0.0, true),
        (-4.5, 0.0, true),
        (5.5, 0.0, false),
        (-5.5, 0.0, false),
        (0.0, 41.0, true),
        (0.0, 46.0, false),
    ] {
        let mut app = den(&[FLOOR]);
        place_hero(&mut app, Vec2::new(HOME.x + ahead, GROUND + up));
        step_app(&mut app, PlayerInput::default());
        place_hero(&mut app, FAR);
        wait(&mut app, 0.4);
        assert_eq!(is_out(&mut app), comes, "{ahead}, {up}");
        assert!(!hero_is_dead(&mut app));
    }
}

/// `AddBoxCollider`: the aliens are longer before them than behind.
#[test]
fn a_bone_sees_a_unit_as_wide_as_it_is() {
    for (kind, ahead, behind) in [
        (MookKind::AlienXenomorph, 16.0, 8.0),
        (MookKind::AlienFaceHugger, 9.5, 5.5),
        (MookKind::AlienMelter, 9.5, 5.5),
        (MookKind::Dog, 6.5, 6.5),
    ] {
        for (x, comes) in [
            (-ahead - 0.4, false),
            (-ahead + 0.4, true),
            (behind - 0.4, true),
            (behind + 0.4, false),
        ] {
            let mut app = den(&[FLOOR]);
            let unit = alien(&mut app, kind, Vec2::new(HOME.x + x, GROUND), false);
            let mut unit = app.world_mut().get_mut::<Mook>(unit).unwrap();
            (unit.stun, unit.facing) = (60.0, 1.0);
            wait(&mut app, 0.4);
            assert_eq!(is_out(&mut app), comes, "{kind:?} at {x}");
        }
    }
}

#[test]
fn a_bone_shoots_at_the_living_only() {
    for (is_alive, comes) in [(true, true), (false, false)] {
        let mut app = den(&[FLOOR]);
        let feet = Vec2::new(HOME.x, GROUND);
        if is_alive {
            stand(&mut app, feet, 5);
        } else {
            drop_body(&mut app, feet, 100);
        }
        wait(&mut app, 0.4);
        assert_eq!(is_out(&mut app), comes);
    }
    let mut app = den(&[FLOOR]);
    let world = app.world_mut();
    let mut life = world.query::<&mut PlayerLife>().single_mut(world).unwrap();
    (life.dead, life.timer) = (true, 60.0);
    place_hero(&mut app, Vec2::new(HOME.x, GROUND));
    wait(&mut app, 0.4);
    assert!(!is_out(&mut app), "a dead hero");
    stand(&mut app, Vec2::new(HOME.x, GROUND), 5);
    wait(&mut app, 0.4);
    assert_eq!(count::<Impaled>(&mut app), 1, "it does not lift him");
}

#[test]
fn a_bone_warns_shoots_and_goes_back() {
    let mut app = den(&[FLOOR]);
    let lies = |app: &mut App| bone(app).0.y == HOME.y;
    place_hero(&mut app, Vec2::new(HOME.x, GROUND));
    step_app(&mut app, PlayerInput::default());
    place_hero(&mut app, FAR);
    let warns = wait_until(&mut app, "it comes", move |app| !lies(app));
    assert!((15..=18).contains(&warns), "{warns}");
    let first = bone(&mut app).0.y - HOME.y;
    assert!((0.1..3.0).contains(&first), "it is slow at first: {first}");
    let shoots = wait_until(&mut app, "it is out", is_out);
    assert!((3..=5).contains(&shoots), "{shoots}");
    let stands = wait_until(&mut app, "it goes back", |app| !is_out(app));
    assert!((119..=122).contains(&stands), "{stands}");
    assert_eq!(sounds(&app, Sfx::BoneShoots), 0);
    wait(&mut app, 0.5);
    let half = bone(&mut app).0.y - HOME.y;
    assert!((half - LENGTH * 0.5).abs() < 1.0, "{half}");
    wait_until(&mut app, "it lies", lies);
    // It is ready again.
    wait(&mut app, 0.15);
    lure(&mut app);
}

/// The `Shake` of the bone in the state `Warning`.
#[test]
fn a_bone_trembles_before_it_shoots() {
    for (trap, before, up) in [(FLOOR, HOME.x, Vec2::Y), (LEFT_WALL, 44.0, Vec2::X)] {
        let mut app = den(&[trap]);
        let home = bone(&mut app).0;
        place_hero(&mut app, Vec2::new(before, GROUND));
        step_app(&mut app, PlayerInput::default());
        place_hero(&mut app, FAR);
        let mut swings = vec![];
        for _ in 0..14 {
            step_app(&mut app, PlayerInput::default());
            let away = bone(&mut app).0 - home;
            assert_eq!(away.dot(up), 0.0, "{up}");
            swings.push(away.dot(up.perp()));
        }
        let [least, most] = [f32::min, f32::max].map(|f| swings.iter().copied().fold(0.0, f));
        assert!((-0.2..-0.15).contains(&least), "{up}: {swings:?}");
        assert!((0.15..=0.2).contains(&most), "{up}: {swings:?}");
        wait(&mut app, 0.15);
        let away = bone(&mut app).0 - home;
        assert_eq!(away, up * LENGTH, "it stands still");
    }
}

#[test]
fn a_bone_is_heard() {
    let mut app = den(&[FLOOR]);
    place_hero(&mut app, Vec2::new(HOME.x, GROUND));
    step_app(&mut app, PlayerInput::default());
    place_hero(&mut app, FAR);
    for (sfx, frames) in [
        (Sfx::BoneShoots, 15..=18),
        (Sfx::BoneRetreats, 123..=127),
        (Sfx::BoneArmed, 59..=62),
    ] {
        let after = wait_until(&mut app, "a sound", |app| sounds(app, sfx) == 1);
        assert!(frames.contains(&after), "{sfx:?}: {after}");
    }
}

/// `TryImpaleUnits` with `extendedImpale`.
#[test]
fn a_bone_pierces_the_hero_who_stays() {
    let mut app = den(&[FLOOR]);
    place_hero(&mut app, Vec2::new(HOME.x - 4.0, GROUND));
    wait_until(&mut app, "he is dead", hero_is_dead);
    assert_eq!(sounds(&app, Sfx::Impale), 1);
    for _ in 0..60 {
        step_app(&mut app, PlayerInput::default());
        assert_eq!(player_state(&mut app).0, POINT);
    }
    assert_eq!(bone(&mut app).1, RED);
    // The next life begins elsewhere.
    wait_until(&mut app, "he lives", |app| !hero_is_dead(app));
    wait(&mut app, 0.1);
    assert_eq!(count::<Impaled>(&mut app), 0);
}

#[test]
fn a_bone_does_nothing_to_a_hero_whom_nothing_hurts() {
    for is_in_rage in [true, false] {
        let mut app = den(&[FLOOR]);
        let world = app.world_mut();
        if is_in_rage {
            world.resource_mut::<ActiveSpecialBuffs>().rampage_timer = 60.0;
        } else {
            let mut life = world.query::<&mut PlayerLife>().single_mut(world).unwrap();
            life.invuln = 60.0;
        }
        place_hero(&mut app, Vec2::new(HOME.x, GROUND));
        wait_until(&mut app, "it is out", is_out);
        wait(&mut app, 0.5);
        assert!(!hero_is_dead(&mut app));
        assert_eq!(bone(&mut app).1, CLEAN);
    }
}

/// `RunImpaledMovement`: he sinks to the ground with the bone.
#[test]
fn a_pierced_enemy_rides_down_with_the_bone() {
    let mut app = den(&[FLOOR]);
    stand(&mut app, Vec2::new(HOME.x + 4.0, GROUND), 40);
    wait_until(&mut app, "he is dead", |app| count::<MookCorpse>(app) == 1);
    wait(&mut app, 1.9);
    assert_eq!(body(&mut app), (POINT, true));
    assert_eq!(bone(&mut app).1, RED);
    wait(&mut app, 0.6);
    let (at, held) = body(&mut app);
    let sinks = bone(&mut app).0.y + 5.0;
    assert!(held && (at.y - sinks).abs() < 0.01, "{at}");
    assert!((GROUND + 1.0..POINT.y - 5.0).contains(&at.y), "{at}");
    wait(&mut app, 0.8);
    assert_eq!(body(&mut app), (Vec2::new(HOME.x, GROUND), false));
}

#[test]
fn the_ones_in_the_ceiling_pierce_from_above() {
    let mut app = den(&[CEILING]);
    let x = 12.0 * TILE - 4.3;
    // He stands on a block.
    app.world_mut().resource_mut::<TerrainGrid>().cells[5][12] = 1;
    stand(&mut app, Vec2::new(x, 88.0), 5);
    wait_until(&mut app, "he is dead", |app| count::<MookCorpse>(app) == 1);
    let point = Vec2::new(x, 136.0 - LENGTH - 9.0);
    wait(&mut app, 1.0);
    let (at, held) = body(&mut app);
    assert!(held && at.distance(point) < 0.01, "{at}");
}

/// `BloodColor`.
#[test]
fn the_blood_of_an_alien_is_green() {
    let mut app = den(&[FLOOR]);
    let hugger = alien(
        &mut app,
        MookKind::AlienFaceHugger,
        Vec2::new(HOME.x, GROUND),
        false,
    );
    app.world_mut().get_mut::<Mook>(hugger).unwrap().stun = 60.0;
    wait_until(&mut app, "it is dead", |app| count::<Mook>(app) == 0);
    assert_eq!(bone(&mut app).1, GREEN);
}

/// `hasBeenCoverInAcid`: his bones fly up.
#[test]
fn a_bone_breaks_those_in_acid() {
    let mut app = den(&[FLOOR]);
    let mook = stand(&mut app, Vec2::new(HOME.x, GROUND), 1);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().acid = Some(Acid::new(0.0));
    wait_until(&mut app, "he is dead", |app| count::<Mook>(app) == 0);
    assert_eq!(count::<MookCorpse>(&mut app), 0);
    assert_eq!(bone(&mut app).1, GREEN);
    let world = app.world_mut();
    let mut debris = world.query::<&DebrisParticle>();
    let speeds: Vec<f32> = debris.iter(world).map(|bit| bit.vel.y).collect();
    let mean = speeds.iter().sum::<f32>() / speeds.len() as f32;
    assert!(mean > 60.0, "{speeds:?}");
}

/// A body takes 30 damage and does not stay.
#[test]
fn a_bone_tears_at_a_body() {
    let mut app = den(&[FLOOR]);
    let dead = drop_body(&mut app, Vec2::new(HOME.x, GROUND), 100);
    let beside = drop_body(&mut app, Vec2::new(HOME.x + 12.0, GROUND), 100);
    lure(&mut app);
    let hp = |app: &App, body| app.world().get::<MookCorpse>(body).unwrap().hp;
    assert_eq!((hp(&app, dead), hp(&app, beside)), (70, 100));
    assert_eq!(count::<Impaled>(&mut app), 0);
}

/// `TryImpaleUnits`: only those who move against it.
#[test]
fn a_bone_that_stands_pierces_whoever_falls_on_it() {
    for (vel, dies) in [
        (Vec2::new(0.0, -40.0), false),
        (Vec2::new(0.0, -100.0), true),
        (Vec2::new(0.0, 100.0), false),
    ] {
        let mut app = den(&[FLOOR]);
        lure(&mut app);
        throw_hero(&mut app, Vec2::new(HOME.x, GROUND + 25.0), vel);
        assert_eq!(hero_is_dead(&mut app), dies, "{vel}");
    }
    // One in the ceiling kills those who jump against it.
    for (vel, dies) in [(40.0, true), (-40.0, false), (-200.0, false)] {
        let mut app = den(&[CEILING]);
        let below = Vec2::new(12.0 * TILE - 4.3, 136.0 - LENGTH - 34.0);
        throw_hero(&mut app, below, Vec2::ZERO);
        place_hero(&mut app, FAR);
        wait(&mut app, 0.5);
        throw_hero(&mut app, below, Vec2::new(0.0, vel));
        assert_eq!(hero_is_dead(&mut app), dies, "{vel}");
    }
}

/// The collider that it has while it is out.
#[test]
fn a_bone_that_stands_stops_whoever_walks() {
    let mut app = den(&[FLOOR]);
    place_hero(&mut app, Vec2::new(HOME.x - 24.0, GROUND));
    lure(&mut app);
    let right = hold(false, false, false, true);
    run_for(&mut app, 0.8, right);
    let edge = HOME.x - 1.5 - TERRAIN_HALF.x;
    let at = player_state(&mut app).0;
    assert!((at.x - edge).abs() < 0.1, "{at}");
    assert!(!hero_is_dead(&mut app));
    run_for(&mut app, 1.5, right);
    assert!(!is_out(&mut app), "it goes back");
    let at = player_state(&mut app).0;
    assert!((at.x - edge).abs() < 0.1, "{at}");
    // Nothing is in his way when it has gone.
    let mut app = den(&[FLOOR]);
    place_hero(&mut app, Vec2::new(HOME.x - 24.0, GROUND));
    run_for(&mut app, 0.4, right);
    assert!(player_state(&mut app).0.x > HOME.x + 5.0);
}

/// `EvaluateImpalent` turns the collider off as long as somebody hangs there.
#[test]
fn nothing_stops_at_a_bone_that_holds_somebody() {
    let mut app = den(&[FLOOR]);
    stand(&mut app, Vec2::new(HOME.x, GROUND), 5);
    wait_until(&mut app, "he is dead", |app| count::<Impaled>(app) == 1);
    place_hero(&mut app, Vec2::new(HOME.x - 24.0, GROUND));
    run_for(&mut app, 0.8, hold(false, false, false, true));
    assert!(player_state(&mut app).0.x > HOME.x + 5.0);
    strike(&mut app, 100);
    assert_eq!(count::<Bone>(&mut app), 1);
}

#[test]
fn shots_end_in_a_bone_and_break_it() {
    let mut app = den(&[FLOOR]);
    let mook = stand(&mut app, Vec2::new(HOME.x + 20.0, GROUND), 100);
    place_hero(&mut app, Vec2::new(HOME.x - 40.0, GROUND));
    lure(&mut app);
    let fire = PlayerInput {
        fire_held: true,
        ..default()
    };
    for _ in 0..90 {
        step_app(&mut app, fire);
        if count::<Bone>(&mut app) == 0 {
            break;
        }
        assert_eq!(hp(&app, mook), 100);
    }
    assert_eq!(count::<Bone>(&mut app), 0);
    assert_eq!(sounds(&app, Sfx::BoneBreaks), 1);
    let gibs = app.world().resource::<Messages<VfxEvent>>();
    let is_clean = |event: &VfxEvent| {
        let doodad = Breakable::Bone(Stain::Clean);
        matches!(event, VfxEvent::DoodadGibs { doodad: gibs, .. } if *gibs == doodad)
    };
    assert_eq!(
        gibs.iter_current_update_messages()
            .filter(|e| is_clean(e))
            .count(),
        1
    );
    assert_eq!(count::<BoneTrap>(&mut app), 1, "its hole stays");
    run_for(&mut app, 0.5, fire);
    assert!(hp(&app, mook) < 100);
}

/// `health` and `damageDelay`.
#[test]
fn a_few_blows_break_a_bone() {
    let mut app = den(&[FLOOR]);
    strike(&mut app, 100);
    assert_eq!(count::<Bone>(&mut app), 1, "nothing hurts a hidden one");
    lure(&mut app);
    strike(&mut app, 2);
    strike(&mut app, 1);
    wait(&mut app, 0.3);
    assert_eq!(count::<Bone>(&mut app), 1, "the first blow guards it");
    strike(&mut app, 1);
    assert_eq!(count::<Bone>(&mut app), 0);

    let mut app = den(&[LEFT_WALL]);
    place_hero(&mut app, Vec2::new(40.0, GROUND));
    step_app(&mut app, PlayerInput::default());
    place_hero(&mut app, FAR);
    wait(&mut app, 0.5);
    strike(&mut app, 1);
    wait(&mut app, 0.3);
    strike(&mut app, 3);
    strike(&mut app, 3);
    assert_eq!(count::<Bone>(&mut app), 1, "the thick one");
    strike(&mut app, 1);
    assert_eq!(count::<Bone>(&mut app), 0);
}

#[test]
fn two_blows_at_once_break_a_bone_once() {
    let mut app = den(&[FLOOR]);
    lure(&mut app);
    let at = bone(&mut app).0;
    for _ in 0..2 {
        let commands = &mut app.world_mut().commands();
        spawn_strike(commands, "", at, Vec2::splat(2.0), 5, 9, Vec2::ZERO);
    }
    wait_until(&mut app, "it breaks", |app| count::<Bone>(app) == 0);
    assert_eq!(sounds(&app, Sfx::BoneBreaks), 1);
}

/// `isHorizontal`.
#[test]
fn a_bone_in_a_wall_throws_its_victims_off() {
    let mut app = den(&[LEFT_WALL]);
    stand(&mut app, Vec2::new(40.0, GROUND), 40);
    wait_until(&mut app, "he is dead", |app| count::<MookCorpse>(app) == 1);
    assert_eq!(count::<Impaled>(&mut app), 0);
    assert_eq!(bone(&mut app), (Vec2::new(8.0 + LENGTH, 27.7), RED));
    // It pierces nobody when it is out.
    place_hero(&mut app, Vec2::new(80.0, GROUND));
    run_for(&mut app, 0.8, hold(false, false, true, false));
    assert!(!hero_is_dead(&mut app));
    let at = player_state(&mut app).0;
    assert!((at.x - (36.0 + 13.0 + TERRAIN_HALF.x)).abs() < 0.1, "{at}");

    let mut app = den(&[RIGHT_WALL]);
    place_hero(&mut app, Vec2::new(330.0, GROUND));
    wait_until(&mut app, "he is dead", hero_is_dead);
    assert_eq!(count::<Impaled>(&mut app), 0);
}

/// `Doodad.Collapse` with `otherConnectedDoodads`.
#[test]
fn a_bone_goes_with_its_ground() {
    for (gone, other) in [(1, 0), (0, 1)] {
        let mut app = den(&[FLOOR]);
        stand(&mut app, Vec2::new(HOME.x, GROUND), 5);
        wait_until(&mut app, "he is dead", |app| count::<Impaled>(app) == 1);
        let is_solid = |app: &App, row| app.world().resource::<TerrainGrid>().is_solid(12, row);
        app.world_mut().resource_mut::<TerrainGrid>().cells[gone][12] = 0;
        wait(&mut app, 0.07);
        assert!(is_solid(&app, other));
        assert_eq!(count::<Bone>(&mut app), 1);
        wait(&mut app, 0.1);
        assert!(!is_solid(&app, other));
        assert_eq!(count::<Bone>(&mut app), 0);
        assert_eq!(count::<BoneTrap>(&mut app), 0);
        assert_eq!(count::<Impaled>(&mut app), 0);
        let world = app.world_mut();
        let mut parts = world.query::<(&Transform, &Sprite)>();
        let hole = Vec2::new(HOME.x - 0.3, HOME.y);
        let left = parts
            .iter(world)
            .filter(|(tf, _)| tf.translation.truncate() == hole);
        assert_eq!(left.count(), 0, "the hole is gone");
    }
}

#[test]
fn a_melee_strikes_a_bone() {
    // It has 3 points of health.
    let furnish = || {
        let mut app = den(&[FLOOR]);
        lure(&mut app);
        app
    };
    let middle = HOME + Vec2::Y * LENGTH;
    assert_melee_strikes(furnish, middle, Vec2::new(1.5, 13.0), |app| {
        count::<Bone>(app) == 0
    });
}
