//! End-to-end tests for South Korea Mission 1 (`Ziplines`,
//! `WM_City2(mouse)[0]` -> `level_korea_ziplines`), City `DampCave` weather
//! (`Preset_DampCave City` LUT + backdrops), `CheckTerrain` triggers, and
//! stage-ordered South Korea World Map progression.

use super::*;
use crate::InteractiveSprites;
use crate::alarms::AlarmTower;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::{Elevator, spawn_interactive_and_bosses};
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, Territory, TriggerKind, load_mission_level};
use crate::save::CampaignProgress;
use crate::terrain::TerrainGrid;
use crate::vehicles::blimp::Blimp;
use crate::vehicles::motorbike::MotorBike;
use crate::villagers::Captive;
use crate::weather::Weather;
use crate::world_map::progress::next_mission;
use crate::ziplines::Ziplines;

fn korea_ziplines_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_korea_ziplines")
        .expect("level_korea_ziplines must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_korea_ziplines_loads_damp_cave_city_and_spawns_all_mechanics() {
    let root = local_assets_dir();
    let idx = korea_ziplines_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (185, 88));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.ambience, 1);
    assert_eq!(level.meta.bloom, Some((0.5048, 1.0)));
    assert!(level.meta.ammo_crates);

    // City + DampCave resolves to Preset_DampCave City LUT and has extracted backdrops.
    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::DampCaveCity,
            Lut::DampCaveCity,
            1.0,
            Vec3::ONE
        ))
    );
    assert!(
        root.join("weather/city/damp_cave/sky_0.rgba").exists(),
        "City DampCave sky backdrop must be extracted"
    );
    assert!(
        root.join("weather/city/damp_cave/prop_6.rgba").exists(),
        "City DampCave prop backdrop must be extracted"
    );

    // CheckTerrain trigger at (150, 12) -> Collapse (148, 12).
    assert_eq!(level.triggers.len(), 1);
    assert_eq!(
        level.triggers[0].kind,
        TriggerKind::CheckTerrain {
            is_terrain_empty: true
        }
    );
    assert_eq!(level.triggers[0].bottom_left, (150, 12));
    assert_eq!(level.triggers[0].upper_right, (150, 12));

    let grid = TerrainGrid::from_level(&level);
    // TerrainRotators(1) at (131, 3) rotates the propane tank clockwise (-1 quarter turn).
    assert_eq!(grid.raw(131, 3), 17, "propane tank at (131, 3)");
    assert_eq!(
        grid.rolled.get(&(131, 3)).map(|r| r.turns),
        Some(-1),
        "TerrainRotators(var=1) rotates propane tank at (131, 3)"
    );
    // Explosive crate at (80, 30).
    assert!(
        grid.crates
            .iter()
            .any(|c| c.col == 80 && c.row == 30 && c.is_explosive()),
        "Doodad Small Crate 3 Explosives at (80, 30)"
    );

    // Every decor doodad variation is within bounds of its prefab table.
    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 28 | 40 | 51 | 53 | 76 | 77 | 85))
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
    let sprites = DoodadSprites::load(&root, &mut images);
    let terrain = L1TerrainSprites::load(&root, &mut images);
    let interactive = InteractiveSprites::load(&root, &mut images);
    let mut app = App::new();
    {
        let mut commands = app.world_mut().commands();
        spawn_doodads(&mut commands, &sprites, &terrain, &grid, &level);
        spawn_world_hazards_and_bosses(&mut commands, &sprites, None, &grid, &level);
        spawn_interactive_and_bosses(&mut commands, &interactive, &grid, &level);
    }
    app.world_mut().flush();

    let world = app.world_mut();
    assert_eq!(
        world.resource::<Ziplines>().0.len(),
        9,
        "18 zipline posts form 9 cables (3 pole + 6 washing lines)"
    );
    assert_eq!(world.query::<&Elevator>().iter(world).count(), 1);
    assert_eq!(world.query::<&Blimp>().iter(world).count(), 1);
    assert_eq!(world.query::<&MotorBike>().iter(world).count(), 1);
    assert_eq!(world.query::<&AlarmTower>().iter(world).count(), 1);
    assert_eq!(world.query::<&Captive>().iter(world).count(), 3);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 3);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Grenadier)
            .count(),
        2
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Bazooka)
            .count(),
        5
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Scout)
            .count(),
        2
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Dog)
            .count(),
        6
    );
}

#[test]
fn south_korea_world_map_plays_ziplines_before_sky_fortress_boss() {
    let ziplines = korea_ziplines_index();
    let big_suicide = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_big_suicide")
        .unwrap();
    let grenadier_pit = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_grenadier_pit")
        .unwrap();
    let quiet_city = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_quiet_city")
        .unwrap();
    let boss = CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_skyfortress")
        .unwrap();

    let mut progress = CampaignProgress::default();
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(ziplines),
        "South Korea Mission 1 (Seoul Ziplines) must play first"
    );
    progress.mark_completed(ziplines);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(big_suicide)
    );
    progress.mark_completed(big_suicide);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(grenadier_pit)
    );
    progress.mark_completed(grenadier_pit);
    assert_eq!(
        next_mission(Territory::SouthKorea, &progress),
        Some(quiet_city)
    );
    progress.mark_completed(quiet_city);
    assert_eq!(next_mission(Territory::SouthKorea, &progress), Some(boss));
    progress.mark_completed(boss);
    assert_eq!(next_mission(Territory::SouthKorea, &progress), None);
}
