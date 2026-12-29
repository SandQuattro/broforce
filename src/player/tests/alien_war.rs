//! `GameModeController.DoesPlayerNumDamage`: the aliens and the soldiers.

use super::barrels::wait_until;
use super::climbers::{alien, at, cave, feet, hunts, idle, mook};
use super::runners::last_place;
use super::*;
use crate::alien_ai::run_climbers;
use crate::alien_war::{DOG_JAWS, XENOMORPH_JAWS, muster, wage_war};
use crate::dogs::Growing;
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookCorpse, MookExtra, MookKind, run_blindness,
    update_brute_charges, update_enemy_bullets, update_mook_corpses, update_mooks,
};
use crate::enemies::{EnemyRocket, update_rockets};
use crate::face_hugger::{OnSoldier, hug_soldiers, leap_face_huggers};
use crate::vfx::AnimatedVfx;

const HUGGER: MookKind = MookKind::AlienFaceHugger;
const XENOMORPH: MookKind = MookKind::AlienXenomorph;
const MELTER: MookKind = MookKind::AlienMelter;
const BRUTE: MookKind = MookKind::AlienBrute;
const SOLDIER: MookKind = MookKind::Regular;
const DOG: MookKind = MookKind::Dog;

/// A long hall; the hero is behind a wall at its left end.
fn front() -> App {
    let (rock, air) = ("#".repeat(40), format!("#..#{}#", ".".repeat(35)));
    let mut rows = vec![rock.as_str()];
    rows.extend([air.as_str(); 5]);
    rows.push(&rock);
    let mut app = cave(&rows, at(1, 1));
    app.init_resource::<crate::alien_war::Sides>();
    app.add_message::<crate::player::EnemyExplosion>();
    app.add_systems(
        Update,
        (
            muster.before(update_mooks),
            wage_war.after(run_climbers).before(leap_face_huggers),
            hug_soldiers
                .after(leap_face_huggers)
                .after(update_mook_corpses),
            (update_brute_charges, update_enemy_bullets).chain(),
            update_rockets,
        ),
    );
    app
}

/// A soldier who only stands there.
fn dummy(app: &mut App, kind: MookKind, feet: Vec2) -> Entity {
    let soldier = alien(app, kind, feet, false);
    app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 60.0;
    soldier
}

fn face(app: &mut App, unit: Entity, side: f32) {
    app.world_mut().get_mut::<Mook>(unit).unwrap().facing = side;
}

fn is_alive(app: &App, unit: Entity) -> bool {
    app.world().get::<Mook>(unit).is_some_and(|mook| mook.alive)
}

fn extra(app: &App, unit: Entity) -> &MookExtra {
    app.world().get::<MookExtra>(unit).unwrap()
}

fn bodies(app: &mut App, kind: MookKind) -> Vec<Entity> {
    let world = app.world_mut();
    let mut bodies = world.query::<(Entity, &MookCorpse)>();
    let of_kind = bodies.iter(world).filter(|(_, body)| body.kind == kind);
    of_kind.map(|(entity, _)| entity).collect()
}

fn heard(app: &App, sfx: Sfx) -> usize {
    let sounds = app.world().resource::<Messages<Sfx>>();
    let new = sounds.iter_current_update_messages();
    new.filter(|&&sound| sound == sfx).count()
}

/// `XenomorphAI.LookForEnemy` and `AlienXenomorph.RunFiring`.
#[test]
fn a_xenomorph_hunts_and_bites_a_soldier() {
    let mut app = front();
    let xenomorph = alien(&mut app, XENOMORPH, at(10, 1), false);
    face(&mut app, xenomorph, 1.0);
    let soldier = dummy(&mut app, MookKind::BigGuy, at(22, 1));
    app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp = 15;
    wait_until(&mut app, "it sees him", |app| hunts(app, xenomorph));
    let mut health = vec![15];
    for _ in 0..240 {
        let ex = app.world().get::<MookExtra>(soldier);
        health.extend(ex.map(|ex| ex.hp));
        step_app(&mut app, idle());
    }
    health.dedup();
    assert_eq!(health, [15, 9, 3], "6 damage a bite");
    assert_eq!(bodies(&mut app, MookKind::BigGuy).len(), 1);
}

/// `penetrates: false`.
#[test]
fn a_bite_takes_one_victim() {
    let mut app = front();
    let xenomorph = alien(&mut app, XENOMORPH, at(10, 1), true);
    face(&mut app, xenomorph, 1.0);
    let both = [0.0, 1.0].map(|x| dummy(&mut app, SOLDIER, at(16, 1) + Vec2::X * x));
    let dead = |app: &App| both.iter().filter(|&&who| !is_alive(app, who)).count();
    wait_until(&mut app, "it bites", |app| dead(app) > 0);
    assert_eq!(dead(&app), 1);
    assert_eq!(heard(&app, XENOMORPH.voice(Sfx::Melee)), 1);
    wait_until(&mut app, "it bites on", |app| dead(app) > 1);
}

/// What the units lose, blow by blow.
fn losses(app: &mut App, units: &[Entity], seconds: usize) -> Vec<i32> {
    let health = |app: &App, unit| app.world().get::<MookExtra>(unit).map(|ex| ex.hp);
    let mut lost = vec![];
    for _ in 0..seconds * 60 {
        let before: Vec<_> = units.iter().map(|&unit| health(app, unit)).collect();
        step_app(app, idle());
        for (&unit, before) in units.iter().zip(before) {
            let blow = before.zip(health(app, unit)).map(|(old, new)| old - new);
            lost.extend(blow.filter(|&blow| blow != 0));
        }
    }
    lost
}

/// `MookDog.RunFiring` with `firingPlayerNum` 5: it hurts the soldiers, too.
#[test]
fn a_blind_dog_bites_the_soldiers_around_it() {
    for is_blind in [true, false] {
        let mut app = front();
        let dog = alien(&mut app, DOG, at(20, 1), false);
        let fed = [17, 19, 21, 23].map(|col| dummy(&mut app, MookKind::BigGuy, at(col, 1)));
        alert_soldier(&mut app, dog);
        if is_blind {
            app.world_mut().get_mut::<MookExtra>(dog).unwrap().blind = 9.0;
        }
        let lost = losses(&mut app, &fed, 6);
        assert_eq!(!lost.is_empty(), is_blind, "{lost:?}");
        assert!(lost.iter().all(|&damage| damage == 3), "{lost:?}");
        assert_eq!(extra(&app, dog).hp, DOG.health(), "it does not bite itself");
    }
}

/// `DoesPlayerNumDamage` of -1 and -2.
#[test]
fn a_dog_bites_an_alien() {
    let mut app = front();
    let dog = alien(&mut app, DOG, at(12, 1), false);
    face(&mut app, dog, 1.0);
    let brutes = [18, 22, 26].map(|col| dummy(&mut app, BRUTE, at(col, 1)));
    let bark = DOG.voice(Sfx::Melee);
    wait_until(&mut app, "it bites", |app| heard(app, bark) > 0);
    let lost = brutes.map(|brute| BRUTE.health() - extra(&app, brute).hp);
    assert_eq!(lost.iter().sum::<i32>(), 3, "{lost:?}");
}

/// `AlienXenomorph.RunFiring` with `firingPlayerNum` 5.
#[test]
fn a_blind_xenomorph_bites_the_other_aliens() {
    for (is_blind, brute_at) in [(true, 18), (true, 30), (false, 18)] {
        let mut app = front();
        let xenomorph = alien(&mut app, XENOMORPH, at(14, 1), true);
        face(&mut app, xenomorph, 1.0);
        let prey = dummy(&mut app, MookKind::BigGuy, at(18, 1));
        let brute = dummy(&mut app, BRUTE, at(brute_at, 1));
        if is_blind {
            app.world_mut()
                .get_mut::<MookExtra>(xenomorph)
                .unwrap()
                .blind = 9.0;
        }
        wait_until(&mut app, "it bites", |app| {
            heard(app, XENOMORPH.voice(Sfx::Melee)) > 0
        });
        let is_bitten = extra(&app, brute).hp == BRUTE.health() - 6;
        assert_eq!(is_bitten, is_blind && brute_at == 18);
        let is_hurt = extra(&app, prey).hp < MookKind::BigGuy.health();
        assert_eq!(is_hurt, !is_bitten, "one victim");
    }
}

#[test]
fn the_jaws_are_before_the_biter() {
    let size = SOLDIER.unit_size();
    for (jaws, middle, reach) in [(XENOMORPH_JAWS, 11.0, 3.0), (DOG_JAWS, 0.0, 6.0)] {
        for facing in [1.0, -1.0] {
            let holds = |x: f32| jaws.hold(Vec2::ZERO, facing, Vec2::X * x * facing, size);
            let most = reach + size.x;
            let ends = [middle - most, middle + most];
            assert!(
                holds(ends[0] + 0.1) && holds(ends[1] - 0.1),
                "{middle} {facing}"
            );
            assert!(
                !holds(ends[0] - 0.1) && !holds(ends[1] + 0.1),
                "{middle} {facing}"
            );
        }
    }
}

/// `CanFire` of a stunned one, and `damagedDisableAttackTime`.
#[test]
fn a_blow_ends_the_bites() {
    for (kind, stun, numb) in [(XENOMORPH, 9.0, 0.0), (DOG, 9.0, 0.0), (DOG, 0.0, 9.0)] {
        let mut app = front();
        let biter = alien(&mut app, kind, at(12, 1), false);
        face(&mut app, biter, 1.0);
        let foe = if kind == DOG { BRUTE } else { MookKind::BigGuy };
        let prey = [18, 22, 26].map(|col| dummy(&mut app, foe, at(col, 1)));
        let sound = kind.voice(Sfx::Melee);
        wait_until(&mut app, "it bites", |app| heard(app, sound) > 0);
        let world = app.world_mut();
        let mut mooks = world.query::<(&mut Mook, &mut MookExtra)>();
        let (mut mook, mut ex) = mooks.get_mut(world, biter).unwrap();
        (mook.stun, ex.numb_jaws) = (stun, numb);
        assert!(losses(&mut app, &prey, 2).is_empty(), "{kind:?} {stun}");
    }
}

/// Two dogs may bite in the same frame.
#[test]
fn nobody_dies_of_two_bites() {
    let mut app = front();
    let snap = |mut mooks: Query<&mut MookExtra>| {
        for mut ex in &mut mooks {
            ex.bites = ex.kind == DOG;
        }
    };
    app.add_systems(Update, snap.after(update_mooks).before(wage_war));
    for _ in 0..2 {
        dummy(&mut app, DOG, at(20, 1));
    }
    let melter = dummy(&mut app, MELTER, at(20, 1));
    app.world_mut().get_mut::<MookExtra>(melter).unwrap().hp = 1;
    wait_until(&mut app, "it dies", |app| !is_alive(app, melter));
    assert_eq!(heard(&app, DOG.voice(Sfx::Melee)), 1);
}

#[test]
fn aliens_do_not_fight_each_other() {
    for kind in [HUGGER, MELTER, BRUTE] {
        let mut app = front();
        let xenomorph = alien(&mut app, XENOMORPH, at(10, 1), false);
        face(&mut app, xenomorph, 1.0);
        let other = dummy(&mut app, kind, at(14, 1));
        run_for(&mut app, 0.5, idle());
        assert!(!hunts(&app, xenomorph), "{kind:?}");
        assert!(is_alive(&app, other));
    }
}

/// `Alien.Update` and `Map.PanicUnits`.
#[test]
fn an_alerted_alien_scares_the_soldiers_around_it() {
    for (alerted, away, runs) in [
        (true, Vec2::new(42.0, 0.0), true),
        (true, Vec2::new(-42.0, 0.0), true),
        (true, Vec2::new(46.0, 0.0), false),
        (true, Vec2::new(30.0, 32.0), true),
        (true, Vec2::new(30.0, 40.0), false),
        (false, Vec2::new(42.0, 0.0), false),
    ] {
        let mut app = front();
        let place = at(20, 1);
        let xenomorph = alien(&mut app, XENOMORPH, place, alerted);
        let soldier = alien(&mut app, SOLDIER, place + away, false);
        face(&mut app, xenomorph, -away.x.signum());
        face(&mut app, soldier, away.x.signum());
        step_app(&mut app, idle());
        step_app(&mut app, idle());
        let ex = extra(&app, soldier);
        assert_eq!(ex.panic > 0.0, runs, "{alerted} {away}");
        if runs {
            assert_eq!(ex.panic_dir, away.x.signum());
            assert!((1.9..=2.0).contains(&ex.panic), "{}", ex.panic);
        }
    }
}

/// `PanicUnits` takes the enemies of the alien.
#[test]
fn an_alerted_alien_does_not_scare_the_others() {
    let mut app = front();
    alien(&mut app, XENOMORPH, at(20, 1), true);
    let other = alien(&mut app, HUGGER, at(21, 1), false);
    run_for(&mut app, 0.3, idle());
    assert_eq!(extra(&app, other).panic, 0.0);
}

/// A burning, a blind, and a stunned one do not.
#[test]
fn an_alien_in_trouble_scares_nobody() {
    for trouble in 0..3 {
        let mut app = front();
        let xenomorph = alien(&mut app, XENOMORPH, at(20, 1), true);
        let soldier = dummy(&mut app, SOLDIER, at(22, 1));
        app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 0.0;
        let mut alien = app.world_mut().entity_mut(xenomorph);
        match trouble {
            0 => alien.get_mut::<MookExtra>().unwrap().burning = 1.0,
            1 => alien.get_mut::<MookExtra>().unwrap().panic = 1.0,
            _ => alien.get_mut::<Mook>().unwrap().stun = 1.0,
        }
        step_app(&mut app, idle());
        step_app(&mut app, idle());
        assert_eq!(extra(&app, soldier).panic, 0.0, "{trouble}");
    }
}

fn hugger_of(app: &mut App, soldier: Entity) -> Option<Entity> {
    let world = app.world_mut();
    let mut huggers = world.query::<(Entity, &OnSoldier)>();
    let of = huggers.iter(world).find(|(_, hug)| hug.host == soldier);
    of.map(|(hugger, _)| hugger)
}

/// A facehugger on the face of a soldier.
fn hugged(app: &mut App) -> (Entity, Entity) {
    let hugger = alien(app, HUGGER, at(14, 1), true);
    face(app, hugger, 1.0);
    let soldier = dummy(app, SOLDIER, at(18, 1));
    // Too long for the fright of 2 s, and not for the panic of 5 s.
    app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 4.0;
    wait_until(app, "it leaps", |app| hugger_of(app, soldier).is_some());
    app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 0.0;
    assert_eq!(hugger_of(app, soldier), Some(hugger));
    (hugger, soldier)
}

/// `Mook.Inseminate`, `TestVanDammeAnim.Update`, and `BurstChest`.
#[test]
fn a_facehugger_kills_a_soldier_and_a_xenomorph_comes_out() {
    let mut app = front();
    let (hugger, soldier) = hugged(&mut app);
    assert!(app.world().get::<Mook>(hugger).is_none());
    step_app(&mut app, idle());
    let ex = extra(&app, soldier);
    assert!((4.9..=5.0).contains(&ex.panic), "{}", ex.panic);
    let on_face = |app: &App, host: Entity| {
        let at = |unit| app.world().get::<Transform>(unit).unwrap().translation;
        assert!((at(hugger) - at(host)).truncate().length() < 3.0);
        assert!(at(hugger).z > at(host).z);
    };
    run_for(&mut app, 0.5, idle());
    on_face(&app, soldier);
    let frames = wait_until(&mut app, "he dies", |app| !is_alive(app, soldier));
    let time = 0.5 + (frames as f32 + 1.0) / 60.0;
    assert!((1.95..2.05).contains(&time), "{time}");
    let body = bodies(&mut app, SOLDIER)[0];
    run_for(&mut app, 0.1, idle());
    on_face(&app, body);
    // `DisConnectFaceHugger` 2.33 s after the start.
    let frames = wait_until(&mut app, "it falls off", |app| {
        !bodies(app, HUGGER).is_empty()
    });
    assert!((11..=15).contains(&frames), "{frames}");
    assert!(app.world().get_entity(hugger).is_err());
    let cell = |app: &App| {
        let sprite = app.world().get::<Sprite>(body).unwrap();
        sprite.rect.unwrap().min / 32.0
    };
    let swells = wait_until(&mut app, "he swells", |app| cell(app).y == 7.0);
    assert!((40..=46).contains(&swells), "{swells}");
    assert_eq!(cell(&app).x, 12.0);
    run_for(&mut app, 0.4, idle());
    assert_eq!(cell(&app).x, 19.0);
    let place = app.world().get::<Transform>(body).unwrap().translation;
    wait_until(&mut app, "he bursts", |app| {
        heard(app, Sfx::ChestBurst) == 1
    });
    step_app(&mut app, idle());
    assert!(bodies(&mut app, SOLDIER).is_empty());
    let world = app.world_mut();
    let mut young = world.query_filtered::<(&MookExtra, &Transform), With<Growing>>();
    let (ex, tf) = young.single(world).unwrap();
    assert_eq!(ex.kind, XENOMORPH);
    assert!((tf.translation - place).x.abs() < 4.0);
}

/// `TestVanDammeAnim.Damage`: the hugger takes every blow for him.
#[test]
fn a_blow_kills_the_hugger_and_saves_the_soldier() {
    let mut app = front();
    let (hugger, soldier) = hugged(&mut app);
    run_for(&mut app, 0.5, idle());
    app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp -= 25;
    step_app(&mut app, idle());
    step_app(&mut app, idle());
    assert!(app.world().get_entity(hugger).is_err());
    assert_eq!(bodies(&mut app, HUGGER).len(), 1);
    run_for(&mut app, 4.0, idle());
    assert!(is_alive(&app, soldier));
    assert_eq!(extra(&app, soldier).hp, SOLDIER.health());
}

/// `CanInseminate`.
#[test]
fn two_huggers_do_not_share_a_face() {
    let mut app = front();
    let both = [11, 13].map(|col| alien(&mut app, HUGGER, at(col, 1), true));
    for hugger in both {
        face(&mut app, hugger, 1.0);
    }
    dummy(&mut app, SOLDIER, at(17, 1));
    let on = |app: &App| {
        let is_on = |&&who: &&Entity| app.world().get::<OnSoldier>(who).is_some();
        both.iter().filter(is_on).count()
    };
    wait_until(&mut app, "one leaps", |app| on(app) == 1);
    run_for(&mut app, 1.8, idle());
    assert_eq!(on(&app), 1);
}

/// `RunBlindStars` with `HasFaceHugger`.
#[test]
fn no_stars_rise_through_a_facehugger() {
    for is_hugged in [false, true] {
        let mut app = front();
        app.init_resource::<DoodadSprites>();
        app.add_systems(Update, run_blindness.before(update_mooks));
        let soldier = dummy(&mut app, SOLDIER, at(17, 1));
        if is_hugged {
            let hugger = alien(&mut app, HUGGER, at(13, 1), true);
            face(&mut app, hugger, 1.0);
            wait_until(&mut app, "it leaps", |app| {
                app.world().get::<OnSoldier>(hugger).is_some()
            });
        }
        app.world_mut().get_mut::<MookExtra>(soldier).unwrap().blind = 9.0;
        run_for(&mut app, 0.3, idle());
        let world = app.world_mut();
        let mut stars = world.query_filtered::<&ChildOf, With<AnimatedVfx>>();
        let is_dizzy = stars.iter(world).any(|star| star.parent() == soldier);
        assert_eq!(is_dizzy, !is_hugged);
    }
}

/// `MookTrooperAI` and `BulletMook`.
#[test]
fn soldiers_shoot_aliens_and_not_each_other() {
    let mut app = front();
    let shooter = alien(&mut app, SOLDIER, at(20, 1), false);
    face(&mut app, shooter, -1.0);
    let comrade = dummy(&mut app, SOLDIER, at(18, 1));
    let target = dummy(&mut app, XENOMORPH, at(14, 1));
    let health = XENOMORPH.health();
    wait_until(&mut app, "he hits it", |app| extra(app, target).hp < health);
    assert_eq!(extra(&app, target).hp, health - 1);
    assert_eq!(mook(&app, shooter).facing, -1.0);
    assert!(is_alive(&app, comrade));
    let bullets = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&EnemyBullet>().iter(world).count()
    };
    assert_eq!(bullets(&mut app), 0, "it stops there");
    app.world_mut().get_mut::<MookExtra>(target).unwrap().hp = 1;
    wait_until(&mut app, "he kills it", |app| !is_alive(app, target));
    assert_eq!(bodies(&mut app, XENOMORPH).len(), 1);
}

/// `SuicideAI.GetInput`: `Map.IsEnemyUnitNearby`.
#[test]
fn a_bomber_blows_himself_up_beside_an_alien() {
    let mut app = front();
    let bomber = alien(&mut app, MookKind::Suicide, at(24, 1), false);
    face(&mut app, bomber, -1.0);
    let target = dummy(&mut app, XENOMORPH, at(10, 1));
    let x = feet(&app, target).x;
    let gap = last_place(&mut app, bomber).x - x;
    assert!((15.0..40.0).contains(&gap), "{gap}");
}

/// `AlienMelterAI`: `suicideTimer`.
#[test]
fn a_melter_near_a_soldier_bursts_soon() {
    for (away, fuse) in [(50.0, 0.55), (-50.0, 0.55), (60.0, 3.0)] {
        let mut app = front();
        let melter = alien(&mut app, MELTER, at(20, 1), false);
        face(&mut app, melter, 1.0);
        let mut ex = app.world_mut().get_mut::<MookExtra>(melter).unwrap();
        (ex.suicide_armed, ex.suicide_timer) = (true, 3.0);
        dummy(&mut app, SOLDIER, at(20, 1) + Vec2::X * away);
        step_app(&mut app, idle());
        let left = extra(&app, melter).suicide_timer;
        assert!((fuse - 0.05..=fuse).contains(&left), "{away}: {left}");
    }
}

/// `AlienBruteAI` and `AlienBrute.RunFiring`.
#[test]
fn a_brute_charges_at_a_soldier() {
    let mut app = front();
    let brute = alien(&mut app, BRUTE, at(12, 1), false);
    face(&mut app, brute, 1.0);
    let soldier = dummy(&mut app, SOLDIER, at(22, 1));
    let other = dummy(&mut app, HUGGER, at(19, 1));
    wait_until(&mut app, "he hits him", |app| !is_alive(app, soldier));
    assert!(is_alive(&app, other), "he spares his own");
    assert!(feet(&app, brute).x > at(19, 1).x);
}

/// `AlienBrute.HeadCollision`.
#[test]
fn a_steel_wall_dazes_a_brute() {
    let mut app = front();
    for row in 1..4 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][18] = 13;
    }
    let brute = alien(&mut app, BRUTE, at(12, 1), false);
    face(&mut app, brute, 1.0);
    dummy(&mut app, SOLDIER, at(17, 1));
    wait_until(&mut app, "he hits the wall", |app| {
        extra(app, brute).dazed > 0.0
    });
    let mook = app.world().get::<Mook>(brute).unwrap();
    assert!(mook.stun > 1.1 && mook.vel.x < 0.0);
    assert_eq!(extra(&app, brute).dazed, 1.2);
}

/// `Map.HitUnits` of `Rocket Mook Bazooka`.
#[test]
fn a_rocket_goes_off_at_an_alien() {
    for (kind, stops) in [(XENOMORPH, true), (SOLDIER, false)] {
        let mut app = front();
        dummy(&mut app, kind, at(20, 1));
        let start = at(14, 1) + Vec2::Y * 8.0;
        app.world_mut().spawn((
            EnemyRocket::new(Vec2::new(150.0, 0.0), 3.0),
            Transform::from_translation(start.extend(0.0)),
            Sprite::default(),
        ));
        let blast = |app: &mut App| {
            let blasts = app.world().resource::<Messages<Explosion>>();
            blasts
                .iter_current_update_messages()
                .next()
                .map(|b| b.pos.x)
        };
        wait_until(&mut app, "it goes off", |app| blast(app).is_some());
        let x = blast(&mut app).unwrap() - at(20, 1).x;
        assert_eq!(x < 0.0, stops, "{kind:?} {x}");
    }
}
