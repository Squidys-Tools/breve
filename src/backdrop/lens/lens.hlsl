// The lens glass: what is behind the open notch, seen through one of five kinds of glass (see
// `model::glass::Model`), each drawn by its own function below. Ported line for line from the
// Linux lens (crates/glass/src/lens.wgsl), so the two look the same.
Texture2D behind : register(t0);
SamplerState linear_clamp : register(s0);

cbuffer Params : register(b0) {
    float2 source_size;  // the screen read, px
    float2 origin;       // the window's top-left inside it, px
    float4 outline;      // x, y, width, height in window px
    float radius;
    float scale;
    float model;         // 0 bevel, 1 slab, 2 milk, 3 fold, 4 film
    float blur;          // the blur's standard deviation, px
    float dispersion;    // colour split, in each model's own measure
    float saturation;
    float haze;          // how far what is behind is paled toward white
    float rim_light;     // light off the surface
    float rim_shade;     // the bevel's darker inner rim on the far side
    float glow;          // light the bevel focuses along an edge facing down
    float2 unused;
    float4 form;         // the model's own four numbers, in logical px where they are lengths
    float4 capsule;      // a second shape, the page capsule: x, y, width, height; none if 0 wide
    float capsule_radius;
    float3 unused_tail;
};

struct Vertex { float4 pos : SV_Position; };

Vertex vs(uint id : SV_VertexID) {
    Vertex o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

static const float3 DOWN = float3(0, 0, -1);
static const float3 UP = float3(0, 0, 1);
static const float HALF_PI = 1.5707963;

float rounded(float2 p, float4 rect, float corner) {
    float2 half_size = rect.zw * 0.5;
    float2 q = abs(p - rect.xy - half_size) - half_size + corner;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - corner;
}

// The shapes with their corners rounded at least `corner`, never rounder than the notch is wide
// or tall: the notch, and the page capsule if there is one.
float shaped(float2 p, float corner) {
    float widest = min(outline.z, outline.w) * 0.5;
    float notch = rounded(p, outline, min(max(radius, corner), widest));
    if (capsule.z <= 0) return notch;
    return min(notch, rounded(p, capsule, capsule_radius));
}

// How far `p` is inside the shape rounded at least `corner`, and the way inward from there. The
// cushions round it fully, so the way in turns smoothly round the corners, without the seams a
// square corner's diagonal would leave.
static const float ROUND = 1e6;
struct Inside {
    float depth;
    float2 inward;
};

Inside inside(float2 p, float corner) {
    float2 slope = float2(
        shaped(p + float2(1, 0), corner) - shaped(p - float2(1, 0), corner),
        shaped(p + float2(0, 1), corner) - shaped(p - float2(0, 1), corner));
    Inside at;
    at.depth = -shaped(p, corner);
    at.inward = -normalize(slope + 1e-5);
    return at;
}

// A Gaussian of `deviation`, as taps on a golden-angle spiral out to two deviations, each read
// from a mip level whose texels are about half a deviation: a grid of taps would line up with
// fine patterns behind and keep them.
static const int TAPS = 16;

float3 blurred(float2 px, float deviation) {
    if (deviation < 0.5) {
        return behind.SampleLevel(linear_clamp, clamp(px, 0.5, source_size - 0.5) / source_size, 0).rgb;
    }
    float lod = max(log2(deviation * 0.5), 0);
    float3 sum = 0;
    float total = 0;
    [unroll] for (int i = 0; i < TAPS; i++) {
        float r = 2 * deviation * sqrt((i + 0.5) / TAPS);
        float a = i * 2.39996323;
        float2 at = clamp(px + r * float2(cos(a), sin(a)), 0.5, source_size - 0.5);
        float weight = exp(-0.5 * (r * r) / (deviation * deviation));
        sum += behind.SampleLevel(linear_clamp, at / source_size, lod).rgb * weight;
        total += weight;
    }
    return sum / total;
}

float luma(float3 color) { return dot(color, float3(0.2126, 0.7152, 0.0722)); }

float3 graded(float3 color) {
    float gray = luma(color);
    float3 saturated = lerp(gray, color, saturation);
    return lerp(saturated, 1, haze * (0.3 + 0.7 * saturate(gray)));
}

// The light, above left, for gloss and lit rims.
float3 light() { return normalize(float3(-0.35, -0.55, 0.76)); }

// Where a ray straight down meets the screen under glass `height` thick with this `normal` on
// top, `depth` above the screen: refracted into the glass, then out of its flat back.
float2 refracted(float3 normal, float height, float depth, float ior) {
    float3 into = refract(DOWN, normal, 1 / ior);
    float2 through = into.xy / max(-into.z, 0.05) * height;
    float3 out_of = refract(into, UP, ior);
    if (dot(out_of, out_of) == 0) return through;
    return through + out_of.xy / max(-out_of.z, 0.08) * depth;
}

// A cushion: a sine-shaped rise over twice its thickness, with no crease where it meets the
// flat. Its height, and its slope against the way in.
float2 cushion(float depth, float thickness) {
    float width = 2 * thickness;
    float t = saturate(depth / width);
    return float2(thickness * sin(t * HALF_PI), thickness * HALF_PI / width * cos(t * HALF_PI));
}

// Breve's own: a flat face whose soft round bevel pushes what is behind outward along the edge,
// blurred, with a lit rim above and a shaded one below.
float3 bevel(float2 p, float2 q) {
    float width = form.x * scale;
    float strength = form.y * scale;
    Inside at = inside(p, form.w * width);
    float2 normal = -at.inward;
    // 1 at the edge, 0 where the bevel meets the flat face.
    float rim = 1 - saturate(at.depth / width);
    float2 displacement = normal * pow(max(rim, 1e-4), form.z) * strength;
    float3 color;
    color.r = blurred(q + displacement * (1 + dispersion), blur).r;
    color.g = blurred(q + displacement, blur).g;
    color.b = blurred(q + displacement * (1 - dispersion), blur).b;
    color = graded(color);

    float facing = saturate(dot(normal, normalize(float2(-0.55, -0.85))) * 0.5 + 0.5);
    color += rim_light * pow(rim, 6) * (0.10 + 0.35 * facing * facing);
    color *= 1 - rim_shade * pow(rim, 3) * (1 - facing);
    color += glow * pow(rim, 2.5) * max(normal.y, 0) * (0.25 + color);
    return color;
}

// A thick slab with a quarter-round edge: each colour refracted on its own index, dimmed by the
// glass it crosses, and what lies just past the edge reflected where the surface turns away.
float3 slab(float2 p, float2 q) {
    float thickness = form.x * scale;
    float depth = form.y * scale;
    float ior = form.z;
    Inside at = inside(p, thickness);
    float s = 1 - saturate(at.depth / thickness);
    float rise = sqrt(max(1 - s * s, 1e-3));
    float height = thickness * rise;
    float3 normal = normalize(float3(-(s / rise) * at.inward, 1));

    float2 red = refracted(normal, height, depth, ior * (1 - dispersion));
    float2 green = refracted(normal, height, depth, ior);
    float2 blue = refracted(normal, height, depth, ior * (1 + dispersion));
    float3 color = float3(
        blurred(q + red, blur).r,
        blurred(q + green, blur).g,
        blurred(q + blue, blur).b);
    float path = height / max(-refract(DOWN, normal, 1 / ior).z, 0.2);
    color *= exp(-form.w / scale * path);
    float f0 = pow((ior - 1) / (ior + 1), 2);
    float fresnel = f0 + (1 - f0) * pow(1 - normal.z, 5);
    float3 past = blurred(q - at.inward * (at.depth + 8 * scale), 4 * scale);
    float3 lit = graded(color) * (1 - fresnel) + fresnel * rim_light * past;
    // The outermost pixels go to what is behind, so the lip doesn't outline the glass's bounds.
    return lerp(blurred(q, blur), lit, smoothstep(0, 3 * scale, at.depth));
}

// A cushion of milky glass: refracted once, blurred more the thicker it is, and what it scatters
// comes out as a soft bloom of the light around, so bright things go white. A gloss lights the
// curve.
float3 milk(float2 p, float2 q) {
    float thickness = form.x * scale;
    float depth = form.y * scale;
    float ior = form.z;
    float scatter = form.w;
    Inside at = inside(p, ROUND);
    float2 rise = cushion(at.depth, thickness);
    float3 normal = normalize(float3(-rise.y * at.inward, 1));
    float3 into = refract(DOWN, normal, 1 / ior);
    float2 seen = q + into.xy / max(-into.z, 0.05) * (rise.x + depth);
    float path = rise.x / max(-into.z, 0.2);

    float3 sharp = blurred(seen, blur + scatter * path * 0.15);
    float3 wide = blurred(seen, blur * 3 + scatter * path + 6 * scale);
    float scattered = 1 - exp(-2 * scatter * path / max(thickness, 1));
    float3 color = graded(sharp + scattered * (0.8 * wide + 0.04));
    float3 half_way = normalize(light() + UP);
    return color + rim_light * 0.6 * pow(max(dot(normal, half_way), 0), 24);
}

// Within `band` of the edge the glass mirrors what lies just past the band, magnified; beyond,
// the face magnifies toward the band, less and less until four bands in. Where the two meet,
// stripes fold into sharp Vs.
float folded(float depth, float band, float magnify) {
    if (depth < band) return band + (band - depth) * magnify * 0.6;
    float fading = 1 - smoothstep(band, 4 * band, depth);
    return depth + (depth - band) * (1 / magnify - 1) * fading;
}

// The rolled, mirroring edge: each colour's crease a little apart, highlights eased rather than
// clipped as it brightens, and light gathered along the crease.
float3 fold(float2 p, float2 q) {
    float band = form.x * scale;
    float magnify = form.y;
    float exposure = form.z;
    Inside at = inside(p, 4 * band);
    float red = folded(at.depth, band * (1 - dispersion), magnify) - at.depth;
    float green = folded(at.depth, band, magnify) - at.depth;
    float blue = folded(at.depth, band * (1 + dispersion), magnify) - at.depth;
    float3 color = float3(
        blurred(q + at.inward * red, blur).r,
        blurred(q + at.inward * green, blur).g,
        blurred(q + at.inward * blue, blur).b);
    color = (1 - exp(-color * exposure)) / (1 - exp(-exposure));
    color = graded(color);
    float crease = exp(-pow((at.depth - band) / (0.12 * band), 2));
    return color + rim_light * crease * (0.15 + 0.5 * luma(color));
}

// A cushion under a thin coating. Each colour's reflection is its interference in the coating:
// how many half waves fit the path through it, which shifts with its thickness and the angle.
// What it reflects it takes from what passes, so the glass is one colour lit and another seen
// through.
float3 film(float2 p, float2 q) {
    float thickness = form.x * scale;
    float depth = form.y * scale;
    float ior = form.z;
    Inside at = inside(p, ROUND);
    float2 rise = cushion(at.depth, thickness);
    float3 normal = normalize(float3(-rise.y * at.inward, 1));
    float3 into = refract(DOWN, normal, 1 / ior);
    float3 color = graded(blurred(q + into.xy / max(-into.z, 0.05) * (rise.x + depth), blur));

    float edge = 1 - rise.x / max(thickness, 1);
    float coating = form.w * (0.75 + 0.5 * edge);
    float cosine = sqrt(max(1 - (1 - normal.z * normal.z) / (1.38 * 1.38), 0));
    float3 phase = 4 * 3.14159265 * 1.38 * coating * cosine / float3(650, 540, 450);
    float3 reflected = (0.5 - 0.5 * cos(phase)) * rim_light * (0.35 + 0.65 * edge);
    return color * (1 - 0.6 * reflected) + 0.45 * reflected;
}

float4 ps(Vertex input) : SV_Target {
    float2 p = input.pos.xy;
    float alpha = saturate(0.5 - shaped(p, 0));
    if (alpha <= 0) return 0;
    float2 q = p + origin;
    float3 color;
    switch ((int)(model + 0.5)) {
        case 1: color = slab(p, q); break;
        case 2: color = milk(p, q); break;
        case 3: color = fold(p, q); break;
        case 4: color = film(p, q); break;
        default: color = bevel(p, q); break;
    }
    return float4(max(color, 0) * alpha, alpha);
}
