// A 3D model drawn textured and lit: each part's albedo (premultiplied, over the part's base
// colour where nothing is painted) shaded physically, by up to four lights about it and by an
// environment (its irradiance for diffuse light, a prefiltered radiance cube for reflections,
// with the split-sum table), in the camera's space. Behind it, optionally, the environment's
// irradiance as a backdrop.

struct View {
    // clip from world, and the camera's space from world
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    // each light's place in the camera's space, and its radiance
    lights: array<vec4<f32>, 4>,
    radiances: array<vec4<f32>, 4>,
    // the environment's irradiance as spherical harmonics (bands 0 to 2)
    sh: array<vec4<f32>, 9>,
    // exposure, the radiance cube's last level, and the target's size
    params: vec4<f32>,
    // the projection's x and y scales (for the backdrop's rays), and 1 to see the environment there
    // as it is
    projection: vec4<f32>,
    // the textures' colours to the target's, in linear light: three rows, c0.w 1 to apply them
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    // how many lights there are; 1 to show what isn't metal exactly as it was drawn; and on a card,
    // whose metal is foil, how many of the framing's units one of the model's is (else 0), and how many
    // a pixel is at its middle
    counts: vec4<f32>,
    // the environment's axes from the camera's: three rows
    turn0: vec4<f32>,
    turn1: vec4<f32>,
    turn2: vec4<f32>,
}

struct Part {
    base: vec4<f32>,
    // roughness and metallic, and whether there are a normal map and an occlusion map
    material: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var radiance: texture_cube<f32>;
// above 0: the radiance cube is in 8 bits a channel, its colours over a multiplier in alpha this
// many times white at most (see prefilter.wgsl)
override RGBM: f32 = 0.0;

// the light a texel of the radiance cube holds
fn radiance_in(texel: vec4<f32>) -> vec3<f32> {
    if (RGBM > 0.0) {
        return texel.rgb * texel.a * RGBM;
    }
    return texel.rgb;
}
@group(0) @binding(2) var radiance_smp: sampler;
@group(0) @binding(3) var brdf: texture_2d<f32>;
@group(0) @binding(4) var brdf_smp: sampler;
@group(1) @binding(0) var albedo: texture_2d<f32>;
@group(1) @binding(1) var albedo_smp: sampler;
@group(1) @binding(2) var<uniform> part: Part;
// roughness and metalness painted over the material's (premultiplied greys)
@group(1) @binding(3) var roughness_map: texture_2d<f32>;
@group(1) @binding(4) var metallic_map: texture_2d<f32>;
// the model's own normals (in the texture's tangent space) and ambient occlusion, if it has them
@group(1) @binding(5) var normal_map: texture_2d<f32>;
@group(1) @binding(6) var occlusion_map: texture_2d<f32>;

const PI: f32 = 3.14159265;

struct In {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) eye: vec3<f32>,
    // where it is on the model
    @location(3) place: vec3<f32>,
    // the same place in the texture, never past the triangle's edge where a pixel's middle is
    // (its samples being on it): what the textures are read at
    @location(4) @interpolate(perspective, centroid) inside: vec2<f32>,
}

@vertex
fn vs_main(v: In) -> Out {
    var o: Out;
    o.clip = view.view_proj * vec4<f32>(v.position, 1.0);
    o.normal = (view.view * vec4<f32>(v.normal, 0.0)).xyz;
    // texture rows run down, files' v up
    o.uv = vec2<f32>(v.uv.x, 1.0 - v.uv.y);
    o.eye = (view.view * vec4<f32>(v.position, 1.0)).xyz;
    o.place = v.position;
    o.inside = o.uv;
    return o;
}

// a direction in the camera's space as the environment's own
fn turned(d: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(view.turn0.xyz, d), dot(view.turn1.xyz, d), dot(view.turn2.xyz, d));
}

fn irradiance(n: vec3<f32>) -> vec3<f32> {
    // (written out: an array read by a loop's index is kept in memory by some tablets' GPUs)
    let e = view.sh[0].xyz * 0.282095
        + view.sh[1].xyz * (0.488603 * n.y)
        + view.sh[2].xyz * (0.488603 * n.z)
        + view.sh[3].xyz * (0.488603 * n.x)
        + view.sh[4].xyz * (1.092548 * n.x * n.y)
        + view.sh[5].xyz * (1.092548 * n.y * n.z)
        + view.sh[6].xyz * (0.315392 * (3.0 * n.z * n.z - 1.0))
        + view.sh[7].xyz * (1.092548 * n.x * n.z)
        + view.sh[8].xyz * (0.546274 * (n.x * n.x - n.y * n.y));
    return max(e, vec3<f32>(0.0));
}

// the light one source sends back toward the eye
fn direct(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, radiance_in: vec3<f32>, albedo_lin: vec3<f32>, f0: vec3<f32>, r: f32, metallic: f32) -> vec3<f32> {
    let h = normalize(v + l);
    let nl = max(dot(n, l), 0.0);
    let nh = max(dot(n, h), 0.0);
    let hv = max(dot(h, v), 0.0);
    let nv = clamp(dot(n, v), 1e-5, 1.0);
    let a = r * r;
    let a2 = a * a;
    let f = f0 + (1.0 - f0) * pow(1.0 - hv, 5.0);
    let d = a2 / max(PI * pow(nh * nh * (a2 - 1.0) + 1.0, 2.0), 1e-6);
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    let g = (nl / max(nl * (1.0 - k) + k, 1e-5)) * (nv / max(nv * (1.0 - k) + k, 1e-5));
    let spec = d * g * f / max(4.0 * nv * nl, 1e-6);
    let kd = (1.0 - f) * (1.0 - metallic);
    return radiance_in * nl * (kd * albedo_lin + spec);
}

// display values, into the target's colour space (another profile's primaries), clipped to it
fn into_target(rgb: vec3<f32>) -> vec4<f32> {
    if (view.c0.w > 0.5) {
        let lin = srgb_to_linear(rgb);
        let moved = vec3<f32>(dot(view.c0.xyz, lin), dot(view.c1.xyz, lin), dot(view.c2.xyz, lin));
        return vec4<f32>(linear_to_srgb(clamp(moved, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
    }
    return vec4<f32>(rgb, 1.0);
}

// linear light to display values
fn shown(color: vec3<f32>) -> vec3<f32> {
    return clamp(pow(max(color, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

// exposure, to display values, into the target's colours
fn finish(color: vec3<f32>) -> vec4<f32> {
    return into_target(shown(color * view.params.x));
}

// where metal's light starts to be held back
const KNEE: f32 = 0.55;

// Metal's light as bright as a screen can show it: past the knee it comes ever nearer to white's
// brightness without reaching it, all three colours held back alike so that gold stays gold (each
// cut off at white on its own, it would turn lemon yellow and flat), and pales only where it is
// brightest, on a card's foil sooner (`paling` less): the glint along it is near white.
fn held_back(color: vec3<f32>, paling: f32) -> vec3<f32> {
    let most = max(color.r, max(color.g, color.b));
    if (most <= KNEE) {
        return color;
    }
    let over = (most - KNEE) / (1.0 - KNEE);
    let kept = color * ((KNEE + (1.0 - KNEE) * over / (1.0 + over)) / most);
    let pale = over / (over + paling);
    return mix(kept, vec3<f32>(1.0), pale * pale);
}

// The surface's normal bent by the normal map's `t` (0..1 RGB): along the texture's u and v as
// they run across the surface here, from how position and texture coordinate change between
// neighbouring pixels.
fn bent(n: vec3<f32>, t: vec3<f32>, dp1: vec3<f32>, dp2: vec3<f32>, duv1: vec2<f32>, duv2: vec2<f32>) -> vec3<f32> {
    let p2 = cross(dp2, n);
    let p1 = cross(n, dp1);
    let tu = p2 * duv1.x + p1 * duv2.x;
    let tv = p2 * duv1.y + p1 * duv2.y;
    let scale = inverseSqrt(max(max(dot(tu, tu), dot(tv, tv)), 1e-20));
    let m = t * 2.0 - 1.0;
    return normalize(tu * scale * m.x + tv * scale * m.y + n * m.z);
}

// how steep painted metal's relief gets, for a texel to the next as different in roughness as can be
const RELIEF: f32 = 1.6;

// the roughness painted at `uv`, as high as it stands: what is dull is worn or raised, what is
// polished was pressed
fn height(uv: vec2<f32>) -> f32 {
    let t = textureSampleLevel(roughness_map, albedo_smp, uv, 0.0);
    return part.material.x * (1.0 - t.a) + t.g;
}

// how much of what is at `uv` is metal
fn metal_at(uv: vec2<f32>) -> f32 {
    let t = textureSampleLevel(metallic_map, albedo_smp, uv, 0.0);
    return part.material.y * (1.0 - t.a) + t.g;
}

// how the surface and the file's texture coordinates run here, across the target and up it
struct Runs {
    dp1: vec3<f32>,
    dp2: vec3<f32>,
    duv1: vec2<f32>,
    duv2: vec2<f32>,
}

// what is painted at a point: the colour, roughness and metalness as they are kept, and the
// roughness a stroke still being drawn lays over it (how much of it, and what here, a step
// across the texture and a step down it)
struct Painted {
    color: vec4<f32>,
    roughness: vec4<f32>,
    metallic: vec4<f32>,
    over: f32,
    laid: vec3<f32>,
}

// how far apart metal's relief is read: as the screen's pixels are where the texture is seen
// smaller, so that it neither shimmers nor gets steeper from afar
fn relief_step(d: Runs) -> f32 {
    let texel = 1.0 / f32(textureDimensions(roughness_map).x);
    return max(texel, 0.75 * max(length(d.duv1), length(d.duv2)));
}

// Metal's normal bent by how its painted roughness runs: scratches, pits and hammer marks catch the
// light as cuts in it.
fn worked(n: vec3<f32>, uv: vec2<f32>, metallic: f32, painted: Painted, d: Runs) -> vec3<f32> {
    let texel = 1.0 / f32(textureDimensions(roughness_map).x);
    let apart = relief_step(d);
    let across = uv + vec2<f32>(apart, 0.0);
    let down = uv + vec2<f32>(0.0, apart);
    let kept = vec3<f32>(height(uv), height(across), height(down));
    let h = kept * (1.0 - painted.over) + painted.laid * painted.over;
    // (where the metal ends its roughness meets another's: no step, or every stroke would have a
    // hard embossed rim)
    let beside = mix(min(metal_at(across), metal_at(down)), metallic, painted.over);
    let whole = smoothstep(0.7, 1.0, min(metallic, beside));
    let steep = clamp((h.yz - h.x) * (texel / apart) * RELIEF * whole, vec2<f32>(-0.8), vec2<f32>(0.8));
    // (the file's v runs up the texture)
    let t = normalize(vec3<f32>(-steep.x, steep.y, 1.0));
    return bent(n, t * 0.5 + 0.5, d.dp1, d.dp2, d.duv1, d.duv2);
}

// ---- foil on a card. Metal laid flat would mirror one spot of the light all over, a plain
// block of colour that is lit or isn't: what makes foil look like foil is that it never lies quite
// flat, and that glitter is flakes each lying its own way. ---------------------------------------

// how far foil leans from the card at `p` (across the card and up it): long soft waves running into
// one another
fn crinkle(p: vec2<f32>) -> vec2<f32> {
    let q = p + 0.22 * vec2<f32>(sin(2.3 * p.y + 1.7 * p.x), sin(2.9 * p.x - 1.3 * p.y + 1.0));
    let a = cos(dot(q, vec2<f32>(3.1, 2.2)));
    let b = cos(dot(q, vec2<f32>(-2.4, 5.3)) + 1.9);
    let c = cos(dot(q, vec2<f32>(8.7, -3.9)) + 0.6);
    let e = cos(dot(q, vec2<f32>(6.1, 11.3)) + 4.1);
    return 0.075 * a * vec2<f32>(0.82, 0.57) + 0.06 * b * vec2<f32>(-0.41, 0.91)
        + 0.035 * c * vec2<f32>(0.91, -0.41) + 0.02 * e * vec2<f32>(0.48, 0.88);
}

// four numbers (0..1) to a cell, no pattern in them
fn scattered(cell: vec2<f32>) -> vec4<f32> {
    var p = fract(cell.xyxy * vec4<f32>(0.1031, 0.1030, 0.0973, 0.1099));
    p += dot(p, p.wzxy + 33.33);
    return fract((p.xxyz + p.yzzw) * p.zywx);
}

// a flake of glitter's side (the card's longer one is 4), and how far flakes lean
const FLAKE: f32 = 0.013;
const FLAKES_LEAN: f32 = 0.42;

// how far the flake at `p` leans, a pixel `across` of the card wide: seen from afar flakes are taken
// larger, two pixels at least, or they would shimmer
fn flake(p: vec2<f32>, across: f32) -> vec2<f32> {
    let side = FLAKE * exp2(max(ceil(log2(2.0 * across / FLAKE)), 0.0));
    // every other row half a flake along, their edges not straight
    let q = p / side + 0.3 * sin(p.yx * (1.9 / side));
    let row = floor(q.y);
    let h = scattered(vec2<f32>(floor(q.x + 0.5 * fract(row * 0.5) * 2.0), row));
    let way = 6.2831853 * h.x;
    return FLAKES_LEAN * sqrt(h.y) * h.z * vec2<f32>(cos(way), sin(way));
}

// the surface lit, with what is painted there
fn shaded(i: Out, painted: Painted, bump: vec3<f32>, occlusion: f32, d: Runs) -> vec4<f32> {
    let color = painted.color.rgb + part.base.rgb * (1.0 - painted.color.a);
    let albedo_lin = pow(max(color, vec3<f32>(0.0)), vec3<f32>(2.2));
    // a painted channel's grey over the material's value, as far as it covers
    let grey = vec3<f32>(0.2126, 0.7152, 0.0722);
    let roughness = part.material.x * (1.0 - painted.roughness.a) + dot(painted.roughness.rgb, grey);
    let metal = part.material.y * (1.0 - painted.metallic.a) + dot(painted.metallic.rgb, grey);
    // (shown as drawn, only the share that is metal takes light, as metal)
    let as_drawn = view.counts.y > 0.5;
    if (as_drawn && metal < 0.002) {
        return into_target(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)));
    }
    let metallic = select(metal, 1.0, as_drawn);
    let v = normalize(-i.eye);
    // a normal turned away from the eye (the far side of an open surface, or a smooth one's
    // outline) mirrored across the view plane: facing the eye, its slant kept
    var n = normalize(i.normal);
    if (part.material.z > 0.5) {
        n = bent(n, bump, d.dp1, d.dp2, d.duv1, d.duv2);
    }
    if (metal > 0.02) {
        n = worked(n, i.uv, metal, painted, d);
    }
    var r = max(roughness, 0.045);
    if (view.counts.z > 0.0 && metal > 0.02) {
        // rough metal on a card is glitter: small mirrors, not a dull sheet
        let glitter = smoothstep(0.5, 0.75, roughness) * metal;
        // (a card stands in the world's x and y; its folded half runs into z as well)
        let p = (i.place.xy + vec2<f32>(0.6, 0.0) * i.place.z) * view.counts.z;
        var lean = crinkle(p) * metal;
        if (glitter > 0.0) {
            lean += glitter * flake(p, view.counts.w);
        }
        let along = view.view[0].xyz + 0.6 * view.view[2].xyz;
        let right = along - n * dot(n, along);
        let x = right * inverseSqrt(max(dot(right, right), 1e-6));
        n = normalize(n + lean.x * x + lean.y * cross(n, x));
        r = mix(r, 0.22, glitter);
    }
    let away = dot(n, v);
    if (away < 0.0) {
        n = normalize(n - 2.0 * away * v);
    }
    let f0 = mix(vec3<f32>(0.04), albedo_lin, metallic);
    var lo = vec3<f32>(0.0);
    let count = i32(view.counts.x);
    for (var k = 0; k < 4; k++) {
        if (k < count) {
            lo += direct(n, v, normalize(view.lights[k].xyz - i.eye), view.radiances[k].xyz, albedo_lin, f0, r, metallic);
        }
    }
    // the environment: diffuse light from its irradiance, reflections from the prefiltered cube
    let nv = clamp(dot(n, v), 1e-5, 1.0);
    let reflected = radiance_in(textureSampleLevel(radiance, radiance_smp, turned(reflect(-v, n)), r * view.params.y));
    let split = textureSampleLevel(brdf, brdf_smp, vec2<f32>(nv, r), 0.0).rg;
    let fr = f0 + (max(vec3<f32>(1.0 - r), f0) - f0) * pow(1.0 - nv, 5.0);
    let ambient = (1.0 - fr) * (1.0 - metallic) * albedo_lin * irradiance(turned(n)) + reflected * (fr * split.x + split.y);
    // the environment's light kept out of creases
    let reach = select(1.0, occlusion, part.material.w > 0.5);
    let light = (lo + ambient * reach) * view.params.x;
    let lit = shown(mix(light, held_back(light, select(32.0, 8.0, view.counts.z > 0.0)), metallic));
    if (as_drawn) {
        return into_target(mix(clamp(color, vec3<f32>(0.0), vec3<f32>(1.0)), lit, clamp(metal, 0.0, 1.0)));
    }
    return into_target(lit);
}

@fragment
fn fs_main(i: Out) -> @location(0) vec4<f32> {
    // (taken before any branch; the target's rows run down)
    let file_uv = vec2<f32>(i.uv.x, 1.0 - i.uv.y);
    let d = Runs(dpdx(i.eye), -dpdy(i.eye), dpdx(file_uv), -dpdy(file_uv));
    let bump = textureSample(normal_map, albedo_smp, i.inside).rgb;
    let occlusion = textureSample(occlusion_map, albedo_smp, i.inside).r;
    let painted = Painted(
        textureSample(albedo, albedo_smp, i.inside),
        textureSample(roughness_map, albedo_smp, i.inside),
        textureSample(metallic_map, albedo_smp, i.inside),
        0.0,
        vec3<f32>(0.0),
    );
    return shaded(i, painted, bump, occlusion, d);
}

// ---- a stroke while it is drawn: on the screen's own canvas, and laid over the model's textures
// only here, as it will look once it is carried into them. Writing it into textures many times the
// screen's size each frame is more than a tablet's GPU keeps up with. ---------------------------

struct Live {
    // the screen's size, and what the stroke does: 0 paints, 1 erases, 2 changes what was there;
    // 1 when it keeps the layer's alpha
    screen: vec4<f32>,
    // its layer's opacity, the stroke's, 1 to take the roughness's and metalness's coverage from
    // the stroke as its stamps built it (its paper grain is in the colour alone), and 1 when what
    // is below the layer is a picture
    look: vec4<f32>,
    // what is below the layer where that is one colour (premultiplied)
    ground: vec4<f32>,
    // the space brushes' sources are read in, from the camera's
    space: mat4x4<f32>,
    // the roughness and the metalness it lays down: the amount, its source's tile (0 for none),
    // the source's level, and 1 where it lays any
    roughness: vec4<f32>,
    metallic: vec4<f32>,
}

@group(2) @binding(0) var<uniform> live: Live;
// the stroke on the screen as it is laid (its edges, grain and opacity taken in; for a stroke
// changing what was there, the layer as seen with it), and as its stamps built it
@group(2) @binding(1) var live_now: texture_2d<f32>;
@group(2) @binding(2) var live_built: texture_2d<f32>;
// the layer as it was seen on the screen, for a stroke changing it; else the layer's own texture,
// for one that keeps its alpha
@group(2) @binding(3) var live_layer: texture_2d<f32>;
// what is below the layer and above it, and what the stroke may reach (the selection), all in the
// texture's space
@group(2) @binding(4) var live_below: texture_2d<f32>;
@group(2) @binding(5) var live_above: texture_2d<f32>;
@group(2) @binding(6) var live_within: texture_2d<f32>;
@group(2) @binding(7) var live_roughness: texture_2d<f32>;
@group(2) @binding(8) var live_metallic: texture_2d<f32>;
@group(2) @binding(9) var live_smp: sampler;

// (as project.wgsl reads a source along the model's three axes)
struct Axes {
    x: vec2<f32>,
    y: vec2<f32>,
    z: vec2<f32>,
    weights: vec3<f32>,
}

fn axes(p: vec3<f32>, n: vec3<f32>, tile: f32) -> Axes {
    let along = pow(abs(n), vec3<f32>(10.0));
    let q = p / tile;
    return Axes(
        vec2<f32>(select(q.z, -q.z, n.x >= 0.0), q.y),
        vec2<f32>(q.x, select(-q.z, q.z, n.y < 0.0)),
        vec2<f32>(select(-q.x, q.x, n.z > 0.0), q.y),
        saturate(along * inverseSqrt(max(dot(along, along), 1e-12))),
    );
}

fn roughness_laid(p: vec3<f32>, n: vec3<f32>) -> f32 {
    if (live.roughness.y <= 0.0) {
        return live.roughness.x;
    }
    let a = axes(p, n, live.roughness.y);
    let seen = vec3<f32>(
        textureSampleLevel(live_roughness, live_smp, a.x, live.roughness.z).r,
        textureSampleLevel(live_roughness, live_smp, a.y, live.roughness.z).r,
        textureSampleLevel(live_roughness, live_smp, a.z, live.roughness.z).r,
    );
    return clamp(live.roughness.x * dot(seen, a.weights), 0.0, 1.0);
}

fn metallic_laid(p: vec3<f32>, n: vec3<f32>) -> f32 {
    if (live.metallic.y <= 0.0) {
        return live.metallic.x;
    }
    let a = axes(p, n, live.metallic.y);
    let seen = vec3<f32>(
        textureSampleLevel(live_metallic, live_smp, a.x, live.metallic.z).r,
        textureSampleLevel(live_metallic, live_smp, a.y, live.metallic.z).r,
        textureSampleLevel(live_metallic, live_smp, a.z, live.metallic.z).r,
    );
    return clamp(live.metallic.x * dot(seen, a.weights), 0.0, 1.0);
}

// how the picture of the whole texture set changes at `uv`, seen at screen pixel `p`: what it
// keeps of itself, and what is added
struct Change {
    keeps: f32,
    adds: vec4<f32>,
    // how much of the stroke covers the roughness and metalness
    cover: f32,
    // 1 where it is added to the picture as finely as it is kept: what the layer was on the screen
    // was seen so
    fine: f32,
}

fn change(p: vec2<i32>, uv: vec2<f32>, facing: f32) -> Change {
    let opacity = live.look.x;
    let above = textureSampleLevel(live_above, albedo_smp, uv, 0.0);
    var below = live.ground;
    if (live.look.w > 0.5) {
        below = textureSampleLevel(live_below, albedo_smp, uv, 0.0);
    }
    let own = textureSampleLevel(live_layer, albedo_smp, uv, 0.0).a;
    var reached = textureSampleLevel(live_within, albedo_smp, uv, 0.0).r;
    let now = textureLoad(live_now, p, 0);
    let was = textureLoad(live_layer, min(p, vec2<i32>(textureDimensions(live_layer)) - 1), 0);
    var keeps = 1.0;
    var adds = vec4<f32>(0.0);
    var fine = 0.0;
    if (live.screen.z > 1.5) {
        // what was there changed: the layer's own difference, as fs_project_laid lays it
        let same = all(abs(now - was) < vec4<f32>(0.75 / 255.0));
        let solid = was.a > 0.996;
        let laid = select(now, vec4<f32>(now.rgb / max(now.a, 1e-6), 1.0), solid);
        let apart = (laid - was) * step(0.5, reached);
        let moved = apart * opacity - below * (apart.a * opacity);
        let left = same || (solid && now.a <= 0.0);
        adds = select(moved, vec4<f32>(0.0), left);
        fine = select(1.0, 0.0, left);
    } else {
        // turned away it takes less, as fs_project has it
        reached = reached * (1.0 - saturate(6.0 * (1.0 - facing) - 4.6));
        let s = now * reached;
        if (live.screen.z > 0.5) {
            adds = below * s.a;
        } else {
            let o = opacity * select(1.0, own, live.screen.w > 0.5);
            adds = s * o + below * (s.a * (1.0 - o));
        }
        keeps = 1.0 - s.a;
    }
    let built = textureLoad(live_built, p, 0).a * live.look.y * reached;
    let cover = select(now.a * reached, built, live.look.z > 0.5) * opacity;
    // (what the layers above cover stays theirs)
    let seen = 1.0 - above.a;
    return Change(keeps, adds * seen + above * (1.0 - keeps), cover * seen, fine);
}

@fragment
fn fs_live(i: Out) -> @location(0) vec4<f32> {
    let file_uv = vec2<f32>(i.uv.x, 1.0 - i.uv.y);
    let d = Runs(dpdx(i.eye), -dpdy(i.eye), dpdx(file_uv), -dpdy(file_uv));
    let bump = textureSample(normal_map, albedo_smp, i.inside).rgb;
    let occlusion = textureSample(occlusion_map, albedo_smp, i.inside).r;
    var painted = Painted(
        textureSample(albedo, albedo_smp, i.inside),
        textureSample(roughness_map, albedo_smp, i.inside),
        textureSample(metallic_map, albedo_smp, i.inside),
        0.0,
        vec3<f32>(0.0),
    );
    // the screen's own pixel, whatever the target's are
    let size = live.screen.xy;
    let p = vec2<i32>(clamp(i.clip.xy / view.params.zw * size, vec2<f32>(0.0), size - 1.0));
    let n = normalize(i.normal);
    let c = change(p, i.uv, abs(dot(n, normalize(i.eye))));
    painted.color = select(painted.color, textureSampleLevel(albedo, albedo_smp, i.uv, 0.0), c.fine > 0.5);
    painted.color = clamp(painted.color * c.keeps + c.adds, vec4<f32>(0.0), vec4<f32>(1.0));
    if (c.cover > 0.0 && live.screen.z < 1.5) {
        let paints = live.screen.z < 0.5;
        let at = (live.space * vec4<f32>(i.eye, 1.0)).xyz;
        let facing = (live.space * vec4<f32>(n, 0.0)).xyz;
        if (live.metallic.w > 0.5) {
            // (erased, the material's own shows)
            var m = 0.0;
            if (paints) {
                m = metallic_laid(at, facing);
            }
            painted.metallic = painted.metallic * (1.0 - c.cover) + vec4<f32>(m, m, m, select(0.0, 1.0, paints)) * c.cover;
        }
        if (live.roughness.w > 0.5) {
            var laid = vec3<f32>(part.material.x);
            if (paints) {
                laid = vec3<f32>(roughness_laid(at, facing));
                let metal = part.material.y * (1.0 - painted.metallic.a) + painted.metallic.g;
                let turn = d.duv1.x * d.duv2.y - d.duv1.y * d.duv2.x;
                if (live.roughness.y > 0.0 && metal > 0.02 && abs(turn) > 1e-20) {
                    // its relief: how far over the surface a step across the texture and one down
                    // it go
                    let apart = relief_step(d);
                    let across = (d.dp1 * d.duv2.y - d.dp2 * d.duv1.y) / turn * apart;
                    let down = (d.dp1 * d.duv2.x - d.dp2 * d.duv1.x) / turn * apart;
                    laid.y = roughness_laid(at + (live.space * vec4<f32>(across, 0.0)).xyz, facing);
                    laid.z = roughness_laid(at + (live.space * vec4<f32>(down, 0.0)).xyz, facing);
                }
            }
            let r = select(0.0, laid.x, paints);
            painted.roughness = painted.roughness * (1.0 - c.cover) + vec4<f32>(r, r, r, select(0.0, 1.0, paints)) * c.cover;
            painted.over = c.cover;
            painted.laid = laid;
        }
    }
    return shaded(i, painted, bump, occlusion, d);
}

// ---- the backdrop: the environment's irradiance seen past the model -------------------------

@vertex
fn vs_backdrop(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let x = f32(vi & 1u) * 4.0 - 1.0;
    let y = f32(vi >> 1u) * 4.0 - 1.0;
    return vec4<f32>(x, y, 1.0, 1.0);
}

@fragment
fn fs_backdrop(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(pos.x / view.params.z * 2.0 - 1.0, 1.0 - pos.y / view.params.w * 2.0);
    let ray = normalize(vec3<f32>(ndc.x / view.projection.x, ndc.y / view.projection.y, -1.0));
    if (view.projection.z > 0.5) {
        return finish(radiance_in(textureSampleLevel(radiance, radiance_smp, turned(ray), 0.0)));
    }
    return finish(irradiance(turned(ray)));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}
