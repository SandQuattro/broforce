use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::entities::bro::BroType;

/// 5-frame pixel-art animation set synthesized deterministically from a 16x16 character sprite.
#[derive(Clone)]
pub struct CharacterFrames {
    pub idle: Handle<Image>,
    pub run_a: Handle<Image>,
    pub run_b: Handle<Image>,
    pub jump: Handle<Image>,
    pub climb: Handle<Image>,
}

impl CharacterFrames {
    /// Selects a 4-beat run cycle frame from `phase` (`0..4`).
    pub fn run_frame(&self, phase: usize) -> Handle<Image> {
        match phase % 4 {
            0 => self.run_a.clone(),
            2 => self.run_b.clone(),
            _ => self.idle.clone(),
        }
    }
}

/// Complete animation frame bank for all 48 playable bros and all 6 enemy archetypes.
#[derive(Clone)]
pub struct AnimationBank {
    pub bros: [CharacterFrames; 48],
    pub enemy_grunt: CharacterFrames,
    pub enemy_bomber: CharacterFrames,
    pub enemy_heavy: CharacterFrames,
    pub enemy_grenadier: CharacterFrames,
    pub enemy_spotter: CharacterFrames,
    pub enemy_turret: CharacterFrames,
}

impl AnimationBank {
    pub fn bro_frames(&self, bro: BroType) -> &CharacterFrames {
        &self.bros[bro as usize]
    }
}

/// Synthesizes 5 crisp 16x16 animation frames (idle, run_a, run_b, jump, climb)
/// from a base 16x16 RGBA pixel-art character `Image`.
pub fn build_character_frames(base: Image, images: &mut Assets<Image>) -> CharacterFrames {
    let raw = base.data.clone().unwrap_or_else(|| vec![0; 16 * 16 * 4]);
    let w = base.width() as usize;
    let h = base.height() as usize;

    let run_a_img = make_frame_from_raw(&raw, w, h, FramePose::RunA);
    let run_b_img = make_frame_from_raw(&raw, w, h, FramePose::RunB);
    let jump_img = make_frame_from_raw(&raw, w, h, FramePose::Jump);
    let climb_img = make_frame_from_raw(&raw, w, h, FramePose::Climb);

    CharacterFrames {
        idle: images.add(base),
        run_a: images.add(run_a_img),
        run_b: images.add(run_b_img),
        jump: images.add(jump_img),
        climb: images.add(climb_img),
    }
}

#[derive(Clone, Copy)]
enum FramePose {
    RunA,
    RunB,
    Jump,
    Climb,
}

fn make_frame_from_raw(src: &[u8], w: usize, h: usize, pose: FramePose) -> Image {
    let mut dst = vec![0u8; w * h * 4];

    let get_px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * w + x) * 4;
        if i + 4 <= src.len() {
            [src[i], src[i + 1], src[i + 2], src[i + 3]]
        } else {
            [0, 0, 0, 0]
        }
    };

    let mut put_px = |x: i32, y: i32, px: [u8; 4]| {
        if px[3] == 0 {
            return;
        }
        if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
            let i = (y as usize * w + x as usize) * 4;
            dst[i..i + 4].copy_from_slice(&px);
        }
    };

    // Anatomical split for our 16x16 pixel fighters & enemies:
    // y = 0..10: head, torso, arms, weapon; y = 10..16: hips, legs, boots.
    let leg_split_y = (h * 10) / 16;
    let mid_x = w / 2;

    match pose {
        FramePose::RunA => {
            // Stride A: torso drops 1px (weighty Broforce run bob), legs split wide!
            for y in leg_split_y..h {
                for x in 0..w {
                    let px = get_px(x, y);
                    if x < mid_x {
                        // Back leg kicks back & lifts slightly
                        put_px(x as i32 - 2, y as i32 - 1, px);
                    } else {
                        // Front leg strides forward
                        put_px(x as i32 + 2, y as i32, px);
                    }
                }
            }
            for y in 0..leg_split_y {
                for x in 0..w {
                    let px = get_px(x, y);
                    put_px(x as i32, y as i32 + 1, px);
                }
            }
        }
        FramePose::RunB => {
            // Stride B: torso upright, opposite leg forward & knees pump!
            for y in leg_split_y..h {
                for x in 0..w {
                    let px = get_px(x, y);
                    if x < mid_x {
                        // Left leg swings forward
                        put_px(x as i32 + 2, y as i32, px);
                    } else {
                        // Right leg kicks back & up
                        put_px(x as i32 - 2, y as i32 - 1, px);
                    }
                }
            }
            for y in 0..leg_split_y {
                for x in 0..w {
                    let px = get_px(x, y);
                    put_px(x as i32, y as i32, px);
                }
            }
        }
        FramePose::Jump => {
            // Action airborne pose: legs tucked upward and angled back, torso leans slightly forward.
            for y in leg_split_y..h {
                for x in 0..w {
                    let px = get_px(x, y);
                    let dy = if y >= leg_split_y + 3 { -2 } else { -1 };
                    let dx = if x < mid_x { -1 } else { 1 };
                    put_px(x as i32 + dx, y as i32 + dy, px);
                }
            }
            for y in 0..leg_split_y {
                for x in 0..w {
                    let px = get_px(x, y);
                    put_px(x as i32, y as i32, px);
                }
            }
        }
        FramePose::Climb => {
            // Wall-climb / ladder scramble: left & right sides offset vertically in gripping reach.
            for y in 0..h {
                for x in 0..w {
                    let px = get_px(x, y);
                    let dy = if x < mid_x { -1 } else { 1 };
                    put_px(x as i32, y as i32 + dy, px);
                }
            }
        }
    }

    let mut img = Image::new(
        Extent3d {
            width: w as u32,
            height: h as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        dst,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.sampler = ImageSampler::nearest();
    img
}
