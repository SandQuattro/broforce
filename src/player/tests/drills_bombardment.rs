//! End-to-end tests for India Mission 2 (`LevelDrillsBombardment`,
//! `WM_Bombardment(mouse)[1]` -> `level_drills_bombardment`) and
//! stage-ordered World Map progression for India (`3/3` missions).

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory, load_mission_level};
use crate::mook_doors::MookDoor;
use crate::save::CampaignProgress;
use crate::terrain::TerrainGrid;
use crate::vehicles::drill_carrier::DrillCarrier;
use crate::world_map::progress::next_mission;

fn drills_bombardment_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_drills_bombardment")
        .expect("level_drills_bombardment must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_drills_bombardment_loads_and_spawns_drills_doors_and_props() {
    let idx = drills_bombardment_index();
    let level = load_mission_level(&local_assets_dir(), idx);
    assert_eq!((level.width, level.height), (189, 44));
    assert_eq!(level.biome_theme(), BiomeTheme::BurningJungle);
    assert_eq!(level.meta.weather, 1);
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.bloom, Some((0.844, 1.0)));
    assert!(level.meta.ammo_crates);
    assert_eq!(level.triggers.len(), 10, "10 bombardment/paradrop triggers");

    let grid = TerrainGrid::from_level(&level);
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 13 | 40))
    {
        let (list, _) = prefabs(d.dtype, &grid).unwrap();
        assert!(
            d.variation < list.len() as i32,
            "decor {} {} at ({}, {}) exceeds table len {}",
            d.dtype,
            d.variation,
            d.x,
            d.y,
            list.len()
        );
    }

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
    assert_eq!(
        world.query::<&DrillCarrier>().iter(world).count(),
        4,
        "4 DrillCarriers"
    );
    assert_eq!(
        world.query::<&MookDoor>().iter(world).count(),
        3,
        "3 MookDoors"
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Scout)
            .count(),
        2,
        "2 Scouts"
    );
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
}

#[test]
fn india_world_map_plays_burning_then_drills_then_mammoth_boss() {
    let burning1 = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_burning1")
        .unwrap();
    let drills = drills_bombardment_index();
    let mammoth = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_mammoth")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(next_mission(Territory::India, &progress), Some(burning1));
    progress.mark_completed(burning1);
    assert_eq!(
        next_mission(Territory::India, &progress),
        Some(drills),
        "Mission 2 (Drills Bombardment) must come BEFORE the Mammoth Boss"
    );
    progress.mark_completed(drills);
    assert_eq!(next_mission(Territory::India, &progress), Some(mammoth));
    progress.mark_completed(mammoth);
    assert_eq!(next_mission(Territory::India, &progress), None);
}
