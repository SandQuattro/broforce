//! Special ammo and Covert Mission supply drops out of broken crates
//! (`Pickupable.cs`, `CrateBlock.cs`, `PickupableController.cs`).

mod beacons;
mod pickup;
#[cfg(test)]
mod tests;

use std::path::Path;

use bevy::prelude::*;

use crate::assets::{read_rgba_file, rgba_to_image};
use crate::player::flex::FlexPower;
use crate::terrain::{AMMO_CRATE, FLEX_CRATE_BASE, SUPPLY_CRATE_BASE};

#[cfg(test)]
pub use beacons::MechDropBeacon;
pub use beacons::{
    AlienPheromoneLure, PHEROMONE_X_RANGE, PHEROMONE_Y_OFFSET, PHEROMONE_Y_RANGE,
    spawn_mech_drop_beacon, spawn_pheromone_lure, update_supply_beacons,
};
pub use pickup::AmmoBox;
pub use pickup::run_ammo_boxes;

/// `PockettedSpecialAmmoType` / `PickupType` dropped from ammo crates (`CrateBlock.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SupplyDrop {
    #[default]
    Standard,
    TimeSlow,
    RemoteControlCar,
    Airstrike,
    MechDrop,
    AlienPheromones,
    Steroids,
    Flex(FlexPower),
}

impl SupplyDrop {
    /// Original `PickupType` integer used in `TERRITORIES[..].unlocked_pickup`.
    pub const fn pickup_id(self) -> u8 {
        match self {
            Self::Standard => 1,
            Self::RemoteControlCar => 2,
            Self::TimeSlow => 3,
            Self::Airstrike => 4,
            Self::MechDrop => 5,
            Self::AlienPheromones => 6,
            Self::Steroids => 7,
            Self::Flex(FlexPower::AirJump) => 10,
            Self::Flex(FlexPower::Invulnerability) => 11,
            Self::Flex(FlexPower::GoldenLight) => 12,
            Self::Flex(FlexPower::Teleport) => 13,
        }
    }

    pub const fn from_pickup_id(id: u8) -> Self {
        match id {
            2 => Self::RemoteControlCar,
            3 => Self::TimeSlow,
            4 => Self::Airstrike,
            5 => Self::MechDrop,
            6 => Self::AlienPheromones,
            7 => Self::Steroids,
            10 => Self::Flex(FlexPower::AirJump),
            11 => Self::Flex(FlexPower::Invulnerability),
            12 => Self::Flex(FlexPower::GoldenLight),
            13 => Self::Flex(FlexPower::Teleport),
            _ => Self::Standard,
        }
    }

    /// `0..6` index into `L1TerrainSprites::crate_supply` and `SupplySprites::hud_icons`.
    pub const fn special_index(self) -> Option<usize> {
        match self {
            Self::Standard | Self::Flex(_) => None,
            Self::TimeSlow => Some(0),
            Self::RemoteControlCar => Some(1),
            Self::Airstrike => Some(2),
            Self::MechDrop => Some(3),
            Self::AlienPheromones => Some(4),
            Self::Steroids => Some(5),
        }
    }

    /// Encodes this drop as a `Rolled::variant` on a `raw == 18` wood crate.
    pub const fn crate_variant(self) -> usize {
        if let Self::Flex(power) = self {
            return FLEX_CRATE_BASE + power.hud_frame();
        }
        match self.special_index() {
            Some(idx) => SUPPLY_CRATE_BASE + idx,
            None => AMMO_CRATE,
        }
    }

    /// Decodes a `Rolled::variant` on a `raw == 18` wood crate back to its drop.
    pub const fn from_crate_variant(variant: usize) -> Option<Self> {
        if variant == AMMO_CRATE {
            return Some(Self::Standard);
        }
        if let Some(idx) = variant.checked_sub(FLEX_CRATE_BASE) {
            return match FlexPower::from_index(idx) {
                Some(power) => Some(Self::Flex(power)),
                None => None,
            };
        }
        match variant.checked_sub(SUPPLY_CRATE_BASE) {
            Some(0) => Some(Self::TimeSlow),
            Some(1) => Some(Self::RemoteControlCar),
            Some(2) => Some(Self::Airstrike),
            Some(3) => Some(Self::MechDrop),
            Some(4) => Some(Self::AlienPheromones),
            Some(5) => Some(Self::Steroids),
            _ => None,
        }
    }

    /// Maps explicit `DoodadType.AmmoCrate (59)` variation (`Map.cs:5705-5725`).
    pub const fn from_doodad_var(variation: i32) -> Option<Self> {
        match variation {
            0 => Some(Self::Standard),
            1 => Some(Self::TimeSlow),
            2 => Some(Self::RemoteControlCar),
            3 => Some(Self::Airstrike),
            4 => Some(Self::MechDrop),
            5 => Some(Self::AlienPheromones),
            6 => Some(Self::Steroids),
            _ => None,
        }
    }

    /// Parses `BF_SUPPLY` debug override (`timeslow|rccar|airstrike|mechdrop|pheromones|steroids|ammo`).
    pub fn from_env(spec: &str) -> Option<Self> {
        match spec.trim().to_ascii_lowercase().as_str() {
            "ammo" | "standard" => Some(Self::Standard),
            "timeslow" | "time" | "timecop" => Some(Self::TimeSlow),
            "rccar" | "car" | "racecar" => Some(Self::RemoteControlCar),
            "airstrike" => Some(Self::Airstrike),
            "mechdrop" | "mech" => Some(Self::MechDrop),
            "pheromones" | "alien" | "alienpheromones" => Some(Self::AlienPheromones),
            "steroids" | "vitamins" => Some(Self::Steroids),
            _ => None,
        }
    }
}

/// Shared sprites for pocketed supply drops (HUD icons, pheromone grenade, RC buggy,
/// airstrike bombardment rocket, and Muscle Temple golden prize).
#[derive(Resource, Clone, Default)]
pub struct SupplySprites {
    pub hud_icons: [Handle<Image>; 6],
    pub grenade_pheromones: Handle<Image>,
    pub rc_car: Handle<Image>,
    pub airstrike_rocket: Handle<Image>,
    pub flex_power_icon: Handle<Image>,
    pub golden_light: Handle<Image>,
    pub teleport_target: Handle<Image>,
}

impl SupplySprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let mut load = |rel: &str| {
            let path = root.join(rel);
            match read_rgba_file(&path) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [255, 0, 255, 255].repeat(4), false)),
            }
        };
        Self {
            hud_icons: [
                load("biomes/interactive/hud_timeslow.rgba"),
                load("biomes/interactive/hud_rccar.rgba"),
                load("biomes/interactive/hud_airstrike.rgba"),
                load("biomes/interactive/hud_mechdrop.rgba"),
                load("biomes/interactive/hud_pheromones.rgba"),
                load("biomes/interactive/hud_steroids.rgba"),
            ],
            grenade_pheromones: load("biomes/interactive/grenade_pheromones.rgba"),
            rc_car: load("special/43.rgba"),
            airstrike_rocket: load("special/7.rgba"),
            flex_power_icon: load("biomes/interactive/flex_power_icon.rgba"),
            golden_light: load("biomes/interactive/golden_light.rgba"),
            teleport_target: load("biomes/interactive/teleport_target.rgba"),
        }
    }

    pub fn hud_icon(&self, drop: SupplyDrop) -> Option<Handle<Image>> {
        drop.special_index().map(|idx| self.hud_icons[idx].clone())
    }
}

#[derive(Clone, Default)]
pub struct AmmoSprites {
    ammo: Handle<Image>,
    special: [Handle<Image>; 6],
    golden_prize: Handle<Image>,
    full: Handle<Image>,
    taken: Handle<Image>,
}

impl AmmoSprites {
    pub fn load(mut load: impl FnMut(&str) -> Handle<Image>) -> Self {
        let mut load = |name: &str| load(&format!("biomes/interactive/{name}.rgba"));
        Self {
            ammo: load("ammo_box"),
            special: [
                load("ammo_box_timeslow"),
                load("ammo_box_rccar"),
                load("ammo_box_airstrike"),
                load("ammo_box_mechdrop"),
                load("ammo_box_pheromones"),
                load("ammo_box_steroids"),
            ],
            golden_prize: load("golden_prize"),
            full: load("ammo_full_bubble"),
            taken: load("ammo_bubble"),
        }
    }

    pub(crate) fn sheet(&self, drop: SupplyDrop) -> Handle<Image> {
        if matches!(drop, SupplyDrop::Flex(_)) {
            return self.golden_prize.clone();
        }
        match drop.special_index() {
            Some(idx) => self.special[idx].clone(),
            None => self.ammo.clone(),
        }
    }
}
