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
mod app;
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
mod coop;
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
mod editor;
mod eggs;
mod enemies;
mod enter_portal;
mod exit_portal;
mod extra_modes;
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
mod net;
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
mod versus;
mod vfx;
mod villagers;
mod warlock;
mod weather;
mod world_map;
mod ziplines;

#[cfg(test)]
use bosses::InteractiveSprites;
#[cfg(test)]
use doodads::DoodadSprites;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn start_game() {
    console_error_panic_hook::set_once();
    app::run();
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn push_clipboard_paste(text: &str) {
    platformer_core::net::push_wasm_paste(text);
}

fn main() {
    #[cfg(target_arch = "wasm32")]
    {
        console_error_panic_hook::set_once();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        app::run();
    }
}
