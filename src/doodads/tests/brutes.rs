//! The bruiser and his charge.

use std::time::Duration;

use bevy::prelude::*;

use super::{body_cell, enemy_on_floor, gun_cell, step, test_player};
use crate::audio::Sfx;
use crate::doodads::brutes::update_brute_charges;
use crate::doodads::enemy_bullets::EnemyBullet;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_spawn::spawn_mook_entity;
use crate::doodads::mooks::{Mook, MookExtra, update_mooks};
use crate::doodads::{DoodadSprites, feet_of};
use crate::player::{Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

/// One moment of a brute: position, speed, facing, and body cell.
#[derive(Debug, Clone, Copy)]
struct BruteFrame {
    feet: Vec2,
    vel_x: f32,
    facing: f32,
    cell: (i32, i32),
    hero_dead: bool,
}

/// A brute at x = 300 on a floor with the top at y = 8. He faces right.
fn brute_app(hero: Vec2) -> (App, Entity) {
    let (mut app, brute) =
        enemy_on_floor(MookKind::AlienBrute, 8.0, Some(hero), |_, ex| ex.hp = 100);
    let health = crate::terrain::TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(health);
    app.init_resource::<crate::terrain::TerrainDirty>();
    let world = app.world_mut();
    if let Ok(player) = world.query_filtered::<Entity, With<Player>>().single(world) {
        world.entity_mut(player).insert(PlayerLife::default());
    }
    app.add_systems(Update, update_brute_charges.after(update_mooks));
    (app, brute)
}

fn watch_brute(app: &mut App, brute: Entity, seconds: f32) -> Vec<BruteFrame> {
    let frames = (seconds * 60.0).round() as usize;
    (0..frames)
        .map(|_| {
            step(app);
            let world = app.world_mut();
            let hero_dead = world
                .query::<&PlayerLife>()
                .iter(world)
                .any(|life| life.dead);
            let mook = world.get::<Mook>(brute).unwrap();
            BruteFrame {
                feet: feet_of(world.get::<Transform>(brute).unwrap(), 31.0),
                vel_x: mook.vel.x,
                facing: mook.facing,
                cell: body_cell(app, brute),
                hero_dead,
            }
        })
        .collect()
}

/// Too high for the horns of the brute, but in his sight and in reach.
const ABOVE_BRUTE: f32 = 34.0;

/// `AlienBrute.AddSpeedRight`: he stands on the frames 0, 1, 10, and 11,
/// which last longer.
#[test]
fn a_brute_stomps_towards_a_distant_hero() {
    let (mut app, brute) = brute_app(Vec2::new(590.0, 8.0));
    // `FullyAlert`: he waits 0.42 s.
    let frames = watch_brute(&mut app, brute, 0.4);
    assert!(frames[1..].iter().all(|f| f.vel_x == 0.0), "{frames:?}");
    let start = frames.last().unwrap().feet.x;
    let frames = watch_brute(&mut app, brute, 3.0);
    let pace = (frames.last().unwrap().feet.x - start) / 3.0;
    assert!((21.0..27.0).contains(&pace), "{pace}");
    let walk = &frames[4..];
    assert!(walk.iter().all(|f| f.cell.1 == 1), "{walk:?}");
    let stands = |f: &BruteFrame| matches!(f.cell.0, 0 | 1 | 10 | 11);
    for pair in walk.windows(2) {
        // The first frame after a step still belongs to it.
        if stands(&pair[0]) == stands(&pair[1]) {
            let speeds = if stands(&pair[1]) {
                0.0..=0.0
            } else {
                25.0..=33.0
            };
            assert!(speeds.contains(&pair[1].vel_x), "{pair:?}");
        }
    }
}

/// `AlienBruteAI.DoAlertedThink` and `AlienBrute.Update`.
#[test]
fn a_brute_charges_past_the_hero_skids_and_rests() {
    let hero = Vec2::new(420.0, ABOVE_BRUTE);
    let (mut app, brute) = brute_app(hero);
    let frames = watch_brute(&mut app, brute, 6.0);
    let first = frames.iter().position(|f| f.cell.1 == 5).unwrap();
    let time = first as f32 / 60.0;
    assert!((0.4..0.5).contains(&time), "{time}");

    let charge: Vec<_> = frames[first..]
        .iter()
        .take_while(|f| f.cell.1 == 5)
        .collect();
    assert!(charge.iter().all(|f| f.facing == 1.0));
    assert_eq!(charge.iter().map(|f| f.vel_x).fold(0.0, f32::max), 160.0);
    assert!(charge[20].vel_x == 160.0, "{:?}", charge[20]);

    // `skidToHaltDecel`: from 66 px/s down by 100 px/s a second.
    let skid: Vec<_> = frames[first + charge.len()..]
        .iter()
        .take_while(|f| f.cell == (12, 2))
        .collect();
    assert!((38..=41).contains(&skid.len()), "{}", skid.len());
    assert!(
        skid[0].vel_x > 62.0 && skid[0].vel_x <= 66.0,
        "{:?}",
        skid[0]
    );
    assert!(skid[0].feet.x > hero.x, "{:?}", skid[0]);

    // He stands with his back to the hero and only then turns around.
    let after = &frames[first + charge.len() + skid.len()..];
    let rest = after.iter().take_while(|f| f.cell == (0, 0)).count();
    let total = (skid.len() + rest) as f32 / 60.0;
    assert!((0.73..=1.55).contains(&total), "{total}");
    assert!(after[..rest - 1].iter().all(|f| f.facing == 1.0));
    let next = &after[rest + 5];
    assert_eq!((next.facing, next.cell.1), (-1.0, 5), "{next:?}");
}

/// `AlienBrute.damageDelay`: only a charge hurts, and only after 0.3 s.
#[test]
fn a_brute_hurts_the_hero_only_in_a_charge() {
    let (mut app, brute) = brute_app(Vec2::new(340.0, 8.0));
    let frames = watch_brute(&mut app, brute, 2.0);
    let first = frames.iter().position(|f| f.cell.1 == 5).unwrap();
    assert!(frames[..first + 17].iter().all(|f| !f.hero_dead));

    let (mut app, brute) = brute_app(Vec2::new(390.0, 8.0));
    let frames = watch_brute(&mut app, brute, 2.0);
    let hit = frames.iter().find(|f| f.hero_dead).expect("the hero dies");
    // `HitLivingUnits`: 16 px in front of him, 7 px of reach, and the 8 px
    // of the hero, less the way of one frame or two.
    let gap = 390.0 - hit.feet.x;
    assert!((25.6..=31.0).contains(&gap), "{gap}");

    let (mut app, brute) = brute_app(Vec2::new(312.0, 8.0));
    let mut extra = app.world_mut().get_mut::<MookExtra>(brute).unwrap();
    extra.brute.on = true;
    extra.brute.rest = 9.0;
    let frames = watch_brute(&mut app, brute, 2.0);
    assert!(frames.iter().all(|f| !f.hero_dead), "a touch does no harm");
}

/// `AlienBrute.Update`: both rays, 25 px ahead at 10 and 23 px above the
/// feet, do 15 damage.
#[test]
fn a_charging_brute_breaks_the_walls_in_his_way() {
    let hero = Vec2::new(460.0, ABOVE_BRUTE);
    let (mut app, brute) = brute_app(hero);
    // The wall is built after he has seen the hero.
    watch_brute(&mut app, brute, 0.3);
    for row in 1..=3 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][24] = 1;
    }
    let frames = watch_brute(&mut app, brute, 1.6);
    let grid = app.world().resource::<TerrainGrid>();
    let column: Vec<u8> = (0..=3).map(|row| grid.cells[row][24]).collect();
    assert_eq!(column, [1, 0, 0, 1]);
    let at_wall = frames.iter().find(|f| f.feet.x > 384.0).unwrap();
    assert_eq!(at_wall.vel_x, 160.0, "{at_wall:?}");
}

/// `AlienBrute.HeadCollision` of a steel block: `blindTime` 1.2 s and a
/// wait of 1.6 s.
#[test]
fn steel_throws_a_charging_brute_back_and_dazes_him() {
    let hero = Vec2::new(460.0, ABOVE_BRUTE);
    let (mut app, brute) = brute_app(hero);
    watch_brute(&mut app, brute, 0.3);
    for row in 1..=3 {
        app.world_mut().resource_mut::<TerrainGrid>().cells[row][24] = 13;
    }
    let frames = watch_brute(&mut app, brute, 4.0);
    let hit = frames.iter().position(|f| f.vel_x == -70.0).unwrap();
    // The face of the wall is at 376, and he is 24 px wide on each side.
    let nearest = frames.iter().map(|f| f.feet.x).fold(0.0, f32::max);
    assert!((349.0..=352.1).contains(&nearest), "{nearest}");
    let dazed = frames[hit + 1..]
        .iter()
        .take_while(|f| f.cell.1 != 5)
        .count();
    assert!((94..=98).contains(&dazed), "{dazed}");
    let grid = app.world().resource::<TerrainGrid>();
    assert!((1..=3).all(|row| grid.cells[row][24] == 13));
}

/// `Map.HitLivingUnits(-15)` hurts everybody but the brute himself.
#[test]
fn a_charging_brute_kills_the_enemies_in_his_way() {
    let hero = Vec2::new(460.0, ABOVE_BRUTE);
    let (mut app, brute) = brute_app(hero);
    // The second one stands on a block above the way.
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][25] = 1;
    let [near, high] = [8.0, 56.0].map(|y| {
        let mook = Mook {
            vel: Vec2::ZERO,
            facing: -1.0,
            grounded: true,
            frame: 0,
            frame_counter: 0.0,
            gun_frame: 0,
            fire_timer: 9.0,
            fire_anim: 0.0,
            alive: true,
            gun: Entity::PLACEHOLDER,
            stun: 9.0,
        };
        let extra = MookExtra { hp: 3, ..default() };
        app.world_mut()
            .spawn((
                mook,
                extra,
                Sprite::default(),
                Transform::from_xyz(400.0, y + SPRITE_OFFSET_Y, 0.0),
            ))
            .id()
    });
    watch_brute(&mut app, brute, 1.6);
    assert!(app.world().get_entity(near).is_err());
    assert!(app.world().get_entity(high).is_ok());
    assert_eq!(app.world().get::<MookExtra>(brute).unwrap().hp, 100);
}

/// `AlienBrute.Land`: he rests after a hard landing and dies only of a
/// fall of 81 px.
#[test]
fn a_brute_survives_a_fall_of_four_blocks() {
    for (feet_y, survives) in [(72.0, true), (104.0, false)] {
        let (mut app, brute) = enemy_on_floor(MookKind::AlienBrute, feet_y, None, |_, ex| {
            ex.hp = 100;
        });
        let mut landed = vec![];
        for _ in 0..60 {
            step(&mut app);
            if app.world().get_entity(brute).is_err() {
                break;
            }
            if app.world().get::<Mook>(brute).unwrap().grounded {
                landed.push(body_cell(&app, brute));
            }
        }
        assert_eq!(app.world().get_entity(brute).is_ok(), survives, "{feet_y}");
        if survives {
            landed.dedup();
            let crouch: Vec<_> = (12..18).map(|col| (col, 2)).collect();
            assert_eq!(landed[..6], crouch);
        }
    }
}

/// `MookBigGuy` and `SkinnedMook` are no troopers: rows 0 and 1 only.
#[test]
fn the_bruiser_keeps_the_minigun_level() {
    for kind in [MookKind::BigGuy, MookKind::Skinless] {
        let (mut app, enemy) = enemy_on_floor(kind, 8.0, None, |_, _| {});
        for _ in 0..30 {
            step(&mut app);
            let (col, row) = body_cell(&app, enemy);
            assert_eq!(gun_cell(&app, enemy), Some((col, row)), "{kind:?}");
        }
    }
}

/// The gun sprite of the bruiser is 36 px wide and 4 px ahead of the body.
#[test]
fn the_minigun_is_cut_and_placed_as_in_the_prefab() {
    for facing in [1.0, -1.0] {
        let (mut app, enemy) = enemy_on_floor(MookKind::BigGuy, 8.0, None, |mook, _| {
            mook.facing = facing;
            mook.stun = 9.0;
        });
        step(&mut app);
        let gun = app.world().get::<Mook>(enemy).unwrap().gun;
        let rect = app.world().get::<Sprite>(gun).unwrap().rect.unwrap();
        assert_eq!(rect.size(), Vec2::new(36.0, 32.0));
        let gun_pos = app.world().get::<Transform>(gun).unwrap().translation;
        let body_pos = app.world().get::<Transform>(enemy).unwrap().translation;
        assert_eq!(
            (gun_pos - body_pos).truncate(),
            Vec2::new(facing * 4.0, 0.0)
        );
    }
}

#[test]
fn big_guy_fires_rapid_minigun_burst_and_dog_leaps_to_bite_hero() {
    let mk_grid = || -> TerrainGrid {
        let mut cells = vec![vec![0u8; 20]; 10];
        cells[0].fill(1);
        TerrainGrid {
            width: 20,
            height: 10,
            cells,
            back: vec![vec![0u8; 20]; 10],
            ..default()
        }
    };
    // 1) MookBigGuy (`variation = 3`, `25 HP`) fires rapid 0.07 s minigun rounds.
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(mk_grid());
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
    let big = {
        let mut cmds = app.world_mut().commands();
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(140.0, 8.0),
            MookKind::BigGuy,
            false,
            true,
        )
    };
    app.world_mut().flush();
    assert_eq!(app.world().get::<MookExtra>(big).unwrap().hp, 25);
    app.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_mooks,
        )
            .chain(),
    );
    for _ in 0..90 {
        app.update();
    }
    let bullets = app
        .world_mut()
        .query::<&EnemyBullet>()
        .iter(app.world())
        .count();
    assert!(
        bullets >= 4,
        "MookBigGuy should fire a rapid minigun burst (got {bullets})"
    );

    // 2) MookDog (`variation = 5`) leaps toward hero and kills on bite contact.
    let mut app2 = App::new();
    app2.insert_resource(Time::<()>::default());
    app2.insert_resource(mk_grid());
    app2.insert_resource(DoodadSprites::default());
    app2.add_message::<Sfx>();
    app2.add_message::<VfxEvent>();
    let (player2, ptf2) = test_player(Vec2::new(60.0, 8.0));
    let pe2 = app2
        .world_mut()
        .spawn((
            player2,
            ptf2,
            Sprite::default(),
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
        ))
        .id();
    let dog = {
        let mut cmds = app2.world_mut().commands();
        spawn_mook_entity(
            &mut cmds,
            &sprites,
            Vec2::new(92.0, 8.0),
            MookKind::Dog,
            false,
            true,
        )
    };
    app2.world_mut().flush();
    app2.add_systems(
        Update,
        (
            |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
            update_mooks,
        )
            .chain(),
    );
    let mut leaped = false;
    for _ in 0..35 {
        app2.update();
        if app2.world().get::<Mook>(dog).is_some_and(|m| !m.grounded) {
            leaped = true;
        }
    }
    assert!(leaped, "MookDog should leap during attack lunge");
    assert!(
        app2.world().get::<PlayerLife>(pe2).unwrap().dead,
        "MookDog lunge bite must kill vulnerable hero"
    );
}
