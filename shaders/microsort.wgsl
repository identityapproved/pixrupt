// SPDX-License-Identifier: GPL-3.0-or-later

// micro_sort - micro sort: sort only *short* runs of pixels, leaving long ones
// alone. Runs are spans of contiguous pixels whose key (luma / saturation /
// hue) sits on the chosen side of a threshold; anything longer than `max_run`
// is passed through untouched.
//
// That inversion is the whole character of this effect. Because the long spans
// survive and only the small ones are scrambled, the result reads as a fine
// speckle / dithered grain that follows the image's detail, not as the long
// smears of a true pixel sort - for those, use `pixel_sort`, which sorts runs of
// any length. This shader started life as pixrupt's pixel sort and was split
// off once it became clear the two looks are different effects.
//
// One invocation per line (a row, or a column when the axis is vertical). The
// line is keyed once into this invocation's slice of the scratch buffer as
// (source index, key), runs are found in a single left-to-right walk and
// insertion-sorted in place, then the slice is written back. Each run is
// walked and sorted once, and each pixel written once.
//
// The slice carries the *index* of the pixel it came from, not its colour, so
// the write-back re-reads the texel it names and colour never round-trips
// through a packed 8-bit form. The sort permutes the slice, which is why the
// index has to travel with the key at all - `pixel_sort` never permutes its
// scratch and so stores the bare key.

struct Uniforms {
    // 0.0 = sort along rows, 1.0 = sort along columns.
    axis: f32,
    // Sort key: 0.0 luma, 1.0 saturation, 2.0 hue.
    key: f32,
    // Which side of the threshold forms a run: 0.0 = brighter/greater,
    // 1.0 = darker/less.
    mode: f32,
    threshold: f32,
    // Runs shorter than this are left alone; runs longer than this are left
    // alone too.
    min_run: f32,
    max_run: f32,
    // 1.0 reverses the sort direction.
    reverse: f32,
    _p0: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var out_tex: texture_storage_2d<rgba16float, write>;
// Scratch: one (source index, bitcast key) pair per pixel. Each invocation
// owns the contiguous slice for its own line, so no synchronization is needed.
@group(0) @binding(3) var<storage, read_write> scratch: array<vec2<u32>>;

const LUMA: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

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

// Stable insertion sort of `scratch[base+lo ..= base+hi]` by key. Stable, and
// ties keep their original order, which is what the per-pixel version's
// index tie-break did - so this produces the same permutation.
fn sort_range(base: u32, lo: i32, hi: i32) {
    for (var a = lo + 1; a <= hi; a++) {
        let v = scratch[base + u32(a)];
        let vk = bitcast<f32>(v.y);
        var b = a - 1;
        loop {
            if (b < lo) {
                break;
            }
            let w = scratch[base + u32(b)];
            let wk = bitcast<f32>(w.y);
            var shift = wk > vk;
            if (u.reverse >= 0.5) {
                shift = wk < vk;
            }
            if (!shift) {
                break;
            }
            scratch[base + u32(b + 1)] = w;
            b -= 1;
        }
        scratch[base + u32(b + 1)] = v;
    }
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
        scratch[base + u32(i)] = vec2<u32>(u32(i), bitcast<u32>(key_of(c.rgb)));
    }

    // Walk the line once, sorting each qualifying run in place.
    let cap = i32(clamp(u.max_run, 2.0, 4096.0));
    let shortest = i32(max(u.min_run, 2.0));
    var i = 0;
    while (i < len) {
        if (!in_run(bitcast<f32>(scratch[base + u32(i)].y))) {
            i += 1;
            continue;
        }
        var j = i;
        while (j + 1 < len && in_run(bitcast<f32>(scratch[base + u32(j + 1)].y))) {
            j += 1;
        }
        let n = j - i + 1;
        if (n >= shortest && n <= cap) {
            sort_range(base, i, j);
        }
        i = j + 1;
    }

    for (var i = 0; i < len; i++) {
        let src = i32(scratch[base + u32(i)].x);
        textureStore(out_tex, at(i, line), textureLoad(tex, at(src, line), 0));
    }
}
