//! Broforce-specific radial distortion presets and `ParallaxCamera` UV projection
//! built on top of [`platformer_core::distortion`].

use bevy::prelude::*;
pub use platformer_core::distortion::{
    DistortionRenderPlugin, DistortionUniform, DistortionWave, DistortionWaves,
};

use crate::cutscene::CutsceneState;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};

/// The part of the screen that an `alphaM` of 1 moves a picture by.
const STRENGTH: f32 = 0.034;

/// Broforce-specific shockwave presets layered on top of
/// [`platformer_core::distortion::DistortionWaves`].
pub fn spawn_zone_end(waves: &mut DistortionWaves, world_pos: Vec2) {
    waves.push(DistortionWave {
        world_pos,
        size: 80.0,
        grow_rate: 1300.0,
        lerp_decrease: 2.0,
        alpha: 0.5,
        peak_strength: 2.0 * STRENGTH,
    });
}

/// `CreateDistortionWobbleLargeRingFullScreenEffect`. It is out of the picture long
/// before its `alpha` of 0.9 is gone.
pub fn spawn_large_ring(waves: &mut DistortionWaves, world_pos: Vec2) {
    waves.push(DistortionWave {
        world_pos,
        size: 80.0,
        grow_rate: 1355.0,
        lerp_decrease: 0.1,
        alpha: 0.9,
        peak_strength: 2.0 * STRENGTH,
    });
}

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
