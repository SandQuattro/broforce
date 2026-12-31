// `UnityStandardAssets.ImageEffects.ScreenSpaceAmbientObscurance` on
// `BuildPlayer-WorldMap3D` (`intensity = 0.15`, `radius = 0.10`,
// `blurIterations = 1`, `blurFilterDistance = 0.0`, `[ImageEffectOpaque]`).

struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct WorldMapSsao {
    proj_scale: vec2<f32>,
    intensity: f32,
    radius: f32,
}

@group(0) @binding(0) var screen: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> ssao: WorldMapSsao;

const NUM_SAMPLES: i32 = 11;
const NUM_SPIRAL_TURNS: f32 = 7.0;
const EPSILON: f32 = 0.0001;
const SKY_CUTOFF: f32 = 18.5;

fn load_depth(uv: vec2<f32>, dims: vec2<i32>) -> f32 {
    let clamped = clamp(uv, vec2<f32>(0.0), vec2<f32>(0.99999));
    let px = vec2<i32>(clamped * vec2<f32>(dims));
    return textureLoad(depth_tex, px, 0).r;
}

fn reconstruct_view_pos(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    return vec3<f32>(ndc * ssao.proj_scale * z, -z);
}

fn interleaved_gradient_noise(px: vec2<f32>) -> f32 {
    let magic = vec3<f32>(0.06711056, 0.00583715, 52.9829189);
    return fract(magic.z * fract(dot(px, magic.xy)));
}

fn compute_ao_at(uv: vec2<f32>, px: vec2<f32>, dims: vec2<i32>) -> f32 {
    let z = load_depth(uv, dims);
    if z <= 0.0 || z >= SKY_CUTOFF {
        return 1.0;
    }
    let texel = 1.0 / vec2<f32>(dims);
    let c = reconstruct_view_pos(uv, z);

    // Face normal from closest-depth horizontal & vertical neighbors to avoid
    // dark halos across silhouette edges.
    let zr = load_depth(uv + vec2<f32>(texel.x, 0.0), dims);
    let zl = load_depth(uv - vec2<f32>(texel.x, 0.0), dims);
    let zd = load_depth(uv + vec2<f32>(0.0, texel.y), dims);
    let zu = load_depth(uv - vec2<f32>(0.0, texel.y), dims);

    let dx = select(
        c - reconstruct_view_pos(uv - vec2<f32>(texel.x, 0.0), zl),
        reconstruct_view_pos(uv + vec2<f32>(texel.x, 0.0), zr) - c,
        abs(zr - z) < abs(zl - z),
    );
    let dy = select(
        c - reconstruct_view_pos(uv - vec2<f32>(0.0, texel.y), zu),
        reconstruct_view_pos(uv + vec2<f32>(0.0, texel.y), zd) - c,
        abs(zd - z) < abs(zu - z),
    );
    let n_c = normalize(cross(dy, dx));

    let r = ssao.radius;
    let r2 = r * r;
    let ss_radius_y = clamp(r / max(z * ssao.proj_scale.y, 0.001), texel.y * 1.5, 0.08);
    let aspect = ssao.proj_scale.x / max(ssao.proj_scale.y, 0.001);
    let ss_radius = vec2<f32>(ss_radius_y / aspect, ss_radius_y);

    let spin = interleaved_gradient_noise(px) * 6.2831853;
    let bias = 0.008 * z;
    var sum = 0.0;

    for (var i: i32 = 0; i < NUM_SAMPLES; i++) {
        let alpha = (f32(i) + 0.5) / f32(NUM_SAMPLES);
        let angle = alpha * NUM_SPIRAL_TURNS * 6.2831853 + spin;
        let offset = vec2<f32>(cos(angle), sin(angle)) * alpha * ss_radius;
        let s_uv = uv + offset;
        let s_z = load_depth(s_uv, dims);
        if s_z <= 0.0 || s_z >= SKY_CUTOFF {
            continue;
        }
        let q = reconstruct_view_pos(s_uv, s_z);
        let v = q - c;
        let vv = dot(v, v);
        let vn = dot(v, n_c) - bias;
        let f = max(r2 - vv, 0.0);
        sum += f * f * f * max(vn / (EPSILON + vv), 0.0);
    }

    // Alchemy / Scalable Ambient Obscurance normalization scaled by Unity's
    // serialized `intensity = 0.15`.
    let scale = 5.0 * ssao.intensity / (f32(NUM_SAMPLES) * r2 * r2 * r2);
    let occ = clamp(sum * scale, 0.0, ssao.intensity * 1.5);
    return clamp(1.0 - occ, 0.0, 1.0);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.position.xy);
    let color = textureLoad(screen, px, 0);
    let dims = vec2<i32>(textureDimensions(depth_tex));
    let z = load_depth(in.uv, dims);
    if z <= 0.0 || z >= SKY_CUTOFF {
        return color;
    }

    // Depth-aware 5-tap cross filter (single-pass equivalent of `blurIterations = 1`).
    let texel = 1.0 / vec2<f32>(dims);
    let center_ao = compute_ao_at(in.uv, in.position.xy, dims);
    var accum = center_ao * 2.0;
    var weight = 2.0;
    let offsets = array<vec2<f32>, 4>(
        vec2<f32>(1.0, 0.0),
        vec2<f32>(-1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    for (var i: i32 = 0; i < 4; i++) {
        let s_uv = in.uv + offsets[i] * texel;
        let s_z = load_depth(s_uv, dims);
        let w = exp(-abs(s_z - z) * 20.0);
        accum += compute_ao_at(s_uv, in.position.xy + offsets[i], dims) * w;
        weight += w;
    }
    let ao = accum / weight;
    return vec4<f32>(color.rgb * ao, color.a);
}
