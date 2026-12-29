//! The end of a bomber (`MookSuicide`, `MookSuicideUndead`).

use super::climbers::{alien as enemy, idle, mook};
use super::undead_bomber::{crypt, hero_x};
use super::*;
use crate::doodads::{Mook, MookCorpse, MookExtra, MookKind, ThrownMook, update_falling_blocks};
use crate::player::KNIFE;
use crate::player::bros::spawn_strike;
use crate::terrain::FallingBlock;
use crate::vfx::VfxEvent;

const FLOOR: f32 = 8.0;
const BOMBERS: [MookKind; 2] = [MookKind::Suicide, MookKind::UndeadBomber];

type Act = fn(&mut App, Entity);

/// Someone who does nothing 100 px before the hero and `height` px over the floor.
fn meeting(kind: MookKind, height: f32) -> (App, Entity) {
    let mut app = crypt();
    let place = Vec2::new(hero_x(&mut app) + 100.0, FLOOR + height);
    let mook = enemy(&mut app, kind, place, false);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    (app, mook)
}

/// A blow against everyone.
fn strike(app: &mut App, tag: &'static str, damage: i32) {
    let (at, half) = (Vec2::new(160.0, 90.0), Vec2::new(160.0, 90.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(commands, tag, at, half, damage, 9, Vec2::ZERO);
}

fn body(app: &mut App) -> Option<(Entity, Vec2)> {
    let world = app.world_mut();
    let mut bodies = world.query::<(Entity, &MookCorpse, &Transform)>();
    let mut bodies = bodies.iter(world);
    bodies
        .next()
        .map(|(entity, body, tf)| (entity, body.feet(tf)))
}

fn falls_dead(app: &mut App) {
    let fell = (0..60).any(|_| {
        step_app(app, idle());
        body(app).is_some()
    });
    assert!(fell, "nobody has died");
}

/// How long the body lies, and whether its blast hurts the hero.
fn end(app: &mut App) -> (f32, bool) {
    let steps = (1..120).find(|_| {
        step_app(app, idle());
        body(app).is_none()
    });
    let kills = app.world().resource::<Messages<EnemyExplosion>>();
    let hurts = kills.iter_current_update_messages().count() > 0;
    (steps.expect("no end") as f32 / 60.0, hurts)
}

fn blasts(app: &App) -> Vec<Explosion> {
    let blasts = app.world().resource::<Messages<Explosion>>();
    blasts.iter_current_update_messages().copied().collect()
}

/// `MookSuicide.Damage` sets `deathCounter`, and `Update` ends with `MakeEffects`.
#[test]
fn a_dead_bomber_lies_for_a_while_and_then_kills() {
    let shot: Act = |app, _| {
        let def = bro_defs::ProjectileDef {
            damage: 3,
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
        let place = Transform::from_xyz(hero_x(app) + 90.0, FLOOR + 8.0, 0.0);
        app.world_mut().spawn((bullet, Sprite::default(), place));
    };
    let struck: Act = |app, _| strike(app, "", 5);
    // `Mook.RunMovement`: he crashes into a wall.
    let thrown: Act = |app, mook| {
        let col = ((hero_x(app) + 100.0) / TILE).round() as usize + 2;
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.cells.iter_mut().for_each(|row| row[col] = 1);
        let speed = Vec2::new(400.0, 50.0);
        let mut mook = app.world_mut().entity_mut(mook);
        mook.get_mut::<Mook>().unwrap().vel = speed;
        mook.insert(ThrownMook::new(speed));
    };
    let fallen: Act = |_, _| ();
    for (how, height, act) in [
        ("shot", 0.0, shot),
        ("struck", 0.0, struck),
        ("thrown", 0.0, thrown),
        ("fallen", 80.0, fallen),
    ] {
        let (mut app, mook) = meeting(MookKind::Suicide, height);
        act(&mut app, mook);
        falls_dead(&mut app);
        assert_eq!(blasts(&app).len(), 0, "{how}");
        let (time, hurts) = end(&mut app);
        assert!((0.65..=0.72).contains(&time), "{how}: {time}");
        assert!(hurts, "{how}");
        assert_eq!(blasts(&app).len(), 1, "{how}");
    }
}

/// `Damage` of a dead one: 0.7 s again, 0.4 s for `AlienMelter.Death`, or `Gib`.
#[test]
fn a_blow_lights_the_fuse_of_a_body_anew() {
    fn explode(app: &mut App, damage: i32) {
        let (_, feet) = body(app).unwrap();
        // It leaves the floor alone.
        app.world_mut().write_message(WreckBlast {
            pos: feet,
            damage,
            units: UnitBlast::new(20.0, 20.0, 0.0, 0.0),
            gives_grace: false,
        });
    }
    let nothing: Act = |_, _| ();
    let blow: Act = |app, _| strike(app, "", 3);
    // It does the dead no harm.
    let knife: Act = |app, _| {
        let (_, feet) = body(app).unwrap();
        let commands = &mut app.world_mut().commands();
        let (at, half) = (feet + Vec2::Y * 8.0, Vec2::splat(9.0));
        spawn_strike(commands, KNIFE, at, half, 50, 1, Vec2::ZERO);
    };
    let blast: Act = |app, _| explode(app, 5);
    let hard_blow: Act = |app, _| strike(app, "", 14);
    let hard_blast: Act = |app, _| explode(app, 14);
    for (kind, time) in [
        (MookKind::Suicide, 0.7),
        (MookKind::UndeadBomber, 0.7),
        (MookKind::AlienMelter, 0.4),
    ] {
        for (how, act, left, hurts) in [
            ("nothing", nothing, time - 0.3, true),
            ("blow", blow, time, true),
            ("knife", knife, time, true),
            ("blast", blast, time, true),
            ("hard blow", hard_blow, 0.0, false),
            ("hard blast", hard_blast, 0.0, false),
        ] {
            let what = format!("{how} on {kind:?}");
            let (mut app, mook) = meeting(kind, 0.0);
            app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = 3;
            strike(&mut app, "", 3);
            falls_dead(&mut app);
            run_for(&mut app, 0.3, idle());
            act(&mut app, mook);
            let (lay, kills) = end(&mut app);
            assert!((lay - left).abs() < 0.06, "{what}: {lay}");
            if kind.is_bomber() {
                assert_eq!(kills, hurts, "{what}");
            }
        }
    }
}

/// `Mook.FallDamage` of a dead one: faster than 350 px/s.
#[test]
fn a_hard_landing_lights_the_fuse_of_a_body_anew() {
    for kind in BOMBERS {
        for (height, time) in [(45.0, 0.7), (100.0, 0.43 + 0.7)] {
            let (mut app, _) = meeting(kind, height);
            strike(&mut app, "", 3);
            falls_dead(&mut app);
            let (lay, hurts) = end(&mut app);
            assert!((lay - time).abs() < 0.05, "{kind:?} from {height}: {lay}");
            assert!(hurts);
        }
    }
}

/// `MookSuicide.RunFallen`: `Gib` when `fallenTime` is down to 0.9 s.
#[test]
fn a_bomber_who_falls_on_his_face_goes_off() {
    let (mut app, bomber) = meeting(MookKind::Suicide, 0.0);
    let mut body = app.world_mut().entity_mut(bomber);
    body.get_mut::<Mook>().unwrap().vel = Vec2::new(60.0, 150.0);
    body.insert(ThrownMook::rolling());
    let mut lay = 0;
    let blast = loop {
        step_app(&mut app, idle());
        if let Some(blast) = blasts(&app).first() {
            break *blast;
        }
        lay += usize::from(mook(&app, bomber).grounded);
        assert!(lay < 60);
    };
    assert!((5..=7).contains(&lay), "{lay}");
    assert_eq!((blast.radius, blast.units), (40.0, BOMBER_BLAST));
    let kills = app.world().resource::<Messages<EnemyExplosion>>();
    assert_eq!(kills.len(), 0);
    assert!(app.world().get_entity(bomber).is_err());
}

/// `Gib(DamageType.Crush)`.
#[test]
fn a_crushed_bomber_goes_off_and_spares_the_hero() {
    for headless in [None, Some(9.0)] {
        let (mut app, bomber) = meeting(MookKind::Suicide, 0.0);
        app.add_systems(
            Update,
            update_falling_blocks.before(crate::undead_bomber::burn_fuses),
        );
        let mut extra = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
        extra.headless = headless;
        let place = Transform::from_xyz(hero_x(&mut app) + 100.0, FLOOR + 50.0, 0.0);
        let block = FallingBlock {
            vel_y: -60.0,
            raw: 18,
            variant: 0,
            home: (3, 3),
        };
        app.world_mut().spawn((block, Sprite::default(), place));
        let steps = (0..60).find(|_| {
            step_app(&mut app, idle());
            !blasts(&app).is_empty()
        });
        assert!(steps.is_some(), "{headless:?}");
        let kills = app.world().resource::<Messages<EnemyExplosion>>();
        assert_eq!(kills.len(), 0);
        let gibs = app.world().resource::<Messages<VfxEvent>>();
        let looks = gibs
            .iter_current_update_messages()
            .find_map(|event| match event {
                VfxEvent::Gibs { headless, .. } => Some(*headless),
                _ => None,
            });
        assert_eq!(looks, Some(headless.is_some()));
    }
}

/// `BrocheteMachete.ClearHitUnits`: `ReduceDeathTimer` after `Unimpale`.
#[test]
fn a_bomber_off_a_machete_goes_off_as_a_friend_of_the_hero() {
    for kind in BOMBERS {
        let mut app = bro_app(16);
        app.init_resource::<crate::doodads::DoodadSprites>();
        app.add_systems(
            Update,
            crate::undead_bomber::burn_fuses.after(update_bullets),
        );
        let hero = hero_x(&mut app);
        let bomber = enemy(&mut app, kind, Vec2::new(hero + 48.0, FLOOR), false);
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        let wall = (hero / TILE) as usize + 7;
        grid.cells.iter_mut().for_each(|row| row[wall] = 1);
        let throw = PlayerInput {
            fire_held: true,
            fire_just_pressed: true,
            ..idle()
        };
        step_app(&mut app, idle());
        run_for(&mut app, 0.07, throw);
        let steps = (0..90).find(|_| {
            step_app(&mut app, idle());
            app.world().get::<Mook>(bomber).is_none()
        });
        assert!(steps.is_some(), "{kind:?} is alive");
        let mut seen = blasts(&app);
        for _ in 0..2 {
            step_app(&mut app, idle());
            seen.extend(blasts(&app));
        }
        let units: Vec<_> = seen.iter().map(|blast| blast.units).collect();
        assert_eq!(units, [BOMBER_BLAST], "{kind:?}");
        let kills = app.world().resource::<Messages<EnemyExplosion>>();
        assert_eq!(kills.len(), 0, "{kind:?}");
    }
}

/// `SetFriendlyExplosion` by `Broden.UnimpaleAllImpaledUnits`.
#[test]
fn a_bomber_off_the_blade_of_broden_does_not_hurt_the_hero() {
    for kind in BOMBERS {
        for is_struck in [false, true] {
            let (mut app, _) = meeting(kind, 0.0);
            strike(&mut app, "broden_unimpale", 5);
            falls_dead(&mut app);
            if is_struck {
                // A blow passes by a fresh body.
                run_for(&mut app, 0.3, idle());
                strike(&mut app, "", 1);
            }
            let (time, hurts) = end(&mut app);
            assert!((0.65..=0.75).contains(&time), "{kind:?}: {time}");
            assert!(!hurts, "{kind:?}");
            assert_eq!(blasts(&app).last().unwrap().units, BOMBER_BLAST);
        }
    }
}
