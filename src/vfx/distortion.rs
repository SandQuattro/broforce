use bevy::core_pipeline::fullscreen_material::FullscreenMaterial;
use bevy::core_pipeline::schedule::{Core2d, Core2dSystems};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs, ScheduleLabel};
use bevy::ecs::system::BoxedSystem;
use bevy::prelude::*;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::shader::ShaderRef;

use crate::cutscene::CutsceneState;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};

/// Fullscreen space-warp post-process uniform attached to `Camera2d`.
///
/// Matches Broforce's `AssMouthDistortionEffect` + `Quick Distortion Wobble`
/// (`SphereBlur1` displacement ring) spawned by `NoisyCricket.MakeEffects`.
#[derive(Component, ExtractComponent, Clone, Copy, ShaderType, Default, Debug)]
#[extract_app(bevy::render::RenderApp)]
pub struct DistortionUniform {
    /// Up to 4 simultaneous shockwave rings: `(center_u, center_v, radius_v, strength)`.
    pub waves: [Vec4; 4],
    /// `(aspect_ratio, 0, 0, 0)`.
    pub params: Vec4,
}

impl FullscreenMaterial for DistortionUniform {
    fn fragment_shader() -> ShaderRef {
        "shaders/distortion.wgsl".into()
    }

    fn schedule() -> impl ScheduleLabel + Clone {
        Core2d
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core2dSystems::PostProcess)
            .before(tonemapping)
    }
}

/// Live world-space shockwave ring mirroring `DistortionGrow` (`Quick Distortion Wobble`).
///
/// Exact original `DistortionGrow.Update` runs at half-speed time (`t = dt * 0.5`),
/// growing `size += grow_rate * t`, decaying `grow_rate *= 1 - t * lerp_decrease`,
/// and rendering with `Clamp(_curAlpha * 2, 0, 1) * alpha_m` so the warp stays
/// strong and unmistakable across the whole expansion before smoothly fading out.
#[derive(Clone, Copy, Debug)]
pub struct ActiveDistortionWave {
    pub world_pos: Vec2,
    /// Current diameter in Broforce world pixels (`startSize`).
    pub size: f32,
    /// Expansion speed in px/s (`growRate`, applied with `t = 0.5 * dt`).
    pub grow_rate: f32,
    /// Velocity damping rate (`growRateLerpDecrease`).
    pub lerp_decrease: f32,
    /// Remaining half-speed lifetime (`_curAlpha`; `0.34` => `0.68s` visible!).
    pub alpha: f32,
    /// Peak shader displacement strength (`alphaM` scaled into screen UV).
    pub peak_strength: f32,
}

/// Resource tracking active space-warp shockwave rings projected into `DistortionUniform`.
#[derive(Resource, Default, Debug)]
pub struct DistortionWaves {
    pub waves: Vec<ActiveDistortionWave>,
}

impl DistortionWaves {
    /// Spawns Broforce's signature `Quick Distortion Wobble` (`wobblePuff` on `NoisyCricket`):
    /// bold, lingering (`~0.68s`) space-time lensing ring across the whole blast area!
    pub fn spawn_noisy_wobble(&mut self, world_pos: Vec2) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(ActiveDistortionWave {
            world_pos,
            size: 52.0,
            grow_rate: 680.0,
            lerp_decrease: 2.0,
            alpha: 0.34,
            peak_strength: 0.068,
        });
    }

    /// Spawns `Quick Distortion Wobble Small` for heavy regular blasts (barrels, rockets).
    pub fn spawn_blast_wobble(&mut self, world_pos: Vec2) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(ActiveDistortionWave {
            world_pos,
            size: 42.0,
            grow_rate: 520.0,
            lerp_decrease: 1.5,
            alpha: 0.18,
            peak_strength: 0.026,
        });
    }

    /// `distortionPinchGrowPrefab`, which shrinks.
    pub fn spawn_pinch(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 144.0,
            grow_rate: -400.0,
            lerp_decrease: 3.0,
            alpha: 0.4,
            peak_strength: 0.6 * STRENGTH,
        });
    }

    /// `distortionWobbleGrowPrefab`.
    pub fn spawn_zone_end(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 80.0,
            grow_rate: 1300.0,
            lerp_decrease: 2.0,
            alpha: 0.5,
            peak_strength: 2.0 * STRENGTH,
        });
    }

    /// `CreateDistortionWobbleLargeRingFullScreenEffect`. It is out of the picture long
    /// before its `alpha` of 9 is gone.
    pub fn spawn_large_ring(&mut self, world_pos: Vec2) {
        self.add(ActiveDistortionWave {
            world_pos,
            size: 80.0,
            grow_rate: 1355.0,
            lerp_decrease: 0.1,
            alpha: 0.9,
            peak_strength: 2.0 * STRENGTH,
        });
    }

    fn add(&mut self, wave: ActiveDistortionWave) {
        if self.waves.len() >= 4 {
            self.waves.remove(0);
        }
        self.waves.push(wave);
    }
}

/// The part of the screen that an `alphaM` of 1 moves a picture by.
const STRENGTH: f32 = 0.034;

/// Half of the level part in the picture of this camera.
pub fn picture_half(camera: &Camera, place: &Transform) -> Vec2 {
    let aspect = camera
        .logical_viewport_size()
        .filter(|s| s.y > 1.0)
        .map(|s| s.x / s.y)
        .unwrap_or(1728.0 / 990.0);
    let half_w = VIEW_HALF_WIDTH * place.scale.x;
    Vec2::new(half_w, half_w / aspect.max(0.1))
}

/// Steps all active `DistortionGrow` shockwaves using the original half-speed
/// clock (`t = clamp(dt * 0.5, 0, 0.033)`) and uploads UV rings to `Camera2d`.
pub fn update_distortion_waves(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    mut waves: ResMut<DistortionWaves>,
    mut cam_q: Query<(&Camera, &Transform, &mut DistortionUniform), With<ParallaxCamera>>,
) {
    if cutscene.is_some_and(|c| c.active) {
        // The pass is fullscreen and would warp the picture of the cutscene.
        for (_, _, mut uniform) in &mut cam_q {
            uniform.waves = [Vec4::ZERO; 4];
        }
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    let t = (dt * 0.5).clamp(0.0, 0.033);
    for w in &mut waves.waves {
        w.size += w.grow_rate * t;
        w.grow_rate *= (1.0 - w.lerp_decrease * t).max(0.0);
        w.alpha = (w.alpha - t).max(0.0);
    }
    waves.waves.retain(|w| w.alpha > 0.002);

    let Ok((camera, cam_tf, mut uniform)) = cam_q.single_mut() else {
        return;
    };
    let Vec2 {
        x: half_w,
        y: half_h,
    } = picture_half(camera, cam_tf);
    let aspect = half_w / half_h;
    let cam_pos = cam_tf.translation.truncate();

    uniform.waves = [Vec4::ZERO; 4];
    uniform.params = Vec4::new(aspect, 0.0, 0.0, 0.0);
    for (slot, w) in uniform.waves.iter_mut().zip(waves.waves.iter()) {
        let u = 0.5 + (w.world_pos.x - cam_pos.x) / (2.0 * half_w);
        let v = 0.5 - (w.world_pos.y - cam_pos.y) / (2.0 * half_h);
        let radius_v = (w.size * 0.5) / (2.0 * half_h);
        // `DistortionGrow.Update`: `Clamp(_curAlpha * 2, 0, 1) * alphaM` keeps the
        // distortion punchy across the first half of expansion, then smoothly fades.
        let rendered_alpha = (w.alpha * 3.2).clamp(0.0, 1.0);
        let strength = rendered_alpha * w.peak_strength;
        *slot = Vec4::new(u, v, radius_v, strength);
    }
}
