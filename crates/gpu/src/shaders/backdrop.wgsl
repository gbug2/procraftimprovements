// Frosted panels: what is behind a panel, drawn small, blurred, and put back in its place for a
// translucent panel to be drawn over.

struct BackdropUniform {
    // blur: (step x, step y in 0..1 of the source, sigma in texels, radius in texels)
    // frost: the region (left, top, right, bottom) in target pixels
    v0: vec4<f32>,
    // frost: (corner radius, target width, target height, target pixels per source texel)
    v1: vec4<f32>,
    // frost: (how much it shows, 0..1, as the panel fades in and out; 1 to spread the scene
    // over a texel, for a window over the panels' small scene; the target pixel at the source's
    // corner)
    v2: vec4<f32>,
    // frost: liquid glass (0 off, 1 dark, 2 light; target pixels to a point; 1 where the glass is
    // thin, a window's; 1 for rich glass, which takes the two below)
    v3: vec4<f32>,
    // frost: the light over rich glass (target pixels, how strong 0..1; unused)
    v4: vec4<f32>,
    // frost: a ripple running out through rich glass (from here, target pixels; how far it has
    // run, target pixels; how strong, 0..1)
    v5: vec4<f32>,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(1) @binding(0) var<uniform> u: BackdropUniform;

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// One direction of a Gaussian blur, from a source the size of the target. Two texels to a read, the
// sampler weighing them, so half the reads of one each; each weight from the one before it (the
// ratios of a Gaussian's steps shrink by the same factor each time), with no exponential to a read.
@fragment
fn fs_blur(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(source));
    let sigma = max(u.v0.z, 0.5);
    let radius = i32(u.v0.w);
    var ratio = exp(-0.5 / (sigma * sigma));
    let shrink = ratio * ratio;
    var w = 1.0;
    var sum = textureSampleLevel(source, smp, uv, 0.0);
    var total = 1.0;
    for (var i = 1; i <= radius; i += 2) {
        let near = w * ratio;
        ratio *= shrink;
        w = near * ratio;
        ratio *= shrink;
        let both = near + w;
        let step = u.v0.xy * (f32(i) + w / both);
        sum += (textureSampleLevel(source, smp, uv + step, 0.0) + textureSampleLevel(source, smp, uv - step, 0.0)) * both;
        total += 2.0 * both;
    }
    return sum / total;
}

@vertex
fn vs_frost(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    // a pixel beyond the region, for its smoothed edge
    let p = mix(u.v0.xy - 1.0, u.v0.zw + 1.0, corners[vi % 6u]);
    return vec4<f32>(p.x / u.v1.y * 2.0 - 1.0, 1.0 - p.y / u.v1.z * 2.0, 0.0, 1.0);
}

// The scene at `pos` (target pixels), as the glass has it.
fn behind(pos: vec2<f32>) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(source));
    let uv = (pos - u.v2.zw) / (u.v1.w * dims);
    // a window over the panels' small scene: spread over a texel each way (a tent), so its
    // texels, each many target pixels across, don't show as steps along an edge
    if (u.v2.y > 0.5) {
        var c = vec3<f32>(0.0);
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let w = f32((2 - abs(dx)) * (2 - abs(dy)));
                c += textureSampleLevel(source, smp, uv + vec2<f32>(f32(dx), f32(dy)) / dims, 0.0).rgb * w;
            }
        }
        return c / 16.0;
    }
    return textureSampleLevel(source, smp, uv, 0.0).rgb;
}

// How far from its edge liquid glass bends what is behind it, and how far in it reaches for that
// right at the edge (points).
const BEND_WIDE: f32 = 13.0;
const BEND_DEEP: f32 = 20.0;

// How far a ripple in rich glass is across (points), and how far it pushes what is behind it.
const RIPPLE_WIDE: f32 = 26.0;
const RIPPLE_PUSH: f32 = 15.0;

// What a ripple does at `pos`: which way it pushes what is behind (target pixels), and how much its
// crest catches the light.
fn ripple(pos: vec2<f32>, pt: f32) -> vec3<f32> {
    if (u.v5.w <= 0.0) {
        return vec3<f32>(0.0);
    }
    let out = pos - u.v5.xy;
    let away = length(out);
    let x = (away - u.v5.z) / (RIPPLE_WIDE * pt);
    let near = exp(-x * x * 1.6) * u.v5.w;
    return vec3<f32>(out / max(away, 1.0) * sin(x * 4.2) * near * RIPPLE_PUSH * pt, max(cos(x * 4.2), 0.0) * near);
}

// Rich liquid glass, as `liquid` below, whose lightness it keeps to so that writing reads as well: its
// rim bends more and parts the colours as a prism does, light falls on it from the pointer, and a
// press sends a ripple through it. Three texture reads.
fn rich(pos: vec2<f32>, d: f32, n: vec2<f32>, half: vec2<f32>) -> vec3<f32> {
    let pt = max(u.v3.y, 0.01);
    let light = u.v3.x > 1.5;
    let thin = u.v3.z > 0.5;
    let wide = max(min(BEND_WIDE * 1.35 * pt, min(half.x, half.y) * 0.8), 1.0);
    let t = clamp(1.0 + d / wide, 0.0, 1.0);
    let bend = 1.0 - sqrt(max(1.0 - t * t, 0.0));
    let wave = ripple(pos, pt);
    let by = n * bend * BEND_DEEP * 1.5 * wide / BEND_WIDE + wave.xy;
    let c = vec3<f32>(behind(pos - by * 0.8).r, behind(pos - by).g, behind(pos - by * 1.2).b);
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let floor_and_span = select(
        select(vec2<f32>(0.09, 0.28), vec2<f32>(0.11, 0.40), thin),
        select(vec2<f32>(0.78, 0.20), vec2<f32>(0.70, 0.28), thin),
        light,
    );
    var held = vec3<f32>(floor_and_span.x + floor_and_span.y * l) + (c - l) * (floor_and_span.y * 2.8);
    held = mix(held, c, 0.7 * t * t);
    // the room's light from the upper left, as ever, and the pointer's from where it is
    let facing = dot(n, vec2<f32>(-0.6, -0.8));
    let lit = pow(abs(facing), 3.0) * select(0.65, 1.0, facing > 0.0);
    let to = u.v4.xy - pos;
    let far = length(to) / pt;
    let close = exp(-far * far / 24000.0) * u.v4.z;
    let caught = close * (0.45 + 0.55 * abs(dot(n, to / max(length(to), 1.0))));
    let line = clamp(1.0 + d / (1.5 * pt), 0.0, 1.0);
    let glow = exp(-far * far / 3200.0) * u.v4.z * select(0.10, 0.30, light);
    // its rim shimmers as a soap film does, more so where the pointer lights it
    let turn = atan2(n.y, n.x) + (pos.x + pos.y) / (240.0 * pt);
    let film = 0.5 + 0.5 * cos(vec3<f32>(turn, turn + 2.1, turn + 4.2) * 2.0);
    let shine = line * (0.18 + 0.72 * lit + 0.8 * caught) + t * t * t * (0.16 * lit + 0.30 * caught) + glow
        + wave.z * 0.22;
    let colour = mix(vec3<f32>(1.0), film, 0.32 * line + 0.28 * t * t);
    return clamp(mix(held, colour, clamp(shine, 0.0, 1.0)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Liquid glass at `pos`, `d` target pixels from its edge (negative inside), `n` pointing out of it:
// near the edge it bends what is behind it as a lens's rounded rim does, and catches the light there;
// away from it, it holds what is behind to a narrow band of lightness, its colours kept, so that
// what is written on it reads over any painting. One texture read, as the plain frost's.
fn liquid(pos: vec2<f32>, d: f32, n: vec2<f32>, half: vec2<f32>) -> vec3<f32> {
    let pt = max(u.v3.y, 0.01);
    let light = u.v3.x > 1.5;
    let thin = u.v3.z > 0.5;
    let wide = max(min(BEND_WIDE * pt, min(half.x, half.y) * 0.75), 1.0);
    let t = clamp(1.0 + d / wide, 0.0, 1.0);
    // a quarter circle's slope: none where the rim begins, steepest at the edge
    let bend = 1.0 - sqrt(max(1.0 - t * t, 0.0));
    let c = behind(pos - n * bend * BEND_DEEP * pt * (wide / (BEND_WIDE * pt)));
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let floor_and_span = select(
        select(vec2<f32>(0.09, 0.26), vec2<f32>(0.11, 0.38), thin),
        select(vec2<f32>(0.78, 0.20), vec2<f32>(0.70, 0.28), thin),
        light,
    );
    var held = vec3<f32>(floor_and_span.x + floor_and_span.y * l) + (c - l) * (floor_and_span.y * 2.4);
    // the rim is clearer: nothing is written there
    held = mix(held, c, 0.6 * t * t);
    // lit from the upper left, and through the glass at the lower right; a line at the edge and a
    // soft glow in from it
    let facing = dot(n, vec2<f32>(-0.6, -0.8));
    let lit = pow(abs(facing), 3.0) * select(0.65, 1.0, facing > 0.0);
    let line = clamp(1.0 + d / (1.4 * pt), 0.0, 1.0);
    let shine = line * (0.18 + 0.72 * lit) + t * t * t * 0.16 * lit;
    return clamp(mix(held, vec3<f32>(1.0), clamp(shine, 0.0, 1.0)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// The blurred scene inside the rounded region, its edge smoothed over a pixel.
@fragment
fn fs_frost(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let centre = (u.v0.xy + u.v0.zw) * 0.5;
    let half = max((u.v0.zw - u.v0.xy) * 0.5, vec2<f32>(0.0));
    let r = clamp(u.v1.x, 0.0, min(half.x, half.y));
    let away = pos.xy - centre;
    let q = abs(away) - (half - vec2<f32>(r));
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let cover = clamp(0.5 - d, 0.0, 1.0) * clamp(u.v2.x, 0.0, 1.0);
    if (u.v3.x < 0.5) {
        return vec4<f32>(behind(pos.xy) * cover, cover);
    }
    // which way is out: from the corner's middle, or straight to the nearer side
    var outward = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
    if (q.x > 0.0 && q.y > 0.0) {
        outward = normalize(q);
    }
    let side = select(vec2<f32>(-1.0), vec2<f32>(1.0), away >= vec2<f32>(0.0));
    if (u.v3.w > 0.5) {
        return vec4<f32>(rich(pos.xy, d, outward * side, half) * cover, cover);
    }
    return vec4<f32>(liquid(pos.xy, d, outward * side, half) * cover, cover);
}
