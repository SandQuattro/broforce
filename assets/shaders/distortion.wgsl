// Fullscreen radial space-warp shockwave shader matching Broforce's
// `AssMouthDistortionEffect` + `Quick Distortion Wobble` (`SphereBlur1`
// displacement ring) spawned by `NoisyCricket.MakeEffects`.

struct FullscreenVertexOutput {
    @builtin(position)
    position: vec4<f32>,
    @location(0)
    uv: vec2<f32>,
};

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var texture_sampler: sampler;

struct DistortionUniform {
    // Each slot: (center_u, center_v, radius_v, strength).
    waves: array<vec4<f32>, 4>,
    // (aspect_ratio, unused, unused, unused)
    params: vec4<f32>,
};

@group(0) @binding(2) var<uniform> settings: DistortionUniform;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let aspect = max(settings.params.x, 0.1);
    var offset = vec2<f32>(0.0, 0.0);

    for (var i = 0u; i < 4u; i = i + 1u) {
        let w = settings.waves[i];
        if w.w <= 0.0001 {
            continue;
        }
        let delta = vec2<f32>((in.uv.x - w.x) * aspect, in.uv.y - w.y);
        let dist = length(delta);
        let radius = max(w.z, 0.01);
        // Thick soft torus profile matching `SphereBlur1` (`Displacement Ring`):
        // strong outward compression on the wavefront crest + trailing lens pull.
        let ring_w = max(0.062, radius * 0.36);
        let x = (dist - radius) / ring_w;
        if abs(x) < 2.8 {
            let envelope = exp(-x * x * 2.6);
            let ripple = envelope * sin(clamp(x, -1.7, 1.7) * 1.9 + 1.15);
            let dir = select(vec2<f32>(0.0, 0.0), delta / dist, dist > 0.0005);
            offset = offset + dir * (ripple * w.w) / vec2<f32>(aspect, 1.0);
        }
    }

    if dot(offset, offset) < 1e-9 {
        return textureSample(screen_texture, texture_sampler, in.uv);
    }

    // `Custom/Interference` only moves the picture.
    let uv = clamp(in.uv + offset, vec2<f32>(0.001), vec2<f32>(0.999));
    return textureSample(screen_texture, texture_sampler, uv);
}
