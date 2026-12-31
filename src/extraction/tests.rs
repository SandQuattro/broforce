use bevy::prelude::*;

use crate::flow::MissionFail;
use crate::input::PlayerInput;
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::BroUnlocks;
use crate::save::CampaignProgress;
use crate::triggers::LevelCue;
use crate::world_map::progress::Journey;

use super::overlay::{VictoryBoard, VictoryKillIcon, patriotic_cycle_color};
use super::*;

use std::time::Duration;

#[test]
fn a_flight_ends_with_the_victory_screen_and_the_next_mission() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(crate::menu::MissionStats {
        elapsed: 42.5,
        kills: 6,
        satan_killed: true,
        rescues: 1,
    });
    app.insert_resource(BroUnlocks::default());
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(crate::level::CampaignState::default());
    app.init_resource::<ExtractionSprites>();
    app.world_mut()
        .resource_mut::<ExtractionState>()
        .fly_away(Vec2::ZERO);
    app.world_mut()
        .spawn((ParallaxCamera, Transform::default()));
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            update_extraction,
            animate_victory_overlay,
        )
            .chain(),
    );

    for _ in 0..180 {
        app.update();
    }
    assert!(
        app.world().resource::<ExtractionState>().overlay_spawned,
        "AREA LIBERATED overlay spawned"
    );
    assert!(
        app.world().resource::<CampaignProgress>().is_completed(0),
        "mission marked liberated in CampaignProgress"
    );
    // Verify victory screen animated the sliding board & kill icons & timer.
    let board_x = app
        .world_mut()
        .query_filtered::<&Transform, With<VictoryBoard>>()
        .single(app.world())
        .unwrap()
        .translation
        .x;
    assert!(
        board_x.abs() < 5.0,
        "victory board slid into place: {board_x}"
    );
    let kill_count = app
        .world_mut()
        .query::<&VictoryKillIcon>()
        .iter(app.world())
        .count();
    assert_eq!(kill_count, 6, "spawned 6 Mook/Satan kill icons");

    // Pressing Fire after skip delay advances to next mission.
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = true;
    app.update();
    assert!(
        app.world().resource::<MissionFail>().restart,
        "pressing Fire advances to next mission"
    );
    assert_eq!(
        app.world().resource::<crate::level::CampaignState>().index,
        1,
        "campaign advanced to Mission 2"
    );
}

/// `GoToLevelSilent`: `Fader.FadeSolid(2f)` takes half a second.
#[test]
fn the_level_event_goes_to_the_next_level_without_a_victory() {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f32(0.1));
    app.insert_resource(time);
    app.insert_resource(MissionFail::default());
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(crate::level::CampaignState { index: 3 });
    app.insert_resource(crate::menu::MenuState::default());
    app.insert_resource(Flight::default());
    app.insert_resource(Journey::default());
    app.add_message::<LevelCue>();
    app.add_systems(Update, leave_level);
    app.world_mut().spawn(ParallaxCamera);
    let dark = |app: &mut App, frames: usize| {
        for _ in 0..frames {
            app.update();
        }
        let world = app.world_mut();
        let mut fades = world.query_filtered::<&Sprite, With<LevelFade>>();
        fades.iter(world).next().map(|fade| fade.color.alpha())
    };
    assert_eq!(dark(&mut app, 2), None);
    let cue = LevelCue { kind: 6, arg: 0 };
    app.world_mut().write_message(cue);
    let half = dark(&mut app, 4).unwrap();
    assert!((half - 0.6).abs() < 0.01, "{half}");
    assert!(!app.world().resource::<MissionFail>().restart);

    dark(&mut app, 2);
    let world = app.world();
    assert!(world.resource::<MissionFail>().restart);
    assert!(world.resource::<CampaignProgress>().is_completed(3));
    assert_eq!(world.resource::<crate::level::CampaignState>().index, 4);
    let menu = world.resource::<crate::menu::MenuState>();
    assert!(menu.keep_bro_on_restart && menu.selected_mission == 4);
    assert!(
        world.resource::<Flight>().is_due,
        "from Vietnam to Cambodia"
    );

    // The next level is in Cambodia too.
    let world = app.world_mut();
    let mut fades = world.query_filtered::<Entity, With<LevelFade>>();
    let fade = fades.single(world).unwrap();
    world.despawn(fade);
    world.write_message(cue);
    dark(&mut app, 6);
    let world = app.world();
    assert_eq!(world.resource::<crate::level::CampaignState>().index, 5);
    assert!(!world.resource::<Flight>().is_due);
}

/// The end of a mission that began on the map, after the missions `done`.
fn end_of_a_journey_mission(index: usize, done: &[usize]) -> App {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.1));
    app.insert_resource(time);
    app.insert_resource(MissionFail {
        active: true,
        ..default()
    });
    app.insert_resource(CampaignProgress {
        completed_missions: done.to_vec(),
        ..default()
    });
    app.insert_resource(crate::level::CampaignState { index });
    app.insert_resource(crate::menu::MenuState::default());
    app.insert_resource(Flight::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(Journey {
        is_on: true,
        ..default()
    });
    app.add_message::<LevelCue>();
    app.add_systems(Update, leave_level);
    app.world_mut().spawn(ParallaxCamera);
    app.world_mut().write_message(LevelCue { kind: 6, arg: 0 });
    // The fader appears, and it is black after half a second.
    for _ in 0..6 {
        app.update();
    }
    app
}

#[test]
fn a_territory_leads_from_mission_to_mission() {
    // The second mission was won before.
    let app = end_of_a_journey_mission(0, &[1]);
    let world = app.world();
    assert_eq!(world.resource::<crate::level::CampaignState>().index, 2);
    assert!(world.resource::<MissionFail>().restart);
    assert!(!world.resource::<Flight>().is_due);
    assert_eq!(*world.resource::<GameScreen>(), GameScreen::Playing);
    assert_eq!(world.resource::<Journey>().freed, None);
    let menu = world.resource::<crate::menu::MenuState>();
    assert!(menu.keep_bro_on_restart && menu.selected_mission == 2);
}

#[test]
fn a_liberated_territory_leads_back_to_the_map() {
    let app = end_of_a_journey_mission(1, &[0, 2, 3]);
    let world = app.world();
    assert_eq!(*world.resource::<GameScreen>(), GameScreen::Map);
    let freed = Some(crate::level::Territory::Vietnam);
    assert_eq!(world.resource::<Journey>().freed, freed);
    assert!(!world.resource::<MissionFail>().restart);
    assert!(
        world
            .resource::<crate::menu::MenuState>()
            .keep_bro_on_restart
    );
}

#[test]
fn fade_to_black_from_black_and_silent_success_match_original_fader() {
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.1));
    app.insert_resource(time);
    app.insert_resource(MissionFail::default());
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(crate::level::CampaignState { index: 0 });
    app.insert_resource(crate::menu::MenuState::default());
    app.insert_resource(Flight::default());
    app.insert_resource(Journey::default());
    app.add_message::<LevelCue>();
    app.add_systems(Update, leave_level);
    app.world_mut().spawn(ParallaxCamera);

    let alpha = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query_filtered::<&Sprite, With<LevelFade>>();
        q.iter(world).next().map(|s| s.color.alpha())
    };

    // FadeToBlack(500ms): fades 0 -> 1 over 0.5s and holds black without leaving.
    app.world_mut()
        .write_message(LevelCue { kind: 27, arg: 500 });
    app.update();
    assert_eq!(alpha(&mut app), Some(0.0));
    for _ in 0..3 {
        app.update();
    }
    assert!((alpha(&mut app).unwrap() - 0.6).abs() < 0.01);
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(alpha(&mut app), Some(1.0));
    assert!(!app.world().resource::<MissionFail>().restart);

    // FadeFromBlack(200ms): fades 1 -> 0 over 0.2s and despawns overlay.
    app.world_mut()
        .write_message(LevelCue { kind: 26, arg: 200 });
    app.update();
    assert!((alpha(&mut app).unwrap() - 0.5).abs() < 0.01);
    app.update();
    assert_eq!(alpha(&mut app), None);

    // LevelEndSuccessSilent(instant=1): completes & advances immediately.
    app.world_mut().write_message(LevelCue { kind: 7, arg: 1 });
    app.update();
    assert!(app.world().resource::<MissionFail>().restart);
    assert!(app.world().resource::<CampaignProgress>().is_completed(0));
}

#[test]
fn patriotic_color_cycle_hits_red_white_and_blue() {
    let r = patriotic_cycle_color(0.0).to_srgba();
    let w = patriotic_cycle_color(0.5).to_srgba();
    let b = patriotic_cycle_color(1.0).to_srgba();
    assert!(r.red > 0.9 && r.blue < 0.2);
    assert!(w.red > 0.95 && w.green > 0.95 && w.blue > 0.95);
    assert!(b.blue > 0.9 && b.red < 0.25);
}

#[test]
fn coop_victory_screen_waits_for_all_joined_players_to_ready_up() {
    use crate::coop::{CoopInputs, CoopRoster};
    use crate::input::PlayerInput;

    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.016));
    app.insert_resource(time);
    app.insert_resource(MissionFail::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(CoopInputs::<PlayerInput>::default());
    app.insert_resource(CoopRoster::with_players(2, 1));
    app.insert_resource(ExtractionState {
        phase: ExtractionPhase::Won,
        timer: VICTORY_SKIP_DELAY + 0.5,
        overlay_spawned: true,
        ..default()
    });
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(crate::level::CampaignState { index: 0 });
    app.insert_resource(crate::menu::MenuState::default());
    app.insert_resource(Flight::default());
    app.insert_resource(Journey::default());
    app.add_message::<crate::audio::Sfx>();
    app.add_systems(Update, update_extraction);

    // P1 presses Fire -> raises P1 flag, does NOT skip while P2 is not ready.
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = true;
    app.update();
    assert!(app.world().resource::<ExtractionState>().ready_players[0]);
    assert!(!app.world().resource::<ExtractionState>().ready_players[1]);
    assert!(!app.world().resource::<MissionFail>().restart);

    // P2 presses Fire -> raises P2 flag -> all joined players ready -> advances!
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = false;
    app.world_mut()
        .resource_mut::<CoopInputs<PlayerInput>>()
        .get_mut(1)
        .fire_just_pressed = true;
    app.update();
    assert!(app.world().resource::<ExtractionState>().ready_players[1]);
    assert!(app.world().resource::<MissionFail>().restart);
}

#[test]
fn all_eleven_boss_rush_stages_load_cleanly() {
    let root = crate::assets::local_assets_dir();
    assert_eq!(crate::level::BOSS_RUSH_MISSIONS.len(), 11);
    for (idx, stage) in crate::level::BOSS_RUSH_MISSIONS.iter().enumerate() {
        let lvl = crate::level::load_boss_rush_level(&root, idx);
        assert!(
            lvl.width >= 100 && lvl.height >= 24,
            "Boss Rush stage {} ({}) invalid size: {}x{}",
            stage.id,
            stage.display_name,
            lvl.width,
            lvl.height
        );
    }
}

#[test]
fn boss_rush_advances_linearly_without_world_map_and_rolls_credits_after_stage_11() {
    use crate::credits::Credits;
    use crate::level::{BOSS_RUSH_MISSIONS, CampaignKind, CampaignState};

    let make_app = |start_idx: usize| {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.016));
        app.insert_resource(time);
        app.insert_resource(MissionFail::default());
        app.insert_resource(PlayerInput {
            fire_just_pressed: true,
            ..default()
        });
        app.insert_resource(ExtractionState {
            phase: ExtractionPhase::Won,
            timer: VICTORY_SKIP_DELAY + 0.5,
            overlay_spawned: false,
            ..default()
        });
        app.insert_resource(CampaignProgress::default());
        app.insert_resource(CampaignState { index: start_idx });
        app.insert_resource(CampaignKind::BossRush);
        app.insert_resource(crate::menu::MenuState::default());
        app.insert_resource(crate::menu::GameScreen::Playing);
        app.insert_resource(Flight::default());
        app.insert_resource(Credits::default());
        app.insert_resource(Journey::default());
        app.add_message::<crate::audio::Sfx>();
        app.add_systems(Update, update_extraction);
        app.update();
        app
    };

    // Stage 0 -> advances linearly to stage 1, no flight, no World Map progress mutation.
    let app0 = make_app(0);
    assert_eq!(app0.world().resource::<CampaignState>().index, 1);
    assert_eq!(
        *app0.world().resource::<CampaignKind>(),
        CampaignKind::BossRush
    );
    assert!(app0.world().resource::<MissionFail>().restart);
    assert!(!app0.world().resource::<Flight>().is_due);
    assert!(
        app0.world()
            .resource::<CampaignProgress>()
            .completed_missions
            .is_empty(),
        "Boss Rush must not mutate World Map campaign progress"
    );

    // Final stage (10) -> triggers Credits and resets playlist to WorldMap!
    let last = BOSS_RUSH_MISSIONS.len() - 1;
    let app_last = make_app(last);
    assert!(app_last.world().resource::<Credits>().is_due);
    assert_eq!(
        *app_last.world().resource::<CampaignKind>(),
        CampaignKind::WorldMap
    );
    assert_eq!(app_last.world().resource::<CampaignState>().index, 0);
}

#[test]
fn join_screen_routes_boss_rush_straight_to_playing_without_world_map() {
    use crate::level::CampaignKind;
    use crate::menu::{GameScreen, JoinLobbyState, update_join_screen};

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::Join);
    app.insert_resource(JoinLobbyState::default());
    app.insert_resource(CampaignKind::BossRush);
    app.insert_resource(MissionFail::default());
    app.insert_resource(crate::coop::LocalInputSlots::default());
    app.insert_resource(crate::coop::CoopRoster::default());
    app.add_message::<crate::audio::Sfx>();
    app.add_systems(Update, update_join_screen);

    let tick = |app: &mut App, press: Option<KeyCode>, ms: u64| {
        if let Some(k) = press {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(k);
        }
        app.world_mut()
            .resource_mut::<Time<()>>()
            .advance_by(Duration::from_millis(ms));
        app.update();
        if press.is_some() {
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .reset_all();
        }
    };

    // P1 joins and speeds up countdown -> launches straight into Playing with restart=true!
    tick(&mut app, Some(KeyCode::KeyZ), 16);
    for _ in 0..14 {
        if *app.world().resource::<GameScreen>() == GameScreen::Playing {
            break;
        }
        tick(&mut app, Some(KeyCode::KeyZ), 50);
    }
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
    assert!(app.world().resource::<MissionFail>().restart);
}

#[test]
fn all_sixty_four_arcade_levels_load_cleanly() {
    let root = crate::assets::local_assets_dir();
    assert_eq!(crate::level::ARCADE_LEVEL_COUNT, 64);
    for idx in 0..crate::level::ARCADE_LEVEL_COUNT {
        let lvl = crate::level::load_arcade_level(&root, idx);
        assert!(
            lvl.width >= 40 && lvl.height >= 24,
            "Arcade stage {idx} invalid size: {}x{}",
            lvl.width,
            lvl.height
        );
    }
}

#[test]
fn arcade_persists_progress_triggers_biome_flights_and_rolls_credits_after_mega_satan() {
    use crate::credits::Credits;
    use crate::level::{ARCADE_LEVEL_COUNT, CampaignKind, CampaignState, Territory};

    let step = |start_idx: usize| {
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(Duration::from_secs_f32(0.016));
        app.insert_resource(time);
        app.insert_resource(MissionFail::default());
        app.insert_resource(PlayerInput {
            fire_just_pressed: true,
            ..default()
        });
        app.insert_resource(ExtractionState {
            phase: ExtractionPhase::Won,
            timer: VICTORY_SKIP_DELAY + 0.5,
            overlay_spawned: false,
            ..default()
        });
        app.insert_resource(CampaignProgress::default());
        app.insert_resource(CampaignState { index: start_idx });
        app.insert_resource(CampaignKind::Arcade);
        app.insert_resource(crate::menu::MenuState::default());
        app.insert_resource(crate::menu::GameScreen::Playing);
        app.insert_resource(Flight::default());
        app.insert_resource(Credits::default());
        app.insert_resource(Journey::default());
        app.add_message::<crate::audio::Sfx>();
        app.add_systems(Update, update_extraction);
        app.update();
        app
    };

    // Normal intra-chapter advance (0 -> 1): restarts directly, saves arcade_level = 1, no flight.
    let app0 = step(0);
    assert_eq!(app0.world().resource::<CampaignState>().index, 1);
    assert_eq!(app0.world().resource::<CampaignProgress>().arcade_level, 1);
    assert!(app0.world().resource::<MissionFail>().restart);
    assert!(!app0.world().resource::<Flight>().is_due);
    assert!(
        app0.world()
            .resource::<CampaignProgress>()
            .completed_missions
            .is_empty()
    );

    // Biome transition (10 -> 11, Jungle -> City): triggers authentic MissionScreenCity flight!
    let app10 = step(10);
    assert_eq!(app10.world().resource::<CampaignState>().index, 11);
    assert_eq!(
        app10.world().resource::<CampaignProgress>().arcade_level,
        11
    );
    assert!(app10.world().resource::<Flight>().is_due);
    assert_eq!(
        app10
            .world()
            .resource::<CampaignState>()
            .territory_for(CampaignKind::Arcade),
        Territory::HongKong
    );

    // Final stage (63, Mega Satan): rolls Credits and resets arcade_level to 0!
    let app63 = step(ARCADE_LEVEL_COUNT - 1);
    assert!(app63.world().resource::<Credits>().is_due);
    assert_eq!(app63.world().resource::<CampaignProgress>().arcade_level, 0);
    assert_eq!(
        *app63.world().resource::<CampaignKind>(),
        CampaignKind::WorldMap
    );

    // Verify SaveData JSON round-trips `arcade_level`.
    let save = crate::save::SaveData {
        arcade_level: 17,
        ..Default::default()
    };
    let parsed = crate::save::SaveData::from_json_value(&save.to_json_value()).unwrap();
    assert_eq!(parsed.arcade_level, 17);
}
