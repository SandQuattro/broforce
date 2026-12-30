//! E2E verification for Wave B Part 1:
//! - All 4 Muscle Temple World Map territories (`chinaEastTerrainMuscle`,
//!   `australiaTerrainMuscle`, `afghanistanTerrainMuscle`, `chileTerrainMuscle`),
//!   unlock gating (`HeroType(13)` Indiana Brones, `RequiredPickup(1)` Ammo,
//!   Ironbro exclusion), `is_secret = true`, and `TurnCount` invariance.
//! - `BiomeTheme::Desert` (`LevelTheme.Desert = 6`) assets, terrain tiles,
//!   LUT/ambience, and music (`MusicTrack::Desert`, `MusicTrack::MuscleTemplePulse`).
//! - Muscle Temples 1 & 2 (`level_temple1`, `level_temple2_oasis`,
//!   `level_temple2_flex`) loading, spawning, triggers, `Vehicle(8)` Rhino Cannon
//!   Tank, `AmmoCrate(8)` Perk Crate entity trigger, `Agents(99, 1)` +
//!   `SpawnMooks(mooks=202)`, `Mook(14/15)` JetpackBazooka & Snake, `Doodad80(29)`
//!   `WaterPool`, `TutorialObject(22)`, and Desert braziers.
//! - Cutscenes `270` (`CutsceneGoldenFlex`) and `271` (`CutsceneInvincibleFlex`).

use super::*;
use crate::assets::boss_cutscenes::BOSS_CUTSCENES;
use crate::assets::world_map::{TERRITORIES, TerritoryDef};
use crate::assets::{L1Background, L1TerrainSprites, hero_type_to_bro_id, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, tests::silent_bank, update_music};
use crate::blood_pool::{Blood, Fluid};
use crate::boss_cutscene::Visual;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, PureEvil, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::hell_temple::Brazier;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, LevelMeta, Territory, TriggerActionDef, TriggerKind,
    load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::ParallaxCamera;
use crate::save::CampaignProgress;
use crate::terrain::{
    CellDamageResult, OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth,
    damage_terrain_cell,
};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vehicles::tanks::{MookTank, TankKind};
use crate::vfx::VfxEvent;
use crate::weather::{Ambience, Sky, Weather};
use crate::world_map::progress::{State, is_covert, music, next_mission, state_with, turn};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn territory_def(territory: Territory) -> &'static TerritoryDef {
    TERRITORIES
        .iter()
        .find(|def| def.territory == territory)
        .unwrap_or_else(|| panic!("{territory:?} must exist in world_map::TERRITORIES"))
}

fn liberate(progress: &mut CampaignProgress, territory: Territory) {
    while let Some(idx) = next_mission(territory, progress) {
        progress.mark_completed(idx);
    }
}

#[test]
fn muscle_temple_territories_metadata_gating_and_turn_invariance() {
    let indiana_bro_id = hero_type_to_bro_id(13).expect("HeroType(13) = Indiana Brones");
    assert_eq!(indiana_bro_id, 12);

    let expected = [
        (
            Territory::MuscleTemple1,
            "muscletemple1",
            5,
            12,
            BiomeTheme::Desert,
        ),
        (
            Territory::MuscleTemple2,
            "muscletemple2",
            6,
            11,
            BiomeTheme::Desert,
        ),
        (
            Territory::MuscleTemple3,
            "muscletemple3",
            8,
            10,
            BiomeTheme::Desert,
        ),
        (
            Territory::MuscleTemple4,
            "muscletemple4",
            11,
            11,
            BiomeTheme::Desert,
        ),
    ];
    for (territory, id, req_turn, unlocked_pickup, theme) in expected {
        let def = territory_def(territory);
        assert_eq!(def.id, id);
        assert_eq!(def.turn, req_turn);
        assert_eq!(def.required_hero, Some(13));
        assert_eq!(def.required_pickup, 1);
        assert_eq!(def.unlocked_pickup, unlocked_pickup);
        assert!(def.is_secret, "{territory:?} must be marked is_secret");
        assert!(
            is_covert(def),
            "{territory:?} must be excluded from TurnCount"
        );
        assert_eq!(def.territory.theme(), theme);
    }

    // World map music layer over a Desert territory uses `"desert"`.
    assert_eq!(music(State::Terrorists, BiomeTheme::Desert), "desert");
    assert_eq!(music(State::Liberated, BiomeTheme::Desert), "worldmap");

    // Advance story to turn 6 (Vietnam, Cambodia, Indonesia, HongKong, India, Philippines).
    let mut progress = CampaignProgress::default();
    for t in [
        Territory::Vietnam,
        Territory::Cambodia,
        Territory::Indonesia,
        Territory::HongKong,
        Territory::India,
        Territory::Philippines,
    ] {
        liberate(&mut progress, t);
    }
    assert_eq!(turn(&progress), 6);

    let t1 = territory_def(Territory::MuscleTemple1);
    let t2 = territory_def(Territory::MuscleTemple2);
    let t3 = territory_def(Territory::MuscleTemple3);
    let t4 = territory_def(Territory::MuscleTemple4);

    // Locked without Indiana Brones or without Ammo pickup (`CovertAmmo`).
    assert_eq!(state_with(t1, &progress, Some(&[]), false), State::Empty);
    assert_eq!(
        state_with(t1, &progress, Some(&[indiana_bro_id]), false),
        State::Empty
    );

    // Liberating CovertAmmo unlocks pickup 1 (`Ammo`), opening Temples 1 & 2 (but not Ironbro).
    liberate(&mut progress, Territory::CovertAmmo);
    assert_eq!(
        turn(&progress),
        6,
        "CovertAmmo must not increment TurnCount"
    );
    assert_eq!(
        state_with(t1, &progress, Some(&[indiana_bro_id]), false),
        State::Terrorists
    );
    assert_eq!(
        state_with(t2, &progress, Some(&[indiana_bro_id]), false),
        State::Terrorists
    );
    assert_eq!(
        state_with(t1, &progress, Some(&[indiana_bro_id]), true),
        State::Empty,
        "Muscle Temples stay hidden in Ironbro mode"
    );
    // Temples 3 & 4 stay Empty until their missions are added and turn reaches 8/11.
    assert_eq!(
        state_with(t3, &progress, Some(&[indiana_bro_id]), false),
        State::Empty
    );
    assert_eq!(
        state_with(t4, &progress, Some(&[indiana_bro_id]), false),
        State::Empty
    );

    // Liberating Muscle Temples 1 & 2 does NOT advance story TurnCount.
    liberate(&mut progress, Territory::MuscleTemple1);
    liberate(&mut progress, Territory::MuscleTemple2);
    assert_eq!(
        state_with(t1, &progress, Some(&[indiana_bro_id]), false),
        State::Liberated
    );
    assert_eq!(
        state_with(t2, &progress, Some(&[indiana_bro_id]), false),
        State::Liberated
    );
    assert_eq!(
        turn(&progress),
        6,
        "Liberating Muscle Temples must not increment TurnCount"
    );
}

#[test]
fn desert_biome_weather_lut_ambience_and_music() {
    assert_eq!(BiomeTheme::from_raw(6), BiomeTheme::Desert);
    assert_eq!(BiomeTheme::Desert.slug(), "desert");

    // ColorShiftController has null Desert LUTs -> Sky::at_start is None; AmbienceType.Desert = 12.
    assert_eq!(Sky::at_start(BiomeTheme::Desert, 1), None);
    let meta = LevelMeta {
        theme: 6,
        weather: 1,
        ambience: 12,
        ..default()
    };
    let weather = Weather::new(BiomeTheme::Desert, &meta);
    assert_eq!(weather.sky, None);
    assert_eq!(weather.ambience, Some(Ambience::Desert));

    // Switching rain off after rain restores Ambience::of(Desert) -> Ambience::Desert.
    let mut rainy = Weather::new(
        BiomeTheme::Desert,
        &LevelMeta {
            theme: 6,
            weather: 6,
            ambience: 9,
            ..default()
        },
    );
    rainy.change(0, 2, 0);
    assert_eq!(rainy.ambience, Some(Ambience::HeavyRain));
    rainy.change(0, 4, 0);
    assert_eq!(rainy.ambience, Some(Ambience::Desert));

    // MusicTrack::Desert on Desert levels and MusicTrack::MuscleTemplePulse on LevelEvent(17, 16).
    let root = local_assets_dir();
    let lvl = load_mission_level(&root, mission_index("level_temple1"));
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_message::<LevelCue>();
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(MusicState::default());
    app.insert_resource(silent_bank());
    app.insert_resource(lvl);
    app.insert_resource(ExtractionState::default());
    app.insert_resource(MissionFail::default());
    app.add_systems(Update, update_music);
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Desert
    );

    app.world_mut()
        .write_message(LevelCue { kind: 17, arg: 16 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::MuscleTemplePulse
    );
}

#[test]
fn muscle_temple_1_and_2_levels_load_spawn_and_run_mechanics() {
    let root = local_assets_dir();
    let l1 = load_mission_level(&root, mission_index("level_temple1"));
    let l2_oasis = load_mission_level(&root, mission_index("level_temple2_oasis"));
    let l2_flex = load_mission_level(&root, mission_index("level_temple2_flex"));

    // Dimensions, theme, Indiana Brones forced roster (`HeroType(13)`), and spawn modes.
    assert_eq!((l1.width, l1.height), (256, 32));
    assert_eq!(l1.biome_theme(), BiomeTheme::Desert);
    assert_eq!(l1.meta.forced_bros(), &[13]);
    assert!(l1.meta.only_triggers_win);

    assert_eq!((l2_oasis.width, l2_oasis.height), (121, 40));
    assert_eq!(l2_oasis.biome_theme(), BiomeTheme::Desert);
    assert_eq!(l2_oasis.meta.music, 10);
    assert_eq!(l2_oasis.meta.forced_bros(), &[13]);

    assert_eq!((l2_flex.width, l2_flex.height), (206, 40));
    assert_eq!(l2_flex.biome_theme(), BiomeTheme::Desert);
    assert_eq!(l2_flex.meta.spawn_mode, 4);
    assert_eq!(l2_flex.meta.forced_bros(), &[13]);
    assert!(l2_flex.meta.only_triggers_win);

    // Desert backdrop manifest loads sky, parallax, fogs, and trees.
    let mut images = Assets::<Image>::default();
    let bg = L1Background::load_for_level(&root, &l1, &mut images);
    assert!(bg.sky.is_some(), "Desert sky must load");
    assert!(!bg.parallax1.is_empty());
    assert!(bg.by_name.contains_key("fog_102_6"));
    assert!(bg.by_name.contains_key("fog_102_7"));

    // End Level triggers queue Cutscene 270 (Temple 1) and Cutscene 271 (Temple 2 Flex).
    assert!(l1.triggers.iter().any(|t| {
        t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 2,
                    cutscene: 270,
                    ..
                }
            )
        })
    }));
    assert!(l2_flex.triggers.iter().any(|t| {
        t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 2,
                    cutscene: 271,
                    ..
                }
            )
        })
    }));

    // Verify Temple 1 spawning & Entity trigger on `AmmoCrate(8)` at (240, 5).
    let mut app1 = spawn_level_app(l1);
    let snakes = app1
        .world_mut()
        .query::<&MookExtra>()
        .iter(app1.world())
        .filter(|e| e.kind == MookKind::Snake)
        .count();
    assert_eq!(snakes, 10, "MuscleTemple_1 must spawn 10 Desert snakes");
    let generals = app1
        .world_mut()
        .query::<&PureEvil>()
        .iter(app1.world())
        .count();
    assert_eq!(generals, 1, "MuscleTemple_1 must spawn 1 MookGeneral");
    let braziers = app1
        .world_mut()
        .query::<&Brazier>()
        .iter(app1.world())
        .count();
    assert_eq!(braziers, 7, "MuscleTemple_1 must spawn 7 Desert braziers");
    // Perk crate at (240, 7) is solid wood/ammo crate block (`18`) and triggers T4 when broken.
    assert_eq!(app1.world().resource::<TerrainGrid>().raw(240, 7), 18);
    app1.update();
    let res = app1
        .world_mut()
        .resource_scope(|world, mut grid: Mut<TerrainGrid>| {
            let mut hp = world.resource_mut::<TerrainHealth>();
            damage_terrain_cell(&mut grid, &mut hp, 240, 7, 20)
        });
    assert_eq!(res, CellDamageResult::Destroyed(18));
    app1.update();
    let crate_trig = app1
        .world()
        .resource::<LevelData>()
        .triggers
        .iter()
        .position(|t| matches!(&t.kind, TriggerKind::Entity(cells) if cells.contains(&(240, 7))))
        .expect("MuscleTemple_1 must have Entity trigger for Crate at (240, 7)");
    assert!(
        app1.world().resource::<TriggerRuntime>().fired[crate_trig],
        "Destroying AmmoCrate(8) at (240, 7) must fire the Helicopter Entity trigger"
    );

    // Verify Temple 2 Oasis spawning: Rhino Cannon Tank, JetpackBazookas, Agents, WaterPool.
    let mut app2 = spawn_level_app(l2_oasis);
    let tanks: Vec<TankKind> = app2
        .world_mut()
        .query::<&MookTank>()
        .iter(app2.world())
        .map(|t| t.kind)
        .collect();
    assert_eq!(tanks, vec![TankKind::Cannon]);
    let jetpack_bazookas = app2
        .world_mut()
        .query::<&MookExtra>()
        .iter(app2.world())
        .filter(|e| e.kind == MookKind::JetpackBazooka)
        .count();
    assert_eq!(jetpack_bazookas, 3);
    let agents = app2
        .world_mut()
        .query::<&MookExtra>()
        .iter(app2.world())
        .filter(|e| e.kind == MookKind::Agent)
        .count();
    assert_eq!(agents, 2, "Oasis must spawn 2 Agents(99, 1)");
    let water_pieces = app2
        .world_mut()
        .query::<&Blood>()
        .iter(app2.world())
        .filter(|b| b.fluid == Fluid::Water)
        .count();
    assert_eq!(water_pieces, 40, "10 WaterPool doodads × 4 strips = 40");

    // Killing one Agent fires T2 (`SpawnMooks mooks=202`) -> spawns 2 Agents (not 202 mooks!).
    app2.update();
    for (mut mook, ex) in app2
        .world_mut()
        .query::<(&mut Mook, &MookExtra)>()
        .iter_mut(app2.world_mut())
    {
        if ex.kind == MookKind::Agent {
            mook.alive = false;
            break;
        }
    }
    app2.update();
    let total_agents = app2
        .world_mut()
        .query::<&MookExtra>()
        .iter(app2.world())
        .filter(|e| e.kind == MookKind::Agent)
        .count();
    assert_eq!(
        total_agents, 4,
        "SpawnMooks(mooks=202) must spawn 2 reinforcement Agents (2 initial + 2 reinforcements)"
    );
}

fn spawn_level_app(level: LevelData) -> App {
    let root = local_assets_dir();
    let grid = TerrainGrid::from_level(&level);
    let health = TerrainHealth::from_grid(&grid);
    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);

    let mut app = bro_app(12);
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(ExtractionState::default());
    app.insert_resource(MissionFail::default());
    app.insert_resource(OneWayPlatforms::default());
    app.insert_resource(TerrainDirty::default());
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(health);
    app.insert_resource(sprites);
    app.insert_resource(terrain);
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<WreckBlast>();
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(320.0, 160.0, 0.0),
        Camera::default(),
    ));
    app.add_systems(
        Startup,
        (
            |mut commands: Commands,
             sprites: Res<DoodadSprites>,
             terrain: Res<L1TerrainSprites>,
             grid: Res<TerrainGrid>,
             level: Res<LevelData>| {
                spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
                spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
            },
        ),
    );
    app.add_systems(Update, update_triggers);
    app.update();
    app
}

#[test]
fn muscle_temple_cutscenes_270_and_271_extracted() {
    let root = local_assets_dir();
    for (id, expected_name) in [(270, "Golden Flex"), (271, "Invincible Flex")] {
        let cs = BOSS_CUTSCENES
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("Cutscene {id} ({expected_name}) must be extracted"));
        assert!(cs.finish_mission, "Cutscene {id} must finish mission");
        assert!(cs.hold_at > 1.0, "Cutscene {id} must have hold_at > 1s");
        assert!(
            !cs.nodes.is_empty(),
            "Cutscene {id} must have sprite/text nodes"
        );
        assert!(!cs.sounds.is_empty(), "Cutscene {id} must have sound cues");
        for node in cs.nodes {
            match &node.visual {
                Visual::Sprite(s) => {
                    assert!(
                        root.join(s.image).exists(),
                        "Missing cutscene {id} sprite file: {}",
                        s.image
                    );
                }
                Visual::Title(t) => {
                    assert!(
                        root.join(t.image).exists(),
                        "Missing cutscene {id} title file: {}",
                        t.image
                    );
                }
                Visual::Flag(f) => {
                    assert!(root.join(f.image).exists());
                }
                Visual::Lightning(_) | Visual::None => {}
            }
        }
        for sound in cs.sounds {
            assert!(
                root.join(sound.clip).exists(),
                "Missing cutscene {id} audio file: {}",
                sound.clip
            );
        }
    }
}
