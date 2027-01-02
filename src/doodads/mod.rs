//! What the levels place and what moves in them: cages, checkpoints, Satan, the
//! enemies with their bullets, and blocks that burn, fall, and roll.
//!
//! Sprites come from the original prefab compositions:
//! - `blockPrefabCage` (`CageBig` + `Hobro` + `SaveMe`) and its broken variant.
//! - `checkPointPrefab` (`FlagPole` + 33-frame `Flag` sheet, hidden until use).
//! - `satan` (`BROVIL_anim`, idle + laugh frames 17..20).
//! - `mook` (`mook2_anim` + `mook_gun_anim`).

#![allow(clippy::type_complexity)]

mod alien_cage;
mod barrels;
mod blindness;
mod brutes;
mod cages;
mod checkpoints;
mod corpses;
mod enemy_bullets;
mod evil_grenades;
mod explosions;
mod fall_damage;
mod falling_blocks;
mod fire;
mod hits;
mod mook_kinds;
mod mook_mind;
mod mook_spawn;
mod mooks;
mod pulses;
mod pure_evil;
mod reflexes;
mod shocks;
mod tear_gas;
#[cfg(test)]
mod tests;
mod thrown_mooks;

use std::collections::HashMap;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

pub use alien_cage::{ALIEN_CAGE, update_remains};
#[cfg(test)]
pub use alien_cage::{Quiver, Remains};
#[cfg(test)]
pub use barrels::BarrelWarning;
pub use barrels::{
    PropaneRocket, flash_lit_barrels, push_off_tanks, update_explosive_crates, update_lit_barrels,
    update_propane_rockets, update_rolling_barrels,
};
pub use blindness::{BLIND_TIME, BlindPulse, Stray, apply_blind_pulses, run_blindness};
pub(crate) use blindness::{blind, stun};
pub(crate) use brutes::batter_mook;
pub use brutes::update_brute_charges;
pub use cages::{
    CAGE_HALF, Cage, Rescue, spawn_parachuted_ammo_crate, spawn_parachuted_cage, strike_canopies,
    update_rescue, update_rescue_cages, update_saveme_bubbles,
};
#[cfg(test)]
pub use cages::{CrateCanopy, CrateParachute, SaveMeBubble};
#[cfg(test)]
pub use checkpoints::CheckpointFlag;
pub use checkpoints::{Checkpoint, update_checkpoint_flags, update_checkpoints};
pub use corpses::{MookCorpse, revive_corpse, update_mook_corpses};
pub(crate) use corpses::{fell_mook, spawn_mook_corpse};
pub use enemy_bullets::{EnemyBullet, WildBullet, update_enemy_bullets};
pub use evil_grenades::{
    Dropped, EvilGrenade, drop_another, launch_medium_grenade, run_evil_grenades,
};
pub(crate) use explosions::show_debris;
pub use explosions::{apply_explosions, throw_heroes_up};
pub use falling_blocks::update_falling_blocks;
pub use fire::{Blaze, GROUND_FIRE, GROUND_FIRE_RATE, burn_units, is_flame};
pub use hits::resolve_doodad_hits;
pub use mook_kinds::MookKind;
pub use mook_mind::{Foe, Nature};
pub(crate) use mook_spawn::{MOOK_CANOPY, canopy_sprite, spawn_parachute};
pub use mook_spawn::{spawn_mook_entity, spawn_mook_with_vel};
pub(crate) use mooks::{
    MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL, crush, settle, trigger_suicide_detonation,
    unit_in_reach, wall_ahead,
};
pub use mooks::{Mook, MookExtra, MookGun, MookParachute, update_mooks};
pub use pulses::{apply_freeze_pulse, apply_panic_pulses};
pub(crate) use pulses::{disarm_shield, scare};
#[cfg(test)]
pub use pure_evil::MookGeneral;
pub use pure_evil::{PureEvil, SatanAi, spawn_mook_general, update_pure_evil};
pub use shocks::{Shock, plasma_after, run_shocks};
pub(crate) use tear_gas::burst_gas;
pub use tear_gas::{GAS_GRENADE, run_tear_gas};
#[cfg(test)]
pub use tear_gas::{GasCloud, GasVent};
pub(crate) use thrown_mooks::back_flying_cell;
pub use thrown_mooks::{ThrownMook, update_thrown_mooks};

use crate::acid::AcidSprites;
use crate::ambush::{NEST, dig_nest};
use crate::assets::{L1TerrainSprites, read_rgba_file, rgba_to_image};
use crate::beehive::{hang_beehive, is_beehive};
use crate::beheading::{HeadlessSprites, Victim};
use crate::blood_falls::pour_blood;
use crate::blood_pool::{Fluid, fill_pit};
use crate::bone_trap::{BONE_TRAP, set_bone_trap};
use crate::bone_worm::bury_bone_worm;
use crate::climbers::cling;
use crate::coop::{PlayerSlot, slot_of};
use crate::cross::land_gull;
use crate::cutscene::CutsceneState;
use crate::decor::{GRASS, TOWER, perch_gulls, raise_towers, sheets, spawn_decor};
use crate::drips::wet_ceilings;
use crate::eggs;
use crate::extraction::ExtractionState;
use crate::hanging::{chance, hang_over_pit};
use crate::hell_air::place_decoration;
use crate::level::{Doodad, LevelData};
use crate::maggots::place_worm;
use crate::mouth_pipes::spawn_mouths;
use crate::parallax::TILE;
use crate::pigs::place_pig;
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::scenes::Role;
use crate::skulls::pile_skulls;
use crate::terrain::TerrainGrid;
use crate::undead::lay_undead;
use crate::villagers::{VillagerSprites, place_captive, place_villager};
use crate::ziplines::hang_ziplines;
use cages::spawn_level_cage;
use checkpoints::{spawn_air_drop, spawn_checkpoint};
use mook_spawn::pick_mook_kind;
use pure_evil::spawn_pure_evil;
pub use pure_evil::spawn_satan;

pub const Z_DOODAD: f32 = -120.0;

/// `zOffset`: every enemy is behind the hero, the bosses at `Z_ENEMY + 4.8` too.
pub const Z_ENEMY: f32 = -96.0;
pub const Z_ENEMY_BULLET: f32 = -84.0;

/// Extra sprite handles for gameplay doodads, enemies, hazards, and vehicles.
#[derive(Resource, Clone, Default)]
pub struct DoodadSprites {
    pub satan: Handle<Image>,
    pub mook_general: Handle<Image>,
    pub mook_body: Handle<Image>,
    pub mook_gun: Handle<Image>,
    pub mook_suicide: Handle<Image>,
    pub mook_suicide_big: Handle<Image>,
    pub mook_big: Handle<Image>,
    pub mook_big_gun: Handle<Image>,
    pub mook_dog: Handle<Image>,
    pub mook_shield: Handle<Image>,
    pub mook_scout: Handle<Image>,
    /// Without his binoculars.
    pub mook_scout_disarmed: Handle<Image>,
    pub rambro_face: Handle<Image>,
    pub alarm_bubble: Handle<Image>,
    pub mook_grenadier: Handle<Image>,
    /// `GrenadeEvilSmall` and its glow.
    pub evil_grenade: [Handle<Image>; 2],
    pub mook_bazooka: Handle<Image>,
    pub mook_bazooka_gun: Handle<Image>,
    pub mook_jetpack: Handle<Image>,
    pub mook_jetpack_bazooka: Handle<Image>,
    pub snake: Handle<Image>,
    pub agent: Handle<Image>,
    pub enemy_rocket: Handle<Image>,
    pub mook_tank_chassis: Handle<Image>,
    pub mook_tank_rocket_hole: Handle<Image>,
    /// By [`crate::vehicles::tanks::TankKind`].
    pub mook_tank_turrets: [Handle<Image>; 3],
    pub mook_truck: Handle<Image>,
    pub mook_kopter: Handle<Image>,
    pub land_mine: Handle<Image>,
    pub mine_sign: Handle<Image>,
    pub spikes: Handle<Image>,
    pub spikes_front: Handle<Image>,
    pub hell_spikes: Handle<Image>,
    pub hell_spikes_front: Handle<Image>,
    pub rolling_boulder: Handle<Image>,
    /// Of the jungle, the desert, and the cities.
    pub doors: [Handle<Image>; 3],
    pub mook_parachute: Handle<Image>,
    pub propane_barrel: Handle<Image>,
    pub bullet: Handle<Image>,
    pub saveme_sheet: Handle<Image>,
    pub hobro_sheet: Handle<Image>,
    pub mook_skinless: Handle<Image>,
    pub mook_skinless_gun: Handle<Image>,
    pub mook_undead: Handle<Image>,
    pub mook_undead_gun: Handle<Image>,
    pub mega_dog: Handle<Image>,
    pub hell_dog: Handle<Image>,
    pub hell_dog_egg: Handle<Image>,
    pub undead_bomber: Handle<Image>,
    pub warlock: Handle<Image>,
    pub warlock_spell: Handle<Image>,
    pub warlock_portal: Handle<Image>,
    pub hell_boomer: Handle<Image>,
    pub soul_catcher: Handle<Image>,
    pub hell_brute: Handle<Image>,
    pub hell_brute_gun: Handle<Image>,
    pub lost_soul: Handle<Image>,
    pub flame_worm_head: Handle<Image>,
    pub flame_worm: Handle<Image>,
    pub bone_worm_head: Handle<Image>,
    /// By the heat, and the destroyed one.
    pub bone_worm: [Handle<Image>; 5],
    pub worm_fireball: Handle<Image>,
    pub fall_cross: Handle<Image>,
    pub heavy_shell: Handle<Image>,
    pub vomit: Handle<Image>,
    pub slime_drop: Handle<Image>,
    pub egg: Handle<Image>,
    pub acid_egg: Handle<Image>,
    pub acid_egg_warning: Handle<Image>,
    pub maggot: Handle<Image>,
    pub maggot_small: Handle<Image>,
    pub worm: Handle<Image>,
    pub pig: Handle<Image>,
    pub bro_in_acid: Handle<Image>,
    pub bro_melting: Handle<Image>,
    pub alien_facehugger: Handle<Image>,
    pub alien_xenomorph: Handle<Image>,
    pub alien_brute: Handle<Image>,
    pub alien_melter: Handle<Image>,
    pub alien_mosquito: Handle<Image>,
    pub rope: Handle<Image>,
    pub rope_end: Handle<Image>,
    pub chain: Handle<Image>,
    pub corpse_cages: Handle<Image>,
    pub saw_blade: Handle<Image>,
    pub saw_blade_hell: Handle<Image>,
    pub saw_blade_broken: Handle<Image>,
    pub beehive: Handle<Image>,
    pub beehive_rope: Handle<Image>,
    pub mouth_gibs: Handle<Image>,
    pub helicopter_gibs: Handle<Image>,
    pub black_smoke: [Handle<Image>; 2],
    pub bone_trap: Handle<Image>,
    /// By the [`crate::bone_trap::Stain`].
    pub bone_gibs: [Handle<Image>; 3],
    pub motorbike: Handle<Image>,
    pub artillery_truck: Handle<Image>,
    pub dump_truck: Handle<Image>,
    pub gun_placement: Handle<Image>,
    pub gun_placement_gun: Handle<Image>,
    pub drill_carrier: Handle<Image>,
    pub drill_top: Handle<Image>,
    pub drill_top_bloody: Handle<Image>,
    pub blimp: Handle<Image>,
    pub blimp_balloon: Handle<Image>,
    pub soul_turret: Handle<Image>,
    pub soul_turret_motor: Handle<Image>,
    pub soul_turret_wall: Handle<Image>,
    pub villagers: VillagerSprites,
    pub ammo: crate::ammo_box::AmmoSprites,
    pub headless: HeadlessSprites,
    pub acid: AcidSprites,
    pub hell_smoke: Handle<Image>,
    pub bone_torches: Handle<Image>,
    pub blood_pool: Handle<Image>,
    pub water_pool: Handle<Image>,
    pub torture_devices: Handle<Image>,
    pub seagull: Handle<Image>,
    pub crushing_wall: Handle<Image>,
    pub blood_altar_base: Handle<Image>,
    pub blood_altar_skull: Handle<Image>,
    pub blood_altar_progress: Handle<Image>,
    pub blood_altar_anim: Handle<Image>,
    pub oval_office_props: Handle<Image>,
    pub america_tv_screen: Handle<Image>,
    pub decor: HashMap<&'static str, Handle<Image>>,
}

impl DoodadSprites {
    /// A sheet of the breakable decorations.
    pub fn decor(&self, sheet: &str) -> Handle<Image> {
        self.decor.get(sheet).cloned().unwrap_or_default()
    }

    /// The sheet of an enemy, alive and dead.
    pub fn gun_sheet(&self, kind: MookKind) -> &Handle<Image> {
        match kind {
            MookKind::RiotShield => &self.mook_shield,
            MookKind::BigGuy => &self.mook_big_gun,
            MookKind::HellBigGuy => &self.hell_brute_gun,
            MookKind::Bazooka | MookKind::JetpackBazooka => &self.mook_bazooka_gun,
            MookKind::Skinless => &self.mook_skinless_gun,
            MookKind::Undead => &self.mook_undead_gun,
            _ => &self.mook_gun,
        }
    }

    pub fn body(&self, who: impl Into<Victim>) -> &Handle<Image> {
        let who = who.into();
        let kind = who.kind;
        if let (true, Some(sheet)) = (who.headless, self.headless.body(kind)) {
            return sheet;
        }
        match kind {
            MookKind::Regular | MookKind::RiotShield => &self.mook_body,
            MookKind::Suicide => &self.mook_suicide,
            MookKind::SuicideBig => &self.mook_suicide_big,
            MookKind::BigGuy => &self.mook_big,
            MookKind::Scout if who.disarmed => &self.mook_scout_disarmed,
            MookKind::Scout => &self.mook_scout,
            MookKind::Dog => &self.mook_dog,
            MookKind::Grenadier => &self.mook_grenadier,
            MookKind::Bazooka => &self.mook_bazooka,
            MookKind::Jetpack => &self.mook_jetpack,
            MookKind::JetpackBazooka => &self.mook_jetpack_bazooka,
            MookKind::Snake => &self.snake,
            MookKind::Agent => &self.agent,
            MookKind::Skinless => &self.mook_skinless,
            MookKind::Undead => &self.mook_undead,
            MookKind::MegaDog => &self.mega_dog,
            MookKind::HellDog => &self.hell_dog,
            MookKind::UndeadBomber => &self.undead_bomber,
            MookKind::Warlock => &self.warlock,
            MookKind::HellBoomer => &self.hell_boomer,
            MookKind::SoulCatcher => &self.soul_catcher,
            MookKind::HellBigGuy => &self.hell_brute,
            MookKind::LostSoul => &self.lost_soul,
            MookKind::AlienFaceHugger => &self.alien_facehugger,
            MookKind::AlienXenomorph => &self.alien_xenomorph,
            MookKind::AlienBrute => &self.alien_brute,
            MookKind::AlienMelter => &self.alien_melter,
            MookKind::AlienMosquito => &self.alien_mosquito,
            MookKind::Pig => &self.pig,
            MookKind::Villager(look) => self.villagers.body(look),
        }
    }

    pub fn load(root: &std::path::Path, images: &mut Assets<Image>) -> Self {
        Self::load_filtered(root, images, DoodadNeed::ALL, sheets())
    }

    /// Loads only the enemy, vehicle, hazard, villager, and decor sprite sheets
    /// that `level` and `grid` can actually spawn.
    pub fn load_for_level(
        root: &std::path::Path,
        level: &LevelData,
        grid: &TerrainGrid,
        images: &mut Assets<Image>,
    ) -> Self {
        let need = DoodadNeed::for_level(level, grid);
        let decor_sheets = crate::decor::sheets_for_level(level, grid);
        Self::load_filtered(root, images, need, decor_sheets)
    }

    fn load_filtered(
        root: &std::path::Path,
        images: &mut Assets<Image>,
        need: DoodadNeed,
        decor_sheets: std::collections::BTreeSet<&'static str>,
    ) -> Self {
        let load = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(err) => {
                    error!(%err);
                    images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false))
                }
            }
        };
        let load_if = |cond: bool, rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            if cond {
                load(rel, images)
            } else {
                Handle::default()
            }
        };
        let load_opt = |cond: bool,
                        rel: &str,
                        images: &mut Assets<Image>,
                        fallback: &Handle<Image>|
         -> Handle<Image> {
            if !cond {
                return Handle::default();
            }
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => fallback.clone(),
            }
        };
        let mook_body = load("enemies/mook_body.rgba", images);
        let mook_dog = load_if(need.dog, "props/mook_dog.rgba", images);
        let mook_gun = load("enemies/mook_gun.rgba", images);
        let acid_mask = if need.acid {
            [
                true,
                need.big_guy || need.hell,
                need.grenadier,
                need.dog || need.hell,
                need.dog,
                need.hell,
            ]
        } else {
            [false; 6]
        };
        let headless_mask = [
            true,
            need.jetpack,
            need.suicide,
            need.big_guy || need.suicide_big,
            need.hell,
            need.grenadier,
            need.hell,
        ];
        Self {
            satan: load_if(need.satan, "enemies/satan_body.rgba", images),
            mook_general: load_if(need.mook_general, "props/mook_general.rgba", images),
            mook_skinless: load_opt(
                need.skinless,
                "biomes/enemies/mook_skinless.rgba",
                images,
                &mook_body,
            ),
            mook_skinless_gun: load_opt(
                need.skinless,
                "biomes/enemies/mook_skinless_gun.rgba",
                images,
                &mook_gun,
            ),
            mook_undead: load_if(need.hell, "biomes/enemies/mook_undead.rgba", images),
            mook_undead_gun: load_if(need.hell, "biomes/enemies/mook_undead_gun.rgba", images),
            mega_dog: load_if(need.dog, "biomes/enemies/mega_dog.rgba", images),
            hell_dog: load_if(need.hell, "biomes/enemies/hell_dog.rgba", images),
            hell_dog_egg: load_if(need.hell, "biomes/enemies/hell_dog_egg.rgba", images),
            undead_bomber: load_if(need.hell, "biomes/enemies/undead_bomber.rgba", images),
            warlock: load_if(need.hell, "biomes/enemies/warlock.rgba", images),
            warlock_spell: load_if(need.hell, "biomes/enemies/warlock_spell.rgba", images),
            warlock_portal: load_if(need.hell, "biomes/enemies/warlock_portal.rgba", images),
            hell_boomer: load_if(need.hell, "biomes/enemies/hell_boomer.rgba", images),
            soul_catcher: load_if(need.hell, "biomes/enemies/soul_catcher.rgba", images),
            hell_brute: load_if(need.hell, "biomes/enemies/hell_brute.rgba", images),
            hell_brute_gun: load_if(need.hell, "biomes/enemies/hell_brute_gun.rgba", images),
            lost_soul: load_if(need.hell, "biomes/enemies/hell_lost_soul.rgba", images),
            flame_worm_head: load_if(need.hell, "biomes/enemies/flame_worm_head.rgba", images),
            flame_worm: load_if(need.hell, "biomes/enemies/flame_worm.rgba", images),
            bone_worm_head: load_if(need.hell, "biomes/enemies/bone_worm_head.rgba", images),
            bone_worm: ["", "_1", "_2", "_3", "_destroyed"].map(|look| {
                load_if(
                    need.hell,
                    &format!("biomes/enemies/bone_worm{look}.rgba"),
                    images,
                )
            }),
            worm_fireball: load_if(need.hell, "biomes/enemies/worm_fireball.rgba", images),
            fall_cross: load_if(
                need.bombardment || need.hell || need.artillery,
                "biomes/interactive/bombardment_cross.rgba",
                images,
            ),
            heavy_shell: load_if(
                need.bombardment || need.hell || need.artillery,
                "biomes/interactive/heavy_shell.rgba",
                images,
            ),
            vomit: load_if(need.alien || need.hell, "biomes/enemies/vomit.rgba", images),
            slime_drop: load_if(
                need.alien || need.acid,
                "biomes/enemies/slime_drop.rgba",
                images,
            ),
            egg: load_if(need.alien, "biomes/enemies/alien_egg.rgba", images),
            acid_egg: load_if(
                need.alien,
                "biomes/enemies/alien_egg_explosive.rgba",
                images,
            ),
            acid_egg_warning: load_if(need.alien, "biomes/enemies/alien_egg_warning.rgba", images),
            maggot: load_if(
                need.alien || need.hell,
                "biomes/enemies/maggot.rgba",
                images,
            ),
            maggot_small: load_if(
                need.alien || need.hell,
                "biomes/enemies/maggot_small.rgba",
                images,
            ),
            worm: load_if(need.alien, "biomes/enemies/worm.rgba", images),
            pig: load_if(need.pig, "biomes/enemies/pig.rgba", images),
            bro_in_acid: load_if(need.acid, "biomes/enemies/bro_in_acid.rgba", images),
            bro_melting: load_if(need.acid, "biomes/enemies/bro_melting.rgba", images),
            alien_facehugger: load_opt(
                need.alien,
                "biomes/enemies/alien_facehugger.rgba",
                images,
                &mook_dog,
            ),
            alien_xenomorph: load_opt(
                need.alien,
                "biomes/enemies/alien_xenomorph.rgba",
                images,
                &mook_body,
            ),
            alien_brute: load_opt(
                need.alien,
                "biomes/enemies/alien_brute.rgba",
                images,
                &mook_body,
            ),
            alien_melter: load_opt(
                need.alien,
                "biomes/enemies/alien_melter.rgba",
                images,
                &mook_body,
            ),
            alien_mosquito: load_opt(
                need.alien,
                "biomes/enemies/alien_mosquito.rgba",
                images,
                &mook_body,
            ),
            rope: load("hanging/rope.rgba", images),
            rope_end: load("hanging/rope_end.rgba", images),
            chain: load("hanging/chain.rgba", images),
            corpse_cages: load_if(need.corpse_cages, "hanging/cages.rgba", images),
            saw_blade: load_if(need.saw_blade, "biomes/interactive/saw_blade.rgba", images),
            saw_blade_hell: load_if(
                need.saw_blade && need.hell,
                "biomes/interactive/saw_blade_hell.rgba",
                images,
            ),
            saw_blade_broken: load_if(
                need.saw_blade,
                "biomes/interactive/saw_blade_broken.rgba",
                images,
            ),
            beehive: load_if(need.beehive, "biomes/interactive/beehive.rgba", images),
            beehive_rope: load_if(need.beehive, "biomes/interactive/beehive_rope.rgba", images),
            mouth_gibs: load("vfx/mouth_gibs.rgba", images),
            helicopter_gibs: load("vfx/helicopter_gibs.rgba", images),
            black_smoke: [1, 2].map(|i| load(&format!("vfx/black_smoke_{i}.rgba"), images)),
            bone_trap: load_if(need.hell, "biomes/interactive/bone_trap.rgba", images),
            bone_gibs: ["bone_gibs", "bone_gibs_red", "bone_gibs_green"]
                .map(|name| load_if(need.hell, &format!("vfx/{name}.rgba"), images)),
            motorbike: load_if(need.motorbike, "biomes/interactive/motorbike.rgba", images),
            artillery_truck: load_if(
                need.artillery,
                "biomes/interactive/artillery_truck.rgba",
                images,
            ),
            dump_truck: load_if(need.dump_truck, "props/mook_dump_truck.rgba", images),
            gun_placement: load_if(need.gun_placement, "props/mook_gun_placement.rgba", images),
            gun_placement_gun: load_if(
                need.gun_placement,
                "props/mook_gun_placement_gun.rgba",
                images,
            ),
            drill_carrier: load_if(need.drill, "biomes/interactive/drill_carrier.rgba", images),
            drill_top: load_if(need.drill, "biomes/interactive/drill_top.rgba", images),
            drill_top_bloody: load_if(
                need.drill,
                "biomes/interactive/drill_top_bloody.rgba",
                images,
            ),
            blimp: load_if(need.blimp, "biomes/interactive/blimp.rgba", images),
            blimp_balloon: load_if(need.blimp, "biomes/interactive/blimp_balloon.rgba", images),
            soul_turret: load_if(need.hell, "biomes/interactive/soul_turret.rgba", images),
            soul_turret_motor: load_if(
                need.hell,
                "biomes/interactive/soul_turret_motor.rgba",
                images,
            ),
            soul_turret_wall: load_if(
                need.hell,
                "biomes/interactive/soul_turret_wall.rgba",
                images,
            ),
            villagers: VillagerSprites::load_filtered(
                |path| load(path, images),
                need.villagers_city_hell,
                need.villagers_america,
                need.captives,
            ),
            ammo: crate::ammo_box::AmmoSprites::load(|path| load(path, images)),
            headless: HeadlessSprites::load_filtered(|path| load(path, images), headless_mask),
            acid: AcidSprites::load_filtered(|path| load(path, images), acid_mask),
            hell_smoke: load_if(need.hell, "biomes/interactive/hell_smoke.rgba", images),
            bone_torches: load_if(need.hell, "biomes/interactive/bone_torches.rgba", images),
            blood_pool: load_if(need.hell, "biomes/interactive/blood_pool.rgba", images),
            water_pool: load("vfx/water_pool.rgba", images),
            torture_devices: load_if(
                need.hell || need.captives,
                "biomes/interactive/torture_devices.rgba",
                images,
            ),
            seagull: load("biomes/interactive/seagull.rgba", images),
            crushing_wall: load_if(need.hell, "biomes/interactive/crushing_wall.rgba", images),
            blood_altar_base: load_if(
                need.hell,
                "biomes/interactive/blood_altar_base.rgba",
                images,
            ),
            blood_altar_skull: load_if(
                need.hell,
                "biomes/interactive/blood_altar_skull.rgba",
                images,
            ),
            blood_altar_progress: load_if(
                need.hell,
                "biomes/interactive/blood_altar_progress.rgba",
                images,
            ),
            blood_altar_anim: load_if(
                need.hell,
                "biomes/interactive/blood_altar_anim.rgba",
                images,
            ),
            oval_office_props: load_if(
                need.america,
                "biomes/interactive/oval_office_props.rgba",
                images,
            ),
            america_tv_screen: load_if(
                need.america,
                "biomes/interactive/america_tv_screen.rgba",
                images,
            ),
            decor: decor_sheets
                .into_iter()
                .map(|sheet| (sheet, load(sheet, images)))
                .collect(),
            mook_body,
            mook_gun,
            mook_suicide: load_if(need.suicide, "props/mook_suicide.rgba", images),
            mook_suicide_big: load_if(need.suicide_big, "props/mook_suicide_big.rgba", images),
            mook_big: load_if(need.big_guy, "props/mook_big.rgba", images),
            mook_big_gun: load_if(need.big_guy, "props/mook_big_gun.rgba", images),
            mook_dog,
            mook_shield: load_if(need.shield, "props/mook_shield.rgba", images),
            mook_scout: load_if(need.scout, "props/mook_scout.rgba", images),
            mook_scout_disarmed: load_if(need.scout, "props/mook_scout_disarmed.rgba", images),
            rambro_face: load("props/rambro_face.rgba", images),
            alarm_bubble: load("biomes/interactive/alarm_bubble.rgba", images),
            mook_grenadier: load_if(need.grenadier, "props/mook_grenadier.rgba", images),
            evil_grenade: ["", "_glow"]
                .map(|look| load(&format!("vfx/evil_grenade{look}.rgba"), images)),
            mook_bazooka: load_if(need.bazooka, "props/mook_bazooka.rgba", images),
            mook_bazooka_gun: load_if(
                need.bazooka || need.jetpack_bazooka,
                "props/mook_bazooka_gun.rgba",
                images,
            ),
            mook_jetpack: load_if(need.jetpack, "props/mook_jetpack.rgba", images),
            mook_jetpack_bazooka: load_if(
                need.jetpack_bazooka,
                "enemies/mook_jetpack_bazooka.rgba",
                images,
            ),
            snake: load_if(need.snake, "enemies/snake.rgba", images),
            agent: load_if(need.agent, "enemies/agent.rgba", images),
            enemy_rocket: load("props/enemy_rocket.rgba", images),
            mook_tank_chassis: load_if(need.tank, "props/mook_tank_chassis.rgba", images),
            mook_tank_rocket_hole: load_if(need.tank, "props/mook_tank_rocket_hole.rgba", images),
            mook_tank_turrets: [
                load_if(need.tank, "props/mook_tank_rocket_turret.rgba", images),
                load_if(need.tank, "props/mook_tank_launcher_turret.rgba", images),
                load_if(need.tank, "enemies/mook_tank_rhinocannon.rgba", images),
            ],
            mook_truck: load_if(need.truck, "props/mook_truck.rgba", images),
            mook_kopter: load_if(need.kopter, "props/mook_kopter_chassis.rgba", images),
            land_mine: load_if(need.mines, "props/land_mine.rgba", images),
            mine_sign: load_if(need.mines, "props/mine_sign.rgba", images),
            spikes: load_if(need.spikes, "props/spikes.rgba", images),
            spikes_front: load_if(need.spikes, "props/spikes_front.rgba", images),
            hell_spikes: load_if(need.hell_spikes, "props/hell_spikes.rgba", images),
            hell_spikes_front: load_if(need.hell_spikes, "props/hell_spikes_front.rgba", images),
            rolling_boulder: load_if(need.boulder, "props/rolling_boulder.rgba", images),
            doors: ["jungle", "desert", "urban"]
                .map(|theme| load_if(need.doors, &format!("props/door_{theme}.rgba"), images)),
            mook_parachute: load("props/mook_parachute.rgba", images),
            propane_barrel: load("props/propane_barrel.rgba", images),
            bullet: load("bros/rambro_bullet.rgba", images),
            saveme_sheet: load("env/l1/cage_saveme_sheet.rgba", images),
            hobro_sheet: load("props/hobro_sheet.rgba", images),
        }
    }
}

#[derive(Default, Clone, Copy)]
struct DoodadNeed {
    satan: bool,
    mook_general: bool,
    suicide: bool,
    suicide_big: bool,
    big_guy: bool,
    dog: bool,
    shield: bool,
    scout: bool,
    grenadier: bool,
    bazooka: bool,
    jetpack: bool,
    jetpack_bazooka: bool,
    snake: bool,
    agent: bool,
    skinless: bool,
    tank: bool,
    truck: bool,
    kopter: bool,
    artillery: bool,
    dump_truck: bool,
    gun_placement: bool,
    drill: bool,
    blimp: bool,
    motorbike: bool,
    mines: bool,
    spikes: bool,
    hell_spikes: bool,
    boulder: bool,
    doors: bool,
    saw_blade: bool,
    corpse_cages: bool,
    beehive: bool,
    bombardment: bool,
    pig: bool,
    america: bool,
    hell: bool,
    alien: bool,
    acid: bool,
    villagers_city_hell: bool,
    villagers_america: bool,
    captives: bool,
}

impl DoodadNeed {
    const ALL: Self = Self {
        satan: true,
        mook_general: true,
        suicide: true,
        suicide_big: true,
        big_guy: true,
        dog: true,
        shield: true,
        scout: true,
        grenadier: true,
        bazooka: true,
        jetpack: true,
        jetpack_bazooka: true,
        snake: true,
        agent: true,
        skinless: true,
        tank: true,
        truck: true,
        kopter: true,
        artillery: true,
        dump_truck: true,
        gun_placement: true,
        drill: true,
        blimp: true,
        motorbike: true,
        mines: true,
        spikes: true,
        hell_spikes: true,
        boulder: true,
        doors: true,
        saw_blade: true,
        corpse_cages: true,
        beehive: true,
        bombardment: true,
        pig: true,
        america: true,
        hell: true,
        alien: true,
        acid: true,
        villagers_city_hell: true,
        villagers_america: true,
        captives: true,
    };

    fn for_level(level: &LevelData, grid: &TerrainGrid) -> Self {
        let mut need = Self::default();
        let theme = level.biome_theme();
        if grid.is_hell {
            need.hell = true;
            need.hell_spikes = true;
            need.corpse_cages = true;
            need.captives = true;
            need.villagers_city_hell = true;
        }
        if theme == crate::level::BiomeTheme::America {
            need.america = true;
        }
        if level.meta.acid_barrel_prob > 0.0 {
            need.acid = true;
        }
        for row in &level.raw_terrain {
            for &raw in row {
                if raw == crate::eggs::EGG
                    || raw == crate::eggs::ACID_EGG
                    || raw == crate::alien_flesh::ALIEN_FLESH
                {
                    need.alien = true;
                }
            }
        }
        for d in &level.doodads {
            match d.dtype {
                4 if d.variation == 2 => need.mook_general = true,
                4 => need.satan = true,
                5 => match d.variation {
                    1 => need.suicide = true,
                    2 => need.shield = true,
                    3 => need.big_guy = true,
                    4 => need.scout = true,
                    5 => need.dog = true,
                    7 => need.grenadier = true,
                    8 => need.bazooka = true,
                    9 => need.jetpack = true,
                    12 => need.skinless = true,
                    13 => need.gun_placement = true,
                    14 => need.jetpack_bazooka = true,
                    15 => need.snake = true,
                    23 => need.suicide_big = true,
                    _ => {
                        if level.meta.suicide_mook_prob > 0.0 {
                            need.suicide = true;
                        }
                        if level.meta.big_mook_prob > 0.0 {
                            need.big_guy = true;
                        }
                    }
                },
                6 | 65 | 66 | 67 | 68 | 70 | NEST => need.alien = true,
                7 => match d.variation {
                    0 | 1 | 8 => {
                        need.tank = true;
                        need.suicide = true;
                    }
                    4 => need.drill = true,
                    5 => need.artillery = true,
                    7 => need.blimp = true,
                    9 => {
                        need.motorbike = true;
                        need.suicide = true;
                    }
                    11 => need.dump_truck = true,
                    _ => need.truck = true,
                },
                8 if d.variation == 0 => need.pig = true,
                9 if d.variation == 1 || d.variation == 3 => need.kopter = true,
                9 if d.variation == 2 => need.big_guy = true,
                10 => need.suicide = true,
                21 => match d.variation {
                    0 => need.spikes = true,
                    4 | 5 => {
                        need.spikes = true;
                        need.hell_spikes = true;
                    }
                    2 | 3 => need.saw_blade = true,
                    13 | 14 => need.boulder = true,
                    v if v <= 1 => need.mines = true,
                    _ => {}
                },
                26 => need.doors = true,
                29 => {
                    if is_beehive(level, d) {
                        need.beehive = true;
                    } else {
                        need.corpse_cages = true;
                    }
                }
                42 => {
                    if theme == crate::level::BiomeTheme::America {
                        need.villagers_america = true;
                    } else {
                        need.villagers_city_hell = true;
                    }
                }
                44 if d.variation == 5 => need.suicide = true,
                57 => {
                    need.captives = true;
                    need.beehive = true;
                    need.villagers_city_hell = true;
                }
                73 => {
                    need.satan = true;
                    need.hell = true;
                }
                74 | 80 | 84 | BONE_TRAP => need.hell = true,
                99 => need.agent = true,
                _ => {}
            }
        }
        for tr in &level.triggers {
            for act in &tr.actions {
                match act {
                    crate::level::TriggerActionDef::SpawnMooks {
                        mooks,
                        suicide_mooks,
                        truck,
                        undead,
                        satan,
                        ..
                    } => {
                        if *suicide_mooks > 0 {
                            need.suicide = true;
                        }
                        if *truck {
                            need.truck = true;
                        }
                        if *undead {
                            need.hell = true;
                        }
                        if *satan {
                            need.satan = true;
                            if *mooks > 0 {
                                need.big_guy = true;
                            }
                        } else if *mooks >= 200 {
                            need.agent = true;
                        }
                    }
                    crate::level::TriggerActionDef::SpawnAlien { .. }
                    | crate::level::TriggerActionDef::Ambush(_) => {
                        need.alien = true;
                    }
                    crate::level::TriggerActionDef::SpawnBossTank { .. } => {
                        need.suicide = true;
                    }
                    crate::level::TriggerActionDef::Bombardment { .. } => {
                        need.bombardment = true;
                    }
                    _ => {}
                }
            }
        }
        if need.alien || need.hell {
            need.acid = true;
        }
        need
    }
}

#[derive(SystemParam)]
pub struct EnemyClock<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub time_slow: Option<Res<'w, crate::player::TimeSlow>>,
    pub buffs: crate::player::HeroBuffs<'w>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
}

/// The hero as the enemies of Hell look for him.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct HeroPlace<'w, 's> {
    hero: Query<
        'w,
        's,
        (
            Option<&'static PlayerSlot>,
            &'static Transform,
            Option<&'static PlayerIntro>,
            Option<&'static PlayerLife>,
        ),
        With<Player>,
    >,
}

impl HeroPlace<'_, '_> {
    /// The living heroes in the level, and where they stand.
    pub fn all(&self) -> impl Iterator<Item = (PlayerSlot, Vec2)> + '_ {
        self.hero.iter().filter_map(|(slot, tf, intro, life)| {
            let away = intro.is_some_and(|i| i.pending) || life.is_some_and(|life| life.dead);
            (!away).then(|| (slot_of(slot), feet_of(tf, SPRITE_OFFSET_Y)))
        })
    }

    pub fn all_feet(&self) -> Vec<Vec2> {
        self.all().map(|(_, feet)| feet).collect()
    }
}

/// Whether one who has last seen a hero `at` this place means one of `these`.
pub(crate) fn means_one_of(these: &[Vec2], others: &[Vec2], at: Vec2) -> bool {
    let gap = |all: &[Vec2]| {
        nearest(all.iter().copied(), at).map_or(f32::MAX, |hero| hero.distance_squared(at))
    };
    !these.is_empty() && gap(these) <= gap(others)
}

/// `HeroController.GetNearestPlayerPos`.
pub(crate) fn nearest(places: impl IntoIterator<Item = Vec2>, origin: Vec2) -> Option<Vec2> {
    let places = places.into_iter();
    places.min_by(|a, b| {
        let [a, b] = [a, b].map(|at| at.distance_squared(origin));
        a.total_cmp(&b)
    })
}

impl EnemyClock<'_> {
    /// Time since the last frame, slower for the enemies of Time Bro.
    pub(crate) fn step(&self, time: &Time) -> f32 {
        let slow = self.time_slow.as_deref().is_some_and(|ts| ts.timer > 0.0);
        time.delta_secs().clamp(0.0, 0.0334) * if slow { 0.25 } else { 1.0 }
    }
}

pub(crate) fn frame_rect(col: usize, row: usize, size: f32) -> Rect {
    Rect::new(
        col as f32 * size,
        row as f32 * size,
        (col + 1) as f32 * size,
        (row + 1) as f32 * size,
    )
}

pub fn spawn_doodads(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    spawn_decor(commands, sprites, grid, &level.doodads);
    perch_gulls(commands, sprites, level.biome_theme(), &level.doodads);
    raise_towers(commands, sprites, level.biome_theme(), &level.doodads);
    pour_blood(commands, sprites, grid, &level.doodads);
    hang_ziplines(commands, sprites, grid, &level.doodads);
    wet_ceilings(commands, grid, &level.doodads);
    // The checkpoint next to Satan (`GetNearestEvilUnit(64)`) calls the helicopter
    // of the finale.
    let is_guarded = |cp: &Doodad| {
        let away = |evil: &Doodad| (evil.x - cp.x).abs() + (evil.y - cp.y).abs();
        let mut evil = level.doodads.iter().filter(|d| d.dtype == 4);
        evil.any(|evil| away(evil) < 4)
    };
    eggs::spawn_eggs(commands, sprites, grid);
    spawn_mouths(commands, &terrain.mouth, grid);
    for d in &level.doodads {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        let role = Role((d.x, d.y));
        match d.dtype {
            1 | 2 | ALIEN_CAGE => spawn_level_cage(commands, sprites, terrain, grid, d, pos),
            3 | TOWER => {
                spawn_checkpoint(commands, terrain, d.dtype == TOWER, pos, is_guarded(d));
            }
            75 => spawn_air_drop(commands, d.variation, pos),
            4 => {
                let mut ground = ground_top_at(grid, pos);
                for elevator in level
                    .doodads
                    .iter()
                    .filter(|e| e.dtype == 48 && e.variation == 1)
                {
                    let at = Vec2::new(elevator.x as f32 * TILE, elevator.y as f32 * TILE);
                    if let Some(top) = crate::bosses::giant_elevator_floor_top(at, pos) {
                        ground = ground.max(top);
                    }
                }
                let evil = if d.variation == 2 {
                    spawn_mook_general(commands, sprites, pos, ground)
                } else {
                    spawn_pure_evil(commands, sprites, pos, ground)
                };
                commands.entity(evil).insert(role);
            }
            5 => {
                // Variations 6 & 22 (`MookArmouredGuy` / `mechBrown`) spawn as
                // pilotable `MookMech` entities in `src/bosses/mech.rs`.
                if d.variation == 6 || d.variation == 22 {
                    continue;
                }
                // Variation 13 (`activeTheme.sandbag`): `MookGunplacement`.
                if d.variation == 13 {
                    let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                    crate::vehicles::gun_placement::spawn_gun_placement(
                        commands,
                        sprites,
                        feet,
                        Z_ENEMY - 0.1,
                    );
                    continue;
                }
                let kind = pick_mook_kind(d, level);
                if kind == MookKind::Skinless && hang_over_pit(commands, sprites, grid, pos) {
                    continue;
                }
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                let mook = spawn_mook_entity(commands, sprites, feet, kind, false, false);
                commands.entity(mook).insert(role);
            }
            6 => {
                let kind = match d.variation {
                    0 => MookKind::AlienFaceHugger,
                    1 => MookKind::AlienXenomorph,
                    2 => MookKind::AlienBrute,
                    3 => MookKind::AlienMelter,
                    4 => MookKind::AlienMosquito,
                    _ if d.variant_index(2) == 0 => MookKind::AlienFaceHugger,
                    _ => MookKind::AlienXenomorph,
                };
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                let alien = spawn_mook_entity(commands, sprites, feet, kind, false, false);
                commands.entity(alien).insert(role);
                if matches!(kind, MookKind::AlienFaceHugger | MookKind::AlienMelter) {
                    cling(commands, grid, alien, pos - Vec2::new(0.0, TILE * 0.5));
                }
            }
            8 if d.variation == 0 => {
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                place_pig(commands, sprites, feet);
            }
            8 if d.variation == 1 => land_gull(commands, sprites, pos),
            70 if d.variation == 10 => place_worm(commands, sprites, pos),
            NEST => dig_nest(commands, d, pos),
            BONE_TRAP => set_bone_trap(commands, sprites, grid, (d.x, d.y), d.variation == 1),
            // `HellEnemy`; the worms (7) wait unseen for the call of Satan.
            74 => {
                // `Mook.Start` looks 32 px down; those who start higher fall.
                let ground = ground_top_at(grid, pos);
                let is_near = ground >= pos.y + 6.0 - 32.0;
                let feet = Vec2::new(pos.x, if is_near { ground } else { pos.y });
                let kind = match d.variation {
                    0 => MookKind::HellDog,
                    1 => MookKind::Undead,
                    2 => {
                        lay_undead(commands, sprites, feet);
                        continue;
                    }
                    3 => MookKind::Warlock,
                    4 => MookKind::HellBoomer,
                    5 => MookKind::UndeadBomber,
                    6 => MookKind::HellBigGuy,
                    8 | 9 => MookKind::LostSoul,
                    10 => MookKind::SoulCatcher,
                    12 | 13 => {
                        let worm = bury_bone_worm(
                            commands,
                            sprites,
                            Vec2::new(pos.x, ground),
                            d.variation == 13,
                        );
                        commands.entity(worm).insert(role);
                        continue;
                    }
                    _ => continue,
                };
                let mook = spawn_mook_entity(commands, sprites, feet, kind, false, false);
                commands.entity(mook).insert(role);
                if kind == MookKind::LostSoul && chance(feet.x + feet.y) > 0.5 {
                    // `AlienMosquito.Start`.
                    let mut mook = commands.entity(mook);
                    mook.entry::<Mook>()
                        .and_modify(|mut mook| mook.facing = 1.0);
                }
            }
            // `Themeholder America.switchPrefab[2]`: `America TV` (`OvalOfficeProps` +
            // animated looping `America_TV` screen, 16 frames @ 15 fps).
            24 if d.variation == 2 && grid.theme == crate::level::BiomeTheme::America => {
                let body_pos = pos + Vec2::new(0.0, -12.0 + 20.5);
                let z = crate::decor::layer(5.0);
                commands
                    .spawn((
                        Sprite {
                            image: sprites.oval_office_props.clone(),
                            rect: Some(Rect::new(76.0, 151.0, 116.0, 192.0)),
                            custom_size: Some(Vec2::new(40.0, 41.0)),
                            ..default()
                        },
                        Transform::from_translation(body_pos.extend(z)),
                    ))
                    .with_child((
                        Sprite {
                            image: sprites.america_tv_screen.clone(),
                            rect: Some(frame_rect(0, 0, 32.0)),
                            custom_size: Some(Vec2::new(36.0, 32.0)),
                            ..default()
                        },
                        Transform::from_xyz(-0.01, -20.5 + 17.1, 0.05),
                        AmericaTvScreen {
                            frame: 0,
                            timer: 0.0,
                        },
                    ));
            }
            42 => {
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                let villager = place_villager(commands, sprites, d, feet, grid.theme);
                commands.entity(villager).insert(role);
            }
            57 if matches!(d.variation, 0 | 5) => {
                crate::cross::raise_crucifix(commands, sprites, pos, d.variation == 5);
            }
            57 if place_captive(commands, sprites, d, pos) => {}
            GRASS if grid.is_city && d.variation >= 2 => {
                let is_littered = d.variation == 3;
                fill_pit(commands, sprites, pos, Fluid::Sewage { is_littered });
            }
            GRASS if grid.is_hell && d.variation == 3 => pile_skulls(commands, sprites, grid, pos),
            80 => {
                let theme = level.biome_theme();
                place_decoration(commands, sprites, grid, theme, d.variation, pos);
            }
            // `Themeholder Hell.indoorDoodads[3, 4]`: `Maggot Small` and `Maggot`.
            12 if grid.is_hell && matches!(d.variation, 3 | 4) => {
                crate::maggots::place_maggot(commands, sprites, pos, d.variation == 3);
            }
            // `DoodadType.Agents` (`99`): `Agent3 Enemy` (`MookTrooper`).
            99 => {
                let feet = Vec2::new(pos.x, ground_top_at(grid, pos));
                let mook =
                    spawn_mook_entity(commands, sprites, feet, MookKind::Agent, false, false);
                commands.entity(mook).insert(role);
            }
            29 if is_beehive(level, d) => hang_beehive(commands, sprites, grid, pos),
            29 => crate::corpse_cages::spawn_corpse_cage(commands, sprites, grid, level, d),
            _ => {}
        }
    }
    crate::hell_temple::spawn_hell_temple_doodads(commands, sprites, grid, level);
}

/// `Satan::Start` snaps Y to `CalculateGroundHeight()` so he stands on the
/// surface instead of hovering at the doodad cell centre.
fn ground_top_at(grid: &TerrainGrid, pos: Vec2) -> f32 {
    let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let mut ty = ((pos.y + TILE * 0.5) / TILE).floor() as i32;
    while ty >= 0 {
        if grid.is_solid(tx, ty) {
            return ty as f32 * TILE + TILE * 0.5;
        }
        ty -= 1;
    }
    pos.y
}

/// Looping animated screen on `Themeholder America.switchPrefab[2]` (`America TV`).
#[derive(Component)]
pub struct AmericaTvScreen {
    frame: usize,
    timer: f32,
}

pub fn animate_america_tv(time: Res<Time>, mut q: Query<(&mut AmericaTvScreen, &mut Sprite)>) {
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for (mut tv, mut sprite) in &mut q {
        tv.timer += dt;
        while tv.timer >= 0.0667 {
            tv.timer -= 0.0667;
            tv.frame = (tv.frame + 1) % 16;
            sprite.rect = Some(frame_rect(tv.frame, 0, 32.0));
        }
    }
}

pub(crate) fn feet_of(transform: &Transform, offset_y: f32) -> Vec2 {
    transform.translation.truncate() - Vec2::new(0.0, offset_y)
}

fn rect_contains(center: Vec2, half: Vec2, point: Vec2) -> bool {
    (point.x - center.x).abs() <= half.x && (point.y - center.y).abs() <= half.y
}
