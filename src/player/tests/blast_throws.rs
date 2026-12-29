//! `Map.ExplodeUnits` and a hero whom it does not hurt: `Unit.Knock`.

use super::acrobatics::run;
use super::barrels::count;
use super::beefy_satan::place_hero;
use super::climbers::{alien as enemy, at, cell, feet, idle, mook, sounds};
use super::grenadier::{is_dead, range};
use super::own_grenades::{MIDDLE, flight};
use super::soldiers::extra;
use super::*;
use crate::doodads::{
    Mook, MookExtra, MookKind, PropaneRocket, ThrownMook, apply_flash_stun, burn_units,
    update_enemy_bullets, update_propane_rockets, update_thrown_mooks,
};
use crate::enemies::{EnemyBomb, EnemyRocket, update_rockets, update_vehicles_and_bosses};
use crate::land_mine::{LandMine, update_land_mines};
use crate::level::{LevelData, TriggerActionDef, TriggerDef, TriggerKind};
use crate::player::bros::bronnar_jensen::StickyPrimaryGrenade;
use crate::player::bros::demolition_bro::DemolitionBomb;
use crate::player::bros::macbrover::{SachelPackSticky, SpawnStick, TurkeyLure};
use crate::player::bros::spawn_strike;
use crate::player::bros::tank_bro::BazookaBlast;
use crate::player::bros::tank_bro_tank::{TANK_OFFSET_Y, TankBroTank};
use crate::triggers::{TriggerRuntime, update_triggers};
use crate::vehicles::Roofs;

pub(super) type Blow = Box<dyn Fn(&mut App, Vec2)>;

/// What goes off, and what the original does to the units then.
struct Case {
    name: &'static str,
    blow: Blow,
    /// Nearer than that the hero dies.
    kills: f32,
    /// Nearer than that the hero is thrown.
    reach: f32,
    /// Nearer than that the enemies are thrown.
    range: f32,
    /// Nearer than that the enemies are hurt.
    kill_range: f32,
    force: f32,
    /// `yI`.
    lift: f32,
    /// How far the middle for the units is above the blast.
    rise: f32,
}

/// `range`, `killRange`, `force`, and `yI` of `Map.ExplodeUnits`.
fn case(name: &'static str, units: (f32, f32, f32, f32), blow: Blow) -> Case {
    let (range, kill_range, force, lift) = units;
    Case {
        name,
        blow,
        kills: 0.0,
        reach: range,
        range,
        kill_range,
        force,
        lift,
        rise: 0.0,
    }
}

impl Case {
    /// The hero is its `damageSender`: only `killRange` throws him.
    fn own(mut self) -> Self {
        self.reach = self.kill_range;
        self
    }

    fn killing(mut self, kills: f32) -> Self {
        self.kills = kills;
        self
    }

    fn above(mut self, rise: f32) -> Self {
        self.rise = rise;
        self
    }
}

pub(super) fn put(app: &mut App, what: impl Bundle, place: Vec2) -> Entity {
    let looks = (
        Sprite::default(),
        Transform::from_translation(place.extend(Z_BULLET)),
    );
    app.world_mut().spawn((what, looks)).id()
}

pub(super) fn shot_of(class: &'static str, range: f32, age: f32) -> Bullet {
    Bullet {
        vel: Vec2::ZERO,
        life: 0.0,
        anim_time: age,
        def: bro_defs::ProjectileDef {
            class,
            explode_range: range,
            gravity: 0.0,
            ..bro_defs::BROS[1].projectile
        },
        pierce_left: 1,
        hit_cooldown: 1.0,
    }
}

/// The end of a shot `age` seconds after it was fired.
pub(super) fn shot(class: &'static str, range: f32, age: f32) -> Blow {
    Box::new(move |app, place| {
        put(app, shot_of(class, range, age), place);
    })
}

pub(super) fn satchel(class: &'static str, range: f32) -> Blow {
    Box::new(move |app, place| {
        let pack = SachelPackSticky::free(SpawnStick::default());
        put(app, (shot_of(class, range, 1.0), pack), place);
    })
}

pub(super) fn barrel(variant: usize) -> Blow {
    Box::new(move |app, place| {
        put(app, BarrelExplosion { variant }, place);
    })
}

/// A missile of an enemy that ends in the air.
pub(super) fn missile(health: i32, is_shell: bool) -> Blow {
    Box::new(move |app, place| {
        let mut rocket = EnemyRocket::new(Vec2::ZERO, 0.0);
        (rocket.health, rocket.is_shell) = (health, is_shell);
        put(app, rocket, place);
    })
}

/// Of the Terrorcopter.
fn enemy_bomb(app: &mut App, place: Vec2) {
    let bomb = EnemyBomb {
        vel: Vec2::ZERO,
        life: 0.0,
    };
    put(app, bomb, place);
}

pub(super) fn sticky_grenade(app: &mut App, place: Vec2) {
    let pack = SachelPackSticky::free(SpawnStick::default());
    let sticky = StickyPrimaryGrenade {
        rot_vel_deg: 0.0,
        angle_deg: 0.0,
        anim_delay: 0.0,
        anim_frame: 0,
    };
    let shot = shot_of("GrenadeStickyPrimary", 40.0, 1.0);
    put(app, (shot, pack, sticky), place);
}

pub(super) fn bomb(app: &mut App, place: Vec2) {
    let shot = shot_of("DemolitionBroBomb", 16.0, 1.0);
    put(app, (shot, DemolitionBomb), place);
}

pub(super) fn turkey(app: &mut App, place: Vec2) {
    let grenade = Grenade {
        vel: Vec2::ZERO,
        life: 0.0,
        spin: 0.0,
        def: bro_defs::by_id(5).unwrap().special,
        stuck: false,
    };
    let lure = TurkeyLure {
        stuck_left: false,
        stuck_right: false,
        stuck_up: false,
        height_off_ground: 6.0,
        anim_time: 0.0,
    };
    put(app, (grenade, lure), place);
}

/// The middle of the car is 6 px above its wheels.
pub(super) fn toy_car(app: &mut App, place: Vec2) {
    let car = RemoteControlCar {
        vel: Vec2::ZERO,
        dir: 1.0,
        life: 0.0,
        anim_time: 0.0,
        noise_delay: 9.0,
        grounded: false,
        jump_hold: 0.0,
        was_jump: false,
        damage: 50,
        range: 50.0,
    };
    let car = put(app, car, place + Vec2::Y * (SPRITE_OFFSET_Y - 6.0));
    let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
    buffs.bronnar_jensen.car = Some(car);
}

/// It blows up 8 px before its middle.
pub(super) fn flying_tank(app: &mut App, place: Vec2) {
    let tank = PropaneRocket {
        speed: 0.0,
        timer: 0.0,
        smoke_tick: 9.0,
    };
    put(app, (tank, Roofs::default()), place - Vec2::Y * 8.0);
}

fn bazooka(app: &mut App, place: Vec2) {
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(33).unwrap()));
    let blast = BazookaBlast {
        size: 48.0,
        tick: -1.0,
        hit: vec![],
    };
    put(app, blast, place);
}

/// It has beeped for long enough, and its block is whole.
fn mine(app: &mut App, place: Vec2) {
    let mine = LandMine {
        cell: (0, 0),
        fuse: Some(0.0),
    };
    put(app, mine, place);
}

const TANK: UnitBlast = UnitBlast::new(48.0, 32.0, 200.0, 120.0);

fn wreck(app: &mut App, place: Vec2) {
    app.world_mut().write_message(WreckBlast {
        pos: place,
        damage: 12,
        units: TANK,
        gives_grace: false,
    });
}

/// One who burns to death.
pub(super) fn bomber(app: &mut App, place: Vec2) {
    let bomber = enemy(app, MookKind::Suicide, place, false);
    let mut ex = app.world_mut().get_mut::<MookExtra>(bomber).unwrap();
    (ex.burning, ex.burn_damage) = (0.001, 4);
}

fn undead_bomber(is_gibbed: bool) -> Blow {
    Box::new(move |app, place| {
        let kind = MookKind::UndeadBomber;
        crate::undead_bomber::blow_up(&mut app.world_mut().commands(), kind, place, is_gibbed);
    })
}

fn soul(is_torn: bool) -> Blow {
    Box::new(move |app, place| {
        crate::lost_soul::go_off(&mut app.world_mut().commands(), place, is_torn);
    })
}

/// `ExplodeUnits` of every blast near which a hero can stay alive.
fn cases() -> Vec<Case> {
    vec![
        // `dontForgetFiredBy`: only within `killRange`, however long it flies.
        case(
            "rocket",
            (48.0, 32.0, 400.0, 300.0),
            shot("Rocket", 32.0, 0.6),
        )
        .own(),
        case(
            "drunk rocket",
            (42.0, 28.0, 400.0, 300.0),
            shot("DrunkRocket", 28.0, 1.0),
        )
        .own(),
        // The `Update` of these two leaves out that of `Rocket`: they never forget him.
        case(
            "Dredd's rocket",
            (66.0, 44.0, 500.0, 300.0),
            shot("RemoteRocket", 44.0, 1.0),
        )
        .own(),
        case(
            "airstrike",
            (42.0, 28.0, 400.0, 300.0),
            shot("RocketBombardment", 28.0, 1.0),
        )
        .own(),
        // `forgetFiredByCounter`: half a second later it does not know him any more.
        case(
            "Cherry's rocket",
            (72.0, 48.0, 800.0, 300.0),
            shot("Rocket", 48.0, 0.45),
        )
        .own(),
        case(
            "Cherry's old rocket",
            (72.0, 48.0, 800.0, 300.0),
            shot("Rocket", 48.0, 0.5),
        ),
        // The tank has fired them, and not he.
        case(
            "cannon",
            (84.0, 56.0, 320.0, 220.0),
            shot("RocketMassive", 56.0, 0.1),
        ),
        case(
            "shell",
            (36.0, 36.0, 350.0, 300.0),
            shot("HeavyShell", 36.0, 0.1),
        ),
        // So have the enemies whose shots he has returned.
        case(
            "returned missile",
            (45.0, 30.0, 400.0, 300.0),
            shot("RocketSeeking", 30.0, 0.1),
        ),
        case(
            "returned shell",
            (90.0, 48.0, 20.0, 400.0),
            shot("RocketBombardment", 60.0, 0.1),
        ),
        case(
            "returned fire",
            (32.0, 32.0, 120.0, 300.0),
            shot("FireBall", 32.0, 0.1),
        ),
        // `killRange` of 0.7 of the range.
        case(
            "noisy cricket",
            (28.0, 19.6, 800.0, 300.0),
            shot("NoisyCricket", 28.0, 0.1),
        )
        .own(),
        case(
            "satchel",
            (28.0, 19.6, 800.0, 300.0),
            satchel("SachelPack", 28.0),
        )
        .own(),
        case(
            "small satchel",
            (20.0, 14.0, 320.0, 300.0),
            satchel("SachelPackSmall", 20.0),
        )
        .own(),
        case(
            "sticky grenade",
            (40.0, 28.0, 2000.0, 300.0),
            Box::new(sticky_grenade),
        )
        .own(),
        case("bomb", (16.0, 11.2, 1600.0, 300.0), Box::new(bomb)).own(),
        case("turkey", (80.0, 48.0, 1000.0, 300.0), Box::new(turkey))
            .own()
            .above(-32.0),
        // The car is its own `damageSender`.
        case("toy car", (50.0, 40.0, 200.0, 200.0), Box::new(toy_car)).above(-32.0),
        // `BarrelBlock.Explode`: `range * 1.2` around `Y - 6`.
        case("propane", (60.0, 50.0, 200.0, 300.0), barrel(0))
            .killing(50.0)
            .above(-6.0),
        case("oil", (52.8, 44.0, 200.0, 300.0), barrel(1))
            .killing(44.0)
            .above(-6.0),
        case(
            "flying tank",
            (52.8, 44.0, 200.0, 300.0),
            Box::new(flying_tank),
        )
        .killing(44.0),
        case("acid barrel", (52.8, 44.0, 200.0, 300.0), barrel(3)).above(8.0),
        case(
            "egg",
            (44.8, 32.0, 200.0, 300.0),
            barrel(crate::eggs::BLAST),
        )
        .above(-6.0),
        // Two blasts at once.
        case("pipe", (40.0, 30.0, 400.0, 600.0), barrel(PIPE_BLAST))
            .killing(20.0)
            .above(-4.0),
        case("missile", (45.0, 30.0, 400.0, 300.0), missile(4, false)).killing(30.0),
        case(
            "missile he shot down",
            (45.0, 30.0, 400.0, 300.0),
            missile(0, false),
        ),
        case("bombardment", (90.0, 48.0, 20.0, 400.0), missile(3, true)).killing(48.0),
        case(
            "bomb of an enemy",
            (39.0, 34.6, 50.0, 400.0),
            Box::new(enemy_bomb),
        )
        .killing(26.0),
        case("mine", (40.0, 40.0, 200.0, 300.0), Box::new(mine))
            .killing(40.0)
            .above(-6.0),
        case("wreck", (48.0, 32.0, 200.0, 120.0), Box::new(wreck)),
        // From the feet of the bombers.
        case("bomber", (40.0, 40.0, 800.0, 300.0), Box::new(bomber)).killing(40.0),
        case(
            "undead bomber",
            (40.0, 40.0, 800.0, 300.0),
            undead_bomber(false),
        )
        .killing(40.0),
        // `Gib` makes a friend of the hero of him.
        case(
            "torn bomber",
            (40.0, 40.0, 440.0, 165.0),
            undead_bomber(true),
        ),
        case("soul", (55.2, 36.0, 500.0, 300.0), soul(false))
            .killing(16.8)
            .above(3.0),
        case("torn soul", (55.2, 36.0, 500.0, 300.0), soul(true)).above(3.0),
    ]
}

/// The enemies see to these on their own.
fn cases_of_the_hero() -> Vec<Case> {
    let mut cases = cases();
    cases.extend([
        // Twice at once, as nobody has fired the first one of the four.
        case("bazooka", (48.0, 48.0, 200.0, 420.0), Box::new(bazooka)),
        case(
            "plasma",
            (0.0, 0.0, 0.0, 0.0),
            shot("PlasmaBullet", 6.0, 0.1),
        ),
    ]);
    cases
}

/// The hero of id `bro` in a hall where everything goes off.
fn field(bro: usize) -> App {
    let mut app = range();
    app.insert_resource(ActiveBroDef(*bro_defs::by_id(bro).unwrap()));
    app.add_systems(
        Update,
        (
            update_rockets,
            update_propane_rockets,
            update_land_mines,
            update_vehicles_and_bosses,
            crate::lost_soul::burst_souls,
        )
            .chain()
            .after(update_bullets)
            .before(update_enemy_bullets),
    );
    app
}

/// The speeds of the hero right after the blast, unless it kills or misses him.
fn thrown(app: &mut App) -> Option<(Vec2, f32)> {
    thrown_while(app, idle())
}

fn thrown_while(app: &mut App, input: PlayerInput) -> Option<(Vec2, f32)> {
    (0..3).find_map(|_| {
        let before = flight(app).0.y;
        step_app(app, input);
        let (vel, push) = flight(app);
        (vel.y > before + 50.0 && !is_dead(app)).then_some((vel, push))
    })
}

#[test]
fn a_blast_throws_the_hero_within_its_reach() {
    for case in cases_of_the_hero() {
        // Beside him, and under a hero who falls a pixel or two before it.
        for (place, side, margin) in [(at(25, 1), Vec2::X, 1.0), (at(25, 8), Vec2::Y, 3.0)] {
            let rings = [
                (case.kills - margin, false),
                (case.kills + margin, true),
                (case.reach - margin, true),
                (case.reach + margin, false),
            ];
            for (away, flies) in rings {
                let throws = case.kills..case.reach;
                if away < 0.0 || flies && !throws.contains(&away) {
                    continue;
                }
                let what = format!("{} at {away} px along {side}", case.name);
                let mut app = field(0);
                place_hero(&mut app, place);
                let middle = place + MIDDLE - side * away;
                (case.blow)(&mut app, middle - Vec2::Y * case.rise);
                let thrown = thrown(&mut app);
                assert_eq!(is_dead(&mut app), away < case.kills, "{what}");
                assert_eq!(thrown.is_some(), flies, "{what}: {thrown:?}");
                let Some((vel, push)) = thrown else {
                    continue;
                };
                // `Knock` halves the force between the two speeds.
                let share = (side.x * case.force * away / away.max(65.0) * 0.5).min(200.0);
                assert!((vel.x - share).abs() < 2.0, "{what}: {vel}");
                assert!((push - share).abs() < 6.0, "{what}: {push}");
                assert!(vel.y <= 300.0, "{what}: {vel}");
            }
        }
    }
}

#[test]
fn a_blast_lifts_a_falling_hero() {
    let cases = cases_of_the_hero();
    for case in cases.iter().filter(|case| case.reach > case.kills) {
        let mut app = field(0);
        let place = at(25, 8);
        place_hero(&mut app, place);
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, -300.0), false);
        let away = case.kills + (case.reach - case.kills) * 0.3;
        let middle = place + MIDDLE - Vec2::X * away;
        (case.blow)(&mut app, middle - Vec2::Y * case.rise);
        let (vel, _) = thrown(&mut app).unwrap_or_else(|| panic!("{}", case.name));
        let way = player_state(&mut app).0 + MIDDLE - middle;
        let force = way / way.length().max(65.0) * case.force + Vec2::Y * case.lift;
        // The gravity of one to three frames.
        let fall = vel.y - force.y + 300.0;
        assert!((-60.0..=4.0).contains(&fall), "{}: {vel}", case.name);
    }
}

/// Within `killRange` it only hurts them, and farther away it only throws them.
#[test]
fn a_blast_hurts_or_throws_the_enemies() {
    const HEALTH: i32 = 200;
    for case in cases() {
        // Beside him and above him.
        for side in [Vec2::X, Vec2::NEG_Y] {
            for away in [
                case.kill_range - 1.0,
                case.kill_range + 1.0,
                case.range - 1.0,
                case.range + 1.0,
            ] {
                let what = format!("{} at {away} px along {side}", case.name);
                let mut app = field(0);
                let kind = MookKind::Skinless;
                let soldier = enemy(&mut app, kind, at(25, 1), false);
                app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp = HEALTH;
                app.world_mut().get_mut::<Mook>(soldier).unwrap().stun = 9.0;
                step_app(&mut app, idle());
                let middle = feet(&app, soldier) + Vec2::Y * kind.unit_size().y * 0.5;
                (case.blow)(&mut app, middle - side * away - Vec2::Y * case.rise);
                let vel = (0..3).find_map(|_| {
                    step_app(&mut app, idle());
                    let vel = mook(&app, soldier).vel;
                    (vel.length() > 5.0).then_some(vel)
                });
                let is_hurt = away < case.kill_range;
                // Acid leaves one point to those within its whole range.
                let ex = extra(&app, soldier);
                let is_covered = ex.hp == 1 && away < case.range;
                // Fire takes its time.
                let hurts = ex.hp < HEALTH || ex.burn_damage > 0;
                assert!(is_covered || hurts == is_hurt, "{what}: {}", ex.hp);
                let force = side * case.force * away / away.max(65.0) + Vec2::Y * case.lift;
                let flies = !is_hurt && away < case.range && force.length() > 5.0;
                let speed = flies.then_some(force);
                match (vel, speed) {
                    (Some(vel), Some(speed)) => {
                        let speed = speed.min(Vec2::splat(400.0));
                        // He may stand half a pixel aside.
                        let slack = 1.0 + case.force / 65.0 * 0.5;
                        assert!((vel - speed).length() < slack, "{what}: {vel} {speed}");
                    }
                    _ => assert_eq!(vel, speed, "{what}"),
                }
            }
        }
    }
}

/// How an enemy leaves the ground.
#[derive(Debug, PartialEq)]
enum Flight {
    Somersault,
    Roll,
    Upright,
}

/// Throws an enemy who looks at `facing` with `times` blasts at once, 40 px to his left.
fn knock(kind: MookKind, facing: f32, lift: f32, times: usize) -> (Vec2, Flight) {
    let mut app = field(0);
    app.add_systems(Update, update_thrown_mooks.after(update_enemy_bullets));
    let soldier = enemy(&mut app, kind, at(25, 1), false);
    let mut state = app.world_mut().get_mut::<Mook>(soldier).unwrap();
    (state.stun, state.facing) = (9.0, facing);
    step_app(&mut app, idle());
    let middle = feet(&app, soldier) + Vec2::Y * kind.unit_size().y * 0.5;
    for _ in 0..times {
        app.world_mut().write_message(Explosion {
            pos: middle - Vec2::X * 40.0,
            radius: 0.0,
            damage: 0,
            units: UnitBlast::new(60.0, 10.0, 400.0, lift),
            ..default()
        });
    }
    step_app(&mut app, idle());
    let vel = mook(&app, soldier).vel;
    let is_thrown = app.world().get::<ThrownMook>(soldier).is_some();
    step_app(&mut app, idle());
    let flight = match cell(&app, soldier) {
        _ if !is_thrown => Flight::Upright,
        (21.., 1) => Flight::Roll,
        (9.., 5) => Flight::Somersault,
        cell => panic!("{cell:?}"),
    };
    (vel, flight)
}

/// `Knock` of `Unit`, `Mook`, `MookBigGuy`, `MookHellBoomer`, `AlienBrute`, and
/// `MookRiotShield`.
#[test]
fn each_kind_flies_in_its_own_way() {
    use Flight::*;
    let side = 400.0 * 40.0 / 65.0;
    let heavy = Vec2::new(side / 10.0 + 20.0, 120.0);
    for (kind, lift, times, vel, flight) in [
        (
            MookKind::Regular,
            300.0,
            1,
            Vec2::new(side, 300.0),
            Somersault,
        ),
        (MookKind::Regular, 200.0, 1, Vec2::new(side, 200.0), Roll),
        (
            MookKind::Regular,
            300.0,
            2,
            Vec2::new(200.0 + side / 2.0, 400.0),
            Somersault,
        ),
        (MookKind::Dog, 200.0, 1, Vec2::new(side, 200.0), Upright),
        (MookKind::BigGuy, 300.0, 2, heavy, Upright),
        (MookKind::HellBoomer, 300.0, 2, heavy, Upright),
        (
            MookKind::AlienBrute,
            300.0,
            2,
            Vec2::new(side * 0.6, 180.0),
            Upright,
        ),
        (MookKind::AlienBrute, 195.0, 1, Vec2::ZERO, Upright),
    ] {
        let (is, how) = knock(kind, -1.0, lift, times);
        assert!((is - vel).length() < 1.0, "{kind:?}: {is} {vel}");
        assert_eq!(how, flight, "{kind:?} {lift}");
    }
    // Behind his shield, and from behind.
    for (facing, vel) in [
        (-1.0, Vec2::new(200.0, 90.0)),
        (1.0, Vec2::new(side, 300.0)),
    ] {
        let (is, _) = knock(MookKind::RiotShield, facing, 300.0, 1);
        assert!((is - vel).length() < 1.0, "{facing}: {is}");
    }
}

/// `yI` grows with everybody whom the blast hurts within 0.4 of its range.
#[test]
fn a_victim_near_the_middle_lifts_the_next_one() {
    for (aside, lift) in [(23.0, 300.0), (25.0, 200.0)] {
        let mut app = field(0);
        let kind = MookKind::Regular;
        let place = at(25, 1);
        let [victim, soldier] = [-aside, 40.0].map(|x| {
            let one = enemy(&mut app, kind, place + Vec2::X * x, false);
            app.world_mut().get_mut::<Mook>(one).unwrap().stun = 9.0;
            one
        });
        app.world_mut().get_mut::<MookExtra>(victim).unwrap().hp = 200;
        step_app(&mut app, idle());
        app.world_mut().write_message(Explosion {
            pos: place + Vec2::Y * kind.unit_size().y * 0.5,
            radius: 0.0,
            damage: 5,
            units: UnitBlast::new(60.0, 30.0, 400.0, 200.0),
            ..default()
        });
        step_app(&mut app, idle());
        assert_eq!(extra(&app, victim).hp, 195);
        let vel = mook(&app, soldier).vel;
        assert!((vel.y - lift).abs() < 1.0, "{aside}: {vel}");
    }
}

/// `Map.HitLivingUnits` does not even slow him down.
#[test]
fn the_plasma_does_not_touch_the_speed_of_the_hero() {
    let mut app = field(0);
    let place = at(25, 8);
    place_hero(&mut app, place);
    let world = app.world_mut();
    let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
    (hero.vel, hero.grounded) = (Vec2::new(0.0, 390.0), false);
    shot("PlasmaBullet", 60.0, 0.1)(&mut app, place + MIDDLE);
    step_app(&mut app, idle());
    let (vel, _) = flight(&mut app);
    assert!(vel.y > 360.0, "{vel}");
}

/// What is seen and heard of it is up to the vehicle.
#[test]
fn the_blast_of_a_wreck_only_touches_the_units() {
    let mut app = field(0);
    wreck(&mut app, at(25, 1));
    step_app(&mut app, idle());
    assert_eq!(sounds(&app, Sfx::Explosion), 0);
    let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let is_blast = |event: &VfxEvent| matches!(event, VfxEvent::Explosion { .. });
    assert!(!events.drain().any(|event| is_blast(&event)));
}

/// `TankbroBazookaBlast.CreateBlast` at 48, 56, 64, and 72 px.
#[test]
fn the_blast_of_the_bazooka_throws_him_again_and_again() {
    // The first two do not reach farther than 48 px, and the others than 50 px.
    for (away, times) in [(49.0, 3), (51.0, 0)] {
        let mut app = field(33);
        let place = at(25, 8);
        bazooka(&mut app, place + MIDDLE - Vec2::X * away);
        let mut lifts = vec![];
        for _ in 0..40 {
            place_hero(&mut app, place);
            let world = app.world_mut();
            let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
            (hero.vel, hero.grounded) = (Vec2::new(0.0, -300.0), false);
            step_app(&mut app, idle());
            let lift = flight(&mut app).0.y + 300.0;
            if lift > 50.0 {
                lifts.push(lift);
            }
        }
        assert_eq!(lifts.len(), times, "{away}: {lifts:?}");
        let is_right = |lift: &f32| (150.0..=211.0).contains(lift);
        assert!(lifts.iter().all(is_right), "{lifts:?}");
    }
}

/// `MookSuicide.Gib` and `MookJetpack.Gib` make a friend of the hero of one whom he kills.
#[test]
fn a_bomber_whom_he_kills_throws_him() {
    for kind in [MookKind::Suicide, MookKind::Jetpack] {
        for (away, flies) in [(37.0, true), (43.0, false)] {
            for side in [Vec2::X, Vec2::Y] {
                let mut app = field(0);
                // The feet of the bomber are its middle.
                let feet = at(25, 8);
                place_hero(&mut app, feet + side * away - MIDDLE);
                let bomber = enemy(&mut app, kind, feet, false);
                app.world_mut().get_mut::<Mook>(bomber).unwrap().stun = 9.0;
                let commands = &mut app.world_mut().commands();
                let (half, blow) = (Vec2::splat(8.0), Vec2::ZERO);
                spawn_strike(commands, "", feet + Vec2::Y * 8.0, half, 50, 9, blow);
                let thrown = thrown(&mut app);
                let what = format!("{kind:?} at {away} px along {side}: {thrown:?}");
                assert!(!is_dead(&mut app), "{what}");
                assert_eq!(thrown.is_some(), flies, "{what}");
                if let Some((vel, _)) = thrown {
                    let share = side.x * 800.0 * away / 65.0 * 0.5;
                    assert!((vel.x - share.min(200.0)).abs() < 2.0, "{what}");
                }
            }
        }
    }
}

/// What the last blast does to the units.
pub(super) fn last_units(app: &App) -> UnitBlast {
    let blasts = app.world().resource::<Messages<Explosion>>();
    blasts.get_cursor().read(blasts).last().unwrap().units
}

/// The wrecks that go off within `seconds`.
pub(super) fn wrecks(app: &mut App, seconds: f32) -> Vec<WreckBlast> {
    let mut seen = vec![];
    for _ in 0..(seconds * 60.0).round() as usize {
        step_app(app, idle());
        let mut wrecks = app.world_mut().resource_mut::<Messages<WreckBlast>>();
        seen.extend(wrecks.drain());
    }
    seen
}

/// `GiveHeroesDeathGrace`: within a square, and after the throw.
#[test]
fn the_end_of_a_tank_gives_the_hero_a_moment_of_grace() {
    let cases = [
        (Vec2::new(47.0, 47.0), true, true),
        (Vec2::new(49.0, 0.0), true, false),
        (Vec2::new(0.0, 49.0), true, false),
        (Vec2::new(30.0, 0.0), false, false),
    ];
    for (way, gives_grace, is_saved) in cases {
        let mut app = field(0);
        let place = at(25, 8);
        place_hero(&mut app, place);
        app.world_mut().write_message(WreckBlast {
            pos: place - way,
            damage: 12,
            units: TANK,
            gives_grace,
        });
        step_app(&mut app, idle());
        let world = app.world_mut();
        let invuln = world.query::<&PlayerLife>().single(world).unwrap().invuln;
        let what = format!("{way}, {gives_grace}: {invuln}");
        assert_eq!(invuln > 0.25 && invuln <= 0.33, is_saved, "{what}");
        assert!(is_saved || invuln <= 0.0, "{what}");
    }
    let mut app = field(0);
    let place = at(25, 8);
    place_hero(&mut app, place);
    let blast = WreckBlast {
        pos: place + MIDDLE - Vec2::X * 20.0,
        damage: 12,
        units: TANK,
        gives_grace: true,
    };
    app.world_mut().write_message(blast);
    assert!(thrown(&mut app).is_some());
    // It does not shorten a longer one.
    let world = app.world_mut();
    let mut lives = world.query::<&mut PlayerLife>();
    lives.single_mut(world).unwrap().invuln = 1.0;
    place_hero(&mut app, place);
    app.world_mut().write_message(blast);
    step_app(&mut app, idle());
    let left = lives.single(app.world()).unwrap().invuln;
    assert!(left > 0.9, "{left}");
}

/// `MookSuicide.Update` with `deathCounter`, and `Gib` for one with less than -10.
#[test]
fn a_dead_bomber_goes_off_later() {
    for (damage, is_torn) in [(12, false), (15, true)] {
        let mut app = field(0);
        app.init_resource::<crate::doodads::DoodadSprites>();
        let place = at(25, 1);
        place_hero(&mut app, place);
        let bomber = enemy(&mut app, MookKind::Suicide, place - Vec2::X * 30.0, false);
        app.world_mut().get_mut::<Mook>(bomber).unwrap().stun = 9.0;
        app.world_mut().get_mut::<MookExtra>(bomber).unwrap().hp = 3;
        step_app(&mut app, idle());
        app.world_mut().write_message(WreckBlast {
            pos: place - Vec2::X * 31.0,
            damage,
            units: UnitBlast::new(20.0, 20.0, 0.0, 0.0),
            gives_grace: false,
        });
        let flies = thrown(&mut app).is_some();
        assert_eq!(flies, is_torn, "{damage}");
        run_for(&mut app, 0.55, idle());
        assert!(!is_dead(&mut app), "{damage}");
        run_for(&mut app, 0.2, idle());
        assert_eq!(is_dead(&mut app), !is_torn, "{damage}");
    }
}

/// Tank Bro and his tank, which has landed.
fn with_tank() -> App {
    let mut app = bro_app(33);
    let call = PlayerInput {
        special_just_pressed: true,
        ..idle()
    };
    step_app(&mut app, idle());
    step_app(&mut app, call);
    run_for(&mut app, 4.0, idle());
    app
}

/// `TankBroTank` of 48 px.
#[test]
fn the_end_of_the_tank_throws_the_hero() {
    let mut app = with_tank();
    let world = app.world_mut();
    let mut tank = world.query::<&mut TankBroTank>().single_mut(world).unwrap();
    assert!(tank.grounded);
    tank.hp = 0;
    step_app(&mut app, idle());
    let units = UnitBlast::new(48.0, 32.0, 200.0, 150.0).raised(-6.0);
    assert_eq!(last_units(&app), units);
}

#[test]
fn a_blast_of_the_enemies_reaches_the_middle_of_the_tank() {
    for (away, damage) in [(39.0, 5), (41.0, 0)] {
        let mut app = with_tank();
        app.add_systems(Update, update_enemy_bullets.after(update_bullets));
        let world = app.world_mut();
        let mut tanks = world.query::<(&TankBroTank, &Transform)>();
        let (tank, tf) = tanks.single(world).unwrap();
        let health = tank.hp;
        let feet = tf.translation.truncate() - Vec2::Y * TANK_OFFSET_Y;
        world.write_message(EnemyExplosion {
            pos: feet + Vec2::new(away, 14.0),
            radius: 40.0,
            damage: 5,
        });
        step_app(&mut app, idle());
        let world = app.world_mut();
        let tank = tanks.single(world).unwrap().0;
        assert_eq!(health - tank.hp, damage, "{away}");
    }
}

/// `strike_hero`: whatever falls on the pilot hurts the tank.
#[test]
fn a_strike_at_the_pilot_hurts_the_tank() {
    let mut app = with_tank();
    app.add_systems(Update, update_enemy_bullets.after(update_bullets));
    let world = app.world_mut();
    let mut tanks = world.query::<(&TankBroTank, &Transform)>();
    let (tank, tf) = tanks.single(world).unwrap();
    let health = tank.hp;
    let feet = tf.translation.truncate() - Vec2::Y * TANK_OFFSET_Y;
    place_hero(&mut app, feet);
    let board = PlayerInput {
        melee_just_pressed: true,
        ..idle()
    };
    step_app(&mut app, board);
    assert!(buffs(&app).tank_bro.piloting.is_some());
    run_for(&mut app, 0.1, idle());
    let pilot = player_state(&mut app).0;
    let strike = move |mut booms: Option<ResMut<Messages<EnemyExplosion>>>| {
        crate::flame_worm::strike_hero(&mut booms, pilot, 5);
    };
    bevy::ecs::system::RunSystemOnce::run_system_once(app.world_mut(), strike).unwrap();
    step_app(&mut app, idle());
    let world = app.world_mut();
    assert_eq!(health - tanks.single(world).unwrap().0.hp, 5);
}

/// `TriggerActionDef::Explosion`: `HiddenExplosives` that go off in row 3 of column
/// `col`.
fn mined_field(col: i32) -> App {
    let mut app = field(0);
    let explosion = TriggerActionDef::Explosion {
        delay: 0.0,
        col,
        row: 3,
        damage: 15,
    };
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(LevelData {
        triggers: vec![TriggerDef {
            kind: TriggerKind::Time,
            bottom_left: (0, 0),
            upper_right: (0, 0),
            only_once: true,
            needs_brotality: false,
            actions: vec![explosion],
        }],
        ..default()
    });
    app.add_systems(Update, update_triggers.before(update_enemy_bullets));
    app
}

/// `BurnUnitsAround_NotNetworked(…, -1, 1, range * 4f, x, y, …)`.
#[test]
fn an_explosion_of_a_level_burns_the_aliens_far_around_it() {
    for (kind, away, burns) in [
        (MookKind::AlienMelter, 238.0, true),
        (MookKind::AlienMelter, 242.0, false),
        (MookKind::Regular, 100.0, false),
    ] {
        let mut app = mined_field(25);
        app.add_systems(Update, burn_units.after(crate::doodads::apply_explosions));
        place_hero(&mut app, at(3, 1));
        let unit = enemy(&mut app, kind, at(25, 1) - Vec2::X * away, false);
        run_for(&mut app, 0.1, idle());
        assert_eq!(extra(&app, unit).burning > 0.0, burns, "{kind:?} {away}");
    }
}

#[test]
fn an_explosion_of_a_level_kills_or_throws_the_hero() {
    let end = [(57.0, true), (59.0, false), (68.0, false), (71.0, false)];
    for (away, dies) in end {
        let mut app = mined_field(25);
        let middle = Vec2::new(25.0, 3.0) * TILE;
        place_hero(&mut app, middle - MIDDLE + Vec2::X * away);
        let soldier = enemy(&mut app, MookKind::Skinless, at(24, 1), false);
        app.world_mut().get_mut::<MookExtra>(soldier).unwrap().hp = 20;
        let thrown = thrown(&mut app);
        assert_eq!(is_dead(&mut app), dies, "{away}");
        assert_eq!(thrown.is_some(), !dies && away < 69.6, "{away}: {thrown:?}");
        if let Some((vel, _)) = thrown {
            assert_eq!(vel.x, 200.0);
        }
        assert_eq!(extra(&app, soldier).hp, 5);
    }
}

/// `GrenadeTearGas.Death`.
#[test]
fn tear_gas_blinds_the_enemies_and_does_not_blow_up() {
    let mut app = field(25);
    app.add_message::<FlashStun>();
    app.add_systems(Update, apply_flash_stun.after(update_grenades));
    place_hero(&mut app, at(25, 1));
    let soldier = enemy(&mut app, MookKind::Regular, at(26, 1), false);
    let grenade = Grenade {
        vel: Vec2::ZERO,
        life: 0.0,
        spin: 0.0,
        def: bro_defs::SpecialDef {
            class: "GrenadeTearGas",
            range: 64.0,
            ..bro_defs::by_id(25).unwrap().special
        },
        stuck: false,
    };
    put(&mut app, grenade, at(25, 1) + Vec2::Y * 4.0);
    assert_eq!(thrown(&mut app), None);
    assert_eq!(count::<Grenade>(&mut app), 0);
    run_for(&mut app, 0.8, idle());
    let mook = app.world().get::<Mook>(soldier).unwrap();
    assert!(mook.alive && mook.stun > 1.5, "{}", mook.stun);
}

/// `CherryBroling.Knock`.
#[test]
fn a_blast_throws_cherry_higher_and_speeds_up_the_gun() {
    for sprints in [false, true] {
        let mut app = field(22);
        let input = PlayerInput {
            dash_held: sprints,
            ..run(1.0)
        };
        step_app(&mut app, input);
        let place = at(25, 8);
        place_hero(&mut app, place);
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, 200.0), false);
        let middle = place + MIDDLE - Vec2::X * 13.0;
        shot("Rocket", 48.0, 0.1)(&mut app, middle);
        let (vel, push) = thrown_while(&mut app, input).unwrap();
        assert_eq!(vel.y, 400.0);
        let force = (player_state(&mut app).0 + MIDDLE - middle).x / 65.0 * 800.0;
        let share = if sprints { 3.0 } else { 2.0 };
        assert!((push - force / share).abs() < 1.0, "{sprints}: {push}");
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(buffs.sprint.active, sprints);
        assert_eq!(buffs.cherry.boost_time, 1.0);
    }
}

/// `DemolitionBro.Knock`.
#[test]
fn a_hard_throw_makes_demolition_bro_somersault() {
    for (fall, flips) in [(0.0, true), (-200.0, false)] {
        let mut app = field(36);
        let place = at(25, 8);
        place_hero(&mut app, place);
        let world = app.world_mut();
        let mut hero = world.query::<&mut Player>().single_mut(world).unwrap();
        (hero.vel, hero.grounded) = (Vec2::new(0.0, fall), false);
        shot("Rocket", 32.0, 0.1)(&mut app, place + MIDDLE - Vec2::X * 5.0);
        assert!(thrown(&mut app).is_some());
        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        assert_eq!(buffs.demolition_bro.flip_frame.is_some(), flips, "{fall}");
    }
}
