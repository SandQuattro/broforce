use std::time::Duration;

use bevy::prelude::*;

use crate::audio::Sfx;
use crate::flow::MissionFail;
use crate::level::LevelData;
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::player::{Explosion, Player, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::{CameraShake, VfxEvent};

use super::*;

#[test]
fn explosion_run_scrolls_camera_carves_blast_wall_and_crushes_trailing_player() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.add_message::<Explosion>();
    app.add_message::<VfxEvent>();
    app.insert_resource(CameraShake::default());

    let mut extra = ExtraModeState::default();
    extra.start_explosion_run(0);
    // Advance past the 2.8 s initial grace delay.
    extra.explosion_counter = 0.25;
    app.insert_resource(extra);

    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(300.0, 140.0, 0.0)));
    // Player standing far behind the left screen edge (`300 - 227 = 73`).
    app.world_mut().spawn((
        Player::standing(Vec2::new(50.0, 64.0)),
        PlayerLife::default(),
        Transform::from_xyz(50.0, 64.0 + SPRITE_OFFSET_Y, 0.0),
    ));
    app.add_systems(Update, update_explosion_run);

    app.world_mut()
        .resource_mut::<Time<()>>()
        .advance_by(Duration::from_millis(33));
    app.update();

    let cam_x = app
        .world_mut()
        .query_filtered::<&Transform, With<ParallaxCamera>>()
        .single(app.world())
        .unwrap()
        .translation
        .x;
    assert!(
        cam_x > 300.0,
        "ForcedHorizontal camera must scroll right, got {cam_x}"
    );
    assert!(
        !app.world().resource::<Messages<Explosion>>().is_empty(),
        "ExplodingWorld must emit left-edge Explosion"
    );
    let dead = app
        .world_mut()
        .query::<&PlayerLife>()
        .single(app.world())
        .unwrap()
        .dead;
    assert!(dead, "Player behind left blast wall must be crushed");
}

#[test]
fn suicide_horde_escalates_waves_tracks_kills_and_ends_on_player_death() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(MissionFail::default());
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();

    let mut extra = ExtraModeState::default();
    extra.start_suicide_horde(0);
    extra.between_waves_timer = 0.0;
    app.insert_resource(extra);

    let mut raw = vec![vec![0u8; 24]; 12];
    raw[2] = vec![1u8; 24];
    let lvl = LevelData {
        width: 24,
        height: 12,
        raw_terrain: raw,
        raw_back: vec![vec![0; 24]; 12],
        ..default()
    };
    app.insert_resource(TerrainGrid::from_level(&lvl));
    app.insert_resource(lvl);
    app.world_mut().spawn((
        Player::standing(Vec2::new(160.0, 48.0)),
        PlayerLife::default(),
    ));
    app.add_systems(Update, update_suicide_horde);

    // Wave 1 begins immediately with 8 bombers queued.
    app.world_mut()
        .resource_mut::<Time<()>>()
        .advance_by(Duration::from_millis(20));
    app.update();
    {
        let st = app.world().resource::<ExtraModeState>();
        assert_eq!(st.wave, 1);
        assert_eq!(st.wave_to_spawn, 8);
    }

    // Simulate wave 1 cleared -> wave 2 awards +2 special ammo!
    {
        let mut st = app.world_mut().resource_mut::<ExtraModeState>();
        st.wave_to_spawn = 0;
        st.between_waves_timer = 0.0;
        st.prev_alive_mooks = 3;
    }
    let ammo_before = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    app.world_mut()
        .resource_mut::<Time<()>>()
        .advance_by(Duration::from_millis(20));
    app.update();
    {
        let st = app.world().resource::<ExtraModeState>();
        assert_eq!(st.wave, 2);
        assert_eq!(st.horde_kills, 3);
        assert_eq!(st.best_wave, 2);
    }
    let ammo_after = app
        .world_mut()
        .query::<&Player>()
        .single(app.world())
        .unwrap()
        .special_ammo;
    assert_eq!(ammo_after, ammo_before + 2);

    // Kill player -> Horde Game Over activates cleanly.
    app.world_mut()
        .query::<&mut PlayerLife>()
        .single_mut(app.world_mut())
        .unwrap()
        .dead = true;
    app.world_mut()
        .resource_mut::<Time<()>>()
        .advance_by(Duration::from_millis(20));
    app.update();
    assert!(app.world().resource::<ExtraModeState>().horde_over);
}

#[test]
fn film_mode_toggles_speed_zoom_free_cam_and_hud_hiding() {
    let mut app = App::new();
    app.insert_resource(Time::<Real>::default());
    app.insert_resource(Time::<Virtual>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(FilmModeState::default());

    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(200.0, 140.0, 0.0),
        Projection::Orthographic(OrthographicProjection {
            scale: 1.0,
            ..OrthographicProjection::default_2d()
        }),
    ));
    app.world_mut().spawn((
        crate::hud::HudPanel(crate::coop::PlayerSlot::P1),
        Visibility::Inherited,
    ));
    app.add_systems(Update, update_film_mode);

    // Press F9 -> enters Film Mode and hides HUD.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F9);
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_millis(16));
    app.update();
    assert!(app.world().resource::<FilmModeState>().active);
    assert_eq!(
        *app.world_mut()
            .query_filtered::<&Visibility, With<crate::hud::HudPanel>>()
            .single(app.world())
            .unwrap(),
        Visibility::Hidden
    );

    // Press 0 (freeze) + C (free cam) + D (pan right).
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::Digit0);
        keys.press(KeyCode::KeyC);
        keys.press(KeyCode::KeyD);
    }
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_millis(50));
    app.update();
    assert_eq!(
        app.world().resource::<Time<Virtual>>().relative_speed(),
        0.0
    );
    assert!(app.world().resource::<FilmModeState>().free_cam);
    let cam_x = app
        .world_mut()
        .query_filtered::<&Transform, With<ParallaxCamera>>()
        .single(app.world())
        .unwrap()
        .translation
        .x;
    assert!(cam_x > 200.0, "Free cam must pan right on D, got {cam_x}");

    // Press F9 again -> exits Film Mode and restores 1.0x speed & HUD visibility.
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(KeyCode::F9);
    }
    app.world_mut()
        .resource_mut::<Time<Real>>()
        .advance_by(Duration::from_millis(16));
    app.update();
    assert!(!app.world().resource::<FilmModeState>().active);
    assert_eq!(
        app.world().resource::<Time<Virtual>>().relative_speed(),
        1.0
    );
    assert_eq!(
        *app.world_mut()
            .query_filtered::<&Visibility, With<crate::hud::HudPanel>>()
            .single(app.world())
            .unwrap(),
        Visibility::Inherited
    );
}

#[test]
fn confirming_extra_modes_from_main_menu_opens_extra_modes_without_bleeding_into_explosion_run() {
    use crate::editor::{EditorState, update_custom_campaigns_menu};
    use crate::level::{CampaignKind, CampaignState};
    use crate::menu::{MenuState, update_menu_and_pause};
    use crate::versus::VersusState;

    let mut app = App::new();
    app.add_message::<bevy::app::AppExit>();
    app.add_message::<Sfx>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(ButtonInput::<KeyCode>::default());
    app.insert_resource(GameScreen::MainMenu);
    app.insert_resource(MenuState {
        selected: 6, // EXTRA MODES
        ..default()
    });
    app.insert_resource(ExtraModeState::default());
    app.insert_resource(FilmModeState::default());
    app.insert_resource(EditorState {
        custom_loaded: true,
        ..default()
    });
    app.insert_resource(VersusState::default());
    app.insert_resource(CampaignState::default());
    app.insert_resource(CampaignKind::WorldMap);
    app.insert_resource(MissionFail::default());
    app.add_systems(
        Update,
        (
            update_menu_and_pause,
            update_extra_modes_menu,
            update_custom_campaigns_menu,
        )
            .chain(),
    );

    // Frame 1: settle initial `is_changed()` from resource insertion.
    app.update();

    // Frame 2: Press Enter on EXTRA MODES in Main Menu -> must stop on ExtraModes menu,
    // NOT bleed into Explosion Run!
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert_eq!(
        *app.world().resource::<GameScreen>(),
        GameScreen::ExtraModes
    );
    assert_eq!(
        app.world().resource::<ExtraModeState>().kind,
        ExtraModeKind::Off
    );

    // Frame 3: Navigate down 3 times to LEVEL EDITOR / CUSTOM CAMPAIGNS / PROCGEN and press Enter
    // -> must stop on CustomCampaigns, NOT bleed into Level Editor!
    for _ in 0..3 {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ArrowDown);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }
    assert_eq!(app.world().resource::<ExtraModeState>().menu_selected, 3);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .reset_all();
    assert_eq!(
        *app.world().resource::<GameScreen>(),
        GameScreen::CustomCampaigns
    );
}
