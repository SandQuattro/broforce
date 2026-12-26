//! Missiles of the enemies that the hero shoots down (`Map.HitProjectiles` and
//! `Rocket.Damage`).

use super::*;
use crate::enemies::{EnemyRocket, hit_missiles, update_tanks_and_ziplines};

/// A bro on the floor of `bro_app`, with the systems that move the missiles.
fn missile_app(id: usize) -> App {
    let mut app = bro_app(id);
    app.add_systems(
        Update,
        (hit_missiles, update_tanks_and_ziplines)
            .chain()
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

/// A missile that hangs in the air at `offset` from the feet of the hero.
fn hang_missile(app: &mut App, offset: Vec2) -> Entity {
    let at = player_state(app).0 + offset;
    app.world_mut()
        .spawn((
            EnemyRocket::new(Vec2::ZERO, 60.0),
            Sprite::default(),
            Transform::from_xyz(at.x, at.y, Z_BULLET),
        ))
        .id()
}

fn hang_bullet(app: &mut App, offset: Vec2) -> Entity {
    let at = player_state(app).0 + offset;
    app.world_mut()
        .spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::ZERO,
                life: 60.0,
            },
            Sprite::default(),
            Transform::from_xyz(at.x, at.y, Z_BULLET),
        ))
        .id()
}

fn is_there(app: &App, e: Entity) -> bool {
    app.world().get_entity(e).is_ok()
}

/// Explosions so far: those of the hero, and those that hurt him.
fn explosions(app: &mut App) -> (usize, usize) {
    let world = app.world_mut();
    let own = world.resource_mut::<Messages<Explosion>>().drain().count();
    let theirs = world
        .resource_mut::<Messages<EnemyExplosion>>()
        .drain()
        .count();
    (own, theirs)
}

fn fire() -> PlayerInput {
    PlayerInput {
        fire_held: true,
        fire_just_pressed: true,
        ..Default::default()
    }
}

/// `Projectile.HitProjectiles`: the bullet is spent, and the missile explodes
/// 0.1 s after its last health, as a missile of the hero.
#[test]
fn a_bullet_shoots_a_missile_down() {
    let mut app = missile_app(0);
    let missile = hang_missile(&mut app, Vec2::new(60.0, 10.0));
    let def = bro_defs::ProjectileDef {
        damage: 3,
        ..bro_defs::BROS[0].projectile
    };
    let at = player_state(&mut app).0 + Vec2::new(40.0, 10.0);
    let shoot = |app: &mut App| {
        app.world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::new(300.0, 0.0),
                    life: 0.4,
                    anim_time: 0.0,
                    def,
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite::default(),
                Transform::from_xyz(at.x, at.y, Z_BULLET),
            ))
            .id()
    };
    let first = shoot(&mut app);
    run_for(&mut app, 0.2, PlayerInput::default());
    assert!(!is_there(&app, first), "the bullet is spent");
    assert_eq!(app.world().get::<EnemyRocket>(missile).unwrap().health, 1);

    shoot(&mut app);
    let mut waited = 0;
    while app.world().get::<EnemyRocket>(missile).unwrap().health > 0 {
        step_app(&mut app, PlayerInput::default());
        waited += 1;
        assert!(waited < 10, "the second bullet does not hit");
    }
    assert_eq!(explosions(&mut app), (0, 0));
    let mut fuse = 0;
    while is_there(&app, missile) {
        step_app(&mut app, PlayerInput::default());
        fuse += 1;
    }
    assert!((5..=7).contains(&fuse), "{fuse} frames of the delay");
    assert_eq!(explosions(&mut app), (1, 0));
}

/// `IndianaBrones.UseWhip`: 15 damage without a delay; a hit missile saves the
/// wall behind it, as a hit unit does, and sounds like the lightest hit.
#[test]
fn the_whip_blows_up_a_missile() {
    for has_missile in [false, true] {
        let mut app = missile_app(12);
        let feet = player_state(&mut app).0;
        let col = ((feet.x + 100.0) / TILE).round() as usize;
        app.world_mut().resource_mut::<TerrainGrid>().cells[1][col] = 2;
        app.world_mut().resource_mut::<TerrainHealth>().hp[1][col] = 40;
        let missile = has_missile.then(|| hang_missile(&mut app, Vec2::new(70.0, 10.0)));
        let bullet = hang_bullet(&mut app, Vec2::new(50.0, 10.0));
        step_app(&mut app, fire());
        while buffs(&app).whip_phase == WhipPhase::Windup {
            app.world_mut().resource_mut::<Messages<Sfx>>().clear();
            step_app(&mut app, PlayerInput::default());
        }
        let heard: Vec<Sfx> = app
            .world_mut()
            .resource_mut::<Messages<Sfx>>()
            .drain()
            .collect();
        assert!(heard.contains(&Sfx::Whip));
        assert!(!heard.contains(&Sfx::WhipTip) && !heard.contains(&Sfx::WhipTipSoft));
        step_app(&mut app, PlayerInput::default());
        let hp = app.world().resource::<TerrainHealth>().hp[1][col];
        assert_eq!(hp, if has_missile { 40 } else { 38 });
        assert!(missile.is_none_or(|m| !is_there(&app, m)));
        assert_eq!(explosions(&mut app), (usize::from(has_missile), 0));
        assert!(is_there(&app, bullet), "bullets are not damageable");
    }
}

/// `TollBroad.FireWeapon` and `Broden.ShockAttack` use the same function: the
/// blast in front of the muzzle takes the missiles, not the bullets.
#[test]
fn close_blasts_take_missiles_but_not_bullets() {
    for id in [23, 30, 46] {
        let mut app = missile_app(id);
        let near = hang_missile(&mut app, Vec2::new(28.0, 18.0));
        let far = hang_missile(&mut app, Vec2::new(28.0, 80.0));
        let bullet = hang_bullet(&mut app, Vec2::new(28.0, 18.0));
        run_for(&mut app, 0.6, fire());
        assert!(!is_there(&app, near), "bro {id}");
        assert!(is_there(&app, far), "bro {id}");
        assert!(is_there(&app, bullet), "bro {id}");
    }
}

/// `Rocket.MakeEffects` damages the missiles around it, 0.25 s later.
#[test]
fn a_shot_missile_sets_off_its_neighbour() {
    let mut app = missile_app(0);
    let first = hang_missile(&mut app, Vec2::new(100.0, 60.0));
    let second = hang_missile(&mut app, Vec2::new(130.0, 60.0));
    app.world_mut()
        .get_mut::<EnemyRocket>(first)
        .unwrap()
        .health = 0;
    let mut frames = 0;
    while is_there(&app, second) {
        step_app(&mut app, PlayerInput::default());
        frames += 1;
        assert!(frames < 60, "the neighbour survives");
    }
    assert!(!is_there(&app, first));
    assert!((14..=19).contains(&frames), "{frames} frames");
    assert_eq!(explosions(&mut app), (1, 0));
}

/// `FlameWallExplosion.CreateFlashBangPoint`: the fire of Ripbro does the same.
#[test]
fn a_wall_of_fire_takes_missiles_but_not_bullets() {
    let mut app = missile_app(18);
    let missile = hang_missile(&mut app, Vec2::new(64.0, 8.0));
    let bullet = hang_bullet(&mut app, Vec2::new(64.0, 8.0));
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    run_for(&mut app, 1.5, PlayerInput::default());
    assert!(!is_there(&app, missile));
    assert!(is_there(&app, bullet));
}
