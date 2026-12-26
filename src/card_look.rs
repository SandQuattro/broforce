//! Look of the cutscene cards: the image effects `BloomAndLensFlares` and
//! `Vignetting` of the original's `3DTextCam`. The camera lies over everything
//! else and has the same settings on the cards of the bros and of the bosses.
//!
//! The passes work on sRGB-encoded copies of the picture, because the original
//! blurs, adds, and multiplies such values.

use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::fullscreen_material::fullscreen_material_system;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::{CachedTexture, TextureCache};
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::boss_cutscene::BossCard;
use crate::cutscene::CutsceneState;
use crate::menu::{GameScreen, is_playing};
use crate::parallax::ParallaxCamera;
use crate::vfx::DistortionUniform;

/// On the camera while a card is up: how often the effects run.
#[derive(Component, ExtractComponent, Clone, Copy, PartialEq, Eq, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct CardLook(u32);

/// `CutsceneFirstWurm` has the effects on the camera of its sprites, too.
const FIRST_WURM: usize = 103;

/// Switches the effects on and off with the card.
pub fn update_card_look(
    mut commands: Commands,
    screen: Option<Res<GameScreen>>,
    state: Res<CutsceneState>,
    boss: Res<BossCard>,
    cam_q: Query<(Entity, Option<&CardLook>), With<ParallaxCamera>>,
) {
    let runs = if boss.id() == Some(FIRST_WURM) { 2 } else { 1 };
    let wanted = (state.active && is_playing(screen)).then_some(CardLook(runs));
    for (camera, current) in &cam_q {
        if current.copied() != wanted {
            match wanted {
                Some(look) => commands.entity(camera).insert(look),
                None => commands.entity(camera).remove::<CardLook>(),
            };
        }
    }
}

/// Where a pass reads and writes.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Screen,
    Picture,
    Glowing,
    Half,
    QuarterA,
    QuarterB,
    QuarterC,
}

/// The slots behind [`Slot::Screen`] with the divisors of their sizes.
const TEXTURES: [(Slot, u32); 6] = [
    (Slot::Picture, 1),
    (Slot::Glowing, 1),
    (Slot::Half, 2),
    (Slot::QuarterA, 4),
    (Slot::QuarterB, 4),
    (Slot::QuarterC, 4),
];

struct Pass {
    /// Entry point of `card_look.wgsl`.
    shader: &'static str,
    /// `offsets` of a blur, horizontal and vertical.
    step: Vec2,
    picture: Slot,
    soft: Slot,
    to: Slot,
}

const fn pass(shader: &'static str, picture: Slot, to: Slot) -> Pass {
    Pass {
        shader,
        step: Vec2::ZERO,
        picture,
        soft: picture,
        to,
    }
}

const fn blur(shader: &'static str, x: f32, y: f32, picture: Slot, to: Slot) -> Pass {
    Pass {
        step: Vec2::new(x / 512.0, y / 512.0),
        ..pass(shader, picture, to)
    }
}

const fn mix(shader: &'static str, picture: Slot, soft: Slot, to: Slot) -> Pass {
    Pass {
        soft,
        ..pass(shader, picture, to)
    }
}

/// `sepBlurSpread`: the second round reaches half as far again.
const GLOW_SPREAD: f32 = 2.47;
/// `Vignetting.blurSpread`.
const CORNER_SPREAD: f32 = 1.5;

/// `BloomAndLensFlares.OnRenderImage`, then `Vignetting.OnRenderImage`.
const PASSES: [Pass; 16] = {
    use Slot::*;
    [
        pass("encode", Screen, Picture),
        pass("shrink", Picture, Half),
        pass("shrink", Half, QuarterA),
        pass("bright", QuarterA, QuarterB),
        blur("blur_glow", 0.0, GLOW_SPREAD, QuarterB, QuarterC),
        blur("blur_glow", GLOW_SPREAD, 0.0, QuarterC, QuarterA),
        blur("blur_glow", 0.0, GLOW_SPREAD * 1.5, QuarterA, QuarterC),
        blur("blur_glow", GLOW_SPREAD * 1.5, 0.0, QuarterC, QuarterA),
        mix("add_glow", Picture, QuarterA, Glowing),
        pass("shrink", Glowing, Half),
        pass("shrink", Half, QuarterA),
        blur("blur_corners", 0.0, CORNER_SPREAD, QuarterA, QuarterC),
        blur("blur_corners", CORNER_SPREAD, 0.0, QuarterC, QuarterA),
        blur("blur_corners", 0.0, CORNER_SPREAD, QuarterA, QuarterC),
        blur("blur_corners", CORNER_SPREAD, 0.0, QuarterC, QuarterA),
        mix("finish", Glowing, QuarterA, Screen),
    ]
};

const ENCODED: TextureFormat = TextureFormat::Rgba8Unorm;

pub struct CardLookPlugin;

impl Plugin for CardLookPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ExtractComponentPlugin::<CardLook>::default());
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .add_systems(RenderStartup, init_pipelines)
            .add_systems(
                Render,
                prepare_textures.in_set(RenderSystems::PrepareResources),
            )
            .add_systems(
                Core2d,
                draw_card_look
                    .in_set(Core2dSystems::PostProcess)
                    // The sets themselves are ordered only where the scheduler
                    // sees a conflict; it does not see the swap of the textures
                    // in `post_process_write`.
                    .after(Core2dSystems::MainPass)
                    .after(fullscreen_material_system::<DistortionUniform>)
                    .before(tonemapping),
            );
    }
}

#[derive(Resource)]
struct CardLookPipelines {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    /// In the order of [`PASSES`].
    passes: Vec<CachedRenderPipelineId>,
}

fn init_pipelines(
    mut commands: Commands,
    device: Res<RenderDevice>,
    cache: Res<PipelineCache>,
    assets: Res<AssetServer>,
    fullscreen: Res<FullscreenShader>,
) {
    let texture = || texture_2d(TextureSampleType::Float { filterable: true });
    let layout = BindGroupLayoutDescriptor::new(
        "card_look_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (texture(), texture(), sampler(SamplerBindingType::Filtering)),
        ),
    );
    let shader = assets.load("shaders/card_look.wgsl");
    let passes = PASSES.iter().map(|pass| {
        let format = match pass.to {
            Slot::Screen => TextureFormat::Rgba8UnormSrgb,
            _ => ENCODED,
        };
        let constants = [("STEP_X", pass.step.x), ("STEP_Y", pass.step.y)];
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("card_look_{}", pass.shader).into()),
            layout: vec![layout.clone()],
            vertex: fullscreen.to_vertex_state(),
            fragment: Some(FragmentState {
                shader: shader.clone(),
                entry_point: Some(pass.shader.into()),
                targets: vec![Some(format.into())],
                constants: constants.map(|(k, v)| (k.into(), v.into())).to_vec(),
                ..default()
            }),
            ..default()
        })
    });
    let passes = passes.collect();
    let sampler = device.create_sampler(&SamplerDescriptor {
        min_filter: FilterMode::Linear,
        mag_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(CardLookPipelines {
        layout,
        sampler,
        passes,
    });
}

/// In the order of [`TEXTURES`].
#[derive(Component)]
struct CardTextures([CachedTexture; TEXTURES.len()]);

impl CardTextures {
    /// `None` for the screen.
    fn view(&self, slot: Slot) -> Option<&TextureView> {
        let index = TEXTURES.iter().position(|t| t.0 == slot)?;
        Some(&self.0[index].default_view)
    }
}

fn prepare_textures(
    mut commands: Commands,
    mut cache: ResMut<TextureCache>,
    device: Res<RenderDevice>,
    views: Query<(Entity, &ExtractedCamera, Has<CardLook>, Has<CardTextures>)>,
) {
    for (view, camera, shown, prepared) in &views {
        let Some(size) = camera.physical_viewport_size.filter(|_| shown) else {
            if prepared {
                commands.entity(view).remove::<CardTextures>();
            }
            continue;
        };
        let textures = TEXTURES.map(|(_, divisor)| {
            let size = (size / divisor).max(UVec2::ONE);
            cache.get(
                &device,
                TextureDescriptor {
                    label: Some("card_look_texture"),
                    size: Extent3d {
                        width: size.x,
                        height: size.y,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: TextureDimension::D2,
                    format: ENCODED,
                    usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
            )
        });
        commands.entity(view).insert(CardTextures(textures));
    }
}

fn draw_card_look(
    view: ViewQuery<(&ViewTarget, &CardLook, &CardTextures)>,
    pipelines: Res<CardLookPipelines>,
    cache: Res<PipelineCache>,
    mut ctx: RenderContext,
) {
    let (target, look, textures) = view.into_inner();
    let ready = pipelines.passes.iter();
    let ready = ready.map(|&id| cache.get_render_pipeline(id));
    let Some(ready) = ready.collect::<Option<Vec<_>>>() else {
        return;
    };
    let layout = cache.get_bind_group_layout(&pipelines.layout);
    for _ in 0..look.0 {
        let screen = target.post_process_write();
        for (pass, pipeline) in PASSES.iter().zip(&ready) {
            let bind_group = ctx.render_device().create_bind_group(
                "card_look_bind_group",
                &layout,
                &BindGroupEntries::sequential((
                    textures.view(pass.picture).unwrap_or(screen.source),
                    textures.view(pass.soft).unwrap_or(screen.source),
                    &pipelines.sampler,
                )),
            );
            let mut render_pass = ctx
                .command_encoder()
                .begin_render_pass(&RenderPassDescriptor {
                    label: Some("card_look_pass"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: textures.view(pass.to).unwrap_or(screen.destination),
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations::default(),
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            render_pass.set_pipeline(pipeline);
            render_pass.set_bind_group(0, &bind_group, &[]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_cutscene::start_boss_cutscene;
    use crate::cutscene::CutsceneQueue;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<CutsceneState>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<BossCard>()
            .init_resource::<Assets<Image>>()
            .insert_resource(GameScreen::Playing)
            .add_systems(Update, (start_boss_cutscene, update_card_look).chain());
        let camera = app.world_mut().spawn(ParallaxCamera).id();
        (app, camera)
    }

    fn look(app: &mut App, camera: Entity) -> Option<u32> {
        app.update();
        app.world().get::<CardLook>(camera).map(|look| look.0)
    }

    #[test]
    fn effects_last_as_long_as_the_card() {
        let (mut app, camera) = app();
        assert_eq!(look(&mut app, camera), None);
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        assert_eq!(look(&mut app, camera), Some(1), "the card of a bro");
        app.insert_resource(GameScreen::MainMenu);
        assert_eq!(look(&mut app, camera), None);
        app.insert_resource(GameScreen::Playing);
        assert_eq!(look(&mut app, camera), Some(1));
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        assert_eq!(look(&mut app, camera), None);
    }

    #[test]
    fn first_wurm_has_the_effects_twice() {
        for (id, runs) in [(105, 1), (FIRST_WURM, 2)] {
            let (mut app, camera) = app();
            app.world_mut().resource_mut::<CutsceneQueue>().0 = Some(id);
            assert_eq!(look(&mut app, camera), Some(runs), "card {id}");
        }
    }

    #[test]
    fn no_pass_reads_the_texture_it_writes() {
        for pass in &PASSES {
            let read = [pass.picture, pass.soft];
            // The screen is a pair of textures.
            assert!(
                pass.to == Slot::Screen || !read.contains(&pass.to),
                "{}",
                pass.shader
            );
        }
    }
}
