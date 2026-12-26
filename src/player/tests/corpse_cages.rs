//! Cages with corpses that hang on chains over the pits of Hell
//! (`DoodadDestroyable` with `ChainAnchor` and `Bouncy`).

use super::hanging::{furnish, hall, stab};
use super::*;
use crate::corpse_cages::{ChainLink, CorpseCage, Fly, strike_cages, update_cages};
use crate::doodads::{EnemyBullet, Mook, MookCorpse, MookKind};
use crate::hanging::Strung;
use crate::level::Doodad;

const HELL: u8 = 4;
const CEILING: f32 = 8.0 * TILE - 8.0;
/// The column of the cage, and its middle.
const COL: i32 = 12;
const X: f32 = COL as f32 * TILE;

/// A cage whose lowest cell is in `row`. Variation 2 is two cells high.
fn caged(theme: u8, variation: i32, row: i32) -> App {
    let mut app = hall(0, Some(8));
    app.add_systems(
        Update,
        (
            strike_cages
                .after(crate::doodads::resolve_doodad_hits)
                .before(update_bullets),
            update_cages.after(update_bullets),
        ),
    );
    let (x, y, dtype) = (COL, row, 29);
    let cage = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, theme, cage);
    step_app(&mut app, PlayerInput::default());
    app
}

/// Where the cage is while it is whole.
fn cage(app: &mut App) -> Option<Vec2> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<(&Transform, &Visibility), With<CorpseCage>>();
    let (tf, vis) = q.single(world).ok()?;
    (*vis != Visibility::Hidden).then(|| tf.translation.truncate())
}

/// The heights of the links from the lowest up.
fn links(app: &mut App) -> Vec<f32> {
    let world = app.world_mut();
    let mut q = world.query_filtered::<&Transform, With<ChainLink>>();
    let mut all: Vec<_> = q.iter(world).map(|tf| tf.translation.y.round()).collect();
    all.sort_by(f32::total_cmp);
    all
}

fn solid(app: &App, row: i32) -> bool {
    app.world().resource::<TerrainGrid>().is_solid(COL, row)
}

fn put_hero(app: &mut App, feet: Vec2, vel: Vec2) {
    let world = app.world_mut();
    let mut q = world.query::<(&mut Player, &mut Transform)>();
    let (mut player, mut tf) = q.single_mut(world).unwrap();
    player.vel = vel;
    player.grounded = false;
    tf.translation.x = feet.x;
    tf.translation.y = feet.y + SPRITE_OFFSET_Y;
}

fn heard(app: &mut App, sound: Sfx) -> usize {
    let mut all = app.world_mut().resource_mut::<Messages<Sfx>>();
    all.drain().filter(|&s| s == sound).count()
}

fn shoot(app: &mut App, from: Vec2, damage: i32) {
    let mut def = bro_defs::by_id(0).unwrap().projectile;
    def.life = 1.0;
    def.damage = damage;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Sprite::default(),
        Transform::from_translation(from.extend(0.0)),
    ));
}

#[test]
fn a_cage_hangs_on_its_chain_and_carries_the_hero() {
    for (variation, rows) in [(2, 2), (3, 1)] {
        let mut app = caged(HELL, variation, 3);
        assert_eq!(cage(&mut app), Some(Vec2::new(X, 48.0)));
        let covered: Vec<_> = (1..7).filter(|&row| solid(&app, row)).collect();
        assert_eq!(covered, (3..3 + rows).collect::<Vec<_>>());

        // From the top of the cage to the block, a link every 6 px.
        let top = 40.0 + rows as f32 * TILE;
        let chain = links(&mut app);
        assert_eq!(chain[0], top);
        assert!(chain.windows(2).all(|l| l[1] - l[0] == 6.0), "{chain:?}");
        let last = *chain.last().unwrap();
        assert!((CEILING - 4.0..CEILING + 4.0).contains(&last), "{last}");

        put_hero(&mut app, Vec2::new(X, top + 10.0), Vec2::ZERO);
        run_for(&mut app, 1.0, PlayerInput::default());
        let (feet, grounded, _) = player_state(&mut app);
        assert!(grounded && feet == Vec2::new(X, top), "{feet}");
        assert_eq!(cage(&mut app).unwrap().y.round(), 48.0);
    }
}

#[test]
fn only_the_cages_of_hell_are_corpse_cages() {
    // The beehive, the brazier and the loose chain stay for another time.
    for (theme, variation) in [(1, 2), (HELL, 0), (HELL, 1), (HELL, 4)] {
        let mut app = caged(theme, variation, 3);
        assert_eq!(cage(&mut app), None);
        assert!(!solid(&app, 3));
    }
}

#[test]
fn the_third_landing_breaks_the_weak_link() {
    let mut app = caged(HELL, 3, 4);
    let whole = links(&mut app);
    let weak = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Sprite, With<ChainLink>>();
        q.iter(world)
            .filter(|s| s.rect.unwrap().min.x == 8.0)
            .count()
    };
    for landing in 1..=2 {
        put_hero(&mut app, Vec2::new(X, 84.0), Vec2::new(0.0, -200.0));
        let mut swing: f32 = 0.0;
        for _ in 0..30 {
            step_app(&mut app, PlayerInput::default());
            swing = swing.max((cage(&mut app).unwrap().y - 64.0).abs());
        }
        // It bounces by a pixel, and the top of the chain hardly moves.
        assert!((0.8..=1.0).contains(&swing), "{swing}");
        assert_eq!(links(&mut app).len(), whole.len());
        assert_eq!(weak(&mut app), landing - 1);
    }
    put_hero(&mut app, Vec2::new(X, 84.0), Vec2::new(0.0, -200.0));
    run_for(&mut app, 0.3, PlayerInput::default());
    assert!(solid(&app, 4), "it shakes before it falls");
    run_for(&mut app, 1.5, PlayerInput::default());
    assert_eq!(cage(&mut app), None);
    assert!(!solid(&app, 4));
    // What is above the weak link still hangs.
    let rest = links(&mut app);
    assert!(
        rest.len() < whole.len() && whole.ends_with(&rest),
        "{rest:?}"
    );
    assert_eq!(player_state(&mut app).0.y.round(), 8.0);
}

#[test]
fn a_hero_on_its_side_or_under_it_strains_the_chain() {
    // `RunStepOnWalls`: every 0.3 s as long as he clings.
    let mut app = caged(HELL, 2, 3);
    put_hero(&mut app, Vec2::new(X - 13.0, 56.0), Vec2::ZERO);
    let mut jangles = 0;
    for _ in 0..24 {
        step_app(&mut app, hold(false, false, false, true));
        jangles += heard(&mut app, Sfx::ChainJangle);
    }
    assert_eq!(jangles, 2);

    // `HitCeiling`: only with Up or Jump.
    for (held, strained) in [(true, 1), (false, 0)] {
        let mut app = caged(HELL, 3, 3);
        put_hero(&mut app, Vec2::new(X, 16.0), Vec2::new(0.0, 200.0));
        let input = PlayerInput {
            jump_held: held,
            ..default()
        };
        let mut jangles = 0;
        for _ in 0..12 {
            step_app(&mut app, input);
            jangles += heard(&mut app, Sfx::ChainJangle);
        }
        assert_eq!(jangles, strained, "held: {held}");
    }
}

#[test]
fn a_shot_drops_a_cage_and_a_strong_one_bursts_it() {
    for (shots, bursts) in [(&[3][..], false), (&[6], true), (&[3, 3], false)] {
        let mut app = caged(HELL, 2, 4);
        for (i, &damage) in shots.iter().enumerate() {
            shoot(
                &mut app,
                Vec2::new(X - 40.0 - 12.0 * i as f32, 66.0),
                damage,
            );
        }
        run_for(&mut app, 0.25, PlayerInput::default());
        assert_eq!(cage(&mut app).is_none(), bursts, "{shots:?}");
        // A bullet flies on through a cage that it has burst.
        assert_eq!(bullets(&mut app).is_empty(), !bursts, "{shots:?}");
        assert_eq!(solid(&app, 4), !bursts, "{shots:?}");
        run_for(&mut app, 1.2, PlayerInput::default());
        assert_eq!(cage(&mut app), None);
    }
}

#[test]
fn enemy_bullets_and_blasts_hit_it_too() {
    let bullet = |app: &mut App| {
        app.world_mut().spawn((
            EnemyBullet {
                vel: Vec2::new(-200.0, 0.0),
                life: 1.0,
            },
            Sprite::default(),
            Transform::from_xyz(X + 17.0, 66.0, 0.0),
        ));
    };
    let blast_at = |app: &mut App, x: f32, by_enemy: bool| {
        let (pos, radius, damage) = (Vec2::new(x, 66.0), 24.0, 10);
        let world = app.world_mut();
        if by_enemy {
            world.write_message(EnemyExplosion {
                pos,
                radius,
                damage,
            });
        } else {
            world.write_message(Explosion {
                pos,
                radius,
                damage,
            });
        }
    };
    type Hit<'a> = &'a dyn Fn(&mut App);
    let hits: [(Hit, bool); 4] = [
        (&bullet, true),
        (&|app| blast_at(app, X + 30.0, false), true),
        (&|app| blast_at(app, X + 30.0, true), true),
        (&|app| blast_at(app, X + 60.0, false), false),
    ];
    for (i, (hit, breaks)) in hits.into_iter().enumerate() {
        let mut app = caged(HELL, 2, 4);
        hit(&mut app);
        run_for(&mut app, 1.5, PlayerInput::default());
        assert_eq!(cage(&mut app).is_none(), breaks, "hit {i}");
    }
}

#[test]
fn a_bullet_cuts_the_chain_and_flies_on() {
    let mut app = caged(HELL, 3, 2);
    let whole = links(&mut app);
    let cut = whole[5];
    shoot(&mut app, Vec2::new(X - 30.0, cut), 1);
    run_for(&mut app, 0.2, PlayerInput::default());
    let shots: Vec<_> = bullets(&mut app).iter().map(|(_, at)| at.x).collect();
    assert!(shots.len() == 1 && shots[0] > X + 20.0, "{shots:?}");
    run_for(&mut app, 1.5, PlayerInput::default());
    assert_eq!(cage(&mut app), None);
    let rest = links(&mut app);
    assert!(rest[0] > cut && whole.ends_with(&rest), "{rest:?}");
}

#[test]
fn a_falling_cage_crushes_whoever_is_below() {
    let hero_dies = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&PlayerLife>().single(world).unwrap().dead
    };
    for (dx, crushed) in [(2.0, true), (24.0, false)] {
        let mut app = caged(HELL, 2, 4);
        put_hero(&mut app, Vec2::new(X + dx, 8.0), Vec2::ZERO);
        shoot(&mut app, Vec2::new(X - 40.0, 66.0), 3);
        run_for(&mut app, 0.9, PlayerInput::default());
        assert_eq!(hero_dies(&mut app), crushed, "hero at {dx}");

        let mut app = caged(HELL, 2, 4);
        let mook = spawn_mook(&mut app, Vec2::new(X + dx, 8.0), 9);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        shoot(&mut app, Vec2::new(X - 40.0, 66.0), 3);
        run_for(&mut app, 0.9, PlayerInput::default());
        let lives = app.world().get::<Mook>(mook).is_some_and(|m| m.alive);
        assert_eq!(lives, !crushed, "mook at {dx}");
    }
}

#[test]
fn a_cage_falls_with_the_block_that_holds_it() {
    let mut app = caged(HELL, 3, 4);
    app.world_mut().resource_mut::<TerrainGrid>().cells[8][COL as usize] = 0;
    // The links go one by one, 0.05 s each.
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(links(&mut app).len() > 3);
    assert_eq!(cage(&mut app), Some(Vec2::new(X, 64.0)));
    run_for(&mut app, 2.0, PlayerInput::default());
    assert_eq!(links(&mut app), []);
    assert_eq!(cage(&mut app), None);
}

#[test]
fn a_cage_on_the_ground_has_no_chain_and_bursts_at_a_blow() {
    let mut app = caged(HELL, 3, 1);
    assert_eq!(links(&mut app), []);
    put_hero(&mut app, Vec2::new(X - 14.0, 8.0), Vec2::ZERO);
    step_app(&mut app, hold(false, false, false, true));
    assert!(cage(&mut app).is_some());
    stab(&mut app);
    assert_eq!(cage(&mut app), None);
}

#[test]
fn flies_swarm_around_the_corpse_until_the_cage_bursts() {
    let mut app = caged(HELL, 2, 4);
    let flies = |app: &mut App| -> Vec<Vec2> {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Transform, With<Fly>>();
        q.iter(world).map(|tf| tf.translation.truncate()).collect()
    };
    let before = flies(&mut app);
    assert_eq!(before.len(), 18);
    run_for(&mut app, 3.0, PlayerInput::default());
    let after = flies(&mut app);
    assert_ne!(before, after);
    assert!(
        after.iter().all(|f| f.abs().max_element() < 60.0),
        "{after:?}"
    );
    assert!(after.iter().all(|f| *f == f.round()), "{after:?}");
}

#[test]
fn a_falling_cage_stops_a_bullet() {
    let mut app = caged(HELL, 2, 5);
    shoot(&mut app, Vec2::new(X - 20.0, 82.0), 1);
    let falls = |app: &mut App| cage(app).unwrap().y < 60.0;
    while !falls(&mut app) {
        step_app(&mut app, PlayerInput::default());
    }
    shoot(&mut app, Vec2::new(X - 24.0, 56.0), 1);
    run_for(&mut app, 0.1, PlayerInput::default());
    assert!(cage(&mut app).is_some());
    assert!(bullets(&mut app).is_empty());
}

#[test]
fn nobody_hangs_from_a_cage() {
    const BRODATOR: usize = 26;
    let mut app = hall(BRODATOR, Some(8));
    let (x, y, dtype, variation) = (4, 4, 29, 3);
    let cage = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, HELL, cage);
    let mook = spawn_mook(&mut app, Vec2::new(x as f32 * TILE, 8.0), 1);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    stab(&mut app);
    let world = app.world_mut();
    let hangs = world.query::<&Strung>().iter(world).count();
    let skinned = world.query::<&MookCorpse>().single(world).unwrap().kind;
    assert_eq!((hangs, skinned), (0, MookKind::Skinless));
}

/// `level_hell1`: a prison cage without a block below it. `Cage.StartFalling`
/// waits for the loss of a support.
#[test]
fn a_prison_cage_in_the_air_stays_there() {
    let mut app = hall(0, None);
    app.add_systems(Update, crate::doodads::update_falling_cages);
    let (x, y, dtype, variation) = (12, 6, 1, 0);
    let cage = Doodad {
        x,
        y,
        dtype,
        variation,
    };
    furnish(&mut app, HELL, cage);
    let mut height = || {
        run_for(&mut app, 0.5, PlayerInput::default());
        let world = app.world_mut();
        let mut q = world.query::<(&Transform, &crate::doodads::Cage)>();
        let (tf, cage) = q.single(world).unwrap();
        assert!(!cage.broken);
        tf.translation.y
    };
    assert_eq!(height(), height());
}
