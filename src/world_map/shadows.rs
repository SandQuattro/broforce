//! The shadows of `Directional light`, which hangs on the camera of the map:
//! a camera of its own sees the globe from the light, and draws how near to
//! the light everything is.

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

/// The layer after those of [`super::GLOBE`] and [`super::INTERFACE`].
pub const CASTERS: usize = 6;
/// The pixels of the picture have one number, the nearness to the light. No
/// other camera draws so, and by this the material knows what it is to draw.
pub const NEARNESS: TextureFormat = TextureFormat::R32Float;
/// The resolution "High" of the original on the largest screens.
const SIZE: u32 = 2048;
/// The direction to the light, seen from the camera, which looks along -z. It
/// is in the shader too, as are the three numbers below.
const TO_LIGHT: Vec3 = Vec3::new(0.1681, 0.6465, 0.7441);
/// `StableFit`: the ball around what the camera sees up to `shadowDistance`,
/// here for a picture between the widest and the closest one.
const MIDDLE: Vec3 = Vec3::new(0.0, 0.0, -9.8);
const HALF: f32 = 9.5;
/// From the light to that middle.
const DISTANCE: f32 = 20.0;

pub fn picture() -> Image {
    let mut picture = Image::new_target_texture(SIZE, SIZE, NEARNESS, None);
    picture.asset_usage = RenderAssetUsages::RENDER_WORLD;
    picture
}

/// The light as a camera, a child of that of the map.
pub fn light(picture: Handle<Image>) -> impl Bundle {
    let nothing = Color::linear_rgb(-1000.0, 0.0, 0.0);
    (
        Camera2d,
        Camera {
            order: -1,
            clear_color: ClearColorConfig::Custom(nothing),
            ..default()
        },
        RenderTarget::Image(picture.into()),
        Msaa::Off,
        RenderLayers::layer(CASTERS),
        Projection::Orthographic(OrthographicProjection {
            near: 0.0,
            far: 2.0 * DISTANCE,
            scaling_mode: ScalingMode::Fixed {
                width: 2.0 * HALF,
                height: 2.0 * HALF,
            },
            ..OrthographicProjection::default_2d()
        }),
        Transform::from_translation(MIDDLE + TO_LIGHT * DISTANCE).looking_at(MIDDLE, Vec3::Y),
    )
}
