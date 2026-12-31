//! Broforce-like rewrite: exact Mission 1 backdrop plus playable Rambro.

mod acid;
mod alarm_wave;
mod alarms;
mod alien_ai;
mod alien_earth;
mod alien_flesh;
mod alien_war;
mod ambience;
mod ambush;
mod ammo_box;
mod assets;
mod audio;
mod beefy_satan;
mod beehive;
mod beheading;
mod big_blocks;
mod block_fires;
mod blood_falls;
mod blood_pool;
mod blows;
mod bombardment;
mod bone_trap;
mod bone_worm;
mod boomer;
mod boss_cutscene;
mod boss_strikes;
mod bosses;
mod brotality;
mod cars;
mod chains;
mod climbers;
mod corpse_cages;
mod countdown;
mod credits;
mod cross;
mod cutscene;
mod decor;
mod dogs;
mod doodads;
mod doors;
mod drips;
mod eggs;
mod enemies;
mod enter_portal;
mod exit_portal;
mod extraction;
mod face_hugger;
mod final_bosses;
mod fireballs;
mod flame_worm;
mod flight;
mod flood;
mod flow;
mod footsteps;
mod force_field;
mod glow;
mod gore;
mod grade;
mod grass;
mod hanging;
mod health_bar;
mod hearing;
mod heat_haze;
mod helicopter;
mod hell_air;
mod hell_brute;
mod hell_sky;
mod hell_temple;
mod hud;
mod idle;
mod input;
mod intro;
mod land_mine;
mod laser_beam;
mod layers;
mod level;
mod lost_soul;
mod lurker;
mod maggots;
mod melter;
mod menu;
mod mook_doors;
mod mouth_pipes;
mod parallax;
mod pathing;
mod pigs;
mod player;
mod rain;
mod rolling_boulder;
mod roofs;
mod save;
mod saw_blade;
mod scenes;
mod scout;
mod skulls;
mod sky_portal;
mod slime;
mod soul_turret;
mod spikes;
mod stains;
mod terrain;
mod transformer;
mod triggers;
mod undead;
mod undead_bomber;
mod vehicles;
mod vfx;
mod villagers;
mod warlock;
mod weather;
mod world_map;
mod ziplines;

use bevy::{
    app::AppExit,
    camera::{ImageRenderTarget, RenderTarget, ScalingMode},
    core_pipeline::fullscreen_material::FullscreenMaterialPlugin,
    prelude::*,
    render::render_resource::{TextureFormat, TextureUsages},
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    sprite_render::Material2dPlugin,
    window::{MonitorSelection, PrimaryWindow, WindowMode},
};

use acid::{drop_remains, melt_enemies, melt_heroes, splash_heroes};
use alarm_wave::{AlarmWavePlugin, run_alarm_waves};
use alarms::{Alert, heed_alerts, run_alarms, touch_alarms, touch_enemies};
use alien_ai::run_climbers;
use alien_flesh::{push_off_flesh, regrow_flesh, show_growth, wobble_flesh};
use alien_war::{Sides, muster, wage_war};
use ambience::{flap_flags, play_ambience};
use ambush::run_nests;
use ammo_box::{SupplySprites, run_ammo_boxes, update_supply_beacons};
use assets::bro_defs;
use assets::{HudSprites, L1Background, L1TerrainSprites, PlayerSprites, local_assets_dir};
use audio::{ClipSfx, MusicState, Sfx, SfxAt, SoundBank, play_clips, play_sfx, update_music};
use beefy_satan::{fight_satan, strike_satan};
use beehive::{buzz, fly_bees, run_beehives, strike_beehives};
use beheading::run_headless;
use block_fires::burn_blocks;
use blood_falls::flow_blood;
use blood_pool::{float_trash, ripple_blood};
use blows::DoodadBlow;
use bone_trap::{crumble_bone_traps, run_bones, stop_at_bones, strike_bones};
use bone_worm::{bar_the_way, draw_bone_worms, raise_bone_worms, strike_bone_worms};
use boomer::{burst_boomers, fly_vomit, vomit_at_hero, wobble_boomers};
use boss_cutscene::{
    BossCard, EvilFlagMaterial, no_boss_card, start_boss_cutscene, update_boss_cutscene,
};
use boss_strikes::strike_bulks;
use bosses::{
    InteractiveSprites, PilotedMech, draw_brood_worms, press_elevator, press_elevator_buttons,
    run_elevators, run_giant_elevator, spawn_interactive_and_bosses, strike_alien_heart,
    strike_alien_turrets, strike_brood_worms, strike_dolf, strike_giant_boss_worms,
    update_alien_heart, update_alien_turrets, update_boss_airstrike_rockets, update_boss_tank,
    update_brood_worms, update_dolf, update_giant_boss_worms, update_giant_sandworms,
    update_mammoth_tank, update_pilotable_mechs, update_rail_boss, update_sandworm,
    update_walls_of_guns,
};
use brotality::{Brotality, run_brotality};
use cars::run_cars;
use corpse_cages::{strike_cages, update_cages};
use countdown::{Countdown, CountdownArt, run_countdown, run_info_bar};
use credits::{Credits, enter_credits, is_credits, run_credits};
use cross::{fly_gulls, update_crosses};
use cutscene::{CutsceneQueue, CutsceneState, SeenIntros, start_cutscene, update_cutscene};
use decor::{crumble, drop_pieces, lay_ledges, slide_impaled, strike_decor};
use dogs::{feed_dogs, grow_dogs, lead_dogs, update_hell_dog_eggs};
use doodads::{
    BlindPulse, DoodadSprites, apply_blind_pulses, apply_explosions, apply_freeze_pulse,
    apply_panic_pulses, burn_units, flash_lit_barrels, push_off_tanks, resolve_doodad_hits,
    run_blindness, run_evil_grenades, run_shocks, run_tear_gas, spawn_doodads, strike_canopies,
    throw_heroes_up, update_brute_charges, update_checkpoint_flags, update_checkpoints,
    update_enemy_bullets, update_explosive_crates, update_falling_blocks, update_lit_barrels,
    update_mook_corpses, update_mooks, update_propane_rockets, update_pure_evil, update_remains,
    update_rescue, update_rescue_cages, update_rolling_barrels, update_saveme_bubbles,
    update_thrown_mooks,
};
use doors::run_doors;
use drips::drip_from_ceilings;
use eggs::update_eggs;
use enemies::{
    hit_missiles, spawn_world_hazards_and_bosses, update_rockets, update_vehicles_and_bosses,
};
use enter_portal::draw_enter_portal;
use exit_portal::{
    PortalPlugin, blow_to_exit_portal, draw_exit_portal, draw_portals, dress_portals,
    enter_exit_portal, run_exit_portal, strike_exit_portal,
};
use extraction::{
    ExtractionSprites, ExtractionState, animate_victory_overlay, blow_up_level,
    debug_trigger_extraction, leave_level, update_extraction,
};
use face_hugger::{hug_heroes, hug_soldiers, leap_face_huggers};
use final_bosses::{FinalBossSprites, spawn_final_bosses, update_final_bosses};
use fireballs::{fly_fireballs, mark_falls};
use flame_worm::leap_flame_worms;
use flight::{Flight, fly, is_flying, take_off};
use flow::{LevelFails, MissionFail, restart_level, reveal, update_mission_fail};
use footsteps::{Tread, scrape_walls, sound_treads};
use force_field::{
    FieldArt, ForceFieldPlugin, draw_fields, grow_fields, spawn_level_force_fields, strike_fields,
};
use glow::{GlowPlugin, update_card_look};
use gore::{burst_bodies, fly_drops, fly_parts, spawn_gore};
use grade::GradePlugin;
use grass::{cut_grass, draw_grass, hide_in_grass, stain_grass, sway_grass};
use hanging::{hang_victims, update_ropes};
use health_bar::update_health_bar;
use hearing::{Whisper, hear_sounds};
use heat_haze::{HeatHazePlugin, update_heat_haze};
use helicopter::{
    board_helicopters, carry_hero, dress_helicopters, fly_helicopters, strike_helicopters,
};
use hell_air::{break_torches, drift_motes, run_emitters, sway_lanterns};
use hell_brute::raise_flames;
use hell_sky::rain_denizens;
use hell_temple::{
    update_blood_altars, update_braziers, update_chandelier_chains, update_crushing_walls,
};
use hud::{
    spawn_hud, update_hud_avatar, update_hud_pips, update_hud_rescue_indicator, update_letterbox,
    update_top_text,
};
use input::{PlayerInput, read_player_input};
use intro::{spawn_intro_for_level, update_heli_and_portal_intro, update_intro};
use land_mine::update_land_mines;
use laser_beam::update_laser_beams;
use layers::{Layer, LayersPlugin, spawn_other_cameras};
use level::{CampaignState, initial_campaign_state, load_mission_level};
use lost_soul::{burst_souls, fly_souls};
use lurker::{hide_soldiers, leap_out, lurk};
use maggots::crawl_maggots;
use menu::{
    MenuAssets, MenuState, MissionStats, initial_game_screen, is_playing, tick_mission_stats,
    update_menu_and_pause,
};
use mook_doors::{run_alien_doors, send_mooks_out, walk_out};
use mouth_pipes::{
    blow_up_pipes, carry_loads, feed_mouths, show_bulges, show_mouths, strike_mouths,
};
use parallax::{
    ParallaxCamera, ParallaxXOffset, VIEW_HALF_WIDTH, change_backdrops, light_clouds,
    spawn_background, update_parallax_layers,
};
use pigs::{fall_on_others, lay_backs, scare_pigs};
use player::bros::return_zone::{run_return_zones, turn_shots};
use player::parachute::run_parachute;
use player::{
    AcidExplosion, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Explosion, FreezePulse,
    GrenadeBlast, MissileHit, NoisyExplosion, PanicPulse, PendingBroSwitch, PipeBlast, PlayerLives,
    StrikeHits, TimeSlow, UnitBlast, WreckBlast, apply_bro_switch, cycle_bro, follow_camera,
    lower_hanging_body, spawn_player, update_barrel_explosions, update_boondock_companions,
    update_brobocop_targeting, update_brochete_machetes, update_brodator_targeting,
    update_broveheart_sword, update_bullets, update_delay_explosions, update_desperabro_band,
    update_electric_zaps, update_flame_walls, update_flex_teleport, update_grenades,
    update_ground_waves, update_hologram_decoys, update_player, update_player_bubble,
    update_player_life, update_rc_cars, update_revived_allies, update_rider, update_special_buffs,
    update_special_retriggers, update_tankbro_tank, update_teleport_fx,
};
use rain::fall_rain;
use rolling_boulder::update_rolling_boulders;
use save::{CampaignProgress, GameSettings, load_initial_save, persist_progress};
use saw_blade::{hum_saw_blades, run_saw_blades, strike_saw_blades};
use scout::{run_errands, run_scouts};
use skulls::strike_heaps;
use sky_portal::{SkyPortalPlugin, draw_sky_portal, grow_sky_portal};
use slime::{bleed_slime, eat_blocks, spill_slime};
use soul_turret::{run_soul_turrets, strike_soul_turrets};
use spikes::impale;
use stains::{dress_stains, grow_stains, splash_wall, stain_blocks, trail_blood};
use terrain::{
    BarrelPushState, TerrainDirty, TerrainGrid, TerrainHealth, rebuild_terrain, shake_loose_blocks,
    spawn_terrain, turn_machines, update_block_collapse, update_falling_slabs,
};
use transformer::run_transformers;
use triggers::{
    LevelCue, TriggerRuntime, apply_time_scale, hold_players_still, update_triggers, walk_hero,
};
use undead::{animate_rising, raise_undead};
use undead_bomber::{burn_fuses, spark_fuses};
use vehicles::artillery::{drive_artillery_trucks, strike_artillery_trucks};
use vehicles::blimp::{fly_blimps, lay_blimp_platforms, open_parachutes, strike_blimps};
use vehicles::drill_carrier::{run_drill_carriers, strike_drill_carriers};
use vehicles::dump_truck::{drive_dump_trucks, strike_dump_trucks};
use vehicles::gun_placement::{run_gun_placements, strike_gun_placements};
use vehicles::hero_truck::drive_hero_truck;
use vehicles::motorbike::{ride_motorbikes, strike_motorbikes};
use vehicles::tanks::{dress_tanks, drive_tanks, strike_tanks};
use vehicles::trucks::drive_trucks;
use vehicles::{ride_roofs, sound_engines};
use vfx::{
    CameraShake, DistortionUniform, DistortionWaves, VfxEvent, VfxSprites, spawn_vfx,
    update_biome_ambience, update_distortion_waves, update_swaying_foliage, update_vfx,
};
use villagers::{arm_villagers, free_prisoners, run_bubbles, run_villagers, strike_villagers};
use warlock::{cast_spells, fly_spells, run_portals};
use weather::{Weather, update_weather};
use ziplines::draw_ziplines;

fn main() {
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(bevy::asset::AssetPlugin {
                    // Resolve `local/audio/...` against the repository `assets/`
                    // directory even when launching the binary from `target/`.
                    file_path: std::fs::canonicalize(
                        local_assets_dir()
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new("assets")),
                    )
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| "assets".into()),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Broforce".into(),
                        resolution: (1280, 720).into(),
                        mode: initial_window_mode(),
                        ..default()
                    }),
                    ..default()
                })
                .set(ImagePlugin::default_nearest()),
        )
        .add_plugins(FullscreenMaterialPlugin::<DistortionUniform>::default())
        .add_plugins(Material2dPlugin::<EvilFlagMaterial>::default())
        .add_plugins((
            LayersPlugin,
            HeatHazePlugin,
            GradePlugin,
            GlowPlugin,
            ForceFieldPlugin,
            PortalPlugin,
            SkyPortalPlugin,
            AlarmWavePlugin,
            world_map::WorldMapPlugin,
        ))
        .init_resource::<PlayerInput>()
        .init_resource::<terrain::OneWayPlatforms>()
        .init_resource::<level::RestartPoint>()
        .init_resource::<Countdown>()
        .init_resource::<LevelFails>()
        .init_resource::<BarrelPushState>()
        .init_resource::<PilotedMech>()
        .init_resource::<Sides>()
        .init_resource::<DistortionWaves>()
        .init_resource::<MenuState>()
        .init_resource::<MissionStats>()
        .init_resource::<TriggerRuntime>()
        .init_resource::<Brotality>()
        .init_resource::<BossCard>()
        .insert_resource(initial_campaign_state())
        .insert_resource(Flight::at_start())
        .insert_resource(Credits::at_start())
        .insert_resource(initial_game_screen())
        .add_message::<Explosion>()
        .add_message::<EnemyExplosion>()
        .add_message::<AcidExplosion>()
        .add_message::<PipeBlast>()
        .add_message::<GrenadeBlast>()
        .add_message::<WreckBlast>()
        .add_message::<NoisyExplosion>()
        .add_message::<BlindPulse>()
        .add_message::<FreezePulse>()
        .add_message::<PanicPulse>()
        .add_message::<MissileHit>()
        .add_message::<DoodadBlow>()
        .add_message::<Sfx>()
        .add_message::<SfxAt>()
        .add_message::<ClipSfx>()
        .add_message::<Tread>()
        .add_message::<VfxEvent>()
        .add_message::<LevelCue>()
        .add_message::<Alert>()
        .add_message::<Whisper>()
        .add_systems(Startup, (maximize_window, setup))
        .add_systems(
            Update,
            (
                update_menu_and_pause,
                take_off,
                enter_credits,
                restart_level,
                reveal,
                (
                    (
                        read_player_input,
                        cycle_bro,
                        update_rescue,
                        start_boss_cutscene,
                        update_boss_cutscene,
                        start_cutscene,
                        update_cutscene.run_if(no_boss_card),
                        (hold_players_still, walk_hero).chain(),
                        apply_bro_switch,
                        (drive_hero_truck, update_intro).chain(),
                        update_heli_and_portal_intro,
                        (run_countdown, run_info_bar).chain(),
                        tick_mission_stats,
                        (
                            arm_villagers,
                            touch_alarms,
                            press_elevator,
                            press_elevator_buttons,
                        )
                            .chain(),
                    )
                        .chain(),
                    (
                        update_special_retriggers,
                        update_player,
                        update_flex_teleport,
                        melt_heroes,
                        lower_hanging_body,
                        update_special_buffs,
                        (run_return_zones, turn_shots).chain(),
                        update_brobocop_targeting,
                        update_player_bubble,
                        update_hud_pips,
                        update_hud_avatar,
                        update_hud_rescue_indicator,
                        update_letterbox,
                        update_top_text,
                        update_brochete_machetes,
                        (run_doors, run_shocks, resolve_doodad_hits).chain(),
                        hang_victims,
                        strike_cages,
                        (
                            update_crushing_walls,
                            update_blood_altars,
                            update_braziers,
                            update_chandelier_chains,
                        )
                            .chain(),
                        (update_checkpoints, blow_to_exit_portal).chain(),
                    )
                        .chain(),
                    (
                        update_checkpoint_flags,
                        update_pure_evil,
                        (
                            (lead_dogs, hide_soldiers, hear_sounds, muster).chain(),
                            (run_blindness, update_mooks).chain(),
                            (
                                run_nests,
                                run_scouts,
                                (lurk, leap_out).chain(),
                                (run_climbers, wage_war).chain(),
                                run_errands,
                                touch_enemies,
                                heed_alerts,
                            )
                                .chain(),
                            scare_pigs,
                            fall_on_others,
                            feed_dogs,
                            update_hell_dog_eggs,
                            grow_dogs,
                            spark_fuses,
                            cast_spells,
                            fly_spells,
                            run_portals,
                            vomit_at_hero,
                            wobble_boomers,
                            fly_vomit,
                            raise_flames,
                            fly_souls,
                        )
                            .chain(),
                        update_brute_charges,
                        (
                            update_thrown_mooks,
                            run_headless,
                            melt_enemies,
                            drop_remains,
                        )
                            .chain(),
                        (update_rider, leap_face_huggers, hug_heroes).chain(),
                        (
                            update_land_mines,
                            send_mooks_out,
                            run_alien_doors,
                            walk_out,
                            run_alarms,
                            run_alarm_waves,
                        )
                            .chain(),
                        (
                            update_vehicles_and_bosses,
                            (
                                drive_trucks,
                                run_giant_elevator,
                                run_elevators,
                                strike_artillery_trucks,
                                drive_artillery_trucks,
                                strike_dump_trucks,
                                drive_dump_trucks,
                                strike_gun_placements,
                                run_gun_placements,
                            )
                                .chain(),
                            (strike_motorbikes, ride_motorbikes).chain(),
                            (strike_drill_carriers, run_drill_carriers).chain(),
                            (
                                strike_blimps,
                                fly_blimps,
                                lay_blimp_platforms,
                                open_parachutes,
                            )
                                .chain(),
                            (
                                strike_bone_worms,
                                strike_brood_worms,
                                strike_giant_boss_worms,
                                strike_dolf,
                            )
                                .chain(),
                            (strike_saw_blades, strike_bones).chain(),
                            strike_beehives,
                            (
                                strike_canopies,
                                strike_satan,
                                strike_fields,
                                strike_exit_portal,
                                strike_helicopters,
                            )
                                .chain(),
                            (
                                strike_soul_turrets,
                                strike_alien_turrets,
                                strike_alien_heart,
                            )
                                .chain(),
                            strike_villagers,
                            strike_bulks(),
                            (
                                strike_decor,
                                strike_heaps,
                                crumble,
                                drop_pieces,
                                slide_impaled,
                                lay_ledges,
                                run_cars,
                                run_transformers,
                            )
                                .chain(),
                            break_torches,
                            sway_lanterns,
                            update_crosses,
                            fly_gulls,
                            doodads::animate_america_tv,
                            (flow_blood, ripple_blood, float_trash).chain(),
                            (
                                sway_grass,
                                cut_grass,
                                stain_grass,
                                hide_in_grass,
                                draw_grass,
                            )
                                .chain(),
                        )
                            .chain(),
                        hit_missiles,
                        (
                            draw_ziplines,
                            update_rockets,
                            strike_tanks,
                            drive_tanks,
                            dress_tanks,
                            lay_backs,
                            ride_roofs,
                        )
                            .chain(),
                        (
                            update_mook_corpses,
                            hug_soldiers,
                            impale,
                            raise_undead,
                            animate_rising,
                            burn_fuses,
                            burst_boomers,
                            burst_souls,
                            crawl_maggots,
                            update_ropes,
                        )
                            .chain(),
                        update_saveme_bubbles,
                        (
                            feed_mouths,
                            strike_mouths,
                            carry_loads,
                            show_mouths,
                            show_bulges,
                            update_bullets,
                            update_grenades,
                            run_evil_grenades,
                        )
                            .chain(),
                        update_rc_cars,
                        update_teleport_fx,
                        update_delay_explosions,
                        update_hologram_decoys,
                        update_boondock_companions,
                        (update_enemy_bullets, throw_heroes_up, update_cages).chain(),
                    )
                        .chain(),
                    (
                        update_walls_of_guns,
                        update_alien_turrets,
                        update_alien_heart,
                        update_pilotable_mechs,
                        (
                            update_sandworm,
                            update_giant_sandworms,
                            update_giant_boss_worms,
                            update_mammoth_tank,
                            update_boss_tank,
                            update_boss_airstrike_rockets,
                            update_rail_boss,
                        )
                            .chain(),
                        update_final_bosses,
                        (
                            leap_flame_worms,
                            raise_bone_worms,
                            draw_bone_worms,
                            update_brood_worms,
                            draw_brood_worms,
                            update_dolf,
                            (fly_fireballs, mark_falls).chain(),
                            (fight_satan, update_health_bar, grow_fields, draw_fields).chain(),
                            (
                                dress_portals,
                                run_exit_portal,
                                draw_exit_portal,
                                draw_enter_portal,
                                draw_portals,
                            )
                                .chain(),
                            bar_the_way,
                            (crumble_bone_traps, run_bones, stop_at_bones).chain(),
                            run_saw_blades,
                            hum_saw_blades,
                            sound_engines,
                            run_soul_turrets,
                            run_beehives,
                            fly_bees,
                            buzz,
                        )
                            .chain(),
                    )
                        .chain(),
                    (
                        update_ground_waves,
                        update_broveheart_sword,
                        update_electric_zaps,
                        update_flame_walls,
                        update_desperabro_band,
                        update_revived_allies,
                        (
                            free_prisoners,
                            run_villagers,
                            run_ammo_boxes,
                            update_supply_beacons,
                            run_bubbles,
                        )
                            .chain(),
                        update_brodator_targeting,
                        update_tankbro_tank,
                    )
                        .chain(),
                    (
                        debug_kill_player,
                        debug_demo_blast,
                        (update_player_life.run_if(no_boss_card), run_parachute).chain(),
                        debug_trigger_extraction,
                        (
                            enter_exit_portal,
                            blow_up_level,
                            (
                                update_laser_beams,
                                board_helicopters,
                                fly_helicopters,
                                carry_hero,
                                dress_helicopters,
                            )
                                .chain(),
                            update_extraction,
                            leave_level,
                        )
                            .chain(),
                        animate_victory_overlay,
                        (
                            update_eggs,
                            update_lit_barrels,
                            update_explosive_crates,
                            blow_up_pipes,
                            flash_lit_barrels,
                        )
                            .chain(),
                        update_barrel_explosions,
                        (run_tear_gas, apply_blind_pulses).chain(),
                        apply_freeze_pulse,
                        apply_panic_pulses,
                        (apply_explosions, splash_heroes).chain(),
                        update_block_collapse,
                        shake_loose_blocks,
                        (regrow_flesh, push_off_flesh, show_growth).chain(),
                        (rebuild_terrain, turn_machines, wobble_flesh).chain(),
                    )
                        .chain(),
                    (
                        run_brotality,
                        update_triggers,
                        update_falling_slabs,
                        update_falling_blocks,
                        update_rolling_boulders,
                        update_rolling_barrels,
                        (update_rescue_cages, update_remains).chain(),
                        (update_propane_rockets, push_off_tanks).chain(),
                        (burn_blocks, burn_units).chain(),
                    )
                        .chain(),
                    (
                        (bleed_slime, spill_slime, eat_blocks).chain(),
                        (drip_from_ceilings, burst_bodies, spawn_vfx, spawn_gore).chain(),
                        (update_biome_ambience, run_emitters, drift_motes).chain(),
                        update_swaying_foliage,
                        (update_vfx, fly_parts, fly_drops).chain(),
                        (
                            trail_blood,
                            stain_blocks,
                            grow_stains,
                            dress_stains,
                            splash_wall,
                        )
                            .chain(),
                        update_mission_fail,
                        follow_camera,
                        update_distortion_waves,
                        (
                            update_parallax_layers,
                            rain_denizens,
                            grow_sky_portal,
                            draw_sky_portal,
                        )
                            .chain(),
                        (update_weather, light_clouds, change_backdrops, fall_rain).chain(),
                    )
                        .chain(),
                )
                    .chain()
                    .run_if(is_playing),
                (
                    fly,
                    update_parallax_layers,
                    update_distortion_waves,
                    update_weather,
                )
                    .chain()
                    .run_if(is_flying),
                run_credits.run_if(is_credits),
                (apply_time_scale, update_card_look, update_heat_haze),
                (
                    sound_treads,
                    scrape_walls,
                    play_clips,
                    play_sfx,
                    update_music,
                    play_ambience,
                    flap_flags,
                    persist_progress,
                    toggle_fullscreen,
                    auto_screenshot,
                )
                    .chain(),
            )
                .chain(),
        )
        .run();
}

/// Debug hook: `BF_BLAST="x,y,r"` triggers one explosion on startup to
/// capture terrain-carving and background-wall visuals offscreen.
fn debug_demo_blast(mut done: Local<bool>, mut booms: MessageWriter<Explosion>) {
    if *done {
        return;
    }
    *done = true;
    let Ok(spec) = std::env::var("BF_BLAST") else {
        return;
    };
    let parts: Vec<f32> = spec
        .split(',')
        .filter_map(|p| p.trim().parse().ok())
        .collect();
    if parts.len() == 3 {
        booms.write(Explosion {
            pos: Vec2::new(parts[0], parts[1]),
            radius: parts[2],
            damage: 25,
            units: UnitBlast::new(parts[2] * 1.2, parts[2], 200.0, 300.0),
            ..default()
        });
    }
}

/// Debug hook: `BF_KILL_AT=<sec>` kills the hero once after N seconds to test
/// the death/fail/restart flow offscreen.
fn debug_kill_player(
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut done: Local<bool>,
    mut q: Query<&mut player::PlayerLife>,
) {
    if *done {
        return;
    }
    let Ok(at) = std::env::var("BF_KILL_AT")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .ok_or(())
    else {
        return;
    };
    *elapsed += time.delta_secs();
    if *elapsed < at {
        return;
    }
    *done = true;
    if let Ok(mut life) = q.single_mut() {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
}

/// Offscreen render target used when `BF_SCREENSHOT` is set: lets visual
/// parity checks work even while the macOS session screen is locked.
#[derive(Resource)]
struct OffscreenShot {
    handle: Handle<Image>,
    path: String,
}

fn exit_after_screenshot(_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}

fn auto_screenshot(
    mut commands: Commands,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut frames: Local<u32>,
    mut shot_taken: Local<bool>,
    offscreen: Option<Res<OffscreenShot>>,
) {
    if *shot_taken {
        return;
    }
    *frames += 1;
    *elapsed += time.delta_secs();
    let delay = std::env::var("BF_SHOT_DELAY")
        .ok()
        .and_then(|v| v.parse::<f32>().ok());
    if let Some(delay) = delay {
        if *elapsed < delay {
            return;
        }
    } else {
        let target = std::env::var("BF_SHOT_FRAME")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(30);
        if *frames != target {
            return;
        }
    }
    *shot_taken = true;
    if let Some(off) = offscreen {
        commands
            .spawn(Screenshot::image(off.handle.clone()))
            .observe(save_to_disk(off.path.clone()))
            .observe(exit_after_screenshot);
    } else if let Ok(path) = std::env::var("BF_SCREENSHOT") {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path))
            .observe(exit_after_screenshot);
    }
}

fn parse_fullscreen_flag(value: Option<&str>, screenshot_set: bool) -> WindowMode {
    if screenshot_set {
        return WindowMode::Windowed;
    }
    match value.map(str::trim) {
        Some(v)
            if v == "1"
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("yes")
                || v.eq_ignore_ascii_case("on") =>
        {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        }
        _ => WindowMode::Windowed,
    }
}

fn initial_window_mode() -> WindowMode {
    let val = std::env::var("BF_FULLSCREEN").ok();
    let screenshot_set = std::env::var_os("BF_SCREENSHOT").is_some();
    parse_fullscreen_flag(val.as_deref(), screenshot_set)
}

/// Toggle borderless fullscreen on `Alt+Enter`, `Cmd+F`, or `F11`.
fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let cmd = keys.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight]);
    let triggered = keys.just_pressed(KeyCode::F11)
        || (alt && keys.just_pressed(KeyCode::Enter))
        || (cmd && keys.just_pressed(KeyCode::KeyF));
    if !triggered {
        return;
    }
    if let Ok(mut window) = windows.single_mut() {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

/// The original opens windowed and maximized: full screen width with a title bar.
fn maximize_window(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if let Ok(mut window) = windows.single_mut()
        && window.mode == WindowMode::Windowed
    {
        window.set_maximized(true);
    }
}

fn setup(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    campaign: Res<CampaignState>,
    mut menu_state: ResMut<MenuState>,
    mut trigger_rt: ResMut<TriggerRuntime>,
    field_art: Option<Res<FieldArt>>,
) {
    let root = local_assets_dir();
    let level = load_mission_level(&root, campaign.index);
    menu_state.selected_mission = campaign.index;
    trigger_rt.reset(&level.triggers, false);
    let bg = L1Background::load_for_level(&root, &level, &mut images);
    let terrain_art = L1TerrainSprites::load(&root, &mut images);
    let bro_id = std::env::var("BF_BRO")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .or_else(|| {
            level
                .meta
                .forced_bros()
                .iter()
                .find_map(|&ht| assets::hero_type_to_bro_id(ht as i32))
        })
        .unwrap_or(0);
    let bro_def = *bro_defs::by_id(bro_id).unwrap_or(&bro_defs::BROS[0]);
    let rambro = PlayerSprites::load(&root, &mut images, &bro_def);
    let hud_sprites = HudSprites::load(&root, &mut images, &bro_def);
    let doodads = DoodadSprites::load(&root, &mut images);
    let interactive_sprites = InteractiveSprites::load(&root, &mut images);
    let final_boss_sprites = FinalBossSprites::load(&root, &mut images);
    let extraction_sprites = ExtractionSprites::load(&root, &mut images);
    let vfx_sprites = VfxSprites::load(&root, &mut images);
    let menu_assets = MenuAssets::load(&root, &mut images);
    let sound_bank = SoundBank::load(&asset_server);
    commands.insert_resource(CountdownArt::load(&root, &mut images));
    commands.insert_resource(SupplySprites::load(&root, &mut images));
    let saved = load_initial_save();
    let settings = saved
        .as_ref()
        .map(|s| GameSettings {
            volume_pct: s.volume_pct,
            mode: s.mode,
            keys: s.keys,
        })
        .unwrap_or_default();
    let progress = saved
        .as_ref()
        .map(|s| CampaignProgress {
            completed_missions: s.completed_missions.clone(),
            truck: s.truck,
            dirty: false,
        })
        .unwrap_or_default();
    let grid = TerrainGrid::load_for_campaign(&level, &progress, settings.mode, false);
    let terrain_hp = TerrainHealth::from_grid(&grid);

    // Optional static camera override (`BF_CAM="x,y"`) is applied immediately
    // on startup so parallax layers initialise at the exact capture coordinates.
    let initial_cam = std::env::var("BF_CAM")
        .ok()
        .and_then(|spec| {
            let (x, y) = spec.split_once(',')?;
            Some(Vec2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        })
        .unwrap_or_else(|| level.initial_camera());

    let offscreen = std::env::var("BF_SCREENSHOT").ok().map(|path| {
        let (w, h) = (1728u32, 990u32);
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = images.add(image);
        let target = RenderTarget::Image(ImageRenderTarget {
            handle: handle.clone(),
            scale_factor: 1.0,
        });
        commands.insert_resource(OffscreenShot { handle, path });
        target
    });

    let projection = Projection::Orthographic(OrthographicProjection {
        // CameraController.DefaultHalfWidth = 227 → 454 world units wide.
        scaling_mode: ScalingMode::FixedHorizontal {
            viewport_width: VIEW_HALF_WIDTH * 2.0,
        },
        ..OrthographicProjection::default_2d()
    });
    let mut cam_cmd = commands.spawn((
        Camera2d,
        Layer::Front.camera(),
        Layer::Front.mask(),
        // The quality settings of the original have no antialiasing either.
        Msaa::Off,
        projection.clone(),
        ParallaxCamera,
        DistortionUniform::default(),
        Transform::from_xyz(initial_cam.x, initial_cam.y, 0.0),
    ));
    if let Some(target) = &offscreen {
        cam_cmd.insert(target.clone());
    }
    let cam_entity = cam_cmd.id();
    spawn_other_cameras(&mut commands, cam_entity, &projection, offscreen.as_ref());

    spawn_hud(
        &mut commands,
        cam_entity,
        &hud_sprites,
        player::starting_ammo(&bro_def) as usize,
    );
    spawn_background(&mut commands, &bg, &level, initial_cam);
    spawn_terrain(&mut commands, &terrain_art, &grid, &level);
    spawn_intro_for_level(
        &mut commands,
        &terrain_art,
        Some(&extraction_sprites),
        &grid,
        &level,
    );
    spawn_player(&mut commands, &rambro, &level, &bro_def);
    spawn_doodads(&mut commands, &doodads, &terrain_art, &grid, &level);
    spawn_world_hazards_and_bosses(
        &mut commands,
        &doodads,
        Some(&extraction_sprites),
        &grid,
        &level,
    );
    spawn_interactive_and_bosses(&mut commands, &interactive_sprites, &grid, &level);
    spawn_final_bosses(
        &mut commands,
        &final_boss_sprites,
        &doodads,
        Some(&extraction_sprites),
        &grid,
        &level,
    );
    commands.insert_resource(Weather::new(level.biome_theme(), &level.meta));
    commands.insert_resource(interactive_sprites);
    commands.insert_resource(final_boss_sprites);
    // `level` is moved into a resource after spawning all world content.
    commands.insert_resource(bg);
    commands.insert_resource(terrain_art);
    commands.insert_resource(rambro);
    let unlocks = if let Some(ref s) = saved {
        player::BroUnlocks::from_save(
            s.freed_bros,
            s.unlocked.clone(),
            s.yet_to_be_played.clone(),
            bro_def.id,
        )
    } else {
        player::BroUnlocks::new_with_starting(bro_def.id)
    };
    spawn_level_force_fields(
        &mut commands,
        field_art.as_deref(),
        &level,
        settings.mode.is_hard(),
    );
    commands.insert_resource(ActiveBroDef(bro_def));
    commands.insert_resource(unlocks);
    commands.insert_resource(settings);
    commands.insert_resource(progress);
    commands.insert_resource(PlayerLives(1));
    commands.insert_resource(PendingBroSwitch::default());
    commands.insert_resource(CutsceneQueue(
        std::env::var("BF_CUTSCENE")
            .ok()
            .and_then(|v| v.parse().ok()),
    ));
    commands.insert_resource(CutsceneState::default());
    let mut seen_intros = SeenIntros::default();
    if let Some(slot) = seen_intros.0.get_mut(bro_def.id) {
        *slot = true;
    }
    commands.insert_resource(seen_intros);
    commands.insert_resource(hud_sprites);
    commands.insert_resource(doodads);
    commands.insert_resource(extraction_sprites);
    commands.insert_resource(ExtractionState::default());
    commands.insert_resource(vfx_sprites);
    commands.insert_resource(menu_assets);
    commands.insert_resource(CameraShake::default());
    commands.insert_resource(TimeSlow::default());
    commands.insert_resource(ActiveSpecialBuffs::default());
    commands.insert_resource(StrikeHits::default());
    commands.insert_resource(sound_bank);
    commands.insert_resource(MusicState::default());
    commands.insert_resource(grid);
    commands.insert_resource(terrain_hp);
    commands.insert_resource(ParallaxXOffset::default());
    commands.insert_resource(MissionFail::default());
    commands.insert_resource(TerrainDirty::default());
    commands.insert_resource(level);
}

#[cfg(test)]
mod fullscreen_tests {
    use super::*;

    #[test]
    fn parse_fullscreen_flag_respects_env_and_screenshot_override() {
        assert_eq!(parse_fullscreen_flag(None, false), WindowMode::Windowed);
        assert_eq!(
            parse_fullscreen_flag(Some("0"), false),
            WindowMode::Windowed
        );
        assert_eq!(
            parse_fullscreen_flag(Some("1"), false),
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
        assert_eq!(
            parse_fullscreen_flag(Some("true"), false),
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
        assert_eq!(parse_fullscreen_flag(Some("1"), true), WindowMode::Windowed);
    }

    #[test]
    fn toggle_fullscreen_responds_only_to_fullscreen_shortcuts() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>();
        app.add_systems(Update, toggle_fullscreen);
        let win = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();

        // Plain Enter and plain F must not toggle fullscreen.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyF);
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );

        // Alt+Enter toggles to BorderlessFullscreen.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::AltLeft);
            keys.press(KeyCode::Enter);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );

        // Cmd+F toggles back to Windowed.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::SuperLeft);
            keys.press(KeyCode::KeyF);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::Windowed
        );

        // F11 toggles to BorderlessFullscreen.
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            keys.press(KeyCode::F11);
        }
        app.update();
        assert_eq!(
            app.world().entity(win).get::<Window>().unwrap().mode,
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        );
    }
}
