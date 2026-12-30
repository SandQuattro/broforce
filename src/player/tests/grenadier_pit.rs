//! End-to-end tests for South Korea Mission 3 (`Grenadier Pit`,
//! `WM_City2(mouse)[2]` -> `level_grenadier_pit`): `47x180` vertical DampCave
//! City descent with `HeroSpawnMode::Helicopter`, 12 `MookGrenadier`s, 3
//! `MookSuicideBig`s, 2 pilotable `MookMech`s, spikes, minefields & boulders.

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::{MookMech, spawn_interactive_and_bosses};
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, load_mission_level};
use crate::spikes::Spikes;
use crate::terrain::TerrainGrid;
use crate::weather::Weather;
use crate::ziplines::Ziplines;

fn grenadier_pit_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_grenadier_pit")
        .expect("level_grenadier_pit must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_grenadier_pit_loads_vertical_descent_and_spawns_traps_mechs_and_grenadiers() {
    let root = local_assets_dir();
    let idx = grenadier_pit_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (47, 180));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 7, "WeatherType.DampCave");
    assert_eq!(level.meta.spawn_mode, 2, "HeroSpawnMode::Helicopter");
    assert_eq!(level.spawn_tile, (5, 127));
    assert_eq!(level.meta.bloom, Some((0.4939, 1.0)));
    assert!(level.meta.ammo_crates);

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

    let grid = TerrainGrid::from_level(&level);
    assert!(grid.is_solid(38, 61), "Boulder at (38, 61)");
    assert!(grid.is_solid(22, 111), "Boulder at (22, 111)");

    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 28 | 40 | 76 | 85))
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
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Grenadier)
            .count(),
        12,
        "12 MookGrenadiers"
    );
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::SuicideBig)
            .count(),
        3,
        "3 MookSuicideBig bruisers"
    );
    assert_eq!(
        world.query::<&MookMech>().iter(world).count(),
        2,
        "2 pilotable MookMechs"
    );
    assert_eq!(
        world.query::<&Spikes>().iter(world).count(),
        25,
        "25 Spikes traps"
    );
    assert_eq!(world.resource::<Ziplines>().0.len(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
}
