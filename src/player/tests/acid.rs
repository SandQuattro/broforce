//! Units covered in acid (`TestVanDammeAnim.RunCoveredInAcid` and `Melt`).

use super::hanging::hall;
use super::*;
use crate::acid::{Acid, AcidSprites, Bone, Melting, drop_remains, melt_enemies, melt_heroes};
use crate::doodads::{
    Checkpoint, DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, spawn_mook_corpse,
    spawn_mook_entity, update_mooks,
};
use crate::player::bros::seth_brondle::SlimeShot;

fn covered(app: &mut App) -> Entity {
    let world = app.world_mut();
    let mut heroes = world.query_filtered::<Entity, With<Player>>();
    let hero = heroes.single(world).unwrap();
    world.entity_mut(hero).insert(Acid::new(0.0));
    hero
}

fn vat() -> (App, Entity) {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (melt_heroes, drop_remains).chain().after(update_player),
    );
    step_app(&mut app, PlayerInput::default());
    let hero = covered(&mut app);
    (app, hero)
}

fn is_dead(app: &App, hero: Entity) -> bool {
    app.world().get::<PlayerLife>(hero).unwrap().dead
}

/// Seconds up to his death.
fn death(app: &mut App, hero: Entity, input: PlayerInput) -> f32 {
    let frames = (1..=180).find(|_| {
        step_app(app, input);
        is_dead(app, hero)
    });
    frames.unwrap() as f32 / 60.0
}

fn run_right() -> PlayerInput {
    PlayerInput {
        move_x: 1.0,
        ..Default::default()
    }
}

/// `meltDuration`: 0.4–1 s of the second are left when he may melt.
#[test]
fn a_hero_who_stands_still_melts_early() {
    let (mut app, hero) = vat();
    let time = death(&mut app, hero, PlayerInput::default());
    assert!((0.0..=0.65).contains(&time), "{time}");
    let world = app.world_mut();
    assert_eq!(*world.get::<Visibility>(hero).unwrap(), Visibility::Hidden);
    assert_eq!(world.query::<&Melting>().iter(world).count(), 1);
    assert_eq!(world.query::<&Bone>().iter(world).count(), 6);
}

#[test]
fn a_running_hero_melts_after_a_second() {
    let (mut app, hero) = vat();
    run_for(&mut app, 0.05, run_right());
    let time = death(&mut app, hero, run_right());
    assert!((0.9..1.0).contains(&time), "{time}");
}

/// He melts on the ground only, and may not jump again.
#[test]
fn a_jump_delays_the_end() {
    let (mut app, hero) = vat();
    run_for(&mut app, 0.7, run_right());
    let jump = PlayerInput {
        jump_held: true,
        jump_just_pressed: true,
        jump_button_just_pressed: true,
        ..run_right()
    };
    step_app(&mut app, jump);
    let time = death(&mut app, hero, run_right());
    assert!((0.4..1.2).contains(&time), "{time}");
    let feet = player_state(&mut app).0;
    assert!((feet.y - 8.0).abs() < 0.1, "{feet}");
}

/// `CheckInput`: no fire, no special.
#[test]
fn a_covered_hero_has_no_weapons() {
    let (mut app, hero) = vat();
    let ammo = app.world().get::<Player>(hero).unwrap().special_ammo;
    let input = PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        special_just_pressed: true,
        melee_just_pressed: true,
        melee_held: true,
        ..run_right()
    };
    for _ in 0..30 {
        step_app(&mut app, input);
    }
    let world = app.world_mut();
    assert_eq!(world.query::<&Bullet>().iter(world).count(), 0);
    let mut guns = world.query_filtered::<&Visibility, With<GunVisual>>();
    assert_eq!(*guns.single(world).unwrap(), Visibility::Hidden);
    let player = app.world().get::<Player>(hero).unwrap();
    assert_eq!(player.special_ammo, ammo);
    assert!(!player.using_special);
}

/// `Map.GetNearbyCheckPoint` within 26 px.
#[test]
fn a_checkpoint_washes_the_acid_off() {
    let (mut app, hero) = vat();
    let x = player_state(&mut app).0.x;
    let flag = app.world_mut().spawn_empty().id();
    app.world_mut().spawn(Checkpoint {
        cell: Vec2::new(x + 60.0, 16.0),
        is_final: false,
        is_super: false,
        drop: None,
        activated: false,
        rise: 0.0,
        anim_time: 0.0,
        flag,
    });
    run_for(&mut app, 0.7, run_right());
    assert!(app.world().get::<Acid>(hero).is_none());
    run_for(&mut app, 1.5, PlayerInput::default());
    assert!(!is_dead(&app, hero));
}

/// `Damage` of a covered hero: his bones fly apart at once.
#[test]
fn a_hit_breaks_the_skeleton() {
    let (mut app, hero) = vat();
    let mut life = app.world_mut().get_mut::<PlayerLife>(hero).unwrap();
    (life.dead, life.timer) = (true, 1.8);
    run_for(&mut app, 0.05, PlayerInput::default());
    let world = app.world_mut();
    assert_eq!(*world.get::<Visibility>(hero).unwrap(), Visibility::Hidden);
    assert_eq!(world.query::<&Melting>().iter(world).count(), 1);
    assert_eq!(world.query::<&Bone>().iter(world).count(), 0);
    assert!(world.get::<Acid>(hero).is_none());
}

/// A bro out of a cage takes his place.
#[test]
fn the_next_bro_is_clean() {
    let (mut app, hero) = vat();
    app.world_mut().resource_mut::<ActiveBroDef>().0 = bro_defs::BROS[1];
    step_app(&mut app, PlayerInput::default());
    assert!(app.world().get::<Acid>(hero).is_none());
}

/// Where the enemy stands.
const SPOT: Vec2 = Vec2::new(150.0, 8.0);

/// A hall with sheets that differ from one another.
fn kitchen() -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (melt_enemies, drop_remains)
            .chain()
            .after(update_mooks)
            .before(update_bullets),
    );
    let mut images = Assets::<Image>::default();
    let mut image = || images.add(Image::default());
    app.insert_resource(DoodadSprites {
        mook_body: image(),
        acid: AcidSprites {
            trooper: image(),
            big_guy: image(),
            grenadier: image(),
            dog: image(),
            mega_dog: image(),
            soul_catcher: image(),
        },
        ..default()
    });
    app
}

fn enemy(app: &mut App, kind: MookKind) -> Entity {
    let sprites = app.world().resource::<DoodadSprites>().clone();
    let commands = &mut app.world_mut().commands();
    let mook = spawn_mook_entity(commands, &sprites, SPOT, kind, false, false);
    app.world_mut().flush();
    step_app(app, PlayerInput::default());
    mook
}

/// A shot of this class out of the air right in front of `SPOT`.
fn shoot(app: &mut App, class: &'static str) -> Entity {
    let def = bro_defs::ProjectileDef {
        class,
        damage: 11,
        ..bro_defs::BROS[0].projectile
    };
    let bullet = Bullet {
        vel: Vec2::new(300.0, 0.0),
        life: 0.5,
        anim_time: 0.0,
        def,
        pierce_left: 1,
        hit_cooldown: 0.0,
    };
    let tf = Transform::from_translation((SPOT + Vec2::new(-4.0, 6.0)).extend(0.0));
    let shot = app.world_mut().spawn((bullet, Sprite::default(), tf)).id();
    step_app(app, PlayerInput::default());
    shot
}

fn number<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query::<&T>().iter(world).count()
}

fn in_acid(app: &App, mook: Entity) -> bool {
    let ex = app.world().get::<MookExtra>(mook);
    ex.is_some_and(|ex| ex.acid.is_some())
}

/// `CoverInAcidRPC`, `Melt`, and `CreateSkeleton`.
#[test]
fn slime_melts_the_enemies() {
    type Sheet = fn(&AcidSprites) -> &Handle<Image>;
    let trooper: Sheet = |acid| &acid.trooper;
    for (kind, sheet, bones) in [
        (MookKind::Regular, trooper, 6),
        (MookKind::Suicide, trooper, 6),
        (MookKind::Skinless, trooper, 6),
        (MookKind::BigGuy, |acid| &acid.big_guy, 14),
        (MookKind::HellBigGuy, |acid| &acid.big_guy, 14),
        (MookKind::Grenadier, |acid| &acid.grenadier, 14),
        (MookKind::Dog, |acid| &acid.dog, 9),
        (MookKind::MegaDog, |acid| &acid.mega_dog, 9),
    ] {
        let mut app = kitchen();
        let mook = enemy(&mut app, kind);
        let gun = app.world().get::<Mook>(mook).unwrap().gun;
        shoot(&mut app, "SlimeDrop");
        step_app(&mut app, PlayerInput::default());
        assert!(in_acid(&app, mook), "{kind:?}");
        assert!(
            app.world().get_entity(gun).is_err(),
            "{kind:?} drops the gun"
        );
        let ex = app.world().get::<MookExtra>(mook).unwrap();
        assert!(ex.panic > 3.0, "{kind:?}");
        let sprite = app.world().get::<Sprite>(mook).unwrap();
        let sheets = &app.world().resource::<DoodadSprites>().acid;
        assert_eq!(sprite.image, *sheet(sheets), "{kind:?}");

        let frames = (1..=90).find(|_| {
            step_app(&mut app, PlayerInput::default());
            app.world().get::<Mook>(mook).is_none()
        });
        let time = frames.expect("he melts") as f32 / 60.0;
        assert!((0.8..1.1).contains(&time), "{kind:?} runs in panic: {time}");
        assert_eq!(number::<MookCorpse>(&mut app), 0, "{kind:?}");
        assert_eq!(number::<Melting>(&mut app), 1, "{kind:?}");
        assert_eq!(number::<Bone>(&mut app), bones, "{kind:?}");
        run_for(&mut app, 1.0, PlayerInput::default());
        assert_eq!(number::<Melting>(&mut app), 0, "{kind:?}");
    }
}

/// `Damage` of a covered one: `SkeletonGibs.ExplodeFromPoint`. He is not dead
/// yet, so he drops no grenade.
#[test]
fn a_shot_throws_the_bones_about() {
    let mut app = kitchen();
    let mook = enemy(&mut app, MookKind::Grenadier);
    shoot(&mut app, "SlimeDrop");
    shoot(&mut app, "Bullet");
    assert_eq!(number::<crate::doodads::EvilGrenade>(&mut app), 0);
    assert!(app.world().get::<Mook>(mook).is_none());
    assert_eq!(number::<MookCorpse>(&mut app), 0);
    assert_eq!(number::<Bone>(&mut app), 0);
    let world = app.world_mut();
    let mut bones = world.query::<&crate::vfx::DebrisParticle>();
    let to_the_right = bones.iter(world).filter(|bone| bone.vel.x > 0.0).count();
    assert!(to_the_right >= 6, "{to_the_right}");
}

/// `CoverInAcid` of `Alien` and `canBeCoveredInAcid` of `MookHellBoomer`.
#[test]
fn acid_hurts_the_aliens_and_spares_the_boomer() {
    for (kind, harm) in [(MookKind::AlienBrute, 11), (MookKind::HellBoomer, 0)] {
        let mut app = kitchen();
        let mook = enemy(&mut app, kind);
        let hp = |app: &App| app.world().get::<MookExtra>(mook).unwrap().hp;
        let before = hp(&app);
        let shot = shoot(&mut app, "SlimeDrop");
        assert_eq!(before - hp(&app), harm, "{kind:?}");
        assert!(!in_acid(&app, mook), "{kind:?}");
        assert!(app.world().get_entity(shot).is_err(), "{kind:?}");
    }
}

#[test]
fn a_shield_stops_the_slime() {
    let mut app = kitchen();
    let mook = enemy(&mut app, MookKind::RiotShield);
    app.world_mut().get_mut::<Mook>(mook).unwrap().facing = -1.0;
    shoot(&mut app, "SlimeDrop");
    assert!(!in_acid(&app, mook));
    assert_eq!(
        app.world().get::<MookExtra>(mook).unwrap().shield_damage,
        11
    );
}

/// `HellLostSoul`: there is nothing that could melt.
#[test]
fn a_lost_soul_falls_apart_in_acid() {
    let mut app = kitchen();
    let mook = enemy(&mut app, MookKind::LostSoul);
    let feet = app.world().get::<Transform>(mook).unwrap().translation;
    let mut tf = app.world_mut().get_mut::<Transform>(mook).unwrap();
    tf.translation = SPOT.extend(feet.z) + Vec3::new(0.0, 12.0, 0.0);
    shoot(&mut app, "SlimeDrop");
    assert!(app.world().get::<Mook>(mook).is_none());
    assert_eq!(number::<MookCorpse>(&mut app), 0);
    assert_eq!(number::<Melting>(&mut app), 0);
}

/// `hitLivingUnitsOnly` and `hitCorpsesOnPop` of `FlyVomit`.
#[test]
fn slime_that_bursts_covers_the_dead() {
    let mut app = kitchen();
    let sprites = app.world().resource::<DoodadSprites>().clone();
    let commands = &mut app.world_mut().commands();
    let at = SPOT + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let kind = MookKind::Undead;
    let body = spawn_mook_corpse(commands, Some(&sprites), at, Vec2::ZERO, 1.0, kind, Some(0));
    app.world_mut().flush();
    let shot = shoot(&mut app, "SlimeDrop");
    run_for(&mut app, 0.1, PlayerInput::default());
    let body = body.unwrap();
    assert!(app.world().get::<Acid>(body).is_none(), "it flies past");
    app.world_mut().entity_mut(shot).despawn();

    let shot = shoot(&mut app, "SlimeDrop");
    app.world_mut().entity_mut(shot).insert(SlimeShot);
    app.world_mut().get_mut::<Bullet>(shot).unwrap().vel = Vec2::new(0.0, -400.0);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(app.world().get::<Acid>(body).is_some());
    let sheet = app.world().get::<Sprite>(body).unwrap().image.clone();
    assert_eq!(sheet, sprites.acid.trooper);
    run_for(&mut app, 0.7, PlayerInput::default());
    assert!(app.world().get_entity(body).is_err());
    assert_eq!(number::<Melting>(&mut app), 1);
    assert!(number::<Bone>(&mut app) > 0);
}
