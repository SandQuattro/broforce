//! Authentic Broforce combat VFX: multi-layered fireball & smoke explosions,
//! muzzle flashes, blood bursts & spinning gibs, terrain debris, Mook `!` alert
//! reaction bubbles, and trauma-based camera screen shake.

mod distortion;
mod events;
mod foliage;
mod spawn;
mod sprites;
mod update;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use distortion::{
    DistortionRenderPlugin, DistortionUniform, DistortionWaves, picture_half, spawn_large_ring,
    spawn_zone_end, update_distortion_waves,
};
pub use events::{
    AnimatedVfx, BeamFade, BlockDebrisKind, Breakable, DebrisParticle, DustKind, GridSheet,
    HARD_LANDING, LAND_DUST_MIN_FALL, Leaf, PlumeTrail, PuffDrag, RightAngleShrapnel, VfxEvent,
    dash_dust, emit_vfx, foot_dust, puff_dust, run_dust,
};
pub(crate) use events::{next_unit, next_z, throw_bit, throw_bit_tinted};
pub use foliage::{SwayingFoliage, update_swaying_foliage};
pub use platformer_core::camera::CameraShake;
pub use spawn::spawn_vfx;
pub use sprites::VfxSprites;
pub use update::{update_biome_ambience, update_vfx};

pub const Z_VFX: f32 = -78.0;
pub(super) const Z_VFX_STEP: f32 = 1e-4;
/// The shards in `Metal Shapnel.png`: left, right, and the drawn width.
pub(super) const METAL_SHARDS: [(f32, f32, f32); 4] = [
    (0.0, 4.0, 5.0),
    (8.0, 12.0, 5.0),
    (16.0, 18.0, 3.0),
    (20.0, 26.0, 7.0),
];
/// Dust lies behind the blocks (prefab z 10 against 7..8), so the ground hides
/// its lower edge. The [`next_z`] sequence adds up to 4.
pub(super) const Z_DUST: f32 = -165.0;
/// Behind the enemies.
pub(super) const Z_BACK_FLAME: f32 = -104.0;
/// The dust shader (`Unlit/Depth Cutout With ColouredImage`) doubles `_TintColor`
/// (0.866, 0.866, 0.866, 0.3176). The factor above 1 whitens the grey pixels.
pub(super) const DUST_TINT: f32 = 1.732;
pub(super) const DUST_ALPHA: f32 = 0.635;
/// `Puff.Update`: `velocity *= 1 - dt * 15`.
pub(super) const PUFF_DRAG: f32 = 15.0;
/// `Shrapnel.gravity` on `dropofSweat`.
pub(super) const SWEAT_GRAVITY: f32 = 400.0;
pub(super) const MAX_DEBRIS: usize = 1200;
pub(super) const DEBRIS_GRAVITY: f32 = 680.0;
pub(super) const MAX_DT: f32 = 0.0334;
/// `BloodColor.Green`.
pub(crate) const SLIME: Color = Color::srgb(0.479, 0.691, 0.219);
