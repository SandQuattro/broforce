use bevy::prelude::*;

/// Combat VFX, sequential explosion/smoke animation strips, comic reaction bubbles,
/// and battlefield decals loaded from `assets/local/`.
#[derive(Clone)]
pub struct VfxSprites {
    pub smoke_cloud: [Handle<Image>; 6],
    pub fire_ball: [Handle<Image>; 8],
    pub blast_ring: Handle<Image>,
    pub debris_plank: Handle<Image>,
    pub debris_chunk: Handle<Image>,
    pub blood_splatter: [Handle<Image>; 3],
    pub scorch_mark: Handle<Image>,
    pub bubble_alert: Handle<Image>,
    pub bubble_question: Handle<Image>,
}
