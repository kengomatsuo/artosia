// Draws one NV12 video frame into its slot.
//
// Rune's own video shader takes the colour plane without smoothing at 1:1 and half a pixel off
// its place at any size, scales with two taps, and knows no HDR. This one follows what OBS
// (`format_conversion.effect`, `bicubic_scale.effect`, `color.effect`) and mpv
// (`video/out/gpu/video.c`) do.

struct Slot {
    // The slot and the picture inside it, in window pixels.
    rect: vec4<f32>,
    image: vec4<f32>,
    // The pass's top-left pixel in window pixels, then the frame's size in its own pixels.
    origin_size: vec4<f32>,
    // From centred upright places to centred places in the frame.
    turn: vec4<f32>,
    // Share of red and of blue; what black is and what luma is multiplied by.
    levels: vec4<f32>,
    // What colour is multiplied by, the curve (0 SDR, 1 HLG, 2 PQ), the peak over white, wide colours.
    light: vec4<f32>,
    // The colour plane's offset in its own pixels, then frame pixels per window pixel, both ways.
    place: vec4<f32>,
    // Sharp scaling, sRGB-blended target, whole pixels, a tone to apply.
    flags: vec4<f32>,
    // The tone (`artosia_slides::enhance`): black, gain, gamma, vibrance; then the cast and sharpening.
    tone: vec4<f32>,
    more: vec4<f32>,
};

@group(0) @binding(0) var<uniform> slot: Slot;
@group(0) @binding(1) var luma: texture_2d<f32>;
@group(0) @binding(2) var chroma: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

struct Cubic { t0: vec2<f32>, t1: vec2<f32>, t2: vec2<f32>, w0: vec2<f32>, w1: vec2<f32>, w2: vec2<f32> };

// Catmull-Rom's sixteen taps as nine, by letting the sampler blend the middle two.
fn cubic(at: vec2<f32>, size: vec2<f32>) -> Cubic {
    let c = floor(at - 0.5) + 0.5;
    let f = at - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let mid = w1 + w2;
    return Cubic((c - 1.0) / size, (c + w2 / mid) / size, (c + 2.0) / size, w0, mid, w3);
}

// AMD FidelityFX Super Resolution 1.0, EASU: a small Lanczos window that turns and stretches
// along the edge it finds, held between the four nearest pixels. Ported for one channel from
// `ffx_fsr1.h`, Copyright (c) 2021 Advanced Micro Devices, Inc., MIT (docs/third-party.md).
struct Edge { dir: vec2<f32>, len: f32 };

fn edge_at(w: f32, a: f32, b: f32, c: f32, d: f32, e: f32) -> Edge {
    let x = d - b;
    let y = e - a;
    let lx = clamp(abs(x) / max(max(abs(d - c), abs(c - b)), 1e-5), 0.0, 1.0);
    let ly = clamp(abs(y) / max(max(abs(e - c), abs(c - a)), 1e-5), 0.0, 1.0);
    return Edge(vec2<f32>(x, y) * w, (lx * lx + ly * ly) * w);
}

fn tap(off: vec2<f32>, dir: vec2<f32>, len: vec2<f32>, lob: f32, clp: f32) -> f32 {
    let v = vec2<f32>(dot(off, dir), dot(off, vec2<f32>(-dir.y, dir.x))) * len;
    let d2 = min(dot(v, v), clp);
    let base = 0.4 * d2 - 1.0;
    let window = lob * d2 - 1.0;
    return (1.5625 * base * base - 0.5625) * window * window;
}

fn sharp_luma(at: vec2<f32>) -> f32 {
    let size = slot.origin_size.zw;
    let fp = floor(at - 0.5);
    let pp = at - 0.5 - fp;
    //    b c
    //  e f g h
    //  i j k l
    //    n o
    let p0 = fp + vec2<f32>(1.0, -1.0);
    let bc = textureGather(0, luma, smp, (p0 + vec2<f32>(0.0, 0.0)) / size);
    let ijfe = textureGather(0, luma, smp, (p0 + vec2<f32>(-1.0, 2.0)) / size);
    let klhg = textureGather(0, luma, smp, (p0 + vec2<f32>(1.0, 2.0)) / size);
    let on = textureGather(0, luma, smp, (p0 + vec2<f32>(0.0, 4.0)) / size);
    let b = bc.x; let c = bc.y;
    let i = ijfe.x; let j = ijfe.y; let f = ijfe.z; let e = ijfe.w;
    let k = klhg.x; let l = klhg.y; let h = klhg.z; let g = klhg.w;
    let o = on.z; let n = on.w;
    let s = edge_at((1.0 - pp.x) * (1.0 - pp.y), b, e, f, g, j);
    let t = edge_at(pp.x * (1.0 - pp.y), c, f, g, h, k);
    let u = edge_at((1.0 - pp.x) * pp.y, f, i, j, k, n);
    let v = edge_at(pp.x * pp.y, g, j, k, l, o);
    var dir = s.dir + t.dir + u.dir + v.dir;
    var len = (s.len + t.len + u.len + v.len) * 0.5;
    len = len * len;
    let strong = dot(dir, dir);
    dir = select(dir / sqrt(max(strong, 1e-12)), vec2<f32>(1.0, 0.0), strong < 1.0 / 32768.0);
    let stretch = 1.0 / max(abs(dir.x), abs(dir.y));
    let len2 = vec2<f32>(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
    let lob = 0.5 - 0.29 * len;
    let clp = 1.0 / lob;
    var sum = vec2<f32>(0.0);
    sum += vec2<f32>(b, 1.0) * tap(vec2<f32>(0.0, -1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(c, 1.0) * tap(vec2<f32>(1.0, -1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(i, 1.0) * tap(vec2<f32>(-1.0, 1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(j, 1.0) * tap(vec2<f32>(0.0, 1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(f, 1.0) * tap(-pp, dir, len2, lob, clp);
    sum += vec2<f32>(e, 1.0) * tap(vec2<f32>(-1.0, 0.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(k, 1.0) * tap(vec2<f32>(1.0, 1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(l, 1.0) * tap(vec2<f32>(2.0, 1.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(h, 1.0) * tap(vec2<f32>(2.0, 0.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(g, 1.0) * tap(vec2<f32>(1.0, 0.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(o, 1.0) * tap(vec2<f32>(1.0, 2.0) - pp, dir, len2, lob, clp);
    sum += vec2<f32>(n, 1.0) * tap(vec2<f32>(0.0, 2.0) - pp, dir, len2, lob, clp);
    return clamp(sum.x / sum.y, min(min(f, g), min(j, k)), max(max(f, g), max(j, k)));
}

// The same header's RCAS: as sharp as the pixels around allow without clipping, and less where
// they look like noise. `y` is the pixel at `at`, already scaled.
fn crisp(y: f32, at: vec2<f32>) -> f32 {
    let size = slot.origin_size.zw;
    let lo = slot.levels.z;
    let span = 1.0 / slot.levels.w;
    let near = (vec4<f32>(
        textureSampleLevel(luma, smp, (at + vec2<f32>(0.0, -1.0)) / size, 0.0).r,
        textureSampleLevel(luma, smp, (at + vec2<f32>(-1.0, 0.0)) / size, 0.0).r,
        textureSampleLevel(luma, smp, (at + vec2<f32>(1.0, 0.0)) / size, 0.0).r,
        textureSampleLevel(luma, smp, (at + vec2<f32>(0.0, 1.0)) / size, 0.0).r) - lo) / span;
    let e = (y - lo) / span;
    let low = min(min(near.x, near.y), min(near.z, near.w));
    let high = max(max(near.x, near.y), max(near.z, near.w));
    let mean = dot(near, vec4<f32>(0.25));
    let noise = 1.0 - 0.5 * clamp(abs(mean - e) / max(max(high, e) - min(low, e), 1e-4), 0.0, 1.0);
    let hit_low = min(low, e) / max(4.0 * high, 1e-4);
    let hit_high = (1.0 - max(high, e)) / min(4.0 * low - 4.0, -1e-4);
    let lobe = max(-0.1875, min(max(-hit_low, hit_high), 0.0)) * slot.more.z * noise;
    return ((lobe * 4.0 * mean + e) / (4.0 * lobe + 1.0)) * span + lo;
}

fn sharp_chroma(at: vec2<f32>) -> vec2<f32> {
    let k = cubic(at, slot.origin_size.zw * 0.5);
    var v = vec2<f32>(0.0);
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t0.x, k.t0.y), 0.0).rg * k.w0.x * k.w0.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t1.x, k.t0.y), 0.0).rg * k.w1.x * k.w0.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t2.x, k.t0.y), 0.0).rg * k.w2.x * k.w0.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t0.x, k.t1.y), 0.0).rg * k.w0.x * k.w1.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t1.x, k.t1.y), 0.0).rg * k.w1.x * k.w1.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t2.x, k.t1.y), 0.0).rg * k.w2.x * k.w1.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t0.x, k.t2.y), 0.0).rg * k.w0.x * k.w2.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t1.x, k.t2.y), 0.0).rg * k.w1.x * k.w2.y;
    v += textureSampleLevel(chroma, smp, vec2<f32>(k.t2.x, k.t2.y), 0.0).rg * k.w2.x * k.w2.y;
    return v;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

fn rgb_of(y0: f32, uv: vec2<f32>) -> vec3<f32> {
    let kr = slot.levels.x;
    let kb = slot.levels.y;
    let y = (y0 - slot.levels.z) * slot.levels.w;
    let c = (uv - 128.0 / 255.0) * slot.light.x;
    let r = y + 2.0 * (1.0 - kr) * c.y;
    let b = y + 2.0 * (1.0 - kb) * c.x;
    let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
    return vec3<f32>(r, g, b);
}

// `artosia_slides::feed::to_screen`, on the graphics chip.
fn to_screen(rgb: vec3<f32>) -> vec3<f32> {
    let curve = slot.light.y;
    let wide = slot.light.w > 0.5;
    if (curve < 0.5 && !wide) {
        return clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    var light: vec3<f32>;
    if (curve < 0.5) {
        light = pow(max(rgb, vec3<f32>(0.0)), vec3<f32>(2.2));
    } else if (curve < 1.5) {
        let v = max(rgb, vec3<f32>(0.0));
        let scene = select((exp((v - 0.55991073) / 0.17883277) + 0.28466892) / 12.0, v * v / 3.0, v <= vec3<f32>(0.5));
        let y = dot(scene, vec3<f32>(0.2627, 0.678, 0.0593));
        light = scene * slot.light.z * pow(max(y, 1e-6), 0.2);
    } else {
        let c = pow(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 78.84375));
        light = pow(max(c - 0.8359375, vec3<f32>(0.0)) / (18.8515625 - 18.6875 * c), vec3<f32>(1.0 / 0.1593017578)) * (10000.0 / 203.0);
    }
    if (wide) {
        light = vec3<f32>(
            dot(light, vec3<f32>(1.6604910, -0.5876411, -0.0728499)),
            dot(light, vec3<f32>(-0.1245505, 1.1328999, -0.0083494)),
            dot(light, vec3<f32>(-0.0181508, -0.1005789, 1.1187297)));
    }
    let top = max(light.r, max(light.g, light.b));
    if (curve > 0.5 && top > 0.7) {
        let t = (top - 0.7) / 0.3;
        let p = (slot.light.z - 0.7) / 0.3;
        light = light * ((0.7 + 0.3 * min(t * (1.0 + t / (p * p)) / (1.0 + t), 1.0)) / top);
    }
    return pow(clamp(light, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

// `artosia_slides::enhance::Bytes::on`, on the graphics chip.
fn toned(rgb: vec3<f32>) -> vec3<f32> {
    let share = vec3<f32>(slot.levels.x, 1.0 - slot.levels.x - slot.levels.y, slot.levels.y);
    let y = dot(rgb, share);
    let cb = slot.more.x * 2.0 * (1.0 - share.z);
    let cr = slot.more.y * 2.0 * (1.0 - share.x);
    let tint = vec3<f32>(cr, -(share.x * cr + share.z * cb) / share.y, cb) * clamp(min(y, 1.0 - y) * 6.0, 0.0, 1.0);
    let to = pow(min(max(y - slot.tone.x, 0.0) * slot.tone.y, 1.0), slot.tone.z);
    let lit = clamp((rgb - tint) * (to / max(y, 1e-3)), vec3<f32>(0.0), vec3<f32>(1.0));
    let top = max(lit.r, max(lit.g, lit.b));
    let low = min(lit.r, min(lit.g, lit.b));
    let grey = dot(lit, share);
    return clamp(grey + (lit - grey) * (1.0 + slot.tone.w * (1.0 - (top - low))), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn chroma_place(at: vec2<f32>) -> vec2<f32> {
    return at * 0.5 + slot.place.xy;
}

@fragment
fn fs(@builtin(position) pixel: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pixel.xy + slot.origin_size.xy;
    let inside = (p - slot.rect.xy) / slot.rect.zw;
    let uv = (p - slot.image.xy) / slot.image.zw;
    if (any(inside < vec2<f32>(0.0)) || any(inside >= vec2<f32>(1.0)) || any(uv < vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) {
        discard;
    }
    let size = slot.origin_size.zw;
    let c = uv - 0.5;
    let at = (vec2<f32>(dot(slot.turn.xy, c), dot(slot.turn.zw, c)) + 0.5) * size;
    let ratio = slot.place.zw;
    var colour: vec3<f32>;
    if (max(ratio.x, ratio.y) > 1.01) {
        // Smaller than the frame: every pixel the window's pixel covers counts, in light.
        let most = select(2.0, 8.0, slot.flags.x > 0.5);
        let taps = vec2<i32>(clamp(ceil(ratio), vec2<f32>(1.0), vec2<f32>(most)));
        var sum = vec3<f32>(0.0);
        for (var j = 0; j < taps.y; j = j + 1) {
            for (var i = 0; i < taps.x; i = i + 1) {
                let q = at + ((vec2<f32>(f32(i), f32(j)) + 0.5) / vec2<f32>(taps) - 0.5) * ratio;
                let y = textureSampleLevel(luma, smp, q / size, 0.0).r;
                let uv = textureSampleLevel(chroma, smp, chroma_place(q) / (size * 0.5), 0.0).rg;
                sum = sum + to_linear(to_screen(rgb_of(y, uv)));
            }
        }
        colour = to_srgb(sum / f32(taps.x * taps.y));
    } else {
        var y: f32;
        var uv: vec2<f32>;
        if (slot.flags.z > 0.5) {
            y = textureLoad(luma, vec2<i32>(floor(at)), 0).r;
        } else if (slot.flags.x > 0.5) {
            y = sharp_luma(at);
        } else {
            y = textureSampleLevel(luma, smp, at / size, 0.0).r;
        }
        if (slot.flags.x > 0.5 && slot.more.z > 0.0) {
            y = crisp(y, at);
        }
        if (slot.flags.x > 0.5) {
            uv = sharp_chroma(chroma_place(at));
        } else {
            uv = textureSampleLevel(chroma, smp, chroma_place(at) / (size * 0.5), 0.0).rg;
        }
        colour = to_screen(rgb_of(y, uv));
    }
    if (slot.flags.w > 0.5) {
        colour = toned(colour);
    }
    if (slot.light.y > 0.5) {
        // HDR values stretched over fewer steps would show bands in a sky: a grain too fine to see hides them.
        let grain = fract(52.9829189 * fract(dot(floor(p), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
        colour = clamp(colour + grain / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (slot.flags.y < 0.5) {
        colour = to_linear(colour);
    }
    return vec4<f32>(colour, 1.0);
}
