//! The skinless mook that jumps on the back of the hero.

use super::acrobatics::{body_cell, gun_visible, land, run};
use super::*;
use crate::doodads::{
    EnemyBullet, Mook, MookExtra, MookKind, ThrownMook, update_enemy_bullets, update_mooks,
    update_thrown_mooks,
};
use crate::player::rider::{OnBack, update_rider};
use crate::scenes::{Acting, Order};
use crate::scout::Led;

/// A bro on the floor of `bro_app`, with the systems that move the enemies.
fn hero_app(id: usize) -> App {
    let mut app = bro_app(id);
    app.init_resource::<crate::doodads::DoodadSprites>();
    app.add_systems(
        Update,
        (
            update_mooks,
            update_thrown_mooks,
            update_rider,
            update_enemy_bullets,
        )
            .chain()
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

/// An enemy that stands `dx` px from the hero and looks at `facing`.
fn enemy(app: &mut App, kind: MookKind, dx: f32, facing: f32) -> Entity {
    let at = player_state(app).0 + Vec2::new(dx, 0.0);
    let mook = spawn_mook(app, at, 1);
    let mut e = app.world_mut().entity_mut(mook);
    e.get_mut::<Mook>().unwrap().facing = facing;
    let mut extra = e.get_mut::<MookExtra>().unwrap();
    extra.kind = kind;
    extra.was_grounded = true;
    extra.fall_start_y = at.y;
    // He waits.
    extra.mind.bounce();
    e.get_mut::<Transform>().unwrap().translation.y = at.y + kind.frame_dims().2;
    mook
}

fn face(app: &mut App, facing: f32) {
    let world = app.world_mut();
    let mut player = world.query::<&mut Player>().single_mut(world).unwrap();
    player.facing = facing;
}

/// Bro `id` who looks to the right with a skinless mook on his back.
fn ridden(id: usize) -> (App, Entity) {
    let mut app = hero_app(id);
    let mook = enemy(&mut app, MookKind::Skinless, 7.0, -1.0);
    step_app(&mut app, PlayerInput::default());
    assert!(rides(&app, mook), "bro {id}");
    (app, mook)
}

fn rides(app: &App, mook: Entity) -> bool {
    let on_back = app.world().get::<OnBack>(mook).is_some();
    assert_eq!(on_back, buffs(app).rider.mook == Some(mook));
    on_back
}

/// The feet, the cell of the sheet, and the side of an enemy.
fn look(app: &App, mook: Entity) -> (Vec2, (usize, usize), f32) {
    let feet = app
        .world()
        .get::<Transform>(mook)
        .unwrap()
        .translation
        .truncate();
    let sprite = app.world().get::<Sprite>(mook).unwrap();
    let corner = sprite.rect.unwrap().min / BODY_SIZE;
    (
        feet - Vec2::new(0.0, SPRITE_OFFSET_Y),
        (corner.x as usize, corner.y as usize),
        if sprite.flip_x { -1.0 } else { 1.0 },
    )
}

fn depth(app: &App, mook: Entity) -> f32 {
    app.world().get::<Transform>(mook).unwrap().translation.z
}

fn melee() -> PlayerInput {
    PlayerInput {
        melee_held: true,
        melee_just_pressed: true,
        ..Default::default()
    }
}

/// Holds the melee button until the mook flies.
fn throw(app: &mut App, mook: Entity) {
    step_app(app, melee());
    let held = PlayerInput {
        melee_just_pressed: false,
        ..melee()
    };
    for _ in 0..30 {
        if app.world().get::<ThrownMook>(mook).is_some() {
            return;
        }
        step_app(app, held);
    }
    panic!("the mook still rides");
}

fn hero_is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

/// `SkinnedMook.RunJumpOnBack`: from 8 px in front of a hero who looks at him.
#[test]
fn a_skinless_mook_jumps_on_the_back_of_a_hero_who_faces_him() {
    use MookKind::{Regular, Skinless};
    for (kind, hero_facing, dx, jumps) in [
        (Skinless, 1.0, 7.0, true),
        (Skinless, -1.0, -7.0, true),
        (Skinless, -1.0, 7.0, false),
        (Skinless, 1.0, 40.0, false),
        (Regular, 1.0, 7.0, false),
    ] {
        let mut app = hero_app(0);
        face(&mut app, hero_facing);
        let mook = enemy(&mut app, kind, dx, -dx.signum());
        step_app(&mut app, PlayerInput::default());
        assert_eq!(rides(&app, mook), jumps, "{kind:?} {hero_facing} {dx}");
        if !jumps {
            continue;
        }
        step_app(&mut app, PlayerInput::default());
        let hero = player_state(&mut app).0;
        let (feet, cell, side) = look(&app, mook);
        assert_eq!(feet - hero, Vec2::new(-5.0 * hero_facing, 2.0));
        assert_eq!((cell, side), ((12, 1), hero_facing));
        assert!(depth(&app, mook) < Z_PLAYER, "he sits behind the hero");
    }
}

#[test]
fn only_one_mook_rides() {
    let (mut app, first) = ridden(0);
    let second = enemy(&mut app, MookKind::Skinless, 7.0, -1.0);
    step_app(&mut app, PlayerInput::default());
    assert!(rides(&app, first));
    assert!(app.world().get::<OnBack>(second).is_none());
}

/// `TestVanDammeAnim.RunMovement`: 95 % of every step.
#[test]
fn a_hero_with_a_mook_on_his_back_is_slower() {
    let way = |app: &mut App| {
        let from = player_state(app).0.x;
        run_for(app, 1.0, run(1.0));
        player_state(app).0.x - from
    };
    let free = way(&mut hero_app(0));
    let laden = way(&mut ridden(0).0);
    assert!((laden / free - 0.95).abs() < 0.001, "{laden} of {free}");
}

/// `CanDoRollOnLand`.
#[test]
fn a_hero_with_a_mook_on_his_back_does_not_roll() {
    // Desperabro slides on his own row, one frame later.
    for (id, row) in [(0, 1), (40, 10)] {
        for laden in [false, true] {
            let mut app = if laden { ridden(id).0 } else { hero_app(id) };
            land(&mut app, 390.0, run(1.0));
            step_app(&mut app, run(1.0));
            let (col, at) = body_cell(&mut app);
            let rolls = at == row && (at == 10 || col >= 19);
            assert_eq!(rolls, !laden, "bro {id}: {:?}", (col, at));
        }
    }
}

/// Nothing of the hero hurts him (`playerNum = 5`). A bullet of an enemy kills
/// the one of the two that it meets first.
#[test]
fn a_bullet_in_the_back_kills_the_rider() {
    let (mut app, mook) = ridden(0);
    let blast = Explosion {
        pos: player_state(&mut app).0 + Vec2::new(0.0, 10.0),
        radius: 40.0,
        damage: 20,
        units: UnitBlast::new(52.0, 40.0, 200.0, 300.0),
        ..default()
    };
    app.world_mut().write_message(blast);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(rides(&app, mook), "the hero does not hurt him");

    for (side, rider_dies) in [(-1.0, true), (1.0, false)] {
        let (mut app, mook) = ridden(0);
        let gun = app.world().get::<OnBack>(mook).unwrap().gun();
        let at = player_state(&mut app).0 + Vec2::new(side * 30.0, 10.0);
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::new(-side * 300.0, 0.0),
                life: 1.0,
            },
            Sprite::default(),
            Transform::from_xyz(at.x, at.y, 0.0),
        ));
        run_for(&mut app, 0.2, PlayerInput::default());
        assert_eq!(hero_is_dead(&mut app), !rider_dies);
        assert_eq!(app.world().get_entity(mook).is_err(), rider_dies);
        assert_eq!(app.world().get_entity(gun).is_err(), rider_dies);
        assert_eq!(buffs(&app).rider.mook, None);
        // He leaves a dead hero as an ordinary enemy.
        assert_eq!(app.world().get::<Mook>(mook).is_some(), !rider_dies);
    }
}

/// A blast that the hero survives.
#[test]
fn a_blast_of_the_enemies_kills_the_rider() {
    for (away, dies) in [(39.0, true), (41.0, false)] {
        let (mut app, mook) = ridden(0);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .metal_timer = 5.0;
        // He takes his place.
        run_for(&mut app, 0.1, PlayerInput::default());
        let blast = EnemyExplosion {
            pos: look(&app, mook).0 + HERO_MIDDLE - Vec2::X * away,
            radius: 40.0,
            damage: 5,
        };
        app.world_mut().write_message(blast);
        run_for(&mut app, 0.1, PlayerInput::default());
        assert_eq!(app.world().get_entity(mook).is_err(), dies, "{away}");
        assert!(!hero_is_dead(&mut app));
    }
}

/// `JumpOnBack` and `special4Sounds`: he grabs once and murmurs on a jump,
/// 0.6 s apart.
#[test]
fn the_rider_can_be_heard() {
    let mut app = hero_app(0);
    enemy(&mut app, MookKind::Skinless, 7.0, -1.0);
    let heard = |app: &mut App, sfx: Sfx, seconds: f32, input: PlayerInput| {
        app.world_mut().resource_mut::<Messages<Sfx>>().clear();
        let mut count = 0;
        for i in 0..(seconds * 60.0) as usize {
            step_app(
                app,
                if i == 0 {
                    input
                } else {
                    PlayerInput::default()
                },
            );
            let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
            count += sounds.drain().filter(|s| *s == sfx).count();
        }
        count
    };
    let idle = PlayerInput::default();
    assert_eq!(heard(&mut app, Sfx::SkinlessGrab, 0.3, idle), 1);
    let jump = super::acrobatics::jump(0.0);
    assert_eq!(
        heard(&mut app, Sfx::SkinlessMurmur, 0.1, jump),
        0,
        "too soon"
    );
    run_for(&mut app, 0.8, idle);
    assert_eq!(heard(&mut app, Sfx::SkinlessMurmur, 0.8, jump), 1);
}

fn throw_sounds(app: &mut App) -> usize {
    let mut sounds = app.world_mut().resource_mut::<Messages<Sfx>>();
    sounds.drain().filter(|s| *s == Sfx::BroThrow).count()
}

/// `AnimateMeleeCommon`: the button is still down on frame 2. The mook leaves
/// the hand on frame 4 of the throw, with the speed of the bro.
#[test]
fn every_bro_throws_him_off_by_holding_the_melee_button() {
    for def in bro_defs::BROS {
        let (mut app, mook) = ridden(def.id);
        step_app(&mut app, melee());
        run_for(&mut app, 0.5, PlayerInput::default());
        // `TheBrofessional` throws at once.
        assert_eq!(rides(&app, mook), def.id != 29, "a tap of {}", def.name);

        let (mut app, mook) = ridden(def.id);
        step_app(&mut app, melee());
        let held = PlayerInput {
            melee_just_pressed: false,
            ..melee()
        };
        let mut steps = 0;
        let mut cells = vec![];
        let mut held_in_front = false;
        let mut throws_heard = throw_sounds(&mut app);
        while app.world().get::<ThrownMook>(mook).is_none() {
            step_app(&mut app, held);
            throws_heard += throw_sounds(&mut app);
            steps += 1;
            assert!(steps < 30, "{} does not throw", def.name);
            cells.push(body_cell(&mut app));
            held_in_front |= (Z_PLAYER..Z_PLAYER + 1.0).contains(&depth(&app, mook));
        }
        let expected = if def.id == 29 { 6 } else { 15 };
        assert_eq!(steps, expected, "{}", def.name);
        assert!(cells.ends_with(&[(20, 4), (21, 4)]), "{cells:?}");
        assert_eq!(throws_heard, 1, "{}", def.name);
        assert!(!gun_visible(&mut app));
        assert!(held_in_front);
        // `spawn_mook` puts him at a depth of 0.
        assert_eq!(depth(&app, mook), 0.0);
        assert!(!rides(&app, mook));
        let force = if def.id == 2 {
            Vec2::new(315.0, 144.0)
        } else {
            Vec2::new(210.0, 120.0)
        };
        let vel = app.world().get::<Mook>(mook).unwrap().vel;
        assert!(
            (vel - force).abs().max_element() < 25.0,
            "{}: {vel}",
            def.name
        );

        run_for(&mut app, 0.3, held);
        assert_ne!(body_cell(&mut app).1, 4, "{}", def.name);
    }
}

/// Bro `id` who still stands in the pose of a throw, with the next mook on his
/// back.
fn ridden_again(id: usize) -> (App, Entity) {
    let (mut app, first) = ridden(id);
    throw(&mut app, first);
    // By then the first one is clear of the second.
    run_for(&mut app, 0.034, PlayerInput::default());
    let second = enemy(&mut app, MookKind::Skinless, -7.0, 1.0);
    face(&mut app, -1.0);
    step_app(&mut app, PlayerInput::default());
    assert!(rides(&app, second));
    assert_eq!(body_cell(&mut app).1, 4, "the throw is over");
    (app, second)
}

/// `ReleaseHeldObject` empties the hands three frames before the pose ends.
#[test]
fn a_mook_who_jumps_on_during_the_end_of_a_throw_stays_there() {
    let (mut app, second) = ridden_again(0);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert!(rides(&app, second));
}

/// `ThrowBackMook` of `TheBrofessional` does not wait for the end of the pose.
#[test]
fn two_throws_in_a_row_are_both_heard() {
    let (mut app, _) = ridden_again(29);
    throw_sounds(&mut app);
    step_app(&mut app, melee());
    assert_eq!(throw_sounds(&mut app), 1);
}

/// `Mook.BackSomersault`: faster than 200 px/s upwards he spins at once.
#[test]
fn a_mook_thrown_high_tumbles_at_once() {
    for (id, rise, row) in [(2, 300.0, 5), (2, 0.0, 8)] {
        let (mut app, mook) = ridden(id);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .rider
            .hold();
        for _ in 0..30 {
            if app.world().get::<ThrownMook>(mook).is_some() {
                break;
            }
            let world = app.world_mut();
            let mut player = world.query::<&mut Player>().single_mut(world).unwrap();
            player.vel.y = rise;
            step_app(&mut app, PlayerInput::default());
        }
        step_app(&mut app, PlayerInput::default());
        assert_eq!(look(&app, mook).1.1, row, "{rise}");
    }
}

/// `Mook.Land` and `FallOnFace`: he bounces, lies for a second, and gets up.
#[test]
fn a_thrown_mook_bounces_and_gets_up_again() {
    let (mut app, mook) = ridden(0);
    app.world_mut()
        .resource_mut::<TerrainGrid>()
        .cells
        .iter_mut()
        .skip(1)
        .for_each(|row| row.fill(0));
    throw(&mut app, mook);
    let mut cells = vec![look(&app, mook).1];
    let mut time = 0;
    while app.world().get::<ThrownMook>(mook).is_some() {
        step_app(&mut app, PlayerInput::default());
        time += 1;
        assert!(time < 300, "he never gets up");
        let cell = look(&app, mook).1;
        if cells.last() != Some(&cell) {
            cells.push(cell);
        }
    }
    let in_rows = |rows: &[usize]| cells.iter().filter(|c| rows.contains(&c.1)).count();
    assert!(in_rows(&[8]) >= 3, "the somersault: {cells:?}");
    assert!(in_rows(&[5]) >= 5, "the tumble after the bounce: {cells:?}");
    assert!(cells.contains(&(25, 3)), "he lies: {cells:?}");
    assert!((90..200).contains(&time), "{time}");
    assert_eq!(app.world().get::<MookExtra>(mook).unwrap().hp, 1);
}

/// `Mook.Update`: 4 damage at more than 200 px/s.
#[test]
fn a_thrown_mook_knocks_an_enemy_down() {
    let (mut app, mook) = ridden(0);
    let victim = enemy(&mut app, MookKind::Regular, 60.0, -1.0);
    app.world_mut().get_mut::<Mook>(victim).unwrap().stun = 9.0;
    throw(&mut app, mook);
    run_for(&mut app, 0.6, PlayerInput::default());
    assert!(app.world().get_entity(victim).is_err(), "the victim lives");
    assert!(app.world().get_entity(mook).is_ok(), "he is unhurt");
}

/// Holds the melee button for 0.6 s. The speed of `mook` as he leaves the
/// hands, or `None` if he does not.
fn flies_after_holding(app: &mut App, mook: Entity) -> Option<Vec2> {
    step_app(app, melee());
    let held = PlayerInput {
        melee_just_pressed: false,
        ..melee()
    };
    for _ in 0..36 {
        step_app(app, held);
        let unit = app.world().get_entity(mook).ok()?;
        if let Some(mook) = unit.get::<Mook>()
            && mook.vel.x.abs() > 150.0
        {
            return Some(mook.vel);
        }
    }
    None
}

/// An enemy of `kind` who stands still.
fn dazed(app: &mut App, kind: MookKind, dx: f32) -> Entity {
    let mook = enemy(app, kind, dx, -dx.signum());
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 9.0;
    mook
}

/// `AnimateMeleeCommon` with a `nearbyMook`. `TheBrofessional.FindNearbyMook`
/// is empty.
#[test]
fn every_bro_throws_an_enemy_by_holding_the_melee_button() {
    for def in bro_defs::BROS {
        let mut app = hero_app(def.id);
        let mook = dazed(&mut app, MookKind::Regular, 12.0);
        let vel = flies_after_holding(&mut app, mook);
        assert_eq!(vel.is_some(), def.id != 29, "{}", def.name);
        let Some(vel) = vel else {
            continue;
        };
        let force = if def.id == 2 { 315.0 } else { 210.0 };
        assert!((vel.x - force).abs() < 25.0, "{}: {vel}", def.name);
        assert!(app.world().get::<ThrownMook>(mook).is_some());
        assert_eq!(app.world().get::<MookExtra>(mook).unwrap().hp, 1);
    }
}

/// `Unit.CanBeThrown`: nobody lifts the heavy ones.
#[test]
fn heavy_enemies_cannot_be_thrown() {
    use MookKind::*;
    for (kind, flies) in [
        (Regular, true),
        (Suicide, true),
        (RiotShield, true),
        (Scout, true),
        (Dog, true),
        (MegaDog, true),
        (Grenadier, true),
        (Bazooka, true),
        (Jetpack, true),
        (Skinless, true),
        (Undead, true),
        (HellDog, true),
        (UndeadBomber, true),
        (Warlock, true),
        (AlienFaceHugger, true),
        (AlienMosquito, true),
        (BigGuy, false),
        (HellBoomer, false),
        (AlienBrute, false),
        (AlienXenomorph, false),
    ] {
        let mut app = hero_app(0);
        let mook = dazed(&mut app, kind, 12.0);
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = 99;
        let vel = flies_after_holding(&mut app, mook);
        assert_eq!(vel.is_some(), flies, "{kind:?}");
    }
}

/// `Map.GetNearbyMook(30, 12, X - 12 * side, Y, side)`: the nearest one.
#[test]
fn the_hero_grabs_the_nearest_enemy_in_front_of_him() {
    for (dx, dy, grabbed) in [
        (17.0, 0.0, true),
        (19.0, 0.0, false),
        (-11.0, 0.0, true),
        (-13.0, 0.0, false),
        (8.0, 11.0, true),
        (8.0, 13.0, false),
    ] {
        for side in [1.0, -1.0] {
            let mut app = hero_app(0);
            face(&mut app, side);
            let mook = dazed(&mut app, MookKind::Regular, dx * side);
            let mut mook = app.world_mut().entity_mut(mook);
            mook.get_mut::<MookExtra>().unwrap().hp = 99;
            mook.get_mut::<Transform>().unwrap().translation.y += dy;
            let mook = mook.id();
            step_app(&mut app, melee());
            let near = buffs(&app).rider.near == Some(mook);
            assert_eq!(near, grabbed, "{dx} {dy} {side}");
        }
    }
    let mut app = hero_app(0);
    let far = dazed(&mut app, MookKind::Regular, 14.0);
    let near = dazed(&mut app, MookKind::Regular, 4.0);
    let heavy = dazed(&mut app, MookKind::BigGuy, 10.0);
    step_app(&mut app, melee());
    assert_eq!(buffs(&app).rider.near, Some(near), "{far} {heavy}");
}

/// The mook on his back comes first (`skinnedMookOnMyBack`).
#[test]
fn the_rider_is_thrown_before_the_enemy_in_front() {
    let (mut app, rider) = ridden(0);
    let mook = dazed(&mut app, MookKind::Regular, 12.0);
    throw(&mut app, rider);
    assert!(app.world().get::<ThrownMook>(mook).is_none());
}

/// A tap is an ordinary melee.
#[test]
fn a_tap_of_the_melee_button_throws_nobody() {
    let mut app = hero_app(0);
    let mook = dazed(&mut app, MookKind::Regular, 12.0);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = 99;
    step_app(&mut app, melee());
    for _ in 0..36 {
        step_app(&mut app, PlayerInput::default());
        assert!(app.world().get::<Mook>(mook).is_some());
        assert!(app.world().get::<ThrownMook>(mook).is_none());
    }
}

/// Rambro has just thrown an enemy of `kind` over an open floor.
fn thrown(kind: MookKind, hp: i32) -> (App, Entity) {
    let mut app = hero_app(0);
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    grid.cells.iter_mut().skip(1).for_each(|row| row.fill(0));
    let mook = dazed(&mut app, kind, 12.0);
    app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = hp;
    flies_after_holding(&mut app, mook).expect("he does not fly");
    (app, mook)
}

/// `MookSuicide.ThrowMook` lights the fuse; `MookSuicideUndead` has no such one.
#[test]
fn a_thrown_bomber_sparks() {
    use MookKind::*;
    for (kind, sparks) in [(Suicide, true), (UndeadBomber, false), (Regular, false)] {
        let (app, mook) = thrown(kind, 9);
        let mind = &app.world().get::<MookExtra>(mook).unwrap().mind;
        assert_eq!(mind.has_screamed(), sparks, "{kind:?}");
    }
}

/// `Mook.Land`: who has no cells for it does not fall on his face, but hops
/// and goes on.
#[test]
fn a_thrown_enemy_lands_as_his_kind_does() {
    use MookKind::*;
    for (kind, lies) in [
        (Regular, true),
        (Grenadier, true),
        (Bazooka, true),
        (Jetpack, true),
        (Undead, true),
        (Warlock, true),
        (RiotShield, false),
        (Scout, false),
        (Dog, false),
        (MegaDog, false),
        (HellDog, false),
        (AlienMosquito, false),
        (AlienFaceHugger, false),
    ] {
        let (mut app, mook) = thrown(kind, 99);
        let mut lay = false;
        let mut steps = 0;
        while app.world().get::<ThrownMook>(mook).is_some() {
            step_app(&mut app, PlayerInput::default());
            lay |= look(&app, mook).1 == (25, 3);
            steps += 1;
            assert!(steps < 300, "{kind:?} never gets up");
        }
        assert_eq!(lay, lies, "{kind:?}");
        assert!(app.world().get::<Mook>(mook).unwrap().alive);
    }
}

/// `AnimateBackSomersaultTumble`.
#[test]
fn the_aliens_tumble_with_cells_of_their_own() {
    use MookKind::*;
    for (kind, row, cols) in [(Regular, 5, 9..19), (AlienMosquito, 6, 10..23)] {
        let (mut app, mook) = thrown(kind, 99);
        let mut tumbled = vec![];
        for _ in 0..60 {
            step_app(&mut app, PlayerInput::default());
            let (_, (col, at), _) = look(&app, mook);
            if app.world().get::<ThrownMook>(mook).is_some() && at == row {
                tumbled.push(col);
            }
        }
        assert!(tumbled.len() > 3, "{kind:?}: {tumbled:?}");
        assert!(tumbled.iter().all(|col| cols.contains(col)), "{tumbled:?}");
    }
}

/// `Mook.ThrowMook` and `BackSomersault`: he loses his shield, his canopy, and
/// the wish to dance.
#[test]
fn a_thrown_enemy_loses_his_shield_and_his_parachute() {
    let mut app = hero_app(0);
    let mook = dazed(&mut app, MookKind::RiotShield, 12.0);
    let canopy = app.world_mut().spawn_empty().id();
    let mut extra = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
    extra.hp = 99;
    extra.has_shield = true;
    extra.parachute = Some(canopy);
    extra.dance = 9.0;
    flies_after_holding(&mut app, mook).unwrap();
    let extra = app.world().get::<MookExtra>(mook).unwrap();
    assert!(!extra.has_shield && extra.parachute.is_none());
    assert_eq!(extra.dance, 0.0);
    assert!(app.world().get_entity(canopy).is_err());
}

/// `Mook.DamageSelfOnMookCollision`: 4 damage. `SkinnedMook` takes none.
#[test]
fn a_thrown_enemy_is_hurt_by_the_one_he_hits() {
    let (mut app, mook) = thrown(MookKind::Regular, 9);
    let at = look(&app, mook).0.x - player_state(&mut app).0.x + 40.0;
    let victim = dazed(&mut app, MookKind::Regular, at);
    app.world_mut().get_mut::<MookExtra>(victim).unwrap().hp = 9;
    run_for(&mut app, 0.6, PlayerInput::default());
    for (who, mook) in [("the thrown", mook), ("the victim", victim)] {
        assert_eq!(app.world().get::<MookExtra>(mook).unwrap().hp, 5, "{who}");
    }
}

/// `Mook.FallDamage`: 5 damage at more than 350 px/s.
#[test]
fn a_deep_fall_hurts_a_thrown_enemy() {
    for (kind, height, left) in [
        (MookKind::Regular, 0.0, 9),
        (MookKind::Regular, 60.0, 4),
        (MookKind::Skinless, 60.0, 9),
    ] {
        let (mut app, mook) = thrown(kind, 9);
        let mut tf = app.world_mut().get_mut::<Transform>(mook).unwrap();
        tf.translation.y += height;
        run_for(&mut app, 1.0, PlayerInput::default());
        let hp = app.world().get::<MookExtra>(mook).unwrap().hp;
        assert_eq!(hp, left, "{kind:?} {height}");
    }
}

/// `catchFriendlyBullets`: until 1.15 s after his fall.
#[test]
fn the_enemies_shoot_the_one_who_was_thrown() {
    let shoot = |app: &mut App, mook: Entity| {
        // From the front: the hero stands behind him.
        let at = look(app, mook).0 + Vec2::new(24.0, 8.0);
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::new(-600.0, 0.0),
                life: 0.05,
            },
            Sprite::default(),
            Transform::from_xyz(at.x, at.y, 0.0),
        ));
        run_for(app, 0.1, PlayerInput::default());
        app.world().get_entity(mook).is_err()
    };
    let (mut app, mook) = thrown(MookKind::Regular, 1);
    assert!(shoot(&mut app, mook), "in flight");
    let (mut app, mook) = thrown(MookKind::Regular, 1);
    run_for(&mut app, 3.0, PlayerInput::default());
    assert!(!shoot(&mut app, mook), "long after it");
}

/// `Map.KnockMooks` below 200 px/s: no damage, but a somersault. The heavy ones
/// and the face hugger stay on their feet.
#[test]
fn an_enemy_knocked_over_by_a_thrown_one_somersaults() {
    use MookKind::*;
    for (kind, tumbles) in [
        (Regular, true),
        (RiotShield, true),
        (Scout, true),
        (BigGuy, false),
        (AlienFaceHugger, false),
    ] {
        let (mut app, mook) = thrown(Regular, 9);
        app.world_mut().get_mut::<Mook>(mook).unwrap().vel = Vec2::new(180.0, 60.0);
        let dx = look(&app, mook).0.x - player_state(&mut app).0.x + 20.0;
        let victim = dazed(&mut app, kind, dx);
        let mut extra = app.world_mut().get_mut::<MookExtra>(victim).unwrap();
        extra.hp = 9;
        extra.has_shield = kind == RiotShield;
        let mut flew = false;
        for _ in 0..12 {
            step_app(&mut app, PlayerInput::default());
            flew |= app.world().get::<ThrownMook>(victim).is_some()
                && look(&app, victim).1.1 == 5
                && app.world().get::<Mook>(victim).unwrap().vel.x > 60.0;
        }
        assert_eq!(flew, tumbles, "{kind:?}");
        let extra = app.world().get::<MookExtra>(victim).unwrap();
        assert_eq!((extra.hp, extra.has_shield), (9, false), "{kind:?}");
    }
}

/// `MookDog.RunFiring` hits one unit. From behind that is the rider.
#[test]
fn enemies_bite_the_rider_from_behind() {
    use MookKind::*;
    for (kind, dx, rider_dies) in [
        (Dog, -18.0, true),
        (AlienXenomorph, -24.0, true),
        (Regular, -18.0, false),
        (Dog, -30.0, false),
        (Dog, 13.0, false),
    ] {
        let (mut app, rider) = ridden(0);
        let foe = enemy(&mut app, kind, dx, -dx.signum());
        let mut extra = app.world_mut().get_mut::<MookExtra>(foe).unwrap();
        extra.hp = 99;
        if kind == Dog {
            let bites = Acting::new(vec![Order::Fire(1.0)]);
            app.world_mut().entity_mut(foe).insert(bites);
        }
        if kind == AlienXenomorph {
            // [`crate::alien_ai::run_climbers`].
            let mut led = Led::new(Vec2::ZERO, 0.0, 0.0);
            (led.keys, led.bites) = (Some(default()), true);
            step_app(&mut app, PlayerInput::default());
            app.world_mut().entity_mut(foe).insert(led);
        }
        step_app(&mut app, PlayerInput::default());
        step_app(&mut app, PlayerInput::default());
        let dies = app.world().get_entity(rider).is_err();
        assert_eq!(dies, rider_dies, "{kind:?} {dx}");
        assert_eq!(hero_is_dead(&mut app), dx > 0.0, "{kind:?} {dx}");
    }
}

/// `MookDog.RunFiring` with `firingPlayerNum`.
#[test]
fn a_blind_dog_does_not_bite_the_rider() {
    let (mut app, rider) = ridden(0);
    let dog = enemy(&mut app, MookKind::Dog, -18.0, 1.0);
    app.world_mut().get_mut::<MookExtra>(dog).unwrap().blind = 9.0;
    let bites = Acting::new(vec![Order::Fire(1.0)]);
    app.world_mut().entity_mut(dog).insert(bites);
    step_app(&mut app, PlayerInput::default());
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get_entity(rider).is_ok());
}

/// Of the enemies on foot only the dogs and the aliens hurt him by touch: the
/// hero can come near enough to throw the others.
#[test]
fn ordinary_enemies_do_not_strike_the_hero() {
    use MookKind::*;
    for kind in [Regular, RiotShield, Grenadier, Bazooka, Undead, Warlock] {
        let mut app = hero_app(0);
        let foe = enemy(&mut app, kind, 12.0, -1.0);
        app.world_mut().get_mut::<Mook>(foe).unwrap().fire_timer = 9.0;
        run_for(&mut app, 0.5, PlayerInput::default());
        assert!(!hero_is_dead(&mut app), "{kind:?}");
    }
}

fn satchels(app: &mut App) -> Vec<(Option<Entity>, Vec2)> {
    let world = app.world_mut();
    world
        .query::<(&SachelPackSticky, &Transform)>()
        .iter(world)
        .map(|(sticky, tf)| (sticky.stuck_unit, tf.translation.truncate()))
        .collect()
}

/// `McBrover.ThrowBackMook` and `BroGummer.ThrowBackMook`.
#[test]
fn a_satchel_flies_with_the_mook_whom_they_throw() {
    for (id, sticks) in [(0, false), (5, true), (37, true)] {
        for on_back in [true, false] {
            let (mut app, mook) = if on_back {
                ridden(id)
            } else {
                let mut app = hero_app(id);
                let mook = dazed(&mut app, MookKind::Regular, 12.0);
                (app, mook)
            };
            app.world_mut().get_mut::<MookExtra>(mook).unwrap().hp = 20;
            throw(&mut app, mook);
            for _ in 0..10 {
                let feet = look(&app, mook).0;
                step_app(&mut app, PlayerInput::default());
                let expected = [(Some(mook), feet + Vec2::new(0.0, 10.0))];
                let expected = &expected[..usize::from(sticks)];
                assert_eq!(satchels(&mut app), expected, "{id} {on_back}");
            }
            run_for(&mut app, 1.0, PlayerInput::default());
            assert!(satchels(&mut app).is_empty());
            let lives = app.world().get_entity(mook).is_ok();
            assert_eq!(lives, !sticks, "{id} {on_back}");
        }
    }
}

/// `SachelPack.TryStickToUnit(mook, stickToDeadUnit: true)`.
#[test]
fn the_satchel_stays_on_the_body_of_the_thrown_mook() {
    let mut app = hero_app(5);
    let mook = dazed(&mut app, MookKind::Regular, 12.0);
    throw(&mut app, mook);
    step_app(&mut app, PlayerInput::default());
    let at = look(&app, mook).0 + Vec2::new(0.0, SPRITE_OFFSET_Y);
    app.world_mut().write_message(Explosion {
        pos: at,
        radius: 12.0,
        damage: 9,
        units: UnitBlast::new(16.0, 12.0, 200.0, 300.0),
        ..default()
    });
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get_entity(mook).is_err());
    let world = app.world_mut();
    let mut bodies = world.query_filtered::<Entity, With<crate::doodads::MookCorpse>>();
    let body = bodies.single(world).unwrap();
    for _ in 0..10 {
        let at = look(&app, body).0;
        step_app(&mut app, PlayerInput::default());
        assert_eq!(
            satchels(&mut app),
            [(Some(body), at + Vec2::new(0.0, 10.0))]
        );
    }
}

/// `BroGummer.PerformPunchAttack`: he plants it at the strike, and not when he
/// throws the enemy instead.
#[test]
fn burt_plants_his_satchel_when_the_punch_strikes() {
    let mut app = hero_app(37);
    let mook = dazed(&mut app, MookKind::Regular, 12.0);
    let mut press = melee();
    press.melee_held = false;
    step_app(&mut app, press);
    let mut steps = 1;
    while satchels(&mut app).is_empty() {
        step_app(&mut app, PlayerInput::default());
        steps += 1;
        assert!(steps < 30, "no satchel");
    }
    assert_eq!(satchels(&mut app)[0].0, Some(mook));
    assert_eq!(buffs(&app).punch.frame, 3, "after {steps} steps");
}
