// A figure or a model posed over a drawing: each corner carried by the one or two joints it
// follows, shaded as soft clay (or by its own picture) under one light and the sky, which stand
// where the viewer does, so the shading stays the same as the figure is turned. Drawn premultiplied
// on nothing, then laid over the canvas by `lay`.

struct View {
    // clip from the figure's space
    clip: mat4x4<f32>,
    // the camera's right, up and back in the figure's space (rows' xyz), and its place
    right: vec4<f32>,
    up: vec4<f32>,
    eye: vec4<f32>,
    // toward the light, in the camera's space; w the chosen joint, or -1
    light: vec4<f32>,
    // the pictures' colours to the target's, in linear light: three rows, c0.w 1 to apply them
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    // how much of it shows when it is laid over the canvas; y how much of the figure's space a
    // pixel spans for each unit of depth
    lay: vec4<f32>,
    joints: array<mat4x4<f32>, 64>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> base: vec4<f32>;
@group(1) @binding(1) var picture: texture_2d<f32>;
@group(1) @binding(2) var picture_smp: sampler;

struct Corner {
    @builtin(position) clip: vec4<f32>,
    @location(0) place: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) chosen: f32,
    // how much of the picture's side a pixel spans, the surface seen straight on
    @location(4) span: f32,
}

@vertex
fn corner(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joints: vec2<f32>,
    @location(4) weight: f32,
    @location(5) detail: f32,
) -> Corner {
    let a = view.joints[min(u32(joints.x + 0.5), 63u)];
    let b = view.joints[min(u32(joints.y + 0.5), 63u)];
    let place = mix((a * vec4<f32>(position, 1.0)).xyz, (b * vec4<f32>(position, 1.0)).xyz, weight);
    let turned = mix((a * vec4<f32>(normal, 0.0)).xyz, (b * vec4<f32>(normal, 0.0)).xyz, weight);
    var out: Corner;
    out.clip = view.clip * vec4<f32>(place, 1.0);
    out.place = place;
    out.normal = turned;
    // (files keep v up)
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    out.span = detail * view.lay.y * out.clip.w;
    let chosen = view.light.w;
    out.chosen = select(0.0, 1.0 - weight, abs(joints.x - chosen) < 0.5) + select(0.0, weight, abs(joints.y - chosen) < 0.5);
    return out;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return select(1.055 * pow(k, vec3<f32>(1.0 / 2.4)) - 0.055, k * 12.92, k <= vec3<f32>(0.0031308));
}

@fragment
fn shade(in: Corner) -> @location(0) vec4<f32> {
    let away = normalize(view.eye.xyz - in.place);
    var n = normalize(in.normal);
    // either side of a model's sheets is lit as its own front
    if (dot(n, away) < 0.0) {
        n = -n;
    }
    let facing = max(dot(n, away), 0.0);
    // the picture's level by how far apart the pixels fall on it, further as the surface turns away
    // (worked out here: some GPUs get derivatives wrong and draw nothing)
    let texels = vec2<f32>(textureDimensions(picture));
    let apart = in.span * sqrt(texels.x * texels.y) / max(facing, 0.2);
    let texel = textureSampleLevel(picture, picture_smp, in.uv, log2(max(apart, 1.0)));
    let back = cross(view.right.xyz, view.up.xyz);
    let seen = vec3<f32>(dot(n, view.right.xyz), dot(n, view.up.xyz), dot(n, back));
    // a picture is laid over the colour under it (it is premultiplied, in sRGB)
    var clay = to_linear(texel.rgb + base.rgb * (1.0 - texel.a));
    if (view.c0.w > 0.5) {
        clay = max(vec3<f32>(dot(view.c0.xyz, clay), dot(view.c1.xyz, clay), dot(view.c2.xyz, clay)), vec3<f32>(0.0));
    }
    let light = normalize(view.light.xyz);
    // the light reaches a little round the edge, as it does through skin
    let lit = max((dot(seen, light) + 0.18) / 1.18, 0.0);
    let sky = 0.5 + 0.5 * seen.y;
    let ambient = mix(vec3<f32>(0.105, 0.100, 0.098), vec3<f32>(0.235, 0.245, 0.265), sky);
    // the hollows between forms read by turning darker as the surface turns away
    let edge = mix(0.62, 1.0, smoothstep(0.0, 0.55, facing));
    let half_way = normalize(light + vec3<f32>(0.0, 0.0, 1.0));
    let shine = pow(max(dot(seen, half_way), 0.0), 28.0) * 0.045 * base.a;
    var color = clay * (lit * vec3<f32>(0.86, 0.845, 0.82) + ambient) * edge + shine;
    // the chosen part, washed blue
    color = mix(color, vec3<f32>(0.02, 0.30, 0.95) * (0.30 + 0.75 * lit), clamp(in.chosen, 0.0, 1.0) * 0.55);
    return vec4<f32>(to_srgb(color), 1.0);
}

@group(0) @binding(1) var drawn: texture_2d<f32>;

@vertex
fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // one triangle over the window
    return vec4<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn lay(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(drawn, vec2<i32>(at.xy), 0) * view.lay.x;
}

// One more drawing of it, joined into the others' mean by the blend.
@fragment
fn join(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(drawn, vec2<i32>(at.xy), 0);
}

struct Small {
    @builtin(position) clip: vec4<f32>,
    // where in the drawn picture, 0 to 1
    @location(0) at: vec2<f32>,
}

@vertex
fn whole_small(@builtin(vertex_index) i: u32) -> Small {
    let p = vec2<f32>(f32(i & 1u) * 2.0, f32(i >> 1u) * 2.0);
    return Small(vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0), vec2<f32>(p.x, 1.0 - p.y));
}

// The same on a smaller target, to be blurred there: the mean of a few pixels spread over each of
// its own.
@fragment
fn lay_small(in: Small) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(drawn));
    let last = vec2<i32>(size) - 1;
    // (the glass's scene is at most 16 times smaller, and blurred across several of its pixels)
    let dx = 3.0;
    let dy = 3.0;
    let at = in.at * size;
    let a = textureLoad(drawn, clamp(vec2<i32>(at + vec2<f32>(-dx, -dy)), vec2<i32>(0), last), 0);
    let b = textureLoad(drawn, clamp(vec2<i32>(at + vec2<f32>(dx, -dy)), vec2<i32>(0), last), 0);
    let c = textureLoad(drawn, clamp(vec2<i32>(at + vec2<f32>(-dx, dy)), vec2<i32>(0), last), 0);
    let d = textureLoad(drawn, clamp(vec2<i32>(at + vec2<f32>(dx, dy)), vec2<i32>(0), last), 0);
    return (a + b + c + d) * 0.25 * view.lay.x;
}
