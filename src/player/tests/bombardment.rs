//! `TriggerManager.CreateScriptedBombardment` and `ShellBombardment`.

use super::barrels::count;
use super::hanging::hall;
use super::*;
use crate::assets::local_assets_dir;
use crate::bombardment::Bomb;
use crate::doodads::{Mook, update_enemy_bullets};
use crate::enemies::{EnemyRocket, hit_missiles, update_rockets_and_ziplines};
use crate::fireballs::{FallCross, FallLine, Fireball, fly_fireballs, mark_falls};
use crate::level::{CAMPAIGN_MISSIONS, TriggerActionDef, TriggerKind, load_mission_level};
use crate::vehicles::Engine;

const FLOOR: f32 = 8.0;
/// Feet of the hero in [`hall`].
const HERO: f32 = 48.0;

fn bombed(bomb: Bomb, x: f32) -> App {
    let mut app = hall(0, None);
    app.add_systems(
        Update,
        (
            hit_missiles,
            update_rockets_and_ziplines,
            fly_fireballs,
            mark_falls,
            update_enemy_bullets,
        )
            .chain()
            .after(update_bullets),
    );
    let world = app.world_mut();
    bomb.send(&mut world.commands(), None, Vec2::new(x, FLOOR));
    world.flush();
    app
}

fn wait(app: &mut App, seconds: f32) {
    run_for(app, seconds, PlayerInput::default());
}

fn is_dead(app: &mut App) -> bool {
    let world = app.world_mut();
    world.query::<&PlayerLife>().single(world).unwrap().dead
}

fn shell(app: &mut App) -> Vec2 {
    let world = app.world_mut();
    let mut shells = world.query_filtered::<&Transform, With<EnemyRocket>>();
    shells.single(world).unwrap().translation.truncate()
}

/// Seconds until it hits the floor: 450 px at 281.25 px/s.
const FLIGHT: f32 = 1.6;

#[test]
fn a_shell_falls_aslant_onto_its_cross() {
    let mut app = bombed(Bomb::Shell, 200.0);
    assert_eq!(shell(&mut app), Vec2::new(500.0, FLOOR + 450.0));
    wait(&mut app, 1.0);
    let way = shell(&mut app) - Vec2::new(500.0 - 187.5, FLOOR + 450.0 - 281.25);
    assert!(way.length() < 6.0, "{way}");
    // The line reached the ground after 541 px at 660 px/s, 11 px in a frame.
    let world = app.world_mut();
    let mut crosses = world.query_filtered::<&Transform, With<FallCross>>();
    let cross = crosses.single(world).unwrap().translation.truncate();
    assert!(cross.distance(Vec2::new(200.0, FLOOR)) < 11.0, "{cross}");
    let mut voices = world.query::<&Engine>();
    let pitch = voices.single(world).unwrap().pitch;
    assert!((pitch - 1.5).abs() < 0.02, "it falls: {pitch}");

    wait(&mut app, FLIGHT - 1.0 - 0.1);
    assert_eq!(count::<EnemyRocket>(&mut app), 1);
    assert!(app.world().resource::<TerrainGrid>().is_solid(12, 0));
    wait(&mut app, 0.2);
    assert_eq!(count::<EnemyRocket>(&mut app), 0);
    assert_eq!(count::<FallLine>(&mut app), 0);
    assert!(!app.world().resource::<TerrainGrid>().is_solid(12, 0));
    assert!(!is_dead(&mut app));
}

/// `Projectile.Bounce` 3 px above the ground, and `DamageGround` within 30 px.
#[test]
fn a_shell_digs_two_blocks_deep_and_leaves_no_smoke() {
    let mut app = bombed(Bomb::Shell, 200.0);
    let floor = 5;
    let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
    for row in &mut grid.cells[..=floor] {
        row.fill(1);
    }
    let mut smoke = 0;
    for _ in 0..100 {
        step_app(&mut app, PlayerInput::default());
        let mut shown = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        smoke += shown
            .drain()
            .filter(|event| matches!(event, VfxEvent::RocketSmoke { .. }))
            .count();
    }
    assert_eq!(count::<EnemyRocket>(&mut app), 0);
    let grid = app.world().resource::<TerrainGrid>();
    let hollow = |row| (8..20).any(|col| !grid.is_solid(col, row as i32));
    assert!(hollow(floor) && hollow(floor - 1));
    assert!(!hollow(floor - 2));
    assert_eq!(smoke, 0);
}

/// `ExplodeUnits(..., range * 1.5, range * 0.8, ...)`.
#[test]
fn a_shell_kills_within_48_px() {
    for (away, dies) in [(40.0, true), (75.0, false)] {
        let mut app = bombed(Bomb::Shell, HERO + away);
        let mook = spawn_mook(&mut app, Vec2::new(HERO + away * 2.0, FLOOR), 1);
        app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
        wait(&mut app, FLIGHT + 0.1);
        assert_eq!(is_dead(&mut app), dies, "{away} px");
        let lives = app.world().get::<Mook>(mook).is_some_and(|m| m.alive);
        assert_eq!(!lives, dies, "the enemy at {away} px");
    }
}

/// `health`; `MakeEffects` does not ask who shot it down.
#[test]
fn a_shell_that_is_shot_down_hurts_the_hero_too() {
    let mut app = bombed(Bomb::Shell, HERO);
    let shoot = |app: &mut App, damage| {
        let (pos, reach) = (shell(app), Vec2::splat(4.0));
        app.world_mut().write_message(MissileHit {
            pos,
            reach,
            damage,
            delay: 0.0,
        });
        wait(app, 0.05);
    };
    wait(&mut app, 0.5);
    shoot(&mut app, 2);
    assert_eq!(count::<EnemyRocket>(&mut app), 1);
    shoot(&mut app, 1);
    assert_eq!(count::<EnemyRocket>(&mut app), 0);
    assert!(!is_dead(&mut app), "far above him");

    let mut app = bombed(Bomb::Shell, HERO);
    wait(&mut app, FLIGHT - 0.15);
    assert!(!is_dead(&mut app));
    shoot(&mut app, 3);
    assert!(is_dead(&mut app));
}

#[test]
fn the_fire_of_hell_falls_aslant_or_from_above() {
    for (bomb, from) in [
        (Bomb::Fire, Vec2::new(300.0, 450.0)),
        (Bomb::FireFromAbove, Vec2::new(0.0, 510.0)),
    ] {
        let mut app = bombed(bomb, 200.0);
        let world = app.world_mut();
        let mut balls = world.query_filtered::<&Transform, With<Fireball>>();
        let ball = balls.single(world).unwrap().translation.truncate();
        let at = Vec2::new(200.0, FLOOR) + from;
        assert!(ball.distance(at) < 7.0, "{bomb:?}: {ball}");
        assert_eq!(count::<FallLine>(&mut app), 1);
        wait(&mut app, 1.9);
        assert_eq!(count::<Fireball>(&mut app), 0);
        assert!(!app.world().resource::<TerrainGrid>().is_solid(12, 0));
    }
}

/// `BombardmentDoodad` and `ParadropDooadad`: 52 unseen switches lie in the levels.
#[test]
fn the_levels_have_their_bombs_and_paratroopers() {
    let root = local_assets_dir();
    let triggers = |id: &str| {
        let index = CAMPAIGN_MISSIONS.iter().position(|m| m.id == id).unwrap();
        let is_there = root.join(CAMPAIGN_MISSIONS[index].file).exists();
        is_there.then(|| load_mission_level(&root, index).triggers)
    };
    let bombs = |id: &str| {
        let actions = triggers(id)?.into_iter().flat_map(|t| t.actions);
        let bombs = actions.filter_map(|action| match action {
            TriggerActionDef::Bombardment { repeat, bomb, .. } => Some((repeat, bomb)),
            _ => None,
        });
        Some(bombs.collect::<Vec<_>>())
    };
    let Some(burning) = bombs("level_burning1") else {
        return;
    };
    assert!(burning.contains(&(true, Bomb::Shell)));
    let ends = |id: &str, bomb, many: usize| {
        let bombs = bombs(id).unwrap();
        assert!(
            bombs.ends_with(&vec![(false, bomb); many]),
            "{id}: {bombs:?}"
        );
    };
    ends("level_mammoth", Bomb::Shell, 9);
    ends("level_hell_portal", Bomb::Fire, 3);
    ends("level_megasatan", Bomb::FireFromAbove, 11);

    let propane = triggers("level_propane").unwrap();
    let last = propane.last().unwrap();
    assert_eq!(last.kind, TriggerKind::Area);
    assert_eq!((last.bottom_left, last.upper_right), ((54, 26), (58, 32)));
    let TriggerActionDef::SpawnMooks {
        col,
        row,
        mooks,
        suicide_mooks,
        parachute,
        ..
    } = last.actions[0]
    else {
        panic!("{last:?}");
    };
    // Measured in the running original: `SortOfFollow.maxY` is still 1000.
    assert_eq!((col, row), (64, 65));
    assert_eq!((mooks, suicide_mooks, parachute), (0, 2, true));
}
