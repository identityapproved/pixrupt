// SPDX-License-Identifier: GPL-3.0-or-later

// pixel_sort - pixel sort, the real thing: find runs of contiguous pixels whose key
// (luma / saturation / hue) sits on the chosen side of a threshold, and sort
// every run by that key regardless of how long it is. Long runs are the point -
// they are what produce the smooth banded smears the effect is known for.
//
// The sort is a 256-bucket counting sort, not a comparison sort, which is what
// makes unbounded run lengths affordable: cost is O(n) in the run length rather
// than O(n^2), so a run spanning the whole line costs the same per pixel as a
// short one. Keys are all normalized to 0..1 and derive from 8-bit colour, so
// 256 buckets is effectively exact; within a bucket the original order is kept,
// making the sort stable.
//
// One invocation per line (a row, or a column when the axis is vertical). The
// scratch buffer holds only the sort key per pixel: the slice is never
// permuted - the scatter reads it in source order and writes each pixel
// straight to its sorted destination - so slot k always describes pixel k, and
// its colour can be re-read from the input rather than carried along. That
// keeps colour at the input's full precision all the way to the store instead
// of round-tripping it through 8 bits.
//
// See `micro_sort` for the opposite behaviour: sort only short runs and pass long
// ones through, which speckles rather than smears.

struct Uniforms {
    // 0.0 = sort along rows, 1.0 = sort along columns.
    axis: f32,
    // Sort key: 0.0 luma, 1.0 saturation, 2.0 hue.
    key: f32,
    // Which side of the threshold forms a run: 0.0 = brighter/greater,
    // 1.0 = darker/less.
    mode: f32,
    threshold: f32,
    // Runs shorter than this are left alone - this is the knob that keeps
    // image noise from turning into speckle. There is deliberately no upper
    // bound: unbounded runs are the effect.
    min_run: f32,
    // 1.0 reverses the sort direction.
    reverse: f32,
    _p0: f32,
    _p1: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var out_tex: texture_storage_2d<rgba16float, write>;
// Scratch: one bitcast key per pixel. Each invocation owns the contiguous
// slice for its own line, so no synchronization is needed.
@group(0) @binding(3) var<storage, read_write> scratch: array<u32>;

const LUMA: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);
const BUCKETS: i32 = 256;

// Keys run 0..1. Note the input texture is sRGB, so `textureLoad` hands us
// *linear* values and every key is computed in linear space - a threshold reads
// darker than the same number would in sRGB.
fn key_of(c: vec3<f32>) -> f32 {
    let hi = max(c.r, max(c.g, c.b));
    let lo = min(c.r, min(c.g, c.b));
    let d = hi - lo;
    if (u.key < 0.5) {
        return dot(c, LUMA);
    }
    if (u.key < 1.5) {
        // Saturation (HSV): 0 for gray, 1 for a fully saturated hue.
        return select(d / max(hi, 1e-5), 0.0, hi <= 0.0);
    }
    // Hue, normalized to 0..1. Flat gray has no hue; park it at 0.
    if (d <= 1e-5) {
        return 0.0;
    }
    var h = 0.0;
    if (hi == c.r) {
        h = (c.g - c.b) / d;
    } else if (hi == c.g) {
        h = 2.0 + (c.b - c.r) / d;
    } else {
        h = 4.0 + (c.r - c.g) / d;
    }
    return fract(h / 6.0);
}

// Pixel at position `i` along the sort axis, on line `line`.
fn at(i: i32, line: i32) -> vec2<i32> {
    if (u.axis < 0.5) {
        return vec2<i32>(i, line);
    }
    return vec2<i32>(line, i);
}

// Whether a key sits on the selected side of the threshold.
fn in_run(k: f32) -> bool {
    if (u.mode < 0.5) {
        return k >= u.threshold;
    }
    return k <= u.threshold;
}

// Bucket for a key, honouring the reverse flag by mirroring the index.
fn bucket_of(k: f32) -> i32 {
    let b = clamp(i32(k * f32(BUCKETS)), 0, BUCKETS - 1);
    if (u.reverse >= 0.5) {
        return BUCKETS - 1 - b;
    }
    return b;
}

@compute @workgroup_size(64, 1, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<i32>(textureDimensions(tex));
    let line = i32(gid.x);
    // Rows: one invocation per row, each `dims.x` long. Columns: the reverse.
    var lines = dims.y;
    var len = dims.x;
    if (u.axis >= 0.5) {
        lines = dims.x;
        len = dims.y;
    }
    if (line >= lines) {
        return;
    }
    // Slices are `len` apart, so they tile the `width * height` buffer exactly
    // for either axis.
    let base = u32(line * len);

    // Key the line once, so neither the run walk nor the sort re-derives it.
    for (var i = 0; i < len; i++) {
        let c = textureLoad(tex, at(i, line), 0);
        scratch[base + u32(i)] = bitcast<u32>(key_of(c.rgb));
    }

    var counts: array<u32, 256>;
    let shortest = i32(max(u.min_run, 2.0));
    var i = 0;
    while (i < len) {
        if (!in_run(bitcast<f32>(scratch[base + u32(i)]))) {
            textureStore(out_tex, at(i, line), textureLoad(tex, at(i, line), 0));
            i += 1;
            continue;
        }
        // Extend to the end of the run. No cap: length is the effect.
        var j = i;
        while (j + 1 < len && in_run(bitcast<f32>(scratch[base + u32(j + 1)]))) {
            j += 1;
        }

        if (j - i + 1 < shortest) {
            // Too short to be interesting; emit it untouched.
            for (var k = i; k <= j; k++) {
                textureStore(out_tex, at(k, line), textureLoad(tex, at(k, line), 0));
            }
            i = j + 1;
            continue;
        }

        // Counting sort: histogram, exclusive prefix sum, then a stable
        // scatter straight into the output texture.
        for (var b = 0; b < BUCKETS; b++) {
            counts[b] = 0u;
        }
        for (var k = i; k <= j; k++) {
            let b = bucket_of(bitcast<f32>(scratch[base + u32(k)]));
            counts[b] += 1u;
        }
        var acc = 0u;
        for (var b = 0; b < BUCKETS; b++) {
            let c = counts[b];
            counts[b] = acc;
            acc += c;
        }
        for (var k = i; k <= j; k++) {
            let b = bucket_of(bitcast<f32>(scratch[base + u32(k)]));
            let dst = i + i32(counts[b]);
            counts[b] += 1u;
            textureStore(out_tex, at(dst, line), textureLoad(tex, at(k, line), 0));
        }
        i = j + 1;
    }
}
