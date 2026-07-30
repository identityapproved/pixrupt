// SPDX-License-Identifier: GPL-3.0-or-later

// pxlsrt - pixel sort: find runs of contiguous pixels whose key (luma /
// saturation / hue) sits on the chosen side of a threshold, and sort each run
// by that key. The classic glitch-art smear.
//
// This is a compute effect, not a fragment one, because a fragment invocation
// can only write its own pixel while sorting moves a pixel to a position
// decided by its whole run.
//
// One invocation per *line* (a row, or a column when the axis is vertical).
// The line is copied once into this invocation's slice of the scratch buffer
// as (packed colour, key), runs are found in a single left-to-right walk and
// insertion-sorted in place, then the slice is written back to the output.
//
// The obvious alternative - one invocation per pixel, each finding its own run
// and computing its own rank - was what shipped first, and it is the reason
// this rewrite exists (ROADMAP v0.6.x): it costs about `3 * max_run` texture
// loads per pixel and re-does the same run's work once per member. Per line,
// each run is walked once and sorted once, and every pixel is read and written
// exactly once.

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
@group(0) @binding(2) var out_tex: texture_storage_2d<rgba8unorm, write>;
// Scratch: one (packed colour, bitcast key) pair per pixel. Each invocation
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

    // Read the line once, keeping the key alongside the colour so the sort
    // never re-derives it.
    for (var i = 0; i < len; i++) {
        let c = textureLoad(tex, at(i, line), 0);
        scratch[base + u32(i)] = vec2<u32>(pack4x8unorm(c), bitcast<u32>(key_of(c.rgb)));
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
        textureStore(out_tex, at(i, line), unpack4x8unorm(scratch[base + u32(i)].x));
    }
}
