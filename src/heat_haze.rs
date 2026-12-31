//! Shimmering air over a fire: the prefabs `hazeMesh1` to `hazeMesh4` built on
//! [`platformer_core::heat_haze`].

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
pub use platformer_core::heat_haze::{Haze, HeatHaze};
use platformer_core::heat_haze::{HeatHazeNoise, HeatHazeRenderPlugin, build_heat_haze};
use platformer_core::remote_assets::AssetState;

use crate::assets::{LoadGameArt, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::parallax::ParallaxCamera;
use crate::vfx::picture_half;

/// Prefab presets `hazeMesh1`..`hazeMesh4` from the original game.
pub const HAZE_PREFABS: [Haze; 4] = [
    Haze::new(72.0, 78.0, 0.0033, 0.6667),
    Haze::new(135.0, 42.0, 0.0033, -0.073),
    Haze::new(135.0, 102.0, 0.001, 0.6667),
    Haze::new(135.0, 84.0, 0.0033, -0.073),
];

pub fn update_heat_haze(
    mut commands: Commands,
    time: Res<Time>,
    cameras: Query<(Entity, &Camera, &Transform), With<ParallaxCamera>>,
    hazes: Query<(&Haze, &Transform), Without<ParallaxCamera>>,
) {
    let Ok((camera, view, place)) = cameras.single() else {
        return;
    };
    let mut camera = commands.entity(camera);
    let half = picture_half(view, place);
    let visible = hazes
        .iter()
        .map(|(haze, tf)| (haze, tf.translation.truncate()));
    match build_heat_haze(
        place.translation.truncate(),
        half,
        time.elapsed_secs_wrapped(),
        visible,
    ) {
        Some(haze) => {
            camera.insert(haze);
        }
        None => {
            camera.remove::<HeatHaze>();
        }
    }
}

fn load_noise(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let path = local_assets_dir().join("biomes/interactive/heat_noise.rgba");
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
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    commands.insert_resource(HeatHazeNoise(images.add(image)));
}

pub struct HeatHazePlugin;

impl Plugin for HeatHazePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HeatHazeRenderPlugin)
            .add_systems(OnEnter(AssetState::Ready), load_noise.in_set(LoadGameArt));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera at (1000, 500) and hazes of the second kind.
    fn app(hazes: &[Vec2]) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_systems(Update, update_heat_haze);
        for at in hazes {
            let place = Transform::from_translation(at.extend(0.0));
            app.world_mut().spawn((HAZE_PREFABS[1], place));
        }
        let place = Transform::from_xyz(1000.0, 500.0, 0.0);
        let camera = app
            .world_mut()
            .spawn((ParallaxCamera, Camera::default(), place))
            .id();
        (app, camera)
    }

    fn areas(app: &mut App, camera: Entity) -> Vec<Vec4> {
        app.update();
        let haze = app.world().get::<HeatHaze>(camera);
        let areas = haze.map_or(vec![], |haze| haze.areas.to_vec());
        areas.into_iter().filter(|area| area.z > 0.0).collect()
    }

    #[test]
    fn a_haze_bends_its_part_of_the_picture() {
        let (mut app, camera) = app(&[Vec2::new(1113.5, 500.0)]);
        let area = areas(&mut app, camera)[0];
        assert_eq!(area.x, 0.75);
        assert_eq!(area.y, 0.5);
        assert!((area.z - 135.0 / 454.0).abs() < 1e-5, "{}", area.z);
        // The camera of a wide view.
        let mut place = app.world_mut().get_mut::<Transform>(camera).unwrap();
        place.scale = Vec3::splat(2.0);
        let area = areas(&mut app, camera)[0];
        assert_eq!(area.x, 0.625);
        assert!((area.z - 135.0 / 908.0).abs() < 1e-5, "{}", area.z);
    }

    #[test]
    fn the_picture_is_left_alone_without_a_haze_on_it() {
        let far = Vec2::new(1000.0 + 227.0 + 136.0, 500.0);
        let (mut app, camera) = app(&[far]);
        assert_eq!(areas(&mut app, camera), []);
        assert!(app.world().get::<HeatHaze>(camera).is_none());
        let mut place = app.world_mut().get_mut::<Transform>(camera).unwrap();
        place.translation.x += 10.0;
        assert_eq!(areas(&mut app, camera).len(), 1);
    }

    #[test]
    fn there_is_a_slot_for_every_haze_on_the_screen() {
        let seven: Vec<Vec2> = (0..7)
            .map(|i| Vec2::new(900.0 + 30.0 * i as f32, 500.0))
            .collect();
        let (mut app, camera) = app(&seven);
        assert_eq!(areas(&mut app, camera).len(), 7);
    }
}
