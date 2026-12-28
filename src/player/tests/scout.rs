//! `ScoutMook`, `ScoutAI`, and `MookDoor.AlarmMooks`.

use std::collections::HashSet;

use super::barrels::count;
use super::hanging::{furnish, hall, set_trap};
use super::hearing::{asks, bang};
use super::*;
use crate::alarms::{ALARM, AlarmTower, Alert, ON_TOWER, heed_alerts};
use crate::doodads::{
    DoodadSprites, EnemyBullet, MookCorpse, MookExtra, MookKind, spawn_mook_entity, update_mooks,
};
use crate::hearing::hear_sounds;
use crate::level::Doodad;
use crate::mook_doors::{send_mooks_out, walk_out};
use crate::pathing::tests::{map, spot};
use crate::player::bros::spawn_strike;
use crate::scout::{Errand, Scout, run_errands, run_scouts};

const JUNGLE: u8 = 0;
const MOOK_DOOR: u16 = 10;

/// `h` is the hero, `s` a scout who looks to the left, `m` a mook, `D` a door of
/// the mooks, and `T` an alarm tower. There is no camera, so the door does not send
/// out its usual mooks.
struct Stage {
    app: App,
    scout: Entity,
    sheets: DoodadSprites,
}

fn feet_at(cell: (i32, i32)) -> Vec2 {
    Vec2::new(cell.0 as f32 * TILE, cell.1 as f32 * TILE - 8.0)
}

/// The hero is dead when there is no `h`.
fn stage(rows: &[&str]) -> Stage {
    let has = |mark: char| rows.iter().any(|row| row.contains(mark));
    let mut app = hall(0, None);
    app.add_message::<Alert>();
    app.insert_resource(map(rows));
    if has('D') {
        let (x, y) = spot(rows, 'D');
        let door = Doodad {
            x,
            y,
            dtype: MOOK_DOOR,
            variation: 0,
        };
        set_trap(&mut app, JUNGLE, door);
    }
    if has('T') {
        let (x, y) = spot(rows, 'T');
        let tower = Doodad {
            x,
            y,
            dtype: ALARM,
            variation: ON_TOWER,
        };
        furnish(&mut app, JUNGLE, tower);
    }
    app.add_systems(
        Update,
        (
            (run_scouts, run_errands, heed_alerts).chain(),
            (send_mooks_out, walk_out).chain(),
        )
            .chain()
            .after(update_mooks),
    );
    let images = Assets::<Image>::default();
    let sheets = DoodadSprites {
        mook_scout: images.reserve_handle(),
        mook_scout_disarmed: images.reserve_handle(),
        ..default()
    };
    app.insert_resource(sheets.clone());
    let world = app.world_mut();
    let mut heroes = world.query::<(&mut Transform, &mut PlayerLife)>();
    let (mut tf, mut life) = heroes.single_mut(world).unwrap();
    if has('h') {
        let at = feet_at(spot(rows, 'h')) + Vec2::new(0.0, SPRITE_OFFSET_Y);
        tf.translation = at.extend(tf.translation.z);
        life.invuln = f32::INFINITY;
    } else {
        life.dead = true;
    }
    let mut enlist = |mark: char, kind: MookKind| {
        let feet = feet_at(spot(rows, mark));
        let commands = &mut app.world_mut().commands();
        let mook = spawn_mook_entity(commands, &sheets, feet, kind, false, false);
        app.world_mut().flush();
        mook
    };
    let scout = enlist('s', MookKind::Scout);
    if has('m') {
        enlist('m', MookKind::Regular);
    }
    Stage { app, scout, sheets }
}

impl Stage {
    fn wait(&mut self, seconds: f32) {
        run_for(&mut self.app, seconds, PlayerInput::default());
    }

    /// Waits until `is_done`, `seconds` at most.
    fn wait_for(&mut self, seconds: f32, is_done: impl Fn(&mut Self) -> bool) {
        for _ in 0..(seconds * 60.0) as usize {
            if is_done(self) {
                return;
            }
            self.wait(1.0 / 60.0);
        }
        panic!("not in {seconds} s: the scout is at {}", self.feet());
    }

    fn feet(&self) -> Vec2 {
        let tf = self.app.world().get::<Transform>(self.scout).unwrap();
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    }

    fn cell(&self) -> (i32, i32) {
        crate::pathing::cell_at(self.feet())
    }

    fn is_calm(&self) -> bool {
        let scout = self.app.world().get::<Scout>(self.scout).unwrap();
        scout.is_calm()
    }

    /// Of the scout.
    fn sprite(&self) -> &Sprite {
        self.app.world().get::<Sprite>(self.scout).unwrap()
    }

    /// Column and row of his cell.
    fn picture(&self) -> (i32, i32) {
        let corner = self.sprite().rect.unwrap().min / 32.0;
        (corner.x as i32, corner.y as i32)
    }

    fn shows_flag(&self) -> bool {
        let world = self.app.world();
        let parts = world.get::<Children>(self.scout).unwrap();
        let look = world.get::<Visibility>(parts[0]).unwrap();
        *look != Visibility::Hidden
    }

    /// The mooks besides the scout, their feet and state.
    fn others(&mut self) -> Vec<(Entity, Vec2, MookExtra)> {
        let scout = self.scout;
        let world = self.app.world_mut();
        let mut mooks = world.query::<(Entity, &Transform, &MookExtra)>();
        let others = mooks.iter(world).filter(|(entity, ..)| *entity != scout);
        let below = |ex: &MookExtra| Vec2::new(0.0, ex.kind.frame_dims().2);
        others
            .map(|(entity, tf, ex)| (entity, tf.translation.truncate() - below(ex), ex.clone()))
            .collect()
    }
}

/// The bombers of the door do not blow the floor from under the hero.
const NEAR_DOOR: [&str; 6] = [
    "....................................................",
    "....................................................",
    "..h............s.........D..........................",
    "####################################################",
    "####################################################",
    "####################################################",
];

#[test]
fn he_runs_to_the_door_and_five_mooks_come_out() {
    let mut stage = stage(&NEAR_DOOR);
    stage.wait(0.1);
    assert!(!stage.is_calm());
    // `sightDelay`, and 10 cells at 100 px/s.
    let door = spot(&NEAR_DOOR, 'D');
    stage.wait_for(2.5, |stage| stage.cell() == door);
    let mut sent = HashSet::new();
    for _ in 0..480 {
        stage.wait(1.0 / 60.0);
        sent.extend(stage.others().iter().map(|other| other.0));
    }
    assert_eq!(sent.len(), 5);
}

/// `EnemyActionType.FollowPath` to `startPoint`.
#[test]
fn the_mooks_of_the_door_run_to_where_he_has_seen_the_hero() {
    let mut stage = stage(&NEAR_DOOR);
    let door = feet_at(spot(&NEAR_DOOR, 'D'));
    stage.wait_for(6.0, |stage| !stage.others().is_empty());
    let start = stage.others()[0].1;
    assert!((start.x - door.x).abs() < 4.0, "{start}");
    stage.wait(1.5);
    let feet = stage.others()[0].1;
    assert!(feet.x < door.x - 70.0, "{feet}");
}

#[test]
fn he_does_not_shoot() {
    let rows = NEAR_DOOR.map(|row| row.replace('D', "."));
    let mut stage = stage(&rows.each_ref().map(String::as_str));
    for _ in 0..240 {
        stage.wait(1.0 / 60.0);
        assert_eq!(count::<EnemyBullet>(&mut stage.app), 0);
    }
}

/// `LookForPlayer`: 300 px before him, and 20 px up and down.
#[test]
fn he_sees_only_what_is_before_him() {
    let behind = [
        "........................",
        "........................",
        ".........s.......h......",
        "########################",
    ];
    let above = [
        "..h.....................",
        "###.....................",
        "........................",
        "........................",
        ".........s..............",
        "########################",
    ];
    for rows in [&behind[..], &above[..]] {
        let mut stage = stage(rows);
        stage.wait(0.1);
        assert!(stage.is_calm(), "{rows:?}");
    }
}

#[test]
fn he_does_not_look_out_from_beyond_the_screen() {
    let mut stage = stage(&NEAR_DOOR);
    let scout = stage.feet().x;
    let camera = Transform::from_xyz(scout - 227.0 - 4.0, 130.0, 0.0);
    let camera = (crate::parallax::ParallaxCamera, camera);
    let camera = stage.app.world_mut().spawn(camera).id();
    stage.wait(0.05);
    assert!(stage.is_calm());
    let mut camera = stage.app.world_mut().entity_mut(camera);
    camera.get_mut::<Transform>().unwrap().translation.x += 20.0;
    stage.wait(0.05);
    assert!(!stage.is_calm());
}

/// `ScoutMook.AnimateRunning`: he does not touch a switch that somebody has used.
#[test]
fn he_switches_an_alarm_tower_on_once() {
    let rows = [
        "....................................................",
        "....................................................",
        "..h............s.........T..........................",
        "####################################################",
    ];
    let mut stage = stage(&rows);
    let is_on = |stage: &mut Stage| {
        let world = stage.app.world_mut();
        world.query::<&AlarmTower>().single(world).unwrap().is_on()
    };
    assert!(!is_on(&mut stage));
    stage.wait_for(3.0, is_on);
    for _ in 0..600 {
        stage.wait(1.0 / 60.0);
        assert!(is_on(&mut stage), "at {}", stage.feet());
    }
    assert!(stage.is_calm());
}

/// `ScoutAI.FullyAlert` without a `mookInterestPoint`.
#[test]
fn without_a_door_he_runs_away_once() {
    let rows = [
        "............................................................",
        "............................................................",
        "..h............s............................................",
        "############################################################",
    ];
    let mut stage = stage(&rows);
    stage.wait_for(6.5, |stage| stage.cell() == (15 + 32, 1));
    // He paces there until he calms down.
    let mut cols = vec![];
    stage.wait(0.5);
    for _ in 0..60 {
        stage.wait(0.05);
        cols.push(stage.cell().0);
    }
    cols.sort_unstable();
    cols.dedup();
    assert_eq!(cols, [46, 47, 48]);
    stage.wait_for(12.0, |stage| stage.is_calm());
    let from = stage.feet() - Vec2::X * TILE;
    let scout = stage.scout;
    let mut scout = stage.app.world_mut().get_mut::<Scout>(scout).unwrap();
    scout.alert(from, None);
    stage.wait(2.0);
    assert!((45..=49).contains(&stage.cell().0), "{:?}", stage.cell());
}

/// `PolymorphicAI.HearSound` asks a calm one only.
#[test]
fn one_who_runs_away_hears_nothing() {
    for (hero, hears) in [(".", true), ("h", false)] {
        let floor = format!("..{hero}............s{}", ".".repeat(44));
        let (air, rock) = (".".repeat(60), "#".repeat(60));
        let mut stage = stage(&[&air, &air, &floor, &rock]);
        stage.app.add_systems(Update, hear_sounds);
        stage.wait(0.5);
        assert_eq!(stage.is_calm(), hears);
        let from = stage.feet() + Vec2::X * 40.0;
        bang(&mut stage.app, from);
        let mut has_asked = false;
        for _ in 0..60 {
            stage.wait(1.0 / 60.0);
            has_asked |= asks(&stage.app, stage.scout);
        }
        assert_eq!(has_asked, hears);
    }
}

/// `ScoutMook.UseFire`: his arms are in the air for 0.4 s, and the flag shows for
/// half of the time to the next cry.
#[test]
fn he_throws_his_binoculars_away_and_cries() {
    let mut stage = stage(&NEAR_DOOR);
    assert_eq!(stage.sprite().image, stage.sheets.mook_scout);
    assert!(!stage.shows_flag());
    let (mut waves, mut runs, mut flag) = (0, 0, 0);
    for _ in 0..90 {
        stage.wait(1.0 / 60.0);
        match stage.picture() {
            (21..=24, 0) => waves += 1,
            (_, 1) => runs += 1,
            _ => {}
        }
        flag += usize::from(stage.shows_flag());
    }
    assert!(waves > 10 && runs > 20, "{waves} and {runs}");
    assert!((20..70).contains(&flag), "{flag}");
    let disarmed = stage.sheets.mook_scout_disarmed.clone();
    assert_eq!(stage.sprite().image, disarmed);
    // His body does not have them, either.
    let at = stage.feet() + Vec2::Y * 8.0;
    let commands = &mut stage.app.world_mut().commands();
    spawn_strike(commands, "", at, Vec2::splat(2.0), 3, 9, Vec2::ZERO);
    stage.wait(0.05);
    let world = stage.app.world_mut();
    let mut bodies = world.query_filtered::<&Sprite, With<MookCorpse>>();
    assert_eq!(bodies.single(world).unwrap().image, disarmed);
}

/// `Map.AlertNearbyMooks` within 64 x 40 px of him.
#[test]
fn his_cries_alert_those_whom_he_passes() {
    let rows = [
        "....................................................",
        "....................................................",
        "..h............s.........m..........................",
        "####################################################",
    ];
    let mut stage = stage(&rows);
    stage.wait_for(3.0, |stage| stage.others()[0].2.mind.is_alert());
    assert!(stage.others()[0].1.x - stage.feet().x < 64.0 + 8.0);
    // He looks to the hero, whom the scout has seen, and shoots at nobody.
    let (_, at, _) = stage.others()[0].clone();
    assert_eq!(count::<EnemyBullet>(&mut stage.app), 0);
    stage.wait_for(2.0, |stage| count::<EnemyBullet>(&mut stage.app) > 0);
    let (_, now, ex) = stage.others()[0].clone();
    assert!(now.distance(at) < 4.0, "{at} and {now}");
    assert!(ex.mind.is_alert());
}

#[test]
fn he_drops_down_and_climbs_up_to_the_door() {
    let down = [
        "..h............s....................",
        "####################................",
        "#####################...............",
        "######################..............",
        "...........................D........",
        "####################################",
    ];
    let up = [
        "..................D.................",
        "..............###o##################",
        ".................o..................",
        ".................o..................",
        ".................o..................",
        "..h............s.o..................",
        "####################################",
    ];
    for rows in [&down[..], &up[..]] {
        let mut stage = stage(rows);
        let door = spot(rows, 'D');
        stage.wait_for(6.0, |stage| stage.cell() == door);
        stage.wait_for(5.0, |stage| !stage.others().is_empty());
    }
}

#[test]
fn he_runs_up_a_ladder() {
    let rows = [
        "..................D.................",
        "..............###o##################",
        ".................o..................",
        ".................o..................",
        ".................o..................",
        "..h............s.o..................",
        "####################################",
    ];
    let mut stage = stage(&rows);
    stage.wait_for(6.0, |stage| stage.cell() == (17, 3));
    // `useNewLadderClimbingFrames` of the mooks is off.
    let (col, row) = stage.picture();
    assert!(col < 4 && row == 0, "{col}, {row}");
}

/// He is no longer interested in the alarm when something else frightens him.
#[test]
fn panic_makes_him_forget_the_door() {
    let mut stage = stage(&NEAR_DOOR);
    stage.wait(0.5);
    let scout = stage.scout;
    let mut extra = stage.app.world_mut().get_mut::<MookExtra>(scout).unwrap();
    (extra.panic, extra.panic_dir) = (0.5, 1.0);
    stage.wait(0.1);
    assert!(stage.is_calm());
}

/// `PolymorphicAI.HearSilencedSound` clears the queue with his errand in it.
#[test]
fn a_mook_of_the_door_who_wonders_forgets_his_errand() {
    let mut stage = stage(&NEAR_DOOR);
    stage.wait_for(6.0, |stage| count::<Errand>(&mut stage.app) > 0);
    let world = stage.app.world_mut();
    let mut runners = world.query_filtered::<(Entity, &mut MookExtra), With<Errand>>();
    let (runner, mut ex) = runners.iter_mut(world).next().unwrap();
    ex.mind.wonder(0.0);
    stage.wait(0.1);
    assert!(stage.app.world().get::<Errand>(runner).is_none());
}

/// `EnemyActionType.FollowPath`: a mook on his way does not look for the hero.
#[test]
fn a_mook_of_the_door_shoots_at_the_hero_when_he_is_there() {
    let mut stage = stage(&NEAR_DOOR);
    stage.wait_for(20.0, |stage| {
        for (mook, _, ex) in stage.others() {
            if ex.kind == MookKind::Suicide {
                // He would blow up the others.
                stage.app.world_mut().despawn(mook);
            }
        }
        count::<EnemyBullet>(&mut stage.app) > 0
    });
    let mut others = stage.others().into_iter();
    let (_, feet, ex) = others.find(|other| other.2.mind.is_alert()).unwrap();
    assert!(feet.x < 60.0 && ex.kind == MookKind::Regular, "{feet}");
    assert!(count::<Errand>(&mut stage.app) < stage.others().len());
}
