//! The ring where a shot ends (`Projectile.MakeEffects`).

use super::*;

#[derive(Debug, PartialEq)]
enum Ring {
    Yellow(Vec2),
    White(Vec2),
}

/// The rings of a shot of `class` that starts at `from` and flies at 300 px/s
/// for `life` seconds, in an app with `update_enemy_bullets`.
fn rings_of_shot(app: &mut App, class: &'static str, from: Vec2, life: f32) -> Vec<Ring> {
    let mut def = bro_defs::BROS[0].projectile;
    def.class = class;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(300.0, 0.0),
            life,
            anim_time: 0.0,
            def,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_xyz(from.x, from.y, Z_BULLET),
    ));
    rings(app)
}

/// Steps for half a second and collects the rings.
fn rings(app: &mut App) -> Vec<Ring> {
    let mut seen = Vec::new();
    for _ in 0..30 {
        step_app(app, PlayerInput::default());
        let mut events = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        seen.extend(events.drain().filter_map(|ev| match ev {
            VfxEvent::ProjectilePop { pos, large: false } => Some(Ring::Yellow(pos)),
            VfxEvent::WhitePop { pos } => Some(Ring::White(pos)),
            _ => None,
        }));
    }
    seen
}

fn ring_app() -> App {
    let mut app = bro_app(0);
    app.add_systems(
        Update,
        crate::doodads::update_enemy_bullets.after(update_bullets),
    );
    run_for(&mut app, 0.1, PlayerInput::default());
    app
}

const WALL_COL: usize = 12;

/// `Projectile.Bounce`: 3 px in front of the wall.
#[test]
fn a_bullet_leaves_a_yellow_ring_at_a_wall() {
    let mut app = ring_app();
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][WALL_COL] = 2;
    let from = Vec2::new(120.0, 50.0);
    let seen = rings_of_shot(&mut app, "BulletRambro", from, 1.0);
    let face = WALL_COL as f32 * TILE - TILE * 0.5;
    assert_eq!(seen, [Ring::Yellow(Vec2::new(face - 3.0, 50.0))]);
}

/// `Projectile.HitUnits` and `RunLife`: where the bullet is.
#[test]
fn a_bullet_leaves_a_yellow_ring_at_a_unit_and_in_the_air() {
    for has_victim in [true, false] {
        let mut app = ring_app();
        if has_victim {
            spawn_mook(&mut app, Vec2::new(200.0, 40.0), 1);
        }
        let from = Vec2::new(120.0, 50.0);
        let seen = rings_of_shot(&mut app, "BulletRambro", from, 0.45);
        let [Ring::Yellow(at)] = seen[..] else {
            panic!("{seen:?}");
        };
        assert_eq!(at.y, 50.0);
        let reach = if has_victim {
            180.0..200.0
        } else {
            250.0..260.0
        };
        assert!(reach.contains(&at.x), "{at}");
    }
}

/// `whitePopEffect` is set only for the `ThrowingKnife`, and other classes
/// have effects of their own.
#[test]
fn some_shots_have_another_end() {
    for (class, white) in [("ThrowingKnife", 1), ("FlameBullet", 0)] {
        let mut app = ring_app();
        let from = Vec2::new(120.0, 50.0);
        let seen = rings_of_shot(&mut app, class, from, 0.2);
        assert_eq!(seen.len(), white, "{class}: {seen:?}");
        assert!(seen.iter().all(|ring| matches!(ring, Ring::White(_))));
    }
}

/// `BulletMook` inherits the same effects.
#[test]
fn an_enemy_bullet_leaves_a_yellow_ring() {
    for (life, x) in [
        (1.0, WALL_COL as f32 * TILE - TILE * 0.5 - 3.0),
        (0.1, 136.0),
    ] {
        let mut app = ring_app();
        app.world_mut().resource_mut::<TerrainGrid>().cells[3][WALL_COL] = 2;
        app.world_mut().spawn((
            crate::doodads::EnemyBullet {
                vel: Vec2::new(160.0, 0.0),
                life,
            },
            Sprite::default(),
            Transform::from_xyz(120.0, 50.0, Z_BULLET),
        ));
        let seen = rings(&mut app);
        let [Ring::Yellow(at)] = seen[..] else {
            panic!("{seen:?}");
        };
        assert!((at.x - x).abs() < 3.0 && at.y == 50.0, "{at} {x}");
    }
}
