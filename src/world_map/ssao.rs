//! `ScreenSpaceAmbientObscurance` (`BuildPlayer-WorldMap3D` `Main Camera`):
//! subtle `15%` screen-space ambient obscurance between buildings, trees, and
//! terrain creases on the 3D world map (`intensity = 0.15`, `radius = 0.10`,
//! `blurIterations = 1`, `blurFilterDistance = 0.0`, `downsample = 0`).

use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::core_2d::{main_opaque_pass_2d, main_transparent_pass_2d};
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::prelude::*;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
    UniformComponentPlugin,
};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{texture_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{RenderApp, RenderStartup};

use super::shadows;

/// Distinct target format so [`super::art::MapMaterial`] dispatches to the
/// `view_depth` fragment entry point for this camera only.
pub const DEPTH_FORMAT: TextureFormat = TextureFormat::Rg32Float;
/// Offscreen view-depth target resolution (`16:9` matching the default viewport).
const DEPTH_WIDTH: u32 = 1280;
const DEPTH_HEIGHT: u32 = 720;

/// Serialized `ScreenSpaceAmbientObscurance` fields on `BuildPlayer-WorldMap3D`
/// `Main Camera`.
pub const INTENSITY: f32 = 0.15;
pub const RADIUS: f32 = 0.10;

/// Marker on the child depth camera that mirrors the globe camera's perspective
/// projection for SSAO reconstruction.
#[derive(Component)]
pub struct DepthCamera;

/// Uniform parameters attached to the main 3D world map camera (`globe`).
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, Debug, PartialEq)]
#[extract_app(bevy::render::RenderApp)]
pub struct WorldMapSsao {
    /// `(tan(fov / 2) * aspect, tan(fov / 2))` for view-space reconstruction.
    pub proj_scale: Vec2,
    pub intensity: f32,
    pub radius: f32,
}

impl WorldMapSsao {
    pub fn new(fov_radians: f32, aspect: f32) -> Self {
        let half_y = (fov_radians * 0.5).tan();
        Self {
            proj_scale: Vec2::new(half_y * aspect.max(0.1), half_y),
            intensity: INTENSITY,
            radius: RADIUS,
        }
    }
}

/// Extracted handle to the linear view-depth texture written by [`DepthCamera`].
#[derive(Resource, ExtractResource, Clone)]
#[extract_app(bevy::render::RenderApp)]
pub struct DepthImage(pub Handle<Image>);

pub fn depth_picture() -> Image {
    let mut picture = Image::new_target_texture(DEPTH_WIDTH, DEPTH_HEIGHT, DEPTH_FORMAT, None);
    picture.asset_usage = RenderAssetUsages::RENDER_WORLD;
    picture
}

/// Child camera of `globe` that writes positive linear eye depth (`0.3..=18.0`)
/// of opaque world map meshes into [`DEPTH_FORMAT`].
pub fn depth_camera(picture: Handle<Image>) -> impl Bundle {
    // Background sky clears to `100.0` (> far plane `18.0`) so SSAO skips sky pixels.
    let sky = Color::linear_rgb(100.0, 0.0, 0.0);
    (
        Camera2d,
        Camera {
            order: -2,
            clear_color: ClearColorConfig::Custom(sky),
            ..default()
        },
        RenderTarget::Image(picture.into()),
        Msaa::Off,
        RenderLayers::layer(shadows::CASTERS),
        Projection::Perspective(PerspectiveProjection {
            near: 0.3,
            far: 18.0,
            ..default()
        }),
        Transform::IDENTITY,
        DepthCamera,
    )
}

pub struct SsaoPlugin;

impl Plugin for SsaoPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<WorldMapSsao>::default(),
            UniformComponentPlugin::<WorldMapSsao>::default(),
            ExtractResourcePlugin::<DepthImage>::default(),
        ));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipeline)
            .add_systems(
                Core2d,
                draw_ssao
                    .in_set(Core2dSystems::MainPass)
                    .after(main_opaque_pass_2d)
                    .before(main_transparent_pass_2d),
            );
    }
}

#[derive(Resource)]
struct SsaoPipeline {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

fn init_pipeline(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "world_map_ssao_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                uniform_buffer::<WorldMapSsao>(true),
            ),
        ),
    );
    let shader = assets.load("shaders/world_map_ssao.wgsl");
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("world_map_ssao_pipeline".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader,
            entry_point: Some("fragment".into()),
            targets: vec![Some(ColorTargetState {
                #[cfg(target_arch = "wasm32")]
                format: TextureFormat::Rgba8UnormSrgb,
                #[cfg(not(target_arch = "wasm32"))]
                format: TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(SsaoPipeline { layout, pipeline });
}

fn draw_ssao(
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<WorldMapSsao>), With<WorldMapSsao>>,
    pipeline: Res<SsaoPipeline>,
    cache: Res<PipelineCache>,
    depth_handle: Option<Res<DepthImage>>,
    images: Res<RenderAssets<GpuImage>>,
    uniforms: Res<ComponentUniforms<WorldMapSsao>>,
    mut ctx: RenderContext,
) {
    let (target, index) = view.into_inner();
    let ready = cache.get_render_pipeline(pipeline.pipeline);
    let depth = depth_handle.and_then(|d| images.get(&d.0));
    let (Some(ready), Some(depth), Some(uniforms)) = (ready, depth, uniforms.uniforms().binding())
    else {
        return;
    };
    let screen = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(
        "world_map_ssao_bind_group",
        &cache.get_bind_group_layout(&pipeline.layout),
        &BindGroupEntries::sequential((screen.source, &depth.texture_view, uniforms)),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("world_map_ssao_pass"),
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

    #[test]
    fn ssao_uniform_matches_world_map_camera_parameters() {
        let ssao = WorldMapSsao::new(30.0_f32.to_radians(), 16.0 / 9.0);
        assert!((ssao.intensity - 0.15).abs() < 1e-6);
        assert!((ssao.radius - 0.10).abs() < 1e-6);
        let expected_y = (15.0_f32.to_radians()).tan();
        assert!((ssao.proj_scale.y - expected_y).abs() < 1e-5);
        assert!((ssao.proj_scale.x - expected_y * (16.0 / 9.0)).abs() < 1e-5);
    }
}
