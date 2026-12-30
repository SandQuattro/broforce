//! Headless E2E verification for Covert Missions 1–3 (`Challenge_Ammo`,
//! `Challenge_Dash`, `Challenge_MacBrover`), all 6 Covert territories on the
//! 3D World Map, `HeroType` -> internal Bro ID mapping, `PureEvil(2)`
//! (`MookGeneral`), `BossPulseType.War`/`VictorySting`, and Cutscenes 250, 252,
//! 256.

use super::*;
use crate::assets::bro_defs;
use crate::assets::world_map::TERRITORIES;
use crate::assets::{L1Background, L1TerrainSprites, hero_type_to_bro_id, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, tests::silent_bank, update_music};
use crate::boss_cutscene::{self, BossCard, start_boss_cutscene, update_boss_cutscene};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::decor::{Decor, spawn_decor};
use crate::doodads::{
    DoodadSprites, Mook, MookGeneral, PureEvil, SatanAi, spawn_doodads, update_pure_evil,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, load_mission_level};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, ParallaxLayer, spawn_background};
use crate::save::CampaignProgress;
use crate::terrain::{OneWayPlatforms, TerrainGrid};
use crate::triggers::LevelCue;
use crate::vfx::VfxEvent;
use crate::world_map::progress::{
    State, is_covert, is_pickup_unlocked, next_mission, state, state_with, turn,
};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("mission {id} must be registered in CAMPAIGN_MISSIONS"))
}

fn territory_def(territory: Territory) -> &'static crate::assets::world_map::TerritoryDef {
    TERRITORIES
        .iter()
        .find(|def| def.territory == territory)
        .unwrap_or_else(|| panic!("territory {territory:?} missing from TERRITORIES"))
}

fn liberate(progress: &mut CampaignProgress, territories: &[Territory]) {
    for &t in territories {
        for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
            if m.territory == t {
                progress.mark_completed(i);
            }
        }
    }
}

#[test]
fn hero_type_to_bro_id_maps_original_enum_exactly() {
    let expected = [
        (0, 0, "Rambro"),
        (1, 1, "Brommando"),
        (2, 2, "Broracus"),
        (3, 3, "Brodell"),
        (4, 6, "Brade"),
        (5, 5, "MacBrover"),
        (6, 8, "BroInBlack"),
        (7, 11, "Brobocop"),
        (8, 7, "BroDredd"),
        (9, 4, "BroHard"),
        (11, 9, "Snake"),
        (12, 10, "Brominator"),
        (13, 12, "Indiana"),
        (19, 18, "Ripbro"),
        (21, 19, "TimeBro"),
    ];
    for (hero_type, bro_id, name) in expected {
        assert_eq!(
            hero_type_to_bro_id(hero_type),
            Some(bro_id),
            "HeroType({hero_type}) -> bro {bro_id} ({name})"
        );
        assert_eq!(bro_defs::by_id(bro_id).unwrap().name, name);
    }
    assert_eq!(hero_type_to_bro_id(-1), None);
    assert_eq!(hero_type_to_bro_id(999), None);

    // Verify White House forced_bros `[0, 2, 1, 5]` maps identically to
    // Rambro, Broracus, Brommando, MacBrover.
    let wh_mapped: Vec<usize> = [0, 2, 1, 5]
        .into_iter()
        .filter_map(hero_type_to_bro_id)
        .collect();
    assert_eq!(wh_mapped, vec![0, 2, 1, 5]);
}

#[test]
fn world_map_covert_territories_metadata_and_gating_match_original() {
    use Territory::*;

    let expected = [
        (CovertAmmo, "covertammo", 1, Some(0), 0, 1),
        (CovertDash, "covertdash", 3, Some(9), 1, 7),
        (CovertMacBrover, "covertmacbrover", 5, Some(5), 1, 2),
        (CovertMech, "covertmech", 6, Some(11), 1, 5),
        (CovertTimeBro, "coverttimebro", 7, Some(21), 7, 3),
        (CovertAlien, "covertalien", 11, Some(19), 1, 6),
    ];
    let map_dir = local_assets_dir().join("map");
    for (territory, id, turn_req, req_hero, req_pickup, unlock_pickup) in expected {
        let def = territory_def(territory);
        assert_eq!(def.id, id);
        assert_eq!(def.turn, turn_req);
        assert_eq!(def.required_hero, req_hero);
        assert_eq!(def.required_pickup, req_pickup);
        assert_eq!(def.unlocked_pickup, unlock_pickup);
        assert!(is_covert(def));
        assert!(
            map_dir.join(format!("{id}.hit")).exists(),
            "missing collision hull for {id}"
        );
        assert!(
            map_dir.join(format!("says_{id}.rgba")).exists(),
            "missing description text for {id}"
        );
        assert!(
            map_dir.join(format!("threat_{id}.rgba")).exists(),
            "missing threat text for {id}"
        );
    }
    assert!(map_dir.join("worldmap_terror_icon_orange.rgba").exists());

    // Turn 0: CovertAmmo is closed even with Rambro unlocked.
    let mut progress = CampaignProgress::default();
    let rambro_only = [0usize];
    assert_eq!(
        state_with(
            territory_def(CovertAmmo),
            &progress,
            Some(&rambro_only),
            false
        ),
        State::Empty
    );

    // Liberating Vietnam reaches turn 1 -> CovertAmmo opens with Rambro in Normal mode,
    // stays closed in Ironbro (`!GameModeController.IsHardcoreMode`), and stays closed
    // when hero unlocks are absent.
    liberate(&mut progress, &[Vietnam]);
    assert_eq!(turn(&progress), 1);
    assert_eq!(state(territory_def(CovertAmmo), &progress), State::Empty);
    assert_eq!(
        state_with(
            territory_def(CovertAmmo),
            &progress,
            Some(&rambro_only),
            true
        ),
        State::Empty,
        "Ironbro hides Covert territories"
    );
    assert_eq!(
        state_with(
            territory_def(CovertAmmo),
            &progress,
            Some(&rambro_only),
            false
        ),
        State::Terrorists
    );
    assert!(!is_pickup_unlocked(1, &progress));

    // Liberating CovertAmmo unlocks PickupType::Ammo (1) and does NOT advance story TurnCount!
    liberate(&mut progress, &[CovertAmmo]);
    assert_eq!(
        state_with(
            territory_def(CovertAmmo),
            &progress,
            Some(&rambro_only),
            false
        ),
        State::Liberated
    );
    assert!(is_pickup_unlocked(1, &progress));
    assert_eq!(
        turn(&progress),
        1,
        "liberating a Covert territory must not increment TurnCount"
    );

    // Reach turn 3 (Vietnam + Cambodia + Indonesia): CovertDash needs BroHard (bro 4, HeroType 9)
    // AND PickupType::Ammo (1).
    liberate(&mut progress, &[Cambodia, Indonesia]);
    assert_eq!(turn(&progress), 3);
    assert_eq!(
        state_with(
            territory_def(CovertDash),
            &progress,
            Some(&rambro_only),
            false
        ),
        State::Empty,
        "CovertDash closed without BroHard"
    );
    let with_brohard = [0usize, 4];
    assert_eq!(
        state_with(
            territory_def(CovertDash),
            &progress,
            Some(&with_brohard),
            false
        ),
        State::Terrorists
    );

    // Without PickupType::Ammo unlocked, CovertDash stays closed even with BroHard & turn 3.
    let mut no_ammo = CampaignProgress::default();
    liberate(&mut no_ammo, &[Vietnam, Cambodia, Indonesia]);
    assert_eq!(
        state_with(
            territory_def(CovertDash),
            &no_ammo,
            Some(&with_brohard),
            false
        ),
        State::Empty,
        "CovertDash requires PickupType::Ammo"
    );

    // Liberate CovertDash -> unlocks PickupType::Steroids (7), turn stays 3!
    liberate(&mut progress, &[CovertDash]);
    assert!(is_pickup_unlocked(7, &progress));
    assert_eq!(turn(&progress), 3);

    // Reach turn 5 (add HongKong + India): CovertMacBrover needs MacBrover (bro 5) + Ammo (1).
    liberate(&mut progress, &[HongKong, India]);
    assert_eq!(turn(&progress), 5);
    assert_eq!(
        state_with(
            territory_def(CovertMacBrover),
            &progress,
            Some(&with_brohard),
            false
        ),
        State::Empty
    );
    let with_macbrover = [0usize, 4, 5];
    assert_eq!(
        state_with(
            territory_def(CovertMacBrover),
            &progress,
            Some(&with_macbrover),
            false
        ),
        State::Terrorists
    );
    liberate(&mut progress, &[CovertMacBrover]);
    assert!(is_pickup_unlocked(2, &progress));
    assert_eq!(turn(&progress), 5);
    assert_eq!(next_mission(CovertMacBrover, &progress), None);
}

#[test]
fn covert_missions_1_to_3_load_and_spawn_cleanly() {
    let root = local_assets_dir();
    let specs = [
        ("level_covert_ammo", BiomeTheme::Jungle, &[0u8][..], 1usize),
        (
            "level_covert_dash",
            BiomeTheme::Jungle,
            &[9, 0, 3, 2][..],
            0usize,
        ),
        (
            "level_covert_macbrover",
            BiomeTheme::City,
            &[5u8][..],
            1usize,
        ),
    ];
    for (id, theme, forced, expected_generals) in specs {
        let idx = mission_index(id);
        let level: LevelData = load_mission_level(&root, idx);
        assert_eq!(level.biome_theme(), theme, "{id} theme");
        assert_eq!(level.meta.forced_bros(), forced, "{id} forced_bros");
        assert!(level.meta.only_triggers_win, "{id} only_triggers_win");

        let grid = TerrainGrid::load(&level);
        let mut images = Assets::<Image>::default();
        let bg = L1Background::load_for_level(&root, &level, &mut images);
        let terrain = L1TerrainSprites::load(&root, &mut images);
        let sprites = DoodadSprites::load(&root, &mut images);

        let mut world = World::new();
        spawn_background(&mut world.commands(), &bg, &level, level.initial_camera());
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        world.flush();

        let generals = world.query::<&MookGeneral>().iter(&world).count();
        let evils = world.query::<&PureEvil>().iter(&world).count();
        let decors = world.query::<&Decor>().iter(&world).count();
        let layers = world.query::<&ParallaxLayer>().iter(&world).count();
        assert_eq!(generals, expected_generals, "{id} MookGeneral count");
        assert_eq!(evils, 1, "{id} must have 1 PureEvil target");
        assert!(decors > 0, "{id} must spawn decorations");
        assert!(layers > 0, "{id} must spawn parallax layers");

        if id == "level_covert_dash" {
            // Verify both `TutorialObject(2)` (`Tutorial Arrow Sign Right`) spawn cleanly.
            let arrows = level
                .doodads
                .iter()
                .filter(|d| d.dtype == 56 && d.variation == 2)
                .count();
            assert_eq!(arrows, 2);
            let mut decor_app = World::new();
            spawn_decor(&mut decor_app.commands(), &sprites, &grid, &level.doodads);
            decor_app.flush();
            assert!(decor_app.query::<&Decor>().iter(&decor_app).count() >= 2);
        }
    }
}

#[test]
fn mook_general_calls_parachuted_reinforcements_with_cooldown() {
    let root = local_assets_dir();
    let idx = mission_index("level_covert_ammo");
    let level = load_mission_level(&root, idx);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);

    let mut grid = TerrainGrid {
        width: 24,
        height: 12,
        cells: vec![vec![0; 24]; 12],
        back: vec![vec![0; 24]; 12],
        ..default()
    };
    grid.cells[0].fill(2);

    let mut app = bro_app(0);
    app.insert_resource(grid);
    app.insert_resource(level);
    app.insert_resource(sprites.clone());
    app.insert_resource(images);
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_systems(Update, update_pure_evil);

    let ground_y = 8.0;
    {
        let world = app.world_mut();
        // Put hero within sight range (100 px left of general).
        let mut pq = world.query::<&mut Transform>();
        for mut tf in pq.iter_mut(world) {
            tf.translation.x = 120.0;
            tf.translation.y = ground_y + SPRITE_OFFSET_Y;
        }
        world.spawn((ParallaxCamera, Transform::from_xyz(180.0, 96.0, 0.0)));
        crate::doodads::spawn_mook_general(
            &mut world.commands(),
            &sprites,
            Vec2::new(220.0, ground_y),
            ground_y,
        );
        world.flush();
    }

    // Step ~0.5 s: general spots player, plays AnimateSpecial (row 6), and
    // calls 3 parachuted alert mooks on frame 2, then respects 3 s cooldown.
    for _ in 0..35 {
        step_app(&mut app, PlayerInput::default());
    }
    let mooks_after_call = app.world_mut().query::<&Mook>().iter(app.world()).count();
    assert_eq!(
        mooks_after_call, 3,
        "MookGeneral must call 3 parachuted reinforcements"
    );
    let mut gq = app.world_mut().query::<(&MookGeneral, &SatanAi, &Sprite)>();
    let (general, ai, sprite) = gq.single(app.world()).unwrap();
    assert!(general.cooldown > 2.0, "3 s cooldown active");
    assert!(ai.using_special);
    assert_eq!(
        sprite.rect.unwrap().min.y,
        6.0 * 32.0,
        "AnimateSpecial uses row 6 on mookGeneral_anim"
    );
}

#[test]
fn boss_pulse_war_and_victory_sting_switch_music_cleanly() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_message::<LevelCue>();
    app.insert_resource(MusicState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(silent_bank());
    app.add_systems(Update, update_music);

    app.world_mut().write_message(LevelCue { kind: 17, arg: 7 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::WarPulse
    );

    app.world_mut()
        .write_message(LevelCue { kind: 17, arg: 14 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Victory
    );

    // Extracted WAV for BossPulseType.War ("Heavy") must exist on disk.
    let wav = local_assets_dir().join("audio/music_war_pulse.wav");
    assert!(
        wav.exists() && wav.metadata().unwrap().len() > 44,
        "missing {}",
        wav.display()
    );
}

#[test]
fn covert_unlock_cutscenes_250_252_256_extract_play_and_finish_mission() {
    for cid in [250usize, 252, 256] {
        let card = boss_cutscene::by_id(cid)
            .unwrap_or_else(|| panic!("cutscene {cid} must be in BOSS_CUTSCENES"));
        assert!(card.finish_mission, "cutscene {cid} must finish_mission");
        assert!(!card.auto_end, "cutscene {cid} holds at FadeoutFrame");
        assert!((card.hold_at - 3.0).abs() < 0.01, "cutscene {cid} hold_at");
        assert!(!card.nodes.is_empty());
        assert!(!card.sounds.is_empty());

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Assets<Image>>()
            .init_resource::<CutsceneState>()
            .init_resource::<BossCard>()
            .init_resource::<PlayerInput>()
            .add_message::<LevelCue>()
            .insert_resource(CutsceneQueue(Some(cid)))
            .add_systems(Update, (start_boss_cutscene, update_boss_cutscene).chain());
        app.world_mut().spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));

        for _ in 0..90 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
        assert!(
            app.world().resource::<CutsceneState>().active,
            "cutscene {cid} should be active at 1.5 s"
        );

        // Press fire after skip_after (1.0 s) -> ends cutscene and emits LevelCue(7, 1).
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .fire_just_pressed = true;
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        app.update();
        assert!(!app.world().resource::<CutsceneState>().active);

        let cues: Vec<LevelCue> = app
            .world_mut()
            .resource_mut::<Messages<LevelCue>>()
            .drain()
            .collect();
        assert!(
            cues.iter().any(|c| c.kind == 7 && c.arg == 1),
            "cutscene {cid} must emit LevelCue(7, 1) on finish, got {cues:?}"
        );
    }
}
