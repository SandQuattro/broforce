//! How enemies bleed, fall and fly apart (`TestVanDammeAnim.Damage`, `Death`,
//! `Gib`).

use super::hanging::hall;
use super::*;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, ThrownMook, spawn_mook_corpse,
    spawn_mook_entity,
};
use crate::gore::{BloodDrop, FlyingPart, burst_bodies, fly_drops, fly_parts, spawn_gore};
use crate::player::bros::spawn_strike;
use crate::undead_bomber::burn_fuses;
use crate::vfx::{AnimatedVfx, VfxEvent, VfxSprites};

const FLOOR: f32 = 8.0;

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

/// A dead `kind` with his feet at `feet`.
fn body(app: &mut App, kind: MookKind, feet: Vec2) -> Entity {
    let at = feet + Vec2::new(0.0, kind.frame_dims().2);
    let world = app.world_mut();
    let sprites = world.resource::<DoodadSprites>().clone();
    let commands = &mut world.commands();
    let body = spawn_mook_corpse(commands, Some(&sprites), at, Vec2::ZERO, 1.0, kind, Some(0));
    world.flush();
    body.unwrap()
}

/// The column and the row of the picture of `entity`, and the height of its feet.
fn look(app: &App, entity: Entity, kind: MookKind) -> ((f32, f32), f32) {
    let rect = app.world().get::<Sprite>(entity).unwrap().rect.unwrap();
    let (w, h, offset) = kind.frame_dims();
    assert_eq!(rect.size(), Vec2::new(w, h), "{kind:?}");
    let y = app.world().get::<Transform>(entity).unwrap().translation.y;
    ((rect.min.x / w, rect.min.y / h), y - offset)
}

/// `BroforceObject.health` of the prefabs.
#[test]
fn enemies_have_the_health_of_the_original() {
    use MookKind::*;
    for (kind, health) in [
        (Regular, 3),
        (Suicide, 3),
        (RiotShield, 3),
        (BigGuy, 25),
        (Dog, 1),
        (Grenadier, 15),
        (Bazooka, 4),
        (AlienFaceHugger, 1),
        (AlienXenomorph, 5),
        (AlienBrute, 100),
    ] {
        let mut world = World::new();
        let commands = &mut world.commands();
        let sprites = DoodadSprites::default();
        let mook = spawn_mook_entity(commands, &sprites, Vec2::ZERO, kind, false, false);
        world.flush();
        assert_eq!(world.get::<MookExtra>(mook).unwrap().hp, health, "{kind:?}");
    }
}

/// Every enemy falls and lies in the cells of his own sheet.
#[test]
fn a_body_keeps_the_look_of_the_enemy() {
    use MookKind::*;
    let mut images = Assets::<Image>::default();
    let mut image = || images.add(Image::default());
    let sprites = DoodadSprites {
        mook_body: image(),
        mook_suicide: image(),
        mook_big: image(),
        mook_dog: image(),
        alien_xenomorph: image(),
        ..default()
    };
    for (kind, sheet) in [
        (Regular, &sprites.mook_body),
        (RiotShield, &sprites.mook_body),
        (Suicide, &sprites.mook_suicide),
        (BigGuy, &sprites.mook_big),
        (Dog, &sprites.mook_dog),
        (AlienXenomorph, &sprites.alien_xenomorph),
    ] {
        let mut app = hall(0, None);
        app.insert_resource(sprites.clone());
        let body = body(&mut app, kind, Vec2::new(200.0, 40.0));
        assert_eq!(&app.world().get::<Sprite>(body).unwrap().image, sheet);
        assert_eq!(look(&app, body, kind), ((4.0, 0.0), 40.0), "{kind:?}");
        wait(&mut app, 2.0);
        assert_eq!(look(&app, body, kind), ((5.0, 0.0), FLOOR), "{kind:?}");
    }
}

/// `AlienBrute.AnimateFallingDeath` and `AnimateActualDeath`.
#[test]
fn a_dead_brute_topples() {
    let mut app = hall(0, None);
    let kind = MookKind::AlienBrute;
    let body = body(&mut app, kind, Vec2::new(200.0, 40.0));
    let mut cells = vec![];
    for _ in 0..90 {
        cells.push(look(&app, body, kind).0);
        step_app(&mut app, PlayerInput::default());
    }
    cells.dedup();
    let falls = (0..5).map(|col| (col as f32, 6.0));
    let lies = (2..9).map(|col| (col as f32, 0.0));
    assert_eq!(cells, Vec::from_iter(falls.chain(lies)));
}

/// `Mook.FallDamage` takes nothing from the dead.
#[test]
fn a_fall_does_not_burst_a_body() {
    let mut app = hall(0, None);
    let body = body(&mut app, MookKind::Regular, Vec2::new(200.0, 150.0));
    let mut fastest = 0.0_f32;
    for _ in 0..180 {
        step_app(&mut app, PlayerInput::default());
        let corpse = app.world().get::<MookCorpse>(body).expect("it is whole");
        fastest = fastest.min(corpse.vel.y);
    }
    assert!(fastest < -380.0, "{fastest}");
    assert_eq!(look(&app, body, MookKind::Regular), ((5.0, 0.0), FLOOR));
}

/// `hall` with the systems of `gore.rs`.
fn slaughterhouse() -> App {
    let mut app = hall(0, None);
    app.init_resource::<VfxSprites>();
    app.add_systems(
        Update,
        (burst_bodies, spawn_gore, fly_parts, fly_drops)
            .chain()
            .after(crate::doodads::apply_explosions),
    );
    app
}

fn parts(app: &mut App) -> Vec<(Vec2, Vec2)> {
    let world = app.world_mut();
    let mut parts = world.query::<(&FlyingPart, &Transform)>();
    let parts = parts.iter(world);
    parts
        .map(|(p, tf)| (tf.translation.truncate(), p.vel))
        .collect()
}

/// The sizes of the drops in the air.
fn drops(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut drops = world.query_filtered::<&Sprite, With<BloodDrop>>();
    let drops = drops.iter(world);
    drops.map(|sprite| sprite.custom_size.unwrap().x).collect()
}

fn send(app: &mut App, event: VfxEvent) {
    app.world_mut().write_message(event);
    step_app(app, PlayerInput::default());
}

/// `EffectsController.CreateGibs`: every part begins at its place in the body
/// and flies away from the feet.
#[test]
fn an_enemy_flies_apart_into_the_parts_of_his_body() {
    let mut app = slaughterhouse();
    let feet = Vec2::new(150.0, 40.0);
    let gibs = |crushed| VfxEvent::Gibs {
        kind: MookKind::Regular,
        headless: false,
        feet,
        vel: Vec2::new(200.0, 80.0),
        crushed,
    };
    send(&mut app, gibs(false));
    let flying = parts(&mut app);
    assert_eq!(flying.len(), 6);
    let head = Vec2::new(-1.0, 17.0);
    let (at, vel) = flying[2];
    assert!((at - feet - head).length() < 4.0, "{at}");
    // 100 px/s for every 16 px from the feet, and a quarter of the blow.
    let least = head / 16.0 * 80.0 + Vec2::new(50.0, 80.0);
    let gravity = 500.0 / 60.0;
    assert!((least.x - 3.0..least.x + 3.0).contains(&vel.x), "{vel}");
    assert!(
        (least.y - gravity..least.y + 45.0).contains(&vel.y),
        "{vel}"
    );

    let bled = drops(&mut app).len();
    wait(&mut app, 0.4);
    assert!(drops(&mut app).len() > bled, "they leave a trail");
    let mut time = 0.4;
    while !parts(&mut app).is_empty() {
        let above = |(at, _): &(Vec2, Vec2)| at.y >= FLOOR;
        assert!(parts(&mut app).iter().all(above));
        wait(&mut app, 0.1);
        time += 0.1;
    }
    assert!((1.0..6.5).contains(&time), "{time}");

    // A crush throws them sideways, with four splashes of 80 / 4 drops.
    send(&mut app, gibs(true));
    let (_, vel) = parts(&mut app)[2];
    assert!((85.0..95.0).contains(&vel.x), "{vel}");
    assert!(drops(&mut app).len() >= 4 * (6 + 11 + 11));
}

/// `MookDog.megaDogGibs`.
#[test]
fn a_mega_dog_has_parts_of_his_own() {
    let mut app = slaughterhouse();
    let gibs = VfxEvent::Gibs {
        kind: MookKind::MegaDog,
        headless: false,
        feet: Vec2::new(150.0, 40.0),
        vel: Vec2::ZERO,
        crushed: false,
    };
    send(&mut app, gibs);
    assert_eq!(parts(&mut app).len(), 11);
}

/// `CreateBloodParticles`: a third are big, and a half and one more are small
/// and tiny each.
#[test]
fn blood_is_made_of_drops_of_three_sizes() {
    let blood = |kind| VfxEvent::Blood {
        kind,
        pos: Vec2::new(150.0, 60.0),
        count: 10,
        force: 60.0,
        vel: Vec2::ZERO,
    };
    let mut app = slaughterhouse();
    send(&mut app, blood(MookKind::Regular));
    let mut sizes = drops(&mut app);
    sizes.sort_by(f32::total_cmp);
    let count = |range: std::ops::RangeInclusive<f32>| {
        let of_size = sizes.iter().filter(|size| range.contains(size));
        of_size.count()
    };
    assert_eq!(count(3.5..=4.2), 3);
    assert_eq!(count(2.0..=2.5), 6);
    assert_eq!(count(1.0..=1.999), 6);
    wait(&mut app, 0.2);
    assert!(drops(&mut app).len() > 15, "the big ones leave a trail");
    wait(&mut app, 5.0);
    assert_eq!(drops(&mut app).len(), 0);

    // `BloodColor.Green` of the aliens.
    send(&mut app, blood(MookKind::AlienXenomorph));
    let world = app.world_mut();
    let mut all = world.query_filtered::<&Sprite, With<BloodDrop>>();
    let small = all.iter(world).filter(|s| s.custom_size.unwrap().x < 3.0);
    let colors = small.map(|s| s.color.to_srgba());
    assert!(colors.into_iter().all(|c| c.green > c.red));
}

/// `CreateBloodGushEffect`: a splash on the side of the shooter, a spurt, and
/// 3 to 5 drops that fly back, if it comes out of a unit.
#[test]
fn a_gush_of_blood_flies_back_to_the_shooter() {
    for (side, is_wound) in [(-1.0, true), (1.0, true), (1.0, false)] {
        let mut app = slaughterhouse();
        send(
            &mut app,
            VfxEvent::BloodGush {
                kind: MookKind::Regular,
                pos: Vec2::new(150.0, 30.0),
                vel: Vec2::new(side * 300.0, 0.0),
                is_wound,
            },
        );
        let world = app.world_mut();
        let mut sprays = world.query::<(&AnimatedVfx, &Transform, &Sprite)>();
        let mut frames = vec![];
        for (spray, tf, sprite) in sprays.iter(world) {
            frames.push(spray.frames);
            assert!((tf.translation.x - 150.0) * side < -10.0);
            assert_eq!(sprite.flip_x, side < 0.0);
        }
        frames.sort();
        assert_eq!(frames, [7, 16]);
        let count = drops(&mut app).len();
        assert!((if is_wound { 3..=5 } else { 0..=0 }).contains(&count));
    }
}

/// `gibThreshold`: a body with less than -10 flies apart.
#[test]
fn a_body_without_enough_health_flies_apart() {
    use MookKind::*;
    for (kind, hp, bursts) in [
        (Regular, -10, false),
        (Regular, -11, true),
        (BigGuy, -11, true),
        (Undead, -11, true),
        // `canGib`.
        (AlienBrute, -99, false),
        // They have a burst of their own.
        (HellBoomer, -11, false),
    ] {
        let mut app = slaughterhouse();
        let body = body(&mut app, kind, Vec2::new(200.0, FLOOR));
        app.world_mut().get_mut::<MookCorpse>(body).unwrap().hp = hp;
        step_app(&mut app, PlayerInput::default());
        let is_there = app.world().get_entity(body).is_ok();
        assert_eq!(is_there, !bursts, "{kind:?} {hp}");
        assert_eq!(!parts(&mut app).is_empty(), bursts, "{kind:?} {hp}");
    }
}

fn shoot(app: &mut App, at: Vec2, damage: i32, pierce_left: i32) {
    let def = bro_defs::ProjectileDef {
        damage,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 0.6,
        anim_time: 0.0,
        def,
        pierce_left,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation(at.extend(0.0));
    app.world_mut().spawn((bullet, Sprite::default(), tf));
    step_app(app, PlayerInput::default());
}

fn strike(app: &mut App, at: Vec2, damage: i32) {
    let commands = &mut app.world_mut().commands();
    let (half, force) = (Vec2::splat(12.0), Vec2::new(100.0, 0.0));
    spawn_strike(commands, "", at, half, damage, 9, force);
    step_app(app, PlayerInput::default());
}

/// An enemy at `SPOT` who does nothing.
fn enemy(app: &mut App, hp: i32) -> Entity {
    let mook = spawn_mook(app, SPOT, hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

/// The health and the speed of the only body, and where its feet are.
fn corpse(app: &mut App) -> Option<(i32, Vec2, Vec2)> {
    let world = app.world_mut();
    let mut bodies = world.query::<(&MookCorpse, &Transform)>();
    let (body, tf) = bodies.single(world).ok()?;
    Some((body.hp, body.vel, body.feet(tf)))
}

/// The blood that the last hits have asked for: a gush, or the count of drops.
fn blood(app: &mut App) -> Vec<Option<u8>> {
    let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
    let events = events.drain().filter_map(|event| match event {
        VfxEvent::BloodGush { .. } => Some(None),
        VfxEvent::Blood { count, .. } => Some(Some(count)),
        VfxEvent::BloodBurst { .. } => panic!("the invented blood"),
        _ => None,
    });
    events.collect()
}

const SPOT: Vec2 = Vec2::new(150.0, FLOOR);
const BREAST: Vec2 = Vec2::new(-10.0, 8.0);

/// `Map.HitUnits` hits the dead as well, and `Death` gives them 0.3 of the
/// speed.
#[test]
fn bullets_tear_a_body_apart() {
    let mut app = slaughterhouse();
    body(&mut app, MookKind::Regular, SPOT);
    wait(&mut app, 0.5);
    let mut feet = SPOT;
    for left in [-4, -8] {
        shoot(&mut app, feet + BREAST, 4, 1);
        let (hp, vel, _) = corpse(&mut app).unwrap();
        assert_eq!((hp, vel.x), (left, 90.0));
        assert!((20.0..80.0).contains(&vel.y), "{vel}");
        assert!(bullets(&mut app).is_empty(), "the body stops it");
        wait(&mut app, 0.5);
        let from = feet.x;
        feet = corpse(&mut app).unwrap().2;
        assert!((10.0..30.0).contains(&(feet.x - from)), "{feet}");
    }
    shoot(&mut app, feet + BREAST, 4, 1);
    assert_eq!(corpse(&mut app), None);
    assert_eq!(parts(&mut app).len(), 6);
}

#[test]
fn a_shot_enemy_falls_with_a_part_of_the_speed_of_the_bullet() {
    for pierce_left in [1, 9] {
        let mut app = slaughterhouse();
        let mook = enemy(&mut app, 3);
        shoot(&mut app, SPOT + BREAST, 2, pierce_left);
        assert_eq!(app.world().get::<MookExtra>(mook).unwrap().hp, 1);
        wait(&mut app, 0.5);
        shoot(&mut app, SPOT + BREAST, 2, pierce_left);
        let (hp, vel, _) = corpse(&mut app).unwrap();
        assert_eq!((hp, vel.x), (-1, 90.0));
        wait(&mut app, 0.5);
        // The bullet that has killed him leaves his body alone.
        assert_eq!(corpse(&mut app).unwrap().0, -1, "{pierce_left}");
    }
}

/// The box of a swing lives for several frames, and hits an enemy once.
#[test]
fn a_swing_does_not_hit_the_body_it_has_made() {
    let mut app = slaughterhouse();
    enemy(&mut app, 3);
    for _ in 0..4 {
        strike(&mut app, SPOT + BREAST, 4);
    }
    assert_eq!(corpse(&mut app).unwrap().0, -1);
    wait(&mut app, 0.5);
    let feet = corpse(&mut app).unwrap().2;
    strike(&mut app, feet + BREAST, 4);
    assert_eq!(corpse(&mut app).unwrap().0, -5, "the next one does");
}

/// `TestVanDammeAnim.Damage`: bullets draw a gush, blades 4 or 20 drops, and
/// `Death` 10 more.
#[test]
fn every_hit_draws_its_own_blood() {
    let mut app = slaughterhouse();
    enemy(&mut app, 10);
    let mut blows = vec![];
    for (is_blade, damage) in [(false, 1), (true, 1), (true, 6), (false, 2)] {
        if is_blade {
            strike(&mut app, SPOT + BREAST, damage);
        } else {
            shoot(&mut app, SPOT + BREAST, damage, 1);
        }
        blows.push(blood(&mut app));
    }
    assert_eq!(blows[0], [None]);
    assert_eq!(blows[1], [Some(4)]);
    assert_eq!(blows[2], [Some(20)]);
    assert_eq!(blows[3], [None, Some(10)]);
    wait(&mut app, 0.5);
    let feet = corpse(&mut app).unwrap().2;
    shoot(&mut app, feet + BREAST, 1, 1);
    assert_eq!(blood(&mut app), [None, Some(10)], "from the dead as well");
}

/// A blast of 40 px whose middle is `dx` px to the left of `SPOT`.
fn blast(app: &mut App, dx: f32, damage: i32) {
    app.world_mut().write_message(Explosion {
        pos: SPOT + Vec2::new(-dx, 7.0),
        radius: 40.0,
        damage,
        units: UnitBlast::new(52.0, 40.0, 200.0, 300.0),
        ..default()
    });
    step_app(app, PlayerInput::default());
}

/// `Map.ExplodeUnits` deals damage, and does not kill everyone.
#[test]
fn a_blast_takes_health_from_the_enemies() {
    use MookKind::*;
    for (kind, damage, left) in [
        (Regular, 2, 1),
        (Regular, 13, -10),
        (Grenadier, 13, 2),
        (BigGuy, 13, 12),
        (AlienBrute, 20, 80),
    ] {
        let mut app = slaughterhouse();
        let mook = enemy(&mut app, kind.health());
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().kind = kind;
        blast(&mut app, 25.0, damage);
        if left > 0 {
            assert_eq!(app.world().get::<MookExtra>(mook).unwrap().hp, left);
            let tumbles = app.world().get::<ThrownMook>(mook).is_some();
            // `canBackSomersault`.
            assert_eq!(tumbles, matches!(kind, Regular | Grenadier), "{kind:?}");
            continue;
        }
        let (hp, vel, _) = corpse(&mut app).unwrap();
        assert_eq!(hp, left);
        assert_eq!(blood(&mut app), [Some(10)]);
        // 0.3 of 200 px/s away from the blast, and of 300 px/s up.
        assert!((50.0..=60.0).contains(&vel.x), "{vel}");
        assert!((100.0..170.0).contains(&vel.y), "{vel}");
        blast(&mut app, 25.0, 1);
        assert_eq!(corpse(&mut app), None);
        // The parts take a quarter of the whole force.
        let fastest = |app: &mut App| {
            let ways = parts(app).into_iter().map(|(_, vel)| vel.y);
            ways.fold(f32::MIN, f32::max)
        };
        assert!(fastest(&mut app) > 200.0);
    }
}

/// Outside `killRange` it only knocks the living and the dead.
#[test]
fn the_edge_of_a_blast_only_knocks() {
    let mut app = slaughterhouse();
    let mook = enemy(&mut app, 3);
    blast(&mut app, 48.0, 13);
    let world = app.world();
    assert_eq!(world.get::<MookExtra>(mook).unwrap().hp, 3);
    assert!(world.get::<ThrownMook>(mook).is_some());
    let vel = world.get::<Mook>(mook).unwrap().vel;
    assert!(vel.x > 100.0 && (250.0..=400.0).contains(&vel.y), "{vel}");

    let mut app = slaughterhouse();
    body(&mut app, MookKind::Regular, SPOT);
    blast(&mut app, 48.0, 13);
    let (hp, vel, _) = corpse(&mut app).unwrap();
    assert!(hp == 0 && vel.x > 100.0, "{hp} {vel}");
}

/// `MookRiotShield.Damage`.
#[test]
fn a_shield_takes_a_blast_from_the_front() {
    for facing in [-1.0, 1.0] {
        let mut app = slaughterhouse();
        let mook = enemy(&mut app, 3);
        app.world_mut().get_mut::<Mook>(mook).unwrap().facing = facing;
        let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
        (ex.kind, ex.has_shield) = (MookKind::RiotShield, true);
        blast(&mut app, 25.0, 13);
        let ex = app.world().get::<MookExtra>(mook);
        let state = ex.map(|ex| (ex.hp, ex.has_shield));
        // He looks at the blast, or away from it.
        let left = (facing < 0.0).then_some((3, false));
        assert_eq!(state, left);
    }
}

/// `FallDamage` of `Mook` and `MookBigGuy`: 5 and 30 damage when landing faster than 350 px/s.
#[test]
fn a_deadly_fall_leaves_a_body() {
    for (kind, left) in [(MookKind::Regular, -2), (MookKind::BigGuy, -5)] {
        let mut app = slaughterhouse();
        let mook = enemy(&mut app, kind.health());
        let mut m = app.world_mut().get_mut::<Mook>(mook).unwrap();
        m.grounded = false;
        m.vel = Vec2::new(0.0, -380.0);
        let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
        (ex.kind, ex.was_grounded, ex.fall_start_y) = (kind, false, 400.0);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(corpse(&mut app).unwrap().0, left, "{kind:?}");
        assert_eq!(blood(&mut app), [Some(10)]);
        wait(&mut app, 1.0);
        assert_eq!(corpse(&mut app).unwrap().2.y, FLOOR, "{kind:?}");
    }
}

#[test]
fn a_burnt_enemy_leaves_a_body() {
    let mut app = slaughterhouse();
    let mook = enemy(&mut app, 3);
    let mut ex = app.world_mut().get_mut::<MookExtra>(mook).unwrap();
    (ex.burning, ex.burn_damage) = (0.01, 4);
    step_app(&mut app, PlayerInput::default());
    assert_eq!(corpse(&mut app).unwrap().0, -1);
    assert_eq!(blood(&mut app), [Some(10)]);
}

/// `MookSuicide.MakeEffects` ends with `Gib`.
#[test]
fn a_bomber_flies_apart_in_his_own_blast() {
    let shot: fn(&mut App, Entity) = |app, _| {
        shoot(app, SPOT + BREAST, 3, 1);
        assert!(corpse(app).is_some());
        wait(app, 0.72);
    };
    let burnt: fn(&mut App, Entity) = |app, mook| {
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().burning = 0.01;
        step_app(app, PlayerInput::default());
    };
    for end in [shot, burnt] {
        let mut app = slaughterhouse();
        app.add_systems(Update, burn_fuses.before(spawn_gore));
        let mook = enemy(&mut app, 3);
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().kind = MookKind::Suicide;
        end(&mut app, mook);
        assert_eq!(corpse(&mut app), None);
        assert_eq!(parts(&mut app).len(), 6);
    }
}
