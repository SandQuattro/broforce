//! Tests of the doodads, and the scenes that they share.

mod blocks;
mod bombers;
mod brutes;
mod cages;
mod checkpoints;
mod lives;
mod mooks;
mod players;
mod pure_evil;
mod shots;
mod spawning;

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::Sfx;
use crate::doodads::cages::{Cage, SaveMeBubble};
use crate::doodads::checkpoints::{Checkpoint, CheckpointFlag, update_checkpoints};
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_mind::Nature;
use crate::doodads::mooks::{Mook, MookExtra, MookGun, update_mooks};
use crate::doodads::pure_evil::PureEvil;
use crate::doodads::{DoodadSprites, spawn_doodads};
use crate::idle::Idle;
use crate::level::{LevelData, parse_level};
use crate::player::{Action, Player, SPRITE_OFFSET_Y};
use crate::scenes::{Acting, Order};
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

fn real_level() -> Option<LevelData> {
    let path = local_assets_dir().join("levels/level1a.full");
    let text = std::fs::read_to_string(&path).ok()?;
    Some(parse_level(&text).expect("level1a parses"))
}

fn spawn_world(level: LevelData) -> App {
    let root = local_assets_dir();
    let mut images = Assets::<Image>::default();
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let doodads = DoodadSprites::load(&root, &mut images);
    let render = doodads.clone();
    let grid = TerrainGrid::from_level(&level);
    let spawn_grid = grid.clone();
    let mut app = App::new();
    app.add_message::<crate::player::Explosion>();
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::TerrainHealth::from_grid(&grid));
    app.insert_resource(images);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(doodads);
    app.add_systems(Startup, move |mut commands: Commands| {
        spawn_doodads(&mut commands, &render, &terrain, &spawn_grid, &level);
    });
    app.update();
    app
}

fn advance_app(app: &mut App) {
    app.add_systems(
        Update,
        (|mut time: ResMut<Time>| {
            time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
        })
        .before(update_checkpoints),
    );
}

fn count<T: Component>(app: &mut App) -> usize {
    let mut q = app.world_mut().query::<&T>();
    q.iter(app.world()).count()
}

fn test_player(pos: Vec2) -> (Player, Transform) {
    (
        Player {
            spawn: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: false,
            ducking: false,
            on_ladder: false,
            wall_dir: 0,
            action: Action::Idle,
            frame: 0,
            frame_counter: 0.0,
            frame_rate: 0.0667,
            coyote: 0.0,
            jump_buffer: 0.0,
            jump_hold: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 6,
            using_special: false,
            special_thrown: false,
        },
        Transform::from_xyz(pos.x, pos.y + SPRITE_OFFSET_Y, 0.0),
    )
}

#[test]
fn real_level1a_spawns_all_gameplay_doodads() {
    let Some(level) = real_level() else {
        return;
    };
    let mut app = spawn_world(level);
    assert_eq!(count::<Cage>(&mut app), 2, "two cages");
    assert_eq!(count::<SaveMeBubble>(&mut app), 2, "two SaveMe bubbles");
    assert_eq!(count::<Checkpoint>(&mut app), 3, "three checkpoints");
    assert_eq!(count::<CheckpointFlag>(&mut app), 3, "three flags");
    assert_eq!(count::<PureEvil>(&mut app), 1, "one PureEvil (Satan)");
    assert_eq!(count::<Mook>(&mut app), 4, "four mooks");
    assert_eq!(count::<MookGun>(&mut app), 4, "four mook guns");
}

#[test]
fn level_scoped_loaders_cover_every_campaign_level_without_missing_sprites() {
    let root = local_assets_dir();
    if !root.join("levels/level1a.full").exists() {
        return;
    }
    let total = crate::level::CampaignKind::WorldMap.mission_count();
    let mut full_images = Assets::<Image>::default();
    let _full_doodads = DoodadSprites::load(&root, &mut full_images);
    let full_count = full_images.len();

    let mut failures = Vec::new();
    for idx in 0..total {
        let level =
            crate::level::load_campaign_level(&root, crate::level::CampaignKind::WorldMap, idx);
        let grid = TerrainGrid::from_level(&level);
        let mut images = Assets::<Image>::default();
        let terrain = L1TerrainSprites::load_for_level(&root, &level, &mut images);
        let before_doodads = images.len();
        let doodads = DoodadSprites::load_for_level(&root, &level, &grid, &mut images);
        let doodad_count = images.len() - before_doodads;
        if idx == 0 {
            assert!(
                doodad_count < full_count / 4,
                "level 1a should load far fewer doodad textures than full DoodadSprites ({doodad_count} vs {full_count})"
            );
        }
        let before_bosses = images.len();
        let interactive =
            crate::bosses::InteractiveSprites::load_for_level(&root, &level, &grid, &mut images);
        let final_boss =
            crate::final_bosses::FinalBossSprites::load_for_level(&root, &level, &mut images);
        if idx == 0 {
            assert_eq!(
                images.len() - before_bosses,
                0,
                "level 1a should load 0 interactive/final-boss textures"
            );
        }
        let extraction =
            crate::extraction::ExtractionSprites::load_with_doodads(&root, &mut images, &doodads);

        let mut app = App::new();
        app.insert_resource(images);
        let spawn_grid = grid.clone();
        app.add_systems(Startup, move |mut commands: Commands| {
            spawn_doodads(&mut commands, &doodads, &terrain, &spawn_grid, &level);
            crate::enemies::spawn_world_hazards_and_bosses(
                &mut commands,
                &doodads,
                Some(&extraction),
                &spawn_grid,
                &level,
            );
            crate::bosses::spawn_interactive_and_bosses(
                &mut commands,
                &interactive,
                &spawn_grid,
                &level,
            );
            crate::final_bosses::spawn_final_bosses(
                &mut commands,
                &final_boss,
                &doodads,
                Some(&extraction),
                &spawn_grid,
                &level,
            );
        });
        app.update();

        let default_handle = Handle::<Image>::default();
        let mut missing = Vec::new();
        for (sprite, tf) in app
            .world_mut()
            .query::<(&Sprite, &Transform)>()
            .iter(app.world())
        {
            if sprite.image == default_handle && sprite.rect.is_some() {
                missing.push((sprite.rect, sprite.custom_size, tf.translation));
            }
        }
        if !missing.is_empty() {
            failures.push(format!(
                "mission {idx}: {} missing, sample={:?}",
                missing.len(),
                &missing[..missing.len().min(3)]
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "missing textures across campaign:\n{}",
        failures.join("\n")
    );
}

/// One enemy that runs over a long floor (top at y = 8).
fn enemy_on_floor(
    kind: MookKind,
    feet_y: f32,
    hero: Option<Vec2>,
    setup: impl Fn(&mut Mook, &mut MookExtra),
) -> (App, Entity) {
    let mut grid = TerrainGrid {
        width: 60,
        height: 12,
        cells: vec![vec![0; 60]; 12],
        back: vec![vec![0; 60]; 12],
        ..default()
    };
    grid.cells[0].fill(1);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(DoodadSprites::default());
    app.add_message::<crate::player::Explosion>();
    app.add_message::<crate::player::EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    if let Some(pos) = hero {
        let (player, tf) = test_player(pos);
        app.world_mut().spawn((player, tf, Sprite::default()));
    }
    let gun = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::default(),
            Visibility::Hidden,
            MookGun,
        ))
        .id();
    let mut mook = Mook {
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: feet_y <= 8.0,
        frame: 0,
        frame_counter: 0.0,
        gun_frame: 0,
        fire_timer: 5.0,
        fire_anim: 0.0,
        alive: true,
        gun,
        stun: 0.0,
    };
    let mut extra = MookExtra {
        kind,
        hp: 1,
        was_grounded: mook.grounded,
        fall_start_y: feet_y,
        ..default()
    };
    setup(&mut mook, &mut extra);
    let enemy = app
        .world_mut()
        .spawn((
            mook,
            extra,
            Sprite::default(),
            Transform::from_xyz(300.0, feet_y + kind.frame_dims().2, 0.0),
        ))
        .id();
    app.add_systems(Update, update_mooks);
    (app, enemy)
}

/// Without the pauses of a calm enemy.
fn walk_on(app: &mut App, enemy: Entity) {
    let world = app.world_mut();
    world.get_mut::<Idle>(enemy).unwrap().walk_to(900.0);
    let mut ex = world.get_mut::<MookExtra>(enemy).unwrap();
    if ex.kind.is_dog() {
        let way = Acting::new(vec![Order::Move((56, 1))]);
        world.entity_mut(enemy).insert(way);
    } else if Nature::of(ex.kind, false).is_some() {
        ex.mind.attract(Vec2::new(900.0, 8.0), 0.0);
        // He asks before he walks.
        for _ in 0..60 {
            let mook = app.world().get::<Mook>(enemy).unwrap();
            if mook.vel.x != 0.0 || mook.stun > 0.0 {
                break;
            }
            step(app);
        }
    }
}

fn step(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.update();
}

fn cell_of(rect: Rect) -> (i32, i32) {
    (
        (rect.min.x / rect.width()).round() as i32,
        (rect.min.y / rect.height()).round() as i32,
    )
}

/// Cell of the arms with the weapon, `None` while they are hidden.
fn gun_cell(app: &App, enemy: Entity) -> Option<(i32, i32)> {
    let gun = app.world().get::<Mook>(enemy).unwrap().gun;
    let shown = *app.world().get::<Visibility>(gun).unwrap() != Visibility::Hidden;
    shown.then(|| cell_of(app.world().get::<Sprite>(gun).unwrap().rect.unwrap()))
}

fn body_cell(app: &App, enemy: Entity) -> (i32, i32) {
    cell_of(app.world().get::<Sprite>(enemy).unwrap().rect.unwrap())
}

/// Fastest horizontal movement of one enemy in px/s.
fn top_speed(app: &mut App, enemy: Entity) -> f32 {
    let mut top = 0.0_f32;
    for _ in 0..40 {
        let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
        step(app);
        let moved = app.world().get::<Transform>(enemy).unwrap().translation.x - x;
        top = top.max(moved.abs() * 60.0);
    }
    top
}
