//! What the enemies see, how they walk, and how they look.

use std::time::Duration;

use bevy::prelude::*;

use super::{
    body_cell, count, enemy_on_floor, gun_cell, real_level, spawn_world, step, test_player,
    top_speed, walk_on,
};
use crate::audio::Sfx;
use crate::doodads::corpses::{MookCorpse, update_mook_corpses};
use crate::doodads::enemy_bullets::EnemyBullet;
use crate::doodads::evil_grenades::EvilGrenade;
use crate::doodads::hits::resolve_doodad_hits;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_mind::Mind;
use crate::doodads::mook_spawn::spawn_mook_entity;
use crate::doodads::mooks::{Mook, MookExtra, update_mooks};
use crate::doodads::{DoodadSprites, Z_ENEMY, feet_of};
use crate::footsteps::{Move, Tread};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{PlayerLife, SPRITE_OFFSET_Y};
use crate::save::{GameMode, GameSettings};
use crate::terrain::TerrainGrid;
use crate::vfx::{DustKind, VfxEvent};

#[test]
fn grounded_mook_corpse_falls_when_floor_under_it_breaks() {
    let mut grid = TerrainGrid {
        width: 8,
        height: 8,
        cells: vec![vec![0; 8]; 8],
        back: vec![vec![0; 8]; 8],
        ..default()
    };
    grid.cells[0].fill(1);
    grid.cells[3][4] = 1; // upper floor at y=48 (top=56)

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_mook_corpses,
        )
            .chain(),
    );
    let ce = app
        .world_mut()
        .spawn((
            MookCorpse {
                kind: MookKind::Regular,
                headless: false,
                vel: Vec2::ZERO,
                life: 5.0,
                grounded: true,
                blow: Vec2::ZERO,
                hp: 0,
                time: 0.0,
                is_hurt: false,
                shock: default(),
            },
            Sprite::default(),
            Transform::from_xyz(4.0 * TILE, 56.0 + SPRITE_OFFSET_Y, Z_ENEMY),
        ))
        .id();

    // Floor intact -> stays grounded at y=56 + SPRITE_OFFSET_Y.
    app.update();
    assert!(app.world().get::<MookCorpse>(ce).unwrap().grounded);
    let y0 = app.world().get::<Transform>(ce).unwrap().translation.y;

    // Destroy the floor block underneath the grounded corpse.
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][4] = 0;
    for _ in 0..35 {
        app.update();
    }
    let y1 = app.world().get::<Transform>(ce).unwrap().translation.y;
    assert!(
        y1 < y0 - 30.0,
        "corpse must fall when its floor breaks ({y0} -> {y1})"
    );
    assert!(
        app.world().get::<MookCorpse>(ce).unwrap().grounded,
        "corpse lands cleanly on the lower floor"
    );
}

/// `HeroController.CanSeePlayer`, and `sightDelay` of a trooper.
#[test]
fn a_soldier_shoots_after_he_has_seen_the_hero_past_the_wall() {
    let hero = Some(Vec2::new(420.0, 8.0));
    let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 8.0, hero, |mook, _| {
        mook.fire_timer = 0.0;
    });
    let is_alert = |app: &App| {
        let ex = app.world().get::<MookExtra>(enemy).unwrap();
        ex.mind.is_alert()
    };
    let wall = |app: &mut App, tile: u8| {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=4] {
            row[23] = tile;
        }
    };
    wall(&mut app, 1);
    for _ in 0..600 {
        step(&mut app);
        assert!(!is_alert(&app));
    }
    wall(&mut app, 0);
    let mut until = |done: &dyn Fn(&mut App) -> bool| {
        let frames = (0..600).find(|_| {
            step(&mut app);
            done(&mut app)
        });
        frames.unwrap() as f32 / 60.0
    };
    until(&|app| is_alert(app));
    let waited = until(&|app| count::<EnemyBullet>(app) > 0);
    // 0.2 s up to the greeting, and 1.66 s after it.
    assert!((1.8..2.1).contains(&waited), "{waited}");
}

#[test]
fn a_soldier_never_walks_over_an_edge() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 6,
        cells: vec![vec![0; 12]; 6],
        back: vec![vec![0; 12]; 6],
        ..default()
    };
    grid.cells[2][..=4].fill(1);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::EnemyExplosion>();
    app.add_message::<crate::audio::Sfx>();
    app.add_message::<crate::vfx::VfxEvent>();
    // Hero far to the right across the chasm (`dx > 64`).
    let (player, ptf) = test_player(Vec2::new(150.0, 40.0));
    app.world_mut().spawn((player, ptf, Sprite::default()));
    let gun = app
        .world_mut()
        .spawn((Sprite::default(), Transform::default(), Visibility::Hidden))
        .id();
    let me = app
        .world_mut()
        .spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                alive: true,
                fire_timer: 5.0,
                fire_anim: 0.0,
                frame: 0,
                frame_counter: 0.0,
                stun: 0.0,
                gun,
                gun_frame: 0,
            },
            MookExtra {
                kind: MookKind::Regular,
                hp: 1,
                was_grounded: true,
                ..default()
            },
            Sprite::default(),
            Transform::from_xyz(66.0, 40.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    app.add_systems(Update, update_mooks);

    for _ in 0..900 {
        step(&mut app);
        let mook = app.world().get::<Mook>(me).unwrap();
        let x = app.world().get::<Transform>(me).unwrap().translation.x;
        assert!(mook.grounded && x <= 72.0, "{x}");
    }
}

/// `DisableWhenOffCamera`.
#[test]
fn an_enemy_far_from_the_screen_stands_still() {
    // Where a walker with his feet at `y` is after a second.
    let after_a_second = |kind, y: f32, camera: Vec2| {
        let (mut app, enemy) = enemy_on_floor(kind, y, None, |_, _| {});
        let view = Transform::from_translation(camera.extend(0.0));
        app.world_mut().spawn((ParallaxCamera, view));
        walk_on(&mut app, enemy);
        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
        }
        let place = app.world().get::<Transform>(enemy).unwrap();
        feet_of(place, kind.frame_dims().2)
    };
    let walker = MookKind::Regular;
    assert_eq!(
        after_a_second(walker, 8.0, Vec2::new(700.0, 100.0)).x,
        300.0
    );
    assert_eq!(
        after_a_second(walker, 8.0, Vec2::new(300.0, 300.0)).x,
        300.0
    );
    assert!(after_a_second(walker, 8.0, Vec2::new(660.0, 100.0)).x > 310.0);
    // He falls to the ground first, but a mosquito hangs in the air.
    let far = Vec2::new(700.0, 100.0);
    for kind in [walker, MookKind::Jetpack] {
        assert_eq!(after_a_second(kind, 60.0, far).y, 8.0, "{kind:?}");
    }
    let flyer = after_a_second(MookKind::AlienMosquito, 60.0, far);
    assert_eq!(flyer, Vec2::new(300.0, 60.0));
}

/// Runs one enemy for a second and returns its dust.
fn enemy_dust(
    kind: MookKind,
    feet_y: f32,
    hero: Option<Vec2>,
    setup: impl Fn(&mut Mook, &mut MookExtra),
) -> Vec<(DustKind, Vec2, Vec2, bool)> {
    let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, setup);
    walk_on(&mut app, enemy);
    dust_of(&mut app)
}

/// The dust of a second.
fn dust_of(app: &mut App) -> Vec<(DustKind, Vec2, Vec2, bool)> {
    let mut dust = vec![];
    for _ in 0..60 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        for ev in app.world_mut().resource_mut::<Messages<VfxEvent>>().drain() {
            if let VfxEvent::Dust {
                kind,
                pos,
                vel,
                bloody,
                ..
            } = ev
            {
                dust.push((kind, pos, vel, bloody));
            }
        }
    }
    dust
}

#[test]
fn running_enemies_kick_dust_like_the_bros() {
    for kind in [
        MookKind::Regular,
        MookKind::Suicide,
        MookKind::RiotShield,
        MookKind::BigGuy,
        MookKind::Scout,
        MookKind::Grenadier,
        MookKind::Bazooka,
        MookKind::Jetpack,
        MookKind::Skinless,
    ] {
        let dust = enemy_dust(kind, 8.0, None, |_, _| {});
        assert!((7..=11).contains(&dust.len()), "{kind:?}: {}", dust.len());
        for (dust_kind, pos, vel, bloody) in dust {
            assert_eq!(dust_kind, DustKind::Foot);
            assert!((pos.y - 10.0).abs() < 0.01, "{kind:?}: {pos}");
            assert_eq!(vel.x.abs(), 60.5, "{kind:?}");
            assert_eq!(bloody, kind == MookKind::Skinless, "{kind:?}");
        }
    }
}

/// The `MookRiotShield` prefab has `useNewFrames` off: four running
/// frames of 0.045 s in the top row and dust on every second one.
#[test]
fn the_shield_mook_runs_with_the_four_old_frames() {
    for (kind, row, columns, frames, frames_per_puff) in [
        (MookKind::RiotShield, 0, 4, 22, 2),
        (MookKind::Regular, 1, 8, 40, 4),
    ] {
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
        app.add_message::<Tread>();
        let mut seen = std::collections::BTreeSet::new();
        let mut puff_frames = vec![];
        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
            let (frame_w, frame_h, _) = kind.frame_dims();
            seen.insert(((rect.min.x / frame_w) as i32, (rect.min.y / frame_h) as i32));
            let puffs = app
                .world_mut()
                .resource_mut::<Messages<VfxEvent>>()
                .drain()
                .filter(|ev| matches!(ev, VfxEvent::Dust { .. }))
                .count();
            let frame = app.world().get::<Mook>(enemy).unwrap().frame;
            puff_frames.extend(std::iter::repeat_n(frame, puffs));
            let mut treads = app.world_mut().resource_mut::<Messages<Tread>>();
            let steps = treads.drain().filter(|tread| tread.what == Move::Step);
            assert_eq!(steps.count(), puffs, "{kind:?}");
        }
        // The first update already runs (`CalculateMovement`).
        let cells: std::collections::BTreeSet<_> = (0..columns).map(|col| (col, row)).collect();
        assert_eq!(seen, cells, "{kind:?}");
        let frame = app.world().get::<Mook>(enemy).unwrap().frame;
        assert!((frame - frames).abs() <= 1, "{kind:?}: {frame}");
        let expected: Vec<i32> = (1..=frame).filter(|f| f % frames_per_puff == 0).collect();
        assert_eq!(puff_frames, expected, "{kind:?}");
    }
}

/// `Panic` has no caller for a unit that loses the ground.
#[test]
fn enemies_do_not_panic_when_they_lose_the_floor() {
    for kind in [MookKind::Regular, MookKind::BigGuy, MookKind::Grenadier] {
        let (mut app, enemy) = enemy_on_floor(kind, 40.0, None, |mook, extra| {
            mook.grounded = true;
            extra.was_grounded = true;
        });
        let mut sounds = vec![];
        let mut bubbles = 0;
        for _ in 0..30 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            let world = app.world_mut();
            sounds.extend(world.resource_mut::<Messages<Sfx>>().drain());
            bubbles += world
                .resource_mut::<Messages<VfxEvent>>()
                .drain()
                .filter(|ev| matches!(ev, VfxEvent::AlertBubble { .. }))
                .count();
        }
        let extra = app.world().get::<MookExtra>(enemy).unwrap();
        assert!(extra.was_grounded, "{kind:?} landed");
        assert_eq!(extra.panic, 0.0, "{kind:?}");
        assert_eq!((sounds, bubbles), (vec![], 0), "{kind:?}");
    }
}

#[test]
fn a_level_starts_without_panic() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    app.add_message::<VfxEvent>();
    app.add_message::<Sfx>();
    app.add_systems(Update, update_mooks);
    // The first frame of a level takes no time.
    for step in [0.0, 1.0 / 60.0, 1.0 / 60.0] {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f64(step));
        app.update();
        let mut mooks = app.world_mut().query::<&MookExtra>();
        assert!(mooks.iter(app.world()).count() > 0);
        let scared = mooks.iter(app.world()).filter(|ex| ex.panic > 0.0).count();
        assert_eq!(scared, 0);
    }
}

/// `AnimateRunning` of `Mook` and its subclasses.
#[test]
fn frightened_enemies_run_with_raised_hands() {
    #[derive(Clone, Copy, Debug)]
    enum Fright {
        Panic,
        Burning,
        Charge,
    }
    use Fright::*;
    for (kind, state, row, columns, frames) in [
        (MookKind::Regular, Panic, 0, 21..29, 22),
        (MookKind::Regular, Burning, 0, 21..29, 22),
        (MookKind::RiotShield, Panic, 0, 21..29, 22),
        (MookKind::Grenadier, Panic, 0, 21..29, 22),
        (MookKind::Bazooka, Panic, 0, 21..29, 22),
        (MookKind::Scout, Panic, 0, 21..25, 22),
        (MookKind::BigGuy, Panic, 0, 13..17, 22),
        (MookKind::Skinless, Panic, 0, 21..29, 22),
        (MookKind::Skinless, Burning, 0, 21..25, 25),
        (MookKind::Suicide, Panic, 0, 21..29, 22),
        (MookKind::Suicide, Burning, 0, 21..29, 25),
        (MookKind::Suicide, Charge, 0, 21..29, 30),
        (MookKind::Dog, Panic, 1, 0..8, 25),
        (MookKind::MegaDog, Panic, 1, 0..8, 25),
        (MookKind::AlienXenomorph, Panic, 1, 0..8, 25),
    ] {
        let hero = matches!(state, Charge).then(|| Vec2::new(700.0, 8.0));
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |_, ex| match state {
            Panic => ex.panic = 9.0,
            Burning => ex.burning = 9.0,
            Charge => ex.mind.leap_out(Vec2::new(700.0, 8.0), 1.0, 0.0),
        });
        if matches!(state, Charge) {
            // He thinks.
            step(&mut app);
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..60 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1.0 / 60.0));
            app.update();
            let rect = app.world().get::<Sprite>(enemy).unwrap().rect.unwrap();
            let (frame_w, frame_h, _) = kind.frame_dims();
            seen.insert(((rect.min.x / frame_w) as i32, (rect.min.y / frame_h) as i32));
        }
        // The first update already runs (`CalculateMovement`).
        let cells: std::collections::BTreeSet<_> = columns.map(|col| (col, row)).collect();
        assert_eq!(seen, cells, "{kind:?} {state:?}");
        let frame = app.world().get::<Mook>(enemy).unwrap().frame;
        assert!((frame - frames).abs() <= 1, "{kind:?} {state:?}: {frame}");
    }
}

const ARMED: [MookKind; 6] = [
    MookKind::Regular,
    MookKind::Bazooka,
    MookKind::Jetpack,
    MookKind::BigGuy,
    MookKind::RiotShield,
    MookKind::Skinless,
];

/// The renderer of `gunSprite` is enabled in six prefabs only: the other
/// enemies have their arms in the body sheet.
#[test]
fn enemies_never_lose_their_arms() {
    let hero = Some(Vec2::new(420.0, 8.0));
    for (state, feet_y, hero, stun) in [
        ("patrol", 8.0, None, 0.0),
        ("standing", 8.0, None, 9.0),
        ("falling", 60.0, None, 0.0),
        ("hero in sight", 8.0, hero, 0.0),
    ] {
        for kind in ARMED {
            let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, |mook, ex| {
                mook.stun = stun;
                ex.has_shield = true;
                if let Some(hero) = hero {
                    ex.mind.leap_out(hero, 1.0, 0.0);
                }
            });
            for frame in 0..40 {
                step(&mut app);
                let running = body_cell(&app, enemy).1 == 1;
                // `SkinnedMook.AnimateRunning`: the arms of a charge are in the body.
                let charge = kind == MookKind::Skinless && hero.is_some() && running;
                assert_eq!(
                    gun_cell(&app, enemy).is_none(),
                    charge,
                    "{kind:?}, {state}, frame {frame}"
                );
            }
        }
        for kind in [
            MookKind::Scout,
            MookKind::Grenadier,
            MookKind::Dog,
            MookKind::AlienMelter,
        ] {
            let (mut app, enemy) = enemy_on_floor(kind, feet_y, hero, |mook, _| {
                mook.stun = stun;
                mook.fire_timer = 0.0;
            });
            for _ in 0..40 {
                step(&mut app);
                assert_eq!(gun_cell(&app, enemy), None, "{kind:?}, {state}");
            }
        }
    }
}

#[test]
fn fear_fire_and_dance_hide_the_weapon() {
    for kind in ARMED {
        for state in ["panic", "burning", "dance", "no shield"] {
            if state == "no shield" && kind != MookKind::RiotShield {
                continue;
            }
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, ex| {
                ex.has_shield = state != "no shield";
                match state {
                    "panic" => ex.panic = 9.0,
                    "burning" => ex.burning = 9.0,
                    "dance" => ex.dance = 9.0,
                    _ => {}
                }
            });
            // The first update still shows the standing cell.
            step(&mut app);
            for _ in 0..30 {
                step(&mut app);
                assert_eq!(gun_cell(&app, enemy), None, "{kind:?}, {state}");
            }
        }
    }
}

/// `AnimateDancingFrames`: the arms of a dancer are in the body sheet.
#[test]
fn dancing_enemies_play_their_dance() {
    for (kind, first, row) in [
        (MookKind::Regular, 15, 13),
        (MookKind::Jetpack, 15, 13),
        (MookKind::Bazooka, 0, 12),
        (MookKind::BigGuy, 0, 6),
        (MookKind::Scout, 0, 9),
        (MookKind::Grenadier, 20, 11),
        (MookKind::Suicide, 0, 14),
        (MookKind::Dog, 0, 10),
        (MookKind::MegaDog, 0, 7),
        (MookKind::AlienBrute, 0, 7),
    ] {
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, ex| ex.dance = 9.0);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..60 {
            step(&mut app);
            seen.insert(body_cell(&app, enemy));
        }
        let cells: std::collections::BTreeSet<_> =
            (first..first + 12).map(|col| (col, row)).collect();
        assert_eq!(seen, cells, "{kind:?}");
    }
}

/// `PolymorphicAI.DoIdleThink`: every second step is a wait of 0.3 to 1 s,
/// the others go to another of the 5 cells around him.
#[test]
fn a_calm_enemy_walks_with_pauses_near_his_post() {
    for (kind, reach) in [(MookKind::Regular, 2.0), (MookKind::AlienBrute, 4.0)] {
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
        let start = app.world().get::<Transform>(enemy).unwrap().translation.x;
        let (mut stood, mut pauses, mut longest, mut run) = (0, 0, 0, 0);
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for _ in 0..60 * 60 {
            step(&mut app);
            let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
            let still = app.world().get::<Mook>(enemy).unwrap().vel.x.abs() < 5.0;
            (left, right) = (left.min(x - start), right.max(x - start));
            run = if still { run + 1 } else { 0 };
            stood += usize::from(still);
            pauses += usize::from(run == 15);
            longest = longest.max(run);
        }
        assert!(pauses > 8, "{kind:?}: {pauses} pauses in a minute");
        assert!(
            (700..2900).contains(&stood),
            "{kind:?} stood {stood} frames"
        );
        assert!(longest < 500, "{kind:?} stood {longest} frames at once");
        // Half a cell to the centre of his own one, and the way to stop.
        let edge = reach * TILE + 16.0;
        assert!(left < -20.0 && left > -edge, "{kind:?} {left}");
        assert!(right > 20.0 && right < edge, "{kind:?} {right}");
    }
}

/// `SkinnedMook.FallDamage` begins at 750 px/s, which no fall reaches.
#[test]
fn a_skinless_mook_survives_every_fall() {
    for (kind, survives) in [(MookKind::Skinless, true), (MookKind::Regular, false)] {
        let (mut app, mook) = enemy_on_floor(kind, 160.0, None, |_, _| {});
        for _ in 0..90 {
            step(&mut app);
        }
        assert_eq!(app.world().get_entity(mook).is_ok(), survives, "{kind:?}");
    }
}

/// `MookTrooper.SetGunSprite`: the weapon is carried upright, comes down
/// in six frames after the alert, and then follows the usual rows.
#[test]
fn a_trooper_carries_the_weapon_upright_until_he_sees_a_hero() {
    for kind in [MookKind::Regular, MookKind::Bazooka] {
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
        step(&mut app);
        assert_eq!(gun_cell(&app, enemy), Some((0, 2)), "{kind:?}");
        for _ in 0..30 {
            step(&mut app);
            let (col, row) = body_cell(&app, enemy);
            assert_eq!(row, 1, "{kind:?} runs");
            assert_eq!(gun_cell(&app, enemy), Some((col, 2)), "{kind:?}");
        }
        let (player, tf) = test_player(Vec2::new(420.0, 8.0));
        app.world_mut().spawn((player, tf, Sprite::default()));
        app.world_mut().get_mut::<MookExtra>(enemy).unwrap().mind = Mind::roused();
        let mut cells = vec![];
        for _ in 0..60 {
            step(&mut app);
            let cell = gun_cell(&app, enemy).unwrap();
            if cell.1 != 2 && cells.last() != Some(&cell) {
                cells.push(cell);
            }
        }
        let lowering: Vec<_> = (1..=6).map(|col| (col, 3)).collect();
        assert_eq!(cells[..6], lowering, "{kind:?}");
        assert!(cells[6..].iter().all(|cell| cell.1 < 2), "{cells:?}");
    }
}

/// `SkinnedMook.UseFire` and `MookRiotShield.FireWeapon` are empty: they
/// notice the hero but never shoot.
#[test]
fn skinless_and_shield_mooks_never_shoot() {
    for (kind, shoots) in [
        (MookKind::Regular, true),
        (MookKind::RiotShield, false),
        (MookKind::Skinless, false),
    ] {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |mook, ex| {
            mook.fire_timer = 0.0;
            ex.has_shield = true;
            ex.mind = Mind::roused();
        });
        let (mut bullets, mut flashes, mut bubbles) = (0, 0, 0);
        for _ in 0..150 {
            step(&mut app);
            flashes += i32::from(app.world().get::<Mook>(enemy).unwrap().gun_frame > 0);
            let mut shots = app.world_mut().query::<&EnemyBullet>();
            bullets = bullets.max(shots.iter(app.world()).count());
            bubbles += app
                .world_mut()
                .resource_mut::<Messages<VfxEvent>>()
                .drain()
                .filter(|event| matches!(event, VfxEvent::AlertBubble { .. }))
                .count();
        }
        assert_eq!((bullets > 0, flashes > 0), (shoots, shoots), "{kind:?}");
        assert_eq!(bubbles, 1, "{kind:?} notices the hero once");
    }
}

/// `MookDog.RunFiring` only bites, and `MookSuicide.UseFire` blows him up.
#[test]
fn dogs_and_bombers_never_shoot() {
    for kind in [
        MookKind::Dog,
        MookKind::MegaDog,
        MookKind::HellDog,
        MookKind::Suicide,
        MookKind::UndeadBomber,
    ] {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |mook, ex| {
            mook.fire_timer = 0.0;
            ex.mind = Mind::roused();
        });
        let mut attacks = false;
        for _ in 0..240 {
            step(&mut app);
            let mook = app.world().get::<Mook>(enemy);
            attacks |= mook.is_none_or(|mook| mook.vel.y > 50.0);
            assert!(mook.is_none_or(|mook| mook.gun_frame == 0), "{kind:?}");
            let mut shots = app.world_mut().query::<&EnemyBullet>();
            assert_eq!(shots.iter(app.world()).count(), 0, "{kind:?}");
        }
        assert!(attacks, "{kind:?}");
    }
}

/// `Mook.UseFire`, `MookBigGuy.UseFire`, and the `life` of `Bullet Mook`.
#[test]
fn shots_of_the_mooks_are_as_fast_and_as_short_as_in_the_original() {
    for (kind, mode) in [
        (MookKind::Regular, GameMode::Normal),
        (MookKind::Regular, GameMode::Hard),
        (MookKind::BigGuy, GameMode::Normal),
        (MookKind::BigGuy, GameMode::Hard),
    ] {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, _) = enemy_on_floor(kind, 8.0, hero, |mook, ex| {
            mook.fire_timer = 0.0;
            ex.mind = Mind::roused();
        });
        app.insert_resource(GameSettings { mode, ..default() });
        let mut shots = Vec::new();
        for _ in 0..150 {
            step(&mut app);
            let world = app.world_mut();
            let mut all = world.query::<&EnemyBullet>();
            shots.extend((all.iter(world)).map(|shot| (shot.vel.x.abs(), shot.life)));
        }
        assert!(!shots.is_empty(), "{kind:?}");
        assert!(shots.iter().all(|&shot| shot == (400.0, 0.45)), "{kind:?}");
    }
}

const RUNNERS: [MookKind; 3] = [
    MookKind::Skinless,
    MookKind::Suicide,
    MookKind::UndeadBomber,
];

/// `speed` of the enemy prefabs and its changes in `AnimateRunning`.
#[test]
fn enemies_move_at_the_speeds_of_the_original() {
    for (kind, calm, alerted, scared) in [
        (MookKind::Regular, 70.0, 70.0, 70.0),
        (MookKind::RiotShield, 70.0, 70.0, 70.0),
        (MookKind::Grenadier, 70.0, 70.0, 70.0),
        (MookKind::Bazooka, 70.0, 70.0, 70.0),
        (MookKind::Jetpack, 70.0, 70.0, 70.0),
        (MookKind::BigGuy, 40.0, 40.0, 40.0),
        (MookKind::Scout, 80.0, 80.0, 80.0),
        (MookKind::Suicide, 90.0, 140.0, 90.0),
        (MookKind::Skinless, 90.0, 140.0, 90.0),
        (MookKind::UndeadBomber, 90.0, 140.0, 90.0),
        (MookKind::Dog, 100.0, 155.0, 70.0),
        (MookKind::MegaDog, 100.0, 155.0, 70.0),
        // [`crate::alien_ai`] alerts these two.
        (MookKind::AlienFaceHugger, 90.0, 90.0, 63.0),
        (MookKind::AlienXenomorph, 90.0, 90.0, 63.0),
        (MookKind::AlienMelter, 45.0, 150.0, 31.5),
        (MookKind::AlienMosquito, 60.0, 79.8, 60.0),
    ] {
        let hero = Some(Vec2::new(470.0, 8.0));
        let runs = kind.is_dog() || RUNNERS.contains(&kind);
        for (state, hero, panic, speed) in [
            ("calm", None, 0.0, calm),
            ("alerted", hero, 0.0, alerted),
            ("scared", None, 5.0, scared),
        ] {
            let (mut app, enemy) = enemy_on_floor(kind, 8.0, hero, |_, ex| {
                ex.panic = panic;
                if let Some(hero) = hero.filter(|_| runs) {
                    ex.mind.leap_out(hero, 1.0, 0.0);
                }
            });
            if hero.is_none() || !runs {
                walk_on(&mut app, enemy);
            }
            if kind == MookKind::AlienMelter {
                // He curls up for the first half of a second.
                (0..30).for_each(|_| step(&mut app));
            }
            let top = top_speed(&mut app, enemy);
            assert!((top - speed).abs() < 0.1, "{state} {kind:?}: {top}");
        }
    }
}

/// `RunGroundFriction`: a mook who stops does not slide on.
#[test]
fn an_alerted_mook_stops_without_sliding() {
    let hero = Some(Vec2::new(420.0, 8.0));
    let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 8.0, hero, |_, _| {});
    walk_on(&mut app, enemy);
    while app.world().get::<Mook>(enemy).unwrap().vel.x < 69.0 {
        step(&mut app);
    }
    app.world_mut().get_mut::<MookExtra>(enemy).unwrap().mind = Mind::roused();
    let x = |app: &App| app.world().get::<Transform>(enemy).unwrap().translation.x;
    let from = x(&app);
    for _ in 0..30 {
        step(&mut app);
    }
    assert!((0.0..2.0).contains(&(x(&app) - from)), "{}", x(&app) - from);
}

/// `SkinlessMookAI.DoAlertedThink`: always one more column towards the
/// hero, so he runs past the hero and comes back.
#[test]
fn a_skinless_mook_runs_to_and_fro_at_the_hero() {
    for wall in [false, true] {
        let hero = 420.0;
        let feet = Some(Vec2::new(hero, 8.0));
        let (mut app, enemy) = enemy_on_floor(MookKind::Skinless, 8.0, feet, |_, _| {});
        if wall {
            let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
            grid.cells[1][28] = 1;
        }
        let mut offsets = vec![];
        for _ in 0..600 {
            step(&mut app);
            let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
            offsets.push(x - hero);
        }
        let arrived = offsets.iter().position(|x| x.abs() < 8.0).unwrap();
        let near = &offsets[arrived..];
        assert!(near.iter().all(|x| x.abs() < 26.0), "wall: {wall}");
        let passes = near.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!(passes >= 4, "{passes} passes, wall: {wall}");
    }
}

/// `FireWeapon` sets `gunFrame = 3`; `RunGun` counts it down every 0.0334 s.
#[test]
fn a_shot_plays_the_gun_frames() {
    let hero = Vec2::new(420.0, 8.0);
    let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 8.0, Some(hero), |mook, ex| {
        mook.fire_timer = 0.0;
        ex.mind.leap_out(hero, 1.0, 0.0);
    });
    let mut cells = vec![];
    for _ in 0..10 {
        step(&mut app);
        cells.push(gun_cell(&app, enemy).unwrap());
    }
    let first = cells.iter().position(|c| c.1 == 0).unwrap();
    let cells = &cells[first..];
    let shots: Vec<_> = cells.iter().filter(|c| c.1 == 0 && c.0 > 0).collect();
    assert_eq!(
        shots,
        [
            &(3, 0),
            &(3, 0),
            &(3, 0),
            &(2, 0),
            &(2, 0),
            &(1, 0),
            &(1, 0)
        ]
    );
    // The shot also ends the lowering of the weapon.
    assert!(cells.iter().all(|c| c.1 < 2), "{cells:?}");
}

/// `AnimateActualJumpingFrames`: body cells and the lift of the arms.
#[test]
fn airborne_enemies_use_the_jump_cells() {
    for (vel, cols, lift) in [
        (Vec2::new(0.0, 200.0), 6..9, 0.0),
        (Vec2::new(0.0, -20.0), 9..12, 1.0),
        (Vec2::new(0.0, -200.0), 9..12, 2.0),
    ] {
        let (mut app, enemy) = enemy_on_floor(MookKind::Regular, 100.0, None, |mook, _| {
            mook.vel = vel;
            mook.stun = 9.0;
        });
        step(&mut app);
        let (col, row) = body_cell(&app, enemy);
        assert!(cols.contains(&col) && row == 2, "{vel}: {col}, {row}");
        let gun = app.world().get::<Mook>(enemy).unwrap().gun;
        let gun_y = app.world().get::<Transform>(gun).unwrap().translation.y;
        let body_y = app.world().get::<Transform>(enemy).unwrap().translation.y;
        assert_eq!(gun_y - body_y, lift, "{vel}");
    }
}

#[test]
fn an_enemy_raises_the_alarm_once_when_it_sees_a_hero() {
    for kind in [MookKind::Regular, MookKind::BigGuy, MookKind::Grenadier] {
        let hero = Some(Vec2::new(420.0, 8.0));
        let (mut app, _) = enemy_on_floor(kind, 8.0, hero, |_, ex| ex.mind = Mind::roused());
        let mut alarms = (0, 0);
        for _ in 0..30 {
            step(&mut app);
            let world = app.world_mut();
            alarms.0 += world
                .resource_mut::<Messages<Sfx>>()
                .drain()
                .filter(|sound| *sound == Sfx::MookAlert)
                .count();
            alarms.1 += world
                .resource_mut::<Messages<VfxEvent>>()
                .drain()
                .filter(|ev| matches!(ev, VfxEvent::AlertBubble { .. }))
                .count();
        }
        assert_eq!(alarms, (1, 1), "{kind:?}");
    }
}

#[test]
fn dogs_aliens_and_frightened_or_charging_mooks_kick_no_dust() {
    for kind in [
        MookKind::Dog,
        MookKind::MegaDog,
        MookKind::AlienFaceHugger,
        MookKind::AlienXenomorph,
        MookKind::AlienBrute,
        MookKind::AlienMelter,
        MookKind::AlienMosquito,
    ] {
        let dust = enemy_dust(kind, 8.0, None, |_, _| {});
        assert!(dust.is_empty(), "{kind:?}: {dust:?}");
    }
    let panic = enemy_dust(MookKind::Regular, 8.0, None, |_, ex| ex.panic = 9.0);
    assert!(panic.is_empty(), "{panic:?}");
    let burning = enemy_dust(MookKind::Regular, 8.0, None, |_, ex| ex.burning = 9.0);
    assert!(burning.is_empty(), "{burning:?}");
    let hero = Vec2::new(700.0, 8.0);
    let charge = |_: &mut Mook, ex: &mut MookExtra| ex.mind.leap_out(hero, 1.0, 0.0);
    let (mut app, enemy) = enemy_on_floor(MookKind::Suicide, 8.0, Some(hero), charge);
    let charge = dust_of(&mut app);
    let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
    assert!(x > 400.0, "{x}");
    assert!(charge.is_empty(), "{charge:?}");
}

#[test]
fn a_falling_enemy_raises_landing_dust() {
    let land = |feet_y| {
        enemy_dust(MookKind::Regular, feet_y, None, |mook, _| {
            mook.stun = 9.0;
        })
    };
    let dust = land(40.0);
    assert_eq!(dust.len(), 1, "{dust:?}");
    assert_eq!(dust[0].0, DustKind::Land);
    assert!((dust[0].1.y - 8.0).abs() < 0.01);
    assert!(land(9.0).is_empty(), "a 1 px drop is below 70 px/s");
}

#[test]
fn a_leaping_dog_raises_jump_dust() {
    let hero = Vec2::new(335.0, 8.0);
    let hunts = |_: &mut Mook, ex: &mut MookExtra| ex.mind.leap_out(hero, 1.0, 0.0);
    let (mut app, _) = enemy_on_floor(MookKind::Dog, 8.0, Some(hero), hunts);
    let dust = dust_of(&mut app);
    assert_eq!(dust[0].0, DustKind::Jump, "{dust:?}");
    assert!((dust[0].1.y - 8.0).abs() < 0.01);
}

/// `Brominator.Damage`: the metal hero scares the dog that bites him.
#[test]
fn a_dog_that_bites_the_metal_brominator_runs_away() {
    for metal in [true, false] {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(TerrainGrid {
            width: 20,
            height: 4,
            cells: vec![vec![2; 20], vec![0; 20], vec![0; 20], vec![0; 20]],
            back: vec![vec![0; 20]; 4],
            ..Default::default()
        });
        app.insert_resource(DoodadSprites::default());
        app.insert_resource(crate::player::ActiveSpecialBuffs {
            metal_timer: if metal { 5.0 } else { 0.0 },
            ..Default::default()
        });
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        let (player, tf) = test_player(Vec2::new(160.0, 8.0));
        app.world_mut().spawn((player, tf, Sprite::default()));
        let dog = {
            let mut cmds = app.world_mut().commands();
            spawn_mook_entity(
                &mut cmds,
                &DoodadSprites::default(),
                Vec2::new(180.0, 8.0),
                MookKind::Dog,
                false,
                true,
            )
        };
        app.world_mut().flush();
        let mut extra = app.world_mut().get_mut::<MookExtra>(dog).unwrap();
        extra.mind.leap_out(Vec2::new(160.0, 8.0), -1.0, 0.0);
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_mooks,
            )
                .chain(),
        );
        let mut fright = (0.0, 0.0);
        for _ in 0..120 {
            app.update();
            let extra = app.world().get::<MookExtra>(dog).unwrap();
            if extra.panic > fright.0 {
                fright = (extra.panic, extra.panic_dir);
            }
        }
        // The dog jumps to the left and runs back to the right.
        assert_eq!(fright, if metal { (2.0, 1.0) } else { (0.0, 0.0) });
    }
}

#[test]
fn riot_shield_mook_blocks_frontal_bullets_and_disarms_on_melee() {
    let mut cells = vec![vec![0u8; 20]; 10];
    cells[0].fill(1);
    let grid = TerrainGrid {
        width: 20,
        height: 10,
        cells,
        back: vec![vec![0u8; 20]; 10],
        ..default()
    };
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
    app.insert_resource(grid);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(DoodadSprites::default());
    app.add_message::<crate::player::Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let sprites = DoodadSprites::default();
    let riot = {
        let mut cmds = app.world_mut().commands();
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(100.0, 8.0),
            MookKind::RiotShield,
            false,
            true,
        )
    };
    app.world_mut().flush();
    // Mook faces left (-1.0); fire a bullet moving right (+400.0) into its front shield.
    app.world_mut().spawn((
        crate::player::Bullet {
            vel: Vec2::new(400.0, 0.0),
            life: 0.5,
            anim_time: 0.0,
            hit_cooldown: 0.0,
            pierce_left: 1,
            def: crate::assets::bro_defs::BROS[0].projectile,
        },
        Transform::from_xyz(98.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    app.add_systems(Update, resolve_doodad_hits);
    app.update();
    let ex = app.world().get::<MookExtra>(riot).unwrap();
    assert_eq!(ex.hp, 3, "frontal bullet must be blocked by riot shield");
    assert!(ex.has_shield);
    assert!(ex.shield_damage > 0);

    // Melee StrikeBox disarms the shield!
    app.world_mut().spawn((
        crate::player::Bullet {
            vel: Vec2::new(100.0, 0.0),
            life: 0.1,
            anim_time: 0.0,
            hit_cooldown: 0.0,
            pierce_left: 1,
            def: crate::assets::bro_defs::BROS[0].projectile,
        },
        crate::player::StrikeBox {
            hero: default(),
            tag: "melee",
            half: Vec2::splat(10.0),
            force: Vec2::new(120.0, 0.0),
        },
        Transform::from_xyz(98.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    app.update();
    let ex2 = app.world().get::<MookExtra>(riot).unwrap();
    assert!(!ex2.has_shield, "melee hit must disarm riot shield");
}

#[test]
fn grenadier_bazooka_and_jetpack_mooks_use_authentic_attacks_and_hover() {
    let mut cells = vec![vec![0u8; 24]; 12];
    cells[0].fill(1);
    let grid = TerrainGrid {
        width: 24,
        height: 12,
        cells,
        back: vec![vec![0u8; 24]; 12],
        ..default()
    };
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    let (player, ptf) = test_player(Vec2::new(40.0, 8.0));
    app.world_mut().spawn((
        player,
        ptf,
        Sprite::default(),
        PlayerLife {
            dead: false,
            timer: 0.0,
            invuln: 5.0,
            hit_applied: false,
        },
    ));
    let sprites = DoodadSprites::default();
    let jetpack_e = {
        let mut cmds = app.world_mut().commands();
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(150.0, 8.0),
            MookKind::Grenadier,
            false,
            true,
        );
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(170.0, 8.0),
            MookKind::Bazooka,
            false,
            true,
        );
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(130.0, 8.0),
            MookKind::Jetpack,
            false,
            true,
        )
    };
    app.world_mut().flush();
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_mooks,
        )
            .chain(),
    );
    let mut shots = [false; 3];
    for _ in 0..200 {
        app.update();
        shots[0] |= count::<EvilGrenade>(&mut app) > 0;
        shots[1] |= count::<crate::enemies::EnemyRocket>(&mut app) > 0;
        shots[2] |= count::<EnemyBullet>(&mut app) > 0;
    }
    assert_eq!(shots, [true; 3], "bomb, rocket, bullet");
    let jp_y = app
        .world()
        .get::<Transform>(jetpack_e)
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(jp_y > 28.0, "MookJetpack hovered above ground: y={jp_y}");
}

/// `MookTrooper.ChangeFrame` ends a slow push only after a stumble.
#[test]
fn a_push_without_a_stumble_dies_away() {
    let (mut app, soldier) = enemy_on_floor(MookKind::Regular, 8.0, None, |_, ex| {
        ex.blast_x = 14.0;
    });
    for _ in 0..12 {
        step(&mut app);
    }
    let push = app.world().get::<MookExtra>(soldier).unwrap().blast_x;
    assert!((4.0..8.0).contains(&push), "{push}");
}

/// `MookTrooper.Damage` and `MookBigGuy.Damage`.
#[test]
fn nobody_flinches_in_the_air_or_while_he_is_pushed() {
    let (still, walks, flies) = (Vec2::ZERO, Vec2::X * 20.0, Vec2::Y * 20.0);
    for (kind, vel, blast_x, stumbles, turns) in [
        (MookKind::Regular, still, 0.0, true, true),
        (MookKind::Regular, walks, 0.0, true, true),
        (MookKind::Regular, flies, 0.0, false, false),
        (MookKind::Regular, still, 30.0, false, false),
        (MookKind::BigGuy, still, 0.0, true, true),
        (MookKind::BigGuy, walks, 0.0, true, false),
    ] {
        let _ = enemy_on_floor(kind, 8.0, None, |mook, ex| {
            (mook.facing, mook.vel, ex.blast_x, ex.hp) = (1.0, vel, blast_x, 1);
            mook.grounded = vel.y == 0.0;
            ex.flinch(mook, 1, 100.0);
            let expected = if turns { (-1.0, 0.0) } else { (1.0, vel.x) };
            let case = format!("{kind:?} {vel} {blast_x}");
            assert_eq!(ex.reflexes.stumbles(), stumbles, "{case}");
            assert_eq!((mook.facing, mook.vel.x), expected, "{case}");
        });
    }
}
