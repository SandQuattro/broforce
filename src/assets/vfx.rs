use bevy::prelude::*;

/// Combat VFX, sequential explosion/smoke animation strips, colliding shrapnel & gibs,
/// comic reaction bubbles, and battlefield decals loaded from `assets/local/`.
#[derive(Clone)]
pub struct VfxSprites {
    pub smoke_cloud: [Handle<Image>; 6],
    pub fire_ball: [Handle<Image>; 12],
    pub blast_flash: Handle<Image>,
    pub blast_ring: Handle<Image>,
    pub spark_fire: Handle<Image>,
    pub shrapnel_dirt: Handle<Image>,
    pub shrapnel_grass: Handle<Image>,
    pub shrapnel_wood: [Handle<Image>; 2],
    pub shrapnel_stone: Handle<Image>,
    pub shrapnel_metal: Handle<Image>,
    pub leaf_bit: Handle<Image>,
    pub shell_casing: Handle<Image>,
    pub blood_drop: Handle<Image>,
    pub gibs: [Handle<Image>; 4],
    pub blood_splatter: [Handle<Image>; 3],
    pub scorch_mark: Handle<Image>,
    pub bubble_alert: Handle<Image>,
    pub bubble_question: Handle<Image>,
    pub bubble_p1: Handle<Image>,
}
