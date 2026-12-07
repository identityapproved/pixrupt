// SPDX-License-Identifier: GPL-3.0-or-later

// tape - analog tape: the composite-video look, as four stacked artefacts.
//
// 1. Per-line horizontal jitter - each scanline is hash-offset, so straight
//    edges go ragged the way a worn tape tracks badly.
// 2. A head-switch tear band near the bottom, where the offset ramps hard -
//    the torn strip a VCR leaves where the head swaps mid-field. That one is
//    fixed, because on real hardware it is: the heads always swap at the same
//    point in the field. On top of it sit `tears` tracking errors - bands of
//    lines dragged sideways by a worn or mistracked tape - which are the ones
//    that land wherever they like, at varying heights and in both directions.
//    Both kinds ramp their drag over the band rather than jumping, which is
//    what produces the torn diagonal edge instead of a clean rectangle.
// 3. Chroma bleed - luma stays sharp while Cb/Cr are smeared sideways over
//    several taps, because composite carries colour at a fraction of the
//    luminance bandwidth.
// 4. Tape grain - seeded per-pixel noise on luma only.

struct Uniforms {
    // Horizontal chroma smear half-width, in UV.
    bleed: f32,
    // Per-scanline jitter amplitude, in UV.
    jitter: f32,
    // Where the head-switch band sits (v, 0..1) and how far it drags. `tear`
    // is the magnitude for every band, head-switch and tracking alike.
    tear_pos: f32,
    tear: f32,
    // Luma noise amount.
    grain: f32,
    seed: f32,
    // Number of tracking tears on top of the head-switch band, and a scale on
    // their height.
    tears: f32,
    tear_size: f32,
    // 1.0 spaces the tracking tears evenly instead of hashing their positions.
    even: f32,
    _p0: f32,
    _p1: f32,
    _p2: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VsOut;
    let xy = p[vi];
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    out.uv = vec2<f32>((xy.x + 1.0) * 0.5, 1.0 - (xy.y + 1.0) * 0.5);
    return out;
}

// Height of the head-switch band, in UV. Fixed: it is a property of the
// format, not something worth a slider.
const TEAR_HEIGHT: f32 = 0.035;
// Upper bound on tracking tears. Bounded so the per-pixel loop is bounded.
const MAX_TEARS: i32 = 8;
// Chroma taps either side of centre. Composite chroma bandwidth is roughly a
// quarter of luma, so a handful of taps is plenty.
const CHROMA_TAPS: i32 = 4;

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn to_ycbcr(c: vec3<f32>) -> vec3<f32> {
    let y = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    return vec3<f32>(y, (c.b - y) * 0.564, (c.r - y) * 0.713);
}

fn to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        c.x + c.z * 1.402,
        c.x - c.y * 0.344 - c.z * 0.714,
        c.x + c.y * 1.773,
    );
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // One hash per scanline (not per pixel), so a whole line shifts together.
    let line = floor(in.uv.y * f32(textureDimensions(tex).y));
    var shift = (hash21(vec2<f32>(line, u.seed)) * 2.0 - 1.0) * u.jitter;

    // Head-switch band: the drag ramps to full at the top of the band and
    // releases over its height, leaving the torn diagonal edge.
    let d = in.uv.y - u.tear_pos;
    if (d >= 0.0 && d < TEAR_HEIGHT) {
        shift += u.tear * (1.0 - d / TEAR_HEIGHT);
    }

    // Tracking tears. Each band gets its own position, height and signed drag
    // from the seed, so they scatter over the frame and pull both ways rather
    // than reading as one repeated artefact. Bands may overlap; their drags
    // simply add, which is what a badly mistracked tape actually looks like.
    let n = i32(clamp(u.tears, 0.0, f32(MAX_TEARS)));
    for (var b = 0; b < n; b++) {
        let fb = f32(b);
        var pos = hash21(vec2<f32>(fb * 7.13 + 1.0, u.seed));
        if (u.even >= 0.5) {
            pos = (fb + 0.5) / f32(n);
        }
        let hh = hash21(vec2<f32>(fb * 3.71 + 2.0, u.seed));
        let hd = hash21(vec2<f32>(fb * 5.17 + 3.0, u.seed));
        let height = TEAR_HEIGHT * (0.4 + hh * 1.6) * max(u.tear_size, 0.01);
        let db = in.uv.y - pos;
        if (db >= 0.0 && db < height) {
            // Signed direction, and a magnitude that varies band to band.
            let dir = select(-1.0, 1.0, hd > 0.5);
            let mag = u.tear * (0.3 + fract(hd * 7.0) * 0.7);
            shift += dir * mag * (1.0 - db / height);
        }
    }

    let uv = vec2<f32>(in.uv.x + shift, in.uv.y);
    let base = textureSample(tex, samp, uv);

    // Luma from the sharp sample; chroma averaged over a horizontal window.
    var chroma = vec2<f32>(0.0);
    var total = 0.0;
    for (var i = -CHROMA_TAPS; i <= CHROMA_TAPS; i++) {
        let t = f32(i) / f32(CHROMA_TAPS);
        // Triangular weighting: a soft smear rather than a boxy double-image.
        let w = 1.0 - abs(t);
        let s = textureSample(tex, samp, vec2<f32>(uv.x + t * u.bleed, uv.y));
        chroma += to_ycbcr(s.rgb).yz * w;
        total += w;
    }
    var ycc = to_ycbcr(base.rgb);
    ycc = vec3<f32>(ycc.x, chroma / max(total, 1e-5));

    // Grain rides on luma only - tape noise is monochrome.
    ycc.x += (hash21(in.uv * 1024.0 + u.seed) - 0.5) * u.grain;

    return vec4<f32>(clamp(to_rgb(ycc), vec3<f32>(0.0), vec3<f32>(1.0)), base.a);
}
