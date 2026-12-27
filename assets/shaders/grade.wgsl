// Passes of `src/grade.rs`. The light and the tables of the original work on
// sRGB-encoded colours.

struct Grade {
    light: vec3<f32>,
    blend: f32,
    // The numbers of the two tables.
    before: u32,
    after: u32,
    // 1 = only the layer whose cover is in the alpha of the picture.
    own: u32,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
// Tables of 32 x 32 x 32 colours below each other: red goes right within a
// square, green up, and blue from square to square.
@group(0) @binding(1) var tables: texture_2d<f32>;
@group(0) @binding(2) var tables_sampler: sampler;
@group(0) @binding(3) var<uniform> look: Grade;

const LAST: f32 = 31.0;

fn to_gamma(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

fn look_up(table: u32, c: vec3<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(tables));
    let square = floor(c.b * LAST);
    let at = vec2(c.r * LAST, f32(table) * 32.0 + (1.0 - c.g) * LAST) + 0.5;
    let near = (at + vec2(square * 32.0, 0.0)) / size;
    let far = (at + vec2(min(square + 1.0, LAST) * 32.0, 0.0)) / size;
    return mix(
        textureSampleLevel(tables, tables_sampler, near, 0.0).rgb,
        textureSampleLevel(tables, tables_sampler, far, 0.0).rgb,
        c.b * LAST - square,
    );
}

@fragment
fn forget_cover() -> @location(0) vec4<f32> {
    return vec4(0.0);
}

@fragment
fn grade(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let pixel = textureLoad(picture, vec2<i32>(position.xy), 0);
    let lit = saturate(to_gamma(pixel.rgb)) * look.light;
    let colour = mix(look_up(look.before, lit), look_up(look.after, lit), look.blend);
    let cover = select(1.0, pixel.a, look.own == 1u);
    return vec4(mix(pixel.rgb, to_linear(colour), cover), 1.0);
}
