//! The helicopter that takes the hero away (`Helicopter`).

use super::barrels::count;
use super::beefy_satan::place_hero;
use super::blast_throws::wrecks;
use super::*;
use crate::bosses::{MechState, MookMech};
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookCorpse, MookKind, spawn_mook_corpse, update_enemy_bullets,
};
use crate::extraction::{
    ExtractionPhase, ExtractionSprites, ExtractionState, FlightView, blow_up_level,
    update_extraction,
};
use crate::flow::MissionFail;
use crate::helicopter::{
    Helicopter, board_helicopters, carry_hero, dress_helicopters, fly_helicopters,
    strike_helicopters,
};
use crate::hell_air::{Mote, drift_motes};
use crate::triggers::HIDDEN_EXPLOSIVES;
use crate::vehicles::Engine;
use crate::vfx::Breakable;

const CHECKPOINT: Vec2 = Vec2::new(800.0, 200.0);
/// 10 px beside it and 70 px over it.
const PLACE: Vec2 = Vec2::new(790.0, 270.0);
/// On the ground, away from everything.
const AWAY: Vec2 = Vec2::new(200.0, 8.0);

/// A wide sky over a floor, and a hero who is away.
fn sky() -> App {
    let mut app = bro_app(0);
    let mut grid = TerrainGrid {
        width: 100,
        height: 60,
        cells: vec![vec![0; 100]; 60],
        back: vec![vec![0; 100]; 60],
        ..default()
    };
    grid.cells[0].fill(2);
    app.insert_resource(TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.init_resource::<DoodadSprites>();
    app.init_resource::<ExtractionSprites>();
    app.init_resource::<ExtractionState>();
    app.init_resource::<MissionFail>();
    app.add_systems(
        Update,
        strike_helicopters
            .after(update_player)
            .before(update_bullets),
    );
    app.add_systems(
        Update,
        (
            blow_up_level,
            board_helicopters,
            fly_helicopters,
            carry_hero,
            dress_helicopters,
            update_extraction,
            (update_enemy_bullets, drift_motes),
        )
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    place_hero(&mut app, AWAY);
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn end(app: &mut App) -> Mut<'_, ExtractionState> {
    app.world_mut().resource_mut::<ExtractionState>()
}

fn call(app: &mut App) {
    end(app).call(CHECKPOINT);
    wait(app, 1.0 / 60.0);
}

/// The helicopters with their places, a falling one first.
fn all(app: &mut App) -> Vec<(Entity, Vec2)> {
    let world = app.world_mut();
    let mut helis = world.query::<(Entity, &Transform, &Helicopter)>();
    let mut helis: Vec<_> = helis.iter(world).collect();
    helis.sort_by_key(|(.., heli)| !heli.is_crashing());
    let place = |tf: &Transform| tf.translation.truncate();
    helis
        .iter()
        .map(|(heli, tf, _)| (*heli, place(tf)))
        .collect()
}

fn at(app: &mut App) -> Vec2 {
    all(app)[0].1
}

fn heli(app: &mut App) -> Mut<'_, Helicopter> {
    let (heli, _) = all(app)[0];
    app.world_mut().get_mut::<Helicopter>(heli).unwrap()
}

/// One that hangs over the checkpoint.
fn waiting() -> App {
    let mut app = sky();
    call(&mut app);
    wait(&mut app, 5.0);
    app
}

/// It hangs on the ladder of `waiting`.
fn boarded(app: &mut App, from: Vec2) {
    let place = at(app) + from;
    place_hero(app, place);
    wait(app, 1.0 / 60.0);
}

fn feet(app: &mut App) -> Vec2 {
    player_state(app).0
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    let mut lives = world.query::<&PlayerLife>();
    lives.single(world).unwrap().dead
}

fn drain<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}

/// `Enter` and `FindBestWayIn`: from 45 degrees on the left.
#[test]
fn it_flies_in_from_the_upper_left_and_hangs_over_the_checkpoint() {
    let mut app = sky();
    call(&mut app);
    let start = PLACE + Vec2::new(-141.4, 141.4);
    let first = at(&mut app);
    assert!(first.distance(start) < 10.0, "{first}");
    assert!((heli(&mut app).vel - Vec2::new(283.0, -424.0)).length() < 40.0);
    wait(&mut app, 0.5);
    let near = at(&mut app);
    assert!(near.distance(PLACE) < 100.0, "it is fast: {near}");
    wait(&mut app, 4.5);
    let mut heights = vec![];
    for _ in 0..70 {
        wait(&mut app, 1.0 / 60.0);
        let at = at(&mut app);
        assert!((at.x - PLACE.x).abs() < 0.5, "{at}");
        heights.push(at.y - PLACE.y);
    }
    let low = heights.iter().copied().fold(f32::MAX, f32::min);
    let high = heights.iter().copied().fold(f32::MIN, f32::max);
    assert!((-2.0..-1.3).contains(&low), "{low}");
    assert!((1.3..2.0).contains(&high), "{high}");
    assert_eq!(all(&mut app).len(), 1);
}

#[test]
fn a_level_that_is_over_calls_none() {
    let mut app = sky();
    end(&mut app).phase = ExtractionPhase::Won;
    call(&mut app);
    assert!(all(&mut app).is_empty() && end(&mut app).is_over());
}

/// `CheckDirection`.
#[test]
fn it_takes_the_first_free_way() {
    let wall = |cells: &[(usize, usize, usize)]| {
        let mut app = sky();
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for &(col, from, to) in cells {
            (from..to).for_each(|row| grid.cells[row][col] = 2);
        }
        call(&mut app);
        (at(&mut app) - PLACE).normalize()
    };
    let up_left = Vec2::new(-0.71, 0.71);
    let cases: [(&str, &[_], Vec2); 6] = [
        ("open", &[], up_left),
        // It touches the helicopter at the start.
        ("beside", &[(46, 16, 19)], up_left),
        // 30 px beside the way.
        ("a block", &[(38, 31, 32)], Vec2::new(-0.97, 0.26)),
        (
            "a tower on the left",
            &[(30, 0, 40)],
            Vec2::new(-0.42, 0.91),
        ),
        (
            "a high tower on the left",
            &[(30, 0, 60)],
            Vec2::new(0.02, 1.0),
        ),
        (
            "a roof",
            &[(30, 0, 60), (49, 40, 41)],
            Vec2::new(0.71, 0.71),
        ),
    ];
    for (what, cells, way) in cases {
        let found = wall(cells);
        assert!(found.distance(way) < 0.06, "{what}: {found}");
    }
}

fn shoot(app: &mut App, damage: i32, at: Vec2) -> Entity {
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
    let place = Transform::from_translation(at.extend(0.0));
    app.world_mut().spawn((shot, Sprite::default(), place)).id()
}

/// `Damage`: 3 points of health.
#[test]
fn shots_and_blasts_of_anybody_bring_it_down() {
    let edge = Vec2::new(-20.0, 20.0);
    for (damage, crashes) in [(2, false), (3, true)] {
        let mut app = waiting();
        let from = at(&mut app) + edge;
        let shot = shoot(&mut app, damage, from);
        wait(&mut app, 0.1);
        assert_eq!(heli(&mut app).is_crashing(), crashes);
        assert!(app.world().get_entity(shot).is_err(), "it ends there");
    }
    // Under the body.
    let mut app = waiting();
    let below = at(&mut app);
    let shot = shoot(&mut app, 9, below);
    wait(&mut app, 0.1);
    assert_eq!(heli(&mut app).health, 3);
    assert!(app.world().get_entity(shot).is_ok());

    for left in [2, 1, 0] {
        let from = at(&mut app) + edge;
        let shot = EnemyBullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
        };
        let place = Transform::from_translation(from.extend(0.0));
        app.world_mut().spawn((shot, Sprite::default(), place));
        wait(&mut app, 0.1);
        assert_eq!(heli(&mut app).health, left);
        assert_eq!(heli(&mut app).is_crashing(), left == 0);
    }

    // `DamageGround` reaches as far as half of its range.
    for (far, crashes) in [(28.0, true), (31.0, false)] {
        let mut app = waiting();
        let pos = at(&mut app) + Vec2::new(24.0 + far, 20.0);
        app.world_mut().write_message(Explosion {
            pos,
            radius: 58.0,
            damage: 20,
            units: HIDDEN_EXPLOSIVES,
            ..default()
        });
        wait(&mut app, 0.1);
        assert_eq!(heli(&mut app).is_crashing(), crashes, "{far} px away");
    }
}

/// `Update` of a crash and `Death`.
#[test]
fn a_shot_one_falls_smokes_and_blows_up() {
    let mut app = waiting();
    let from = at(&mut app);
    let speed = heli(&mut app).vel.y;
    heli(&mut app).health = 0;
    wait(&mut app, 1.0);
    let now = at(&mut app);
    let falls = from.y + speed - now.y;
    assert!((falls - 60.0).abs() < 2.0, "120 px/s2: {falls}");
    assert!((10.0..25.0).contains(&(now.x - from.x)), "{now}");
    // Two puffs and two sparks 30 times in a second.
    let motes = count::<Mote>(&mut app);
    assert!((60..120).contains(&motes), "{motes}");
    drain::<VfxEvent>(&mut app);

    let blasts = wrecks(&mut app, 1.5);
    let [blast] = blasts[..] else {
        panic!("{blasts:?}");
    };
    assert!((blast.pos.y - 32.0).abs() < 4.0, "on the ground: {blast:?}");
    assert_eq!(blast.damage, 15);
    assert_eq!(blast.units, UnitBlast::new(128.0, 48.0, 200.0, 10.0));
    let grid = app.world().resource::<TerrainGrid>();
    let col = (blast.pos.x / TILE).round() as usize;
    assert_eq!(grid.cells[0][col], 0, "it digs a hole");
}

#[test]
fn it_breaks_to_pieces() {
    let mut app = waiting();
    heli(&mut app).health = 0;
    let (mut pieces, mut blasts) = (vec![], vec![]);
    for _ in 0..150 {
        wait(&mut app, 1.0 / 60.0);
        for event in drain::<VfxEvent>(&mut app) {
            match event {
                VfxEvent::DoodadGibs {
                    doodad,
                    pos,
                    force,
                    vel,
                } => pieces.push((doodad, pos, force, vel)),
                VfxEvent::Explosion { pos, radius } => blasts.push((pos, radius)),
                _ => {}
            }
        }
    }
    let [(Breakable::Helicopter, pos, force, vel)] = pieces[..] else {
        panic!("{pieces:?}");
    };
    assert_eq!((force, vel), (Vec2::splat(100.0), Vec2::new(0.0, 100.0)));
    let right = (pos + Vec2::new(24.0, 24.0), 24.0);
    let left = (pos + Vec2::new(-24.0, 24.0), 24.0);
    assert_eq!(blasts, [right, right, left, left]);
}

/// `Map.ExplodeUnits` with `playerNum` -1.
#[test]
fn its_blast_kills_the_hero_below_it() {
    for (aside, dies) in [(0.0, true), (90.0, false)] {
        let mut app = waiting();
        let below = at(&mut app).x + 30.0 + aside;
        place_hero(&mut app, Vec2::new(below, 8.0));
        heli(&mut app).health = 0;
        wait(&mut app, 0.1);
        while count::<Helicopter>(&mut app) == 2 {
            assert!(!is_dead(&mut app));
            wait(&mut app, 1.0 / 60.0);
        }
        wait(&mut app, 0.05);
        assert_eq!(is_dead(&mut app), dies, "{aside} px away");
    }
}

/// `CallInNewHelicopter`.
#[test]
fn another_one_comes_after_four_seconds_from_far_away() {
    let mut app = waiting();
    for _ in 0..2 {
        // Without the hole of the first one.
        app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(2);
        heli(&mut app).health = 0;
        wait(&mut app, 0.1);
        let [_, (_, start)] = all(&mut app)[..] else {
            panic!("there are two");
        };
        let far = start - PLACE;
        assert!(far.distance(Vec2::new(-353.6, 353.6)) < 0.1, "{far}");
        wait(&mut app, 3.8);
        assert_eq!(all(&mut app).len(), 1, "the first one is gone");
        assert_eq!(at(&mut app), start, "it waits");
        wait(&mut app, 0.5);
        assert!(at(&mut app).x > start.x + 20.0);
        wait(&mut app, 6.0);
        let now = at(&mut app);
        assert!(now.distance(PLACE) < 3.0, "{now}");
        assert_eq!(end(&mut app).phase, ExtractionPhase::Called);
    }
}

/// `FindBestWayIn` of the first one after `Map.helicopterCallCount` flights.
#[test]
fn one_after_a_drop_off_comes_from_far_away_too() {
    let mut app = sky();
    end(&mut app).flights = 1;
    call(&mut app);
    let far = at(&mut app).distance(PLACE);
    assert!((far - 500.0).abs() < 5.0, "{far}");
    let vel = heli(&mut app).vel;
    assert!((vel - Vec2::new(70.7, -106.1)).length() < 40.0, "{vel}");
}

/// `GetUnitsInRange` at the hub of the rotor.
#[test]
fn the_rotor_cuts_who_touches_it() {
    let cases = [
        (Vec2::new(22.0, 28.0), true),
        (Vec2::new(-22.0, 28.0), true),
        (Vec2::new(24.0, 28.0), false),
        (Vec2::new(0.0, 32.0), true),
        (Vec2::new(0.0, 36.0), false),
        (Vec2::new(0.0, 20.0), false),
    ];
    for (from, dies) in cases {
        let mut app = waiting();
        let place = at(&mut app) + from;
        let mook = spawn_mook(&mut app, place, 15);
        drain::<Sfx>(&mut app);
        wait(&mut app, 1.0 / 60.0);
        let alive = app.world().get::<Mook>(mook).is_some_and(|mook| mook.alive);
        assert_eq!(!alive, dies, "{from}");
        let cuts = drain::<Sfx>(&mut app).contains(&Sfx::RotorCut);
        assert_eq!(cuts, dies);
        assert_eq!(heli(&mut app).health, 3);

        // And the hero.
        let mut app = waiting();
        let place = at(&mut app) + from;
        place_hero(&mut app, place);
        wait(&mut app, 0.05);
        assert_eq!(is_dead(&mut app), dies, "{from}");
    }
}

#[test]
fn the_rotor_tears_bodies() {
    let mut app = waiting();
    let kind = MookKind::Regular;
    let place = at(&mut app) + Vec2::new(0.0, 28.0 + kind.frame_dims().2);
    let sprites = DoodadSprites::default();
    let commands = &mut app.world_mut().commands();
    let body = spawn_mook_corpse(
        commands,
        Some(&sprites),
        place,
        Vec2::ZERO,
        1.0,
        kind,
        Some(0),
    );
    app.world_mut().flush();
    drain::<Sfx>(&mut app);
    wait(&mut app, 1.0 / 60.0);
    assert!(drain::<Sfx>(&mut app).contains(&Sfx::RotorCut));
    let body = app.world().get::<MookCorpse>(body.unwrap()).unwrap();
    assert_eq!((body.hp, body.blow.y), (-20, 250.0));
    assert!(body.blow.x.abs() <= 300.0 && body.vel.y == 250.0);
}

/// `MookArmouredGuy` and `Brominator.Damage`.
#[test]
fn a_walking_machine_and_a_metal_bro_bring_the_rotor_to_a_stop() {
    let mut app = waiting();
    let place = at(&mut app) + Vec2::new(0.0, 28.0 + 24.0);
    app.world_mut().spawn((
        MookMech {
            state: MechState::EnemyPiloted,
            hp: 25,
            vel: Vec2::ZERO,
            grounded: true,
            facing: 1.0,
            fuel: 1.0,
            fire_timer: 9.0,
            anim_timer: 0.0,
            anim_frame: 0,
            self_destruct_timer: 0.0,
            flash_timer: 0.0,
        },
        Transform::from_translation(place.extend(0.0)),
    ));
    drain::<Sfx>(&mut app);
    wait(&mut app, 1.0 / 60.0);
    assert!(!drain::<Sfx>(&mut app).contains(&Sfx::RotorCut));
    wait(&mut app, 1.0 / 60.0);
    assert!(heli(&mut app).is_crashing());

    let mut app = waiting();
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .metal_timer = 5.0;
    let place = at(&mut app) + Vec2::new(0.0, 28.0);
    place_hero(&mut app, place);
    drain::<Sfx>(&mut app);
    wait(&mut app, 1.0 / 60.0);
    assert!(drain::<Sfx>(&mut app).contains(&Sfx::RotorCut));
    wait(&mut app, 1.0 / 60.0);
    assert!(heli(&mut app).is_crashing());
    assert!(!is_dead(&mut app));
}

/// `IsOverFinish`: a circle of 4 px at his feet and the collider of the ladder, which
/// hangs 3 px on the right.
#[test]
fn he_takes_the_ladder_where_he_touches_it() {
    let cases = [
        (Vec2::new(3.0, -52.0), true),
        (Vec2::new(3.0, -57.0), false),
        (Vec2::new(3.0, 15.0), true),
        (Vec2::new(3.0, 19.0), false),
        (Vec2::new(9.0, -20.0), true),
        (Vec2::new(11.0, -20.0), false),
        (Vec2::new(-3.0, -20.0), true),
        (Vec2::new(-5.0, -20.0), false),
    ];
    for (from, boards) in cases {
        let mut app = waiting();
        boarded(&mut app, from);
        let is_there = end(&mut app).phase == ExtractionPhase::Leaving;
        assert_eq!(is_there, boards, "{from}");
        assert_eq!(end(&mut app).is_over(), boards);
    }
    // A dead one does not.
    let mut app = waiting();
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().dead = true;
    boarded(&mut app, Vec2::new(3.0, -20.0));
    assert_eq!(end(&mut app).phase, ExtractionPhase::Called);
    // Nobody takes it while it falls.
    let mut app = waiting();
    heli(&mut app).health = 0;
    wait(&mut app, 0.05);
    boarded(&mut app, Vec2::new(3.0, -20.0));
    assert_eq!(end(&mut app).phase, ExtractionPhase::Called);
}

/// `AttachToHelicopter`: 5 px from the middle, as high as he has jumped.
#[test]
fn he_hangs_where_he_has_grabbed_it() {
    for (from, side) in [(8.0, 1.0), (-2.0, -1.0)] {
        let mut app = waiting();
        boarded(&mut app, Vec2::new(from, -20.0));
        let place = at(&mut app);
        let hangs = feet(&mut app) - place;
        assert!((hangs.x - side * 5.0).abs() <= 0.6, "{hangs}");
        assert!((hangs.y + 20.0).abs() <= 1.0, "{hangs}");
        let world = app.world_mut();
        let mut heroes = world.query::<(&Player, &Transform, &Sprite, &PlayerLife)>();
        let (player, tf, sprite, life) = heroes.single(world).unwrap();
        assert_eq!(player.facing, -side);
        assert_eq!(sprite.flip_x, side > 0.0);
        assert!(tf.translation.z > crate::extraction::Z_HELI);
        assert_eq!(life.invuln, f32::INFINITY);
        let mut guns = world.query_filtered::<&Visibility, With<GunVisual>>();
        assert_eq!(*guns.single(world).unwrap(), Visibility::Hidden);
        // He keeps his place on the way.
        wait(&mut app, 1.0);
        let hung = feet(&mut app) - at(&mut app);
        assert!(hung.distance(hangs) < 0.1, "{hung}");
    }
}

/// `Leave` and `FlyingStraight`.
#[test]
fn it_flies_away_to_the_right() {
    let mut app = waiting();
    boarded(&mut app, Vec2::new(8.0, -20.0));
    let from = at(&mut app);
    wait(&mut app, 1.0);
    let way = at(&mut app) - from;
    assert!((way.x - way.y).abs() < 10.0, "at 45 degrees: {way}");
    assert!((60.0..120.0).contains(&way.x), "it sets out slowly: {way}");
    wait(&mut app, 10.0);
    // It sways once in 2 pi seconds.
    let mut sway = (0.0_f32, 0.0_f32);
    for _ in 0..380 {
        wait(&mut app, 1.0 / 60.0);
        let vel = heli(&mut app).vel;
        assert!((vel.x - 350.0).abs() < 5.0, "{vel}");
        sway = (sway.0.min(vel.y), sway.1.max(vel.y));
    }
    let strength = 30.0 / 2.0_f32.sqrt();
    assert!((sway.0 + strength).abs() < 1.0, "{sway:?}");
    assert!((sway.1 - strength).abs() < 1.0, "{sway:?}");
}

#[test]
fn the_hero_falls_from_a_shot_one_and_has_won() {
    let mut app = waiting();
    boarded(&mut app, Vec2::new(8.0, -20.0));
    wait(&mut app, 0.5);
    let hung = feet(&mut app);
    heli(&mut app).health = 0;
    wait(&mut app, 0.5);
    let (falls, body) = (feet(&mut app), at(&mut app));
    assert!(falls.y < hung.y - 40.0, "{falls}");
    assert!(body.y - falls.y > 30.0, "faster than the helicopter");
    assert!(!end(&mut app).is_boarded() && end(&mut app).is_over());
    let world = app.world_mut();
    let mut heroes = world.query::<(&Transform, &PlayerLife)>();
    let (tf, life) = heroes.single(world).unwrap();
    assert_eq!(tf.translation.z, Z_PLAYER);
    assert_eq!(life.invuln, f32::INFINITY);
    wait(&mut app, 4.0);
    assert!(end(&mut app).overlay_spawned, "the victory comes as usual");
    // The next one does not take him.
    wait(&mut app, 7.0);
    boarded(&mut app, Vec2::new(8.0, -20.0));
    wait(&mut app, 0.5);
    assert!(!end(&mut app).is_boarded());
}

/// `StartTurningAnim` and `SetLadderTransistion`.
#[test]
fn it_turns_to_where_it_flies() {
    let mut app = waiting();
    let part = |app: &mut App, y: f32| {
        let world = app.world_mut();
        let mut parts = world.query::<(&Transform, &Visibility, &ChildOf)>();
        let part = parts.iter(world).find(|(tf, ..)| tf.translation.y == y);
        let (tf, shown, _) = part.unwrap();
        let is_before = tf.translation.z > 0.0;
        (tf.translation.x, is_before, *shown == Visibility::Inherited)
    };
    let ladder = |app: &mut App| part(app, -1.0).0;
    assert_eq!(ladder(&mut app), 3.0);
    let frame = |app: &mut App| {
        let world = app.world_mut();
        let mut parts = world.query_filtered::<(&Sprite, &Transform), With<ChildOf>>();
        let body = parts.iter(world).find(|(_, tf)| tf.translation.y == 34.0);
        body.unwrap().0.rect.unwrap().min.x / 96.0
    };
    let blade = |app: &mut App| part(app, 29.76);
    assert_eq!(frame(&mut app), 0.0);
    assert_eq!(blade(&mut app), (-34.0, true, true));
    let fly = |app: &mut App, speed: f32, ticks: usize| {
        for _ in 0..ticks {
            heli(app).vel.x = speed;
            wait(app, 1.0 / 60.0);
        }
    };
    fly(&mut app, -59.0, 6);
    assert_eq!(frame(&mut app), 0.0);
    fly(&mut app, -61.0, 6);
    assert_eq!((frame(&mut app), ladder(&mut app)), (2.0, 0.0));
    assert!(!blade(&mut app).2, "hidden while it turns");
    fly(&mut app, -61.0, 30);
    assert_eq!((frame(&mut app), ladder(&mut app)), (4.0, -6.0));
    assert_eq!(blade(&mut app), (34.0, false, true));
    fly(&mut app, 59.0, 6);
    assert_eq!(frame(&mut app), 4.0);
    fly(&mut app, 61.0, 11);
    assert_eq!((frame(&mut app), ladder(&mut app)), (7.0, -10.0));
    fly(&mut app, 61.0, 30);
    assert_eq!((frame(&mut app), ladder(&mut app)), (0.0, 6.0));
    // A falling one never stops.
    heli(&mut app).health = 0;
    wait(&mut app, 0.7);
    assert_eq!(frame(&mut app), 10.0);
    assert!(!blade(&mut app).2 && !part(&mut app, -1.0).2);
    wait(&mut app, 0.2);
    assert_eq!(frame(&mut app), 1.0);
}

#[test]
fn a_rotor_that_has_cut_stays_red() {
    let mut app = waiting();
    let images = &mut Assets::<Image>::default();
    let red = images.add(Image::default());
    app.world_mut()
        .resource_mut::<ExtractionSprites>()
        .rotor_bloody = red.clone();
    let reds = |app: &mut App| {
        let world = app.world_mut();
        let mut parts = world.query::<&Sprite>();
        parts.iter(world).filter(|s| s.image == red).count()
    };
    wait(&mut app, 0.1);
    assert_eq!(reds(&mut app), 0);
    let place = at(&mut app) + Vec2::new(0.0, 28.0);
    spawn_mook(&mut app, place, 1);
    wait(&mut app, 0.5);
    assert_eq!(reds(&mut app), 1);
}

/// `StartAudio` and `maxDistance`.
#[test]
fn one_hears_it_from_when_it_sets_out() {
    let engine = |app: &mut App, i: usize| {
        let (heli, _) = all(app)[i];
        app.world().get::<Engine>(heli).unwrap().clone()
    };
    let mut app = sky();
    call(&mut app);
    let first = engine(&mut app, 0);
    assert!(first.runs && first.volume == 0.6 && first.near == 150.0);
    assert!((first.far - 321.0).abs() < 1.0);
    wait(&mut app, 5.0);
    assert_eq!(engine(&mut app, 0).far, 500.0);
    heli(&mut app).health = 0;
    wait(&mut app, 0.1);
    assert!(engine(&mut app, 0).runs && !engine(&mut app, 1).runs);
    wait(&mut app, 4.1);
    assert!(engine(&mut app, 0).runs);
    wait(&mut app, 8.0);
    boarded(&mut app, Vec2::new(8.0, -20.0));
    wait(&mut app, 1.0);
    let volume = engine(&mut app, 0).volume;
    assert!((volume - 0.22).abs() < 0.02, "the victory drowns it");
}

/// `Map.StartLevelEndExplosions`: without an end.
#[test]
fn the_level_blows_up_behind_the_hero() {
    let mut app = waiting();
    let view = Transform::from_translation(Vec3::new(500.0, 100.0, 0.0));
    app.world_mut().spawn((ParallaxCamera, view));
    let blasts = |app: &mut App, seconds: usize| {
        let mut seen = vec![];
        for _ in 0..seconds * 60 {
            wait(app, 1.0 / 60.0);
            seen.extend(drain::<Explosion>(app));
        }
        seen
    };
    assert!(blasts(&mut app, 2).is_empty());
    boarded(&mut app, Vec2::new(8.0, -20.0));
    let seen = blasts(&mut app, 4);
    assert!((8..=20).contains(&seen.len()), "{}", seen.len());
    assert!(seen.iter().all(|boom| boom.units == HIDDEN_EXPLOSIVES));
    // It goes on when he has fallen down.
    heli(&mut app).health = 0;
    assert!(blasts(&mut app, 2).len() >= 4);
}

/// `GetGetFollowPosition`, `IsHelicopterVictory`, and `PanUpward`.
#[test]
fn the_camera_follows_him_beyond_the_level() {
    let mut app = waiting();
    app.add_systems(Update, follow_camera.after(update_extraction));
    let view = Transform::from_translation(PLACE.extend(0.0));
    let camera = app.world_mut().spawn((ParallaxCamera, view)).id();
    let seen = |app: &App| {
        let camera = app.world().get::<Transform>(camera).unwrap();
        camera.translation.truncate()
    };
    let from = at(&mut app).x + 8.0;
    boarded(&mut app, Vec2::new(8.0, -20.0));
    wait(&mut app, 0.45);
    assert!((seen(&app).x - from).abs() < 0.5, "it waits first");
    wait(&mut app, 0.55);
    let lag = seen(&app) - feet(&mut app);
    assert!(lag.x < 100.0, "{lag}");
    wait(&mut app, 8.0);
    let lag = seen(&app) - feet(&mut app);
    // 192 px before him, less the way of 350 px/s in the two delays.
    assert!(
        (lag.x - (192.0 - 350.0 / 15.0 - 35.0)).abs() < 15.0,
        "{lag}"
    );
    assert!((lag.y - 32.0).abs() < 8.0, "{lag}");
    assert!(seen(&app).x > 100.0 * TILE, "beyond the edge");

    heli(&mut app).health = 0;
    wait(&mut app, 0.1);
    assert_eq!(end(&mut app).view, Some(FlightView::Rises));
    let before = seen(&app);
    wait(&mut app, 1.0);
    let way = seen(&app) - before;
    assert!(way.distance(Vec2::new(0.0, 60.0)) < 0.1, "{way}");
}
