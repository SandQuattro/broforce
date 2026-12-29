//! Head shots (`Map.HitUnits`, `HeadShot`, `AnimateDecapitated`).

use super::hanging::hall;
use super::*;
use crate::beheading::{HeadlessSprites, run_headless};
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookGun, MookKind, ThrownMook, spawn_mook_entity,
    update_thrown_mooks,
};
use crate::gore::{FlyingPart, burst_bodies, spawn_gore};
use crate::player::bros::spawn_strike;
use crate::undead_bomber::burn_fuses;
use crate::vfx::VfxSprites;

const SPOT: Vec2 = Vec2::new(150.0, 8.0);

/// `hall` with an enemy at `SPOT`, whose sheets differ from one another.
fn range(kind: MookKind) -> (App, Entity) {
    let mut app = hall(0, None);
    app.init_resource::<VfxSprites>();
    app.add_systems(
        Update,
        (update_thrown_mooks, run_headless)
            .chain()
            .after(crate::doodads::update_mooks)
            .before(update_bullets),
    );
    let gore = (burst_bodies, spawn_gore).chain();
    app.add_systems(Update, gore.after(crate::doodads::apply_explosions));
    let mut images = Assets::<Image>::default();
    let mut image = || images.add(Image::default());
    let sprites = DoodadSprites {
        mook_body: image(),
        mook_bazooka: image(),
        mook_jetpack: image(),
        mook_suicide: image(),
        mook_big: image(),
        hell_brute: image(),
        mook_grenadier: image(),
        mook_undead: image(),
        mook_skinless: image(),
        headless: HeadlessSprites {
            trooper: image(),
            jetpack: image(),
            bomber: image(),
            big_guy: image(),
            hell_brute: image(),
            grenadier: image(),
            undead: image(),
        },
        ..default()
    };
    let commands = &mut app.world_mut().commands();
    let mook = spawn_mook_entity(commands, &sprites, SPOT, kind, false, false);
    app.insert_resource(sprites);
    app.world_mut().flush();
    (app, mook)
}

/// A bullet flies past `SPOT` at this height over the ground, from the left.
fn shoot(app: &mut App, class: &'static str, damage: i32, height: f32) {
    let def = bro_defs::ProjectileDef {
        class,
        damage,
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
    let tf = Transform::from_translation((SPOT + Vec2::new(-4.0, height)).extend(0.0));
    app.world_mut().spawn((bullet, Sprite::default(), tf));
    step_app(app, PlayerInput::default());
}

/// The health of an enemy who has his head, or `None`.
fn whole(app: &App, mook: Entity) -> Option<i32> {
    let ex = app.world().get::<MookExtra>(mook)?;
    ex.headless.is_none().then_some(ex.hp)
}

fn runs_headless(app: &App, mook: Entity) -> bool {
    let ex = app.world().get::<MookExtra>(mook);
    ex.is_some_and(|ex| ex.headless.is_some())
}

/// The sheet of an enemy or of a body.
fn sheet(app: &App, entity: Entity) -> Handle<Image> {
    app.world().get::<Sprite>(entity).unwrap().image.clone()
}

fn corpse(app: &mut App) -> Option<Entity> {
    let world = app.world_mut();
    let mut bodies = world.query_filtered::<Entity, With<MookCorpse>>();
    bodies.iter(world).next()
}

/// Takes the messages that nobody has cleared yet.
fn sent<M: Message>(app: &mut App) -> Vec<M> {
    let mut messages = app.world_mut().resource_mut::<Messages<M>>();
    messages.drain().collect()
}

/// The time up to the end of `mook`.
fn lifetime(app: &mut App, mook: Entity) -> f32 {
    let mut frames = 0;
    while app.world().get::<Mook>(mook).is_some() {
        step_app(app, PlayerInput::default());
        frames += 1;
        assert!(frames < 300, "he lives for ever");
    }
    frames as f32 / 60.0
}

/// The bullets of the original reach 4 px up and down, and strike the head
/// above 1.5 times the height of an enemy and 4 px.
#[test]
fn a_shot_above_the_shoulders_tears_the_head_off() {
    use MookKind::*;
    for (kind, damage, head, top, of_body, of_head) in [
        (Regular, 1, 13.0, 17.0, 2, None),
        (Grenadier, 5, 20.5, 24.5, 10, None),
        (BigGuy, 1, 22.75, 26.75, 24, Some(22)),
    ] {
        for (height, left) in [
            (head - 0.5, Some(of_body)),
            (head + 0.5, of_head),
            (top - 0.5, of_head),
            (top + 0.5, Some(kind.health())),
        ] {
            let (mut app, mook) = range(kind);
            shoot(&mut app, "BulletRambro", damage, height);
            assert_eq!(whole(&app, mook), left, "{kind:?} at {height}");
            assert_eq!(runs_headless(&app, mook), left.is_none());
        }
    }
}

/// `Projectile.HitUnits`: 8 px to the sides.
#[test]
fn a_bullet_is_as_wide_as_in_the_original() {
    for (gap, hits) in [(15.0, true), (17.5, false)] {
        for side in [-1.0, 1.0] {
            let (mut app, mook) = range(MookKind::Regular);
            app.world_mut()
                .get_mut::<Transform>(mook)
                .unwrap()
                .translation
                .x += gap * side - 4.0;
            let def = bro_defs::BROS[0].projectile;
            let bullet = Bullet {
                vel: Vec2::ZERO,
                life: 0.6,
                anim_time: 0.0,
                def: bro_defs::ProjectileDef { damage: 1, ..def },
                pierce_left: 1,
                hit_cooldown: 0.0,
            };
            let at = SPOT + Vec2::new(-4.0, 7.0);
            let tf = Transform::from_translation(at.extend(0.0));
            app.world_mut().spawn((bullet, Sprite::default(), tf));
            step_app(&mut app, PlayerInput::default());
            assert_eq!(whole(&app, mook), Some(if hits { 2 } else { 3 }), "{gap}");
        }
    }
}

/// `decapitationCounter` and the last `Damage`.
#[test]
fn he_runs_without_his_head_and_falls() {
    use MookKind::*;
    for (kind, damage, time, left) in [
        (Regular, 1, 0.4..1.4, -1),
        (Bazooka, 2, 0.4..1.4, -1),
        (Undead, 1, 0.4..1.4, -1),
        (BigGuy, 25, 0.3..0.7, -1),
        (HellBigGuy, 40, 0.3..0.7, -1),
        (Grenadier, 5, 0.7..1.4, -4),
    ] {
        let (mut app, mook) = range(kind);
        let sprites = app.world().resource::<DoodadSprites>().clone();
        assert_eq!(&sheet(&app, mook), sprites.body(kind));
        let height = kind.unit_size().y * 1.5 + 5.0;
        shoot(&mut app, "BulletRambro", damage, height);
        assert!(runs_headless(&app, mook), "{kind:?}");
        let headless = sprites.headless.body(kind).unwrap();
        assert_eq!(&sheet(&app, mook), headless, "{kind:?}");
        let gun = app.world().get::<Mook>(mook).unwrap().gun;
        assert_eq!(
            app.world().get::<Visibility>(gun),
            Some(&Visibility::Hidden)
        );
        assert!(app.world().get::<MookGun>(gun).is_some());

        let x = app.world().get::<Transform>(mook).unwrap().translation.x;
        run_for(&mut app, 0.25, PlayerInput::default());
        let tf = app.world().get::<Transform>(mook).unwrap();
        assert!((tf.translation.x - x).abs() > 5.0, "{kind:?} runs");
        let lived = 0.25 + lifetime(&mut app, mook);
        assert!(
            (time.start - 0.04..time.end + 0.04).contains(&lived),
            "{kind:?} {lived}"
        );
        let body = corpse(&mut app).unwrap();
        assert_eq!(app.world().get::<MookCorpse>(body).unwrap().hp, left);
        assert_eq!(&sheet(&app, body), headless, "{kind:?}");
        // `UndeadTrooper.Update`: `!decapitated`.
        assert!(app.world().get::<crate::undead::Undead>(body).is_none());
    }
}

/// `Mook.AnimateDecapitated`: the cells of the panic, also in the air, and a
/// squirt of blood with every fourth of them.
#[test]
fn the_neck_squirts_while_he_runs() {
    use MookKind::*;
    for (kind, damage, columns, squirts) in [(Regular, 1, 21..29, 1), (BigGuy, 25, 13..17, 2)] {
        let (mut app, mook) = range(kind);
        let height = kind.unit_size().y * 1.5 + 5.0;
        shoot(&mut app, "BulletRambro", damage, height);
        app.world_mut().get_mut::<Mook>(mook).unwrap().vel.y = 150.0;
        app.world_mut().get_mut::<MookExtra>(mook).unwrap().headless = Some(1.0);
        sent::<VfxEvent>(&mut app);
        sent::<Sfx>(&mut app);
        let (mut blood, mut sounds) = (0, 0);
        for _ in 0..54 {
            step_app(&mut app, PlayerInput::default());
            let rect = app.world().get::<Sprite>(mook).unwrap().rect.unwrap();
            let col = (rect.min.x / rect.width()) as i32;
            assert!(
                columns.contains(&col) && rect.min.y == 0.0,
                "{kind:?} {rect:?}"
            );
            let drops = |event: &VfxEvent| matches!(event, VfxEvent::Blood { count: 3, .. });
            blood += sent::<VfxEvent>(&mut app)
                .iter()
                .filter(|e| drops(e))
                .count();
            let heard = sent::<Sfx>(&mut app);
            sounds += heard.iter().filter(|&&s| s == Sfx::NeckSquirt).count();
        }
        // 0.9 s of 0.0445 s for every cell.
        assert_eq!(sounds, 5, "{kind:?}");
        assert!((blood as i32 - 5 * squirts).abs() <= 1, "{kind:?} {blood}");
    }
}

/// `EffectsController.CreateGibs` with `decapitationGib`.
#[test]
fn the_head_flies_off() {
    let (mut app, _) = range(MookKind::Regular);
    shoot(&mut app, "BulletRambro", 1, 14.0);
    let body = app.world().resource::<DoodadSprites>().mook_body.clone();
    let world = app.world_mut();
    let mut parts = world.query::<(&FlyingPart, &Transform, &Sprite)>();
    let (part, tf, sprite) = parts.single(world).unwrap();
    assert_eq!(sprite.image, body);
    assert_eq!(sprite.rect.unwrap().size(), Vec2::new(5.0, 7.0));
    let at = tf.translation.truncate() - SPOT;
    assert!((at - Vec2::new(0.0, 15.54)).length() < 1.0, "{at}");
    // Half of the speed of the bullet, and 100 px/s for every 16 px.
    assert!((part.vel.x - 150.0).abs() < 1.0, "{}", part.vel);
    assert!((137.0..177.0).contains(&part.vel.y), "{}", part.vel);
    let sounds = sent::<Sfx>(&mut app);
    assert!(sounds.contains(&Sfx::Behead) && !sounds.contains(&Sfx::MookDeath));
}

/// `damage * 3 >= health`; the damage of a big guy is three times as high.
#[test]
fn a_weak_shot_leaves_the_head_on() {
    use MookKind::*;
    for (kind, damage, height, left) in [
        (Grenadier, 4, 21.0, Some(11)),
        (Grenadier, 5, 21.0, None),
        (BigGuy, 2, 23.0, Some(19)),
        (HellBigGuy, 13, 23.0, Some(1)),
        // They have no `HeadShot` of their own.
        (Scout, 1, 14.0, Some(2)),
        (RiotShield, 1, 14.0, Some(2)),
        (UndeadBomber, 1, 14.0, Some(2)),
        (Warlock, 1, 14.0, Some(2)),
    ] {
        let (mut app, mook) = range(kind);
        // From behind the shield.
        app.world_mut().get_mut::<Mook>(mook).unwrap().facing = 1.0;
        shoot(&mut app, "BulletRambro", damage, height);
        assert_eq!(whole(&app, mook), left, "{kind:?}");
        assert_eq!(runs_headless(&app, mook), left.is_none(), "{kind:?}");
    }
}

/// `DamageType` and `canHeadshot` of the projectiles.
#[test]
fn only_some_shots_tear_a_head_off() {
    use MookKind::*;
    for (class, kind, left) in [
        ("Projectile", Regular, None),
        ("BulletBroHard", Regular, None),
        ("Boomerang", Regular, None),
        ("Chakram", Regular, None),
        ("Chakram", Grenadier, Some(10)),
        ("PlasmaBullet", Regular, Some(1)),
        ("BulletShockWave", Regular, Some(1)),
        // Fire and plasma hurt a big guy in the head all the same.
        ("PlasmaBullet", BigGuy, Some(10)),
        ("BulletShockWave", BigGuy, Some(20)),
    ] {
        let (mut app, mook) = range(kind);
        let damage = if kind == Regular { 2 } else { 5 };
        shoot(&mut app, class, damage, kind.unit_size().y * 1.5 + 5.0);
        assert_eq!(whole(&app, mook), left, "{class} at {kind:?}");
    }
}

/// Another wound kills him at once, and his blood gushes.
#[test]
fn a_second_shot_ends_his_run() {
    let (mut app, mook) = range(MookKind::Regular);
    shoot(&mut app, "BulletRambro", 1, 14.0);
    assert!(runs_headless(&app, mook));
    shoot(&mut app, "BulletRambro", 1, 14.0);
    assert!(app.world().get::<Mook>(mook).is_none());
    let body = corpse(&mut app).unwrap();
    let sprites = app.world().resource::<DoodadSprites>();
    assert_eq!(sheet(&app, body), sprites.headless.trooper);
}

/// The parts of his sheet include a head, that of the headless one does not.
#[test]
fn a_headless_body_has_no_second_head() {
    let (mut app, _) = range(MookKind::Regular);
    shoot(&mut app, "BulletRambro", 1, 14.0);
    shoot(&mut app, "BulletRambro", 20, 7.0);
    let sprites = app.world().resource::<DoodadSprites>().clone();
    let world = app.world_mut();
    let mut parts = world.query_filtered::<&Sprite, With<FlyingPart>>();
    let sheets = Vec::from_iter(parts.iter(world).map(|part| part.image.clone()));
    let of = |sheet| sheets.iter().filter(|part| *part == sheet).count();
    let heads_and_parts = (of(&sprites.mook_body), of(&sprites.headless.trooper));
    assert_eq!(heads_and_parts, (1, 6));
}

/// `SkinnedMook.HeadShot`: three of four fall at once.
#[test]
fn a_skinless_one_seldom_runs_on() {
    let (mut fell, mut ran) = (0, 0);
    for i in 0..40 {
        let (mut app, mook) = range(MookKind::Skinless);
        for _ in 0..i {
            step_app(&mut app, PlayerInput::default());
        }
        let x = app.world().get::<Transform>(mook).unwrap().translation.x;
        let mut tf = app.world_mut().get_mut::<Transform>(mook).unwrap();
        tf.translation.x += SPOT.x - x;
        shoot(&mut app, "BulletRambro", 1, 14.0);
        if app.world().get::<Mook>(mook).is_none() {
            fell += 1;
            continue;
        }
        let time = lifetime(&mut app, mook);
        assert!((0.36..0.84).contains(&time), "{time}");
        ran += 1;
    }
    assert!((24..=38).contains(&fell), "{fell} fell, {ran} ran");
}

/// `MookSuicide.Gib` when he dies, and the jet pack with its owner.
#[test]
fn a_headless_bomber_explodes() {
    for kind in [MookKind::Suicide, MookKind::Jetpack] {
        let (mut app, mook) = range(kind);
        app.add_systems(Update, burn_fuses.after(update_bullets));
        shoot(&mut app, "BulletRambro", 1, 14.0);
        assert!(runs_headless(&app, mook), "{kind:?}");
        assert!(!app.world().get::<MookExtra>(mook).unwrap().suicide_armed);
        sent::<Explosion>(&mut app);
        lifetime(&mut app, mook);
        let booms = app.world().resource::<Messages<Explosion>>();
        assert_eq!(booms.len(), 1, "{kind:?}");
        let kills = app.world().resource::<Messages<EnemyExplosion>>();
        assert_eq!(kills.is_empty(), kind == MookKind::Suicide, "{kind:?}");
        let gibs = app.world().resource::<Messages<VfxEvent>>();
        let mut gibs = gibs.iter_current_update_messages();
        assert!(gibs.any(|e| matches!(e, VfxEvent::Gibs { headless: true, .. })));
    }
}

/// `MookGrenadier.DropDeathGrenade`.
#[test]
fn a_headless_grenadier_drops_his_grenade() {
    let (mut app, mook) = range(MookKind::Grenadier);
    shoot(&mut app, "BulletRambro", 5, 21.0);
    let grenades = |app: &mut App| {
        let world = app.world_mut();
        let mut bombs = world.query::<&crate::doodads::EvilGrenade>();
        bombs.iter(world).count()
    };
    assert_eq!(grenades(&mut app), 0);
    lifetime(&mut app, mook);
    assert_eq!(grenades(&mut app), 1);
}

/// The blows with `canHeadshot`, and `Map.DecapitateUnits` of the Brolander.
#[test]
fn some_blows_take_the_head_off() {
    for (tag, height, force, headless, tumbles) in [
        ("broden_uppercut", 16.0, Vec2::new(80.0, 700.0), true, true),
        ("bronan_uppercut", 8.0, Vec2::new(10.0, 750.0), false, false),
        ("bronan_uppercut", 14.0, Vec2::new(10.0, 750.0), true, true),
        ("brolander_sword", 4.0, Vec2::new(100.0, 100.0), true, false),
        ("test", 16.0, Vec2::new(80.0, 700.0), false, false),
    ] {
        let (mut app, mook) = range(MookKind::Regular);
        let commands = &mut app.world_mut().commands();
        let (at, half) = (SPOT + Vec2::new(0.0, height), Vec2::splat(9.0));
        spawn_strike(commands, tag, at, half, 2, 1, force);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(runs_headless(&app, mook), headless, "{tag}");
        let struck = &app.world().resource::<StrikeHits>().hits;
        let kills = Vec::from_iter(struck.iter().map(|hit| hit.killed));
        assert_eq!(kills, [headless], "{tag}");
        let thrown = app.world().get::<ThrownMook>(mook).is_some();
        assert_eq!(thrown, tumbles, "{tag}");
        if headless {
            let vel = app.world().get::<Mook>(mook).unwrap().vel;
            assert!((vel.y - force.y.min(400.0)).abs() < 40.0, "{tag} {vel}");
        }
    }
}

/// `Map.DecapitateUnits` passes by the headless ones.
#[test]
fn the_sword_leaves_the_headless_alone() {
    let (mut app, mook) = range(MookKind::Regular);
    for struck in [1, 0] {
        let commands = &mut app.world_mut().commands();
        let (half, force) = (Vec2::new(14.0, 9.0), Vec2::new(100.0, 100.0));
        spawn_strike(commands, "brolander_sword", SPOT, half, 5, 1, force);
        step_app(&mut app, PlayerInput::default());
        assert_eq!(app.world().resource::<StrikeHits>().hits.len(), struck);
        assert!(runs_headless(&app, mook));
    }
}
