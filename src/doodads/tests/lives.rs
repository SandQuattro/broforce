//! The death of the hero, his lives, and the next bro.

use std::time::Duration;

use bevy::prelude::*;

use super::{real_level, test_player};
use crate::assets::local_assets_dir;
use crate::doodads::enemy_bullets::{EnemyBullet, update_enemy_bullets};
use crate::hud::HudLivesText;
use crate::parallax::TILE;
use crate::player::{BroUnlocks, PendingBroSwitch, Player, PlayerLives, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;

#[test]
fn enemy_bullet_marks_hero_dead_unless_invulnerable() {
    use crate::player::PlayerLife;
    let Some(level) = real_level() else {
        return;
    };
    let grid = TerrainGrid::from_level(&level);
    let feet = Vec2::new(
        level.spawn_tile.0 as f32 * TILE,
        level.spawn_tile.1 as f32 * TILE,
    );
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    let (player, tf) = test_player(feet);
    let player_e = app
        .world_mut()
        .spawn((player, tf, Sprite::default(), PlayerLife::default()))
        .id();
    let bullet = app
        .world_mut()
        .spawn((
            EnemyBullet {
                vel: Vec2::ZERO,
                life: 1.0,
            },
            Transform::from_xyz(feet.x, feet.y + 9.5, 0.0),
            Sprite::default(),
        ))
        .id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_enemy_bullets,
        )
            .chain(),
    );
    app.update();
    let life = app.world().entity(player_e).get::<PlayerLife>().unwrap();
    assert!(life.dead, "enemy bullet kills the hero");
    assert!((life.timer - 1.8).abs() < 0.001);
    assert!(app.world().get_entity(bullet).is_err(), "bullet despawns");

    // While he is invulnerable after his return, shots fly through him.
    {
        let mut life = app.world_mut().entity_mut(player_e);
        let mut life = life.get_mut::<PlayerLife>().unwrap();
        life.dead = false;
        life.invuln = 0.5;
    }
    let shot = EnemyBullet {
        vel: Vec2::ZERO,
        life: 1.0,
    };
    let place = Transform::from_xyz(feet.x, feet.y + 9.5, 0.0);
    let shot = app.world_mut().spawn((shot, place, Sprite::default())).id();
    app.update();
    let life = app.world().entity(player_e).get::<PlayerLife>().unwrap();
    assert!(!life.dead);
    assert!(app.world().get_entity(shot).is_ok());
}

#[test]
fn hero_death_delays_respawn_decrements_lives_and_swaps_bro() {
    use crate::assets::HudSprites;
    use crate::cutscene::{CutsceneQueue, SeenIntros};
    use crate::flow::MissionFail;
    use crate::hud::HudAvatar;
    use crate::player::{Action, ActiveBroDef, GunVisual, PlayerLife};
    let root = local_assets_dir();
    if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
        return; // assets/local is a gitignored local cache
    }
    let mut app = App::new();
    let mut images = Assets::<Image>::default();
    let def0 = crate::assets::bro_defs::BROS[0];
    let hud = HudSprites::load(&root, &mut images, &def0);
    let normal_avatar = hud.avatar.clone();
    let dead_avatar = hud.dead_avatar.clone();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(images);
    app.insert_resource(hud);
    app.insert_resource(ActiveBroDef(def0));
    app.insert_resource(BroUnlocks::default());
    app.insert_resource(PlayerLives(2));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(SeenIntros::default());
    app.insert_resource(MissionFail::default());
    let spawn = Vec2::new(48.0, 8.0);
    let player = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(300.0, 150.0, 0.0),
            Visibility::Inherited,
            Player {
                spawn,
                vel: Vec2::new(10.0, -20.0),
                facing: -1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 1,
                action: Action::Run,
                frame: 3,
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
            PlayerLife {
                dead: true,
                timer: 1.8,
                invuln: 0.0,
                hit_applied: false,
            },
        ))
        .id();
    let gun = app
        .world_mut()
        .spawn((Sprite::default(), GunVisual, Visibility::Inherited))
        .id();
    let lives_sprite = app
        .world_mut()
        .spawn((Sprite::default(), HudLivesText))
        .id();
    let avatar_sprite = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_player_life,
        )
            .chain(),
    );
    // On death the life is spent at once, HUD shows LIVES 1 + the skull
    // avatar, the body uses the grounded death frame and the gun hides.
    app.update();
    assert_eq!(app.world().resource::<PlayerLives>().0, 1);
    assert_eq!(
        app.world().get::<Sprite>(lives_sprite).unwrap().image,
        app.world().resource::<HudSprites>().lives[1]
    );
    assert_eq!(
        app.world().get::<Sprite>(avatar_sprite).unwrap().image,
        dead_avatar
    );
    let body_sprite = app.world().get::<Sprite>(player).unwrap();
    assert_eq!(body_sprite.rect, Some(Rect::new(160.0, 0.0, 192.0, 32.0)));
    assert_eq!(
        *app.world().entity(gun).get::<Visibility>().unwrap(),
        Visibility::Hidden
    );
    assert_eq!(
        *app.world().entity(player).get::<Visibility>().unwrap(),
        Visibility::Inherited
    );
    assert!(app.world().entity(player).get::<PlayerLife>().unwrap().dead);
    // After the 1.8 s respawn delay the hero returns at the checkpoint.
    for _ in 0..115 {
        app.update();
    }
    let life = app.world().entity(player).get::<PlayerLife>();
    let life = life.unwrap();
    assert!(!life.dead);
    // `TestVanDammeAnim.Start`.
    assert!((1.8..=2.0).contains(&life.invuln), "{}", life.invuln);
    let tf = app.world().entity(player).get::<Transform>().unwrap();
    assert!((tf.translation.x - spawn.x).abs() < 0.01);
    assert!((tf.translation.y - (spawn.y + SPRITE_OFFSET_Y)).abs() < 0.01);
    assert_eq!(
        *app.world().entity(player).get::<Visibility>().unwrap(),
        Visibility::Inherited
    );
    assert_eq!(
        *app.world().entity(gun).get::<Visibility>().unwrap(),
        Visibility::Inherited
    );
    assert_eq!(app.world().resource::<PlayerLives>().0, 1);
    assert_eq!(
        app.world().get::<Sprite>(avatar_sprite).unwrap().image,
        normal_avatar
    );
    let next = app.world().resource::<PendingBroSwitch>().0;
    // Before freeing any cage, only Rambro (id 0) is unlocked, so death
    // respawns as Rambro with no intro cutscene (`Player.RespawnBro(false)`).
    assert_eq!(
        next.map(|d| d.id),
        Some(crate::assets::bro_defs::BROS[0].id)
    );
    assert_eq!(app.world().resource::<CutsceneQueue>().0, None);
}

#[test]
fn bro_unlocks_match_original_rescue_progression_and_death_pool() {
    let mut unlocks = BroUnlocks::default();
    // Start: only Rambro (0) is unlocked; dying respawns Rambro, no intro.
    let (b0, intro0) = unlocks.select_next_bro(0, false);
    assert_eq!((b0.id, intro0), (0, false));

    // 1st rescue (`freed_bros = 1`): unlocks Brommando (1) + plays intro.
    unlocks.free_bro();
    let (b1, intro1) = unlocks.select_next_bro(0, true);
    assert_eq!(b1.id, 1);
    assert!(intro1);

    // Dying as Brommando respawns strictly from unlocked pool {0, 1} -> Rambro (0),
    // never an unopened bro like B.A. Broracus (2), and plays no intro.
    let (respawn, intro_r) = unlocks.select_next_bro(1, false);
    assert_eq!(respawn.id, 0);
    assert!(!intro_r);

    // 2nd rescue (`freed_bros = 2`, below threshold 3): no new bro unlocked,
    // swaps within unlocked pool {0, 1} without intro.
    unlocks.free_bro();
    let (b2, intro2) = unlocks.select_next_bro(0, true);
    assert_eq!(b2.id, 1);
    assert!(!intro2);

    // 3rd rescue (`freed_bros = 3`): unlocks B.A. Broracus (2) + plays intro.
    unlocks.free_bro();
    let (b3, intro3) = unlocks.select_next_bro(1, true);
    assert_eq!(b3.id, 2);
    assert!(intro3);
}

#[test]
fn last_life_death_starts_mission_fail_instead_of_respawn() {
    use crate::assets::HudSprites;
    use crate::cutscene::{CutsceneQueue, SeenIntros};
    use crate::flow::MissionFail;
    use crate::hud::HudAvatar;
    use crate::player::{Action, ActiveBroDef, GunVisual, PlayerLife};
    let root = local_assets_dir();
    if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
        return;
    }
    let mut app = App::new();
    let mut images = Assets::<Image>::default();
    let def0 = crate::assets::bro_defs::BROS[0];
    let hud = HudSprites::load(&root, &mut images, &def0);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(images);
    app.insert_resource(hud);
    app.insert_resource(ActiveBroDef(def0));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(SeenIntros::default());
    app.insert_resource(MissionFail::default());
    let spawn = Vec2::new(48.0, 8.0);
    let player = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(300.0, 150.0, 0.0),
            Visibility::Inherited,
            Player {
                spawn,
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
            PlayerLife {
                dead: true,
                timer: 1.8,
                invuln: 0.0,
                hit_applied: false,
            },
        ))
        .id();
    app.world_mut()
        .spawn((Sprite::default(), GunVisual, Visibility::Inherited));
    app.world_mut().spawn((Sprite::default(), HudLivesText));
    app.world_mut().spawn((Sprite::default(), HudAvatar));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            crate::player::update_player_life,
        )
            .chain(),
    );
    app.update();
    assert_eq!(app.world().resource::<PlayerLives>().0, 0);
    // Airborne death uses falling death frame col 4.
    assert_eq!(
        app.world().get::<Sprite>(player).unwrap().rect,
        Some(Rect::new(128.0, 0.0, 160.0, 32.0))
    );
    assert!(!app.world().resource::<MissionFail>().active);
    for _ in 0..115 {
        app.update();
    }
    assert!(app.world().resource::<MissionFail>().active);
    assert!(app.world().entity(player).get::<PlayerLife>().unwrap().dead);
    assert!(app.world().resource::<PendingBroSwitch>().0.is_none());
    assert!(app.world().resource::<CutsceneQueue>().0.is_none());
}
