//! `AmplifyColorEffect` and `LightingOverlayEffect`: the colours of the world by
//! its weather, and those of the whole picture during a flash.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
    UniformComponentPlugin,
};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::ViewTarget;
use bevy::render::{RenderApp, RenderStartup};

use platformer_core::remote_assets::AssetState;

use crate::assets::{LoadGameArt, local_assets_dir, read_rgba_file, rgba_to_image};
use crate::heat_haze::HeatHazePass;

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

/// On a camera whose picture gets other colours.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, PartialEq, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct Grade {
    /// The picture is multiplied by it.
    pub light: Vec3,
    /// How far the colours have gone from the first [`Lut`] to the second.
    pub blend: f32,
    pub from: u32,
    pub to: u32,
    /// 1 = only what this camera has drawn itself.
    own: u32,
}

impl Grade {
    /// The colours of what this camera draws.
    pub fn of_layer(from: Lut, to: Lut, blend: f32, light: Vec3) -> Self {
        Self {
            light,
            blend,
            from: from as u32,
            to: to as u32,
            own: 1,
        }
    }

    /// The colours of the whole picture on their way to a table.
    pub fn of_picture(to: Lut, blend: f32) -> Self {
        Self {
            own: 0,
            ..Self::of_layer(Lut::Blank, to, blend, Vec3::ONE)
        }
    }
}

#[derive(Resource, ExtractResource, Clone)]
#[extract_app(bevy::render::RenderApp)]
struct Tables(Handle<Image>);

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
    // The numbers of the file as they are.
    image.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.sampler = ImageSampler::linear();
    commands.insert_resource(Tables(images.add(image)));
}

/// The passes swap the textures of the camera, so their order has to be given.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct GradePass;

pub struct GradePlugin;

impl Plugin for GradePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<Grade>::default(),
            UniformComponentPlugin::<Grade>::default(),
            ExtractResourcePlugin::<Tables>::default(),
        ))
        .add_systems(OnEnter(AssetState::Ready), load_tables.in_set(LoadGameArt));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(
                Core2d,
                (
                    forget_cover.before(Core2dSystems::MainPass),
                    draw_grade
                        .in_set(Core2dSystems::PostProcess)
                        .in_set(GradePass)
                        .after(Core2dSystems::MainPass)
                        .after(HeatHazePass)
                        .before(tonemapping),
                ),
            );
    }
}

#[derive(Resource)]
struct GradePipelines {
    layout: BindGroupLayoutDescriptor,
    forget: CachedRenderPipelineId,
    grade: CachedRenderPipelineId,
}

fn init_pipelines(
    mut commands: Commands,
    cache: Res<PipelineCache>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "grade_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<Grade>(true),
            ),
        ),
    );
    let shader = assets.load("shaders/grade.wgsl");
    let queue = |entry: &'static str, layout: Vec<BindGroupLayoutDescriptor>, writes| {
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(entry.into()),
            layout,
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(entry.into()),
                targets: vec![Some(ColorTargetState {
                    format: TextureFormat::Rgba8UnormSrgb,
                    blend: None,
                    write_mask: writes,
                })],
                ..default()
            }),
            ..default()
        })
    };
    commands.insert_resource(GradePipelines {
        forget: queue("forget_cover", vec![], ColorWrites::ALPHA),
        grade: queue("grade", vec![layout.clone()], ColorWrites::ALL),
        layout,
    });
}

/// Sets the alpha of the picture to 0 before a layer is drawn over it, so that
/// afterwards it tells how much of a pixel belongs to the layer.
fn forget_cover(
    view: ViewQuery<&ViewTarget, With<Grade>>,
    pipelines: Res<GradePipelines>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let Some(ready) = cache.get_render_pipeline(pipelines.forget) else {
        return;
    };
    let target = view.into_inner();
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("forget_cover_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target.main_texture_view(),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    pass.set_pipeline(ready);
    pass.draw(0..3, 0..1);
}

/// The index outlives a [`Grade`] that is taken away.
fn draw_grade(
    view: ViewQuery<(&ViewTarget, &DynamicUniformIndex<Grade>), With<Grade>>,
    pipelines: Res<GradePipelines>,
    cache: Res<PipelineCache>,
    tables: Option<Res<Tables>>,
    images: Res<RenderAssets<GpuImage>>,
    uniforms: Res<ComponentUniforms<Grade>>,
    mut ctx: RenderContext,
) {
    let (target, index) = view.into_inner();
    let ready = cache.get_render_pipeline(pipelines.grade);
    let tables = tables.and_then(|tables| images.get(&tables.0));
    let (Some(ready), Some(tables), Some(uniforms)) =
        (ready, tables, uniforms.uniforms().binding())
    else {
        return;
    };
    let screen = target.post_process_write();
    let bind_group = ctx.render_device().create_bind_group(
        "grade_bind_group",
        &cache.get_bind_group_layout(&pipelines.layout),
        &BindGroupEntries::sequential((
            screen.source,
            &tables.texture_view,
            &tables.sampler,
            uniforms,
        )),
    );
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("grade_pass"),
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
