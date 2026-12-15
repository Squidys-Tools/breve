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
    unused: vec2<f32>,
}
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn shape(p: vec2<f32>) -> f32 {
    let half_size = params.outline.zw * 0.5;
    let q = abs(p - params.outline.xy - half_size) - half_size + params.radius;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - params.radius;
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
        shape(p + vec2<f32>(1.0, 0.0)) - shape(p - vec2<f32>(1.0, 0.0)),
        shape(p + vec2<f32>(0.0, 1.0)) - shape(p - vec2<f32>(0.0, 1.0)),
    ) + vec2<f32>(1e-5));

    // 1 at the edge, 0 where the bevel meets the flat face. A soft round bevel bends gently
    // from far in and most at the edge.
    let rim = 1.0 - clamp(-d / (params.bevel * params.scale), 0.0, 1.0);
    let bend = rim * rim;
    let displacement = normal * bend * params.strength * params.scale;

    let q = p + params.origin;
    var color: vec3<f32>;
    color.r = blurred(q + displacement * (1.0 + params.dispersion)).r;
    color.g = blurred(q + displacement).g;
    color.b = blurred(q + displacement * (1.0 - params.dispersion)).b;

    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = mix(vec3<f32>(luma), color, 1.35);

    // Light from above left: a soft bright rim, brighter where it faces the light, and a
    // darker inner rim on the far side for thickness.
    let light = normalize(vec2<f32>(-0.55, -0.85));
    let facing = clamp(dot(normal, light) * 0.5 + 0.5, 0.0, 1.0);
    color += pow(rim, 6.0) * (0.10 + 0.35 * facing * facing);
    color *= 1.0 - 0.15 * pow(rim, 3.0) * (1.0 - facing);

    return vec4<f32>(color * alpha, alpha);
}
