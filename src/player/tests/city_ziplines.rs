//! End-to-end tests for Hong Kong Mission 4 (`Ziplines`,
//! `WM_City1(mouse)[3]` -> `level_city_ziplines`), `MusicType.Silence`, and
//! `BossPulseType.Mech` ominous music cues.

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, tests::silent_bank, update_music};
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::extraction::ExtractionState;
use crate::flow::MissionFail;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, LevelMeta, TriggerActionDef, load_mission_level,
};
use crate::terrain::TerrainGrid;
use crate::triggers::LevelCue;
use crate::vehicles::gun_placement::MookGunplacement;

fn city_ziplines_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_city_ziplines")
        .expect("level_city_ziplines must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_city_ziplines_loads_and_spawns_gun_placements_explosive_crates_and_triggers() {
    let idx = city_ziplines_index();
    let level = load_mission_level(&local_assets_dir(), idx);
    assert_eq!((level.width, level.height), (212, 118));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.ambience, 4);
    assert_eq!(
        level.meta.music, 9,
        "Ziplines starts with MusicType.Silence"
    );
    assert!(level.meta.ammo_crates);

    let grid = TerrainGrid::from_level(&level);
    let explosive_crates: Vec<(usize, usize)> = grid
        .crates
        .iter()
        .filter(|w| w.is_explosive())
        .map(|w| (w.col, w.row))
        .collect();
    assert_eq!(
        explosive_crates,
        vec![(26, 39), (102, 19)],
        "Ziplines has 2 Doodad Small Crate 3 Explosives"
    );

    let has_mech_pulse = level.triggers.iter().any(|t| {
        t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 17,
                    cutscene: 1,
                    ..
                }
            )
        })
    });
    assert!(
        has_mech_pulse,
        "Ominous/Silence triggers emit MechPulse cue"
    );
    let has_burning_weather = level.triggers.iter().any(|t| {
        t.actions
            .iter()
            .any(|a| matches!(a, TriggerActionDef::Weather { weather: 4, .. }))
    });
    assert!(has_burning_weather, "Ominous trigger shifts sky to Burning");

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::load(&local_assets_dir(), &mut images);
    let terrain = L1TerrainSprites::load(&local_assets_dir(), &mut images);
    let mut app = App::new();
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    let gps = world.query::<&MookGunplacement>().iter(world).count();
    assert_eq!(gps, 3, "Ziplines has 3 MookGunplacements");
    let grenadiers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::Grenadier)
        .count();
    assert_eq!(grenadiers, 1, "1 MookGrenadier near exit");
    let scouts = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::Scout)
        .count();
    assert_eq!(scouts, 1, "1 Scout at (138, 16)");
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 5);
}

#[test]
fn silence_music_starts_quiet_and_ominous_cue_switches_to_mech_pulse() {
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .insert_resource(silent_bank())
        .init_resource::<MusicState>()
        .init_resource::<MissionFail>()
        .init_resource::<ExtractionState>()
        .insert_resource(LevelData {
            meta: LevelMeta {
                music: 9, // MusicType.Silence
                ..default()
            },
            ..default()
        })
        .add_message::<LevelCue>()
        .add_systems(Update, update_music);

    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Silent,
        "level with MusicType.Silence starts quiet"
    );

    app.world_mut().write_message(LevelCue { kind: 17, arg: 1 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::MechPulse,
        "LevelEvent(17, 1) starts BossPulseType.Mech ominous track"
    );

    app.world_mut().write_message(LevelCue { kind: 12, arg: 0 });
    app.update();
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "LevelEvent(12, 0) fades out music"
    );
}
