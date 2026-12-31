//! Unit and e2e tests for Versus **Deathmatch** (15 arenas) & **BroDown**.

use std::time::Duration;

use bevy::prelude::*;

use super::combat::{collapse_top_row, farthest_spawn_point};
use super::*;
use crate::assets::{bro_defs, local_assets_dir};
use crate::audio::Sfx;
use crate::coop::{CoopRoster, LocalInputSlots, PlayerSlot};
use crate::flow::MissionFail;
use crate::level::{LevelData, VERSUS_ARENAS, load_brodown_arena, load_versus_arena};
use crate::menu::{GameScreen, JoinLobbyState, update_join_screen};
use crate::player::{Bullet, Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{TerrainDirty, TerrainGrid};
use crate::vfx::VfxEvent;

#[test]
fn all_fifteen_deathmatch_and_brodown_arenas_load_with_four_spawn_points() {
    let root = local_assets_dir();
    if !root.join(VERSUS_ARENAS[0].file).exists() {
        return;
    }
    for (idx, arena) in VERSUS_ARENAS.iter().enumerate() {
        let lvl = load_versus_arena(&root, idx);
        let spawns = lvl.spawn_points();
        assert!(
            spawns.len() >= 4,
            "arena {} ({}) must have >=4 spawn points, got {}",
            idx,
            arena.display_name,
            spawns.len()
        );
    }
    let brodown = load_brodown_arena(&root);
    assert!(
        brodown.spawn_points().len() >= 4,
        "BroDown arena must have >=4 spawn points"
    );
}

#[test]
fn versus_pvp_bullet_kills_opponent_and_credits_killer_not_suicide() {
    let mut app = App::new();
    let mut vs = VersusState::default();
    vs.start_session(0);
    app.insert_resource(vs);
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, resolve_versus_pvp_hits);

    let p1_pos = Vec2::new(100.0, 40.0);
    let p2_pos = Vec2::new(140.0, 40.0);
    let p1 = app
        .world_mut()
        .spawn((
            PlayerSlot::P1,
            Player::standing(p1_pos),
            PlayerLife::default(),
            Transform::from_xyz(p1_pos.x, p1_pos.y + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    let p2 = app
        .world_mut()
        .spawn((
            PlayerSlot::P2,
            Player::standing(p2_pos),
            PlayerLife::default(),
            Transform::from_xyz(p2_pos.x, p2_pos.y + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    // Bullet owned by P1 overlapping P2's torso.
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(400.0, 0.0),
            life: 0.5,
            anim_time: 0.0,
            def: bro_defs::BROS[0].projectile,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        AttackOwner(0),
        Transform::from_xyz(p2_pos.x, p2_pos.y + 9.0, 0.0),
    ));

    app.update();

    assert!(
        !app.world().get::<PlayerLife>(p1).unwrap().dead,
        "shooter P1 must survive their own bullet"
    );
    assert!(
        app.world().get::<PlayerLife>(p2).unwrap().dead,
        "opponent P2 must die to P1's bullet in Deathmatch"
    );
    let vs = app.world().resource::<VersusState>();
    assert_eq!(vs.kills[0], 1);
    assert_eq!(vs.suicides[1], 0);
    assert_eq!(vs.net_score(0), 1);
}

#[test]
fn versus_collapse_top_row_crumbles_terrain_and_stops_at_min_row() {
    let mut lvl = LevelData {
        width: 10,
        height: 16,
        raw_terrain: vec![vec![0; 10]; 16],
        raw_back: vec![vec![0; 10]; 16],
        ..Default::default()
    };
    for row in lvl.raw_terrain.iter_mut().take(15) {
        row.fill(1); // Dirt
    }
    // Put a ladder in col 5 of row 14 — `Map.CollapseTop` preserves ladders!
    lvl.raw_terrain[14][5] = 17;
    let mut grid = TerrainGrid::from_level(&lvl);
    let mut highest = 14usize;
    let mut dirty = TerrainDirty(false);
    let mut sfx = None;
    let mut vfx = None;

    let cleared = collapse_top_row(&mut grid, &mut highest, &mut dirty, &mut sfx, &mut vfx);
    assert_eq!(highest, 13);
    assert!(cleared > 0);
    assert!(dirty.0);
    assert_eq!(grid.cells[14][0], 0, "solid dirt row must crumble");
    assert_eq!(grid.cells[14][5], 17, "ladders must be preserved");

    // Repeated collapses must stop at MIN_COLLAPSE_ROW (11).
    for _ in 0..10 {
        collapse_top_row(&mut grid, &mut highest, &mut dirty, &mut sfx, &mut vfx);
    }
    assert_eq!(highest, MIN_COLLAPSE_ROW);
}

#[test]
fn deathmatch_scoring_declares_winner_or_triggers_brodown_on_tie() {
    let mut vs = VersusState::default();
    vs.reset_round(VersusKind::Deathmatch, [true, true, false, false]);
    vs.kills = [3, 2, 0, 0];
    vs.suicides = [0, 1, 0, 0];
    assert_eq!(vs.evaluate_deathmatch_outcome(), RoundOutcome::Winner(0));

    // Equal net score (2 - 0 == 3 - 1) -> Tie -> BroDown!
    vs.kills = [2, 3, 0, 0];
    vs.suicides = [0, 1, 0, 0];
    assert_eq!(
        vs.evaluate_deathmatch_outcome(),
        RoundOutcome::Tie(vec![0, 1])
    );
}

#[test]
fn farthest_spawn_point_avoids_living_opponents() {
    let spawns = vec![
        Vec2::new(100.0, 100.0),
        Vec2::new(400.0, 100.0),
        Vec2::new(250.0, 300.0),
    ];
    let opp = vec![Vec2::new(110.0, 105.0)];
    let best = farthest_spawn_point(&spawns, &opp);
    assert_eq!(best, Vec2::new(400.0, 100.0));
}

#[test]
fn versus_join_screen_requires_two_players_and_routes_to_hero_select() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::Join);
    app.insert_resource(JoinLobbyState::default());
    app.insert_resource(LocalInputSlots::single_player());
    app.insert_resource(CoopRoster::single_player(1));
    let mut vs = VersusState::default();
    vs.start_session(0);
    app.insert_resource(vs);
    app.add_message::<Sfx>();
    app.add_systems(Update, update_join_screen);

    let tick = |app: &mut App, key: Option<KeyCode>, ms: u64| {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(ms));
        if let Some(k) = key {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(k);
        }
        app.update();
        if let Some(k) = key {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .release(k);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .clear_just_pressed(k);
        }
    };

    // Only P1 joins -> Versus countdown MUST NOT advance below reset delay.
    tick(&mut app, Some(KeyCode::KeyZ), 16);
    for _ in 0..5 {
        tick(&mut app, None, 50);
    }
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Join);
    assert_eq!(
        app.world().resource::<JoinLobbyState>().delay,
        crate::menu::join::JOIN_RESET_DELAY
    );

    // P2 joins -> countdown runs and routes to GameScreen::HeroSelect!
    tick(&mut app, Some(KeyCode::KeyT), 16);
    for _ in 0..14 {
        if *app.world().resource::<GameScreen>() == GameScreen::HeroSelect {
            break;
        }
        tick(&mut app, Some(KeyCode::KeyZ), 50);
    }
    assert_eq!(
        *app.world().resource::<GameScreen>(),
        GameScreen::HeroSelect
    );
}

#[test]
fn hero_select_locks_both_players_and_starts_deathmatch_round() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::HeroSelect);
    app.insert_resource(HeroSelectState::default());
    app.insert_resource(Assets::<Image>::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(CoopRoster::with_players(2, 1));
    let mut vs = VersusState::default();
    vs.start_session(0);
    app.insert_resource(vs);
    app.add_message::<Sfx>();
    app.add_systems(Update, update_hero_select);

    // Frame 1 spawns & rolls pool (`ignore_first_frame` clears).
    app.update();
    // P1 locks with Z, P2 moves right (D) then locks with T.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyZ);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyD);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear_just_pressed(KeyCode::KeyZ);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear_just_pressed(KeyCode::KeyD);
    assert_eq!(
        *app.world().resource::<GameScreen>(),
        GameScreen::HeroSelect
    );

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyT);
    app.update();

    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
    assert!(app.world().resource::<MissionFail>().restart);
    assert_eq!(
        app.world().resource::<CoopRoster>().lives(0),
        DEATHMATCH_LIVES
    );
    assert_eq!(
        app.world().resource::<CoopRoster>().lives(1),
        DEATHMATCH_LIVES
    );
}

#[test]
fn all_five_race_courses_load_cleanly() {
    let root = crate::assets::local_assets_dir();
    assert_eq!(crate::level::RACE_COURSES.len(), 5);
    for (idx, course) in crate::level::RACE_COURSES.iter().enumerate() {
        let lvl = crate::level::load_race_course(&root, idx);
        assert!(
            lvl.width >= 100 && lvl.height >= 40,
            "Race course {} ({}) too small: {}x{}",
            course.id,
            course.display_name,
            lvl.width,
            lvl.height
        );
    }
}

#[test]
fn race_mode_disables_pvp_friendly_fire_and_crushes_trailing_player() {
    use crate::extraction::ExtractionState;
    use crate::parallax::ParallaxCamera;
    use crate::player::{Bullet, Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(CoopRoster::with_players(2, RACE_LIVES));
    let mut vs = VersusState::default();
    vs.start_race_session(0);
    vs.reset_round(VersusKind::Race, [true, true, false, false]);
    app.insert_resource(vs);
    app.add_message::<Explosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(
        Update,
        (
            tag_attack_owners,
            resolve_versus_pvp_hits,
            update_versus_round,
        )
            .chain(),
    );

    // Camera centered at x = 600 -> left kill edge at 600 - 227 - 4 = 369.
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(600.0, 170.0, 0.0)));
    let p1 = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(620.0, 144.0)),
            PlayerSlot::P1,
            PlayerLife::default(),
            Transform::from_xyz(620.0, 144.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    let p2 = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(580.0, 144.0)),
            PlayerSlot::P2,
            PlayerLife::default(),
            Transform::from_xyz(580.0, 144.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    // P1 bullet directly overlapping P2 must NOT harm P2 in Race (`DoesPlayerNumDamage`).
    app.world_mut().spawn((
        Bullet {
            vel: Vec2::new(-300.0, 0.0),
            life: 1.0,
            anim_time: 0.0,
            def: bro_defs::BROS[0].projectile,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        AttackOwner(0),
        Transform::from_xyz(580.0, 153.5, 0.0),
    ));

    app.update();
    assert!(
        !app.world().get::<PlayerLife>(p2).unwrap().dead,
        "Race must disable friendly-fire PvP"
    );
    assert!(!app.world().resource::<VersusState>().round_over);

    // Now P2 falls off the left edge of the camera -> RaceModeController crushes P2 & P1 wins!
    app.world_mut()
        .get_mut::<Transform>(p2)
        .unwrap()
        .translation
        .x = 300.0;
    app.update();

    assert!(app.world().get::<PlayerLife>(p2).unwrap().dead);
    assert!(!app.world().get::<PlayerLife>(p1).unwrap().dead);
    let vs = app.world().resource::<VersusState>();
    assert!(vs.round_over);
    assert_eq!(vs.winner, Some(0));
    assert!(!vs.is_draw);
    assert_eq!(vs.round_wins[0], 1);
}

#[test]
fn race_helicopter_finish_awards_solo_winner_and_triggers_brodown_on_tie() {
    use crate::extraction::ExtractionState;
    use crate::parallax::ParallaxCamera;
    use crate::player::{Player, PlayerLife, SPRITE_OFFSET_Y};

    let make_app = |boarded: [bool; MAX_LOCAL_PLAYERS]| {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(MissionFail::default());
        let mut ext = ExtractionState::default();
        ext.boarded_slots = boarded;
        ext.fly_away(Vec2::new(2000.0, 160.0));
        app.insert_resource(ext);
        app.insert_resource(CoopRoster::with_players(2, RACE_LIVES));
        let mut vs = VersusState::default();
        vs.start_race_session(1);
        vs.reset_round(VersusKind::Race, [true, true, false, false]);
        app.insert_resource(vs);
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_systems(Update, update_versus_round);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(2000.0, 170.0, 0.0)));
        app.world_mut().spawn((
            Player::standing(Vec2::new(2000.0, 160.0)),
            PlayerSlot::P1,
            PlayerLife::default(),
            Transform::from_xyz(2000.0, 160.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.world_mut().spawn((
            Player::standing(Vec2::new(2000.0, 160.0)),
            PlayerSlot::P2,
            PlayerLife::default(),
            Transform::from_xyz(2000.0, 160.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.update();
        app
    };

    // Case 1: Only P2 boarded the extraction helicopter -> P2 wins the Race.
    let solo = make_app([false, true, false, false]);
    let vs = solo.world().resource::<VersusState>();
    assert!(vs.round_over);
    assert_eq!(vs.winner, Some(1));
    assert!(!vs.is_draw);
    assert_eq!(vs.round_wins[1], 1);

    // Case 2: Both P1 and P2 boarded together -> tied BroDown, returning to Race afterward.
    let tied = make_app([true, true, false, false]);
    let vs = tied.world().resource::<VersusState>();
    assert!(vs.round_over);
    assert_eq!(vs.winner, None);
    assert!(vs.is_draw);
    assert_eq!(vs.brodown_tied, [true, true, false, false]);
    assert_eq!(vs.pre_brodown_kind, VersusKind::Race);
}

#[test]
fn hero_select_preserves_race_mode_and_sets_one_life() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::HeroSelect);
    app.insert_resource(HeroSelectState::default());
    app.insert_resource(Assets::<Image>::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(CoopRoster::with_players(2, 5));
    let mut vs = VersusState::default();
    vs.start_race_session(0);
    app.insert_resource(vs);
    app.add_message::<Sfx>();
    app.add_systems(Update, update_hero_select);

    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyZ);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyT);
    app.update();

    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
    assert_eq!(app.world().resource::<VersusState>().kind, VersusKind::Race);
    assert_eq!(app.world().resource::<CoopRoster>().lives(0), RACE_LIVES);
    assert_eq!(app.world().resource::<CoopRoster>().lives(1), RACE_LIVES);
}
