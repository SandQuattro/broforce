use bevy::app::AppExit;

use super::*;
use crate::assets::bro_defs;
use crate::audio::Sfx;
use crate::cutscene::SeenIntros;
use crate::flight::Flight;
use crate::level::Territory;
use crate::parallax::ParallaxCamera;
use crate::player::{ActiveBroDef, BroUnlocks, PendingBroSwitch};
use crate::save::{CampaignProgress, GameSettings};
use crate::world_map::progress::Journey;

#[test]
fn mission_stats_formats_time_kills_and_rescues() {
    let s = MissionStats {
        elapsed: 74.5,
        kills: 11,
        satan_killed: false,
        rescues: 2,
    };
    assert_eq!(
        s.format_summary(),
        "TIME 01:14.5   |   KILLS 11   |   BROS RESCUED 2"
    );
}

#[test]
fn main_menu_wraps_six_items_quits_and_esc_toggles_pause() {
    let mut app = App::new();
    app.add_message::<AppExit>();
    app.add_message::<Sfx>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::MainMenu);
    app.insert_resource(MenuState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(GameSettings::default());
    app.add_systems(Update, update_menu_and_pause);

    // Down 12 times wraps around cleanly back to row 0 (PLAY CAMPAIGN).
    for expected in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0] {
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(app.world().resource::<MenuState>().selected, expected);
    }

    // Up from 0 wraps to row 11 (QUIT), and Enter exits.
    press(&mut app, KeyCode::ArrowUp);
    assert_eq!(app.world().resource::<MenuState>().selected, 11);
    press(&mut app, KeyCode::Enter);
    assert!(app.should_exit().is_some());

    // During Playing, Esc toggles Paused <-> Playing.
    *app.world_mut().resource_mut::<GameScreen>() = GameScreen::Playing;
    press(&mut app, KeyCode::Escape);
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);
    press(&mut app, KeyCode::Escape);
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Playing);
}

#[test]
fn main_menu_spawns_six_evenly_spaced_items_without_mission_or_bro() {
    let mut app = App::new();
    app.add_message::<AppExit>();
    app.add_message::<Sfx>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::MainMenu);
    app.insert_resource(MenuState::default());
    app.insert_resource(GameSettings::default());
    let mut images = Assets::<Image>::default();
    let white = images.add(rgba_to_image(1, 1, vec![255, 255, 255, 255], false));
    app.insert_resource(MenuAssets {
        logo: white.clone(),
        flag: white.clone(),
        flag_shadows: white.clone(),
        white,
    });
    app.world_mut().spawn(ParallaxCamera);
    app.add_systems(Update, update_menu_and_pause);

    app.update();

    let world = app.world_mut();
    let mut items: Vec<(usize, f32, String)> = world
        .query::<(&MenuVisual, &Transform, &Text2d)>()
        .iter(world)
        .filter_map(|(vis, tf, text)| match *vis {
            MenuVisual::Item(idx) => Some((idx, tf.translation.y, text.0.clone())),
            _ => None,
        })
        .collect();
    items.sort_by_key(|(idx, _, _)| *idx);
    assert_eq!(items.len(), 12);
    let labels: Vec<&str> = items.iter().map(|(_, _, t)| t.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            ">  PLAY CAMPAIGN  <",
            "ARCADE MODE",
            "BOSS RUSH",
            "VERSUS (DEATHMATCH)",
            "VERSUS (RACE)",
            "ONLINE MULTIPLAYER",
            "EXTRA MODES",
            "MODE: < NORMAL >",
            "VOLUME: < 100% >",
            "CONTROLS",
            "RESET PROGRESS",
            "QUIT",
        ]
    );
    // Verify uniform vertical spacing across all 12 rows.
    for pair in items.windows(2) {
        let gap = pair[0].1 - pair[1].1;
        assert!((gap - 9.6).abs() < 1e-4, "expected 9.6 gap, got {gap}");
    }
}

#[test]
fn menu_adjusts_game_mode_and_volume_in_main_and_pause() {
    let mut app = App::new();
    app.add_message::<AppExit>();
    app.add_message::<Sfx>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::MainMenu);
    app.insert_resource(MenuState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(GameSettings::default());
    app.add_systems(Update, update_menu_and_pause);

    // Row 7 = MODE: Normal -> Hard -> Ironbro -> Normal (via Enter)
    for _ in 0..7 {
        press(&mut app, KeyCode::ArrowDown);
    }
    assert_eq!(app.world().resource::<MenuState>().selected, 7);
    press(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<GameSettings>().mode,
        crate::save::GameMode::Hard
    );
    press(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        app.world().resource::<GameSettings>().mode,
        crate::save::GameMode::Ironbro
    );
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<GameSettings>().mode,
        crate::save::GameMode::Normal
    );
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);

    // Row 8 = VOLUME: 100% -> 80%
    press(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().resource::<MenuState>().selected, 8);
    press(&mut app, KeyCode::ArrowLeft);
    press(&mut app, KeyCode::ArrowLeft);
    assert_eq!(app.world().resource::<GameSettings>().volume_pct, 80);

    // Row 9 = CONTROLS from Main Menu -> opens and Esc returns to row 9
    press(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().resource::<MenuState>().selected, 9);
    press(&mut app, KeyCode::Enter);
    assert!(app.world().resource::<MenuState>().controls_open);
    press(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<MenuState>().controls_open);
    assert_eq!(app.world().resource::<MenuState>().selected, 9);

    // During Playing, Pause -> Row 1 = VOLUME -> 70%
    *app.world_mut().resource_mut::<GameScreen>() = GameScreen::Playing;
    press(&mut app, KeyCode::Escape);
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);
    press(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().resource::<MenuState>().selected, 1);
    press(&mut app, KeyCode::ArrowLeft);
    assert_eq!(app.world().resource::<GameSettings>().volume_pct, 70);

    // Pause -> Row 2 = CONTROLS -> open, rebind FIRE (row 5) to KeyF, then reset & back!
    press(&mut app, KeyCode::ArrowDown);
    assert_eq!(app.world().resource::<MenuState>().selected, 2);
    press(&mut app, KeyCode::Enter);
    assert!(app.world().resource::<MenuState>().controls_open);
    for _ in 0..5 {
        press(&mut app, KeyCode::ArrowDown);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.world().resource::<MenuState>().rebinding, Some(5));
    press(&mut app, KeyCode::KeyF);
    assert_eq!(app.world().resource::<MenuState>().rebinding, None);
    assert_eq!(
        app.world().resource::<GameSettings>().keys.fire,
        KeyCode::KeyF
    );
    // Move to RESET DEFAULTS (row 9) and confirm.
    for _ in 0..4 {
        press(&mut app, KeyCode::ArrowDown);
    }
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.world().resource::<GameSettings>().keys.fire,
        KeyCode::KeyZ
    );
    // Press Esc -> closes CONTROLS back to Paused menu.
    press(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<MenuState>().controls_open);
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Paused);
}

/// The main menu after some play: mission 3 and Brodell were active.
fn played() -> App {
    let mut app = App::new();
    app.add_message::<AppExit>();
    app.add_message::<Sfx>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::MainMenu);
    app.insert_resource(MenuState {
        selected_mission: 2,
        ..default()
    });
    app.insert_resource(MissionFail::default());
    app.insert_resource(ActiveBroDef(bro_defs::BROS[3]));
    app.insert_resource(PendingBroSwitch::default());
    app.insert_resource(BroUnlocks::from_save(9, vec![0, 3, 5], vec![7], 3));
    app.insert_resource(CampaignProgress {
        completed_missions: vec![0, 1],
        arcade_level: 0,
        truck: crate::save::TruckBlood {
            amount: 2,
            last_mission: Some(1),
        },
        dirty: false,
    });
    app.insert_resource(SeenIntros([true; 48]));
    app.insert_resource(GameSettings {
        volume_pct: 40,
        ..default()
    });
    app.add_systems(Update, update_menu_and_pause);
    app
}

fn press(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
}

/// Freed bros, unlocked bros, completed missions, and the volume.
fn kept(app: &App) -> (u32, usize, usize, u8) {
    let unlocks = app.world().resource::<BroUnlocks>();
    let progress = app.world().resource::<CampaignProgress>();
    let settings = app.world().resource::<GameSettings>();
    (
        unlocks.freed_bros,
        unlocks.unlocked.len(),
        progress.completed_missions.len(),
        settings.volume_pct,
    )
}

#[test]
fn the_second_press_resets_the_progress_but_not_the_settings() {
    let mut app = played();
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::ArrowUp);
    assert_eq!(app.world().resource::<MenuState>().selected, 10);
    press(&mut app, KeyCode::Enter);
    assert_eq!(kept(&app), (9, 3, 2, 40), "it does not ask");

    press(&mut app, KeyCode::Enter);
    assert_eq!(kept(&app), (0, 1, 0, 40));
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::MainMenu);
    assert!(app.world().resource::<CampaignProgress>().dirty);
    assert_eq!(app.world().resource::<MenuState>().selected_mission, 0);
    assert_eq!(
        app.world().resource::<ActiveBroDef>().0.id,
        bro_defs::BROS[0].id
    );
    // Rambro, who starts, has no card on his rescue.
    let seen = &app.world().resource::<SeenIntros>().0;
    assert_eq!(seen.iter().filter(|seen| **seen).count(), 1);
    assert!(seen[0] && app.should_exit().is_none());
}

#[test]
fn another_item_calls_the_reset_off() {
    let mut app = played();
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::ArrowDown);
    press(&mut app, KeyCode::Enter);
    assert_eq!(kept(&app), (9, 3, 2, 40));
}

/// Only the way from the map of the world leads through the air.
#[test]
fn a_mission_begins_again_without_a_flight() {
    let mut app = played();
    app.insert_resource(Flight::default());
    app.insert_resource(GameScreen::Paused);
    for _ in 0..3 {
        press(&mut app, KeyCode::ArrowDown);
    }
    press(&mut app, KeyCode::Enter);
    assert!(app.world().resource::<MissionFail>().restart);
    assert!(!app.world().resource::<Flight>().is_due);
}

fn on_the_map(is_on: bool) -> Journey {
    Journey {
        is_on,
        freed: Some(Territory::Vietnam),
        seen: None,
    }
}

#[test]
fn the_campaign_begins_on_the_map() {
    let mut app = played();
    app.insert_resource(Flight::default());
    app.world_mut()
        .resource_mut::<BroUnlocks>()
        .mark_ironbro_dead(3);
    press(&mut app, KeyCode::Enter);
    let world = app.world();
    assert_eq!(*world.resource::<GameScreen>(), GameScreen::Join);
    assert!(world.resource::<BroUnlocks>().dead_ironbros.is_empty());
    // The mission starts after the landing.
    assert!(!world.resource::<MissionFail>().restart);
    assert!(!world.resource::<Flight>().is_due);
}

#[test]
fn the_reset_forgets_the_way_over_the_map() {
    let mut app = played();
    app.insert_resource(on_the_map(true));
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::ArrowUp);
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    assert_eq!(*app.world().resource::<Journey>(), Journey::default());
}

/// `returnToWorldMap`.
#[test]
fn the_pause_leads_to_the_map_only_from_its_missions() {
    let choose = |is_on: bool, steps_up: usize| {
        let mut app = played();
        app.insert_resource(on_the_map(is_on));
        app.insert_resource(GameScreen::Paused);
        for _ in 0..steps_up {
            press(&mut app, KeyCode::ArrowUp);
        }
        press(&mut app, KeyCode::Enter);
        let is_restarted = app.world().resource::<MissionFail>().restart;
        (*app.world().resource::<GameScreen>(), is_restarted)
    };
    assert_eq!(choose(true, 1), (GameScreen::MainMenu, true));
    assert_eq!(choose(true, 2), (GameScreen::Map, false));
    assert_eq!(choose(true, 3), (GameScreen::Playing, true));
    assert_eq!(choose(false, 1), (GameScreen::MainMenu, true));
    assert_eq!(choose(false, 2), (GameScreen::Playing, true));
}
