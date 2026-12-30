//! E2E verification for the White House epilogue mission
//! (`Territory::WhiteHouse`, `WM_Whitehouse[0]` -> `level_whitehouse`,
//! `LevelTheme.America = 5`, `usaTerrain` on the 3D World Map).
//!
//! Verifies:
//! - 3D World Map `usaTerrain` (`Territory::WhiteHouse`, `is_white_house = true`)
//!   stays closed until `Territory::America` (`hellTerrain`) is `Liberated`,
//!   then opens with empty threat banner, 0 garrison enemies, and extracted globe assets.
//! - `level_whitehouse` (`185x44`) loads with `BiomeTheme::America`, `music = 9`
//!   (Silence), `forced_bros = [0, 2, 1, 5]`, America parallax/sky/fog/decor/road,
//!   `America TV` (`Switch(2)`), President Bill Clinton (`Role((156, 8))`), and
//!   4 tagged FBI agents (`Role((153/155/159/161, 8))`).
//! - `Star Spangled Banner` trigger (`Area [41,0]..[44,31]`) switches music to
//!   `MusicTrack::StarSpangledBanner` via `LevelCue { kind: 17, arg: 11 }`.
//! - `Cutscene End` trigger (`Area [92,0]..[100,19]`) runs `FadeToBlack (27)`,
//!   queues `Cutscene 205` (`FinalCutscene_Intro`), teleports the hero to `[148, 8]`
//!   (`TeleportBros (25)`), walks into the Oval Office (`Zoom in, Agents Move`),
//!   briefly stuns the hero (`CallBros(Stun)`), and orders President + FBI1..4.
//! - Peaceful ending (`finalfinalcutscene1/2`) queues `Cutscene 301`
//!   (`FinalCutscene_Normal`) and fires `SilentlyFinishWorldMapCampaign (28)`.
//! - Killing the President (`Dead President` Entity trigger on `(156, 8)`)
//!   deactivates `finalfinalcutscene1/2`, fades out music (`LevelEvent 12`),
//!   fires `SilentlyFinishWorldMapCampaign (28)`, and queues `Cutscene 302`
//!   (`KilledPresident`), which completes the mission when finished.

use super::beefy_satan::place_hero;
use super::*;
use crate::assets::world_map::TERRITORIES;
use crate::assets::{L1Background, L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, tests::silent_bank, update_music};
use crate::boss_cutscene::{self, BossCard, start_boss_cutscene, update_boss_cutscene};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::decor::{Decor, is_wire, prefabs, spawn_decor};
use crate::doodads::{AmericaTvScreen, DoodadSprites, animate_america_tv, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::{ExtractionState, LevelFade, leave_level};
use crate::flow::MissionFail;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, CampaignState, LevelData, Territory, load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Explosion, PlayerLives, PlayerStun, WreckBlast};
use crate::save::CampaignProgress;
use crate::scenes::{Acting, Role};
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::VfxEvent;
use crate::villagers::{
    AMERICA_AGENT, AMERICA_PRESIDENT, Villager, run_villagers, strike_villagers,
};
use crate::weather::{Sky, Weather};
use crate::world_map::progress::{Journey, State, next_mission, state};

fn white_house_mission_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_whitehouse")
        .expect("level_whitehouse must be registered in CAMPAIGN_MISSIONS")
}

fn white_house_app(level: LevelData) -> App {
    let root = local_assets_dir();
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = bro_app(0);
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CampaignState {
        index: white_house_mission_index(),
    });
    app.insert_resource(CampaignProgress::default());
    app.insert_resource(Journey {
        is_on: true,
        freed: None,
        seen: None,
    });
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(BossCard::default());
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(1));
    app.insert_resource(sprites.clone());
    app.insert_resource(images);
    app.init_resource::<OneWayPlatforms>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.add_message::<crate::blows::DoodadBlow>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    {
        let world = app.world_mut();
        spawn_doodads(&mut world.commands(), &sprites, &terrain, &grid, &level);
        spawn_decor(&mut world.commands(), &sprites, &grid, &level.doodads);
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        let cam_pos = level.initial_camera();
        world.spawn((
            ParallaxCamera,
            Projection::Orthographic(OrthographicProjection::default_2d()),
            Transform::from_xyz(cam_pos.x, cam_pos.y, 0.0),
        ));
        world.flush();
    }

    app.add_systems(
        Update,
        (
            update_triggers,
            start_boss_cutscene,
            update_boss_cutscene,
            leave_level,
            update_music,
            strike_villagers,
            run_villagers,
            animate_america_tv,
        )
            .chain()
            .after(update_player),
    );
    app
}

fn step_frame(app: &mut App) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
    app.update();
}

fn step_seconds(app: &mut App, seconds: f32) {
    let steps = (seconds * 60.0).round() as usize;
    for _ in 0..steps {
        step_frame(app);
    }
}

#[test]
fn white_house_territory_stays_closed_until_hell_is_liberated() {
    assert_eq!(Territory::WhiteHouse.theme(), BiomeTheme::America);
    assert_eq!(Territory::WhiteHouse.sky(), Sky::Day);

    let def = TERRITORIES
        .iter()
        .find(|d| d.territory == Territory::WhiteHouse)
        .expect("Territory::WhiteHouse must be present in TERRITORIES");
    assert_eq!(def.id, "whitehouse");
    assert!(def.is_white_house);
    assert!(!def.is_burning);
    assert!(!def.is_infested);
    assert_eq!(def.terror, 1);
    assert!(def.enemies.is_empty());

    let root = local_assets_dir();
    for rel in [
        "map/whitehouse.hit",
        "map/whitehouse_land__continentsnormal.mesh",
        "map/whitehouse_outline__mapborder.mesh",
        "map/says_whitehouse.rgba",
        "map/threat_whitehouse.rgba",
        "map/level_whitehouse.rgba",
    ] {
        assert!(root.join(rel).exists(), "missing world map asset {rel}");
    }

    let idx = white_house_mission_index();
    assert_eq!(CAMPAIGN_MISSIONS[idx].territory, Territory::WhiteHouse);
    assert_eq!(CAMPAIGN_MISSIONS[idx].stage, 0);

    // Closed initially and even if every non-Hell territory is liberated.
    let mut progress = CampaignProgress::default();
    assert_eq!(state(def, &progress), State::Empty);
    for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if !matches!(m.territory, Territory::America | Territory::WhiteHouse) {
            progress.mark_completed(i);
        }
    }
    assert_eq!(
        state(def, &progress),
        State::Empty,
        "WhiteHouse must stay closed while Hell (Territory::America) is not liberated"
    );

    // Liberating Hell (`Territory::America`) opens the White House.
    for (i, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if m.territory == Territory::America {
            progress.mark_completed(i);
        }
    }
    assert_eq!(state(def, &progress), State::Terrorists);
    assert_eq!(next_mission(Territory::WhiteHouse, &progress), Some(idx));

    // Completing `level_whitehouse` liberates the White House.
    progress.mark_completed(idx);
    assert_eq!(state(def, &progress), State::Liberated);
    assert_eq!(next_mission(Territory::WhiteHouse, &progress), None);
}

#[test]
fn white_house_level_loads_america_biome_assets_tv_and_oval_office_cast() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, white_house_mission_index());
    assert_eq!((level.width, level.height), (185, 44));
    assert_eq!(level.biome_theme(), BiomeTheme::America);
    assert_eq!(level.meta.music, 9);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.forced_bros(), &[0, 2, 1, 5]);
    assert_eq!(level.triggers.len(), 6);

    // America backdrop manifest loads sky, parallax1/2/3, foliage, trees, and fog.
    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    assert!(bg.sky.is_some(), "America sky must load");
    assert_eq!(bg.parallax1.len(), 14);
    assert_eq!(bg.parallax2.len(), 2);
    assert_eq!(bg.parallax3.len(), 3);
    assert_eq!(bg.foliage_background.len(), 9);
    for var in [1, 2, 8] {
        assert!(
            bg.by_name.contains_key(&format!("fog_79_{var}")),
            "missing America fog_79_{var}"
        );
    }

    // America fences must NOT be treated as City barbed wire.
    let grid = TerrainGrid::from_level(&level);
    assert!(grid.is_city, "America shares urban earth/brick/roofs/doors");
    assert!(grid.wire.is_empty(), "America fences are NOT barbed wire");
    let fence_doodad = level
        .doodads
        .iter()
        .find(|d| d.dtype == 22 && d.variation == 1)
        .expect("White House has Fence(1) gazibo fences");
    assert!(!is_wire(
        fence_doodad,
        grid.is_city && grid.theme != BiomeTheme::America
    ));
    assert!(prefabs(11, &grid).unwrap().0.len() >= 40);
    assert!(prefabs(12, &grid).unwrap().0.len() >= 24);
    assert_eq!(prefabs(22, &grid).unwrap().0.len(), 2);

    // All 3 White House cutscenes extracted into BOSS_CUTSCENES.
    let c205 = boss_cutscene::by_id(205).expect("Cutscene 205 (FinalCutscene_Intro)");
    let c301 = boss_cutscene::by_id(301).expect("Cutscene 301 (FinalCutscene_Normal)");
    let c302 = boss_cutscene::by_id(302).expect("Cutscene 302 (KilledPresident)");
    assert!(c205.auto_end && !c205.finish_mission);
    assert!(c301.auto_end && c301.finish_mission);
    assert!(c302.auto_end && c302.finish_mission);

    // Spawn the real level and verify President, FBI1..4, Oval Office decor, and America TV.
    let mut app = white_house_app(level);
    let world = app.world_mut();
    let tv_count = world.query::<&AmericaTvScreen>().iter(world).count();
    assert_eq!(tv_count, 1, "America TV switch must spawn animated screen");
    let decor_count = world.query::<&Decor>().iter(world).count();
    assert!(
        decor_count > 50,
        "White House outdoor/indoor decor must spawn"
    );

    let mut pres_found = false;
    let mut fbi_cells = Vec::new();
    let mut q = world.query::<(&Villager, &Role)>();
    for (v, role) in q.iter(world) {
        if role.0 == (156, 8) {
            assert_eq!(v.person(), AMERICA_PRESIDENT);
            assert!(v.killable_by_hero);
            assert!(v.run_right_after_high_five);
            pres_found = true;
        } else if [(153, 8), (155, 8), (159, 8), (161, 8)].contains(&role.0) {
            assert_eq!(v.person(), AMERICA_AGENT);
            assert!(v.is_armed());
            assert_eq!(v.health, 4);
            assert!(v.killable_by_hero);
            fbi_cells.push(role.0);
        }
    }
    assert!(pres_found, "President must spawn at Role((156, 8))");
    assert_eq!(fbi_cells.len(), 4, "FBI1..4 must spawn with their Roles");
}

#[test]
fn star_spangled_banner_trigger_switches_from_silence_to_anthem() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, white_house_mission_index());
    let mut app = white_house_app(level);

    // Starts silent (`music = 9`).
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Silent
    );

    // Walk into `Star Spangled Banner` trigger (`Area [41, 0]..[44, 31]`).
    place_hero(&mut app, Vec2::new(42.0 * TILE, 8.0 * TILE));
    step_frame(&mut app);
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::StarSpangledBanner
    );
}

#[test]
fn cutscene_end_teleports_to_oval_office_stuns_and_moves_agents() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, white_house_mission_index());
    let mut app = white_house_app(level);

    // Enter `Cutscene End` trigger (`Area [92, 0]..[100, 19]`).
    place_hero(&mut app, Vec2::new(95.0 * TILE, 8.0 * TILE));
    step_frame(&mut app);

    // `FadeToBlack` fires at 0.0s.
    let fades = app
        .world_mut()
        .query::<&LevelFade>()
        .iter(app.world())
        .count();
    assert_eq!(fades, 1, "Cutscene End must start FadeToBlack");

    // Advance 0.55s -> Cutscene 205 (`FinalCutscene_Intro`) starts!
    step_seconds(&mut app, 0.55);
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(205),
        "Cutscene 205 (FinalCutscene_Intro) must start at 0.53s"
    );
    assert!(app.world().resource::<CutsceneState>().active);

    // Advance past `FinalCutscene_Intro`'s 10.0s duration -> auto-ends cleanly!
    step_seconds(&mut app, 10.2);
    assert!(
        !app.world().resource::<CutsceneState>().active,
        "FinalCutscene_Intro must auto-end after its animation finishes"
    );
    assert!(app.world().resource::<BossCard>().id().is_none());

    // Immediately after cutscene ends, delayed `TeleportBros (148, 8)` fires
    // -> hero warps into Oval Office -> triggers `Zoom in, Agents Move` ->
    // `Orders` attached to President & FBI1..4, then `CallBros(Stun)` stuns hero!
    step_seconds(&mut app, 0.05);
    let hero_x = app
        .world_mut()
        .query_filtered::<&Transform, With<Player>>()
        .single(app.world())
        .unwrap()
        .translation
        .x;
    assert!(
        (hero_x - 148.0 * TILE).abs() < 32.0,
        "hero must teleport into the Oval Office near col 148 (got x={hero_x})"
    );

    // `Zoom in, Agents Move` gave `Acting` orders to President & FBI agents.
    step_frame(&mut app);
    let acting_count = app
        .world_mut()
        .query_filtered::<&Role, With<Acting>>()
        .iter(app.world())
        .count();
    assert!(
        acting_count >= 1,
        "President and FBI agents must receive Acting orders in Oval Office"
    );

    // At 0.70s after trigger (0.17s after cutscene end), `CallBros(Stun)` applies `PlayerStun`.
    step_seconds(&mut app, 0.16);
    let stunned = app
        .world_mut()
        .query_filtered::<&PlayerStun, With<Player>>()
        .iter(app.world())
        .count();
    assert_eq!(stunned, 1, "CallBros(Stun) must briefly stun hero");
}

#[test]
fn peaceful_ending_fires_cutscene_301_and_finishes_white_house_campaign() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, white_house_mission_index());
    let mut app = white_house_app(level);

    // Walk into `finalfinalcutscene1` (`Area [141, 8]..[145, 12]`).
    place_hero(&mut app, Vec2::new(143.0 * TILE, 9.0 * TILE));
    step_seconds(&mut app, 0.05);

    // `SilentlyFinishWorldMapCampaign (28)` marks White House liberated & freed on Journey!
    let idx = white_house_mission_index();
    assert!(
        app.world().resource::<CampaignProgress>().is_completed(idx),
        "SilentlyFinishWorldMapCampaign (28) must mark level_whitehouse completed"
    );
    assert_eq!(
        app.world().resource::<Journey>().freed,
        Some(Territory::WhiteHouse)
    );
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(301),
        "Peaceful ending must start Cutscene 301 (FinalCutscene_Normal)"
    );

    // Skipping after `skip_after` (1.0s) ends Cutscene 301 and returns cleanly to the World Map!
    step_seconds(&mut app, 1.1);
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = true;
    step_frame(&mut app);
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = false;
    step_frame(&mut app);
    assert!(app.world().resource::<BossCard>().id().is_none());
    assert_eq!(
        *app.world().resource::<GameScreen>(),
        GameScreen::Map,
        "Finishing Cutscene 301 on a World Map journey must return cleanly to Map"
    );
}

#[test]
fn killing_president_deactivates_normal_endings_fades_music_and_fires_cutscene_302() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, white_house_mission_index());
    let mut app = white_house_app(level);

    // Start Star Spangled Banner first so we verify FadeOutMusic (12).
    place_hero(&mut app, Vec2::new(42.0 * TILE, 8.0 * TILE));
    step_frame(&mut app);
    step_frame(&mut app);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::StarSpangledBanner
    );

    // Move near the President at (156, 8) and shoot him with a real player explosion/bullet.
    let pres_pos = app
        .world_mut()
        .query::<(&Transform, &Role)>()
        .iter(app.world())
        .find(|(_, r)| r.0 == (156, 8))
        .map(|(tf, _)| tf.translation.truncate())
        .expect("President must exist at Role((156, 8))");
    place_hero(&mut app, Vec2::new(152.0 * TILE, 8.0 * TILE));
    step_frame(&mut app);

    app.world_mut().write_message(Explosion {
        pos: pres_pos,
        radius: 32.0,
        damage: 10,
        ..default()
    });
    step_frame(&mut app);
    step_frame(&mut app);

    // President entity despawned -> `Dead President` Entity trigger fired!
    let pres_alive = app
        .world_mut()
        .query::<&Role>()
        .iter(app.world())
        .any(|r| r.0 == (156, 8));
    assert!(!pres_alive, "President must die when hit by player attack");

    let rt = app.world().resource::<TriggerRuntime>();
    assert!(
        !rt.enabled[3] && !rt.enabled[4],
        "Dead President must deactivate finalfinalcutscene1 (3) and finalfinalcutscene2 (4)"
    );
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "Dead President must trigger FadeOutMusic (12)"
    );
    assert!(
        app.world()
            .resource::<CampaignProgress>()
            .is_completed(white_house_mission_index()),
        "Dead President must fire SilentlyFinishWorldMapCampaign (28)"
    );

    // 2.0s later, Cutscene 302 (`KilledPresident`) begins!
    step_seconds(&mut app, 2.1);
    assert_eq!(
        app.world().resource::<BossCard>().id(),
        Some(302),
        "Dead President must start Cutscene 302 (KilledPresident) after 2.0s"
    );

    // Skipping after `skip_after` finishes the mission cleanly back to the Map.
    step_seconds(&mut app, 1.1);
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = true;
    step_frame(&mut app);
    app.world_mut()
        .resource_mut::<PlayerInput>()
        .fire_just_pressed = false;
    step_frame(&mut app);
    assert_eq!(*app.world().resource::<GameScreen>(), GameScreen::Map);
}
