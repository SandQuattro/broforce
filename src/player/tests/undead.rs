//! The undead of Hell (`UndeadTrooper`).

use super::hanging::{furnish, hall};
use super::*;
use crate::brotality::{Brotality, run_brotality};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookGun, MookKind, spawn_mook_entity,
    update_mook_corpses,
};
use crate::level::Doodad;
use crate::menu::MissionStats;
use crate::player::bros::spawn_strike;
use crate::undead::{Undead, animate_rising, lay_undead, raise_undead};

const HELL: u8 = 4;
/// Out of the reach of 96 px and half a hero.
const FAR: f32 = 180.0;

fn graveyard() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (raise_undead, animate_rising, crate::gore::burst_bodies)
            .chain()
            .after(update_mook_corpses),
    );
    app
}

/// A living undead `dx` px from the hero who does nothing for a minute.
fn undead(app: &mut App, dx: f32) {
    let feet = player_state(app).0 + Vec2::new(dx, 0.0);
    let world = app.world_mut();
    let sprites = DoodadSprites::default();
    let mook = spawn_mook_entity(
        &mut world.commands(),
        &sprites,
        feet,
        MookKind::Undead,
        false,
        false,
    );
    world.flush();
    world.get_mut::<Mook>(mook).unwrap().stun = 60.0;
}

/// A blow over the whole hall that throws nobody.
fn blow(app: &mut App, tag: &'static str, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 16.0), Vec2::new(160.0, 16.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, tag, at, half, damage, 9, Vec2::ZERO);
    step_app(app, PlayerInput::default());
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// The health and the cell of the only undead: a body, or one on his feet.
#[derive(Debug, PartialEq)]
enum State {
    Body(Option<i32>, (usize, usize)),
    Stands(i32, (usize, usize)),
    Gone,
}

fn state(app: &mut App) -> State {
    let cell = |sprite: &Sprite| {
        let corner = sprite.rect.unwrap().min / BODY_SIZE;
        (corner.x as usize, corner.y as usize)
    };
    let world = app.world_mut();
    let mut standing = world.query::<(&MookExtra, &Sprite)>();
    if let Ok((ex, sprite)) = standing.single(world) {
        return State::Stands(ex.hp, cell(sprite));
    }
    let mut bodies = world.query::<(&MookCorpse, Has<Undead>, &Sprite)>();
    match bodies.single(world) {
        Ok((body, rises, sprite)) => State::Body(rises.then_some(body.hp), cell(sprite)),
        Err(_) => State::Gone,
    }
}

fn stands(app: &mut App) -> bool {
    matches!(state(app), State::Stands(..))
}

/// `UndeadTrooper.Update`: 1 to 1.5 s with a hero within 96 px.
#[test]
fn a_dead_undead_stands_up_when_a_hero_is_near() {
    let mut app = graveyard();
    undead(&mut app, 60.0);
    blow(&mut app, "", 4);
    assert_eq!(state(&mut app), State::Body(Some(-1), (5, 0)));
    wait(&mut app, 0.9);
    assert!(!stands(&mut app));
    wait(&mut app, 0.9);
    let State::Stands(health, _) = state(&mut app) else {
        panic!("{:?}", state(&mut app));
    };
    assert_eq!(health, 2);
    // He can be killed again and again.
    blow(&mut app, "", 2);
    assert!(!stands(&mut app));
    wait(&mut app, 2.0);
    assert!(stands(&mut app));
}

/// `Mook.hasDied`.
#[test]
fn an_undead_counts_once() {
    for lies_dead in [false, true] {
        let mut app = graveyard();
        app.init_resource::<Brotality>();
        app.init_resource::<MissionStats>();
        app.add_systems(Update, run_brotality.after(animate_rising));
        if lies_dead {
            let feet = player_state(&mut app).0 + Vec2::new(60.0, 0.0);
            let world = app.world_mut();
            lay_undead(&mut world.commands(), &DoodadSprites::default(), feet);
        } else {
            undead(&mut app, 60.0);
            step_app(&mut app, PlayerInput::default());
            blow(&mut app, "", 4);
        }
        let kills = |app: &mut App| {
            wait(app, 0.1);
            app.world().resource::<MissionStats>().kills
        };
        assert_eq!(kills(&mut app), u32::from(!lies_dead));
        for _ in 0..2 {
            wait(&mut app, 2.0);
            assert!(stands(&mut app));
            blow(&mut app, "", 2);
            assert_eq!(kills(&mut app), 1, "dead from the start: {lies_dead}");
        }
    }
}

#[test]
fn an_undead_stays_dead_without_a_hero_and_does_not_vanish() {
    let mut app = graveyard();
    undead(&mut app, FAR);
    blow(&mut app, "", 3);
    wait(&mut app, 20.0);
    assert_eq!(state(&mut app), State::Body(Some(0), (5, 0)));
    let player = player_full(&mut app).1;
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<&mut Transform, With<Player>>();
    heroes.single_mut(world).unwrap().translation.x = player.x + 90.0;
    wait(&mut app, 2.0);
    assert!(stands(&mut app));
}

/// `ResetResurrectionDelay` in `Damage`.
#[test]
fn a_hit_on_the_body_starts_the_wait_again() {
    let mut app = graveyard();
    undead(&mut app, 60.0);
    blow(&mut app, "", 3);
    for health in 1..=8 {
        wait(&mut app, 0.8);
        blow(&mut app, "", 1);
        assert_eq!(state(&mut app), State::Body(Some(-health), (5, 0)));
    }
    wait(&mut app, 2.0);
    assert!(stands(&mut app));
}

/// `gibThreshold` of -10.
#[test]
fn enough_damage_bursts_the_body() {
    let mut app = graveyard();
    undead(&mut app, 60.0);
    blow(&mut app, "", 3);
    wait(&mut app, 0.3);
    blow(&mut app, "", 10);
    assert_eq!(state(&mut app), State::Body(Some(-10), (5, 0)));
    wait(&mut app, 0.3);
    blow(&mut app, "", 1);
    assert_eq!(state(&mut app), State::Gone);

    undead(&mut app, 60.0);
    blow(&mut app, "", 14);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(state(&mut app), State::Gone);
}

/// `isAssissinated`.
#[test]
fn a_silent_kill_is_final() {
    for tag in ["brofessional_stab", "broffy_knife"] {
        let mut app = graveyard();
        undead(&mut app, 60.0);
        blow(&mut app, tag, 4);
        wait(&mut app, 3.0);
        assert_eq!(state(&mut app), State::Body(None, (5, 0)), "{tag}");
    }
    // A silent hit on the body as well.
    let mut app = graveyard();
    undead(&mut app, 60.0);
    blow(&mut app, "", 3);
    wait(&mut app, 0.3);
    blow(&mut app, "brofessional_stab", 1);
    wait(&mut app, 3.0);
    assert!(matches!(state(&mut app), State::Body(None, _)));
}

fn shoot(app: &mut App, class: &'static str) -> Entity {
    let at = player_state(app).0 + Vec2::new(30.0, 6.0);
    let def = bro_defs::ProjectileDef {
        class,
        damage: 2,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 0.6,
        anim_time: 0.0,
        def,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation(at.extend(0.0));
    app.world_mut().spawn((bullet, Sprite::default(), tf)).id()
}

/// `Map.HitUnits` does not leave out the dead, and `Death` throws them with
/// 0.3 of the speed.
#[test]
fn a_body_stops_a_bullet_and_is_thrown() {
    for (class, left) in [("BulletRambro", Some(-2)), ("BulletBroHard", None)] {
        let mut app = graveyard();
        undead(&mut app, 60.0);
        blow(&mut app, "", 3);
        wait(&mut app, 0.3);
        let bullet = shoot(&mut app, class);
        let mut vel = Vec2::ZERO;
        for _ in 0..12 {
            step_app(&mut app, PlayerInput::default());
            let world = app.world_mut();
            let corpse = world.query::<&MookCorpse>().single(world).unwrap();
            vel = vel.max(corpse.vel);
        }
        assert!(app.world().get_entity(bullet).is_err(), "it is spent");
        assert_eq!(vel.x, 90.0, "{class}");
        assert!(matches!(state(&mut app), State::Body(h, _) if h == left));
    }
}

/// He blinks for 0.41 s, and then gets up in 23 frames of 0.0333 s.
#[test]
fn an_undead_blinks_and_gets_up() {
    let mut app = graveyard();
    undead(&mut app, 60.0);
    blow(&mut app, "", 3);
    wait(&mut app, 0.5);
    let mut blinks = vec![];
    while !stands(&mut app) {
        if let State::Body(_, cell) = state(&mut app) {
            blinks.push(cell);
        }
        step_app(&mut app, PlayerInput::default());
        assert!(blinks.len() < 100);
    }
    let flashes = blinks.iter().filter(|cell| **cell == (0, 9)).count();
    assert!((9..=15).contains(&flashes), "{flashes}");

    let mut cells = vec![];
    let mut frames = 0;
    while let State::Stands(_, cell @ (_, 9)) = state(&mut app) {
        let world = app.world_mut();
        let mut guns = world.query_filtered::<&Visibility, With<MookGun>>();
        assert_eq!(*guns.single(world).unwrap(), Visibility::Hidden);
        cells.push(cell.0);
        frames += 1;
        step_app(&mut app, PlayerInput::default());
        assert!(frames < 100);
    }
    cells.dedup();
    assert_eq!(cells, Vec::from_iter(0..=13));
    assert!((44..=50).contains(&frames), "24 frames, not {frames} ticks");
    let world = app.world_mut();
    let ex = world.query::<&MookExtra>().single(world).unwrap();
    assert!(ex.mind.is_alert(), "he sees the hero at once");
}

/// `Mook.FallDamage` takes 5.
#[test]
fn a_fall_kills_an_undead_and_leaves_the_body() {
    let mut app = graveyard();
    undead(&mut app, FAR);
    let world = app.world_mut();
    let mut mooks = world.query::<(&mut Mook, &mut MookExtra, &mut Transform)>();
    let (mut mook, mut ex, mut tf) = mooks.single_mut(world).unwrap();
    mook.grounded = false;
    ex.was_grounded = false;
    ex.fall_start_y = 90.0;
    tf.translation.y = 90.0 + SPRITE_OFFSET_Y;
    wait(&mut app, 2.0);
    assert_eq!(state(&mut app), State::Body(Some(-2), (5, 0)));
}

/// `HellEnemy` of the levels: 1 is alive, 2 is dead from the start.
#[test]
fn levels_have_living_and_dead_undead() {
    let place = |variation, x| {
        let mut app = graveyard();
        let (y, dtype) = (1, 74);
        let doodad = Doodad {
            x,
            y,
            dtype,
            variation,
        };
        furnish(&mut app, HELL, doodad);
        step_app(&mut app, PlayerInput::default());
        app
    };
    let mut app = place(1, 14);
    let State::Stands(3, _) = state(&mut app) else {
        panic!("{:?}", state(&mut app));
    };
    let mut app = place(2, 14);
    assert_eq!(state(&mut app), State::Body(Some(0), (5, 0)));
    wait(&mut app, 3.0);
    assert_eq!(state(&mut app), State::Body(Some(0), (5, 0)));
    let mut app = place(2, 7);
    wait(&mut app, 2.0);
    assert!(stands(&mut app));
}

/// Every sound since the last call.
fn heard(app: &mut App) -> Vec<Sfx> {
    app.world_mut()
        .resource_mut::<Messages<Sfx>>()
        .drain()
        .collect()
}

/// `SoundHolder` of the prefabs.
#[test]
fn the_undead_and_the_dogs_have_their_own_voices() {
    use Sfx::*;
    let kinds = [
        (MookKind::Undead, UndeadAlert, UndeadPanic, UndeadDeath),
        (MookKind::HellDog, HellDogAlert, HellDogPanic, HellDogDeath),
        (MookKind::Dog, DogAlert, DogPanic, DogDeath),
        (MookKind::MegaDog, DogAlert, DogPanic, DogDeath),
        (MookKind::Regular, MookAlert, MookPanic, MookDeath),
    ];
    for (kind, alert, panic, death) in kinds {
        let voices = |app: &mut App| {
            let mut all = heard(app);
            all.retain(|sfx| {
                let words = format!("{sfx:?}");
                ["Alert", "Panic", "Death"]
                    .iter()
                    .any(|word| words.ends_with(word))
            });
            all.dedup();
            all
        };
        let mut app = graveyard();
        app.add_systems(
            Update,
            crate::doodads::apply_panic_pulses.before(crate::doodads::update_mooks),
        );
        undead(&mut app, 60.0);
        let world = app.world_mut();
        let mut mooks = world.query::<(&mut Mook, &mut MookExtra)>();
        let (mut mook, mut ex) = mooks.single_mut(world).unwrap();
        mook.stun = 0.0;
        ex.kind = kind;
        let mut frames = 1;
        if crate::doodads::Nature::of(kind, false).is_some() {
            let mut soldiers = app.world_mut().query_filtered::<Entity, With<Mook>>();
            let soldier = soldiers.single(app.world()).unwrap();
            alert_soldier(&mut app, soldier);
            // He waits for 0.2 s.
            frames = 15;
        }
        let mut said = vec![];
        for _ in 0..frames {
            step_app(&mut app, PlayerInput::default());
            said.extend(voices(&mut app));
        }
        assert_eq!(said, [alert], "{kind:?}");

        let pos = player_state(&mut app).0;
        app.world_mut().write_message(PanicPulse {
            pos,
            reach: Vec2::splat(200.0),
            time: 1.0,
            forgets: true,
            flee: Flee::Away,
        });
        step_app(&mut app, PlayerInput::default());
        assert_eq!(voices(&mut app), [panic], "{kind:?}");

        blow(&mut app, "", 4);
        assert_eq!(voices(&mut app), [death], "{kind:?}");
    }
}
