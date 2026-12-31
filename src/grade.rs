//! `AmplifyColorEffect` and `LightingOverlayEffect`: the colours of the world by
//! its weather, and those of the whole picture during a flash. Built on
//! [`platformer_core::grade`].

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
pub use platformer_core::grade::Grade;
use platformer_core::grade::{GradeRenderPlugin, GradeTables};
use platformer_core::remote_assets::AssetState;

use crate::assets::{LoadGameArt, local_assets_dir, read_rgba_file, rgba_to_image};

/// The tables of `luts.rgba` from top to bottom; `scripts/extract_weather.py`
/// writes them in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lut {
    Blank,
    Rainy,
    BurningJungle,
    BurningCity,
    DampCave,
    Chernobyl,
    ForestNight,
    HellDay,
    HellBurning,
    HellNight,
    Hot,
    Lightning,
    DampCaveCity,
    Factory,
    CityNight,
    TimeSlow,
}

impl From<Lut> for u32 {
    fn from(lut: Lut) -> Self {
        lut as u32
    }
}

fn load_tables(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let path = local_assets_dir().join("weather/luts.rgba");
    let (w, h, pixels) = match read_rgba_file(&path) {
        Ok(file) => file,
        Err(err) => {
            error!(%err);
            return;
        }
    };
    let mut image = rgba_to_image(w, h, pixels, true);
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::linear();
    commands.insert_resource(GradeTables(images.add(image)));
}

pub struct GradePlugin;

impl Plugin for GradePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(GradeRenderPlugin)
            .add_systems(OnEnter(AssetState::Ready), load_tables.in_set(LoadGameArt));
    }
}
