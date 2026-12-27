// `Custom/HeatHaze` on the meshes `hazeMesh1` and `hazeMesh2`: shifts the picture
// behind the mesh by a noise that moves down.

const SLOTS = 8;

struct HeatHaze {
    // The middle and the half size of every haze in the picture.
    areas: array<vec4<f32>, SLOTS>,
    // The strength, and the upper edge of the even part.
    looks: array<vec4<f32>, SLOTS>,
    // The first and the last corners of what lies over the world.
    still: array<vec4<f32>, SLOTS>,
    scroll: vec4<f32>,
};

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;
@group(0) @binding(2) var noise: texture_2d<f32>;
@group(0) @binding(3) var noise_sampler: sampler;
@group(0) @binding(4) var<uniform> haze: HeatHaze;

// The inner corners of the mesh, whose outer ones are at 1.
const EDGE = vec2<f32>(0.8, 0.6667);

fn is_still(at: vec2<f32>) -> bool {
    for (var i = 0; i < SLOTS; i++) {
        let rect = haze.still[i];
        if all(at >= rect.xy) && all(at < rect.zw) {
            return true;
        }
    }
    return false;
}

@fragment
fn fragment(
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
) -> @location(0) vec4<f32> {
    var shift = vec2<f32>(0.0);
    for (var i = 0; i < SLOTS; i++) {
        let area = haze.areas[i];
        let look = haze.looks[i];
        // From -1 to 1, with y up.
        let at = (uv - area.xy) / max(area.zw, vec2<f32>(0.0001)) * vec2<f32>(1.0, -1.0);
        // The alpha of the corners is 1 inside and 0 outside.
        let sides = (1.0 - abs(at.x)) / (1.0 - EDGE.x);
        let bottom = (1.0 + at.y) / (1.0 - EDGE.y);
        let top = (1.0 - at.y) / (1.0 - look.y);
        let alpha = clamp(min(sides, min(bottom, top)), 0.0, 1.0);
        // The even part has the same piece of the noise in both meshes.
        let low = (at.y + EDGE.y) / (look.y + EDGE.y) * 2.0 * EDGE.y - EDGE.y;
        let high = 1.0 - top * (1.0 - EDGE.y);
        let height = select(select(low, high, at.y > look.y), at.y, at.y < -EDGE.y);
        let mesh_uv = vec2<f32>(at.x, height) * 0.5 + 0.5;
        let noise_uv = mesh_uv * 2.0 + haze.scroll.xy;
        let bump = textureSampleLevel(noise, noise_sampler, noise_uv * vec2<f32>(1.0, -1.0), 0.0);
        shift += (bump.rg * 2.0 - 1.0) * vec2<f32>(1.0, -1.0) * alpha * look.x;
    }
    if is_still(uv) || is_still(uv + shift) {
        shift = vec2<f32>(0.0);
    }
    return textureSampleLevel(screen, screen_sampler, uv + shift, 0.0);
}
