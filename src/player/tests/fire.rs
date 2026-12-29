//! Enemies on fire (`Mook.BurnInternal`, `Mook.RunBurning`, `Mook.BurnOthers`).

use super::hanging::hall;
use super::*;
use crate::acid::Acid;
use crate::doodads::{
    Blaze, FirePatch, Mook, MookCorpse, MookExtra, MookKind, burn_units, update_fire_patches,
};
use crate::player::bros::spawn_strike;
use crate::undead_bomber::burn_fuses;
use crate::warlock::Lifted;

const FLOOR: f32 = 8.0;
const SPOT: Vec2 = Vec2::new(200.0, FLOOR);
/// `RunBurning`: a fire of 1.0 burns down twice as fast in the living.
const BURNS: f32 = 0.5;

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn yard() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (update_fire_patches, burn_units)
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app
}

/// An enemy at `at` who does not look at the hero.
fn enemy(app: &mut App, kind: MookKind, at: Vec2, hp: i32) -> Entity {
    let mook = spawn_mook(app, at, hp);
    let mut enemy = app.world_mut().entity_mut(mook);
    enemy.get_mut::<Mook>().unwrap().facing = 1.0;
    let mut ex = enemy.get_mut::<MookExtra>().unwrap();
    (ex.kind, ex.has_shield) = (kind, kind == MookKind::RiotShield);
    let height = kind.frame_dims().2;
    enemy.get_mut::<Transform>().unwrap().translation.y = at.y + height;
    mook
}

fn burn(app: &mut App, blaze: Blaze, at: Vec2) {
    app.world_mut().spawn(blaze.at(at));
}

/// Flames of the size of a unit at the feet of `mook`, `damage` times.
fn singe(app: &mut App, damage: i32) {
    burn(app, Blaze::new(16.0, damage), SPOT);
    step_app(app, PlayerInput::default());
}

/// One stream of a flame wall. It flies to the right.
fn scorch(app: &mut App, damage: i32) {
    scorch_from(app, damage, 25.0);
}

fn scorch_from(app: &mut App, damage: i32, force: f32) {
    let (at, half) = (SPOT + Vec2::new(0.0, 8.0), Vec2::splat(12.0));
    let commands = &mut app.world_mut().commands();
    spawn_strike(
        commands,
        "flame_wall",
        at,
        half,
        damage,
        16,
        Vec2::X * force,
    );
    step_app(app, PlayerInput::default());
}

fn state(app: &App, mook: Entity) -> Option<&MookExtra> {
    app.world().get::<MookExtra>(mook)
}

fn health(app: &App, mook: Entity) -> Option<i32> {
    state(app, mook).map(|ex| ex.hp)
}

fn burns(app: &App, mook: Entity) -> bool {
    state(app, mook).unwrap().burning > 0.0
}

/// `StopBurning`: the damage of the flames comes when they are out.
#[test]
fn a_fire_hurts_when_it_is_out() {
    let ways: [fn(&mut App, i32); 2] = [singe, scorch];
    for way in ways {
        for (damage, left) in [(1, Some(2)), (2, Some(1)), (3, None)] {
            let mut app = yard();
            let mook = enemy(&mut app, MookKind::Regular, SPOT, 3);
            way(&mut app, damage);
            assert!(burns(&app, mook));
            wait(&mut app, BURNS - 0.05);
            assert_eq!(health(&app, mook), Some(3), "{damage}");
            wait(&mut app, 0.1);
            assert_eq!(health(&app, mook), left, "{damage}");
            let bodies = super::barrels::count::<MookCorpse>(&mut app);
            assert_eq!(bodies, usize::from(left.is_none()));
        }
    }
}

/// He runs away from the flames, and stands when they are out.
#[test]
fn a_burning_enemy_runs_from_the_flames() {
    for (dx, side) in [(-8.0, 1.0), (8.0, -1.0)] {
        let mut app = yard();
        let mook = enemy(&mut app, MookKind::Regular, SPOT, 3);
        burn(&mut app, Blaze::new(16.0, 1), SPOT + Vec2::new(dx, 0.0));
        wait(&mut app, 0.3);
        let vel = |app: &App| app.world().get::<Mook>(mook).unwrap().vel.x;
        assert!(vel(&app) * side > 60.0, "{}", vel(&app));
        wait(&mut app, 0.3);
        assert!(vel(&app).abs() < 60.0, "{}", vel(&app));
        assert!(state(&app, mook).unwrap().panic <= 0.0);
    }
}

/// `burnDamage` never goes back.
#[test]
fn the_second_fire_adds_to_the_first() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::Regular, SPOT, 5);
    for left in [Some(4), Some(2), None] {
        let at = app.world().get::<Transform>(mook).unwrap().translation;
        burn(&mut app, Blaze::new(16.0, 1), Vec2::new(at.x, FLOOR));
        wait(&mut app, BURNS + 0.1);
        assert_eq!(health(&app, mook), left);
    }
}

/// `Mook.Damage`: more than five times his health is too much to gather.
#[test]
fn a_great_heat_hurts_at_once() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::Regular, SPOT, 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    for _ in 0..16 {
        scorch(&mut app, 1);
        assert_eq!(health(&app, mook), Some(3));
    }
    scorch(&mut app, 1);
    assert_eq!(health(&app, mook), None);
}

/// `AnimalAI.Panic` begins anew at each stroke of the fire, `PolymorphicAI.Panic` not.
#[test]
fn new_flames_renew_only_the_fire_of_a_pig() {
    for (kind, lasts) in [(MookKind::Regular, false), (MookKind::Pig, true)] {
        let mut app = yard();
        let mook = enemy(&mut app, kind, SPOT, 99);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        scorch(&mut app, 1);
        wait(&mut app, 0.35);
        scorch(&mut app, 1);
        wait(&mut app, 0.25);
        assert_eq!(burns(&app, mook), lasts, "{kind:?}");
        // The flames of the ground wait until the fire is out.
        assert_eq!(state(&app, mook).unwrap().burn_damage, 2);
    }
}

#[test]
fn a_fire_lasts_a_second_at_most() {
    let mut app = yard();
    let pig = enemy(&mut app, MookKind::Pig, SPOT, 999);
    app.world_mut().get_mut::<Mook>(pig).unwrap().stun = 60.0;
    for _ in 0..30 {
        scorch(&mut app, 1);
    }
    wait(&mut app, 2.0 * BURNS - 0.1);
    assert!(burns(&app, pig));
    wait(&mut app, 0.15);
    assert!(!burns(&app, pig));
}

/// `Mook.PanicAI` with `hasBeenCoverInAcid`, `MookSuicideUndead.BurnInternal`.
#[test]
fn some_catch_no_fire() {
    let mut app = yard();
    let melting = enemy(&mut app, MookKind::Regular, SPOT, 99);
    let summoned = enemy(&mut app, MookKind::UndeadBomber, SPOT, 99);
    let mut ex = app.world_mut().get_mut::<MookExtra>(melting).unwrap();
    ex.acid = Some(Acid::new(0.0));
    app.world_mut().entity_mut(summoned).insert(Lifted);
    singe(&mut app, 1);
    assert_eq!(
        [melting, summoned].map(|mook| burns(&app, mook)),
        [false; 2]
    );
}

/// `Mook.BurnOthers`: flames without damage.
#[test]
fn a_fire_goes_over_to_the_neighbours() {
    let mut app = yard();
    let first = enemy(&mut app, MookKind::Regular, SPOT, 3);
    let [near, far] = [22.0, 50.0].map(|dx| {
        let at = SPOT + Vec2::new(dx, 0.0);
        let mook = enemy(&mut app, MookKind::Regular, at, 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        mook
    });
    app.world_mut().get_mut::<Mook>(first).unwrap().stun = 60.0;
    scorch(&mut app, 1);
    wait(&mut app, 0.15);
    assert_eq!(
        [first, near, far].map(|mook| burns(&app, mook)),
        [true, true, false]
    );
    assert_eq!(state(&app, near).unwrap().burn_damage, 0);
}

/// `MookRiotShield.BurnInternal` and `Damage`: he does not mind the first 35 points.
#[test]
fn a_shield_keeps_the_fire_off_for_a_while() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::RiotShield, SPOT, 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    singe(&mut app, 33);
    scorch_from(&mut app, 2, -25.0);
    let ex = state(&app, mook).unwrap();
    assert_eq!((ex.burning, ex.has_shield, ex.burn_damage), (0.0, true, 0));
    singe(&mut app, 1);
    let ex = state(&app, mook).unwrap();
    assert!(ex.burning > 0.0 && !ex.has_shield);

    let mut app = yard();
    let mook = enemy(&mut app, MookKind::RiotShield, SPOT, 3);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    scorch_from(&mut app, 5, -25.0);
    assert!(state(&app, mook).unwrap().has_shield);
    // In the back.
    scorch_from(&mut app, 5, 25.0);
    let ex = state(&app, mook).unwrap();
    assert!(ex.burning > 0.0 && !ex.has_shield);
}

/// `MookHellBigGuy`: `canBeSetOnFire` is off, and flames without damage are nothing.
#[test]
fn a_brute_of_hell_does_not_gather_the_heat() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::HellBigGuy, SPOT, 40);
    singe(&mut app, 0);
    assert!(!burns(&app, mook));
    scorch(&mut app, 3);
    assert_eq!(health(&app, mook), Some(37));
    wait(&mut app, BURNS + 0.1);
    assert_eq!(health(&app, mook), Some(37));
}

/// `AlienBruteAI.Panic` and `willPanicWhenOnFire`.
#[test]
fn an_alien_brute_burns_without_fear() {
    let mut app = yard();
    let brute = enemy(&mut app, MookKind::AlienBrute, SPOT, 100);
    singe(&mut app, 4);
    assert!(!burns(&app, brute));
    let cries = |app: &App| {
        let sounds = app.world().resource::<Messages<Sfx>>();
        let mut sounds = sounds.iter_current_update_messages();
        sounds.any(|&sound| sound == MookKind::AlienBrute.voice(Sfx::MookPanic))
    };
    scorch(&mut app, 3);
    assert!(burns(&app, brute) && !cries(&app));
    wait(&mut app, BURNS + 0.1);
    assert_eq!(health(&app, brute), Some(93));
    enemy(&mut app, MookKind::Regular, SPOT, 100);
    scorch(&mut app, 3);
    assert!(cries(&app));
}

/// `Block.RunBurnLogic`: one point each 0.25 s, 12 px around.
#[test]
fn burning_ground_strikes_four_times_a_second() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::BigGuy, SPOT, 99);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    let fire = Transform::from_xyz(SPOT.x, FLOOR + 3.0, 0.0);
    app.world_mut().spawn((FirePatch::new(9.0, 0), fire));
    wait(&mut app, 2.05);
    assert_eq!(state(&app, mook).unwrap().burn_damage, 8);
}

/// Only some blasts set fire to the enemies around them.
#[test]
fn blasts_do_not_burn() {
    let mut app = yard();
    let mook = enemy(&mut app, MookKind::Regular, SPOT, 3);
    app.world_mut().write_message(Explosion {
        pos: SPOT + Vec2::new(60.0, 8.0),
        radius: 45.0,
        damage: 10,
        units: UnitBlast::new(90.0, 45.0, 200.0, 300.0),
    });
    wait(&mut app, 0.1);
    assert!(!burns(&app, mook));
}

/// `MookSuicide.MakeEffects`: 30 px farther than the blast.
#[test]
fn a_bomber_sets_fire_to_the_others() {
    for is_shot in [false, true] {
        let mut app = yard();
        app.add_systems(Update, burn_fuses.before(burn_units));
        let bomber = enemy(&mut app, MookKind::Suicide, SPOT, 3);
        let others = [72.0, -84.0].map(|dx| {
            let mook = enemy(&mut app, MookKind::Regular, SPOT + Vec2::X * dx, 3);
            app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
            mook
        });
        app.world_mut().get_mut::<Mook>(bomber).unwrap().stun = 60.0;
        if is_shot {
            let (at, half) = (SPOT + Vec2::Y * 8.0, Vec2::splat(4.0));
            let commands = &mut app.world_mut().commands();
            spawn_strike(commands, "", at, half, 3, 1, Vec2::ZERO);
            wait(&mut app, 0.75);
        } else {
            scorch(&mut app, 1);
            wait(&mut app, BURNS + 0.05);
        }
        assert_eq!(health(&app, bomber), None);
        assert_eq!(others.map(|mook| burns(&app, mook)), [true, false]);
    }
}

/// `DoesPlayerNumDamage`: the flames of a barrel are on the side of the soldiers.
#[test]
fn the_flames_of_a_barrel_burn_only_aliens() {
    for (kind, burnt) in [
        (MookKind::Regular, false),
        (MookKind::AlienMosquito, false),
        (MookKind::AlienXenomorph, true),
        (MookKind::AlienMelter, true),
    ] {
        let mut app = yard();
        let mook = enemy(&mut app, kind, SPOT, 3);
        burn(&mut app, Blaze::of_mooks(64.0), SPOT + Vec2::X * 60.0);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(burns(&app, mook), burnt, "{kind:?}");
    }
}

/// `Map.BurnUnitsAround_Local`.
#[test]
fn flames_reach_the_body_of_a_unit() {
    let size = MookKind::Regular.unit_size();
    let reach = Vec2::new(20.0 + size.x, 20.0 + size.y);
    let middle = SPOT + Vec2::new(0.0, size.y * 0.5 + 3.0);
    for (gap, is_near) in [
        (Vec2::new(reach.x - 1.0, 0.0), true),
        (Vec2::new(reach.x + 1.0, 0.0), false),
        (Vec2::new(0.0, reach.y - 1.0), true),
        (Vec2::new(0.0, reach.y + 1.0), false),
    ] {
        let mut app = yard();
        let mook = enemy(&mut app, MookKind::Regular, SPOT, 3);
        burn(&mut app, Blaze::new(20.0, 1), middle + gap);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(burns(&app, mook), is_near, "{gap}");
    }
}
