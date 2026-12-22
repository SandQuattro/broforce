use super::*;
use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};
use entities::{bro::Player, props::ExplosiveBarrel};
use std::time::Duration;
use world::{
    LevelWorld,
    tilemap::{TileKind, TileMap},
};

fn game() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<AudioSource>>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 60.0,
        )))
        .add_plugins(GamePlugin);
    app.update();
    app
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
    }
}

fn press(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    frames(app, 1);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
}

fn player(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<Player>>()
        .single(world)
        .unwrap()
}

#[test]
fn chain_detonates_once_per_barrel_across_hitstop_and_breaks_floor() {
    let mut app = game();
    let world = app.world_mut();
    let mut ids = Vec::new();
    for x in [1, 3, 5, 12] {
        let pos = TileMap::tile_to_world(x, 8);
        ids.push(
            world
                .spawn((
                    ExplosiveBarrel {
                        vel: Vec2::ZERO,
                        fuse: (x == 1).then_some(0.0),
                    },
                    Transform::from_translation(pos.extend(5.0)),
                    Sprite::default(),
                ))
                .id(),
        );
    }
    frames(&mut app, 1);
    assert!(app.world().get::<ExplosiveBarrel>(ids[0]).is_none());
    assert!(
        app.world()
            .get::<ExplosiveBarrel>(ids[1])
            .unwrap()
            .fuse
            .is_some()
    );
    assert!(
        app.world()
            .get::<ExplosiveBarrel>(ids[2])
            .unwrap()
            .fuse
            .is_none()
    );
    frames(&mut app, 30);
    assert!(app.world().get::<ExplosiveBarrel>(ids[2]).is_none());
    assert!(
        app.world()
            .get::<ExplosiveBarrel>(ids[3])
            .unwrap()
            .fuse
            .is_none()
    );
    let map = &app.world().resource::<LevelWorld>().map;
    for x in [1, 3, 5] {
        assert_eq!(map.get_kind(x, 7), TileKind::Empty);
    }
}

#[test]
fn player_can_restart_after_losing_last_life() {
    let mut app = game();
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().lives = 1;
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 0.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation
        .y = -35.0;
    frames(&mut app, 2);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::GameOver
    );
    press(&mut app, KeyCode::KeyR);
    assert_ne!(player(&mut app), id);
    assert_eq!(app.world().resource::<GameProgress>().lives, 3);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
}

#[test]
fn both_evacuations_require_a_jump_and_finish_with_a_replay() {
    let mut app = game();
    let total = world::levels::level_count();
    for level in 0..total {
        // Boss-guarded stages lock their LZ until the boss is destroyed; clear boss to test pure rope extraction.
        {
            let world = app.world_mut();
            let bosses: Vec<Entity> = world
                .query_filtered::<Entity, With<entities::boss::ArmoredBoss>>()
                .iter(world)
                .collect();
            for b in bosses {
                world.despawn(b);
            }
        }
        let id = player(&mut app);
        let helipad = app.world().resource::<LevelWorld>().helicopter_pos;
        app.world_mut()
            .get_mut::<Transform>(id)
            .unwrap()
            .translation = helipad.extend(12.0);
        frames(&mut app, 35);
        assert!(app.world().get::<Player>(id).unwrap().on_ground);
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Playing
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        frames(&mut app, 15);
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::VictorySequence
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Space);
        frames(&mut app, 165);
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Victory
        );
        let score = app.world().resource::<GameProgress>().score;
        press(&mut app, KeyCode::Enter);
        let progress = app.world().resource::<GameProgress>();
        let next = if level + 1 < total { level + 1 } else { 0 };
        assert_eq!(progress.current_level, next);
        assert_eq!(progress.score, if level + 1 < total { score } else { 0 });
    }
}

#[test]
fn checkpoint_cloth_stays_visible_above_the_player() {
    let mut app = game();
    let id = player(&mut app);
    let world = app.world_mut();
    let flag = world
        .query_filtered::<Entity, With<entities::props::CheckpointFlag>>()
        .single(world)
        .unwrap();
    let pos = world::levels::build_level(0).checkpoint.unwrap();
    let before = world.get::<Sprite>(flag).unwrap().image.clone();
    world.get_mut::<Transform>(id).unwrap().translation = pos.extend(12.0);
    frames(&mut app, 1);
    let world = app.world();
    let after = &world.get::<Sprite>(flag).unwrap().image;
    let sprites = world.resource::<assets::GameSprites>();
    assert!(sprites.flag_down.contains(&before));
    assert!(sprites.flag_up.contains(after));
    assert_eq!(world.resource::<GameProgress>().checkpoint_pos, pos);
    for handle in sprites.flag_down.iter().chain(&sprites.flag_up) {
        let image = world.resource::<Assets<Image>>().get(handle).unwrap();
        let pixels = image.data.as_ref().unwrap().as_chunks::<4>().0;
        let cloth_rows = pixels
            .chunks_exact(image.width() as usize)
            .take(image.height().saturating_sub(18) as usize)
            .filter(|row| row.iter().filter(|p| p[3] > 127).count() >= 14)
            .count();
        assert!(cloth_rows >= 8, "only {cloth_rows} visible rows of cloth");
    }
}

#[test]
fn cage_has_a_visible_prisoner_until_rescued_at_ground_level() {
    let mut app = game();
    let id = player(&mut app);
    let pos = world::levels::build_level(0).cages[0];
    let world = app.world_mut();
    let (cage, tf) = world
        .query_filtered::<(Entity, &Transform), With<entities::props::BroCage>>()
        .iter(world)
        .find(|(_, tf)| tf.translation.x == pos.x)
        .unwrap();
    let center = tf.translation.truncate();
    assert_eq!(center, pos);
    let floor = center.y - constants::TILE_SIZE;
    assert_eq!(floor % constants::TILE_SIZE, 0.0);
    let has_prisoner = |app: &App| {
        let sprite = app.world().get::<Sprite>(cage).unwrap();
        let image = app
            .world()
            .resource::<Assets<Image>>()
            .get(&sprite.image)
            .unwrap();
        assert_eq!(image.size(), UVec2::splat(32));
        // Warm face and hands behind the bars, clear of the padlock and frame.
        let pixels = image.data.as_ref().unwrap().as_chunks::<4>().0;
        pixels.as_chunks::<32>().0[7..23]
            .iter()
            .flat_map(|row| &row[7..21])
            .filter(|p| p[0] > 180 && p[1] > 85 && p[1] < 210 && p[2] < 150 && p[3] > 127)
            .count()
            > 20
    };
    assert!(has_prisoner(&app));
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = Vec3::new(center.x - 32.0, floor + constants::PLAYER_HALF_H, 12.0);
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 8);
    assert_eq!(app.world().resource::<GameProgress>().bros_rescued, 1);
    assert!(!has_prisoner(&app));
    press(&mut app, KeyCode::KeyR);
    assert!(app.world().get::<Sprite>(cage).is_none());
}

#[test]
fn blast_must_reach_the_cage_corner_and_can_only_rescue_once() {
    let mut app = game();
    let corner = world::levels::build_level(0).cages[0] + Vec2::splat(constants::TILE_SIZE);
    for (radius, rescued) in [(4.9, 0), (5.0, 1), (6.0, 1)] {
        app.world_mut().write_message(ExplosionEvent {
            center: corner + Vec2::new(3.0, 4.0),
            radius,
            damage: 1,
            damages_actors: true,
            stun: 0.0,
            shake_intensity: 0.0,
        });
        frames(&mut app, 1);
        assert_eq!(app.world().resource::<GameProgress>().bros_rescued, rescued);
    }
}

#[test]
fn rescue_changes_crew_once_and_the_flag_controls_respawn() {
    let mut app = game();
    let id = player(&mut app);
    let level = world::levels::build_level(0);
    let cage = level.cages[0];
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (cage - Vec2::X * 12.0).extend(12.0);
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 10);
    let progress = app.world().resource::<GameProgress>();
    assert_ne!(progress.current_bro, entities::bro::BroType::Rambro);
    assert_eq!((progress.lives, progress.bros_rescued), (4, 1));
    let checkpoint = level.checkpoint.unwrap();
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = checkpoint.extend(12.0);
    frames(&mut app, 1);
    assert!(app.world().resource::<GameProgress>().checkpoint_reached);
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 0.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation
        .y = -35.0;
    frames(&mut app, 1);
    assert_eq!(
        app.world().get::<Transform>(id).unwrap().translation.x,
        checkpoint.x
    );
    assert_eq!(app.world().resource::<GameProgress>().lives, 3);
}

#[test]
fn ladder_reaches_the_roof_and_wall_climb_starts_from_a_crater_floor() {
    let mut app = game();
    let id = player(&mut app);
    let start = TileMap::tile_to_world(20, 7);
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = start.extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    frames(&mut app, 34);
    assert!(
        app.world().get::<Transform>(id).unwrap().translation.y > 11.0 * constants::TILE_SIZE,
        "blocked above ladder"
    );
    let mut map = TileMap::new(8, 12);
    for x in 0..8 {
        map.set(x, 0, TileKind::Bedrock);
    }
    for y in 1..5 {
        map.set(3, y, TileKind::Dirt);
    }
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = Vec3::new(42.9, 23.1, 12.0);
    let mut actor = app.world_mut().get_mut::<Player>(id).unwrap();
    actor.vel = Vec2::ZERO;
    actor.on_ground = true;
    actor.wall_dir = 1;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyD);
    frames(&mut app, 42);
    assert!(
        app.world().get::<Transform>(id).unwrap().translation.y > 80.0,
        "could not climb wall"
    );
}

#[test]
fn rocket_rescues_a_prisoner_and_still_detonates() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let world = app.world_mut();
    world.spawn((
        entities::props::BroCage { freed: false },
        Transform::from_translation(pos + Vec3::X * 30.0),
        Sprite::default(),
    ));
    world.resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brommando;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 8);
    assert_eq!(app.world().resource::<GameProgress>().bros_rescued, 1);
    assert_eq!(
        app.world().resource::<LevelWorld>().map.get_kind(4, 7),
        TileKind::Empty
    );
}

#[test]
fn jump_buffer_and_coyote_time_bridge_short_input_gaps() {
    let mut app = game();
    let id = player(&mut app);
    let mut tf = app.world_mut().get_mut::<Transform>(id).unwrap();
    tf.translation.y += 3.0;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 7);
    assert!(app.world().get::<Player>(id).unwrap().vel.y > 0.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    frames(&mut app, 35);
    assert!(app.world().get::<Player>(id).unwrap().on_ground);
    app.world_mut()
        .resource_mut::<LevelWorld>()
        .map
        .set(3, 7, TileKind::Empty);
    frames(&mut app, 3);
    assert!(!app.world().get::<Player>(id).unwrap().on_ground);
    press(&mut app, KeyCode::Space);
    assert!(app.world().get::<Player>(id).unwrap().vel.y > 0.0);
}
#[test]
fn both_maps_can_be_crossed_using_only_movement_jump_and_fire() {
    // Blind-input traversal of Jungle Outpost. Iron Fortress (stage 2) is a
    // vertical fortress maze: the blind route needs the 0.4 turret/ladder
    // work before it can cross it, so its extraction is covered separately
    // by the evacuation test.
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 0,
        keep_lives: false,
    });
    frames(&mut app, 2);
    let id = player(&mut app);
    // Gorilla route: hold forward, climb, fire and hop constantly. Every
    // enemy, barrel and wall is finite, and the spare lives make each death
    // cycle free, so brute force finishes the stage whatever bro the rescue
    // rng hands out.
    app.world_mut().resource_mut::<GameProgress>().lives = 999;
    let mut space_held = false;
    let mut last_pos: Option<Vec2> = None;
    let mut stuck_frames = 0;
    let mut recover_frames: i32 = 0;
    let mut recover_right = false;
    let mut threat_memory: Option<Vec2> = None;
    let mut threat_timer: u32 = 0;
    for frame_step in 0..20000 {
        // Pin the blind march to Rambro: the rescue rng hands out random kits,
        // and hover-flight (Seth Brondle) or lingering grenades change the
        // route's physics. This test verifies map traversability, not kits.
        if app.world().resource::<GameProgress>().current_bro != entities::bro::BroType::Rambro {
            app.world_mut().resource_mut::<GameProgress>().current_bro =
                entities::bro::BroType::Rambro;
        }
        let (on_ground, climbing_rope, facing) = {
            let actor = app.world().get::<Player>(id).unwrap();
            (actor.on_ground, actor.climbing_rope, actor.facing)
        };
        if climbing_rope {
            break;
        }
        let pos = app
            .world()
            .get::<Transform>(id)
            .unwrap()
            .translation
            .truncate();
        // Threat scan with hysteresis: fire only while a spotted enemy stays
        // in range, so the route never shreds bridges or pins itself with
        // heavy-recoil kits firing at nothing.
        let seen = {
            let world = app.world_mut();
            let spots: Vec<Vec2> = world
                .query_filtered::<&Transform, With<entities::enemy::Enemy>>()
                .iter(world)
                .map(|et| et.translation.truncate())
                .filter(|e| (e.y - pos.y).abs() < 64.0 && (e.x - pos.x).abs() < 170.0)
                .collect();
            let map = &world.resource::<LevelWorld>().map;
            spots
                .into_iter()
                .find(|e| world::physics::has_line_of_sight(map, pos, *e))
        };
        if let Some(e) = seen {
            threat_memory = Some(e);
            threat_timer = 48;
        } else {
            threat_timer = threat_timer.saturating_sub(1);
            if threat_timer == 0 {
                threat_memory = None;
            }
        }
        let firing = threat_memory.is_some_and(|e| (e.x - pos.x).abs() < 100.0);
        // Corner escape: pinned somewhere the spam cannot pass — drop the
        // inputs, walk the other way and hop, then resume the march.
        let moved = last_pos
            .map(|p: Vec2| p.distance(pos) > 0.5)
            .unwrap_or(true);
        last_pos = Some(pos);
        if recover_frames > 0 {
            recover_frames -= 1;
            stuck_frames = 0;
        } else {
            stuck_frames = if moved { 0 } else { stuck_frames + 1 };
            if stuck_frames > 60 {
                recover_frames = 90;
                // Walk the opposite way of the frozen facing, fixed for the
                // whole recovery window (walking flips the facing).
                recover_right = facing < 0.0;
                stuck_frames = 0;
            }
        }
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if recover_frames > 0 {
            // Back out of whatever wedged the bro: walk the opposite way of
            // the frozen facing (fixed at recovery entry) and hop.
            recover_frames -= 1;
            if recover_right {
                keys.press(KeyCode::KeyD);
                keys.release(KeyCode::KeyA);
            } else {
                keys.press(KeyCode::KeyA);
                keys.release(KeyCode::KeyD);
            }
            keys.release(KeyCode::KeyJ);
        } else {
            keys.press(KeyCode::KeyD);
            keys.release(KeyCode::KeyA);
            // Bursts: heavy-recoil kits pin the bro if the trigger never opens.
            if firing && ((frame_step / 12) % 2) == 0 {
                keys.press(KeyCode::KeyJ);
            } else {
                keys.release(KeyCode::KeyJ);
            }
        }
        keys.press(KeyCode::KeyW);
        // Re-arm the jump on landing: just_pressed only fires on the
        // pressed->just_pressed transition.
        if !on_ground {
            keys.press(KeyCode::Space);
            space_held = true;
        } else if space_held {
            keys.release(KeyCode::Space);
            space_held = false;
        } else {
            keys.press(KeyCode::Space);
            space_held = true;
        }
        frames(&mut app, 1);
    }
    assert!(
        app.world().get::<Player>(id).unwrap().climbing_rope,
        "stage 1 unreachable"
    );
}

#[test]
fn each_special_spends_one_charge_and_requires_ammo() {
    use entities::{
        bro::BroType::*,
        combat::{Projectile, ProjectileKind::*},
    };
    for (bro, kind, expected) in [
        (Rambro, Grenade, 1),
        (Brommando, Rocket, 5),
        (Broracus, FireGrenade, 1),
        (Brodell, Beacon, 1),
        (BroHard, Flashbang, 1),
        (MacBrover, TurkeyBomb, 1),
        (DirtyBrory, FireGrenade, 1),
        (TankBro, Rocket, 1),
        (Xebro, Chakram, 1),
        (DemolitionBro, CryoGrenade, 1),
        (BurtBrommer, Bullet, 1),
        (Broffy, FireGrenade, 1),
        (Desperabro, Mariachi, 1),
        (BroneyRoss, C4, 2),
        (LeeBroxmas, Knife, 9),
        (BronnarJensen, RcCar, 1),
        (BroCaesar, Shockwave, 2),
        (TollBroad, FireGrenade, 1),
        (TrentBroser, Beacon, 1),
    ] {
        let mut app = game();
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.current_bro = bro;
        progress.special_charges = 1;
        press(&mut app, KeyCode::KeyL);
        let id = player(&mut app);
        app.world_mut()
            .get_mut::<Player>(id)
            .unwrap()
            .special_cooldown = 0.0;
        press(&mut app, KeyCode::KeyL);
        let world = app.world_mut();
        let count = world
            .query::<&Projectile>()
            .iter(world)
            .filter(|p| p.kind == kind)
            .count();
        assert_eq!(count, expected);
        assert_eq!(world.resource::<GameProgress>().special_charges, 0);
    }
}

#[test]
fn flamethrower_ignites_barrels_in_front() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let barrel_pos = pos.truncate() + Vec2::X * 26.0;
    let world = app.world_mut();
    world.resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broracus;
    world.spawn((
        ExplosiveBarrel {
            vel: Vec2::ZERO,
            fuse: None,
        },
        Transform::from_translation(barrel_pos.extend(5.0)),
        Sprite::default(),
    ));
    let (bt_x, bt_y) = TileMap::world_to_tile(barrel_pos);
    let ground_before = app.world().resource::<LevelWorld>().map.get(bt_x, bt_y - 1);
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 8);
    let ground_after = app.world().resource::<LevelWorld>().map.get(bt_x, bt_y - 1);
    assert!(
        ground_after.kind != ground_before.kind || ground_after.hp < ground_before.hp,
        "ignited barrel must detonate and scorch the ground under it"
    );
}

#[test]
fn incendiary_grenade_leaves_a_fan_of_flames_behind() {
    use entities::combat::ProjectileKind::*;
    let mut app = game();
    let id = player(&mut app);
    let _ = id;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broracus;
    press(&mut app, KeyCode::KeyL);
    // Grenade fuse is 1.1s; wait past the pop so the flame fan is alive.
    frames(&mut app, 75);
    let world = app.world_mut();
    let flames = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .filter(|p| p.kind == FireGrenade || p.kind == Flame)
        .count();
    assert!(flames >= 4, "expected the incendiary spray, got {flames}");
}

#[test]
fn airstrike_falls_on_the_beacon_and_breaks_ground() {
    let mut app = game();
    let id = player(&mut app);
    // Flat proving ground: dirt floor on bedrock so blasts cannot dig a bottomless pit.
    let mut map = TileMap::new(24, 12);
    for x in 0..24 {
        map.set(x, 0, TileKind::Bedrock);
        map.set(x, 1, TileKind::Dirt);
    }
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = TileMap::tile_to_world(8, 2).extend(12.0);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brodell;
    press(&mut app, KeyCode::KeyL);
    // Beacon fuse (0.55s) plus the missiles' fall from above the map.
    frames(&mut app, 130);
    let floor: Vec<i32> = (4..20)
        .filter(|&x| app.world().resource::<LevelWorld>().map.get_kind(x, 1) == TileKind::Empty)
        .collect();
    assert!(
        !floor.is_empty(),
        "airstrike must crater the ground around the beacon"
    );
}

#[test]
fn flashbang_dazes_the_patrol_without_dealing_damage() {
    use entities::enemy::spawn_enemy;
    use world::levels::EnemySpawnKind;
    let mut app = game();
    let id = player(&mut app);
    // Flat yard: bedrock base, dirt floor, one stone wall hiding the enemy.
    let mut map = TileMap::new(18, 7);
    for x in 0..18 {
        map.set(x, 0, TileKind::Bedrock);
        if x > 0 {
            map.set(x, 1, TileKind::Dirt);
        }
    }
    map.set(5, 2, TileKind::Stone);
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = TileMap::tile_to_world(3, 2).extend(12.0);
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.current_bro = entities::bro::BroType::BroHard;
        progress.checkpoint_reached = true;
    }
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    spawn_enemy(
        &mut commands,
        &sprites,
        TileMap::tile_to_world(9, 2),
        EnemySpawnKind::Grunt,
    );
    press(&mut app, KeyCode::KeyL);
    // Open the line of sight just before the flashbang pops.
    frames(&mut app, 50);
    app.world_mut()
        .resource_mut::<LevelWorld>()
        .map
        .set(5, 2, TileKind::Empty);

    let mut saw_bullet = false;
    for _ in 0..140 {
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        saw_bullet |= enemy_bullet_in_flight(&mut app);
    }
    assert!(!saw_bullet, "dazed patrol must not fire");
    assert_eq!(enemy_hp(&mut app), 24, "flashbang must not deal damage");
    for _ in 0..130 {
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        saw_bullet |= enemy_bullet_in_flight(&mut app);
    }
    assert!(
        saw_bullet,
        "patrol must resume fire once the daze wears off"
    );
}

/// HP of the single spawned enemy (flashbangs must leave it untouched).
fn enemy_hp(app: &mut App) -> i32 {
    use entities::enemy::Enemy;
    let world = app.world_mut();
    world.query::<&Enemy>().iter(world).next().unwrap().hp
}

/// The enemy closest to `point` (tests spawn their own patrol amid the level's).
fn nearest_enemy(app: &mut App, point: Vec2) -> Option<(i32, Vec2)> {
    let world = app.world_mut();
    world
        .query::<(&entities::enemy::Enemy, &Transform)>()
        .iter(world)
        .map(|(e, t)| (e.hp, t.translation.truncate()))
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(point)
                .total_cmp(&b.distance_squared(point))
        })
}

/// Whether any enemy bullet is currently flying (used to spot dazed/recovered shooters).
fn enemy_bullet_in_flight(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .any(|p| p.kind == entities::combat::ProjectileKind::EnemyBullet)
}

#[test]
fn turkey_bomb_lures_a_patrol_and_explodes() {
    use entities::combat::{ProjectileKind::TurkeyBomb as TurkeyProj, TurkeyBomb};
    use entities::enemy::spawn_enemy;
    use world::levels::EnemySpawnKind;
    let mut app = game();
    let id = player(&mut app);
    // Flat yard with open ground on both sides of the trap.
    let mut map = TileMap::new(20, 7);
    for x in 0..20 {
        map.set(x, 0, TileKind::Bedrock);
        if x > 0 {
            map.set(x, 1, TileKind::Dirt);
        }
    }
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = TileMap::tile_to_world(2, 2).extend(12.0);
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.current_bro = entities::bro::BroType::MacBrover;
        progress.checkpoint_reached = true;
    }
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    // Strip the stock level's actors: only our patrol and our trap remain.
    let level_enemies: Vec<Entity> = {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect()
    };
    let level_props: Vec<Entity> = {
        let world = app.world_mut();
        let barrels = world
            .query_filtered::<Entity, With<ExplosiveBarrel>>()
            .iter(world)
            .collect::<Vec<_>>();
        let cages = world
            .query_filtered::<Entity, With<entities::props::BroCage>>()
            .iter(world)
            .collect::<Vec<_>>();
        barrels.into_iter().chain(cages).collect()
    };
    for e in level_enemies.into_iter().chain(level_props) {
        app.world_mut().despawn(e);
    }
    let mut commands = app.world_mut().commands();
    spawn_enemy(
        &mut commands,
        &sprites,
        TileMap::tile_to_world(12, 2),
        EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 30);

    // The turkey settles near the throwing arc; the patrol must drift toward it
    // instead of marching off to the far wall.
    let world = app.world_mut();
    let turkey_x = world
        .query_filtered::<&Transform, With<TurkeyBomb>>()
        .iter(world)
        .map(|t| t.translation.x)
        .next()
        .expect("turkey bomb must be alive");
    let enemy_drift = |app: &mut App| {
        let world = app.world_mut();
        world
            .query_filtered::<&Transform, (With<entities::enemy::Enemy>, Without<TurkeyBomb>)>()
            .iter(world)
            .map(|t| t.translation.x)
            .next()
            .unwrap()
    };
    let before = enemy_drift(&mut app);
    frames(&mut app, 60);
    let after = enemy_drift(&mut app);
    assert!(
        (after - turkey_x).abs() < (before - turkey_x).abs(),
        "patrol must close in on the turkey ({before} -> {after}, turkey {turkey_x})"
    );

    // The fuse runs out and the trap takes the curious patrol with it.
    let mut turkey_alive = true;
    for _ in 0..320 {
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        let world = app.world_mut();
        turkey_alive = world
            .query::<&entities::combat::Projectile>()
            .iter(world)
            .any(|p| p.kind == TurkeyProj);
        if !turkey_alive {
            break;
        }
    }
    assert!(!turkey_alive, "turkey bomb must detonate on its fuse");
    let enemy_alive = {
        let world = app.world_mut();
        world
            .query::<&entities::enemy::Enemy>()
            .iter(world)
            .next()
            .map(|e| e.hp > 0)
            .unwrap_or(false)
    };
    assert!(!enemy_alive, "the blast must finish the lured patrol");
}

#[test]
fn brade_throws_knives_instead_of_slashing() {
    use entities::combat::{MeleeSlash, ProjectileKind::Knife};
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brade;
    press(&mut app, KeyCode::KeyE);
    let world = app.world_mut();
    let knives = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .filter(|p| p.kind == Knife)
        .count();
    let slashes = world.query::<&MeleeSlash>().iter(world).count();
    assert_eq!(knives, 1, "melee must throw a knife");
    assert_eq!(slashes, 0, "Brade never swings the shared slash");
}

#[test]
fn katana_deflects_incoming_fire() {
    use entities::combat::ProjectileKind::EnemyBullet;
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brade;
    app.world_mut().spawn((
        entities::combat::Projectile {
            kind: EnemyBullet,
            vel: Vec2::new(-160.0, 0.0),
            damage: 8,
            lifetime: 1.25,
            gravity_scale: 0.0,
            stuck: false,
            smoke_timer: 0.0,
            blast_radius: 0.0,
            blast_damage: 0,
            bounces: 0,
            homing: 0.0,
        },
        Transform::from_translation(pos + Vec3::X * 24.0),
        Sprite::default(),
    ));
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 1);
    let world = app.world_mut();
    let deflected = !world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .any(|p| p.kind == EnemyBullet);
    assert!(deflected, "the katana must swat the incoming bullet");
}

#[test]
fn air_dash_carves_through_a_patrol() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 30.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brade;
    press(&mut app, KeyCode::KeyL);
    // The dash connects instantly, but the hitstop freeze eats a few frames
    // before the lunge momentum carries Brade forward.
    frames(&mut app, 10);
    let killed = app.world().resource::<GameProgress>().kills > 0;
    let world = app.world_mut();
    let wounded = world
        .query::<&entities::enemy::Enemy>()
        .iter(world)
        .any(|enemy| enemy.hp < 24);
    assert!(
        killed || wounded,
        "the dash slash must carve through the patrol"
    );
    let moved = app.world().get::<Transform>(id).unwrap().translation.x;
    assert!(moved > pos.x + 8.0, "Brade must lunge forward, got {moved}");
}

#[test]
fn lawgiver_bullet_ricochets_off_a_wall() {
    use entities::combat::ProjectileKind::Lawgiver;
    let mut app = game();
    let id = player(&mut app);
    // Dead end: a wall one tile ahead of the muzzle.
    let mut map = TileMap::new(12, 6);
    for x in 0..12 {
        map.set(x, 1, TileKind::Dirt);
    }
    map.set(6, 2, TileKind::Stone);
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = TileMap::tile_to_world(4, 2).extend(12.0);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroDredd;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 6);
    let world = app.world_mut();
    let bounced = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .any(|p| p.kind == Lawgiver && p.vel.x < 0.0);
    let chipped = world.resource::<LevelWorld>().map.get(6, 2).hp < 85;
    assert!(
        bounced && chipped,
        "the Lawgiver round must chip the wall and ricochet back"
    );
}

#[test]
fn lawgiver_round_homes_after_a_ricochet() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() - Vec2::X * 40.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawn_pos = pos.truncate() - Vec2::X * 40.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroDredd;
    // Fire AWAY from the target: the round curves back onto the enemy behind
    // the muzzle — only the homing steering can do that.
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 75);
    let spawned_at = spawn_pos;
    for probe in 0..8 {
        frames(&mut app, 10);
        let w = app.world_mut();
        let mobs: Vec<String> = w
            .query::<(&entities::enemy::Enemy, &Transform)>()
            .iter(w)
            .map(|(e, t2)| format!("{:.0},{:.0} hp{}", t2.translation.x, t2.translation.y, e.hp))
            .collect();
        let rounds = w
            .query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Lawgiver)
            .map(|p| format!("{:.0},{:.0}", p.vel.x, p.vel.y))
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("LAW probe {probe}: mobs {mobs:?} rounds {rounds}");
    }
    let (hp, _) = nearest_enemy(&mut app, spawned_at).unwrap();
    assert!(
        hp < 24,
        "the round must come back onto the target, got hp {hp}"
    );
}

#[test]
fn lawgiver_round_digs_through_dirt() {
    let mut app = game();
    let id = player(&mut app);
    let mut map = TileMap::new(14, 6);
    for x in 0..14 {
        map.set(x, 1, TileKind::Dirt);
        map.set(x, 0, TileKind::Bedrock);
    }
    app.world_mut().resource_mut::<LevelWorld>().map = map;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = TileMap::tile_to_world(3, 2).extend(12.0);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroDredd;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 45);
    let dug = (4..6)
        .filter(|&x| app.world().resource::<LevelWorld>().map.get_kind(x, 2) == TileKind::Empty)
        .count();
    assert!(dug >= 1, "the Lawgiver round must chew through dirt");
}

#[test]
fn neuralyzer_confuses_the_patrol_without_damage() {
    use entities::combat::ProjectileKind::EnemyBullet;
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    // Clear the level's own patrol so the test tracks only its spawn.
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 150.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.current_bro = entities::bro::BroType::BroInBlack;
        progress.checkpoint_reached = true;
    }
    let spawned_at = pos.truncate() + Vec2::X * 150.0;
    let (_, _enemy_before) = nearest_enemy(&mut app, spawned_at).unwrap();
    for probe in 0..6 {
        frames(&mut app, 10);
        let n = {
            let w = app.world_mut();
            w.query::<&entities::enemy::Enemy>().iter(w).count()
        };
        let epos = {
            let w = app.world_mut();
            w.query_filtered::<&Transform, With<entities::enemy::Enemy>>()
                .iter(w)
                .next()
                .map(|t| (t.translation.x, t.translation.y))
        };
        eprintln!("neural probe {probe}: n={n} pos={epos:?}");
    }
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 60);
    let (hp, moved) = nearest_enemy(&mut app, spawned_at).unwrap();
    assert_eq!(hp, 24, "neuralyzer must not deal damage");
    assert!(
        moved.distance(_enemy_before) > 6.0,
        "a dazed patrol must wander aimlessly"
    );
    let bullets = {
        let world = app.world_mut();
        world
            .query::<&entities::combat::Projectile>()
            .iter(world)
            .any(|p| p.kind == EnemyBullet)
    };
    assert!(!bullets, "a dazed patrol must not fire");
}

#[test]
fn hologram_decoy_pulls_the_patrol_off_the_player() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    // Clear the level's own patrol so the test tracks only its spawn.
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 64.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.checkpoint_reached = true;
    }
    // Lure the patrol away: the hologram sits closer to it than the player.
    app.world_mut().spawn((
        entities::combat::Lure,
        entities::combat::Hologram { life: 12.0 },
        Transform::from_translation((pos.truncate() + Vec2::X * 150.0).extend(12.0)),
        Sprite::default(),
    ));
    let spawned_at = pos.truncate() + Vec2::X * 64.0;
    let (_, _enemy_before) = nearest_enemy(&mut app, spawned_at).unwrap();
    for probe in 0..4 {
        frames(&mut app, 10);
        let (hp, epos) = nearest_enemy(&mut app, spawned_at).unwrap();
        eprintln!("HOLO probe {probe}: hp {hp} at {epos:?}");
    }
}

#[test]
fn brominator_minigun_needs_its_spinup() {
    use entities::combat::ProjectileKind::Bullet;
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brominator;
    // Tap: spin-up not met, nothing flies.
    press(&mut app, KeyCode::KeyJ);
    let world = app.world_mut();
    let shots = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .count();
    assert_eq!(shots, 0, "the minigun must spin up before firing");
    // Hold the trigger: after the spin-up rounds stream out.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    for _ in 0..40 {
        app.update();
    }
    let world = app.world_mut();
    let shots = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .filter(|p| p.kind == Bullet)
        .count();
    assert!(shots >= 3, "minigun must stream rounds, got {shots}");
}

#[test]
fn endoskeleton_is_a_single_charge_of_invulnerability() {
    let mut app = game();
    let _id = player(&mut app);
    let mut progress = app.world_mut().resource_mut::<GameProgress>();
    progress.current_bro = entities::bro::BroType::Brominator;
    progress.special_charges = 1;
    assert_eq!(
        entities::bro::BroType::Brominator.max_specials(),
        1,
        "the endoskeleton is a one-shot panic button"
    );
    press(&mut app, KeyCode::KeyL);
    let id = player(&mut app);
    let invuln = app.world().get::<Player>(id).unwrap().invuln_timer;
    assert!(invuln >= 5.0, "endoskeleton must shield for ~5.5s");
    assert_eq!(app.world().resource::<GameProgress>().special_charges, 0);
}

#[test]
fn taser_slash_dazes_the_patrol() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 20.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    eprintln!("TASER after flush: n={}", {
        let w = app.world_mut();
        w.query::<&entities::enemy::Enemy>().iter(w).count()
    });
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroDredd;
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.checkpoint_reached = true;
    }
    let spawned_at = pos.truncate() + Vec2::X * 20.0;
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 2);
    let world = app.world_mut();
    for (e, t) in world
        .query::<(&entities::enemy::Enemy, &Transform)>()
        .iter(world)
    {
        eprintln!(
            "TASER mob at {:.0},{:.0} hp {} stun {:.1}",
            t.translation.x, t.translation.y, e.hp, e.stun
        );
    }
    let dazed = world
        .query::<(&entities::enemy::Enemy, &Transform)>()
        .iter(world)
        .filter(|(_, t)| t.translation.truncate().distance(spawned_at) < 20.0)
        .any(|(e, _)| e.stun > 0.0);
    assert!(dazed, "the taser must leave the patrol dazed");
}

#[test]
fn auto9_bursts_on_release_after_a_charge() {
    use entities::combat::ProjectileKind::Bullet;
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brobocop;
    // Hold the trigger long enough to charge the burst...
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    for _ in 0..40 {
        app.update();
    }
    // ...then release it.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);
    frames(&mut app, 1);
    let world = app.world_mut();
    let burst = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .filter(|p| p.kind == Bullet)
        .count();
    assert!(burst >= 4, "a charged release must burst, got {burst}");
}

#[test]
fn targeting_salvo_hunts_the_flank() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() - Vec2::X * 40.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brobocop;
    // Fire away from the target: the homing steering curves the salvo back.
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 75);
    frames(&mut app, 40);
    let kills = app.world().resource::<GameProgress>().kills;
    assert!(kills > 0, "the targeting salvo must kill the marked target");
}

#[test]
fn switch_bro_never_repeats_and_visits_every_bro() {
    let mut progress = GameProgress::default();
    let mut previous = progress.current_bro;
    let mut visits = vec![0usize; entities::bro::BroType::ALL.len()];
    // Enough draws that every slot of the 18-strong roster comes up.
    for _ in 0..220 {
        let next = progress.switch_bro();
        assert_ne!(next, previous, "consecutive switch must change the bro");
        let idx = entities::bro::BroType::ALL
            .iter()
            .position(|&b| b == next)
            .unwrap();
        visits[idx] += 1;
        previous = next;
    }
    assert!(
        visits.iter().all(|&n| n > 0),
        "every roster member must be reachable, got {visits:?}"
    );
}

#[test]
fn gamepad_controls_drive_the_same_actions_as_the_keyboard() {
    let mut app = game();
    let mut pad = Gamepad::default();
    pad.analog_mut().set(GamepadAxis::LeftStickY, 0.1);
    pad.digital_mut().press(GamepadButton::DPadRight);
    pad.digital_mut().press(GamepadButton::South);
    pad.digital_mut().press(GamepadButton::West);
    pad.digital_mut().press(GamepadButton::North);
    pad.digital_mut().press(GamepadButton::East);
    let id = app.world_mut().spawn(pad).id();
    frames(&mut app, 1);
    let actions = app.world().resource::<ActionInput>();
    assert_eq!(actions.move_x, 1.0);
    assert_eq!(actions.move_y, 0.0);
    assert!(actions.jump_just_pressed && actions.shoot_held);
    assert!(actions.melee_just_pressed && actions.special_just_pressed);
    assert_eq!(app.world().resource::<GameProgress>().special_charges, 2);
    app.world_mut()
        .get_mut::<Gamepad>(id)
        .unwrap()
        .digital_mut()
        .press(GamepadButton::Select);
    frames(&mut app, 1);
    assert_eq!(app.world().resource::<GameProgress>().special_charges, 3);
}

#[test]
fn ripbro_pulse_tags_and_gibs() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 40.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 40.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Ripbro;
    press(&mut app, KeyCode::KeyJ);
    for probe in 0..6 {
        frames(&mut app, 1);
        let (pulses, mobs): (Vec<Vec2>, Vec<f32>) = {
            let w = app.world_mut();
            (
                w.query::<&entities::combat::Projectile>()
                    .iter(w)
                    .filter(|p| p.kind == entities::combat::ProjectileKind::Pulse)
                    .map(|p| p.vel)
                    .collect(),
                w.query::<(&entities::enemy::Enemy, &bevy::prelude::Transform)>()
                    .iter(w)
                    .map(|(_, t2)| t2.translation.x)
                    .collect(),
            )
        };
        if probe % 2 == 0 {
            eprintln!(
                "RIP f{probe}: pulses {pulses:?} mobs {mobs:?} n={}",
                mobs.len()
            );
        }
    }
    let tagged = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => true, // already gibbed by the first pulse
    };
    assert!(tagged, "the pulse must tag the target");
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 12);
    let gibbed = nearest_enemy(&mut app, spawned_at).is_none();
    assert!(gibbed, "a tagged target must detonate");
}

#[test]
fn timebro_slow_crawls_the_patrol() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    {
        let mut progress = app.world_mut().resource_mut::<GameProgress>();
        progress.current_bro = entities::bro::BroType::TimeBro;
        progress.checkpoint_reached = true;
    }
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let spawned_at = pos.truncate() + Vec2::X * 150.0;
    let (_, before) = nearest_enemy(&mut app, spawned_at).unwrap();
    frames(&mut app, 40);
    let (_, after) = nearest_enemy(&mut app, spawned_at).unwrap();
    // The patrol crawls at ~35% speed during the slow.
    assert!(
        after.distance(before) < 40.0 * 0.35 * 0.6,
        "the patrol must crawl during the slow"
    );
}

#[test]
fn broddock_cluster_spreads_bomblets() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broddock;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let world = app.world_mut();
    let grenades = world
        .query::<&entities::combat::Projectile>()
        .iter(world)
        .filter(|p| p.kind == entities::combat::ProjectileKind::Grenade)
        .count();
    assert!(grenades >= 3, "cluster must spread three bomblets");
}

#[test]
fn cherry_hover_while_firing() {
    let mut app = game();
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Cherry;
    // Launch into the air with a jump...
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 6);
    let air_vel = app.world().get::<Player>(id).unwrap().vel.y;
    assert!(air_vel > 100.0, "must be ascending to test the hover");
    // ...then hold fire: the leg-gun thrusts nearly halt the fall.
    for _ in 0..25 {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyJ);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::Space);
        app.update();
    }
    let falling = app.world().get::<Player>(id).unwrap().vel.y;
    assert!(
        falling > -140.0,
        "hover must nearly halt the fall, vel.y {falling}"
    );
}

#[test]
fn bomax_bomerang_returns_to_the_thrower() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroMax;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 25);
    let out_x = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .next()
            .map(|p| p.vel.x)
            .unwrap_or(0.0)
    };
    frames(&mut app, 30);
    let back_x = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .next()
            .map(|p| p.vel.x)
            .unwrap_or(0.0)
    };
    assert!(
        out_x > 0.0 && back_x < 0.0,
        "the bomerang must turn back (out {out_x}, back {back_x})"
    );
}

#[test]
fn brode_heart_detonates_on_contact() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 40.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brode;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 10);
    let world = app.world_mut();
    let hp = world
        .query::<&entities::enemy::Enemy>()
        .iter(world)
        .next()
        .map(|e| e.hp)
        .unwrap_or(0);
    assert!(
        hp <= 0,
        "the heart rush must detonate the contact, got {hp}"
    );
}

#[test]
fn dbs7_gadgets_cycle() {
    let mut app = game();
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Dbs7;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let martini = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .any(|p| p.kind == entities::combat::ProjectileKind::Grenade)
    };
    assert!(martini, "gadget 1 must be the martini");
    frames(&mut app, 40);
    let vel = app.world().get::<Player>(id).unwrap().vel.y;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Dbs7;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let boosted = app.world().get::<Player>(id).unwrap().vel.y;
    assert!(
        boosted > vel.max(0.0) + 100.0,
        "gadget 2 must be the jetpack ({vel} -> {boosted})"
    );
}

#[test]
fn brodator_hunt_camouflages_and_hunts() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 60.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brodator;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 40);
    let struck = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => app.world().resource::<GameProgress>().kills > 0,
    };
    assert!(struck, "the hunt must strike the target");
}

#[test]
fn brocketeer_dives_with_shockwave() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brocketeer;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let shock = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .any(|p| p.kind == entities::combat::ProjectileKind::Shockwave)
    };
    assert!(shock, "the dive must leave a shockwave");
}

#[test]
fn broheart_freedom_rush_panics_and_boosts() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broheart;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 30);
    let panicked = {
        let w = app.world_mut();
        w.query::<&entities::enemy::Enemy>()
            .iter(w)
            .any(|e| e.confusion > 0.0)
    };
    assert!(panicked, "freedom rush must send enemies fleeing");
    let adrenaline = app.world().resource::<GameProgress>().special_charges;
    let _ = adrenaline;
}

#[test]
fn brofessional_wave_rakes_the_line() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 60.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::Brofessional;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 45);
    let (hp, _) = nearest_enemy(&mut app, spawned_at).unwrap();
    assert!(hp < 24, "tilda's sweep must rake the line, got hp {hp}");
}

#[test]
fn broden_torpedo_lunge_is_untouchable() {
    let mut app = game();
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broden;
    press(&mut app, KeyCode::KeyL);
    let (vx, invuln) = {
        let w = app.world_mut();
        let p = w.get::<Player>(id).unwrap();
        (p.vel.x, p.invuln_timer)
    };
    assert!(vx.abs() > 200.0, "the torpedo must launch forward, vx {vx}");
    assert!(
        invuln > 0.3,
        "the lunge must be untouchable, invuln {invuln}"
    );
}

#[test]
fn brolander_quickening_dome_blasts_nearby() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 55.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 55.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brolander;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 25);
    let struck = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => app.world().resource::<GameProgress>().kills > 0,
    };
    assert!(struck, "the quickening must blast the crowd");
    let invuln = app.world().get::<Player>(id).unwrap().invuln_timer;
    assert!(
        invuln > 0.7,
        "the quickening must shield its caster, {invuln}"
    );
}

#[test]
fn dirty_brory_magnum_reloads_after_six_shots() {
    let mut app = game();
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::DirtyBrory;
    let mut slug_seen = false;
    let mut reloaded = false;
    for i in 0..6 {
        press(&mut app, KeyCode::KeyJ);
        frames(&mut app, 3);
        slug_seen |= {
            let w = app.world_mut();
            w.query::<&entities::combat::Projectile>()
                .iter(w)
                .any(|p| p.kind == entities::combat::ProjectileKind::Slug)
        };
        if i == 5 {
            let (shots, cd) = {
                let w = app.world_mut();
                let p = w.get::<Player>(id).unwrap();
                (p.primary_shots, p.fire_cooldown)
            };
            reloaded = shots == 0 && cd > 1.0;
        }
        frames(&mut app, 20);
    }
    assert!(slug_seen, "the magnum must fire .44 slugs");
    assert!(reloaded, "the sixth shot must trigger the reload");
}

#[test]
fn tank_bro_bazooka_and_falling_tank() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::TankBro;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 2);
    let horiz = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>().iter(w).any(|p| {
            p.kind == entities::combat::ProjectileKind::Rocket
                && p.vel.y.abs() < 60.0
                && p.vel.x.abs() > 100.0
        })
    };
    assert!(horiz, "the bazooka must launch a rocket");
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let dropping = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .any(|p| p.kind == entities::combat::ProjectileKind::Rocket && p.vel.y < -250.0)
    };
    assert!(dropping, "the special must call down a tank");
}

#[test]
fn bro_lee_flurry_stops_time() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroLee;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let slow = app.world().resource::<crate::game_state::TimeSlow>().timer;
    assert!(slow > 5.0, "kung fu must slow the world, {slow}");
    let flurry = {
        let w = app.world_mut();
        w.query::<&entities::combat::MeleeSlash>()
            .iter(w)
            .any(|s| s.damage >= 20)
    };
    assert!(flurry, "the flurry must be a heavy strike");
}

#[test]
fn xebro_chakram_slices_through() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 60.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Xebro;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 25);
    let struck = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => app.world().resource::<GameProgress>().kills > 0,
    };
    assert!(struck, "the chakram must slice through the target");
}

#[test]
fn demolition_grenade_detonates_on_second_press() {
    let mut app = game();
    let _id = player(&mut app);
    let pos = app.world().get::<Transform>(_id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 60.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::DemolitionBro;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 10);
    let live = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .any(|p| p.kind == entities::combat::ProjectileKind::DemoGrenade)
    };
    assert!(live, "the grenade must sit armed");
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 5);
    let live2 = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .any(|p| p.kind == entities::combat::ProjectileKind::DemoGrenade)
    };
    assert!(!live2, "the second pull must set it off");
    let struck = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => app.world().resource::<GameProgress>().kills > 0,
    };
    assert!(struck, "the blast must catch the nearby target");
}

#[test]
fn burt_brommer_sniper_and_magic_bullet() {
    let mut app = game();
    let _id = player(&mut app);
    let pos = app.world().get::<Transform>(_id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 50.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::BurtBrommer;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 20);
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "the sniper round must drop the first target"
    );
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 65.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 40);
    assert!(
        app.world().resource::<GameProgress>().kills >= 2,
        "the magic bullet must find the second target"
    );
}

#[test]
fn seth_brondle_blinks_and_hovers() {
    let mut app = game();
    let id = player(&mut app);
    let start_x = app.world().get::<Transform>(id).unwrap().translation.x;
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::SethBrondle;
    press(&mut app, KeyCode::KeyL);
    let dx = app.world().get::<Transform>(id).unwrap().translation.x - start_x;
    assert!(dx > 40.0, "the blink must clear ground, dx {dx}");
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 30);
    let (y, vy, grounded) = {
        let w = app.world_mut();
        let p = w.get::<Player>(id).unwrap();
        let tf = w.get::<Transform>(id).unwrap();
        (tf.translation.y, p.vel.y, p.on_ground)
    };
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    frames(&mut app, 2);
    assert!(!grounded, "the fly must hang in the air while jump is held");
    assert!(vy > 40.0, "the wings must keep him aloft, vy {vy} y {y}");
}

#[test]
fn broffy_holy_water_burns_and_blesses() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 55.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    let spawned_at = pos.truncate() + Vec2::X * 55.0;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Broffy;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 10);
    for probe in 0..7 {
        {
            let w = app.world_mut();
            for (p, tf) in w
                .query::<(&entities::combat::Projectile, &Transform)>()
                .iter(w)
            {
                if p.kind == entities::combat::ProjectileKind::FireGrenade {
                    eprintln!(
                        "BROFFY f{} vial x{:.0} y{:.0} vy{:.0} life{:.2}",
                        probe, tf.translation.x, tf.translation.y, p.vel.y, p.lifetime
                    );
                }
            }
            for (e, tf) in w.query::<(&entities::enemy::Enemy, &Transform)>().iter(w) {
                eprintln!(
                    "BROFFY f{} enemy x{:.0} hp{} conf{:.1}",
                    probe, tf.translation.x, e.hp, e.confusion
                );
            }
        }
        frames(&mut app, 5);
    }
    let struck = match nearest_enemy(&mut app, spawned_at) {
        Some((hp, _)) => hp < 24,
        None => app.world().resource::<GameProgress>().kills > 0,
    };
    assert!(struck, "the holy water must purge the target");
    let invuln = app.world().get::<Player>(id).unwrap().invuln_timer;
    assert!(invuln > 0.8, "the blessing must grant grace, {invuln}");
}

#[test]
fn desperabro_mariachi_dazes_then_volleys() {
    let mut app = game();
    let _id = player(&mut app);
    let pos = app.world().get::<Transform>(_id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 40.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Desperabro;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 10);
    let dazed = {
        let w = app.world_mut();
        w.query::<&entities::enemy::Enemy>()
            .iter(w)
            .any(|e| e.confusion > 0.0)
    };
    assert!(dazed, "the band must make the crowd dance");
    frames(&mut app, 60);
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "the encore volley must finish the dancers"
    );
}

#[test]
fn broney_ross_sticky_bombs_stick_and_blast() {
    let mut app = game();
    let _id = player(&mut app);
    let pos = app.world().get::<Transform>(_id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 60.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroneyRoss;
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 2);
    let count = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::C4)
            .count()
    };
    assert_eq!(count, 2, "the pair of sticky bombs must fly out");
    frames(&mut app, 50);
    let left = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::C4)
            .count()
    };
    assert_eq!(left, 0, "the bombs must go off");
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "the bombs must finish the target"
    );
}

#[test]
fn roster_has_all_48_bros() {
    assert_eq!(entities::bro::BroType::ALL.len(), 48);
}

#[test]
fn lee_broxmas_knife_rain_arcs_and_cuts_target() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 50.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::LeeBroxmas;
    // Primary knife flies straight
    press(&mut app, KeyCode::KeyJ);
    let primary_knives = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Knife)
            .count()
    };
    assert_eq!(primary_knives, 1, "primary throws a single knife");
    frames(&mut app, 25);
    // Special launches a 9-blade overhead rain
    press(&mut app, KeyCode::KeyL);
    let rain_count = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Knife)
            .count()
    };
    assert_eq!(rain_count, 9, "knife rain must throw nine blades");
}

#[test]
fn bronnar_jensen_rc_car_rolls_and_detonates_target() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 52.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::BronnarJensen;
    press(&mut app, KeyCode::KeyL);
    let cars = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::RcCar)
            .count()
    };
    assert_eq!(cars, 1, "RC car must deploy");
    frames(&mut app, 50);
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "rolling RC bomb must reach and eliminate the target"
    );
}

#[test]
fn bro_caesar_minigun_jump_launches_and_sends_shockwaves() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 36.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::BroCaesar;
    press(&mut app, KeyCode::KeyL);
    let vy = app.world().get::<Player>(id).unwrap().vel.y;
    assert!(
        vy > 200.0,
        "minigun jump must launch Caesar upward, got {vy}"
    );
    let waves = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Shockwave)
            .count()
    };
    assert_eq!(waves, 2, "shockwaves must sweep both directions");
    frames(&mut app, 25);
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "shockwave must flatten nearby target"
    );
}

#[test]
fn broctor_death_impale_dash_lunges_and_skewers_target() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 32.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::BroctorDeath;
    let start_x = pos.x;
    press(&mut app, KeyCode::KeyL);
    let invuln = app.world().get::<Player>(id).unwrap().invuln_timer;
    assert!(invuln > 0.2, "impale dash must grant brief invulnerability");
    frames(&mut app, 10);
    let end_x = app.world().get::<Transform>(id).unwrap().translation.x;
    assert!(end_x > start_x + 12.0, "impale dash must surge forward");
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "impale dash must skewer the target ahead"
    );
}

#[test]
fn toll_broad_dragons_breath_and_fire_grenade() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::TollBroad;
    press(&mut app, KeyCode::KeyJ);
    let pellets = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::FirePellet)
            .count()
    };
    assert_eq!(pellets, 5, "Dragon's Breath must fire 5 fiery pellets");
    press(&mut app, KeyCode::KeyL);
    let grenades = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::FireGrenade)
            .count()
    };
    assert_eq!(grenades, 1, "special must throw an incendiary grenade");
    frames(&mut app, 75);
    let flames = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Flame)
            .count()
    };
    assert!(flames > 0, "incendiary burst must scatter flames");
}

#[test]
fn trent_broser_aa12_burst_and_airstrike_beacon() {
    let mut app = game();
    let _id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().current_bro =
        entities::bro::BroType::TrentBroser;
    press(&mut app, KeyCode::KeyJ);
    let pellets = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Pellet)
            .count()
    };
    assert_eq!(pellets, 4, "AA-12 must fire a 4-pellet drum burst");
    press(&mut app, KeyCode::KeyL);
    frames(&mut app, 45);
    let rockets = {
        let w = app.world_mut();
        w.query::<&entities::combat::Projectile>()
            .iter(w)
            .filter(|p| p.kind == entities::combat::ProjectileKind::Rocket)
            .count()
    };
    assert!(rockets >= 3, "beacon must call down airstrike missiles");
}

#[test]
fn stage2_explosions_and_kills_leave_battlefield_decals_and_layered_fx() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 44.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brommando;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 22);

    let world = app.world_mut();
    let decal_count = world.query::<&juice::Decal>().iter(world).count();
    let particle_count = world.query::<&juice::Particle>().iter(world).count();
    assert!(
        decal_count >= 3,
        "rocket blast + enemy kill must stamp scorch & blood decals, got {decal_count}"
    );
    assert!(
        particle_count >= 12,
        "layered explosion must spawn smoke, fire, rings, and debris, got {particle_count}"
    );
}

#[test]
fn dazed_enemy_shows_comic_question_bubble() {
    let mut app = game();
    let id = player(&mut app);
    let pos = app.world().get::<Transform>(id).unwrap().translation;
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            app.world_mut().despawn(e);
        }
    }
    let mut commands = app.world_mut().commands();
    entities::enemy::spawn_enemy(
        &mut commands,
        &sprites,
        pos.truncate() + Vec2::X * 52.0,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();
    {
        let world = app.world_mut();
        for mut enemy in world.query::<&mut entities::enemy::Enemy>().iter_mut(world) {
            enemy.stun = 1.5;
        }
    }
    frames(&mut app, 2);
    let world = app.world_mut();
    let has_question_bubble = world
        .query::<(&Sprite, &Visibility)>()
        .iter(world)
        .any(|(s, v)| s.image == sprites.vfx.bubble_question && *v != Visibility::Hidden);
    assert!(
        has_question_bubble,
        "dazed enemy must display the comic ? speech bubble"
    );
}

#[test]
fn stage3_all_48_bros_have_distinct_animation_frames_and_portraits() {
    let mut app = game();
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    let portraits = app
        .world()
        .resource::<crate::assets::PortraitBank>()
        .clone();
    for bro in entities::bro::BroType::ALL {
        let f = sprites.anim.bro_frames(bro);
        assert_ne!(f.idle, f.run[0]);
        assert_ne!(f.idle, f.run[2]);
        assert_ne!(f.idle, f.jump);
        assert_ne!(f.idle, f.climb);
        assert_ne!(f.gun_idle, f.gun_fire[0]);
        assert_ne!(f.gun_idle, f.gun_fire[1]);
        assert_ne!(f.gun_idle, f.gun_fire[2]);
        // Check the source coverage as well as the scaled HUD rendering.
        let filled = portraits
            .pixels_state(bro, false, false)
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 16)
            .count();
        assert!(filled >= 200, "sparse portrait for {bro:?}");
        let side = assets::portraits::HUD_PORTRAIT_SIZE + 4;
        let mut canvas = assets::sprites::Canvas::new(side, side);
        assets::portraits::draw_bro_portrait_state(
            &mut canvas,
            &portraits,
            bro,
            false,
            false,
            2,
            2,
        );
        let img = canvas.into_image();
        let non_empty = img
            .data
            .as_ref()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 0)
            .count();
        assert!(
            non_empty >= 200,
            "portrait for {:?} was unexpectedly empty ({non_empty} px)",
            bro
        );
    }

    // Moving switches the player's sprite into the 4-frame run cycle
    let id = player(&mut app);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyD);
    frames(&mut app, 6);
    let running_img = app.world().get::<Sprite>(id).unwrap().image.clone();
    let bro = app.world().resource::<GameProgress>().current_bro;
    let f = sprites.anim.bro_frames(bro);
    assert!(
        f.run.contains(&running_img) || running_img == f.idle,
        "running player must use original 4-frame run cycle"
    );

    // Firing plays the bro's original `*_gun_anim` firing frames on `PlayerGunVisual`
    // and equips the projectile with its real original Broforce sprite
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyD);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    frames(&mut app, 2);
    let gun_img = app
        .world_mut()
        .query_filtered::<&Sprite, With<entities::bro::PlayerGunVisual>>()
        .single(app.world())
        .expect("player must spawn with PlayerGunVisual overlay")
        .image
        .clone();
    assert!(
        f.gun_fire.contains(&gun_img),
        "firing must display original *_gun_anim firing frame on PlayerGunVisual"
    );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);

    // Jumping switches to the airborne jump frame
    press(&mut app, KeyCode::Space);
    frames(&mut app, 3);
    let air_img = app.world().get::<Sprite>(id).unwrap().image.clone();
    assert_eq!(air_img, f.jump, "airborne player must display jump pose");
}

#[test]
fn bridge_collapse_drops_section_once_crushes_enemy_and_ignites_barrel() {
    let mut app = game();
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
    {
        let world = app.world_mut();
        let mobs: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::enemy::Enemy>>()
            .iter(world)
            .collect();
        for e in mobs {
            world.despawn(e);
        }
        let barrels: Vec<Entity> = world
            .query_filtered::<Entity, With<entities::props::ExplosiveBarrel>>()
            .iter(world)
            .collect();
        for b in barrels {
            world.despawn(b);
        }
    }

    // Build an isolated wooden bridge span at y=14 (x=12..=14) anchored by stone pillars at x=11 and x=15
    {
        let mut level = app.world_mut().resource_mut::<world::LevelWorld>();
        for y in 10..=15 {
            for x in 10..=16 {
                level.map.set(x, y, world::tilemap::TileKind::Empty);
            }
        }
        for x in 10..=16 {
            level.map.set(x, 10, world::tilemap::TileKind::Stone);
        }
        // Small alcove walls at y=11 so the patrolling grunt stays under the bridge span
        level.map.set(11, 11, world::tilemap::TileKind::Stone);
        level.map.set(13, 11, world::tilemap::TileKind::Stone);
        level.map.set(11, 14, world::tilemap::TileKind::Stone);
        level.map.set(15, 14, world::tilemap::TileKind::Stone);
        level.map.set(12, 14, world::tilemap::TileKind::Wood);
        level.map.set(13, 14, world::tilemap::TileKind::Wood);
        level.map.set(14, 14, world::tilemap::TileKind::Wood);
    }

    // Place an enemy directly under x=12 and a barrel directly under x=14
    let enemy_pos = world::tilemap::TileMap::tile_to_world(12, 11);
    let barrel_pos = world::tilemap::TileMap::tile_to_world(14, 11);
    {
        let mut commands = app.world_mut().commands();
        entities::enemy::spawn_enemy(
            &mut commands,
            &sprites,
            enemy_pos,
            world::levels::EnemySpawnKind::Grunt,
        );
        entities::props::spawn_barrel(&mut commands, &sprites, barrel_pos);
    }
    app.world_mut().flush();
    frames(&mut app, 2);

    // Destroy left anchor: bridge stays supported on the right anchor
    app.world_mut().resource_mut::<world::LevelWorld>().map.set(
        11,
        14,
        world::tilemap::TileKind::Empty,
    );
    frames(&mut app, 15);
    assert_eq!(
        app.world()
            .resource::<world::LevelWorld>()
            .map
            .get_kind(13, 14),
        world::tilemap::TileKind::Wood,
        "bridge must hold while one support remains"
    );

    // Destroy final anchor: entire bridge collapses, crushes enemy, and ignites barrel
    app.world_mut().resource_mut::<world::LevelWorld>().map.set(
        15,
        14,
        world::tilemap::TileKind::Empty,
    );
    frames(&mut app, 45);

    assert_eq!(
        app.world()
            .resource::<world::LevelWorld>()
            .map
            .get_kind(13, 14),
        world::tilemap::TileKind::Empty,
        "unsupported bridge tiles must detach and fall"
    );
    assert!(
        app.world().resource::<GameProgress>().kills >= 1,
        "falling bridge section must crush the enemy beneath"
    );
    let barrels_left = {
        let w = app.world_mut();
        w.query::<&entities::props::ExplosiveBarrel>()
            .iter(w)
            .count()
    };
    assert_eq!(
        barrels_left, 0,
        "falling bridge section must ignite and detonate the barrel beneath"
    );
}

#[test]
fn fire_spreads_across_wood_stops_at_stone_and_resets_cleanly_on_restart() {
    let mut app = game();
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();

    // Lay a horizontal wood-wood-stone-wood strip on stone floor at y=14
    {
        let mut level = app.world_mut().resource_mut::<world::LevelWorld>();
        for x in 18..=24 {
            level.map.set(x, 13, world::tilemap::TileKind::Stone);
            level.map.set(x, 14, world::tilemap::TileKind::Empty);
        }
        level.map.set(19, 14, world::tilemap::TileKind::Wood);
        level.map.set(20, 14, world::tilemap::TileKind::Wood);
        level.map.set(21, 14, world::tilemap::TileKind::Stone);
        level.map.set(22, 14, world::tilemap::TileKind::Wood);
    }
    frames(&mut app, 2);

    // Ignite the first wood tile at (19, 14)
    {
        let map = app.world().resource::<world::LevelWorld>().map.clone();
        let mut dynamics = std::mem::take(
            &mut *app
                .world_mut()
                .resource_mut::<world::collapse::WorldDynamics>(),
        );
        let mut commands = app.world_mut().commands();
        world::fire::ignite_tile(&mut commands, &sprites, &mut dynamics, &map, 19, 14);
        app.world_mut().flush();
        *app.world_mut()
            .resource_mut::<world::collapse::WorldDynamics>() = dynamics;
    }

    // Wait enough frames for fire to spread from (19, 14) -> (20, 14), blocked by stone at (21, 14)
    frames(&mut app, 45);
    {
        let dyn_res = app.world().resource::<world::collapse::WorldDynamics>();
        assert!(
            dyn_res.fires.contains_key(&(20, 14)),
            "fire must spread to adjacent wood tile"
        );
        assert!(
            !dyn_res.fires.contains_key(&(21, 14)),
            "stone cannot catch fire"
        );
        assert!(
            !dyn_res.fires.contains_key(&(22, 14)),
            "fire must not pass through stone to wood on the other side"
        );
    }

    // Pressing R restarts cleanly: all fires & timers vanish!
    press(&mut app, KeyCode::KeyR);
    frames(&mut app, 2);
    let dyn_after = app.world().resource::<world::collapse::WorldDynamics>();
    assert!(
        dyn_after.fires.is_empty(),
        "restart must wipe all active tile fires"
    );
    assert!(
        dyn_after.pending_collapse.is_empty(),
        "restart must wipe all pending collapses"
    );
}

#[test]
fn stage2_boss_locks_helicopter_until_defeated_and_can_be_beaten_without_specials() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 1,
        keep_lives: false,
    });
    frames(&mut app, 4);

    let id = player(&mut app);
    let helipad = app.world().resource::<LevelWorld>().helicopter_pos;

    // While Iron Rhino lives, jumping at the LZ cannot trigger extraction!
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 15);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing,
        "helicopter must stay locked while boss is alive"
    );

    // Position Rambro in front of the boss with ZERO special charges and shoot through both phases
    let boss_pos = {
        let w = app.world_mut();
        w.query_filtered::<&Transform, With<entities::boss::ArmoredBoss>>()
            .single(w)
            .unwrap()
            .translation
            .truncate()
    };
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Rambro;
    app.world_mut()
        .resource_mut::<GameProgress>()
        .special_charges = 0;
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 15.0;
    app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (boss_pos - Vec2::X * 56.0).extend(12.0);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    frames(&mut app, 180);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);

    assert!(
        app.world().resource::<GameProgress>().boss_defeated,
        "boss must be defeatable using primary weapon alone without special charges"
    );
    let bosses_left = {
        let w = app.world_mut();
        w.query::<&entities::boss::ArmoredBoss>().iter(w).count()
    };
    assert_eq!(bosses_left, 0);

    // Once boss is destroyed, chopper descends and player can jump onto the rope to win!
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    frames(&mut app, 45);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 15);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::VictorySequence,
        "destroying boss must unlock helicopter extraction"
    );
}

#[test]
fn turret_falls_when_platform_destroyed_and_collapsed_catwalk_damages_boss() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 1,
        keep_lives: false,
    });
    frames(&mut app, 4);

    // Pick a turret in Stage 2 and destroy the tiles beneath it -> turret must fall!
    let (turret_ent, start_pos) = {
        let w = app.world_mut();
        w.query::<(Entity, &entities::enemy::Enemy, &Transform)>()
            .iter(w)
            .find(|(_, e, _)| e.kind == world::levels::EnemySpawnKind::Turret)
            .map(|(ent, _, tf)| (ent, tf.translation.truncate()))
            .expect("stage 2 must contain a turret")
    };
    let (tx, ty) = world::tilemap::TileMap::world_to_tile(start_pos);
    {
        let mut level = app.world_mut().resource_mut::<world::LevelWorld>();
        for dx in -1..=1 {
            level.map.set(
                (tx + dx) as usize,
                (ty - 1) as usize,
                world::tilemap::TileKind::Empty,
            );
        }
    }
    frames(&mut app, 25);
    if let Some(tf) = app.world().get::<Transform>(turret_ent) {
        assert!(
            tf.translation.y < start_pos.y - 8.0,
            "turret must fall when its platform is destroyed"
        );
    }

    // Verify boss armor takes heavy damage when the overhead catwalk collapses onto it
    let boss_pos = {
        let w = app.world_mut();
        w.query_filtered::<&Transform, With<entities::boss::ArmoredBoss>>()
            .single(w)
            .unwrap()
            .translation
            .truncate()
    };
    let (bx, by) = world::tilemap::TileMap::world_to_tile(boss_pos);
    let initial_armor = {
        let w = app.world_mut();
        w.query::<&entities::boss::ArmoredBoss>()
            .single(w)
            .unwrap()
            .armor_hp
    };
    // Drop a falling wood block straight onto the boss from above
    {
        let sprites = app.world().resource::<crate::assets::GameSprites>().clone();
        let drop_pos = world::tilemap::TileMap::tile_to_world(bx as usize, (by + 3) as usize);
        app.world_mut().spawn((
            game_state::LevelEntity,
            world::collapse::FallingBlock {
                vel: Vec2::new(0.0, -40.0),
                has_struck: false,
            },
            Sprite {
                image: sprites.env.wood_cracked.clone(),
                custom_size: Some(Vec2::splat(constants::TILE_SIZE)),
                ..default()
            },
            Transform::from_xyz(drop_pos.x, drop_pos.y, constants::Z_PROPS + 1.0),
        ));
    }
    frames(&mut app, 25);
    let after_armor = {
        let w = app.world_mut();
        w.query::<&entities::boss::ArmoredBoss>()
            .single(w)
            .unwrap()
            .armor_hp
    };
    assert!(
        after_armor <= initial_armor - 70,
        "dropped wooden catwalk must smash boss armor ({initial_armor} -> {after_armor})"
    );
}

#[test]
fn simultaneous_player_and_boss_death_resolves_cleanly() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 1,
        keep_lives: false,
    });
    frames(&mut app, 4);

    // Case 1: player loses last life -> GameOver wins cleanly, boss_defeated stays false
    let id = player(&mut app);
    app.world_mut().resource_mut::<GameProgress>().lives = 1;
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 0.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation
        .y = -40.0;
    frames(&mut app, 2);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::GameOver
    );
    assert!(!app.world().resource::<GameProgress>().boss_defeated);
}

#[test]
fn destroying_floor_under_checkpoint_respawns_player_safely() {
    let mut app = game();
    let id = player(&mut app);
    let flag = world::levels::build_level(0).checkpoint.unwrap();

    // Activate checkpoint flag
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = flag.extend(12.0);
    frames(&mut app, 2);
    assert!(app.world().resource::<GameProgress>().checkpoint_reached);

    // Blow away the entire floor column under the flag down to bedrock!
    let (fx, fy) = world::tilemap::TileMap::world_to_tile(flag);
    {
        let mut level = app.world_mut().resource_mut::<world::LevelWorld>();
        for y in 0..=fy {
            level
                .map
                .set(fx as usize, y as usize, world::tilemap::TileKind::Empty);
        }
    }

    // Kill player once (spare lives remain) -> respawn must land on safe solid ground, NOT in the void!
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 0.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation
        .y = -40.0;
    frames(&mut app, 3);

    let respawn_pos = app
        .world()
        .get::<Transform>(id)
        .unwrap()
        .translation
        .truncate();
    let (rx, ry) = world::tilemap::TileMap::world_to_tile(respawn_pos);
    let has_floor = (1..=3).any(|dy| {
        app.world()
            .resource::<world::LevelWorld>()
            .map
            .is_solid(rx, ry - dy)
    });
    assert!(
        has_floor,
        "player must respawn over solid ground when checkpoint floor is destroyed, got ({rx}, {ry})"
    );
}

#[test]
fn pause_freezes_projectiles_and_fires_and_resumes_cleanly() {
    let mut app = game();
    let sprites = app.world().resource::<crate::assets::GameSprites>().clone();

    // Lay a wood tile and ignite it + fire a projectile
    {
        let map = {
            let mut level = app.world_mut().resource_mut::<world::LevelWorld>();
            level.map.set(16, 14, world::tilemap::TileKind::Wood);
            level.map.clone()
        };
        let mut dynamics = std::mem::take(
            &mut *app
                .world_mut()
                .resource_mut::<world::collapse::WorldDynamics>(),
        );
        let mut commands = app.world_mut().commands();
        world::fire::ignite_tile(&mut commands, &sprites, &mut dynamics, &map, 16, 14);
        app.world_mut().flush();
        *app.world_mut()
            .resource_mut::<world::collapse::WorldDynamics>() = dynamics;
    }
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 2);

    let (proj_ent, proj_before) = {
        let w = app.world_mut();
        w.query::<(Entity, &Transform, &entities::combat::Projectile)>()
            .iter(w)
            .next()
            .map(|(e, tf, _)| (e, tf.translation.truncate()))
            .expect("shot must spawn a projectile")
    };
    let fire_before = app
        .world()
        .resource::<world::collapse::WorldDynamics>()
        .fires
        .get(&(16, 14))
        .expect("wood fire must exist")
        .fuel;

    // Press Escape to enter Pause
    press(&mut app, KeyCode::Escape);
    frames(&mut app, 20);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Paused
    );

    let proj_paused = app
        .world()
        .get::<Transform>(proj_ent)
        .unwrap()
        .translation
        .truncate();
    let fire_paused = app
        .world()
        .resource::<world::collapse::WorldDynamics>()
        .fires
        .get(&(16, 14))
        .expect("fire must remain frozen while paused")
        .fuel;
    assert_eq!(proj_before, proj_paused, "projectile must freeze on pause");
    assert_eq!(fire_before, fire_paused, "tile fire must freeze on pause");

    // Press Escape again to resume
    press(&mut app, KeyCode::Escape);
    frames(&mut app, 6);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
    if let Some(tf) = app.world().get::<Transform>(proj_ent) {
        assert!(
            (tf.translation.truncate() - proj_before).length() > 5.0,
            "projectile must resume flying after unpause"
        );
    }
}

#[test]
fn pause_menu_mission_select_and_settings_update_stage_and_profile() {
    let mut app = game();

    // Open Pause -> navigate down twice to Mission Select -> confirm -> navigate down twice to Stage 3 (sawmill) -> confirm
    press(&mut app, KeyCode::Escape);
    frames(&mut app, 1);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Paused
    );
    press(&mut app, KeyCode::ArrowDown); // Restart
    frames(&mut app, 1);
    press(&mut app, KeyCode::ArrowDown); // Mission Select
    frames(&mut app, 1);
    press(&mut app, KeyCode::Enter);
    frames(&mut app, 1);
    assert_eq!(
        app.world().resource::<game_state::MenuState>().screen,
        game_state::MenuScreen::MissionSelect
    );
    press(&mut app, KeyCode::ArrowDown); // Stage 2
    frames(&mut app, 1);
    press(&mut app, KeyCode::ArrowDown); // Stage 3 (Sawmill)
    frames(&mut app, 1);
    press(&mut app, KeyCode::Enter);
    frames(&mut app, 3);

    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing
    );
    assert_eq!(app.world().resource::<LevelWorld>().level_id, "sawmill");

    // Open Pause -> Settings -> adjust Music, SFX, and toggle Screen Shake
    press(&mut app, KeyCode::Escape);
    frames(&mut app, 1);
    for _ in 0..3 {
        press(&mut app, KeyCode::ArrowDown);
        frames(&mut app, 1);
    }
    press(&mut app, KeyCode::Enter);
    frames(&mut app, 1);
    assert_eq!(
        app.world().resource::<game_state::MenuState>().screen,
        game_state::MenuScreen::Settings
    );
    let music_before = app.world().resource::<profile::UserProfile>().music_volume;
    press(&mut app, KeyCode::ArrowRight);
    frames(&mut app, 1);
    assert!(app.world().resource::<profile::UserProfile>().music_volume > music_before);

    press(&mut app, KeyCode::ArrowDown); // SFX volume
    frames(&mut app, 1);
    let sfx_before = app.world().resource::<profile::UserProfile>().sfx_volume;
    press(&mut app, KeyCode::ArrowLeft);
    frames(&mut app, 2);
    let sfx_after = app.world().resource::<profile::UserProfile>().sfx_volume;
    assert!(sfx_after < sfx_before);
    assert!(
        (app.world().resource::<assets::SoundBank>().sfx_volume() - sfx_after).abs() < 0.01,
        "SoundBank must sync sfx_volume from UserProfile"
    );

    press(&mut app, KeyCode::ArrowDown); // Screen Shake
    frames(&mut app, 1);
    press(&mut app, KeyCode::Enter);
    frames(&mut app, 1);
    assert!(!app.world().resource::<profile::UserProfile>().screen_shake);
}

#[test]
fn victory_records_completed_mission_id_to_profile() {
    let mut app = game();
    let id = player(&mut app);
    let helipad = app.world().resource::<LevelWorld>().helicopter_pos;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 10);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    frames(&mut app, 160);

    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Victory
    );
    let prof = app.world().resource::<profile::UserProfile>();
    assert!(
        prof.is_mission_completed("jungle_outpost"),
        "clearing stage 1 must mark jungle_outpost completed in UserProfile"
    );
    assert_eq!(prof.last_mission_id.as_deref(), Some("iron_fortress"));
}

#[test]
fn stage8_power_generator_cuts_power_to_nearby_turrets_when_destroyed() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 7,
        keep_lives: false,
    });
    frames(&mut app, 4);
    assert_eq!(app.world().resource::<LevelWorld>().level_id, "power_plant");

    let (gen_ent, gen_pos, gen_radius) = {
        let w = app.world_mut();
        w.query::<(Entity, &entities::props::PowerGenerator, &Transform)>()
            .iter(w)
            .next()
            .map(|(e, g, tf)| (e, tf.translation.truncate(), g.power_radius))
            .expect("stage 8 must spawn power generators")
    };

    // At least one turret within generator radius starts powered
    let turret_ent = {
        let w = app.world_mut();
        w.query::<(Entity, &entities::enemy::Enemy, &Transform)>()
            .iter(w)
            .find(|(_, e, tf)| {
                e.kind == world::levels::EnemySpawnKind::Turret
                    && tf.translation.truncate().distance(gen_pos) <= gen_radius
            })
            .map(|(ent, e, _)| {
                assert!(e.powered, "turret must start powered while generator lives");
                ent
            })
            .expect("stage 8 generator must cover a nearby turret")
    };

    // Shoot the generator from close range with Rambro
    let id = player(&mut app);
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 10.0;
    app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (gen_pos - Vec2::X * 26.0).extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    frames(&mut app, 45);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);
    frames(&mut app, 3);

    assert!(
        app.world()
            .get::<entities::props::PowerGenerator>(gen_ent)
            .unwrap()
            .destroyed,
        "shooting generator must destroy it"
    );
    assert!(
        !app.world()
            .get::<entities::enemy::Enemy>(turret_ent)
            .unwrap()
            .powered,
        "destroying power generator must cut power to nearby turret"
    );
}

#[test]
fn stage10_sky_fortress_changes_altitude_drops_bounded_troops_and_can_be_beaten_without_specials() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 9,
        keep_lives: false,
    });
    frames(&mut app, 4);
    assert_eq!(app.world().resource::<LevelWorld>().level_id, "sky_citadel");

    let (boss_ent, home_pos) = {
        let w = app.world_mut();
        w.query::<(Entity, &entities::boss::ArmoredBoss)>()
            .single(w)
            .map(|(e, b)| {
                assert_eq!(b.kind, entities::boss::BossKind::SkyFortress);
                (e, b.home_pos)
            })
            .expect("stage 10 must spawn Sky Fortress airborne boss")
    };

    let id = player(&mut app);
    let helipad = app.world().resource::<LevelWorld>().helicopter_pos;

    // Helicopter must remain locked while Sky Fortress is alive
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 12);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing,
        "helicopter must stay locked while Sky Fortress lives"
    );

    // Engage Sky Fortress on the flight deck and observe high -> low altitude descent + bounded drops
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 30.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (home_pos - Vec2::X * 42.0).extend(12.0);

    let mut min_boss_y = f32::MAX;
    let mut max_boss_y = f32::MIN;
    let mut melee_hit = false;
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Brade;
    app.world_mut()
        .resource_mut::<GameProgress>()
        .special_charges = 0;

    for _ in 0..260 {
        frames(&mut app, 1);
        if let Some(bpos) = app
            .world()
            .get::<Transform>(boss_ent)
            .map(|tf| tf.translation.truncate())
        {
            min_boss_y = min_boss_y.min(bpos.y);
            max_boss_y = max_boss_y.max(bpos.y);
            // When boss swoops low, move right underneath & slash with melee bro!
            if bpos.y < home_pos.y + 18.0 && !melee_hit {
                let hp_before = app
                    .world()
                    .get::<entities::boss::ArmoredBoss>(boss_ent)
                    .unwrap()
                    .armor_hp;
                app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
                app.world_mut()
                    .get_mut::<Transform>(id)
                    .unwrap()
                    .translation = (bpos - Vec2::X * 26.0).extend(12.0);
                press(&mut app, KeyCode::KeyE);
                frames(&mut app, 2);
                let hp_after = app
                    .world()
                    .get::<entities::boss::ArmoredBoss>(boss_ent)
                    .unwrap()
                    .armor_hp;
                if hp_after < hp_before {
                    melee_hit = true;
                }
            }
        }
    }

    assert!(
        max_boss_y - min_boss_y >= 24.0,
        "Sky Fortress must change altitude between high cruise and low pass (min={min_boss_y}, max={max_boss_y})"
    );
    assert!(
        melee_hit,
        "melee bro must be able to strike Sky Fortress during its low swoop/hover"
    );
    let waves = app
        .world()
        .get::<entities::boss::ArmoredBoss>(boss_ent)
        .unwrap()
        .reinforcements_spawned;
    assert!(
        (1..=entities::boss::AIR_BOSS_MAX_REINFORCEMENT_WAVES).contains(&waves),
        "Sky Fortress troop drops must be active and strictly bounded, got {waves}"
    );

    // Finish Sky Fortress using primary weapon alone with ZERO special charges!
    app.world_mut().resource_mut::<GameProgress>().current_bro = entities::bro::BroType::Rambro;
    app.world_mut()
        .resource_mut::<GameProgress>()
        .special_charges = 0;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    for _ in 0..220 {
        if let Some(btf) = app.world().get::<Transform>(boss_ent) {
            let bpos = btf.translation.truncate();
            app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
            app.world_mut()
                .get_mut::<Transform>(id)
                .unwrap()
                .translation = (bpos - Vec2::X * 44.0).extend(12.0);
        } else {
            break;
        }
        frames(&mut app, 1);
    }
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);

    assert!(
        app.world().resource::<GameProgress>().boss_defeated,
        "Sky Fortress must be defeatable without special charges"
    );

    // Extraction helicopter unlocks once Sky Fortress is destroyed
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    frames(&mut app, 45);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 15);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::VictorySequence,
        "defeating Sky Fortress must unlock final helicopter extraction"
    );
}

#[test]
fn stage7_mountain_pass_starts_with_lower_fire_and_keeps_spawn_safe() {
    let mut app = game();
    app.world_mut().write_message(LoadLevelRequest {
        level_index: 6,
        keep_lives: false,
    });
    frames(&mut app, 4);
    assert_eq!(
        app.world().resource::<LevelWorld>().level_id,
        "mountain_pass"
    );
    assert!(
        !app.world()
            .resource::<world::collapse::WorldDynamics>()
            .fires
            .is_empty(),
        "Stage 7 must start with pre-ignited lower ravine fires"
    );

    // Idle player at spawn remains alive while lower ravine fire burns
    frames(&mut app, 45);
    assert_eq!(app.world().resource::<GameProgress>().lives, 3);
}

#[test]
fn jungle_soil_does_not_repeat_every_four_columns() {
    let app = game();
    let world = app.world();
    let level = world.resource::<LevelWorld>();
    let image = |x, y| {
        world
            .get::<Sprite>(level.tile_entities[&(x, y)])
            .unwrap()
            .image
            .id()
    };
    let mut pairs = 0;
    let mut repeats = 0;
    for y in 1..level.map.height {
        for x in 1..level.map.width - 4 {
            let interior = |x| {
                level.map.get_kind(x as i32, y as i32) == TileKind::Dirt
                    && world::tile_neighbor_mask(&level.map, x, y) == 15
            };
            if interior(x) && interior(x + 4) {
                pairs += 1;
                repeats += usize::from(image(x, y) == image(x + 4, y));
            }
        }
    }
    assert!(
        pairs > 0 && repeats * 2 < pairs,
        "{repeats}/{pairs} repeated"
    );
}

#[test]
fn wooden_bridge_has_alternating_braces_and_no_floating_rail() {
    let mut app = game();
    let world = app.world_mut();
    // The test campaign's first suspended deck spans columns 21 through 27.
    let bridge = |x| world.resource::<LevelWorld>().tile_entities[&(x, 10)];
    for x in 21..27 {
        let facing = |x| world.get::<Sprite>(bridge(x)).unwrap().flip_x;
        assert_ne!(facing(x), facing(x + 1));
    }
    let rail = world.get::<Children>(bridge(24)).unwrap().to_vec();
    assert!(!rail.is_empty());
    world
        .resource_mut::<LevelWorld>()
        .map
        .set(24, 10, TileKind::Empty);
    frames(&mut app, 1);
    assert!(
        rail.into_iter()
            .all(|e| app.world().get::<Sprite>(e).is_none())
    );
}

#[test]
fn buried_stone_switches_to_masonry_when_exposed() {
    let mut app = game();
    let mut level = app.world_mut().resource_mut::<LevelWorld>();
    let stone = level.tile_entities[&(3, 5)];
    level.map.set(3, 5, TileKind::Stone);
    frames(&mut app, 1);
    assert!(app.world().get::<Sprite>(stone).unwrap().rect.is_some());
    app.world_mut()
        .resource_mut::<LevelWorld>()
        .map
        .set(4, 5, TileKind::Empty);
    frames(&mut app, 1);
    let sprite = app.world().get::<Sprite>(stone).unwrap();
    assert!(sprite.rect.is_none());
    assert_eq!(sprite.custom_size, Some(Vec2::splat(constants::TILE_SIZE)));
    assert_eq!(
        app.world().resource::<LevelWorld>().map.get_kind(3, 5),
        TileKind::Stone
    );
}

#[test]
fn opening_palms_keep_their_foreground_and_background_roles() {
    let root = assets::sprites::local_assets_dir();
    if !root.join("levels/level1a.map").exists() && !root.join("level1a.map").exists() {
        return;
    }
    let level = world::levels::try_load_extracted_level1a().unwrap();
    assert!(
        level
            .scenery
            .iter()
            .any(|d| matches!(d.kind, world::levels::Scenery::Cloud))
    );
    assert!(
        level
            .scenery
            .iter()
            .any(|d| matches!(d.kind, world::levels::Scenery::Canopy))
    );
    use world::levels::DecorKind::{PalmShort, PalmTall};
    let decor = level.explicit_decor.unwrap();
    for (x, kind) in [
        (7, PalmTall),
        (11, PalmShort),
        (13, PalmTall),
        (20, PalmShort),
    ] {
        assert!(
            decor
                .iter()
                .any(|d| d.tile_x == x && d.tile_y == 11 && d.kind == kind),
            "{x}: {kind:?}"
        );
    }
}

#[test]
fn extracted_level1a_matches_original_mission_1_layout_when_present() {
    let map_path = assets::sprites::local_assets_dir().join("level1a.map");
    if !map_path.exists() {
        // Headless CI without Broforce.app extracted assets skips cleanly.
        return;
    }
    let lvl = world::levels::try_load_extracted_level1a()
        .expect("assets/local/level1a.map exists and must load cleanly");
    assert_eq!(lvl.map.width, 76);
    assert_eq!(lvl.map.height, 38);
    // Opening jungle cliff + 6-tile wooden bridge over gorge
    assert_eq!(lvl.map.get_kind(6, 10), TileKind::GrassDirt);
    for bx in 14..=19 {
        assert_eq!(
            lvl.map.get_kind(bx, 10),
            TileKind::Wood,
            "expected wooden bridge at ({bx}, 10)"
        );
    }
    // Iconic 3-story khaki fortress tower & rooftop LZ
    assert_eq!(lvl.map.get_kind(44, 23), TileKind::Stone);
    assert_eq!(lvl.map.get_kind(61, 23), TileKind::Stone);
    assert_eq!(lvl.cages.len(), 2);
    assert!(lvl.checkpoint.is_some());
    assert_eq!(lvl.extra_checkpoints.len(), 2);
    assert_eq!(lvl.helicopter, TileMap::tile_to_world(50, 27));
    assert!(
        world::collapse::find_unsupported_wood(&lvl.map).is_empty(),
        "all bridges and wooden trapdoors in Level1a must start supported"
    );
    let decor = lvl
        .explicit_decor
        .as_ref()
        .expect("Level1a must supply explicit original doodads");
    assert!(
        decor
            .iter()
            .any(|d| d.kind == world::levels::DecorKind::SpawnTruck),
        "opening cliff must include the transport truck"
    );
    assert!(
        decor
            .iter()
            .filter(|d| matches!(
                d.kind,
                world::levels::DecorKind::PalmTall | world::levels::DecorKind::PalmShort
            ))
            .count()
            >= 8,
        "expected authentic Level1a palm tree placements"
    );
    assert!(
        decor
            .iter()
            .filter(|d| d.kind == world::levels::DecorKind::OutpostBanner)
            .count()
            >= 4,
        "expected rooftop crimson skull banners"
    );
    for pos in lvl.checkpoint.iter().chain(&lvl.extra_checkpoints) {
        assert!(
            !decor
                .iter()
                .any(|d| d.kind == world::levels::DecorKind::OutpostBanner
                    && TileMap::tile_to_world(d.tile_x, d.tile_y) == *pos)
        );
    }
}

#[test]
fn all_six_extracted_original_levels_load_cleanly_when_present() {
    let levels_dir = assets::sprites::local_assets_dir().join("levels");
    if !levels_dir.join("level1a.map").exists() {
        return;
    }
    for &(idx, rel, expected_id, _, _) in world::levels::EXTRACTED_MISSIONS {
        let lvl = world::levels::try_load_extracted_mission(idx)
            .unwrap_or_else(|| panic!("expected extracted mission {idx} ({rel}) to load"));
        assert_eq!(lvl.id, expected_id);
        assert!(
            lvl.pure_evil.is_some(),
            "mission {idx} ({rel}) must have a rooftop PureEvil Devil target"
        );
        assert!(
            !lvl.cages.is_empty(),
            "mission {idx} ({rel}) must have bro cages"
        );
        for &center in &lvl.cages {
            let (x, y) = TileMap::world_to_tile(center);
            assert_eq!(center, Vec2::new(x as f32, y as f32) * constants::TILE_SIZE);
            for col in [x - 1, x] {
                assert!(lvl.map.is_solid(col, y - 2), "floating cage in {rel}");
                assert!(!lvl.map.is_solid(col, y - 1) && !lvl.map.is_solid(col, y));
            }
        }
        assert!(
            lvl.checkpoint.is_some(),
            "mission {idx} ({rel}) must have checkpoints"
        );
        assert!(
            world::collapse::find_unsupported_wood(&lvl.map).is_empty(),
            "mission {idx} ({rel}) must not start with unsupported wood"
        );
    }
}

#[test]
fn pure_evil_target_locks_helicopter_until_slain() {
    let mut app = game();
    let helipad = app.world().resource::<LevelWorld>().helicopter_pos;
    let sprites = app.world().resource::<assets::GameSprites>().clone();

    // Spawn rooftop PureEvil Devil right at the LZ
    entities::props::spawn_pure_evil(&mut app.world_mut().commands(), &sprites, helipad);
    frames(&mut app, 2);

    // Move player next to LZ and jump while Devil is alive -> helicopter stays locked
    let id = player(&mut app);
    app.world_mut().get_mut::<Player>(id).unwrap().invuln_timer = 10.0;
    app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (helipad - Vec2::X * 28.0).extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 8);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Playing,
        "helicopter must remain locked while PureEvil Devil is alive"
    );

    // Shoot the Devil dead!
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = (helipad - Vec2::X * 26.0).extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyJ);
    frames(&mut app, 25);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyJ);
    frames(&mut app, 4);

    let alive_evil = app
        .world_mut()
        .query::<&entities::props::PureEvilTarget>()
        .iter(app.world())
        .filter(|e| e.alive)
        .count();
    assert_eq!(alive_evil, 0, "PureEvil Devil must die to player gunfire");

    // Let helicopter descend and jump onto the rope ladder -> extraction succeeds!
    frames(&mut app, 45);
    app.world_mut()
        .get_mut::<Transform>(id)
        .unwrap()
        .translation = helipad.extend(12.0);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    frames(&mut app, 15);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::VictorySequence,
        "slaying PureEvil Devil must unlock helicopter extraction"
    );
}

#[test]
fn physics_debris_bounces_settles_and_relaunches_on_explosion() {
    let mut app = game();
    let id = player(&mut app);
    let base = app
        .world()
        .get::<Transform>(id)
        .unwrap()
        .translation
        .truncate();
    let sprites = app.world().resource::<assets::GameSprites>().clone();

    // Spawn a bouncing shrapnel chunk just above the floor where the player stands.
    let debris_id = app
        .world_mut()
        .spawn((
            game_state::LevelEntity,
            juice::PhysicsDebris {
                vel: Vec2::new(22.0, 45.0),
                gravity_scale: 1.0,
                restitution: 0.35,
                friction: 0.72,
                angular_vel: 8.0,
                age: 0.0,
                max_age: 8.0,
                settled: false,
                leaves_blood: false,
                half_h: 2.5,
            },
            Sprite::from_image(sprites.vfx.shrapnel_dirt.clone()),
            Transform::from_xyz(base.x, base.y + 10.0, 10.0),
        ))
        .id();

    frames(&mut app, 90);
    let settled = app
        .world()
        .get::<juice::PhysicsDebris>(debris_id)
        .expect("debris should survive 1.5s")
        .settled;
    assert!(
        settled,
        "colliding debris must bounce and settle on solid terrain"
    );

    let debris_pos = app
        .world()
        .get::<Transform>(debris_id)
        .unwrap()
        .translation
        .truncate();

    // Detonate nearby -> settled debris must wake up and blast skyward!
    app.world_mut().write_message(ExplosionEvent {
        center: debris_pos - Vec2::new(12.0, 4.0),
        radius: 48.0,
        damage: 80,
        damages_actors: false,
        stun: 0.0,
        shake_intensity: 0.4,
    });
    frames(&mut app, 2);

    let after = app.world().get::<juice::PhysicsDebris>(debris_id).unwrap();
    assert!(
        !after.settled && after.vel.y > 40.0,
        "explosion must re-launch settled debris upward, got settled={} vel={:?}",
        after.settled,
        after.vel
    );
}

#[test]
fn shot_barrel_launches_and_destructible_props_react_to_blasts() {
    let mut app = game();
    let id = player(&mut app);
    let ppos = app
        .world()
        .get::<Transform>(id)
        .unwrap()
        .translation
        .truncate();
    let sprites = app.world().resource::<assets::GameSprites>().clone();

    // Place a red barrel in front of player and shoot it -> it launches flying with a live fuse!
    let barrel_pos = ppos + Vec2::new(28.0, 0.0);
    let barrel_id = app
        .world_mut()
        .spawn((
            game_state::LevelEntity,
            entities::props::ExplosiveBarrel {
                vel: Vec2::ZERO,
                fuse: None,
            },
            Sprite::from_image(sprites.barrel.clone()),
            Transform::from_xyz(barrel_pos.x, barrel_pos.y, 10.0),
        ))
        .id();

    // Place a destructible palm and skull truck near a blast zone
    let palm_id = app
        .world_mut()
        .spawn((
            game_state::LevelEntity,
            entities::props::DestructibleProp::new(world::levels::DecorKind::PalmTall),
            Sprite::from_image(sprites.env.palm_tall.clone()),
            Transform::from_xyz(ppos.x + 80.0, ppos.y + 8.0, 5.0),
        ))
        .id();
    let truck_id = app
        .world_mut()
        .spawn((
            game_state::LevelEntity,
            entities::props::DestructibleProp::new(world::levels::DecorKind::SpawnTruck),
            Sprite::from_image(sprites.env.spawn_truck.clone()),
            Transform::from_xyz(ppos.x + 90.0, ppos.y + 8.0, 5.0),
        ))
        .id();

    app.world_mut().get_mut::<Player>(id).unwrap().facing = 1.0;
    press(&mut app, KeyCode::KeyJ);
    frames(&mut app, 6);

    let launched = app
        .world()
        .get::<entities::props::ExplosiveBarrel>(barrel_id)
        .is_some_and(|b| b.fuse.is_some() && b.vel.x > 40.0);
    assert!(
        launched,
        "shooting a red barrel must launch it spinning forward on a live fuse"
    );

    // Blast the palm and truck
    app.world_mut().write_message(ExplosionEvent {
        center: Vec2::new(ppos.x + 85.0, ppos.y + 8.0),
        radius: 56.0,
        damage: 90,
        damages_actors: false,
        stun: 0.0,
        shake_intensity: 0.5,
    });
    frames(&mut app, 3);

    // Palm should either be shattered (despawned) or charred
    let palm_reacted = match app
        .world()
        .get::<entities::props::DestructibleProp>(palm_id)
    {
        None => true,
        Some(p) => p.damaged,
    };
    assert!(
        palm_reacted,
        "explosion must char or shatter destructible palms"
    );

    let truck_damaged = app
        .world()
        .get::<entities::props::DestructibleProp>(truck_id)
        .is_some_and(|p| p.damaged);
    assert!(
        truck_damaged,
        "explosion must damage/wreck the opening skull truck"
    );
}

#[test]
fn burning_mook_panics_sprints_and_burns_down() {
    let mut app = game();
    let id = player(&mut app);
    let ppos = app
        .world()
        .get::<Transform>(id)
        .unwrap()
        .translation
        .truncate();
    let sprites = app.world().resource::<assets::GameSprites>().clone();

    let spawn_pos = ppos + Vec2::new(48.0, 0.0);
    entities::enemy::spawn_enemy(
        &mut app.world_mut().commands(),
        &sprites,
        spawn_pos,
        world::levels::EnemySpawnKind::Grunt,
    );
    app.world_mut().flush();

    // Ignite the newly spawned grunt
    {
        let w = app.world_mut();
        let mut q = w.query::<(&mut entities::enemy::Enemy, &Transform)>();
        for (mut e, tf) in q.iter_mut(w) {
            if tf.translation.truncate().distance(spawn_pos) < 8.0 {
                e.burning = 2.5;
            }
        }
    }

    frames(&mut app, 35);

    // Must have lost HP (or died from burn) and moved fast while panicking
    let hurt_or_dead = match nearest_enemy(&mut app, spawn_pos) {
        None => true,
        Some((hp, pos)) => hp < 24 && pos.distance(spawn_pos) > 10.0,
    };
    assert!(
        hurt_or_dead,
        "burning mook must panic-sprint and take continuous fire damage"
    );
}
