//! End-to-end tests for Ukraine Mission 2 (`BunkerIslands`,
//! `WM_KazakhstanRainy(mouse)[1]` -> `level_bunker_islands`): `146x147` Forest
//! archipelago with 6 chained ziplines, a pilotable `MookMech`, 2 `WallOfGuns`
//! saw bunkers, a Rocket Tank, bouncy `Tyre` block (`FG 19`), 4 cages, 5
//! checkpoints, 2 suicide-bomber ambush triggers (`Charge1`/`Charge2`), and Satan.

use std::time::Duration;

use super::*;
use crate::InteractiveSprites;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::bosses::{MookMech, WallOfGunsTurret, spawn_interactive_and_bosses};
use crate::decor::prefabs;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, PureEvil, Rescue, spawn_doodads};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::grade::{Grade, Lut};
use crate::level::{BiomeTheme, CAMPAIGN_MISSIONS, TriggerActionDef, load_mission_level};
use crate::terrain::{TYRE, TerrainDirty, TerrainGrid, TerrainHealth, update_block_collapse};
use crate::weather::{Sky, Weather};
use crate::ziplines::Ziplines;

fn bunker_islands_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_bunker_islands")
        .expect("level_bunker_islands must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_bunker_islands_loads_forest_archipelago_ziplines_mech_and_ambushes() {
    let root = local_assets_dir();
    let idx = bunker_islands_index();
    let level = load_mission_level(&root, idx);
    assert_eq!((level.width, level.height), (146, 147));
    assert_eq!(level.biome_theme(), BiomeTheme::Forest);
    assert_eq!(level.meta.weather, 1, "WeatherType.NoChange -> Forest Day");
    assert_eq!(level.meta.ambience, 1, "silent start ambience");
    assert_eq!(level.meta.spawn_mode, 0, "HeroSpawnMode::Default");
    assert_eq!(level.meta.bloom, Some((0.1922, 1.185)));
    assert!(level.meta.ammo_crates);

    let weather = Weather::new(level.biome_theme(), &level.meta);
    assert_eq!(weather.sky, Some(Sky::Day));
    assert_eq!(
        weather.world_look(),
        Some(Grade::of_layer(
            Lut::Chernobyl,
            Lut::Chernobyl,
            1.0,
            Vec3::ONE
        ))
    );

    let grid = TerrainGrid::from_level(&level);
    assert_eq!(grid.raw(38, 25), TYRE, "Tyre block (FG 19) at (38, 25)");

    for d in level
        .doodads
        .iter()
        .filter(|d| matches!(d.dtype, 11 | 12 | 28 | 40 | 50))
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

    // Both suicide-bomber ambush triggers (`Charge1` & `Charge2`) are present.
    assert_eq!(level.triggers.len(), 2);
    assert!(level.triggers.iter().all(|tr| {
        tr.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::SpawnMooks {
                    suicide_mooks: 2,
                    alert: true,
                    ..
                }
            )
        })
    }));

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
        6,
        "6 chained ziplines"
    );
    assert_eq!(world.query::<&MookMech>().iter(world).count(), 1);
    assert_eq!(world.query::<&WallOfGunsTurret>().iter(world).count(), 2);
    assert_eq!(
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::Bazooka)
            .count(),
        2
    );
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 4);
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
}

/// Regression: `BunkerIslands` has stacked wide crates whose initial settle
/// triggers `drop_wide_crate` -> `crush_terrain_cell` on the crate underneath,
/// which used to invalidate the caller's `grid.crates` index and panic on
/// `swap_remove`.
#[test]
fn bunker_islands_initial_block_collapse_never_panics_on_stacked_crates() {
    let root = local_assets_dir();
    let level = load_mission_level(&root, bunker_islands_index());
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
    app.insert_resource(time);
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);
    app.insert_resource(TerrainDirty::default());
    app.add_systems(Update, update_block_collapse);

    for _ in 0..120 {
        app.update();
    }
}
