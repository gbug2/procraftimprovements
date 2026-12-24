// The model as it was last drawn, laid over the whole of a target: over the window as it is, and
// small under the glass.

struct Laid {
    // how much of the picture the model fills (from its top left corner), and how far from each
    // of the target's pixels its small copy reads (of the picture's sides)
    reach: vec4<f32>,
    // the last place inside what it fills, so that none past it is read in
    last: vec4<f32>,
}

@group(0) @binding(0) var<uniform> laid: Laid;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> Out {
    let x = f32(vi & 1u) * 2.0;
    let y = f32(vi >> 1u) * 2.0;
    var o: Out;
    o.clip = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.at = vec2<f32>(x, y) * laid.reach.xy;
    return o;
}

fn read(at: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(picture, smp, min(at, laid.last.xy), 0.0).rgb;
}

@fragment
fn fs_laid(i: Out) -> @location(0) vec4<f32> {
    return vec4<f32>(read(i.at), 1.0);
}

@fragment
fn fs_small(i: Out) -> @location(0) vec4<f32> {
    let d = laid.reach.zw;
    let sum = read(i.at - d) + read(i.at + d) + read(i.at + vec2<f32>(d.x, -d.y)) + read(i.at + vec2<f32>(-d.x, d.y));
    return vec4<f32>(sum * 0.25, 1.0);
}
