use bevy::prelude::*;

/// Neighbor bitmask flags for 4-way tile auto-tiling.
pub const MASK_N: u8 = 1;
pub const MASK_E: u8 = 2;
pub const MASK_S: u8 = 4;
pub const MASK_W: u8 = 8;

/// Terrain, backwall, and jungle/outpost decor textures loaded from `assets/local/`.
#[derive(Clone)]
pub struct EnvironmentSprites {
    pub grass_tiles: [Handle<Image>; 16],
    pub dirt_tiles: [Handle<Image>; 16],
    pub dirt_inner: [Handle<Image>; 12],
    pub stone_tiles: [Handle<Image>; 16],
    pub wood_bridge: Handle<Image>,
    pub wood_bridge_rail: Handle<Image>,
    pub wood_crate: Handle<Image>,
    pub dirt_cracked: Handle<Image>,
    pub stone_cracked: Handle<Image>,
    pub wood_cracked: Handle<Image>,
    pub bedrock: Handle<Image>,
    pub ladder: Handle<Image>,

    // Recessed backwalls behind rooms, towers, and hillsides
    pub backwall_earth: [Handle<Image>; 2],
    pub backwall_bunker: [Handle<Image>; 2],
    pub backwall_window: Handle<Image>,

    // Tropical jungle & fortress decorative props
    pub palm_tall: Handle<Image>,
    pub palm_short: Handle<Image>,
    pub palm_burnt: Handle<Image>,
    pub bush: Handle<Image>,
    pub bush_damaged: Handle<Image>,
    pub vine_short: Handle<Image>,
    pub vine_long: Handle<Image>,
    pub bg_drums: Handle<Image>,
    pub bg_crate: Handle<Image>,
    pub outpost_banner: Handle<Image>,
    pub sign_post: Handle<Image>,
    pub skull_spike: Handle<Image>,
    pub spawn_truck: Handle<Image>,
    pub spawn_truck_wrecked: Handle<Image>,
}
