// The lens glass: what is behind the open notch, bent by a soft round bevel at its edges,
// blurred, saturated and lit along its rim. Ported line for line from the Windows lens
// (src/backdrop/lens/lens.hlsl), so the two look the same.
@group(0) @binding(0) var behind: texture_2d<f32>;
@group(0) @binding(1) var linear_clamp: sampler;

struct Params {
    source_size: vec2<f32>,  // the screen read, px
    origin: vec2<f32>,       // the window's top-left inside it, px
    outline: vec4<f32>,      // x, y, width, height in window px
    radius: f32,
    scale: f32,
    bevel: f32,              // how far in the bevel curves, logical px
    strength: f32,           // how far the very edge bends, logical px
    blur: f32,               // the blur's standard deviation, px
    dispersion: f32,         // colour split, as a share of the bend
    saturation: f32,
    haze: f32,               // how far what is behind is paled toward white
    rim_light: f32,          // the lit rim facing the light
    rim_shade: f32,          // the darker inner rim on the far side
    glow: f32,               // light focused along an edge facing down
    profile: f32,            // the power of the bevel's depth: how the bend grows to the edge
    capsule: vec4<f32>,      // a second shape, the page capsule: x, y, width, height; none if 0 wide
    capsule_radius: f32,
    // Scalars, not a vec3, whose 16-byte alignment would move it off the Rust struct's layout.
    soften: f32,
    unused1: f32,
    unused2: f32,
}
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn rounded(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
    let half_size = rect.zw * 0.5;
    let q = abs(p - rect.xy - half_size) - half_size + radius;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// The shapes with their corners rounded at least `corner`: the notch, and the page capsule if
// there is one.
fn shaped(p: vec2<f32>, corner: f32) -> f32 {
    let notch = rounded(p, params.outline, max(params.radius, corner));
    if params.capsule.z <= 0.0 {
        return notch;
    }
    return min(notch, rounded(p, params.capsule, params.capsule_radius));
}

fn shape(p: vec2<f32>) -> f32 {
    return shaped(p, 0.0);
}

// The shape the bevel follows: corners rounded as wide as a share of the bevel, so the bend has
// no crease running in from them. Never rounder than the notch is wide or tall.
fn bevel_shape(p: vec2<f32>) -> f32 {
    let widest = min(params.outline.z, params.outline.w) * 0.5;
    return shaped(p, min(params.soften * params.bevel * params.scale, widest));
}

// A Gaussian of `blur`, as taps on a golden-angle spiral out to two deviations, each read from
// a mip level whose texels are about half a deviation: a grid of taps would line up with fine
// patterns behind and keep them.
const TAPS: i32 = 16;

fn blurred(px: vec2<f32>) -> vec3<f32> {
    let blur = params.blur;
    let lod = max(log2(blur * 0.5), 0.0);
    var sum = vec3<f32>(0.0);
    var total = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let r = 2.0 * blur * sqrt((f32(i) + 0.5) / f32(TAPS));
        let a = f32(i) * 2.39996323;
        let at = clamp(
            px + r * vec2<f32>(cos(a), sin(a)),
            vec2<f32>(0.5),
            params.source_size - vec2<f32>(0.5),
        );
        let weight = exp(-0.5 * (r * r) / (blur * blur));
        sum += textureSampleLevel(behind, linear_clamp, at / params.source_size, lod).rgb * weight;
        total += weight;
    }
    return sum / total;
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = frag.xy;
    let d = shape(p);
    let alpha = clamp(0.5 - d, 0.0, 1.0);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }

    let normal = normalize(vec2<f32>(
        bevel_shape(p + vec2<f32>(1.0, 0.0)) - bevel_shape(p - vec2<f32>(1.0, 0.0)),
        bevel_shape(p + vec2<f32>(0.0, 1.0)) - bevel_shape(p - vec2<f32>(0.0, 1.0)),
    ) + vec2<f32>(1e-5));

    // 1 at the edge, 0 where the bevel meets the flat face. A soft round bevel bends gently
    // from far in and most at the edge.
    let rim = 1.0 - clamp(-bevel_shape(p) / (params.bevel * params.scale), 0.0, 1.0);
    let bend = pow(max(rim, 1e-4), params.profile);
    let displacement = normal * bend * params.strength * params.scale;

    let q = p + params.origin;
    var color: vec3<f32>;
    color.r = blurred(q + displacement * (1.0 + params.dispersion)).r;
    color.g = blurred(q + displacement).g;
    color.b = blurred(q + displacement * (1.0 - params.dispersion)).b;

    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = mix(vec3<f32>(luma), color, params.saturation);
    color = mix(color, vec3<f32>(1.0), params.haze * (0.3 + 0.7 * clamp(luma, 0.0, 1.0)));

    // Light from above left: a soft bright rim, brighter where it faces the light, and a
    // darker inner rim on the far side for thickness. An edge facing down gathers what is
    // behind into a glow.
    let light = normalize(vec2<f32>(-0.55, -0.85));
    let facing = clamp(dot(normal, light) * 0.5 + 0.5, 0.0, 1.0);
    color += params.rim_light * pow(rim, 6.0) * (0.10 + 0.35 * facing * facing);
    color *= 1.0 - params.rim_shade * pow(rim, 3.0) * (1.0 - facing);
    color += params.glow * pow(rim, 2.5) * max(normal.y, 0.0) * (vec3<f32>(0.25) + color);

    return vec4<f32>(color * alpha, alpha);
}
