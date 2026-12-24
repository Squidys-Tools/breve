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
    bevel: f32,              // how far in the bevel curves, logical px; 0 for a clear panel
    strength: f32,           // how far the very edge bends, logical px
    blur: f32,               // the blur's standard deviation, px
    dispersion: f32,         // colour split, as a share of the bend
    capsule_blur: f32,       // the page capsule's own, px
    melted: f32,             // the drop: 0 solid, not here yet, to 1 glass
    capsule: vec4<f32>,      // x, y, width, height in window px; none has no height
    drop: vec4<f32>,         // the same, of the drop held over the capsule
}
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn shape(p: vec2<f32>, box: vec4<f32>, radius: f32) -> f32 {
    let half_size = box.zw * 0.5;
    let q = abs(p - box.xy - half_size) - half_size + radius;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// Out from the nearest edge.
fn outward(p: vec2<f32>, box: vec4<f32>, radius: f32) -> vec2<f32> {
    let x = vec2<f32>(1.0, 0.0);
    let y = vec2<f32>(0.0, 1.0);
    return normalize(vec2<f32>(
        shape(p + x, box, radius) - shape(p - x, box, radius),
        shape(p + y, box, radius) - shape(p - y, box, radius),
    ) + vec2<f32>(1e-5));
}

// A Gaussian of `blur`, as taps on a golden-angle spiral out to two deviations, each read from
// a mip level whose texels are about half a deviation: a grid of taps would line up with fine
// patterns behind and keep them.
const TAPS: i32 = 16;

fn blurred(px: vec2<f32>, blur: f32) -> vec3<f32> {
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

// The notch: Droppy's soft glass.
fn notch(p: vec2<f32>) -> vec4<f32> {
    let d = shape(p, params.outline, params.radius);
    let alpha = clamp(0.5 - d, 0.0, 1.0);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }

    let normal = outward(p, params.outline, params.radius);

    // 1 at the edge, 0 where the bevel meets the flat face. A soft round bevel bends gently
    // from far in and most at the edge.
    let rim = 1.0 - clamp(-d / (params.bevel * params.scale), 0.0, 1.0);
    let bend = rim * rim;
    let displacement = normal * bend * params.strength * params.scale;

    let q = p + params.origin;
    var color: vec3<f32>;
    color.r = blurred(q + displacement * (1.0 + params.dispersion), params.blur).r;
    color.g = blurred(q + displacement, params.blur).g;
    color.b = blurred(q + displacement * (1.0 - params.dispersion), params.blur).b;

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

// The page capsule, and the window switcher's panel: clear glass, as iOS's bars are. Its face shows
// what is behind it true and darker; its rim turns light inward, so what is near the edge shows
// again beyond it, mirrored.
fn clear_glass(p: vec2<f32>, box: vec4<f32>, radius: f32, blur: f32) -> vec4<f32> {
    let d = shape(p, box, radius);
    let alpha = clamp(0.5 - d, 0.0, 1.0);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    let normal = outward(p, box, radius);
    let rim = 1.0 - clamp(-d / (radius * 0.6), 0.0, 1.0);
    let bend = 1.0 - sqrt(max(1.0 - rim * rim, 0.0));
    let displacement = -normal * bend * radius * 1.1;

    let q = p + params.origin;
    var color = blurred(q + displacement, blur);
    if bend > 0.01 {
        color.r = blurred(q + displacement * 0.95, blur).r;
        color.b = blurred(q + displacement * 1.05, blur).b;
    }

    // The brighter it is behind, the more it is held down, so white icons read over white, and
    // smoke evens out what is left, so they read over text too.
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = max(mix(vec3<f32>(luma), color, 1.15), vec3<f32>(0.0)) * 0.8 / (1.0 + 0.45 * luma);
    color = mix(color, vec3<f32>(0.17), 0.12);

    // Lit from above: a hairline along the top and the bottom, giving way to shade at the ends.
    let inside = max(-d, 0.0) / params.scale;
    let hairline = 1.0 - smoothstep(0.3, 1.0, inside);
    let lit = normal.y * normal.y;
    color *= 1.0 - 0.25 * hairline * (1.0 - lit);
    let light = lit * (0.38 * hairline + 0.05 * exp(-inside / 2.0));
    color = mix(color, vec3<f32>(1.0), light);
    return vec4<f32>(color * alpha, alpha);
}

fn capsule(p: vec2<f32>) -> vec4<f32> {
    return clear_glass(p, params.capsule, params.capsule.w * 0.5, params.capsule_blur);
}

// The capsule over what is behind it.
fn under(p: vec2<f32>, blur: f32) -> vec3<f32> {
    let bar = capsule(p);
    if bar.a >= 1.0 {
        return bar.rgb;
    }
    return bar.rgb + blurred(p + params.origin, blur) * (1.0 - bar.a);
}

// How much of what is round it the drop's edges show, as in src/island/pager.rs.
const SQUEEZE: f32 = 0.11;

// The drop its highlight turns into while held: a lens over the capsule and what is round it. It
// only bends them; GPUI draws its light and shade, and bends the icons in it (gpui::Glass).
fn drop(p: vec2<f32>) -> vec4<f32> {
    let radius = params.drop.w * 0.5;
    let d = shape(p, params.drop, radius);
    let alpha = clamp(0.5 - d, 0.0, 1.0) * min(params.melted * 4.0, 1.0);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    let along = max(-d, 0.0) / radius;
    let lip = max(1.0 - along / 0.12, 0.0);
    let squeeze = smoothstep(0.0, 0.32, along) * (1.0 - smoothstep(0.36, 0.92, along));
    let reach = outward(p, params.drop, radius) * radius * (SQUEEZE * squeeze - 0.15 * lip * lip);
    let blur = params.capsule_blur * mix(3.0, 0.5, params.melted);
    var color = under(p + reach, blur);
    if length(reach) > params.scale * 0.5 {
        color.r = under(p + reach * 0.88, blur).r;
        color.b = under(p + reach * 1.12, blur).b;
    }
    return vec4<f32>(color * alpha, alpha);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    if params.bevel <= 0.0 {
        return clear_glass(frag.xy, params.outline, params.radius, params.blur);
    }
    let over = notch(frag.xy);
    if over.a >= 1.0 || params.capsule.w <= 0.0 {
        return over;
    }
    // Both slide out from under the notch.
    var bar = vec4<f32>(0.0);
    var held = vec4<f32>(0.0);
    if params.drop.w > 0.0 {
        held = drop(frag.xy);
    }
    if held.a < 1.0 {
        bar = capsule(frag.xy);
    }
    return over + (held + bar * (1.0 - held.a)) * (1.0 - over.a);
}
