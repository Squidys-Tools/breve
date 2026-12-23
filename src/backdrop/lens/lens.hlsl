// The lens glass: what is behind the open notch, bent by the domed rim at its edges,
// blurred, darkened and lit along its rim.
Texture2D behind : register(t0);
SamplerState linear_clamp : register(s0);

cbuffer Params : register(b0) {
    float2 source_size;  // the screen read, px
    float2 origin;       // the window's top-left inside it, px
    float4 outline;      // x, y, width, height in window px
    float radius;
    float scale;
    float bevel;         // how far in the bevel curves, logical px
    float strength;      // how far the very edge bends, logical px
    float blur;          // the blur's standard deviation, px
    float dispersion;    // colour split, as a share of the bend
    float2 unused;
};

struct Vertex { float4 pos : SV_Position; };

Vertex vs(uint id : SV_VertexID) {
    Vertex o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}

float shape(float2 p) {
    float2 half_size = outline.zw * 0.5;
    float2 q = abs(p - outline.xy - half_size) - half_size + radius;
    return length(max(q, 0)) + min(max(q.x, q.y), 0) - radius;
}

// A Gaussian of `blur`, as taps on a golden-angle spiral out to two deviations, each read from
// a mip level whose texels are about half a deviation: a grid of taps would line up with fine
// patterns behind and keep them.
static const int TAPS = 16;

float3 blurred(float2 px) {
    float lod = max(log2(blur * 0.5), 0);
    float3 sum = 0;
    float total = 0;
    [unroll] for (int i = 0; i < TAPS; i++) {
        float r = 2 * blur * sqrt((i + 0.5) / TAPS);
        float a = i * 2.39996323;
        float2 at = clamp(px + r * float2(cos(a), sin(a)), 0.5, source_size - 0.5);
        float weight = exp(-0.5 * (r * r) / (blur * blur));
        sum += behind.SampleLevel(linear_clamp, at / source_size, lod).rgb * weight;
        total += weight;
    }
    return sum / total;
}

float4 ps(Vertex input) : SV_Target {
    float2 p = input.pos.xy;
    float d = shape(p);
    float alpha = saturate(0.5 - d);
    if (alpha <= 0) return 0;

    float2 normal = normalize(float2(
        shape(p + float2(1, 0)) - shape(p - float2(1, 0)),
        shape(p + float2(0, 1)) - shape(p - float2(0, 1))) + 1e-5);

    // The face is flat and true; only its rim is domed. Light through a dome turns inward, hardest
    // at the very edge, so the rim shows what is further in, squeezed and then mirrored.
    float rim = 1 - saturate(-d / (bevel * scale));
    float bend = 1 - sqrt(max(1 - rim * rim, 0));
    float2 displacement = -normal * bend * strength * scale;

    float2 q = p + origin;
    float3 color = blurred(q + displacement);
    [branch] if (bend > 0.01) {
        color.r = blurred(q + displacement * (1 - dispersion)).r;
        color.b = blurred(q + displacement * (1 + dispersion)).b;
    }

    // Dark glass: what is behind keeps its colour, and the brighter it is the more the face holds
    // it down, so white text reads over a white window. The rim gathers light, and stays bright.
    float luma = dot(color, float3(0.2126, 0.7152, 0.0722));
    float3 vivid = max(lerp(luma, color, 1.5), 0);
    color = vivid * lerp(0.92 / (1 + 1.05 * luma), 1 / (1 + 0.25 * luma), pow(rim, 5));

    // A hairline of light runs round the edge, brightest where it faces the light above left and,
    // through the glass, straight across from there, over a soft glow just inside it.
    float facing = dot(normal, normalize(float2(-0.6, -0.8)));
    float inside = max(-d, 0) / scale;
    float hairline = 1 - smoothstep(0.6, 1.6, inside);
    float lit = pow(abs(facing), 3);
    float light = hairline * (0.25 + 0.65 * lit) + 0.22 * exp(-inside / 3.5) * lit;
    color = lerp(color, 1, saturate(light));

    return float4(color * alpha, alpha);
}
