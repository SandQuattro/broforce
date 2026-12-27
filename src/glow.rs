//! The image effect `BloomAndLensFlares` of the level, and its look on the
//! cutscene cards. The camera of the cards, `3DTextCam` in the original, lies over
//! everything else and has `Vignetting`, too, with the same settings for the bros
//! and for the bosses.
//!
//! The passes work on sRGB-encoded copies of the picture, because the original
//! blurs, adds, and multiplies such values.

use bevy::core_pipeline::FullscreenShader;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{
    ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
    UniformComponentPlugin,
};
use bevy::render::render_resource::binding_types::{sampler, texture_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::{CachedTexture, TextureCache};
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderStartup, RenderSystems};

use crate::boss_cutscene::BossCard;
use crate::cutscene::CutsceneState;
use crate::grade::GradePass;
use crate::layers::OverlayCamera;
use crate::menu::{GameScreen, is_playing};

/// On a camera whose picture glows.
#[derive(Component, ExtractComponent, ShaderType, Clone, Copy, PartialEq, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct Glow {
    pub intensity: f32,
    /// Only what is brighter glows.
    pub threshold: f32,
}

/// The glow of the cards.
const CARD_GLOW: Glow = Glow {
    intensity: 0.9,
    threshold: 0.31,
};

/// Beside [`CARD_GLOW`] while a card is up: how often the effects run.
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
    cam_q: Query<(Entity, Option<&CardLook>), With<OverlayCamera>>,
) {
    let runs = if boss.id() == Some(FIRST_WURM) { 2 } else { 1 };
    let wanted = (state.active && is_playing(screen)).then_some(CardLook(runs));
    for (camera, current) in &cam_q {
        if current.copied() != wanted {
            match wanted {
                Some(look) => commands.entity(camera).insert((look, CARD_GLOW)),
                None => commands.entity(camera).remove::<(CardLook, Glow)>(),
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
    /// Entry point of `glow.wgsl`.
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

/// `sepBlurSpread` of the level: every round reaches farther by a half of it.
const SPREAD: f32 = 4.49;
/// The same of the cards.
const CARD_SPREAD: f32 = 2.47;
/// `Vignetting.blurSpread`.
const CORNER_SPREAD: f32 = 1.5;

/// `BloomAndLensFlares.OnRenderImage`.
const LEVEL: [Pass; 11] = {
    use Slot::*;
    [
        pass("encode", Screen, Picture),
        pass("shrink", Picture, Half),
        pass("shrink", Half, QuarterA),
        pass("bright", QuarterA, QuarterB),
        blur("blur_glow", 0.0, SPREAD, QuarterB, QuarterC),
        blur("blur_glow", SPREAD, 0.0, QuarterC, QuarterA),
        blur("blur_glow", 0.0, SPREAD * 1.5, QuarterA, QuarterC),
        blur("blur_glow", SPREAD * 1.5, 0.0, QuarterC, QuarterA),
        blur("blur_glow", 0.0, SPREAD * 2.0, QuarterA, QuarterC),
        blur("blur_glow", SPREAD * 2.0, 0.0, QuarterC, QuarterA),
        mix("add_glow", Picture, QuarterA, Screen),
    ]
};

/// The same with fewer rounds, then `Vignetting.OnRenderImage`.
const CARD: [Pass; 16] = {
    use Slot::*;
    [
        pass("encode", Screen, Picture),
        pass("shrink", Picture, Half),
        pass("shrink", Half, QuarterA),
        pass("bright", QuarterA, QuarterB),
        blur("blur_glow", 0.0, CARD_SPREAD, QuarterB, QuarterC),
        blur("blur_glow", CARD_SPREAD, 0.0, QuarterC, QuarterA),
        blur("blur_glow", 0.0, CARD_SPREAD * 1.5, QuarterA, QuarterC),
        blur("blur_glow", CARD_SPREAD * 1.5, 0.0, QuarterC, QuarterA),
        mix("screen_glow", Picture, QuarterA, Glowing),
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

pub struct GlowPlugin;

impl Plugin for GlowPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<Glow>::default(),
            UniformComponentPlugin::<Glow>::default(),
            ExtractComponentPlugin::<CardLook>::default(),
        ));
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
                draw_glow
                    .in_set(Core2dSystems::PostProcess)
                    // The sets themselves are ordered only where the scheduler
                    // sees a conflict; it does not see the swap of the textures
                    // in `post_process_write`.
                    .after(Core2dSystems::MainPass)
                    .after(GradePass)
                    .before(tonemapping),
            );
    }
}

#[derive(Resource)]
struct GlowPipelines {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    /// In the order of [`LEVEL`] and of [`CARD`].
    level: Vec<CachedRenderPipelineId>,
    card: Vec<CachedRenderPipelineId>,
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
        "glow_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture(),
                texture(),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<Glow>(true),
            ),
        ),
    );
    let shader = assets.load("shaders/glow.wgsl");
    let queue = |pass: &Pass| {
        let format = match pass.to {
            Slot::Screen => TextureFormat::Rgba8UnormSrgb,
            _ => ENCODED,
        };
        let constants = [("STEP_X", pass.step.x), ("STEP_Y", pass.step.y)];
        cache.queue_render_pipeline(RenderPipelineDescriptor {
            label: Some(format!("glow_{}", pass.shader).into()),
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
    };
    let level = LEVEL.iter().map(queue).collect();
    let card = CARD.iter().map(queue).collect();
    let sampler = device.create_sampler(&SamplerDescriptor {
        min_filter: FilterMode::Linear,
        mag_filter: FilterMode::Linear,
        ..default()
    });
    commands.insert_resource(GlowPipelines {
        layout,
        sampler,
        level,
        card,
    });
}

/// In the order of [`TEXTURES`].
#[derive(Component)]
struct GlowTextures([CachedTexture; TEXTURES.len()]);

impl GlowTextures {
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
    views: Query<(Entity, &ExtractedCamera, Has<Glow>, Has<GlowTextures>)>,
) {
    for (view, camera, shown, prepared) in &views {
        let Some(size) = camera.physical_viewport_size.filter(|_| shown) else {
            if prepared {
                commands.entity(view).remove::<GlowTextures>();
            }
            continue;
        };
        let textures = TEXTURES.map(|(_, divisor)| {
            let size = (size / divisor).max(UVec2::ONE);
            cache.get(
                &device,
                TextureDescriptor {
                    label: Some("glow_texture"),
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
        commands.entity(view).insert(GlowTextures(textures));
    }
}

fn draw_glow(
    view: ViewQuery<(
        &ViewTarget,
        &DynamicUniformIndex<Glow>,
        Option<&CardLook>,
        &GlowTextures,
    )>,
    pipelines: Res<GlowPipelines>,
    cache: Res<PipelineCache>,
    uniforms: Res<ComponentUniforms<Glow>>,
    mut ctx: RenderContext,
) {
    let (target, index, card, textures) = view.into_inner();
    let (passes, ids, runs) = match card {
        Some(card) => (&CARD[..], &pipelines.card, card.0),
        None => (&LEVEL[..], &pipelines.level, 1),
    };
    let ready = ids.iter().map(|&id| cache.get_render_pipeline(id));
    let ready = ready.collect::<Option<Vec<_>>>();
    let (Some(ready), Some(uniforms)) = (ready, uniforms.uniforms().binding()) else {
        return;
    };
    let layout = cache.get_bind_group_layout(&pipelines.layout);
    for _ in 0..runs {
        let screen = target.post_process_write();
        for (pass, pipeline) in passes.iter().zip(&ready) {
            let bind_group = ctx.render_device().create_bind_group(
                "glow_bind_group",
                &layout,
                &BindGroupEntries::sequential((
                    textures.view(pass.picture).unwrap_or(screen.source),
                    textures.view(pass.soft).unwrap_or(screen.source),
                    &pipelines.sampler,
                    uniforms.clone(),
                )),
            );
            let mut render_pass = ctx
                .command_encoder()
                .begin_render_pass(&RenderPassDescriptor {
                    label: Some("glow_pass"),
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
            render_pass.set_bind_group(0, &bind_group, &[index.index()]);
            render_pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boss_cutscene::start_boss_cutscene;
    use crate::cutscene::CutsceneQueue;
    use crate::parallax::ParallaxCamera;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<CutsceneState>()
            .init_resource::<CutsceneQueue>()
            .init_resource::<BossCard>()
            .init_resource::<Assets<Image>>()
            .insert_resource(GameScreen::Playing)
            .add_systems(Update, (start_boss_cutscene, update_card_look).chain());
        let camera = app.world_mut().spawn((ParallaxCamera, OverlayCamera)).id();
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
        for pass in LEVEL.iter().chain(&CARD) {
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
