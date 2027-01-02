use super::movement::*;
use super::weapons::*;
use super::*;

mod acid;
mod acrobatics;
mod alarms;
mod alien_cages;
mod alien_earth;
mod alien_flesh;
mod alien_war;
mod amazon_alien0;
mod amazon_boss;
mod amazon_mosquitoes;
mod ambush;
mod ammo_boxes;
mod anderbro_dash;
mod barbed_wire;
mod barrels;
mod beefy_satan;
mod beehive;
mod beheading;
mod big_blocks;
mod big_suicide_intro;
mod blast_throws;
mod blimp;
mod blindness;
mod block_fires;
mod blood_falls;
mod blood_pool;
mod bombardment;
mod bombers;
mod bone_traps;
mod bone_worm;
mod boomer;
mod boss_strikes;
mod boulders;
mod bro_lee_dash;
mod bros;
mod bunker_islands;
mod cars;
mod ceiling_hang;
mod checkpoints;
mod city_demo;
mod city_props;
mod city_ziplines;
mod climbers;
mod congo_caves;
mod congo_deeper;
mod congo_elevator;
mod corpse_cages;
mod covert_missions;
mod covert_missions_2;
mod crates;
mod cross;
mod decor;
mod depth;
mod dogs;
mod doodad_blows;
mod doors;
mod drill_carrier;
mod drills_bombardment;
mod drips;
mod eggs;
mod elevators;
mod enter_portal;
mod exit_portal;
mod explosive_shots;
mod face_hugger;
mod fire;
mod fire_sources;
mod fireballs;
mod flame_worm;
mod flashes;
mod footsteps;
mod forest_props;
mod gore;
mod grenadier;
mod grenadier_intro;
mod grenadier_pit;
mod ground;
mod hanging;
mod hawaii;
mod hawaii_worms;
mod hearing;
mod helicopter;
mod hell_air;
mod hell_brute;
mod hell_intro;
mod hell_props;
mod hell_satan_run;
mod hell_taunt_gates;
mod hell_temple;
mod hell_tomb_trench;
mod hell_worm_trap;
mod hero_truck;
mod kazakhstan;
mod kazakhstan_boss;
mod knife;
mod korea_ziplines;
mod land_mines;
mod level_end;
mod long_grass;
mod lost_soul;
mod lurker;
mod maggots;
mod melter;
mod missiles;
mod mook_doors;
mod motorbike;
mod mouth_pipes;
mod muscle_temples;
mod muscle_temples_2;
mod new_guinea;
mod new_guinea_boss;
mod own_grenades;
mod panama_aliens;
mod panama_cliff;
mod panama_facehuggers;
mod panama_prelude;
mod panama_start;
mod panes;
mod panic;
mod parachute;
mod philippines;
mod pigs;
mod pipes;
mod quiet_city;
mod rescue_cages;
mod return_zone;
mod rider;
mod rings;
mod roofs;
mod runners;
mod sandbags;
mod saw_blades;
mod scenes;
mod scout;
mod shocks;
mod short_bunker;
mod skulls;
mod slime;
mod slots;
mod small_cages;
mod soldiers;
mod soul_turret;
mod spikes;
mod sprint;
mod stains;
mod tanks;
mod tear_gas;
mod transformer;
mod trucks;
mod undead;
mod undead_bomber;
mod villagers;
mod wall_attacks;
mod wall_jump;
mod warlock;
mod webs;
mod whip;
mod white_house;
mod ziplines;

#[test]
fn running_uses_row_one_and_eight_frames() {
    assert_eq!(body_frame(Action::Run, 0, Vec2::ZERO), (0, 1));
    assert_eq!(body_frame(Action::Run, 7, Vec2::ZERO), (7, 1));
    assert_eq!(body_frame(Action::Run, 8, Vec2::ZERO), (0, 1));
}

#[test]
fn idle_and_duck_idle_stay_planted_on_single_frame() {
    for f in 0..8 {
        assert_eq!(body_frame(Action::Idle, f, Vec2::ZERO), (0, 0));
        assert_eq!(body_frame(Action::DuckIdle, f, Vec2::ZERO), (6, 0));
    }
}

#[test]
fn duck_and_climb_use_original_sheet_rows() {
    assert_eq!(body_frame(Action::DuckIdle, 0, Vec2::ZERO), (6, 0));
    assert_eq!(body_frame(Action::DuckRun, 0, Vec2::ZERO), (8, 1));
    assert_eq!(body_frame(Action::Ladder, 0, Vec2::ZERO), (0, 5));
    assert_eq!(body_frame(Action::Ladder, 3, Vec2::new(0.0, 90.0)), (3, 5));
    assert_eq!(body_frame(Action::Ladder, 4, Vec2::new(0.0, -90.0)), (9, 5));
    assert_eq!(body_frame(Action::WallDrag, 0, Vec2::ZERO), (12, 2));
    assert_eq!(body_frame(Action::WallClimb, 2, Vec2::ZERO), (14, 2));
}

#[test]
fn jump_frames_follow_original_velocity_branches() {
    // Rising fast, moving horizontally.
    assert_eq!(body_frame(Action::Air, 1, Vec2::new(80.0, 40.0)), (1, 2));
    // useNewFrames=1: fast fall while moving x uses 3..5 row 2;
    // static fall uses 9..11 row 2.
    assert_eq!(body_frame(Action::Air, 5, Vec2::new(80.0, -100.0)), (5, 2));
    assert_eq!(body_frame(Action::Air, 5, Vec2::new(0.0, -100.0)), (11, 2));
}

#[test]
fn horizontal_acceleration_reaches_run_speed() {
    let mut x = 0.0;
    for _ in 0..120 {
        x = accel_right(x, RUN_SPEED, 1.0 / 60.0);
        assert!(x <= RUN_SPEED);
    }
    assert!((x - RUN_SPEED).abs() < 0.01);
    let mut left = 0.0;
    for _ in 0..120 {
        left = accel_left(left, RUN_SPEED, 1.0 / 60.0);
    }
    assert!((left + RUN_SPEED).abs() < 0.01);
}

#[test]
fn chakram_returns_to_xebro_and_is_caught() {
    let mut app = bro_app(35);
    assert_eq!(bro_defs::BROS[35].special.class, "Chakram");
    assert_eq!(player_ammo(&mut app), 1);

    // Build a floor (row 0, already solid), wall (col 5, rows 1..=2), and
    // ceiling (row 2, cols 2..=5) so the Chakram bounces off floor and wall,
    // reverses direction, and returns to Xebro (`Chakram.cs:294-384`).
    {
        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        for row in &mut grid.cells[1..=2] {
            row[5] = 2;
        }
        grid.cells[2][2..=5].fill(2);
    }

    // Throw through input (`Xebro.UseSpecial` / `ThrowChakram`, `Xebro.cs:465-490`).
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );

    let mut saw_floor_bounce = false;
    let mut saw_wall_bounce = false;
    let mut max_bounces = 0u8;
    let mut caught = false;

    for _ in 0..120 {
        step_app(&mut app, PlayerInput::default());
        let mut q = app.world_mut().query::<(&Bullet, &ChakramState)>();
        let mut active = false;
        for (b, cs) in q.iter(app.world()) {
            active = true;
            max_bounces = max_bounces.max(cs.bounces);
            if cs.bounces >= 1 && b.vel.y > 0.0 {
                saw_floor_bounce = true;
            }
            if cs.bounces >= 2 && b.vel.x < 0.0 {
                saw_wall_bounce = true;
            }
        }
        if saw_wall_bounce && !active {
            caught = true;
            break;
        }
    }

    assert!(saw_floor_bounce, "Chakram must bounce up off the floor");
    assert!(
        saw_wall_bounce && max_bounces >= 2,
        "Chakram must bounce left off the wall (max_bounces={max_bounces})"
    );
    assert!(
        caught,
        "Chakram must be caught on return (Chakram.cs:369-384)"
    );
    // One more tick for `run_frame` to consume `chakram_caught` and restore ammo.
    step_app(&mut app, PlayerInput::default());
    assert_eq!(
        player_ammo(&mut app),
        1,
        "caught Chakram must restore Xebro's ammo to 1 (Xebro.cs:492-496)"
    );
}

#[test]
fn grenade_specials_split_and_linger() {
    use std::time::Duration;
    let mut grid = TerrainGrid {
        width: 9,
        height: 9,
        cells: vec![vec![0; 9]; 9],
        back: vec![vec![0; 9]; 9],
        ..default()
    };
    for cell in &mut grid.cells[0][..] {
        *cell = 2;
    }
    let mut app = App::new();
    app.add_message::<Explosion>();
    app.insert_resource(grid);
    app.insert_resource(Time::<()>::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_grenades,
            update_delay_explosions,
        )
            .chain(),
    );
    // Cluster grenade splits into 3 short-fuse bomblets.
    let cluster = bro_defs::BROS[2].special;
    assert_eq!(cluster.class, "GrenadeCluster");
    app.world_mut().spawn((
        Grenade {
            vel: Vec2::ZERO,
            life: 0.01,
            spin: 0.0,
            def: cluster,
            stuck: false,
        },
        Sprite::default(),
        Transform::from_xyz(72.0, 60.0, 0.0),
    ));
    app.update();
    let mut q = app.world_mut().query::<(&Grenade, &Transform)>();
    let (children, delays) = q
        .iter(app.world())
        .fold((0, 0), |(g, d), (_gren, _tf)| (g + 1, d));
    assert_eq!(children, 3, "cluster spawns 3 bomblets");
    assert_eq!(delays, 0);

    // Molotov (`DirtyBrory`, id=32) detonates on first bounce, burns ground
    // across radius 64, and splits into 4 `GrenadeMolotovFire` children
    // (`GrenadeMolotov.cs:46-84`).
    let molotov = bro_defs::BROS[32].special;
    assert_eq!(molotov.class, "GrenadeMolotov");
    app.world_mut().spawn((
        Grenade {
            vel: Vec2::new(0.0, -200.0),
            life: 1.8,
            spin: 0.0,
            def: molotov,
            stuck: false,
        },
        Sprite::default(),
        Transform::from_xyz(72.0, 12.0, 0.0),
    ));
    app.update();
    let mut mq = app
        .world_mut()
        .query_filtered::<&Grenade, With<MolotovFire>>();
    let molotov_children: Vec<f32> = mq.iter(app.world()).map(|g| g.vel.length()).collect();
    assert_eq!(
        molotov_children.len(),
        4,
        "molotov splits into 4 MolotovFire children on first bounce (GrenadeMolotov.cs:54-65)"
    );
    assert!(
        molotov_children
            .iter()
            .all(|&spd| (205.0..=265.0).contains(&spd)),
        "molotov children must launch at 210..260 px/s, got {molotov_children:?}"
    );

    // Hologram grenade spawns a temporary decoy of the active bro.
    let hologram = bro_defs::BROS[9].special;
    assert_eq!(hologram.class, "GrenadeHologram");
    app.world_mut().spawn((
        Grenade {
            vel: Vec2::ZERO,
            life: 0.01,
            spin: 0.0,
            def: hologram,
            stuck: false,
        },
        Sprite::default(),
        Transform::from_xyz(72.0, 60.0, 0.0),
    ));
    app.update();
    let mut dq = app.world_mut().query::<&HologramDecoy>();
    assert!(dq.iter(app.world()).count() >= 1, "hologram decoy spawned");

    // Airstrike spawns three falling rockets above the blast.
    let airstrike = bro_defs::BROS[3].special;
    assert_eq!(airstrike.class, "GrenadeAirstrike");
    app.world_mut().spawn((
        Grenade {
            vel: Vec2::ZERO,
            life: 0.01,
            spin: 0.0,
            def: airstrike,
            stuck: false,
        },
        Sprite::default(),
        Transform::from_xyz(72.0, 60.0, 0.0),
    ));
    app.update();
    let mut bq = app
        .world_mut()
        .query_filtered::<&Bullet, Without<StrikeBox>>();
    let rockets: Vec<_> = bq.iter(app.world()).collect();
    assert_eq!(rockets.len(), 3, "airstrike spawns 3 falling rockets");
    assert!(
        rockets
            .iter()
            .all(|b| b.vel.y < 0.0 && b.def.explode_range == 48.0)
    );
}

#[test]
fn in_place_bro_swap_keeps_transform() {
    use crate::assets::HudSprites;
    let root = local_assets_dir();
    if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
        return;
    }
    let mut app = App::new();
    let mut images = Assets::<Image>::default();
    let def0 = bro_defs::BROS[0];
    let def1 = bro_defs::BROS[1];
    let sprites = PlayerSprites::load(&root, &mut images, &def0);
    let hud = HudSprites::load(&root, &mut images, &def0);
    app.insert_resource(images);
    app.insert_resource(sprites);
    app.insert_resource(hud);
    app.insert_resource(ActiveBroDef(def0));
    app.insert_resource(PendingBroSwitch(Some(def1), false));
    app.add_systems(Update, apply_bro_switch);
    let p = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(123.0, 45.0, 0.0),
            PlayerLife::default(),
            Player {
                spawn: Vec2::new(48.0, 8.0),
                vel: Vec2::new(30.0, -10.0),
                facing: -1.0,
                grounded: true,
                ducking: true,
                on_ladder: false,
                wall_dir: 0,
                action: Action::DuckRun,
                frame: 4,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 0,
                using_special: false,
                special_thrown: false,
            },
        ))
        .id();
    app.update();
    assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
    let tf = app.world().entity(p).get::<Transform>().unwrap();
    assert!((tf.translation.x - 123.0).abs() < 0.01);
    assert!((tf.translation.y - 45.0).abs() < 0.01);
    let player = app.world().entity(p).get::<Player>().unwrap();
    assert_eq!(player.vel, Vec2::ZERO);
    assert_eq!(player.action, Action::Idle);
    assert_eq!(player.special_ammo, def1.special_ammo);
    // `TestVanDammeAnim.Start` of the new bro.
    let life = app.world().entity(p).get::<PlayerLife>().unwrap();
    assert_eq!(life.invuln, 2.0);
}

#[test]
fn cycle_bro_system_swaps_sheets_and_hud_pips() {
    use crate::assets::HudSprites;
    let root = local_assets_dir();
    if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
        return; // assets/local is a gitignored local cache
    }
    let mut app = App::new();
    let mut images = Assets::<Image>::default();
    let def0 = bro_defs::BROS[0];
    let sprites = PlayerSprites::load(&root, &mut images, &def0);
    let hud = HudSprites::load(&root, &mut images, &def0);
    app.insert_resource(images);
    app.insert_resource(sprites);
    app.insert_resource(hud);
    app.insert_resource(ActiveBroDef(def0));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(PlayerInput {
        cycle_bro_just_pressed: true,
        ..Default::default()
    });
    app.add_systems(Update, (cycle_bro, apply_bro_switch).chain());
    let spawn = Vec2::new(48.0, 8.0);
    let p = app
        .world_mut()
        .spawn((
            Sprite::default(),
            Transform::from_xyz(100.0, 100.0, 0.0),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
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
        ))
        .id();
    let gun = app.world_mut().spawn((Sprite::default(), GunVisual)).id();
    let avatar = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
    let mut pips = vec![];
    for i in 0..6 {
        pips.push(
            app.world_mut()
                .spawn((Sprite::default(), HudGrenadePip(i), Visibility::Inherited))
                .id(),
        );
    }
    app.update();
    let def1 = bro_defs::BROS[1];
    assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
    let tf = app.world().entity(p).get::<Transform>().unwrap();
    assert!((tf.translation.x - spawn.x).abs() < 0.01);
    assert!(app.world().entity(gun).get::<Sprite>().unwrap().image != Handle::default());
    assert!(app.world().entity(avatar).get::<Sprite>().unwrap().image != Handle::default());
    let visible = pips
        .iter()
        .filter(|e| *app.world().entity(**e).get::<Visibility>().unwrap() == Visibility::Inherited)
        .count();
    assert_eq!(visible, def1.special_ammo.min(6) as usize);
}

#[test]
fn bro_roster_cycles_through_all_48_and_wraps() {
    let mut def = bro_defs::BROS[0];
    for _ in 0..bro_defs::BROS.len() {
        def = next_bro_def(def);
    }
    assert_eq!(def.id, bro_defs::BROS[0].id);
    assert_eq!(next_bro_def(bro_defs::BROS[0]).id, bro_defs::BROS[1].id);
    assert_eq!(
        next_bro_def(*bro_defs::BROS.last().unwrap()).id,
        bro_defs::BROS[0].id
    );
}

#[test]
fn gun_offsets_match_set_gun_position_calls() {
    assert_eq!(gun_offset(Action::Idle, 0.0), Vec2::ZERO);
    assert_eq!(gun_offset(Action::Run, 0.0), Vec2::ZERO);
    assert_eq!(gun_offset(Action::DuckIdle, 0.0), Vec2::new(2.0, -1.0));
    assert_eq!(gun_offset(Action::DuckRun, 0.0), Vec2::new(2.0, -1.0));
    assert_eq!(gun_offset(Action::Air, 40.0), Vec2::ZERO);
    assert_eq!(gun_offset(Action::Air, 0.0), Vec2::new(0.0, 1.0));
    assert_eq!(gun_offset(Action::Air, -80.0), Vec2::new(0.0, 2.0));
}

#[test]
fn horizontal_accel_matches_add_speed_formulas() {
    // First frame from rest: clamp to 25, +2*speed*t, and when under 50
    // the reverse/turn bonus +2.6*speed*t is also applied.
    let first = accel_right(0.0, RUN_SPEED, 1.0 / 60.0);
    let expected = 25.0 + (RUN_ACCEL + RUN_REVERSE_ACCEL) / 60.0;
    assert!((first - expected).abs() < 1e-3, "first={first}");
    // Above 50 only the +2*speed*t term applies.
    let before = 80.0;
    let after = accel_right(before, RUN_SPEED, 1.0 / 60.0);
    assert!((after - (before + RUN_ACCEL / 60.0)).abs() < 1e-3);
    // Mirrored left formula enforces -25 start and -2.6*speed turn bonus.
    let left = accel_left(0.0, RUN_SPEED, 1.0 / 60.0);
    assert!((left + expected).abs() < 1e-3, "left={left}");
}

#[test]
fn solid_half_extents_match_original_box_collider() {
    assert_eq!(COLLIDER_HALF.x, 5.0);
    assert_eq!(COLLIDER_HALF.y, 9.5);
}
#[test]
fn knife_wall_drag_and_climb_frames_match_original_sheet() {
    // AnimateWallDrag: even hand cols 12..16, odd hand 22..26 on row 2.
    assert_eq!(wall_drag_frame(0, 0, 0.0), (12, 2));
    assert_eq!(wall_drag_frame(4, 0, 0.0), (16, 2));
    assert_eq!(wall_drag_frame(3, 1, 0.0), (25, 2));
    // Fast rise clamps to cols 12/13 or 22/23.
    assert_eq!(wall_drag_frame(4, 0, 120.0), (13, 2));
    assert_eq!(wall_drag_frame(4, 1, 120.0), (23, 2));

    // AnimateWallClimb: frames 0..7 use 12..16 / 22..26; frames >= 8
    // stretch the arm upward with 16..21 / 26..31 as climbed grows.
    assert_eq!(wall_climb_frame(0, 0, 0.0), (12, 2));
    assert_eq!(wall_climb_frame(2, 0, 0.0), (14, 2));
    assert_eq!(wall_climb_frame(2, 1, 0.0), (24, 2));
    assert_eq!(wall_climb_frame(8, 0, 0.0), (16, 2));
    assert_eq!(wall_climb_frame(8, 0, 10.0), (21, 2));
    assert_eq!(wall_climb_frame(9, 1, 4.0), (28, 2));
}

#[test]
fn knife_wall_climb_boost_hold_and_hand_switch() {
    let mut player = Player {
        spawn: Vec2::ZERO,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: false,
        ducking: false,
        on_ladder: false,
        wall_dir: 1,
        action: Action::WallClimb,
        frame: 8,
        frame_counter: 0.0,
        frame_rate: WALL_CLIMB_FRAME_RATE,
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
    };
    animate_knife_wall_climb(&mut player, 100.0, KNIFE_CLIMB_STAB_HEIGHT);
    assert_eq!(player.vel.y, WALL_CLIMB_BOOST);
    assert_eq!(player.frame_rate, WALL_CLIMB_BOOST_RATE);
    assert_eq!(player.last_knife_stab_y, 100.0 + KNIFE_CLIMB_STAB_HEIGHT);

    // Frame 1 holds while rising fast.
    player.frame = 1;
    player.vel.y = 50.0;
    animate_knife_wall_climb(&mut player, 101.0, KNIFE_CLIMB_STAB_HEIGHT);
    assert_eq!(player.frame, 0);
    assert_eq!(player.frame_rate, WALL_CLIMB_HOLD_RATE);

    // Climbing 12+ px past the stab resets the cycle and swaps hands.
    player.frame = 9;
    player.vel.y = 40.0;
    animate_knife_wall_climb(
        &mut player,
        100.0 + KNIFE_CLIMB_STAB_HEIGHT + 12.5,
        KNIFE_CLIMB_STAB_HEIGHT,
    );
    assert_eq!(player.frame, -1);
    assert_eq!(player.knife_hand, 1);
}
// --- Headless end-to-end simulation of the real `update_player` system ---

fn ladder_test_app() -> App {
    let mut grid = TerrainGrid {
        width: 7,
        height: 9,
        cells: vec![vec![0; 7]; 9],
        back: vec![vec![0; 7]; 9],
        ..default()
    };
    // Ground floor (top edge y = 8).
    for cell in &mut grid.cells[0][..] {
        *cell = 2;
    }
    // Ladder column x=3 (world x=48), rows 1..=4 (vertical span 8..72).
    for row in &mut grid.cells[1..=4] {
        row[3] = 6;
    }
    // Platform at the ladder top (row 4 top edge y = 72) around the shaft.
    for x in [1, 2, 4, 5] {
        grid.cells[4][x] = 2;
    }

    let spawn = Vec2::new(48.0, 8.0);
    app_with_grid(grid, spawn)
}

fn app_with_grid(grid: TerrainGrid, spawn: Vec2) -> App {
    use std::time::Duration;

    let mut app = App::new();
    app.insert_resource(grid);
    app.insert_resource(Time::<()>::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(ActiveSpecialBuffs::default());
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
    app.add_systems(Update, update_player);
    app.world_mut().spawn((
        Sprite::default(),
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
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
            frame_rate: IDLE_FRAME_RATE,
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
    ));
    app.add_systems(
        Update,
        (|mut time: ResMut<Time>| {
            time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
        })
        .before(update_player),
    );
    app
}

fn step_app(app: &mut App, input: PlayerInput) {
    app.insert_resource(input);
    app.update();
}

fn player_state(app: &mut App) -> (Vec2, bool, bool) {
    let mut q = app
        .world_mut()
        .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
    let (tf, p) = q.single(app.world()).unwrap();
    (
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
        p.grounded,
        p.on_ladder,
    )
}

fn hold(up: bool, down: bool, left: bool, right: bool) -> PlayerInput {
    PlayerInput {
        move_x: if left {
            -1.0
        } else if right {
            1.0
        } else {
            0.0
        },
        move_y: if up {
            1.0
        } else if down {
            -1.0
        } else {
            0.0
        },
        ..Default::default()
    }
}

#[test]
fn e2e_ladder_climb_with_side_input_keeps_climbing() {
    let mut app = ladder_test_app();
    let start = player_state(&mut app).0;
    // Early frames: still gripping the ladder while moving up and right.
    for _ in 0..8 {
        step_app(&mut app, hold(true, false, false, true));
    }
    let (pos, _, on_ladder) = player_state(&mut app);
    assert!(
        on_ladder,
        "still gripping the ladder early in the sideways drift"
    );
    assert!(
        pos.y > start.y + 2.0,
        "holding up + right must still climb (start {start:?}, now {pos:?})"
    );
    assert!(
        pos.x > start.x,
        "holding right moves the bro right on the ladder"
    );

    // Continuing right dismounts sideways while keeping climb progress.
    for _ in 0..40 {
        step_app(&mut app, hold(true, false, false, true));
    }
    let (pos, grounded, on_ladder) = player_state(&mut app);
    assert!(
        !on_ladder,
        "holding right must let the bro leave the ladder sideways"
    );
    assert!(pos.x > start.x + 4.0, "sideways exit moved right ({pos:?})");
    assert!(
        grounded && (pos.y - start.y).abs() < 0.5,
        "after dismounting sideways the bro lands on the floor ({pos:?})"
    );
}

#[test]
fn e2e_ladder_top_launches_above_the_ledge() {
    let mut app = ladder_test_app();
    let mut max_y: f32 = 0.0;
    for _ in 0..150 {
        step_app(&mut app, hold(true, false, false, false));
        let (pos, _, _) = player_state(&mut app);
        max_y = max_y.max(pos.y);
    }
    assert!(
        max_y > 72.5,
        "climbing to the top must retain upward momentum over the ledge top (max_y={max_y})"
    );
}

#[test]
fn e2e_ladder_top_step_onto_platform_sideways() {
    let mut app = ladder_test_app();
    for _ in 0..40 {
        step_app(&mut app, hold(true, false, false, false));
    }
    let (near_top, _, _) = player_state(&mut app);
    assert!(
        near_top.y > 55.0,
        "reached near ladder top first ({near_top:?})"
    );
    let mut landed = false;
    for _ in 0..140 {
        step_app(&mut app, hold(true, false, true, false));
        let (pos, grounded, on_ladder) = player_state(&mut app);
        if grounded && !on_ladder && pos.y > 70.0 && pos.x < 48.0 {
            landed = true;
            assert!(
                (pos.y - 72.0).abs() < 0.5,
                "landed on platform top ({pos:?})"
            );
            break;
        }
    }
    assert!(
        landed,
        "holding up + left at ladder top must step onto the platform"
    );
}
/// The bubble over the hero after `show`, with its picture (`None`: hidden).
fn bubble_app() -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.init_resource::<PlayerInput>();
    let tick = |mut time: ResMut<Time>| {
        time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
    };
    app.add_systems(Update, (tick, update_player_bubble).chain());
    let mut bubble = PlayerBubble::default();
    bubble.show();
    let look = (Sprite::default(), Visibility::Hidden, bubble);
    let bubble = app.world_mut().spawn(look).id();
    app.world_mut().spawn(PlayerLife::default());
    (app, bubble)
}

fn bubble_picture(app: &mut App, bubble: Entity, seconds: f32) -> Option<usize> {
    for _ in 0..(seconds * 60.0).round() as usize {
        app.update();
    }
    let look = app.world().entity(bubble);
    let left = look.get::<Sprite>().unwrap().rect.unwrap().min.x;
    (*look.get::<Visibility>().unwrap() != Visibility::Hidden).then_some(left as usize / 32)
}

#[test]
fn the_bubble_opens_rests_and_goes_away() {
    let (mut app, bubble) = bubble_app();
    assert_eq!(bubble_picture(&mut app, bubble, 0.1), Some(2));
    assert_eq!(bubble_picture(&mut app, bubble, 0.4), Some(11));
    assert_eq!(bubble_picture(&mut app, bubble, 3.7), Some(11));
    assert!(bubble_picture(&mut app, bubble, 0.3).is_some_and(|f| f > 11));
    assert_eq!(bubble_picture(&mut app, bubble, 0.3), None);
}

#[test]
fn the_bubble_comes_back_to_an_idle_hero() {
    let (mut app, bubble) = bubble_app();
    app.world_mut().resource_mut::<PlayerInput>().fire_held = true;
    assert_eq!(bubble_picture(&mut app, bubble, 8.0), None);
    app.insert_resource(PlayerInput::default());
    assert_eq!(bubble_picture(&mut app, bubble, 9.8), None);
    assert!(bubble_picture(&mut app, bubble, 0.4).is_some());
    // As long as nobody touches the keys, it comes again and again.
    assert!(bubble_picture(&mut app, bubble, 9.0).is_some());
}

#[test]
fn the_bubble_leaves_a_dead_hero() {
    let (mut app, bubble) = bubble_app();
    assert_eq!(bubble_picture(&mut app, bubble, 1.0), Some(11));
    let kill = |app: &mut App, dead| {
        let world = app.world_mut();
        let mut lives = world.query::<&mut PlayerLife>();
        lives.single_mut(world).unwrap().dead = dead;
    };
    kill(&mut app, true);
    assert_eq!(bubble_picture(&mut app, bubble, 0.3), None);
    assert_eq!(bubble_picture(&mut app, bubble, 12.0), None);
    // The next one has his own.
    kill(&mut app, false);
    assert_eq!(bubble_picture(&mut app, bubble, 0.1), Some(2));
}

fn flat_test_app() -> App {
    let mut grid = TerrainGrid {
        width: 20,
        height: 9,
        cells: vec![vec![0; 20]; 9],
        back: vec![vec![0; 20]; 9],
        ..default()
    };
    for cell in &mut grid.cells[0][..] {
        *cell = 2;
    }
    app_with_grid(grid, Vec2::new(48.0, 8.0))
}

#[allow(dead_code)]
fn bro_app(id: usize) -> App {
    let mut app = flat_test_app();
    let def = *bro_defs::by_id(id).unwrap_or(&bro_defs::BROS[0]);
    let extra_len = crate::assets::extra_sheets(id).len();
    app.world_mut().resource_mut::<PlayerSprites>().extra = vec![Handle::default(); extra_len];
    let terrain_hp = TerrainHealth::from_grid(app.world().resource::<TerrainGrid>());
    app.insert_resource(ActiveBroDef(def));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(StrikeHits::default());
    app.insert_resource(TimeSlow::default());
    app.insert_resource(terrain_hp);
    app.insert_resource(crate::terrain::TerrainDirty::default());
    app.insert_resource(crate::terrain::OneWayPlatforms::default());
    app.insert_resource(crate::vfx::CameraShake::default());
    app.insert_resource(crate::vfx::DistortionWaves::default());
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<AcidExplosion>();
    app.add_message::<PipeBlast>();
    app.add_message::<GrenadeBlast>();
    app.add_message::<WreckBlast>();
    app.add_message::<NoisyExplosion>();
    app.add_message::<crate::doodads::BlindPulse>();
    app.add_message::<FreezePulse>();
    app.add_message::<PanicPulse>();
    app.add_message::<MissileHit>();
    app.add_message::<DoodadBlow>();
    app.add_message::<crate::hearing::Whisper>();
    app.add_message::<Sfx>();
    app.add_message::<Tread>();
    app.add_message::<VfxEvent>();

    let pe = app
        .world_mut()
        .query_filtered::<Entity, With<Player>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(pe)
        .insert((PlayerLife::default(), PlayerMelee::default()));
    app.world_mut().get_mut::<Player>(pe).unwrap().special_ammo = starting_ammo(&def);
    app.world_mut().spawn((
        GunVisual,
        Sprite::default(),
        Transform::from_xyz(48.0, 8.0 + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
        Visibility::Inherited,
    ));

    app.add_systems(Update, update_special_retriggers.before(update_player));
    app.add_systems(
        Update,
        (
            (
                update_special_buffs,
                update_brobocop_targeting,
                update_brochete_machetes,
                crate::doodads::resolve_doodad_hits,
            )
                .chain(),
            (
                update_bullets,
                update_grenades,
                update_rc_cars,
                update_teleport_fx,
                update_delay_explosions,
                update_hologram_decoys,
                update_boondock_companions,
            )
                .chain(),
            (
                update_ground_waves,
                update_broveheart_sword,
                update_electric_zaps,
                update_flame_walls,
                update_desperabro_band,
                update_revived_allies,
                update_brodator_targeting,
                update_tankbro_tank,
            )
                .chain(),
            (
                update_barrel_explosions,
                crate::doodads::apply_blind_pulses,
                crate::doodads::apply_freeze_pulse,
                crate::doodads::apply_panic_pulses,
                crate::doodads::apply_explosions,
            )
                .chain(),
        )
            .chain()
            .after(update_player),
    );
    app
}

#[allow(dead_code)]
fn run_for(app: &mut App, seconds: f32, input: PlayerInput) {
    let steps = if seconds <= 0.0 {
        0
    } else {
        (seconds * 60.0).round().max(1.0) as usize
    };
    let mut held = input;
    held.jump_just_pressed = false;
    held.jump_button_just_pressed = false;
    held.fire_just_pressed = false;
    held.respawn_just_pressed = false;
    held.cycle_bro_just_pressed = false;
    held.special_just_pressed = false;
    held.melee_just_pressed = false;
    for i in 0..steps {
        step_app(app, if i == 0 { input } else { held });
    }
}

#[allow(dead_code)]
fn spawn_mook(app: &mut App, feet: Vec2, hp: i32) -> Entity {
    let gun = app
        .world_mut()
        .spawn((
            crate::doodads::MookGun,
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
            Visibility::Inherited,
        ))
        .id();
    app.world_mut()
        .spawn((
            crate::doodads::Mook {
                vel: Vec2::ZERO,
                facing: -1.0,
                grounded: true,
                frame: 0,
                frame_counter: 0.0,
                gun_frame: 0,
                fire_timer: 1.0,
                fire_anim: 0.0,
                alive: true,
                gun,
                stun: 0.0,
            },
            crate::doodads::MookExtra {
                kind: crate::doodads::MookKind::Regular,
                hp,
                ..Default::default()
            },
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
            Visibility::Inherited,
        ))
        .id()
}

/// He has just noticed the hero.
fn alert_soldier(app: &mut App, soldier: Entity) {
    use crate::doodads::{Foe, MookExtra, Nature};
    let hero = player_state(app).0;
    let tf = app.world().get::<Transform>(soldier).unwrap();
    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    let mut ex = app.world_mut().get_mut::<MookExtra>(soldier).unwrap();
    let nature = Nature::of(ex.kind, false).unwrap();
    ex.mind.alert(&nature, feet, hero, Foe::Hero(hero), 0.0);
}

/// He knows where the hero is and does not lose time on a greeting.
fn rouse(app: &mut App, enemy: Entity) {
    let hero = player_state(app).0;
    let x = app.world().get::<Transform>(enemy).unwrap().translation.x;
    let mut ex = app.world_mut().get_mut::<crate::doodads::MookExtra>(enemy);
    let mind = &mut ex.as_mut().unwrap().mind;
    mind.leap_out(hero, crate::hearing::side_of(hero.x, x), 0.0);
}

#[allow(dead_code)]
fn bullets(app: &mut App) -> Vec<(Bullet, Vec2)> {
    let mut q = app
        .world_mut()
        .query_filtered::<(&Bullet, &Transform, &Sprite, Option<&Visibility>), Without<StrikeBox>>(
        );
    q.iter(app.world())
        .filter(|(_, _, sprite, vis)| {
            sprite.color.alpha() > 0.0 && vis.is_none_or(|v| *v != Visibility::Hidden)
        })
        .map(|(b, tf, _, _)| (b.clone(), tf.translation.truncate()))
        .collect()
}

#[allow(dead_code)]
fn player_ammo(app: &mut App) -> u8 {
    let mut q = app
        .world_mut()
        .query_filtered::<&Player, Without<GunVisual>>();
    q.single(app.world()).unwrap().special_ammo
}

#[allow(dead_code)]
fn buffs(app: &App) -> &ActiveSpecialBuffs {
    app.world().resource::<ActiveSpecialBuffs>()
}

/// A melee of 3 damage reaches 6 px around its point (`Map.DamageDoodads`), so that it
/// strikes the doodad with this middle and half of its size from there. The boxes of the
/// baton and of the gas grenade do nothing to it.
fn assert_melee_strikes(
    furnish: impl Fn() -> App,
    middle: Vec2,
    half: Vec2,
    is_struck: impl Fn(&mut App) -> bool,
) {
    for way in [Vec2::X, Vec2::NEG_Y] {
        for (gap, strikes) in [(5.5, true), (6.5, false)] {
            let mut app = furnish();
            let blow = DoodadBlow(middle + way * (half + gap));
            app.world_mut().write_message(blow);
            step_app(&mut app, PlayerInput::default());
            assert_eq!(is_struck(&mut app), strikes, "{way} {gap}");
        }
    }
    for tag in [TAZER, crate::doodads::GAS_GRENADE] {
        let mut app = furnish();
        let commands = &mut app.world_mut().commands();
        crate::player::bros::spawn_strike(commands, tag, middle, half, 9, 9, Vec2::ZERO);
        step_app(&mut app, PlayerInput::default());
        assert!(!is_struck(&mut app), "{tag}");
    }
}

fn player_full(app: &mut App) -> (Player, Vec2) {
    let mut q = app
        .world_mut()
        .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
    let (tf, p) = q.single(app.world()).unwrap();
    (
        p.clone(),
        tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
    )
}

#[test]
fn e2e_duck_run_uses_new_ducking_frames_and_rate() {
    let mut app = flat_test_app();
    for _ in 0..20 {
        step_app(&mut app, hold(false, false, false, false));
    }
    for _ in 0..20 {
        step_app(&mut app, hold(false, true, false, true));
    }
    let (p, _) = player_full(&mut app);
    assert!(p.ducking);
    assert_eq!(p.action, Action::DuckRun);
    assert!((p.frame_rate - 0.025).abs() < 1e-6, "rate={}", p.frame_rate);
    // max speed is the ordinary bro speed (GetSpeed), not halved.
    assert!(
        p.vel.x > 100.0 && p.vel.x <= RUN_SPEED + 0.01,
        "vx={}",
        p.vel.x
    );
}

#[test]
fn e2e_air_keeps_horizontal_momentum_and_frame_rate() {
    let mut app = flat_test_app();
    for _ in 0..20 {
        step_app(&mut app, hold(false, false, false, false));
    }
    for _ in 0..40 {
        step_app(&mut app, hold(false, false, false, true));
    }
    let (running, _) = player_full(&mut app);
    assert_eq!(running.action, Action::Run);
    let rate_before = running.frame_rate;
    let vx_before = running.vel.x;
    let mut jump = PlayerInput {
        move_x: 1.0,
        jump_just_pressed: true,
        jump_held: true,
        ..Default::default()
    };
    step_app(&mut app, jump);
    jump.jump_just_pressed = false;
    jump.move_x = 0.0;
    jump.jump_held = true;
    for _ in 0..12 {
        step_app(&mut app, jump);
    }
    let (air, _) = player_full(&mut app);
    assert_eq!(air.action, Action::Air);
    // RunAirFriction is empty in the original: horizontal speed persists.
    assert!(
        (air.vel.x - vx_before).abs() < 0.01,
        "vx={} before={vx_before}",
        air.vel.x
    );
    // AnimateActualJumpingFrames does not set frameRate: keep running rate.
    assert!((air.frame_rate - rate_before).abs() < 1e-6);
}

#[test]
fn e2e_special_throw_spends_ammo_and_spawns_grenade() {
    let mut app = flat_test_app();
    for _ in 0..20 {
        step_app(&mut app, hold(false, false, false, false));
    }
    step_app(
        &mut app,
        PlayerInput {
            special_just_pressed: true,
            ..Default::default()
        },
    );
    let (p, _) = player_full(&mut app);
    assert!(p.using_special);
    for _ in 0..30 {
        step_app(&mut app, hold(false, false, false, false));
    }
    let (p, _) = player_full(&mut app);
    assert!(!p.using_special);
    assert_eq!(p.special_ammo, 5);
    let mut q = app.world_mut().query::<&Grenade>();
    assert_eq!(q.iter(app.world()).count(), 1, "one grenade thrown");
}

#[test]
fn e2e_jump_peak_matches_original_ballistics() {
    // Original: yI = jumpForce (260), gravity 1100*t, no release cut.
    // Peak height = 260^2 / (2 * 1100) ~= 30.73 px.
    let peak_for = |hold_jump: bool| -> f32 {
        let mut grid = TerrainGrid {
            width: 9,
            height: 9,
            cells: vec![vec![0; 9]; 9],
            back: vec![vec![0; 9]; 9],
            ..default()
        };
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        let spawn = Vec2::new(72.0, 8.0);
        let mut app = app_with_grid(grid, spawn);
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        let (start, _, _) = player_state(&mut app);
        let mut max_y = start.y;
        let mut input = PlayerInput {
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        };
        step_app(&mut app, input);
        input.jump_just_pressed = false;
        input.jump_held = hold_jump;
        for _ in 0..80 {
            step_app(&mut app, input);
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
        }
        max_y - start.y
    };
    let tapped = peak_for(false);
    let held = peak_for(true);
    assert!(
        (tapped - 260.0_f32 * 260.0 / (2.0 * 1100.0)).abs() < 3.0,
        "tap jump must match 260/1100 short hop ~30.7 px (got {tapped})"
    );
    assert!(
        held > 52.0 && held < 65.0,
        "holding jump for jump_time=0.123s must match original ~58 px (~3.6-tile) peak (got {held})"
    );
    assert!(
        held > tapped + 20.0,
        "holding jump must jump substantially higher than tap (tapped={tapped}, held={held})"
    );
}

#[test]
fn e2e_ladder_top_hops_and_lands_on_ladder_without_falling_through() {
    let mut app = ladder_test_app();
    // Climb up past the top of the ladder (ledge top = 72.0): holding Up
    // pops the hero well above the ledge via `jumpTime = 0.07`!
    let mut max_y = 0.0_f32;
    for _ in 0..90 {
        step_app(&mut app, hold(true, false, false, false));
        let (pos, _, _) = player_state(&mut app);
        max_y = max_y.max(pos.y);
    }
    assert!(
        max_y > 95.0,
        "exiting ladder top while holding Up must pop high above ledge 72.0 (max_y={max_y})"
    );

    // Release all input: hero must fall back down and STAND ON TOP of the
    // ladder at y = 72.0 instead of falling down the shaft!
    for _ in 0..80 {
        step_app(&mut app, hold(false, false, false, false));
    }
    let (pos, grounded, on_ladder) = player_state(&mut app);
    assert!(
        grounded && !on_ladder,
        "must land grounded on ladder top (pos={pos:?}, grounded={grounded}, on_ladder={on_ladder})"
    );
    assert!(
        (pos.y - 72.0).abs() < 0.8,
        "must stay on ladder top y=72.0 without falling through (got {})",
        pos.y
    );

    // Pressing Down climbs back down the ladder cleanly!
    for _ in 0..6 {
        step_app(&mut app, hold(false, true, false, false));
    }
    let (down_pos, _, on_ladder_down) = player_state(&mut app);
    assert!(
        on_ladder_down && down_pos.y < 68.0,
        "pressing Down on ladder top must climb back down (pos={down_pos:?}, on_ladder={on_ladder_down})"
    );
}

#[test]
fn e2e_real_level1a_ladder_climb_and_top_step() {
    let path = crate::assets::local_assets_dir().join("levels/level1a.full");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return; // assets/local is a gitignored local cache
    };
    let level = crate::level::parse_level(&text).expect("level1a parses");
    let grid = TerrainGrid::from_level(&level);
    // Ladder at column 53 spans rows 10..=17 (world y 152..280); the
    // platform at row 17 has solid blocks on both sides (x=52 and x=54).
    let spawn = Vec2::new(53.0 * TILE, 152.0);
    let mut app = app_with_grid(grid, spawn);
    for _ in 0..100 {
        step_app(&mut app, hold(true, false, false, false));
    }
    let (near_top, _, _) = player_state(&mut app);
    assert!(
        near_top.y > 250.0,
        "climbed the real Level1a ladder to the top (feet={near_top:?})"
    );
    let mut landed = false;
    for _ in 0..180 {
        step_app(&mut app, hold(true, false, true, false));
        let (pos, grounded, on_ladder) = player_state(&mut app);
        if grounded && !on_ladder && (pos.y - 280.0).abs() < 0.5 && pos.x < 848.0 {
            landed = true;
            break;
        }
    }
    assert!(
        landed,
        "holding up+left at the top of real Level1a ladder steps onto the platform"
    );
}

#[test]
fn accel_left_and_right_are_symmetric_above_50() {
    let dt = 1.0 / 60.0;
    let r = accel_right(80.0, RUN_SPEED, dt);
    let l = accel_left(-80.0, RUN_SPEED, dt);
    assert!(
        (r + l).abs() < 1e-4,
        "left/right acceleration must be symmetric (r={r}, l={l})"
    );
}

#[test]
fn cycle_bro_advances_through_multiple_bros() {
    let mut app = App::new();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(PlayerInput {
        cycle_bro_just_pressed: true,
        ..Default::default()
    });
    app.add_systems(Update, cycle_bro);

    app.update();
    let b1 = app
        .world_mut()
        .resource_mut::<PendingBroSwitch>()
        .0
        .take()
        .unwrap();
    assert_eq!(b1.id, bro_defs::BROS[1].id);
    app.world_mut().resource_mut::<ActiveBroDef>().0 = b1;

    app.update();
    let b2 = app
        .world_mut()
        .resource_mut::<PendingBroSwitch>()
        .0
        .take()
        .unwrap();
    assert_eq!(b2.id, bro_defs::BROS[2].id);
    app.world_mut().resource_mut::<ActiveBroDef>().0 = b2;

    app.update();
    let b3 = app
        .world_mut()
        .resource_mut::<PendingBroSwitch>()
        .0
        .take()
        .unwrap();
    assert_eq!(b3.id, bro_defs::BROS[3].id);
}

#[test]
fn broheart_zero_fire_rate_does_not_hang() {
    let mut app = flat_test_app();
    app.insert_resource(ActiveBroDef(bro_defs::BROS[28]));
    app.insert_resource(ActiveSpecialBuffs::default());
    assert_eq!(bro_defs::BROS[28].name, "Broheart");
    assert_eq!(bro_defs::BROS[28].fire_rate, 0.0);
    // `BroveHeart.Awake` (`BroveHeart.cs:119`) sets `fireRate = 0`; `RunGun`
    // (`BroveHeart.cs:474-519`) winds up for 0.05 + 0.125 = 0.175 s before
    // frame 4 spawns a melee `StrikeBox` (no visible projectile).
    for i in 0..14 {
        step_app(
            &mut app,
            PlayerInput {
                fire_held: true,
                fire_just_pressed: i == 0,
                ..Default::default()
            },
        );
    }
    let strikes = app
        .world_mut()
        .query::<&StrikeBox>()
        .iter(app.world())
        .count();
    assert_eq!(
        strikes, 1,
        "fires one melee StrikeBox cleanly without hanging (BroveHeart.cs:119, 474-519)"
    );
    assert!(
        bullets(&mut app).is_empty(),
        "Broheart Claymore never spawns a visible bullet (BroveHeart.cs:191)"
    );
}

#[test]
fn grenade_wall_bounce_preserves_y_velocity_and_spins_continuously() {
    use std::time::Duration;
    let mut grid = TerrainGrid {
        width: 8,
        height: 8,
        cells: vec![vec![0; 8]; 8],
        back: vec![vec![0; 8]; 8],
        ..default()
    };
    for row in &mut grid.cells {
        row[5] = 1; // vertical wall at x = 80 (left edge 72)
    }
    let mut app = App::new();
    app.add_message::<Explosion>();
    app.insert_resource(grid);
    app.insert_resource(Time::<()>::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_grenades,
        )
            .chain(),
    );
    let g = app
        .world_mut()
        .spawn((
            Grenade {
                vel: Vec2::new(200.0, 150.0),
                life: 1.8,
                spin: 12.0,
                def: bro_defs::BROS[0].special,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(66.0, 64.0, 0.0),
        ))
        .id();
    app.update();
    let gren = app.world().get::<Grenade>(g).unwrap();
    assert!(gren.vel.x < 0.0, "bounced horizontally off wall");
    assert!(
        gren.vel.y > 100.0,
        "vertical velocity must not flip on pure wall hit (vy={})",
        gren.vel.y
    );
    // After 10 more frames at spin=12 rad/s (~2.2 rad total), rotation must
    // pass 1.5 rad (broken `Quat::from_rotation_z(spin*dt + q.z)` stalled < 1.1).
    for _ in 0..10 {
        app.update();
    }
    let rot = app.world().get::<Transform>(g).unwrap().rotation;
    let angle = rot.to_euler(EulerRot::ZYX).0.abs();
    assert!(
        angle > 1.5,
        "grenade keeps spinning cleanly (angle={angle})"
    );
}
