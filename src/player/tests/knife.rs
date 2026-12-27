//! `BroBase.AnimateKnifeMelee`: a swing strikes on its third frame, and on the
//! later ones only when it has not hit anything yet (`meleeHasHit`).

use super::boss_strikes::{arena, hp};
use super::hanging::{hall, stab};
use super::*;
use crate::doodads::{Mook, MookCorpse, MookExtra, MookKind};
use crate::enemies::{InteractiveDoor, update_hazards_and_doors};

const RAMBRO: usize = 0;
const FLOOR: f32 = 8.0;

/// An enemy who stands still `dx` px before the hero.
fn enemy(app: &mut App, dx: f32, hp: i32) -> Entity {
    let feet = player_state(app).0 + Vec2::new(dx, 0.0);
    let mook = spawn_mook(app, feet, hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

fn health(app: &App, mook: Entity) -> i32 {
    app.world().get::<MookExtra>(mook).unwrap().hp
}

#[test]
fn a_swing_hurts_an_enemy_once() {
    let mut app = hall(RAMBRO, None);
    let mook = enemy(&mut app, 12.0, 15);
    stab(&mut app);
    assert_eq!(health(&app, mook), 11);
    stab(&mut app);
    assert_eq!(health(&app, mook), 7);
}

#[test]
fn a_swing_takes_the_closest_enemy_only() {
    let mut app = hall(RAMBRO, None);
    let mooks = [18.0, 9.0, 4.0].map(|dx| enemy(&mut app, dx, 15));
    stab(&mut app);
    // The middle of the blow is 8 px before him.
    assert_eq!(mooks.map(|mook| health(&app, mook)), [15, 11, 15]);
}

/// The blow goes on for a while: whoever comes near takes it.
#[test]
fn a_swing_that_has_missed_strikes_until_its_end() {
    for (steps, left) in [(9, 11), (24, 15)] {
        let mut app = hall(RAMBRO, None);
        let press = PlayerInput {
            melee_just_pressed: true,
            ..Default::default()
        };
        step_app(&mut app, press);
        for _ in 0..steps {
            step_app(&mut app, PlayerInput::default());
        }
        let mook = enemy(&mut app, 12.0, 15);
        run_for(&mut app, 0.35, PlayerInput::default());
        assert_eq!(health(&app, mook), left, "after {steps} steps");
    }
}

#[test]
fn a_swing_only_takes_the_shield_away() {
    let mut app = hall(RAMBRO, None);
    let mook = enemy(&mut app, 12.0, 15);
    let mut extra = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
    (extra.kind, extra.has_shield) = (MookKind::RiotShield, true);
    stab(&mut app);
    let extra = app.world().get::<MookExtra>(mook).unwrap();
    assert_eq!((extra.has_shield, extra.hp), (false, 15));
}

/// `canGib: false`: the dead are only thrown about.
#[test]
fn a_swing_throws_a_body_and_does_no_harm_to_it() {
    let mut app = hall(RAMBRO, None);
    enemy(&mut app, 12.0, 1);
    stab(&mut app);
    run_for(&mut app, 1.5, PlayerInput::default());
    let world = app.world_mut();
    let mut bodies = world.query::<(&mut MookCorpse, &mut Transform)>();
    let (corpse, mut tf) = bodies.single_mut(world).unwrap();
    let hp = corpse.hp;
    tf.translation.x = 60.0;
    let press = PlayerInput {
        melee_just_pressed: true,
        ..Default::default()
    };
    step_app(&mut app, press);
    let mut throws = 0;
    let mut fastest = 0.0_f32;
    for _ in 0..24 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let (corpse, _) = bodies.single_mut(world).unwrap();
        throws += usize::from(corpse.vel.y > fastest);
        fastest = fastest.max(corpse.vel.y);
        assert_eq!(corpse.hp, hp);
    }
    assert!(throws == 1 && fastest > 300.0, "{throws} at {fastest}");
}

#[test]
fn a_swing_hurts_a_tank_once() {
    let (mut app, tank) = arena("tank");
    let feet = player_state(&mut app).0;
    let at = Transform::from_xyz(feet.x + 36.0, feet.y + 24.0, 0.0);
    app.world_mut().entity_mut(tank).insert(at);
    stab(&mut app);
    assert_eq!(hp(&app, tank), 86);
}

/// `KickDoors`.
#[test]
fn a_swing_kicks_a_door_open() {
    let mut app = hall(RAMBRO, None);
    let turn = update_hazards_and_doors.after(crate::doodads::resolve_doodad_hits);
    app.add_systems(Update, turn.before(update_bullets));
    let x = player_state(&mut app).0.x + 14.0;
    let door = InteractiveDoor {
        opened: false,
        broken: false,
        hp: 30,
    };
    let at = Transform::from_xyz(x, FLOOR + 16.0, 0.0);
    let door = app.world_mut().spawn((Sprite::default(), at, door)).id();
    stab(&mut app);
    let door = app.world().get::<InteractiveDoor>(door).unwrap();
    assert_eq!((door.opened, door.hp), (true, 30));
}
