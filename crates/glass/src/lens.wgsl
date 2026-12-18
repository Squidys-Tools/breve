// The lens glass: what is behind the open notch, seen through one of five kinds of glass (see
// `model::glass::Model`), each drawn by its own function below. Ported line for line to the
// Windows lens (src/backdrop/lens/lens.hlsl), so the two look the same.
@group(0) @binding(0) var behind: texture_2d<f32>;
@group(0) @binding(1) var linear_clamp: sampler;

struct Params {
    source_size: vec2<f32>,  // the screen read, px
    origin: vec2<f32>,       // the window's top-left inside it, px
    outline: vec4<f32>,      // x, y, width, height in window px
    radius: f32,
    scale: f32,
    model: f32,              // 0 bevel, 1 slab, 2 milk, 3 fold, 4 film
    blur: f32,               // the blur's standard deviation, px
    dispersion: f32,         // colour split, in each model's own measure
    saturation: f32,
    haze: f32,               // how far what is behind is paled toward white
    rim_light: f32,          // light off the surface
    rim_shade: f32,          // the bevel's darker inner rim on the far side
    glow: f32,               // light the bevel focuses along an edge facing down
    // Scalars, not a vec2, whose alignment would move `form` off the Rust struct's layout.
    unused0: f32,
    unused1: f32,
    form: vec4<f32>,         // the model's own four numbers, in logical px where they are lengths
    capsule: vec4<f32>,      // a second shape, the page capsule: x, y, width, height; none if 0 wide
    capsule_radius: f32,
    unused2: f32,
    unused3: f32,
    unused4: f32,
}
@group(0) @binding(2) var<uniform> params: Params;

@vertex
fn vs(@builtin(vertex_index) id: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((id << 1u) & 2u), f32(id & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

const DOWN: vec3<f32> = vec3<f32>(0.0, 0.0, -1.0);
const UP: vec3<f32> = vec3<f32>(0.0, 0.0, 1.0);
const HALF_PI: f32 = 1.5707963;

fn rounded(p: vec2<f32>, rect: vec4<f32>, radius: f32) -> f32 {
    let half_size = rect.zw * 0.5;
    let q = abs(p - rect.xy - half_size) - half_size + radius;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// The shapes with their corners rounded at least `corner`, never rounder than the notch is wide
// or tall: the notch, and the page capsule if there is one.
fn shaped(p: vec2<f32>, corner: f32) -> f32 {
    let widest = min(params.outline.z, params.outline.w) * 0.5;
    let notch = rounded(p, params.outline, min(max(params.radius, corner), widest));
    if params.capsule.z <= 0.0 {
        return notch;
    }
    return min(notch, rounded(p, params.capsule, params.capsule_radius));
}

// How far `p` is inside the shape rounded at least `corner`, and the way inward from there. The
// cushions round it fully, so the way in turns smoothly round the corners, without the seams a
// square corner's diagonal would leave.
const ROUND: f32 = 1e6;
struct Inside {
    depth: f32,
    inward: vec2<f32>,
}

fn inside(p: vec2<f32>, corner: f32) -> Inside {
    let slope = vec2<f32>(
        shaped(p + vec2<f32>(1.0, 0.0), corner) - shaped(p - vec2<f32>(1.0, 0.0), corner),
        shaped(p + vec2<f32>(0.0, 1.0), corner) - shaped(p - vec2<f32>(0.0, 1.0), corner),
    );
    return Inside(-shaped(p, corner), -normalize(slope + vec2<f32>(1e-5)));
}

// A Gaussian of `blur`, as taps on a golden-angle spiral out to two deviations, each read from
// a mip level whose texels are about half a deviation: a grid of taps would line up with fine
// patterns behind and keep them.
const TAPS: i32 = 16;

fn blurred(px: vec2<f32>, blur: f32) -> vec3<f32> {
    if blur < 0.5 {
        let at = clamp(px, vec2<f32>(0.5), params.source_size - vec2<f32>(0.5));
        return textureSampleLevel(behind, linear_clamp, at / params.source_size, 0.0).rgb;
    }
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

fn luma(color: vec3<f32>) -> f32 {
    return dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn graded(color: vec3<f32>) -> vec3<f32> {
    let gray = luma(color);
    let saturated = mix(vec3<f32>(gray), color, params.saturation);
    return mix(saturated, vec3<f32>(1.0), params.haze * (0.3 + 0.7 * clamp(gray, 0.0, 1.0)));
}

// The light, above left, for gloss and lit rims.
fn light() -> vec3<f32> {
    return normalize(vec3<f32>(-0.35, -0.55, 0.76));
}

// Where a ray straight down meets the screen under glass `height` thick with this `normal` on
// top, `depth` above the screen: refracted into the glass, then out of its flat back.
fn refracted(normal: vec3<f32>, height: f32, depth: f32, ior: f32) -> vec2<f32> {
    let into = refract(DOWN, normal, 1.0 / ior);
    let through = into.xy / max(-into.z, 0.05) * height;
    let out = refract(into, UP, ior);
    if dot(out, out) == 0.0 {
        return through;
    }
    return through + out.xy / max(-out.z, 0.08) * depth;
}

// A cushion: a sine-shaped rise over twice its thickness, with no crease where it meets the
// flat. Its height, and its slope against the way in.
fn cushion(depth: f32, thickness: f32) -> vec2<f32> {
    let width = 2.0 * thickness;
    let t = clamp(depth / width, 0.0, 1.0);
    return vec2<f32>(thickness * sin(t * HALF_PI), thickness * HALF_PI / width * cos(t * HALF_PI));
}

// Breve's own: a flat face whose soft round bevel pushes what is behind outward along the edge,
// blurred, with a lit rim above and a shaded one below.
fn bevel(p: vec2<f32>, q: vec2<f32>) -> vec3<f32> {
    let width = params.form.x * params.scale;
    let strength = params.form.y * params.scale;
    let at = inside(p, params.form.w * width);
    let normal = -at.inward;
    // 1 at the edge, 0 where the bevel meets the flat face.
    let rim = 1.0 - clamp(at.depth / width, 0.0, 1.0);
    let displacement = normal * pow(max(rim, 1e-4), params.form.z) * strength;
    var color: vec3<f32>;
    color.r = blurred(q + displacement * (1.0 + params.dispersion), params.blur).r;
    color.g = blurred(q + displacement, params.blur).g;
    color.b = blurred(q + displacement * (1.0 - params.dispersion), params.blur).b;
    color = graded(color);

    let facing = clamp(dot(normal, normalize(vec2<f32>(-0.55, -0.85))) * 0.5 + 0.5, 0.0, 1.0);
    color += params.rim_light * pow(rim, 6.0) * (0.10 + 0.35 * facing * facing);
    color *= 1.0 - params.rim_shade * pow(rim, 3.0) * (1.0 - facing);
    color += params.glow * pow(rim, 2.5) * max(normal.y, 0.0) * (vec3<f32>(0.25) + color);
    return color;
}

// A thick slab with a quarter-round edge: each colour refracted on its own index, dimmed by the
// glass it crosses, and what lies just past the edge reflected where the surface turns away.
fn slab(p: vec2<f32>, q: vec2<f32>) -> vec3<f32> {
    let thickness = params.form.x * params.scale;
    let depth = params.form.y * params.scale;
    let ior = params.form.z;
    let at = inside(p, thickness);
    let s = 1.0 - clamp(at.depth / thickness, 0.0, 1.0);
    let rise = sqrt(max(1.0 - s * s, 1e-3));
    let height = thickness * rise;
    let normal = normalize(vec3<f32>(-(s / rise) * at.inward, 1.0));

    let red = refracted(normal, height, depth, ior * (1.0 - params.dispersion));
    let green = refracted(normal, height, depth, ior);
    let blue = refracted(normal, height, depth, ior * (1.0 + params.dispersion));
    var color = vec3<f32>(
        blurred(q + red, params.blur).r,
        blurred(q + green, params.blur).g,
        blurred(q + blue, params.blur).b,
    );
    let path = height / max(-refract(DOWN, normal, 1.0 / ior).z, 0.2);
    color *= exp(-params.form.w / params.scale * path);
    let f0 = pow((ior - 1.0) / (ior + 1.0), 2.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - normal.z, 5.0);
    let past = blurred(q - at.inward * (at.depth + 8.0 * params.scale), 4.0 * params.scale);
    let lit = graded(color) * (1.0 - fresnel) + fresnel * params.rim_light * past;
    // The outermost pixels go to what is behind, so the lip doesn't outline the glass's bounds.
    return mix(blurred(q, params.blur), lit, smoothstep(0.0, 3.0 * params.scale, at.depth));
}

// A cushion of milky glass: refracted once, blurred more the thicker it is, and what it scatters
// comes out as a soft bloom of the light around, so bright things go white. A gloss lights the
// curve.
fn milk(p: vec2<f32>, q: vec2<f32>) -> vec3<f32> {
    let thickness = params.form.x * params.scale;
    let depth = params.form.y * params.scale;
    let ior = params.form.z;
    let scatter = params.form.w;
    let at = inside(p, ROUND);
    let rise = cushion(at.depth, thickness);
    let normal = normalize(vec3<f32>(-rise.y * at.inward, 1.0));
    let into = refract(DOWN, normal, 1.0 / ior);
    let seen = q + into.xy / max(-into.z, 0.05) * (rise.x + depth);
    let path = rise.x / max(-into.z, 0.2);

    let sharp = blurred(seen, params.blur + scatter * path * 0.15);
    let wide = blurred(seen, params.blur * 3.0 + scatter * path + 6.0 * params.scale);
    let scattered = 1.0 - exp(-2.0 * scatter * path / max(thickness, 1.0));
    let color = graded(sharp + scattered * (0.8 * wide + vec3<f32>(0.04)));
    let half_way = normalize(light() + UP);
    return color + params.rim_light * 0.6 * pow(max(dot(normal, half_way), 0.0), 24.0);
}

// Within `band` of the edge the glass mirrors what lies just past the band, magnified; beyond,
// the face magnifies toward the band, less and less until four bands in. Where the two meet,
// stripes fold into sharp Vs.
fn folded(depth: f32, band: f32, magnify: f32) -> f32 {
    if depth < band {
        return band + (band - depth) * magnify * 0.6;
    }
    let fading = 1.0 - smoothstep(band, 4.0 * band, depth);
    return depth + (depth - band) * (1.0 / magnify - 1.0) * fading;
}

// The rolled, mirroring edge: each colour's crease a little apart, highlights eased rather than
// clipped as it brightens, and light gathered along the crease.
fn fold(p: vec2<f32>, q: vec2<f32>) -> vec3<f32> {
    let band = params.form.x * params.scale;
    let magnify = params.form.y;
    let exposure = params.form.z;
    let at = inside(p, 4.0 * band);
    let red = folded(at.depth, band * (1.0 - params.dispersion), magnify) - at.depth;
    let green = folded(at.depth, band, magnify) - at.depth;
    let blue = folded(at.depth, band * (1.0 + params.dispersion), magnify) - at.depth;
    var color = vec3<f32>(
        blurred(q + at.inward * red, params.blur).r,
        blurred(q + at.inward * green, params.blur).g,
        blurred(q + at.inward * blue, params.blur).b,
    );
    color = (vec3<f32>(1.0) - exp(-color * exposure)) / (1.0 - exp(-exposure));
    color = graded(color);
    let crease = exp(-pow((at.depth - band) / (0.12 * band), 2.0));
    return color + params.rim_light * crease * (0.15 + 0.5 * luma(color));
}

// A cushion under a thin coating. Each colour's reflection is its interference in the coating:
// how many half waves fit the path through it, which shifts with its thickness and the angle.
// What it reflects it takes from what passes, so the glass is one colour lit and another seen
// through.
fn film(p: vec2<f32>, q: vec2<f32>) -> vec3<f32> {
    let thickness = params.form.x * params.scale;
    let depth = params.form.y * params.scale;
    let ior = params.form.z;
    let at = inside(p, ROUND);
    let rise = cushion(at.depth, thickness);
    let normal = normalize(vec3<f32>(-rise.y * at.inward, 1.0));
    let into = refract(DOWN, normal, 1.0 / ior);
    let color = graded(blurred(q + into.xy / max(-into.z, 0.05) * (rise.x + depth), params.blur));

    let edge = 1.0 - rise.x / max(thickness, 1.0);
    let coating = params.form.w * (0.75 + 0.5 * edge);
    let cosine = sqrt(max(1.0 - (1.0 - normal.z * normal.z) / (1.38 * 1.38), 0.0));
    let phase = 4.0 * 3.14159265 * 1.38 * coating * cosine / vec3<f32>(650.0, 540.0, 450.0);
    let reflected = (vec3<f32>(0.5) - 0.5 * cos(phase)) * params.rim_light * (0.35 + 0.65 * edge);
    return color * (vec3<f32>(1.0) - 0.6 * reflected) + 0.45 * reflected;
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = frag.xy;
    let alpha = clamp(0.5 - shaped(p, 0.0), 0.0, 1.0);
    if alpha <= 0.0 {
        return vec4<f32>(0.0);
    }
    let q = p + params.origin;
    var color: vec3<f32>;
    switch i32(params.model + 0.5) {
        case 1: {
            color = slab(p, q);
        }
        case 2: {
            color = milk(p, q);
        }
        case 3: {
            color = fold(p, q);
        }
        case 4: {
            color = film(p, q);
        }
        default: {
            color = bevel(p, q);
        }
    }
    return vec4<f32>(max(color, vec3<f32>(0.0)) * alpha, alpha);
}
