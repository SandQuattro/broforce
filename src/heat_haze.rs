//! Shimmering air over a fire: the prefabs `hazeMesh1` to `hazeMesh4` with the
//! shader `Custom/HeatHaze`. Its camera draws after the whole world, so the haze
//! bends everything behind it.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::fullscreen_material::fullscreen_material_system;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
    UniformComponentPlugin,
};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{RenderApp, RenderStartup};

use crate::assets::{local_assets_dir, read_rgba_file, rgba_to_image};
use crate::parallax::ParallaxCamera;
use crate::vfx::{DistortionUniform, picture_half};

/// As many are on the screen at once.
const SLOTS: usize = 8;
/// The HUD and all that covers the picture lie from here on.
const Z_OVERLAY: f32 = 500.0;

#[derive(Component, Clone, Copy)]
pub struct Haze {
    half: Vec2,
    /// `_BumpAmt`: the farthest shift, as a part of the picture.
    strength: f32,
    /// The upper edge of the even part of the mesh; its middle is at 0 and its
    /// top at 1.
    even_to: f32,
}

impl Haze {
    pub const ALL: [Self; 4] = [
        Self::new(72.0, 78.0, 0.0033, 0.6667),
        Self::new(135.0, 42.0, 0.0033, -0.073),
        Self::new(135.0, 102.0, 0.001, 0.6667),
        Self::new(135.0, 84.0, 0.0033, -0.073),
    ];

    const fn new(x: f32, y: f32, strength: f32, even_to: f32) -> Self {
        Self {
            half: Vec2::new(x, y),
            strength,
            even_to,
        }
    }
}

/// On the camera while a haze is on the screen.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Default)]
#[extract_app(bevy::render::RenderApp)]
pub struct HeatHaze {
    /// The middle and the half size of every haze in the picture.
    areas: [Vec4; SLOTS],
    /// `strength` and `even_to`.
    looks: [Vec4; SLOTS],
    /// The first and the last corners of what lies over the world: the cameras
    /// of the original draw it later.
    still: [Vec4; SLOTS],
    /// How far `_BumpMap` has moved down.
    scroll: Vec4,
}

pub fn update_heat_haze(
    mut commands: Commands,
    time: Res<Time>,
    cameras: Query<(Entity, &Camera, &Transform), With<ParallaxCamera>>,
    hazes: Query<(&Haze, &Transform), Without<ParallaxCamera>>,
    overlays: Query<(&Sprite, &GlobalTransform, &InheritedVisibility)>,
) {
    let Ok((camera, view, place)) = cameras.single() else {
        return;
    };
    let mut camera = commands.entity(camera);
    let half = picture_half(view, place);
    // A box in the picture, whose v goes down.
    let area = |at: Vec3, size: Vec2| {
        let away = (at - place.translation).truncate();
        let middle = 0.5 + away * Vec2::new(0.5, -0.5) / half;
        Rect::from_center_half_size(middle, size * 0.5 / half)
    };
    let picture = Rect::new(0.0, 0.0, 1.0, 1.0);
    let seen = hazes.iter().filter_map(|(haze, tf)| {
        let area = area(tf.translation, haze.half);
        (!area.intersect(picture).is_empty()).then_some((haze, area))
    });
    let seen: Vec<(&Haze, Rect)> = seen.take(SLOTS).collect();
    if seen.is_empty() {
        camera.remove::<HeatHaze>();
        return;
    }
    let overlays = overlays.iter().filter(|(_, tf, visible)| {
        visible.get() && tf.translation().z - place.translation.z >= Z_OVERLAY
    });
    let still = overlays
        .filter_map(|(sprite, tf, _)| Some(area(tf.translation(), sprite.custom_size? * 0.5)));
    let mut still: Vec<Rect> = still.collect();
    // The small ones lie on the large ones.
    let extent = |rect: &Rect| rect.size().element_product();
    still.sort_by(|a, b| extent(b).total_cmp(&extent(a)));

    let mut haze = HeatHaze {
        scroll: Vec4::new(0.0, (0.7 * time.elapsed_secs_wrapped()).fract(), 0.0, 0.0),
        ..default()
    };
    for (i, (kind, area)) in seen.into_iter().enumerate() {
        haze.areas[i] = (area.center(), area.half_size()).into();
        haze.looks[i] = Vec4::new(kind.strength, kind.even_to, 0.0, 0.0);
    }
    for (slot, rect) in haze.still.iter_mut().zip(still) {
        *slot = (rect.min, rect.max).into();
    }
    camera.insert(haze);
}

/// The texture `forceFieldDistort`.
#[derive(Resource, ExtractResource, Clone)]
#[extract_app(bevy::render::RenderApp)]
struct Noise(Handle<Image>);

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
    // The numbers of the file as they are.
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    commands.insert_resource(Noise(images.add(image)));
}

/// The passes swap the textures of the camera, so their order has to be given.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct HeatHazePass;

pub struct HeatHazePlugin;

impl Plugin for HeatHazePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<HeatHaze>::default(),
            UniformComponentPlugin::<HeatHaze>::default(),
            ExtractResourcePlugin::<Noise>::default(),
        ))
        .add_systems(Startup, load_noise);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(
                Core2d,
                draw_heat_haze
                    .in_set(Core2dSystems::PostProcess)
                    .in_set(HeatHazePass)
                    .after(Core2dSystems::MainPass)
                    .after(fullscreen_material_system::<DistortionUniform>)
                    .before(tonemapping),
            );
    }
}

#[derive(Resource)]
struct HazePipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    id: CachedRenderPipelineId,
}

fn init_pipeline(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
) {
    let texture = || texture_2d(TextureSampleType::Float { filterable: true });
    let filtering = || sampler(SamplerBindingType::Filtering);
    let layout = BindGroupLayoutDescriptor::new(
        "heat_haze_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture(),
                filtering(),
                texture(),
                filtering(),
                uniform_buffer::<HeatHaze>(true),
            ),
        ),
    );
    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("heat_haze".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("shaders/heat_haze.wgsl"),
            targets: vec![Some(TextureFormat::Rgba8UnormSrgb.into())],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(HazePipeline {
        layout,
        // The grabbed picture of the original has the same filter.
        sampler: device.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..default()
        }),
        id,
    });
}

fn draw_heat_haze(
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<HeatHaze>)>,
    pipeline: Res<HazePipeline>,
    cache: Res<PipelineCache>,
    noise: Option<Res<Noise>>,
    images: Res<RenderAssets<GpuImage>>,
    uniforms: Res<ComponentUniforms<HeatHaze>>,
    mut ctx: RenderContext,
) {
    let (target, index) = view.into_inner();
    let ready = cache.get_render_pipeline(pipeline.id);
    let noise = noise.and_then(|noise| images.get(&noise.0));
    let (Some(ready), Some(noise), Some(uniforms)) = (ready, noise, uniforms.uniforms().binding())
    else {
        return;
    };
    let screen = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(
        "heat_haze_bind_group",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((
            screen.source,
            &pipeline.sampler,
            &noise.texture_view,
            &noise.sampler,
            uniforms,
        )),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("heat_haze_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: screen.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(ready);
    pass.set_bind_group(0, &bind_group, &[index.index()]);
    pass.draw(0..3, 0..1);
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
            app.world_mut().spawn((Haze::ALL[1], place));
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
    fn what_lies_over_the_world_stands_still() {
        let (mut app, camera) = app(&[Vec2::new(1000.0, 500.0)]);
        let mut cover = |x: f32, z: f32, width: f32, visible: InheritedVisibility| {
            let sprite = Sprite::from_color(Color::BLACK, Vec2::new(width, 20.0));
            let place = GlobalTransform::from_xyz(x, 500.0, z);
            app.world_mut().spawn((sprite, place, visible));
        };
        cover(1000.0, 510.0, 45.4, InheritedVisibility::VISIBLE);
        cover(1000.0, 501.0, 90.8, InheritedVisibility::VISIBLE);
        cover(1000.0, 501.0, 100.0, InheritedVisibility::HIDDEN);
        cover(1000.0, -85.0, 100.0, InheritedVisibility::VISIBLE);
        app.update();
        let haze = app.world().get::<HeatHaze>(camera).unwrap();
        let sides = haze.still.iter().map(|rect| (rect.x, rect.z));
        let sides: Vec<_> = sides.filter(|(left, right)| left < right).collect();
        for ((left, right), wanted) in sides.iter().zip([(0.4, 0.6), (0.45, 0.55)]) {
            assert!((left - wanted.0).abs() < 1e-5, "{left}");
            assert!((right - wanted.1).abs() < 1e-5, "{right}");
        }
        assert_eq!(sides.len(), 2);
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
