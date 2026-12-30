//! Headless e2e verification of:
//! - Hell Mission 7 (`Satan taunt Mouse No Souls` -> `level_hell_satan_taunt`, `WM_Hell[6]`, `216×73`, `stage: 6`)
//! - Hell Mission 9 (`Deep Throat Mouse` -> `level_hell_deep_throat`, `WM_Hell[8]`, `146×109`, `stage: 8`)
//! - Hell Mission 10 (`Gates - with souls` -> `level_hell_gates`, `WM_Hell[9]`, `200×88`, `stage: 9`)
//!
//! Covers `QuickTriggerHell (82)` variations `0, 10, 12, 13, 15`, `Camera Trap`
//! (`spawn_undead`, `spawn_boomer`, `spawn_satan`, vertical fireballs, `CallHellPortal`),
//! `Silence` + `Ominnouse` (`SatanChant`), `Blood Altar` triggers in `[8]` & `[9]`,
//! `HellTurrets (84, 0)`, `BoneTorch3` (`Doodad80` var `17`), `Fly Buzz Doodad` (`var 0`),
//! `CheckPointAirdrop` (`Doodad75` var `1`), `Boulder(63, 0)`, and `FlameMook` orders.

use std::time::Duration;

use bevy::prelude::*;

use crate::assets::{L1TerrainSprites, local_assets_dir};
use crate::audio::{MusicState, MusicTrack, Sfx, update_music};
use crate::boomer::vomit_at_hero;
use crate::corpse_cages::Fly;
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::{
    Checkpoint, DoodadSprites, MookExtra, MookKind, PureEvil, SatanAi, spawn_doodads, update_mooks,
    update_pure_evil,
};
use crate::enemies::spawn_world_hazards_and_bosses;
use crate::exit_portal::ExitPortal;
use crate::extraction::{ExtractionState, update_extraction};
use crate::fireballs::Fireball;
use crate::flow::MissionFail;
use crate::hell_air::Torch;
use crate::hell_temple::{ALTAR_BLOOD_REQUIRED, BloodAltar, CrushingWall, update_blood_altars};
use crate::input::PlayerInput;
use crate::level::{
    BiomeTheme, CAMPAIGN_MISSIONS, LevelData, Territory, TriggerActionDef, TriggerKind,
    load_mission_level,
};
use crate::menu::GameScreen;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, IDLE_FRAME_RATE, Player,
    PlayerIntro, PlayerLife, PlayerLives, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::scenes::{Acting, Order, Role};
use crate::soul_turret::SoulTurret;
use crate::terrain::{OneWayPlatforms, TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};
use crate::vfx::{CameraShake, VfxEvent};
use crate::warlock::{Lifted, Portal, run_portals};
use crate::weather::Weather;

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("{id} must be registered in CAMPAIGN_MISSIONS"))
}

fn spawn_test_hero(world: &mut World, feet: Vec2) -> Entity {
    world
        .spawn((
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Inherited,
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Player {
                spawn: feet,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        ))
        .id()
}

fn build_mission_app(mission_id: &str, hero_feet: Vec2) -> (App, Entity, Entity) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, mission_index(mission_id));
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(GameScreen::Playing);
    app.insert_resource(ActiveBroDef(crate::assets::bro_defs::BROS[0]));
    app.insert_resource(ActiveSpecialBuffs::default());
    app.insert_resource(PlayerInput::default());
    app.insert_resource(CameraShake::default());
    app.insert_resource(level.clone());
    app.insert_resource(grid.clone());
    app.insert_resource(terrain_hp);
    app.init_resource::<TerrainDirty>();
    app.init_resource::<OneWayPlatforms>();
    app.insert_resource(TriggerRuntime::default());
    app.insert_resource(CutsceneQueue::default());
    app.insert_resource(CutsceneState::default());
    app.insert_resource(ExtractionState::default());
    app.init_resource::<MissionFail>();
    app.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    app.insert_resource(PlayerLives(2));
    app.insert_resource(crate::audio::tests::silent_bank());
    app.init_resource::<MusicState>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.add_message::<LevelCue>();

    let mut images = Assets::<Image>::default();
    let sprites = DoodadSprites::default();
    let terrain_sprites = L1TerrainSprites::load(&root, &mut images);
    app.insert_resource(images);
    app.insert_resource(sprites.clone());

    let (hero, cam) = {
        let world = app.world_mut();
        spawn_doodads(
            &mut world.commands(),
            &sprites,
            &terrain_sprites,
            &grid,
            &level,
        );
        spawn_world_hazards_and_bosses(&mut world.commands(), &sprites, None, &grid, &level);
        let hero = spawn_test_hero(world, hero_feet);
        let cam = world
            .spawn((
                ParallaxCamera,
                Projection::Orthographic(OrthographicProjection::default_2d()),
                Transform::from_xyz(hero_feet.x, hero_feet.y + 40.0, 0.0),
            ))
            .id();
        (hero, cam)
    };
    app.world_mut().flush();

    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f32(1.0 / 30.0));
            },
            update_blood_altars,
            update_triggers,
            run_portals,
            update_pure_evil,
            update_mooks,
            vomit_at_hero,
            update_extraction,
            update_music,
        )
            .chain(),
    );

    (app, hero, cam)
}

fn step(app: &mut App, frames: usize) {
    for _ in 0..frames {
        app.update();
    }
}

fn move_hero_and_cam(app: &mut App, hero: Entity, cam: Entity, feet: Vec2) {
    {
        let mut tf = app.world_mut().get_mut::<Transform>(hero).unwrap();
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + SPRITE_OFFSET_Y;
    }
    {
        let mut tf = app.world_mut().get_mut::<Transform>(cam).unwrap();
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + 40.0;
    }
}

fn feed_altar(app: &mut App, cell: (i32, i32), amount: u32) {
    for _ in 0..amount {
        app.world_mut().write_message(VfxEvent::StainBlock {
            cell: (cell.0, cell.1 + 1),
            side: crate::stains::Side::Top,
            kind: MookKind::Regular,
            fully: false,
            drop: None,
        });
    }
}

#[test]
fn hell_missions_7_9_10_catalog_ordering_and_inventory() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_satan_taunt.full").exists() {
        return;
    }
    let hell_stages: Vec<(&str, u8)> = {
        let mut v: Vec<_> = CAMPAIGN_MISSIONS
            .iter()
            .filter(|m| m.territory == Territory::America)
            .map(|m| (m.id, m.stage))
            .collect();
        v.sort_by_key(|&(_, s)| s);
        v
    };
    let stage_of = |id: &str| {
        hell_stages
            .iter()
            .find_map(|&(m, s)| (m == id).then_some(s))
            .unwrap()
    };
    assert_eq!(stage_of("level_hell_trench"), 5);
    assert_eq!(stage_of("level_hell_satan_taunt"), 6);
    assert_eq!(stage_of("level_hell_portal"), 7);
    assert_eq!(stage_of("level_hell_deep_throat"), 8);
    assert_eq!(stage_of("level_hell_gates"), 9);
    assert_eq!(stage_of("level_beefysatan"), 11);

    // Hell Mission 7 (`Satan taunt Mouse No Souls`).
    let taunt = load_mission_level(&root, mission_index("level_hell_satan_taunt"));
    assert_eq!((taunt.width, taunt.height), (216, 73));
    assert_eq!(taunt.biome_theme(), BiomeTheme::Hell);
    assert_eq!(taunt.meta.spawn_mode, 3);
    assert_eq!(taunt.meta.weather, 6);
    assert_eq!(taunt.meta.ambience, 1);
    assert_eq!(taunt.meta.bloom, Some((1.0713, 1.5249)));
    assert!(taunt.meta.ammo_crates);
    // 4 level triggers + 15 QuickTriggerHell (82, 10/12/13/15) = 19 triggers.
    assert_eq!(taunt.triggers.len(), 19);
    let count_d = |lvl: &LevelData, dt: u16, var: Option<i32>| {
        lvl.doodads
            .iter()
            .filter(|d| d.dtype == dt && var.is_none_or(|v| d.variation == v))
            .count()
    };
    assert_eq!(count_d(&taunt, 4, Some(0)), 2, "2 placed PureEvil");
    assert_eq!(count_d(&taunt, 21, Some(5)), 34, "34 Spikes");
    assert_eq!(count_d(&taunt, 21, Some(6)), 10, "10 HellCrushingWalls");
    assert_eq!(count_d(&taunt, 75, Some(1)), 2, "2 CheckPointAirdrop(1)");
    assert_eq!(count_d(&taunt, 80, Some(0)), 1, "1 Fly Buzz Doodad");
    assert_eq!(count_d(&taunt, 80, Some(14)), 2, "2 BoneTorch1");
    assert_eq!(count_d(&taunt, 80, Some(17)), 1, "1 BoneTorch3");
    assert_eq!(count_d(&taunt, 80, Some(26)), 27, "27 Smoke Emitters");
    assert_eq!(count_d(&taunt, 82, Some(10)), 11);
    assert_eq!(count_d(&taunt, 82, Some(12)), 2);
    assert_eq!(count_d(&taunt, 82, Some(13)), 1);
    assert_eq!(count_d(&taunt, 82, Some(15)), 1);

    // Hell Mission 9 (`Deep Throat Mouse`).
    let deep = load_mission_level(&root, mission_index("level_hell_deep_throat"));
    assert_eq!((deep.width, deep.height), (146, 109));
    assert_eq!(deep.biome_theme(), BiomeTheme::Hell);
    assert_eq!(deep.meta.spawn_mode, 3);
    assert_eq!(deep.meta.weather, 2);
    assert_eq!(deep.meta.ambience, 1);
    assert_eq!(deep.meta.bloom, Some((0.8812, 1.315)));
    assert_eq!(count_d(&deep, 24, Some(1)), 2, "2 Blood Altars");
    assert_eq!(count_d(&deep, 82, Some(0)), 2, "2 UndeadTrapTriggerObjects");
    assert_eq!(count_d(&deep, 84, Some(0)), 2, "2 HellTurrets");
    assert_eq!(count_d(&deep, 21, Some(6)), 24, "24 HellCrushingWalls");
    // 2 QuickTriggerHell(82, 0) + 2 Blood Altar triggers = 4 triggers.
    assert_eq!(deep.triggers.len(), 4);
    assert!(
        deep.triggers
            .iter()
            .any(|t| t.kind == TriggerKind::Altar((26, 19)))
    );
    assert!(
        deep.triggers
            .iter()
            .any(|t| t.kind == TriggerKind::Altar((65, 7)))
    );

    // Hell Mission 10 (`Gates - with souls`).
    let gates = load_mission_level(&root, mission_index("level_hell_gates"));
    assert_eq!((gates.width, gates.height), (200, 88));
    assert_eq!(gates.biome_theme(), BiomeTheme::Hell);
    assert_eq!(gates.meta.spawn_mode, 3);
    assert_eq!(gates.meta.weather, 2);
    assert_eq!(gates.meta.ambience, 1);
    assert_eq!(gates.meta.bloom, Some((0.4912, 1.1025)));
    assert_eq!(count_d(&gates, 24, Some(1)), 2, "2 Blood Altars");
    assert_eq!(count_d(&gates, 63, Some(0)), 1, "1 Hell Boulder(0)");
    assert_eq!(count_d(&gates, 74, None), 76, "76 HellEnemies");
    assert_eq!(gates.triggers.len(), 3);
    assert!(
        gates
            .triggers
            .iter()
            .any(|t| t.kind == TriggerKind::Altar((128, 11)))
    );
    assert!(
        gates
            .triggers
            .iter()
            .any(|t| t.kind == TriggerKind::Altar((136, 11)))
    );
}

#[test]
fn hell_satan_taunt_quick_triggers_music_decor_and_camera_trap_finale() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_satan_taunt.full").exists() {
        return;
    }
    let (mut app, hero, cam) =
        build_mission_app("level_hell_satan_taunt", Vec2::new(9.0 * TILE, 22.0 * TILE));

    // Verify `Doodad80` var `14` (x2) + `17` (x1 `BoneTorch3`) = 3 `Torch`es,
    // `Doodad80` var `0` (`Fly Buzz Doodad`) = 18+ `Fly` entities,
    // `Doodad75` var `1` = 2 airdrop checkpoints (`drop == Some(16.0)`),
    // `Trap(21, 6)` = 10 `CrushingWall`s.
    {
        let world = app.world_mut();
        assert_eq!(world.query::<&Torch>().iter(world).count(), 3);
        assert!(world.query::<&Fly>().iter(world).count() >= 18);
        assert_eq!(world.query::<&CrushingWall>().iter(world).count(), 10);
        let airdrops: Vec<f32> = world
            .query::<&Checkpoint>()
            .iter(world)
            .filter_map(|cp| cp.drop)
            .collect();
        assert_eq!(airdrops, vec![16.0, 16.0]);
    }

    // 1) `QuickTriggerHell (82, 15)` (`SatanTriggerObject Right Near`, placed at (91, 18)):
    // area [90..=92, 11..=25], delay 0.04 s, spawns PureEvil at col 96, row 18 with FadeInMysteriously.
    let initial_satans = {
        let world = app.world_mut();
        world.query::<&PureEvil>().iter(world).count()
    };
    assert_eq!(initial_satans, 2);
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(91.0 * TILE, 18.0 * TILE));
    step(&mut app, 4);
    {
        let world = app.world_mut();
        let satans: Vec<&SatanAi> = world.query::<&SatanAi>().iter(world).collect();
        assert_eq!(
            satans.len(),
            3,
            "QuickTriggerHell(82, 15) must spawn a taunting Satan"
        );
        assert!(
            satans.iter().any(|ai| ai.fade_in_frames > 0),
            "spawned Satan must materialize via FadeInMysteriously"
        );
    }

    // 2) `Silence` [101..121, 2..16] fades out music + switches ambience to Hell (8),
    //    then `Ominnouse` [165..171, 0..30] starts `MusicTrack::SatanChant`.
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(105.0 * TILE, 8.0 * TILE));
    step(&mut app, 15);
    assert!(app.world().resource::<MusicState>().is_fading());
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(168.0 * TILE, 15.0 * TILE));
    step(&mut app, 6);
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::SatanChant,
        "Ominnouse trigger must switch music to SatanChant"
    );

    // 3) `Camera Trap` [175..183, 3..32]:
    //    - locks camera X & zoom 1.4
    //    - spawns Satans at t=3.5, 4.5, 29.0, 33.0, 34.0, 34.5, 35.0
    //    - opens undead bomber portals (t=6.0, 9.0, 29.0, 33.0)
    //    - opens 3 Boomer portals (`spawn_boomer: true`) at t=12.0, 12.5, 13.0
    //    - spawns vertical fireballs (`t=18..26`)
    //    - spawns `ExitPortal` via `CallHellPortal` at t=38.0 (`[185, 14]`)
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(179.0 * TILE, 23.0 * TILE));
    // Run to t = 5.0 s (150 frames @ 30 Hz): 2 Camera Trap Satans + QuickTriggerHell(82,10/12) Satans.
    step(&mut app, 150);
    {
        let rt = app.world().resource::<TriggerRuntime>();
        assert!(
            rt.view.lock_x.is_some(),
            "Camera Trap must lock camera X after its 2s CameraMove"
        );
        let world = app.world_mut();
        let satans = world.query::<&PureEvil>().iter(world).count();
        assert!(
            satans >= 5,
            "Camera Trap t=3.5s & t=4.5s must spawn Satans (got {satans})"
        );
    }

    // Advance past t = 15.0 s (another 300 frames -> t = 15.0 s): Boomer portals open and drop Boomers!
    step(&mut app, 300);
    {
        let world = app.world_mut();
        let boomers: Vec<(bool, i32)> = world
            .query::<(&MookExtra, Option<&Lifted>)>()
            .iter(world)
            .filter(|(ex, _)| ex.kind == MookKind::HellBoomer)
            .map(|(ex, lifted)| (lifted.is_some(), ex.hp))
            .collect();
        assert!(
            !boomers.is_empty(),
            "Camera Trap t=12.0/12.5/13.0s must summon HellBoomers via WarlockPortalLarge"
        );
        assert!(
            boomers.iter().any(|&(lifted, hp)| !lifted && hp == 25),
            "heavy HellBoomer must drop cleanly from portal with 25 HP: {boomers:?}"
        );
    }

    // Advance to t = 20.0 s (150 frames): vertical fireballs from Bombardment actions.
    step(&mut app, 150);
    {
        let world = app.world_mut();
        let fireballs = world.query::<&Fireball>().iter(world).count();
        assert!(
            fireballs > 0,
            "Camera Trap t=18..20s must launch vertical fireballs"
        );
    }

    // Advance past t = 39.0 s (600 frames): combined undead+satan waves + CallHellPortal at t=38.0 s.
    step(&mut app, 600);
    {
        let world = app.world_mut();
        let portals: Vec<Vec2> = world
            .query_filtered::<&Transform, With<ExitPortal>>()
            .iter(world)
            .map(|tf| tf.translation.truncate())
            .collect();
        assert_eq!(
            portals.len(),
            1,
            "Camera Trap t=38.0s CallHellPortal must spawn ExitPortal"
        );
    }
}

#[test]
fn hell_deep_throat_turrets_quick_triggers_and_blood_altars() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_deep_throat.full").exists() {
        return;
    }
    let (mut app, hero, cam) = build_mission_app(
        "level_hell_deep_throat",
        Vec2::new(15.0 * TILE, 82.0 * TILE),
    );

    // Verify 2 `SoulTurret`s (`HellTurrets(84, 0)`), 2 `BloodAltar`s, and 24 `CrushingWall`s.
    {
        let world = app.world_mut();
        assert_eq!(world.query::<&SoulTurret>().iter(world).count(), 2);
        assert_eq!(world.query::<&BloodAltar>().iter(world).count(), 2);
        assert_eq!(world.query::<&CrushingWall>().iter(world).count(), 24);
    }

    // 1) `QuickTriggerHell(82, 0)` (`UndeadTrapTriggerObject` at (101, 74), area [100..=102, 69..=79]):
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(101.0 * TILE, 74.0 * TILE));
    step(&mut app, 5);
    {
        let world = app.world_mut();
        let portal_count = world.query::<&Portal>().iter(world).count();
        assert!(
            portal_count >= 1,
            "QuickTriggerHell(82, 0) must open undead bomber portals (got {portal_count})"
        );
    }

    // 2) `Blood Altar` #1 at (26, 19): feeding 30 blood fires `TriggerKind::Altar((26, 19))`
    //    spawning 8 undead bombers at (27, 21).
    let before_portals = {
        let world = app.world_mut();
        world.query::<&Portal>().iter(world).count()
    };
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(26.0 * TILE, 19.0 * TILE));
    feed_altar(&mut app, (26, 19), ALTAR_BLOOD_REQUIRED);
    // Wait for `AltarBloodAnim` (32 frames @ 0.05s = 1.6s) + base ritual anim (27 steps @ 0.065s = 1.755s).
    step(&mut app, 130);
    {
        let world = app.world_mut();
        let altar = world
            .query::<&BloodAltar>()
            .iter(world)
            .find(|a| a.cell == (26, 19))
            .unwrap();
        assert!(altar.triggered, "Blood Altar (26, 19) must complete ritual");
        let after_portals = world.query::<&Portal>().iter(world).count();
        assert!(
            after_portals > before_portals
                || world
                    .query::<&MookExtra>()
                    .iter(world)
                    .any(|ex| ex.kind == MookKind::UndeadBomber),
            "Blood Altar (26, 19) must summon undead bombers"
        );
    }

    // 3) `Blood Altar` #2 at (65, 7): spawns 2 `HellBoomer` portals at (59, 10) and (72, 10)!
    let boomers_before = {
        let world = app.world_mut();
        world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::HellBoomer)
            .count()
    };
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(65.0 * TILE, 7.0 * TILE));
    feed_altar(&mut app, (65, 7), ALTAR_BLOOD_REQUIRED);
    step(&mut app, 160);
    {
        let world = app.world_mut();
        let altar = world
            .query::<&BloodAltar>()
            .iter(world)
            .find(|a| a.cell == (65, 7))
            .unwrap();
        assert!(altar.triggered, "Blood Altar (65, 7) must complete ritual");
        let boomers_after = world
            .query::<&MookExtra>()
            .iter(world)
            .filter(|ex| ex.kind == MookKind::HellBoomer)
            .count();
        assert!(
            boomers_after > boomers_before,
            "Blood Altar (65, 7) must summon HellBoomers via WarlockPortalLarge (before={boomers_before}, after={boomers_after})"
        );
    }
}

#[test]
fn hell_gates_boulder_altars_and_flame_mook_orders() {
    let root = local_assets_dir();
    if !root.join("levels/level_hell_gates.full").exists() {
        return;
    }
    let (mut app, hero, cam) =
        build_mission_app("level_hell_gates", Vec2::new(13.0 * TILE, 21.0 * TILE));

    // 1) `Boulder(63, 0)` at (32, 13) is a solid `WideCrate` in `TerrainGrid`.
    {
        let grid = app.world().resource::<TerrainGrid>();
        assert!(
            grid.is_solid(32, 13) && grid.crates.iter().any(|c| (c.col, c.row) == (32, 13)),
            "Boulder(63, 0) at (32, 13) must spawn as a solid WideCrate"
        );
    }

    // 2) `FlameMooks look` trigger at [71, 27]..[73, 28] fires cleanly (orphaned tag in
    //    original binary -> no-op), and a `HellEnemy` receiving `Face` + `Question` orders
    //    executes them cleanly via `Acting`.
    move_hero_and_cam(&mut app, hero, cam, Vec2::new(72.0 * TILE, 27.0 * TILE));
    step(&mut app, 4);
    assert!(
        app.world().resource::<TriggerRuntime>().fired[0],
        "FlameMooks look Area trigger must fire cleanly"
    );

    // Inject `Orders(Face + Question)` directly onto a real `HellEnemy` spawned with `Role`
    // in `level_hell_gates` to verify `HellEnemy` obeys `Face` + `Question` orders.
    let actor = {
        let world = app.world_mut();
        world
            .query::<(Entity, &Role, &MookExtra)>()
            .iter(world)
            .find_map(|(e, _, ex)| (ex.kind == MookKind::HellBigGuy).then_some(e))
            .expect("level_hell_gates has a HellBigGuy with Role")
    };
    app.world_mut()
        .entity_mut(actor)
        .insert(Acting::new(vec![Order::Face(72, 0.1), Order::Question]));
    step(&mut app, 10);
    assert!(
        app.world().get::<Acting>(actor).is_none(),
        "HellEnemy must finish Face + Question orders cleanly"
    );

    // 3) Both `Blood Altar`s at (128, 11) and (136, 11) fire their undead bomber portals.
    for altar_cell in [(128, 11), (136, 11)] {
        move_hero_and_cam(
            &mut app,
            hero,
            cam,
            Vec2::new(altar_cell.0 as f32 * TILE, altar_cell.1 as f32 * TILE),
        );
        feed_altar(&mut app, altar_cell, ALTAR_BLOOD_REQUIRED);
    }
    step(&mut app, 140);
    {
        let world = app.world_mut();
        let triggered = world
            .query::<&BloodAltar>()
            .iter(world)
            .filter(|a| a.triggered)
            .count();
        assert_eq!(triggered, 2, "Both Blood Altars in Gates must trigger");
        let rt = world.resource::<TriggerRuntime>();
        assert!(rt.fired[1] && rt.fired[2], "Both Altar triggers must fire");
    }

    // 4) Final `PureEvil` guards checkpoint at (178, 47) (`TriggerActionDef::SpawnMooks`
    //    parse round-trip verified across all 3 levels).
    let level = app.world().resource::<LevelData>();
    assert!(level.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(
            a,
            TriggerActionDef::SpawnMooks {
                suicide_mooks: 5,
                undead: true,
                boomer: false,
                satan: false,
                ..
            }
        )
    }));
}
