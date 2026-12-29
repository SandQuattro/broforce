//! End-to-end tests for Hong Kong Mission 3 (`CityDemo`,
//! `WM_City1(mouse)[2]` -> `level_city_demo`) and `Doodad Small Crate 3 Explosives`.

use super::*;
use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::doodads::{
    DoodadSprites, EnemyBullet, Mook, MookExtra, MookKind, PureEvil, Rescue, WildBullet,
    spawn_doodads, spawn_mook_entity, update_enemy_bullets, update_explosive_crates,
    update_falling_blocks,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, Doodad, LevelData, LevelMeta, load_mission_level,
};
use crate::terrain::{
    EXPLOSIVE_CRATE, TerrainDirty, TerrainGrid, TerrainHealth, damage_terrain_cell,
    update_block_collapse,
};
use crate::vehicles::gun_placement::MookGunplacement;
use crate::vehicles::motorbike::MotorBike;
use crate::vehicles::tanks::{MookTank, TankKind};

fn city_demo_index() -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == "level_city_demo")
        .expect("level_city_demo must be registered in CAMPAIGN_MISSIONS")
}

#[test]
fn level_city_demo_loads_and_spawns_vehicles_gun_placement_grenadiers_and_explosive_crates() {
    let idx = city_demo_index();
    let level = load_mission_level(&local_assets_dir(), idx);
    assert_eq!((level.width, level.height), (232, 44));
    assert_eq!(level.biome_theme(), BiomeTheme::City);
    assert_eq!(level.meta.weather, 2);
    assert_eq!(level.meta.ambience, 1);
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
        vec![(52, 21), (173, 21)],
        "CityDemo has 2 Doodad Small Crate 3 Explosives"
    );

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
    let grenadiers = world
        .query::<&MookExtra>()
        .iter(world)
        .filter(|ex| ex.kind == MookKind::Grenadier)
        .count();
    assert_eq!(grenadiers, 5, "CityDemo has 5 MookGrenadiers");

    let gps: Vec<Vec2> = world
        .query_filtered::<&Transform, With<MookGunplacement>>()
        .iter(world)
        .map(MookGunplacement::feet)
        .collect();
    assert_eq!(gps.len(), 1, "one MookGunplacement at (75, 13)");
    assert!((gps[0].x - 75.0 * 16.0).abs() < 1.0);

    let tanks: Vec<TankKind> = world
        .query::<&MookTank>()
        .iter(world)
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        tanks,
        vec![TankKind::Rocket],
        "one Rocket Tank at (128, 13)"
    );

    let bikes = world.query::<&MotorBike>().iter(world).count();
    assert_eq!(bikes, 2, "two MotorBikes");
    assert_eq!(world.query::<&PureEvil>().iter(world).count(), 1);
    assert_eq!(world.query::<&Rescue>().iter(world).count(), 6);
}

fn explosive_crate_app(crate_row: usize) -> App {
    let mut raw = vec![vec![0u8; 24]; 16];
    raw[0].fill(2);
    // Support floor under crate if elevated.
    if crate_row > 1 {
        raw[crate_row - 1][10] = 1;
        raw[crate_row - 1][11] = 1;
    }
    let level = LevelData {
        width: 24,
        height: 16,
        meta: LevelMeta {
            theme: 1, // City
            ..default()
        },
        raw_terrain: raw,
        raw_back: vec![vec![0u8; 24]; 16],
        doodads: vec![Doodad {
            x: 10,
            y: crate_row as i32,
            dtype: 46,
            variation: 5, // Doodad Small Crate 3 Explosives in City
        }],
        ..default()
    };
    let grid = TerrainGrid::from_level(&level);
    let hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default())
        .insert_resource(grid)
        .insert_resource(hp)
        .insert_resource(TerrainDirty(false))
        .init_resource::<DoodadSprites>()
        .add_message::<Sfx>()
        .add_message::<crate::vfx::VfxEvent>()
        .add_message::<Explosion>()
        .add_message::<EnemyExplosion>()
        .add_message::<crate::hearing::Whisper>()
        .add_systems(
            Update,
            (
                |mut t: ResMut<Time>| {
                    t.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                },
                update_block_collapse,
                update_falling_blocks,
                update_explosive_crates,
                update_enemy_bullets,
            )
                .chain(),
        );
    app
}

#[test]
fn explosive_crate_flashes_sprays_26_wild_rounds_and_detonates_both_cells() {
    let mut app = explosive_crate_app(2);
    // Verify City variation 5 mapped to EXPLOSIVE_CRATE with 13 HP.
    {
        let grid = app.world().resource::<TerrainGrid>();
        assert_eq!(grid.crates.len(), 1);
        assert_eq!(grid.crates[0].look, EXPLOSIVE_CRATE);
        assert_eq!(grid.crates[0].hp(), 13);
    }

    // Chip the crate with 1 damage -> starts cooking & flashing.
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, 10, 2, 1);
        });
    assert!(
        app.world()
            .resource::<TerrainGrid>()
            .cooking_crates
            .contains_key(&0),
        "damage must ignite explosive crate"
    );

    // Step ~0.5s: still intact, flashing active, no shots yet (< 1.33s).
    let mut saw_flash = false;
    for _ in 0..30 {
        app.update();
        saw_flash |= app
            .world()
            .resource::<TerrainGrid>()
            .is_explosive_crate_flashing(0);
    }
    assert!(saw_flash, "cooking crate must flash");
    assert_eq!(
        app.world().resource::<TerrainGrid>().crates.len(),
        1,
        "crate stays intact while cooking"
    );

    // Step past 1.33s through all 26 wild rounds (~2.2s more = ~135 frames).
    let mut saw_wild_bullets = 0usize;
    for _ in 0..190 {
        app.update();
        saw_wild_bullets = saw_wild_bullets.max(
            app.world_mut()
                .query::<&WildBullet>()
                .iter(app.world())
                .count(),
        );
    }
    assert!(
        saw_wild_bullets >= 1,
        "cooking crate must spray WildBullet rounds"
    );
    let grid = app.world().resource::<TerrainGrid>();
    assert!(
        grid.crates.is_empty(),
        "crate self-destructs after firing all 26 rounds"
    );
    assert_eq!(
        grid.cells[1][10], 0,
        "final dual-cell explosion must blast dirt beneath crate"
    );
    assert_eq!(
        grid.cells[1][11], 0,
        "final dual-cell explosion must blast dirt beneath right half too"
    );
}

#[test]
fn explosive_crate_bounces_on_land_and_ignites_without_shattering() {
    let mut app = explosive_crate_app(7);
    // Destroy both supporting dirt cells below row 7 so the explosive crate falls.
    app.world_mut()
        .resource_scope(|world, mut health: Mut<TerrainHealth>| {
            let mut grid = world.resource_mut::<TerrainGrid>();
            damage_terrain_cell(&mut grid, &mut health, 10, 6, 99);
            damage_terrain_cell(&mut grid, &mut health, 11, 6, 99);
        });
    for _ in 0..70 {
        app.update();
    }
    let grid = app.world().resource::<TerrainGrid>();
    assert!(
        grid.cooking_crates.contains_key(&0),
        "bouncing explosive crate must ignite on impact"
    );
    assert!(
        !grid.collapsed_doodads.contains(&0),
        "explosive crate must not collapse on land like a normal small crate"
    );
}

#[test]
fn wild_bullet_hurts_both_hero_and_mooks() {
    let mut app = explosive_crate_app(1);
    let sprites = DoodadSprites::default();
    let mook = spawn_mook_entity(
        &mut app.world_mut().commands(),
        &sprites,
        Vec2::new(64.0, 8.0),
        MookKind::Regular,
        false,
        false,
    );
    let hero = app
        .world_mut()
        .spawn((
            Player::standing(Vec2::new(128.0, 8.0)),
            PlayerIntro { pending: false },
            PlayerLife::default(),
            crate::player::parachute::Parachute::default(),
            Transform::from_xyz(128.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ))
        .id();
    // Spawn two wild bullets aimed right at the mook and the hero.
    app.world_mut().spawn((
        EnemyBullet {
            vel: Vec2::new(-400.0, 0.0),
            life: 0.23,
        },
        WildBullet(3),
        Transform::from_xyz(72.0, 16.0, 0.0),
    ));
    app.world_mut().spawn((
        EnemyBullet {
            vel: Vec2::new(400.0, 0.0),
            life: 0.23,
        },
        WildBullet(3),
        Transform::from_xyz(120.0, 16.0, 0.0),
    ));
    app.world_mut().flush();

    app.update();
    app.update();

    let mook_dead = app.world().get::<Mook>(mook).is_none_or(|m| !m.alive);
    assert!(mook_dead, "WildBullet must hurt mooks too");
    assert!(
        app.world().get::<PlayerLife>(hero).unwrap().dead,
        "WildBullet must hurt hero too"
    );
}
