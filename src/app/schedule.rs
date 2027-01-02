use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;
use platformer_core::remote_assets::assets_ready;

use crate::acid::{drop_remains, melt_enemies, melt_heroes, splash_heroes};
use crate::alarm_wave::run_alarm_waves;
use crate::alarms::{heed_alerts, run_alarms, touch_alarms, touch_enemies};
use crate::alien_ai::run_climbers;
use crate::alien_flesh::{push_off_flesh, regrow_flesh, show_growth, wobble_flesh};
use crate::alien_war::{muster, wage_war};
use crate::ambience::{flap_flags, play_ambience};
use crate::ambush::run_nests;
use crate::ammo_box::{run_ammo_boxes, update_supply_beacons};
use crate::audio::{play_clips, play_sfx, update_music};
use crate::beefy_satan::{fight_satan, strike_satan};
use crate::beehive::{buzz, fly_bees, run_beehives, strike_beehives};
use crate::beheading::run_headless;
use crate::block_fires::burn_blocks;
use crate::blood_falls::flow_blood;
use crate::blood_pool::{float_trash, ripple_blood};
use crate::bone_trap::{crumble_bone_traps, run_bones, stop_at_bones, strike_bones};
use crate::bone_worm::{bar_the_way, draw_bone_worms, raise_bone_worms, strike_bone_worms};
use crate::boomer::{burst_boomers, fly_vomit, vomit_at_hero, wobble_boomers};
use crate::boss_cutscene::{no_boss_card, start_boss_cutscene, update_boss_cutscene};
use crate::boss_strikes::strike_bulks;
use crate::bosses::{
    draw_brood_worms, press_elevator, press_elevator_buttons, run_elevators, run_giant_elevator,
    strike_alien_heart, strike_alien_turrets, strike_brood_worms, strike_dolf,
    strike_giant_boss_worms, update_alien_heart, update_alien_turrets,
    update_boss_airstrike_rockets, update_boss_tank, update_brood_worms, update_dolf,
    update_giant_boss_worms, update_giant_sandworms, update_mammoth_tank, update_pilotable_mechs,
    update_rail_boss, update_sandworm, update_walls_of_guns,
};
use crate::brotality::run_brotality;
use crate::cars::run_cars;
use crate::coop::{check_coop_high_five, handle_coop_drop_in};
use crate::corpse_cages::{strike_cages, update_cages};
use crate::countdown::{run_countdown, run_info_bar};
use crate::credits::{enter_credits, is_credits, run_credits};
use crate::cross::{fly_gulls, update_crosses};
use crate::cutscene::{start_cutscene, update_cutscene};
use crate::decor::{crumble, drop_pieces, lay_ledges, slide_impaled, strike_decor};
use crate::dogs::{feed_dogs, grow_dogs, lead_dogs, update_hell_dog_eggs};
use crate::doodads::{
    self, apply_blind_pulses, apply_explosions, apply_freeze_pulse, apply_panic_pulses, burn_units,
    flash_lit_barrels, push_off_tanks, resolve_doodad_hits, run_blindness, run_evil_grenades,
    run_shocks, run_tear_gas, strike_canopies, throw_heroes_up, update_brute_charges,
    update_checkpoint_flags, update_checkpoints, update_enemy_bullets, update_explosive_crates,
    update_falling_blocks, update_lit_barrels, update_mook_corpses, update_mooks,
    update_propane_rockets, update_pure_evil, update_remains, update_rescue, update_rescue_cages,
    update_rolling_barrels, update_saveme_bubbles, update_thrown_mooks,
};
use crate::doors::run_doors;
use crate::drips::drip_from_ceilings;
use crate::editor::{update_custom_campaigns_menu, update_level_editor};
use crate::eggs::update_eggs;
use crate::enemies::{hit_missiles, update_rockets, update_vehicles_and_bosses};
use crate::enter_portal::draw_enter_portal;
use crate::exit_portal::{
    blow_to_exit_portal, draw_exit_portal, draw_portals, dress_portals, enter_exit_portal,
    run_exit_portal, strike_exit_portal,
};
use crate::extra_modes::{
    update_explosion_run, update_extra_mode_hud, update_extra_modes_menu, update_film_mode,
    update_suicide_horde,
};
use crate::extraction::{
    animate_victory_overlay, blow_up_level, debug_trigger_extraction, leave_level,
    update_extraction,
};
use crate::face_hugger::{hug_heroes, hug_soldiers, leap_face_huggers};
use crate::final_bosses::update_final_bosses;
use crate::fireballs::{fly_fireballs, mark_falls};
use crate::flame_worm::leap_flame_worms;
use crate::flight::{fly, is_flying, take_off};
use crate::flow::{restart_level, reveal, update_mission_fail};
use crate::footsteps::{scrape_walls, sound_treads};
use crate::force_field::{draw_fields, grow_fields, strike_fields};
use crate::glow::update_card_look;
use crate::gore::{burst_bodies, fly_drops, fly_parts, spawn_gore};
use crate::grass::{cut_grass, draw_grass, hide_in_grass, stain_grass, sway_grass};
use crate::hanging::{hang_victims, update_ropes};
use crate::health_bar::update_health_bar;
use crate::hearing::hear_sounds;
use crate::heat_haze::update_heat_haze;
use crate::helicopter::{
    board_helicopters, carry_hero, dress_helicopters, fly_helicopters, strike_helicopters,
};
use crate::hell_air::{break_torches, drift_motes, run_emitters, sway_lanterns};
use crate::hell_brute::raise_flames;
use crate::hell_sky::rain_denizens;
use crate::hell_temple::{
    update_blood_altars, update_braziers, update_chandelier_chains, update_crushing_walls,
};
use crate::hud::{
    update_hud_avatar, update_hud_pips, update_hud_rescue_indicator, update_letterbox,
    update_top_text,
};
use crate::input::read_player_input;
use crate::intro::{update_heli_and_portal_intro, update_intro};
use crate::land_mine::update_land_mines;
use crate::laser_beam::update_laser_beams;
use crate::lost_soul::{burst_souls, fly_souls};
use crate::lurker::{hide_soldiers, leap_out, lurk};
use crate::maggots::crawl_maggots;
use crate::menu::{is_playing, tick_mission_stats, update_join_screen, update_menu_and_pause};
use crate::mook_doors::{run_alien_doors, send_mooks_out, walk_out};
use crate::mouth_pipes::{
    blow_up_pipes, carry_loads, feed_mouths, show_bulges, show_mouths, strike_mouths,
};
use crate::net::mirror::capture::capture_scene;
use crate::net::mirror::show::{fall_rain_of_host, lean_over, leave_mirror, show_mirror};
use crate::net::mirror::watches_host;
use crate::net::{
    NetSession, net_apply_inputs, net_client_leave, net_client_predict, net_confirm_mirror,
    net_flush_relay, net_host_broadcast, net_host_scene_sync, net_poll_and_dispatch,
    not_net_client, update_net_chat_hud, update_online_menu,
};
use crate::parallax::{change_backdrops, light_clouds, update_parallax_layers};
use crate::pigs::{fall_on_others, lay_backs, scare_pigs};
use crate::player::bros::return_zone::{run_return_zones, turn_shots};
use crate::player::parachute::run_parachute;
use crate::player::{
    apply_bro_switch, cycle_bro, follow_camera, lower_hanging_body, update_barrel_explosions,
    update_boondock_companions, update_brobocop_targeting, update_brochete_machetes,
    update_brodator_targeting, update_broveheart_sword, update_bullets, update_delay_explosions,
    update_desperabro_band, update_electric_zaps, update_flame_walls, update_flex_teleport,
    update_grenades, update_ground_waves, update_hologram_decoys, update_player,
    update_player_bubble, update_player_life, update_rc_cars, update_revived_allies, update_rider,
    update_special_buffs, update_special_retriggers, update_tankbro_tank, update_teleport_fx,
};
use crate::rain::fall_rain;
use crate::rolling_boulder::update_rolling_boulders;
use crate::save::persist_progress;
use crate::saw_blade::{hum_saw_blades, run_saw_blades, strike_saw_blades};
use crate::scout::{run_errands, run_scouts};
use crate::skulls::strike_heaps;
use crate::sky_portal::{draw_sky_portal, grow_sky_portal};
use crate::slime::{bleed_slime, eat_blocks, spill_slime};
use crate::soul_turret::{run_soul_turrets, strike_soul_turrets};
use crate::spikes::impale;
use crate::stains::{dress_stains, grow_stains, splash_wall, stain_blocks, trail_blood};
use crate::terrain::{
    rebuild_terrain, shake_loose_blocks, turn_machines, update_block_collapse, update_falling_slabs,
};
use crate::transformer::run_transformers;
use crate::triggers::{apply_time_scale, hold_players_still, update_triggers, walk_hero};
use crate::undead::{animate_rising, raise_undead};
use crate::undead_bomber::{burn_fuses, spark_fuses};
use crate::vehicles::artillery::{drive_artillery_trucks, strike_artillery_trucks};
use crate::vehicles::blimp::{fly_blimps, lay_blimp_platforms, open_parachutes, strike_blimps};
use crate::vehicles::drill_carrier::{run_drill_carriers, strike_drill_carriers};
use crate::vehicles::dump_truck::{drive_dump_trucks, strike_dump_trucks};
use crate::vehicles::gun_placement::{run_gun_placements, strike_gun_placements};
use crate::vehicles::hero_truck::drive_hero_truck;
use crate::vehicles::motorbike::{ride_motorbikes, strike_motorbikes};
use crate::vehicles::tanks::{dress_tanks, drive_tanks, strike_tanks};
use crate::vehicles::trucks::drive_trucks;
use crate::vehicles::{ride_roofs, sound_engines};
use crate::versus::{
    resolve_versus_pvp_hits, tag_attack_owners, update_hero_select, update_versus_collapse,
    update_versus_round, update_versus_score_screen,
};
use crate::vfx::{
    spawn_vfx, update_biome_ambience, update_distortion_waves, update_swaying_foliage, update_vfx,
};
use crate::villagers::{
    arm_villagers, free_prisoners, run_bubbles, run_villagers, strike_villagers,
};
use crate::warlock::{cast_spells, fly_spells, run_portals};
use crate::weather::update_weather;
use crate::ziplines::draw_ziplines;

use super::debug::{auto_screenshot, bootstrap_screenshot, debug_demo_blast, debug_kill_player};

pub(super) fn register_update_systems(app: &mut App) {
    app.add_systems(
        Update,
        (
            (
                net_poll_and_dispatch,
                update_menu_and_pause,
                update_online_menu,
                update_extra_modes_menu,
                update_custom_campaigns_menu,
                update_level_editor,
                update_parallax_layers.run_if(|s: Option<Res<crate::menu::GameScreen>>| {
                    s.is_some_and(|g| *g == crate::menu::GameScreen::Editor)
                }),
                update_join_screen,
                (update_hero_select, update_versus_score_screen)
                    .chain()
                    .run_if(not_net_client),
                update_net_chat_hud,
                update_extra_mode_hud,
            )
                .chain(),
            (net_client_leave, leave_mirror).chain(),
            take_off,
            enter_credits,
            restart_level,
            net_host_scene_sync,
            reveal,
            (read_player_input, net_apply_inputs).chain().run_if(
                |s: Option<Res<crate::menu::GameScreen>>, net: Option<Res<NetSession>>| {
                    let online = net.is_some_and(|n| n.is_online());
                    s.is_some_and(|g| {
                        *g == crate::menu::GameScreen::Playing
                            || (online
                                && matches!(
                                    *g,
                                    crate::menu::GameScreen::Paused
                                        | crate::menu::GameScreen::HeroSelect
                                ))
                    })
                },
            ),
            (
                (
                    handle_coop_drop_in,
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
                    (update_player, check_coop_high_five, update_flex_teleport).chain(),
                    (
                        tag_attack_owners,
                        resolve_versus_pvp_hits,
                        update_versus_collapse,
                        update_versus_round,
                    )
                        .chain(),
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
                    update_suicide_horde,
                    update_mission_fail,
                    follow_camera,
                    update_explosion_run,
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
                .run_if(is_playing)
                .run_if(not_net_client),
            (
                net_host_broadcast,
                net_client_predict,
                net_confirm_mirror,
                show_mirror,
                fall_rain_of_host.run_if(watches_host),
            )
                .chain(),
            (
                fly,
                update_parallax_layers,
                update_distortion_waves,
                update_weather,
            )
                .chain()
                .run_if(is_flying)
                .run_if(not_net_client),
            run_credits.run_if(is_credits).run_if(not_net_client),
            (
                apply_time_scale,
                update_film_mode,
                update_card_look.run_if(not_net_client),
                update_heat_haze.run_if(not(watches_host)),
            )
                .chain(),
            (
                sound_treads,
                scrape_walls,
                play_clips,
                play_sfx,
                (update_music, play_ambience, flap_flags)
                    .chain()
                    .run_if(not(watches_host)),
                persist_progress,
                auto_screenshot,
            )
                .chain(),
        )
            .chain()
            .run_if(assets_ready),
    );
    app.add_systems(Update, bootstrap_screenshot.run_if(not(assets_ready)));
    app.add_systems(
        PostUpdate,
        lean_over
            .after(TransformSystems::Propagate)
            .before(VisibilitySystems::CheckVisibility),
    );
    app.add_systems(
        PostUpdate,
        (capture_scene, net_flush_relay)
            .chain()
            .after(TransformSystems::Propagate)
            .after(VisibilitySystems::VisibilityPropagate)
            .run_if(assets_ready),
    );
}
