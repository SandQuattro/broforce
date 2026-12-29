//! `Grenade.Death` of the hero's grenades: how it throws him and the enemies.

use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, feet, idle, mook, sounds};
use super::grenadier::{blow_up, is_dead, range};
use super::soldiers::extra;
use super::*;
use crate::doodads::{MookExtra, MookKind, ThrownMook};
use crate::player::bros::rambro::RambroFragGrenade;
use crate::player::specials::{ClusterChild, ClusterWaves};

/// The middle of the hero above his feet.
pub(super) const MIDDLE: Vec2 = Vec2::new(0.0, 9.5);

/// The grenades of the heroes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Rambro,
    /// The last wave of Broddock's special grenade.
    LastWave,
    /// A part of it.
    Shrapnel,
    Sticky,
    /// Broddock's `GrenadePrimaryFire`.
    Primary,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Rambro,
        Self::LastWave,
        Self::Shrapnel,
        Self::Sticky,
        Self::Primary,
    ];

    fn range(self) -> f32 {
        match self {
            Self::Rambro | Self::Sticky => 48.0,
            Self::LastWave => 35.0,
            Self::Shrapnel => 25.0,
            Self::Primary => 40.0,
        }
    }

    /// `yI` of `Map.ExplodeUnits`.
    fn lift(self) -> f32 {
        if self == Self::Primary { 300.0 } else { 400.0 }
    }

    /// Its fuse ends at `place`.
    fn blow_up(self, app: &mut App, place: Vec2) {
        let looks = (
            Sprite::default(),
            Transform::from_translation(place.extend(0.0)),
        );
        let bro = |id| *bro_defs::by_id(id).unwrap();
        let grenade = |def| Grenade {
            vel: Vec2::ZERO,
            life: 0.0,
            spin: 0.0,
            def,
            stuck: true,
        };
        let world = app.world_mut();
        match self {
            Self::Rambro => {
                let frag = RambroFragGrenade::default();
                world.spawn((grenade(bro(0).special), frag, looks))
            }
            Self::LastWave => {
                let waves = ClusterWaves {
                    left: 1,
                    delay: 0.2,
                    force_m: 1.0,
                    child: ClusterChild::Shrapnel,
                };
                world.spawn((grenade(bro(21).special), waves, looks))
            }
            Self::Shrapnel => {
                let part = bro_defs::SpecialDef {
                    class: "GrenadeSmall",
                    range: 25.0,
                    ..bro(21).special
                };
                world.spawn((grenade(part), looks))
            }
            Self::Sticky => world.spawn((grenade(bro(41).special), looks)),
            Self::Primary => {
                let shot = Bullet {
                    vel: Vec2::ZERO,
                    life: 0.0,
                    anim_time: 1.0,
                    def: bro(21).projectile,
                    pierce_left: 1,
                    hit_cooldown: 1.0,
                };
                world.spawn((shot, CookedGrenade, looks))
            }
        };
        step_app(app, idle());
    }
}

/// How fast the hero flies, and how hard a blast has pushed him.
pub(super) fn flight(app: &mut App) -> (Vec2, f32) {
    let world = app.world_mut();
    let vel = world.query::<&Player>().single(world).unwrap().vel;
    (vel, world.resource::<ActiveSpecialBuffs>().blast_x)
}

/// `knockSelf`: only within `killRange`, and at most 300 px/s up.
#[test]
fn his_grenade_throws_the_hero_up() {
    for kind in Kind::ALL {
        for (gap, flies) in [(-1.0, true), (1.0, false)] {
            let case = format!("{kind:?} {gap}");
            let mut app = range();
            let away = kind.range() + gap;
            place_hero(&mut app, at(25, 1));
            kind.blow_up(&mut app, at(25, 1) + MIDDLE - Vec2::X * away);
            assert!(!is_dead(&mut app), "{case}");
            // Half of 50 px/s for each of the two speeds, at 65 px and more away.
            let share = if flies { 25.0 * away / 65.0 } else { 0.0 };
            let (vel, push) = flight(&mut app);
            let is_up = (270.0..=300.0).contains(&vel.y);
            assert!(is_up == flies && vel.y <= 300.0, "{case}: {vel}");
            assert!((vel.x - share).abs() < 0.5, "{case}: {vel}");
            assert!((push - share).abs() < 1.5, "{case}: {push}");
            // Nothing else pushes him later.
            step_app(&mut app, idle());
            step_app(&mut app, idle());
            let (later, _) = flight(&mut app);
            assert!(
                later.y <= vel.y && later.x <= vel.x + 0.5,
                "{case}: {later}"
            );
        }
    }
}

/// `yI` is 400, and 300 for `GrenadePrimaryFire`.
#[test]
fn his_grenade_stops_a_deep_fall() {
    for kind in Kind::ALL {
        let mut app = range();
        let place = at(25, 8);
        place_hero(&mut app, place);
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, -250.0), false);
        kind.blow_up(&mut app, place + MIDDLE - Vec2::X * 10.0);
        let (vel, _) = flight(&mut app);
        // He falls faster for one frame.
        let speed = kind.lift() - 250.0;
        assert!(
            (speed - 30.0..=speed + 2.0).contains(&vel.y),
            "{kind:?} {vel}"
        );
    }
}

/// `Knock` keeps both of his speeds to the side within 200 px/s.
#[test]
fn his_grenades_push_him_at_most_200() {
    let mut app = range();
    let place = at(25, 8);
    place_hero(&mut app, place);
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    (hero.vel, hero.grounded) = (Vec2::new(250.0, 0.0), false);
    world.resource_mut::<ActiveSpecialBuffs>().blast_x = 250.0;
    Kind::Rambro.blow_up(&mut app, place + MIDDLE - Vec2::X * 30.0);
    let (vel, push) = flight(&mut app);
    assert_eq!((vel.x, push), (200.0, 200.0));
}

/// Unlike that of an enemy.
#[test]
fn his_grenade_has_the_sound_of_an_explosion() {
    for kind in Kind::ALL {
        let mut app = range();
        kind.blow_up(&mut app, at(28, 3));
        assert_eq!(sounds(&app, Sfx::Explosion), 1, "{kind:?}");
        assert_eq!(sounds(&app, Sfx::GrenadeBlast), 0, "{kind:?}");
    }
}

/// The hero in the air comes 41 px high.
#[test]
fn a_grenade_at_his_feet_is_a_jump() {
    let mut app = range();
    place_hero(&mut app, at(25, 1));
    step_app(&mut app, idle());
    let from = player_state(&mut app).0;
    Kind::Rambro.blow_up(&mut app, from + Vec2::Y * 4.0);
    let mut top = from.y;
    for _ in 0..40 {
        step_app(&mut app, idle());
        top = top.max(player_state(&mut app).0.y);
    }
    assert!((34.0..=44.0).contains(&(top - from.y)), "{}", top - from.y);
}

/// `ExplodeUnits(range * 1.3f, range, blastForce, 400f, playerNum)`: once for everybody.
#[test]
fn his_grenade_throws_the_enemies() {
    for kind in Kind::ALL {
        let range_of = kind.range();
        for (away, harm, flies) in [
            (range_of - 1.0, true, true),
            (range_of + 1.0, false, true),
            (range_of * 1.3 - 1.0, false, true),
            (range_of * 1.3 + 1.0, false, false),
        ] {
            let case = format!("{kind:?} {away}");
            let mut app = range();
            let make = MookKind::Skinless;
            let soldier = enemy(&mut app, make, at(28, 1), false);
            app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp = 60;
            step_app(&mut app, idle());
            let middle = feet(&app, soldier) + Vec2::Y * make.unit_size().y * 0.5;
            kind.blow_up(&mut app, middle - Vec2::X * away);
            let damage = if kind == Kind::Primary { 15 } else { 25 };
            let harm = if harm { damage } else { 0 };
            assert_eq!(60 - extra(&app, soldier).hp, harm, "{case}");
            let is_thrown = app.world().get::<ThrownMook>(soldier).is_some();
            assert_eq!(is_thrown, flies, "{case}");
            if harm == 0 && flies {
                let vel = mook(&app, soldier).vel;
                let speed = Vec2::new(50.0 * away / away.max(65.0), kind.lift());
                assert!((vel - speed).length() < 1.0, "{case}: {vel}");
            }
        }
    }
}

/// `throw_heroes_up` is all that moves him.
#[test]
fn a_grenade_of_an_enemy_throws_the_hero_once() {
    let mut app = range();
    place_hero(&mut app, at(25, 1));
    blow_up(&mut app, at(25, 1) + MIDDLE - Vec2::X * 45.0);
    let (vel, push) = flight(&mut app);
    let share = 25.0 * 45.0 / 65.0;
    assert!((vel.x - share).abs() < 0.5, "{vel}");
    assert!((push - share).abs() < 1.5, "{push}");
}
