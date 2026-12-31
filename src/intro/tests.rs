use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::extraction::{ExtractionState, Z_HELI};
use crate::level::load_mission_level;
use crate::player::{Action, EnemyExplosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::OneWayPlatforms;
use crate::vehicles::hero_truck::{HeroTruck, Z_HERO_TRUCK, spawn_hero_truck, truck_platforms};

#[test]
fn hero_can_stand_on_truck_tailgate_and_roof_and_drop_through() {
    use crate::assets::PlayerSprites;
    use crate::input::PlayerInput;
    use crate::player::update_player;
    use std::time::Duration;

    let mut cells = vec![vec![0u8; 20]; 20];
    cells[10].fill(1); // solid ground at y = 10 * 16 + 8 = 168.0
    let grid = TerrainGrid {
        width: 20,
        height: 20,
        cells,
        back: vec![vec![0u8; 20]; 20],
        ..default()
    };

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(grid);
    app.insert_resource(PlayerInput::default());
    app.insert_resource(PlayerSprites {
        body: Handle::default(),
        gun: Handle::default(),
        alt_body: None,
        alt_gun: None,
        extra: Vec::new(),
        projectile: None,
        special: None,
        alt_special: None,
        indicator: Handle::default(),
        grenade: Handle::default(),
    });
    app.insert_resource(OneWayPlatforms(
        truck_platforms(Vec2::new(TARGET_X, START_Y)).to_vec(),
    ));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_player,
        )
            .chain(),
    );

    let make_player = |x: f32, y: f32| {
        (
            Sprite::default(),
            Transform::from_xyz(x, y + SPRITE_OFFSET_Y, 0.0),
            Player {
                spawn: Vec2::new(x, y),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Air,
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
        )
    };

    // 1) Drop onto rear tailgate (x = 80 + 38 = 118, top = 168 + 20.1 = 188.1).
    let player = app
        .world_mut()
        .spawn(make_player(TARGET_X + 38.0, START_Y + 32.0))
        .id();
    for _ in 0..35 {
        app.update();
    }
    let feet_y = app
        .world()
        .entity(player)
        .get::<Transform>()
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(
        app.world().entity(player).get::<Player>().unwrap().grounded,
        "should land grounded on rear tailgate"
    );
    assert!(
        (feet_y - (START_Y + 20.1)).abs() < 0.2,
        "expected tailgate top {}, got {feet_y}",
        START_Y + 20.1
    );

    // 2) Jump UP and left from the tailgate onto the canopy roof (top = 168 + 47 = 215).
    {
        let mut inp = app.world_mut().resource_mut::<PlayerInput>();
        inp.jump_just_pressed = true;
        inp.jump_held = true;
        inp.move_x = -1.0;
    }
    app.update();
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .jump_just_pressed = false;
    for _ in 0..16 {
        app.update();
    }
    app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
    app.world_mut().resource_mut::<PlayerInput>().jump_held = false;
    for _ in 0..45 {
        app.update();
    }
    let tf = *app.world().entity(player).get::<Transform>().unwrap();
    let canopy_y = tf.translation.y - SPRITE_OFFSET_Y;
    assert!(
        app.world().entity(player).get::<Player>().unwrap().grounded,
        "should land grounded on truck canopy roof (x={}, y={canopy_y})",
        tf.translation.x
    );
    assert!(
        (canopy_y - (START_Y + 47.0)).abs() < 0.2,
        "expected canopy roof {}, got {canopy_y}",
        START_Y + 47.0
    );

    // 3) Walk left onto the cab roof (x in [40, 65], top = 168 + 44 = 212)
    // and step right back up onto canopy (+47)!
    app.world_mut().resource_mut::<PlayerInput>().move_x = -1.0;
    for _ in 0..60 {
        app.update();
        let px = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .x;
        if px <= TARGET_X - 24.0 {
            break;
        }
    }
    app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
    for _ in 0..15 {
        app.update();
    }
    let cab_y = app
        .world()
        .entity(player)
        .get::<Transform>()
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(
        (cab_y - (START_Y + 44.0)).abs() < 0.2,
        "expected cab roof {}, got {cab_y}",
        START_Y + 44.0
    );
    app.world_mut().resource_mut::<PlayerInput>().move_x = 1.0;
    for _ in 0..40 {
        app.update();
        let px = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .x;
        if px >= TARGET_X - 4.0 {
            break;
        }
    }
    app.world_mut().resource_mut::<PlayerInput>().move_x = 0.0;
    for _ in 0..10 {
        app.update();
    }
    let back_canopy_y = app
        .world()
        .entity(player)
        .get::<Transform>()
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(
        (back_canopy_y - (START_Y + 47.0)).abs() < 0.2,
        "stepping cab -> canopy should rise smoothly to {}, got {back_canopy_y}",
        START_Y + 47.0
    );

    // 4) Hold Down on the roof -> drops straight through onto solid ground (168.0)!
    app.world_mut().resource_mut::<PlayerInput>().move_y = -1.0;
    for _ in 0..45 {
        app.update();
    }
    let ground_y = app
        .world()
        .entity(player)
        .get::<Transform>()
        .unwrap()
        .translation
        .y
        - SPRITE_OFFSET_Y;
    assert!(
        (ground_y - START_Y).abs() < 0.6,
        "holding Down on truck roof should drop to ground {}, got {ground_y}",
        START_Y
    );
}

#[test]
fn should_arrive_by_heli_detects_chasm_and_blocking_wall() {
    let mut grid = TerrainGrid {
        width: 12,
        height: 8,
        cells: vec![vec![0; 12]; 8],
        back: vec![vec![0; 12]; 8],
        ..Default::default()
    };
    // Flat continuous road from col 0..=8 at row 3 -> Truck!
    grid.cells[3][..=8].fill(1);
    let dest = Vec2::new(80.0, 3.0 * TILE + TILE * 0.5);
    assert!(!should_arrive_by_heli(&grid, dest));
    assert_eq!(resolve_intro_mode(0, false, &grid, dest), IntroMode::Truck);
    assert_eq!(
        resolve_intro_mode(2, false, &grid, dest),
        IntroMode::Helicopter
    );
    assert_eq!(resolve_intro_mode(3, false, &grid, dest), IntroMode::Portal);

    // Break a chasm at col 2 -> Helicopter!
    grid.cells[3][2] = 0;
    assert!(should_arrive_by_heli(&grid, dest));
    assert_eq!(
        resolve_intro_mode(0, false, &grid, dest),
        IntroMode::Helicopter
    );

    // Restore road, place blocking wall at col 3, row 4 -> Helicopter!
    grid.cells[3][2] = 1;
    grid.cells[4][3] = 2;
    assert!(should_arrive_by_heli(&grid, dest));
}

fn test_hidden_player(spawn: Vec2) -> impl Bundle {
    (
        PlayerLife::default(),
        Sprite::default(),
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, 0.0),
        Visibility::Hidden,
        PlayerIntro { pending: true },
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
    )
}

#[test]
fn heli_drop_intro_approaches_releases_hero_and_departs() {
    use std::time::Duration;
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.init_resource::<ExtractionState>();
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_heli_and_portal_intro,
        )
            .chain(),
    );
    let target = Vec2::new(304.0, 174.0);
    let heli = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(target.x - 180.0, target.y + 120.0, Z_HELI),
            IntroHeli {
                pos: target + Vec2::new(-180.0, 120.0),
                vel: Vec2::new(190.0, -120.0),
                target,
                phase: HeliDropPhase::Approaching,
                health: 3,
                timer: 0.0,
                rotor_time: 0.0,
                smoke: 0.0,
                spin_frame: 0,
                frame_time: 0.0,
                released: false,
                fx_spawned: false,
            },
        ))
        .id();
    let player = app
        .world_mut()
        .spawn(test_hidden_player(Vec2::new(304.0, 104.0)))
        .id();
    let mut released = false;
    for _ in 0..240 {
        app.update();
        let hero = app.world().entity(player);
        if !released && !hero.get::<PlayerIntro>().unwrap().pending {
            released = true;
            assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
        }
    }
    assert!(released, "helicopter drop-off must release the hero");
    assert_eq!(
        *app.world().entity(player).get::<Visibility>().unwrap(),
        Visibility::Inherited
    );
    assert!(
        app.world().get_entity(heli).is_err(),
        "helicopter should fly off-screen and despawn cleanly after drop-off"
    );
    let end = app.world().resource::<ExtractionState>();
    assert_eq!(end.flights, 1, "it counts for the one that takes him away");
}

/// `Player.WorkOutSpawnScenario`, `Map.FindStartLocation` and
/// `Map.AddBroToHeroTransport`. The spawn point of the sky fortress is unused.
#[test]
fn levels_with_a_spawn_point_let_the_hero_in_there() {
    use IntroMode::{Helicopter, Instant, Portal, Truck};
    let cell = |col: u16, row: u16| Vec2::new(col.into(), row.into()) * TILE;
    for (index, mode, place) in [
        (14, Instant, cell(0, 20)),
        (16, Portal, cell(20, 13)),
        (20, Truck, Vec2::new(80.0, 72.0)),
        (22, Portal, cell(3, 15)),
        (23, Instant, cell(17, 7)),
    ] {
        let mut level = load_mission_level(&local_assets_dir(), index);
        let grid = TerrainGrid::from_level(&level);
        assert_eq!(arrival(&level, &grid), (mode, place), "level {index}");
        level.start_from((60, 20));
        let again = (Helicopter, cell(60, 20));
        assert_eq!(arrival(&level, &grid), again, "level {index}");
    }
}

#[test]
fn he_stands_at_the_spawn_point_at_once_or_leaps_out_of_a_portal_around_it() {
    use std::time::Duration;
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&local_assets_dir(), &mut images);
    let hero = |index: usize, seconds: f32| {
        let level = load_mission_level(&local_assets_dir(), index);
        let grid = TerrainGrid::from_level(&level);
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        let step = |mut time: ResMut<Time>| time.advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.add_systems(Update, (step, update_heli_and_portal_intro).chain());
        let hidden = test_hidden_player(Vec2::splat(500.0));
        let hero = app.world_mut().spawn(hidden).id();
        spawn_intro_for_level(&mut app.world_mut().commands(), &art, None, &grid, &level);
        app.world_mut().flush();
        for _ in 0..(seconds * 60.0) as u32 {
            app.update();
            let places = app.world_mut().query::<&AtOnce>().iter(app.world()).count();
            assert_eq!(places, 0, "it lets him in once");
            let hero = app.world().entity(hero);
            if !hero.get::<PlayerIntro>().unwrap().pending {
                assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
                let place = hero.get::<Transform>().unwrap().translation.truncate();
                let vel = hero.get::<Player>().unwrap().vel;
                return (place - Vec2::Y * SPRITE_OFFSET_Y, vel);
            }
        }
        panic!("nobody let him in");
    };
    assert_eq!(hero(14, 0.1), (Vec2::new(0.0, 320.0), Vec2::ZERO));
    let (place, vel) = hero(16, 3.0);
    assert_eq!((place, vel.x), (Vec2::new(320.0, 208.0), 60.0));
}

/// `ReleaseBros` lets the new bro begin, and his `Start` makes him invulnerable.
#[test]
fn nothing_hurts_him_for_two_seconds_after_the_truck_let_him_out() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.add_systems(Update, update_intro);
    let hero = app.world_mut().spawn(test_hidden_player(Vec2::ZERO)).id();
    let stop = Vec2::new(80.0, 72.0);
    let mut commands = app.world_mut().commands();
    let truck = spawn_hero_truck(&mut commands, Handle::default(), stop);
    app.world_mut().flush();
    let mut truck = app.world_mut().get_mut::<HeroTruck>(truck).unwrap();
    truck.is_driving = false;
    app.update();
    let hero = app.world().entity(hero);
    assert!(!hero.get::<PlayerIntro>().unwrap().pending);
    assert_eq!(hero.get::<PlayerLife>().unwrap().invuln, 2.0);
}

#[test]
fn truck_draws_in_front_of_every_level_decor_sprite() {
    use crate::level::{CAMPAIGN_MISSIONS, load_mission_level};
    use crate::terrain::{TerrainPiece, Z_BRICK_EDGE, Z_FOREGROUND_DOODADS, spawn_terrain};
    use bevy::ecs::world::CommandQueue;

    let root = crate::assets::local_assets_dir();
    if !root.join("levels/level1a.full").exists() {
        return; // assets/local is a gitignored local cache
    }
    let mut images = Assets::<Image>::default();
    let art = L1TerrainSprites::load(&root, &mut images);
    for (index, mission) in CAMPAIGN_MISSIONS.iter().enumerate() {
        let level = load_mission_level(&root, index);
        let grid = TerrainGrid::from_level(&level);
        let mut world = World::new();
        let mut queue = CommandQueue::default();
        spawn_terrain(&mut Commands::new(&mut queue, &world), &art, &grid, &level);
        queue.apply(&mut world);
        let front_decor_z = world
            .query_filtered::<&Transform, With<TerrainPiece>>()
            .iter(&world)
            .map(|tf| tf.translation.z)
            .filter(|z| (Z_FOREGROUND_DOODADS - 1.0..Z_BRICK_EDGE).contains(z))
            .fold(f32::MIN, f32::max);
        assert!(
            front_decor_z < Z_HERO_TRUCK,
            "{}: decor at z {front_decor_z} covers the truck at z {Z_HERO_TRUCK}",
            mission.id
        );
    }
}

#[test]
fn intro_heli_can_be_shot_down_releases_hero_and_crashes_into_ground() {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use crate::assets::bro_defs::BROS;
    use crate::audio::Sfx;
    use crate::helicopter::strike_helicopters;
    use crate::player::{Bullet, Explosion, WreckBlast};
    use crate::terrain::TerrainHealth;
    use crate::vfx::{Breakable, VfxEvent};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )));
    let mut raw_terrain = vec![vec![0u8; 24]; 20];
    raw_terrain[0].fill(1);
    raw_terrain[1].fill(1);
    let level = LevelData {
        width: 24,
        height: 20,
        raw_back: vec![vec![0u8; 24]; 20],
        raw_terrain,
        ..Default::default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    app.insert_resource(grid);
    app.insert_resource(hp);
    app.init_resource::<crate::terrain::TerrainDirty>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (strike_helicopters, update_heli_and_portal_intro).chain(),
    );

    let hero = app
        .world_mut()
        .spawn(test_hidden_player(Vec2::new(160.0, 24.0)))
        .id();
    let heli_pos = Vec2::new(160.0, 120.0);
    app.world_mut().spawn((
        Sprite::default(),
        Transform::from_xyz(heli_pos.x, heli_pos.y + 34.0, Z_HELI),
        IntroHeli {
            pos: heli_pos,
            vel: Vec2::new(80.0, -40.0),
            target: Vec2::new(160.0, 118.0),
            phase: HeliDropPhase::Approaching,
            health: 3,
            timer: 0.0,
            rotor_time: 0.0,
            smoke: 0.0,
            spin_frame: 0,
            frame_time: 0.0,
            released: false,
            fx_spawned: false,
        },
    ));
    app.update();

    // Shoot the intro helicopter for 3 damage via a real Bullet through `strike_helicopters`.
    let heli_pos = app
        .world_mut()
        .query::<&IntroHeli>()
        .single(app.world())
        .unwrap()
        .pos;
    let mut pdef = BROS[0].projectile;
    pdef.damage = 3;
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(200.0, 0.0),
            life: 0.5,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        Transform::from_xyz(heli_pos.x + 4.0, heli_pos.y + 20.0, 0.0),
    ));
    app.update();

    // Helicopter enters Crashing and immediately releases the hidden hero so they aren't stranded.
    let heli_phase = app
        .world_mut()
        .query::<&IntroHeli>()
        .single(app.world())
        .unwrap()
        .phase;
    assert_eq!(heli_phase, HeliDropPhase::Crashing);
    assert!(
        !app.world().get::<PlayerIntro>(hero).unwrap().pending,
        "shooting down the drop-off heli before hover must release the hero"
    );
    assert_eq!(
        *app.world().get::<Visibility>(hero).unwrap(),
        Visibility::Inherited
    );

    // Step until the crashing helicopter slams into the ground and explodes into gibs.
    let mut saw_gibs = false;
    for _ in 0..180 {
        app.update();
        let vfx = app.world().resource::<Messages<VfxEvent>>();
        let mut reader = vfx.get_cursor();
        if reader.read(vfx).any(|e| {
            matches!(
                e,
                VfxEvent::DoodadGibs {
                    doodad: Breakable::Helicopter,
                    ..
                }
            )
        }) {
            saw_gibs = true;
        }
        if app
            .world_mut()
            .query::<&IntroHeli>()
            .iter(app.world())
            .count()
            == 0
        {
            break;
        }
    }
    assert_eq!(
        app.world_mut()
            .query::<&IntroHeli>()
            .iter(app.world())
            .count(),
        0,
        "crashing intro helicopter must despawn on ground impact"
    );
    assert!(
        saw_gibs,
        "crashing intro helicopter must burst into Helicopter gibs"
    );
}
