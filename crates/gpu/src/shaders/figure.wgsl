// A figure or a model posed over a drawing: each corner carried by the one or two joints it
// follows (up to four, in a realistic body), shaded as soft clay (or by its own picture) under the
// sky and a few lights, each of which may throw its shadow. Drawn premultiplied on nothing, then
// laid over the canvas by `lay`.

struct Light {
    // where it is, in the figure's space; w what it is: 0 the sun, 1 a lamp, 2 a spotlight
    at: vec4<f32>,
    // toward the sun, or the way a spotlight points; w what its shadow's depth is made of a clip
    // depth by
    way: vec4<f32>,
    // linear, by how strong it is; w the cosine of its cone's edge
    color: vec4<f32>,
    // the cosine of where its cone begins to fade; how far off it is as strong as told, squared;
    // how much of the figure's space a step of its shadow spans, w the same for each unit of depth
    more: vec4<f32>,
    // where a point falls in its shadow: x and y in clip space, how deep it is there (0 to 1), and w
    shadow: mat4x4<f32>,
}

struct View {
    // clip from the figure's space
    clip: mat4x4<f32>,
    // the camera's right, up and back in the figure's space (rows' xyz), and its place
    right: vec4<f32>,
    up: vec4<f32>,
    eye: vec4<f32>,
    // w the chosen joint, or -1
    light: vec4<f32>,
    // sRGB's colours to the target's, in linear light: three rows, c0.w 1 to apply them
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    // how much of it shows when it is laid over the canvas; y how much of the figure's space a
    // pixel spans for each unit of depth
    lay: vec4<f32>,
    // how many lights there are, how strong the sky is, and the shadows' tiles: how many across
    // (0 for no shadows), and the side of each
    lamps: vec4<f32>,
    // x the part of the chosen joint's twist that goes by itself, or -1
    also: vec4<f32>,
    lights: array<Light, 6>,
    joints: array<mat4x4<f32>, 72>,
}

@group(0) @binding(0) var<uniform> view: View;
// how deep the first thing each light meets is, a tile for each, packed in bytes (a float or a depth
// picture can't be read everywhere)
@group(0) @binding(2) var shadows: texture_2d<f32>;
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

// Where a corner is in a pose, or (`w` 0) the way it faces.
fn carried(at: vec4<f32>, joints: vec2<f32>, weight: f32, more: vec2<f32>, shares: vec2<f32>) -> vec3<f32> {
    let a = view.joints[min(u32(joints.x + 0.5), 71u)];
    let b = view.joints[min(u32(joints.y + 0.5), 71u)];
    let first = mix((a * at).xyz, (b * at).xyz, weight);
    if (shares.x <= 0.0) {
        return first;
    }
    let c = view.joints[min(u32(more.x + 0.5), 71u)];
    let d = view.joints[min(u32(more.y + 0.5), 71u)];
    return first * (1.0 - shares.x - shares.y) + (c * at).xyz * shares.x + (d * at).xyz * shares.y;
}

@vertex
fn corner(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) joints: vec2<f32>,
    @location(4) weight: f32,
    @location(5) detail: f32,
    @location(6) more: vec2<f32>,
    @location(7) shares: vec2<f32>,
) -> Corner {
    let place = carried(vec4<f32>(position, 1.0), joints, weight, more, shares);
    var out: Corner;
    out.clip = view.clip * vec4<f32>(place, 1.0);
    out.place = place;
    out.normal = carried(vec4<f32>(normal, 0.0), joints, weight, more, shares);
    // (files keep v up)
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    out.span = detail * view.lay.y * out.clip.w;
    let first = 1.0 - shares.x - shares.y;
    let on = vec4<f32>(joints, more);
    let part = vec4<f32>(first * (1.0 - weight), first * weight, shares);
    let is = step(abs(on - view.light.w), vec4<f32>(0.5)) + step(abs(on - view.also.x), vec4<f32>(0.5));
    out.chosen = dot(part, is);
    return out;
}

struct Shaded {
    @builtin(position) clip: vec4<f32>,
    @location(0) deep: f32,
}

// Which light's shadow is drawn.
@group(1) @binding(0) var<uniform> which: vec4<f32>;

@vertex
fn shaded_corner(
    @location(0) position: vec3<f32>,
    @location(3) joints: vec2<f32>,
    @location(4) weight: f32,
    @location(6) more: vec2<f32>,
    @location(7) shares: vec2<f32>,
) -> Shaded {
    let light = view.lights[min(u32(which.x + 0.5), 5u)];
    let place = carried(vec4<f32>(position, 1.0), joints, weight, more, shares);
    let on = light.shadow * vec4<f32>(place, 1.0);
    return Shaded(vec4<f32>(on.xy, on.z * light.way.w, on.w), on.z);
}

@fragment
fn shaded(in: Shaded) -> @location(0) vec4<f32> {
    let d = clamp(in.deep, 0.0, 1.0) * 255.0;
    let a = floor(d);
    let b = floor((d - a) * 255.0);
    let c = (d - a) * 255.0 - b;
    return vec4<f32>(a / 255.0, b / 255.0, c, 1.0);
}

fn deep_at(p: vec2<i32>) -> f32 {
    let t = textureLoad(shadows, p, 0);
    return t.r + t.g / 255.0 + t.b / 65025.0;
}

// How much of light `i` reaches a point facing `n`, 0 in its shadow.
fn reached(i: u32, light: Light, place: vec3<f32>, n: vec3<f32>, slope: f32) -> f32 {
    let across = view.lamps.z;
    if (across < 0.5) {
        return 1.0;
    }
    // looked up a little off the surface, further where the light grazes it
    let first = light.shadow * vec4<f32>(place, 1.0);
    let off = (light.more.z + light.more.w * first.w) * (1.2 + 2.2 * (1.0 - slope));
    let on = light.shadow * vec4<f32>(place + n * off, 1.0);
    if (on.w <= 0.0) {
        return 1.0;
    }
    let p = on.xy / on.w;
    if (max(abs(p.x), abs(p.y)) >= 1.0 || on.z >= 1.0 || on.z <= 0.0) {
        return 1.0;
    }
    let side = view.lamps.w;
    let at = vec2<f32>(0.5 + 0.5 * p.x, 0.5 - 0.5 * p.y) * side - 0.5;
    let whole = floor(at);
    let part = at - whole;
    let column = f32(i % u32(across + 0.5));
    let row = f32(i / u32(across + 0.5));
    let corner = vec2<i32>(vec2<f32>(column, row) * side);
    let last = i32(side) - 1;
    let deep = on.z - 0.0008;
    // nine steps round it, each side's by how much of it the point's own square covers
    var lit = 0.0;
    for (var y = -1; y <= 2; y++) {
        let wy = select(select(1.0, part.y, y == 2), 1.0 - part.y, y == -1);
        for (var x = -1; x <= 2; x++) {
            let wx = select(select(1.0, part.x, x == 2), 1.0 - part.x, x == -1);
            let q = clamp(vec2<i32>(whole) + vec2<i32>(x, y), vec2<i32>(0), vec2<i32>(last));
            lit += wx * wy * step(deep, deep_at(corner + q));
        }
    }
    return lit / 9.0;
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
    let clay = to_linear(texel.rgb + base.rgb * (1.0 - texel.a));
    let sky = 0.5 + 0.5 * seen.y;
    let ambient = mix(vec3<f32>(0.105, 0.100, 0.098), vec3<f32>(0.235, 0.245, 0.265), sky) * view.lamps.y;
    // the light reaches a little round the edge, as it does through skin; less where shadows are,
    // which end there
    let round = select(0.18, 0.04, view.lamps.z > 0.5);
    var got = vec3<f32>(0.0);
    var shine = vec3<f32>(0.0);
    let count = min(u32(view.lamps.x + 0.5), 6u);
    for (var i = 0u; i < count; i++) {
        let light = view.lights[i];
        var toward = light.way.xyz;
        var strong = 1.0;
        if (light.at.w > 0.5) {
            let off = light.at.xyz - in.place;
            let far = max(dot(off, off), 1e-8);
            toward = off / sqrt(far);
            // weaker further off, but not without end close by
            strong = 1.35 * light.more.y / (far + 0.35 * light.more.y);
            if (light.at.w > 1.5) {
                strong *= smoothstep(light.color.w, light.more.x, -dot(toward, light.way.xyz));
            }
        }
        let slope = dot(n, toward);
        let lit = max((slope + round) / (1.0 + round), 0.0) * strong;
        if (lit <= 0.0) {
            continue;
        }
        let reach = reached(i, light, in.place, n, clamp(slope, 0.0, 1.0));
        got += light.color.rgb * lit * reach;
        let half_way = normalize(toward + back);
        shine += light.color.rgb * strong * reach * pow(max(dot(n, half_way), 0.0), 28.0);
    }
    // the hollows between forms read by turning darker as the surface turns away
    let edge = mix(0.62, 1.0, smoothstep(0.0, 0.55, facing));
    var color = clay * (got + ambient) * edge + shine * 0.052 * base.a;
    // the chosen part, washed blue
    let bright = clamp(dot(got, vec3<f32>(0.39)), 0.0, 1.0);
    color = mix(color, vec3<f32>(0.02, 0.30, 0.95) * (0.30 + 0.75 * bright), clamp(in.chosen, 0.0, 1.0) * 0.55);
    // to the target's colours, once lit: the lights' own are sRGB's as well
    if (view.c0.w > 0.5) {
        color = max(vec3<f32>(dot(view.c0.xyz, color), dot(view.c1.xyz, color), dot(view.c2.xyz, color)), vec3<f32>(0.0));
    }
    // (more light than there is white keeps its colour)
    color /= max(1.0, max(color.r, max(color.g, color.b)));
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
