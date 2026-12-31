use std::time::Duration;

use super::*;
use crate::audio::Sfx;
use crate::level::{CAMPAIGN_MISSIONS, Doodad, LevelData, LevelMeta, Territory};
use crate::player::{ActiveBroDef, ActiveSpecialBuffs, Player, SPRITE_OFFSET_Y, starting_ammo};
use crate::save::{CampaignProgress, GameMode};
use crate::terrain::{TerrainGrid, unlocked_supply_pool};
use crate::vfx::VfxEvent;

fn test_player(special_ammo: u8, spawn: Vec2) -> Player {
    Player {
        spawn,
        vel: Vec2::ZERO,
        facing: 1.0,
        grounded: true,
        ducking: false,
        on_ladder: false,
        wall_dir: 0,
        action: crate::player::Action::Idle,
        frame: 0,
        frame_counter: 0.0,
        frame_rate: 0.1,
        coyote: 0.0,
        jump_buffer: 0.0,
        jump_hold: 0.0,
        fire_counter: 0.0,
        was_fire: false,
        gun_frame: 0,
        gun_counter: 0.0,
        knife_hand: 0,
        last_knife_stab_y: 0.0,
        special_ammo,
        using_special: false,
        special_thrown: false,
    }
}

fn liberate(progress: &mut CampaignProgress, territories: &[Territory]) {
    for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
        if territories.contains(&m.territory) {
            progress.mark_completed(idx);
        }
    }
}

fn wood_level(theme: u8, roof_rows: usize) -> LevelData {
    let w = 20;
    let h = 16;
    let mut raw_terrain = vec![vec![0u8; w]; h];
    // Floor of wood crates (raw 18) across row 1 and row 2 -> 40 crates (>= 23).
    raw_terrain[1].fill(18);
    raw_terrain[2].fill(18);
    // Optional thick roof at top of level.
    for row in raw_terrain.iter_mut().skip(h - roof_rows) {
        for cell in row.iter_mut() {
            *cell = 1;
        }
    }
    LevelData {
        width: w,
        height: h,
        spawn_tile: (2, 3),
        fg_lines: Vec::new(),
        bg_lines: Vec::new(),
        raw_terrain,
        raw_back: vec![vec![0u8; w]; h],
        doodads: Vec::new(),
        triggers: Vec::new(),
        meta: LevelMeta {
            theme,
            ammo_crates: true,
            ..LevelMeta::default()
        },
        first_col: 0,
        start: None,
    }
}

#[test]
fn campaign_supply_pool_gates_ammo_and_covert_unlocks_faithfully() {
    let jungle = wood_level(0, 0);
    let alien = wood_level(5, 0);
    let mut progress = CampaignProgress::default();

    // Normal campaign BEFORE liberating Covert: Ammo -> empty pool, zero random crates!
    assert!(unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true).is_empty());
    let mut grid_locked = TerrainGrid::from_level(&jungle);
    grid_locked.hide_ammo_with_pool(
        &jungle,
        0,
        &unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true),
    );
    assert!(
        grid_locked.rolled.is_empty(),
        "no random ammo crates before Covert: Ammo is liberated"
    );

    // Liberate Covert: Ammo -> unlocks Standard ammo crates!
    liberate(&mut progress, &[Territory::CovertAmmo]);
    let pool = unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true);
    assert_eq!(pool, vec![SupplyDrop::Standard]);
    let mut grid_unlocked = TerrainGrid::from_level(&jungle);
    grid_unlocked.hide_ammo_with_pool(&jungle, 0, &pool);
    assert!(
        grid_unlocked
            .rolled
            .values()
            .any(|r| r.variant == SupplyDrop::Standard.crate_variant()),
        "random ammo crates appear once Covert: Ammo is liberated"
    );

    // Liberate all remaining Covert Missions -> all 5 pocketed drops unlock!
    liberate(
        &mut progress,
        &[
            Territory::CovertDash,
            Territory::CovertMacBrover,
            Territory::CovertMech,
            Territory::CovertTimeBro,
            Territory::CovertAlien,
        ],
    );
    let jungle_pool = unlocked_supply_pool(&jungle, &progress, GameMode::Normal, true);
    assert!(jungle_pool.contains(&SupplyDrop::Standard));
    assert!(jungle_pool.contains(&SupplyDrop::RemoteControlCar));
    assert!(jungle_pool.contains(&SupplyDrop::MechDrop));
    assert!(jungle_pool.contains(&SupplyDrop::Steroids));
    assert!(jungle_pool.contains(&SupplyDrop::TimeSlow));
    assert!(
        !jungle_pool.contains(&SupplyDrop::AlienPheromones),
        "AlienPheromones only enters pool on levels with aliens"
    );

    let alien_pool = unlocked_supply_pool(&alien, &progress, GameMode::Normal, true);
    assert_eq!(
        alien_pool
            .iter()
            .filter(|&&d| d == SupplyDrop::AlienPheromones)
            .count(),
        2,
        "AlienPheromones gets 2x weight on alien levels (CrateBlock.cs:200)"
    );

    // Ironbro mode immediately grants Standard, Airstrike, RemoteControlCar.
    let fresh = CampaignProgress::default();
    let iron_pool = unlocked_supply_pool(&jungle, &fresh, GameMode::Ironbro, true);
    assert!(iron_pool.contains(&SupplyDrop::Standard));
    assert!(iron_pool.contains(&SupplyDrop::Airstrike));
    assert!(iron_pool.contains(&SupplyDrop::RemoteControlCar));
}

#[test]
fn enclosed_roof_filters_out_mechdrop_and_airstrike_and_explicit_doodads_keep_type() {
    let mut roofed = wood_level(0, 6);
    roofed.doodads.push(Doodad {
        dtype: 59,
        variation: 4, // crateMechDrop
        x: 5,
        y: 4,
    });
    roofed.doodads.push(Doodad {
        dtype: 59,
        variation: 6, // crateSteroids
        x: 6,
        y: 4,
    });
    let mut grid = TerrainGrid::from_level(&roofed);
    assert!(!grid.is_map_open_above_crate(2, 1));
    grid.hide_ammo_with_pool(&roofed, 0, &[SupplyDrop::MechDrop, SupplyDrop::Airstrike]);
    // No random crate on rows 1..=2 should get MechDrop or Airstrike under the 6-row roof.
    for (&(_, y), r) in &grid.rolled {
        if y <= 2 {
            panic!("roofed random crate unexpectedly got variant {}", r.variant);
        }
    }
    // Explicit AmmoCrate(4) and AmmoCrate(6) doodads spill their exact SupplyDrop!
    grid.collapse_cell(5, 4);
    grid.collapse_cell(6, 4);
    let drops: Vec<SupplyDrop> = grid.spilled.iter().map(|&(_, d)| d).collect();
    assert_eq!(drops, vec![SupplyDrop::MechDrop, SupplyDrop::Steroids]);
}

#[test]
fn pocketed_supply_drops_activate_all_effects_and_refill_special_ammo() {
    use crate::assets::bro_defs;
    use crate::bosses::{MechState, MookMech};
    use crate::input::PlayerInput;
    use crate::player::{
        Player, PlayerLife, RemoteControlCar, TimeSlow, bros::brodell::AirstrikeBeacon,
        update_player,
    };

    let make_app = |drop: SupplyDrop| {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f32(1.0 / 60.0),
        ));
        app.init_resource::<Assets<Image>>();
        let level = wood_level(0, 0);
        let grid = TerrainGrid::from_level(&level);
        app.insert_resource(grid);
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0])); // Rambro
        app.insert_resource(crate::assets::PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            alt_body: None,
            alt_gun: None,
            extra: Vec::new(),
            projectile: None,
            special: None,
            alt_special: None,
            indicator: Handle::default(),
            grenade: Handle::default(),
        });
        app.insert_resource(SupplySprites::default());
        app.insert_resource(TimeSlow::default());
        let mut buffs = ActiveSpecialBuffs::default();
        buffs.pocketed_specials.push(drop);
        app.insert_resource(buffs);
        app.insert_resource(PlayerInput::default());
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_message::<crate::player::Explosion>();
        app.add_message::<crate::player::PanicPulse>();
        app.add_message::<crate::player::MissileHit>();
        app.add_message::<crate::footsteps::Tread>();
        app.add_message::<crate::hearing::Whisper>();
        app.world_mut().spawn((
            test_player(0, Vec2::new(80.0, 48.0)),
            PlayerLife::default(),
            Sprite::default(),
            Transform::from_xyz(80.0, 48.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.add_systems(Update, (update_player, update_supply_beacons).chain());
        app
    };

    let trigger_special = |app: &mut App| {
        // Prime frame 1 so `*last_bro_id` initializes before Special is pressed.
        app.update();
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .special_just_pressed = true;
        for i in 0..16 {
            if i > 0 {
                app.world_mut()
                    .resource_mut::<PlayerInput>()
                    .special_just_pressed = false;
            }
            app.update();
        }
    };

    // 1. TimeSlow
    let mut app = make_app(SupplyDrop::TimeSlow);
    trigger_special(&mut app);
    assert!(app.world().resource::<TimeSlow>().timer > 0.8);
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .time_bro
            .boost_time
            > 1.0
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .pocketed_specials
            .is_empty()
    );
    assert_eq!(
        app.world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .special_ammo,
        starting_ammo(&bro_defs::BROS[0])
    );

    // 2. Steroids / Vitamins
    let mut app = make_app(SupplyDrop::Steroids);
    trigger_special(&mut app);
    let buffs = app.world().resource::<ActiveSpecialBuffs>();
    assert!(buffs.steroids_timer > 9.0);
    let (sx, sy) = crate::player::bros::stat_scale(0, buffs);
    assert!((sx - 1.2).abs() < 0.01 && (sy - 1.1).abs() < 0.01);

    // 3. RemoteControlCar (usable by Rambro!)
    let mut app = make_app(SupplyDrop::RemoteControlCar);
    trigger_special(&mut app);
    assert_eq!(
        app.world_mut()
            .query::<&RemoteControlCar>()
            .iter(app.world())
            .count(),
        1
    );
    assert!(
        app.world()
            .resource::<ActiveSpecialBuffs>()
            .bronnar_jensen
            .car
            .is_some()
    );

    // 4. MechDrop -> beacon spawns, pops after fuse, drops empty MookMech!
    let mut app = make_app(SupplyDrop::MechDrop);
    trigger_special(&mut app);
    assert_eq!(
        app.world_mut()
            .query::<&MechDropBeacon>()
            .iter(app.world())
            .count(),
        1
    );
    for _ in 0..80 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    let mechs: Vec<&MookMech> = app
        .world_mut()
        .query::<&MookMech>()
        .iter(app.world())
        .collect();
    assert_eq!(mechs.len(), 1);
    assert_eq!(mechs[0].state, MechState::Empty);

    // 5. AlienPheromones -> sticky lure activates!
    let mut app = make_app(SupplyDrop::AlienPheromones);
    trigger_special(&mut app);
    assert_eq!(
        app.world_mut()
            .query::<&AlienPheromoneLure>()
            .iter(app.world())
            .count(),
        1
    );
    for _ in 0..25 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    assert!(
        app.world_mut()
            .query::<&AlienPheromoneLure>()
            .single(app.world())
            .unwrap()
            .is_active()
    );

    // 6. Airstrike -> spawns AirstrikeBeacon for Rambro!
    let mut app = make_app(SupplyDrop::Airstrike);
    trigger_special(&mut app);
    assert_eq!(
        app.world_mut()
            .query::<&AirstrikeBeacon>()
            .iter(app.world())
            .count(),
        1
    );
}

#[test]
fn hud_pips_show_single_pocketed_supply_icon_then_restore_native_grenades() {
    use crate::hud::{HudGrenadePip, update_hud_pips};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    let mut images = Assets::<Image>::default();
    let native_icon = images.add(rgba_to_image(1, 1, vec![255, 0, 0, 255], false));
    let mech_icon = images.add(rgba_to_image(1, 1, vec![0, 0, 255, 255], false));
    app.insert_resource(crate::assets::HudSprites {
        avatar: Handle::default(),
        fire_avatar_1: Handle::default(),
        fire_avatar_2: Handle::default(),
        dead_avatar: Handle::default(),
        alt_avatar: None,
        grenade: native_icon.clone(),
        rescue_circle: Handle::default(),
        rescue_plus1: Handle::default(),
        lives: Vec::new(),
        white: Handle::default(),
    });
    let mut supply = SupplySprites::default();
    supply.hud_icons[SupplyDrop::MechDrop.special_index().unwrap()] = mech_icon.clone();
    app.insert_resource(supply);
    let mut buffs = ActiveSpecialBuffs::default();
    buffs.pocketed_specials.push(SupplyDrop::MechDrop);
    app.insert_resource(buffs);
    app.world_mut().spawn(test_player(3, Vec2::ZERO));
    for i in 0..6 {
        app.world_mut().spawn((
            HudGrenadePip(i),
            Visibility::Inherited,
            Sprite {
                image: native_icon.clone(),
                ..default()
            },
        ));
    }
    app.add_systems(Update, update_hud_pips);
    app.update();

    // While MechDrop is pocketed: pip 0 shows mech_icon, pips 1..6 hidden.
    for (pip, vis, sprite) in app
        .world_mut()
        .query::<(&HudGrenadePip, &Visibility, &Sprite)>()
        .iter(app.world())
    {
        if pip.0 == 0 {
            assert_eq!(*vis, Visibility::Inherited);
            assert_eq!(sprite.image, mech_icon);
        } else {
            assert_eq!(*vis, Visibility::Hidden);
        }
    }

    // After using pocketed special: restores native icon and 3 pips!
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .pocketed_specials
        .clear();
    app.update();
    for (pip, vis, sprite) in app
        .world_mut()
        .query::<(&HudGrenadePip, &Visibility, &Sprite)>()
        .iter(app.world())
    {
        assert_eq!(sprite.image, native_icon);
        let want = if pip.0 < 3 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        assert_eq!(*vis, want);
    }
}
