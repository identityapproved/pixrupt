// SPDX-License-Identifier: GPL-3.0-or-later

// pxlsrt - pixel sort: find runs of contiguous pixels whose key (luma /
// saturation / hue) sits on the chosen side of a threshold, and sort each run
// by that key. The classic glitch-art smear.
//
// This is a compute effect, not a fragment one, because a fragment invocation
// can only write its own pixel while sorting moves a pixel to a position
// determined by the whole run. Each invocation handles one pixel: it walks its
// run, computes its own rank inside it, and *scatters* itself to
// `run_start + rank`. Ranks within a run are a permutation, so every
// destination is written exactly once and no scratch memory is needed.
//
// Run boundaries are threshold-based only, so every member of a run derives
// the same span. `max_run` bounds the walk (and drops over-long runs back to
// passthrough), which is what keeps the cost per pixel bounded.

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
    // alone too (and bound the per-pixel walk).
    min_run: f32,
    max_run: f32,
    // 1.0 reverses the sort direction.
    reverse: f32,
    _p0: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var out_tex: texture_storage_2d<rgba8unorm, write>;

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

fn key_at(i: i32, line: i32) -> f32 {
    return key_of(textureLoad(tex, at(i, line), 0).rgb);
}

// Whether position `i` belongs to a run (its key is on the selected side of
// the threshold).
fn in_run(i: i32, line: i32) -> bool {
    let k = key_at(i, line);
    if (u.mode < 0.5) {
        return k >= u.threshold;
    }
    return k <= u.threshold;
}

@compute @workgroup_size(8, 8, 1)
fn cs_main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dims = vec2<i32>(textureDimensions(tex));
    let pos = vec2<i32>(gid.xy);
    if (pos.x >= dims.x || pos.y >= dims.y) {
        return;
    }
    let color = textureLoad(tex, pos, 0);

    // Coordinates along / across the sort axis.
    var i = pos.x;
    var line = pos.y;
    var len = dims.x;
    if (u.axis >= 0.5) {
        i = pos.y;
        line = pos.x;
        len = dims.y;
    }

    let cap = i32(clamp(u.max_run, 2.0, 4096.0));
    if (!in_run(i, line)) {
        textureStore(out_tex, pos, color);
        return;
    }

    // Walk to both ends of the run, giving up (passthrough) once it is longer
    // than the cap — that bound is what keeps this shader affordable.
    var lo = i;
    while (lo > 0 && in_run(lo - 1, line)) {
        lo -= 1;
        if (i - lo > cap) {
            textureStore(out_tex, pos, color);
            return;
        }
    }
    var hi = i;
    while (hi < len - 1 && in_run(hi + 1, line)) {
        hi += 1;
        if (hi - lo > cap) {
            textureStore(out_tex, pos, color);
            return;
        }
    }

    let run_len = hi - lo + 1;
    if (run_len < i32(max(u.min_run, 2.0))) {
        textureStore(out_tex, pos, color);
        return;
    }

    // Rank = how many run members sort before this pixel. Ties break on
    // position, so ranks are unique and the scatter is a permutation.
    let mine = key_at(i, line);
    var rank = 0;
    for (var j = lo; j <= hi; j++) {
        if (j == i) {
            continue;
        }
        let k = key_at(j, line);
        var before = k < mine || (k == mine && j < i);
        if (u.reverse >= 0.5) {
            before = k > mine || (k == mine && j < i);
        }
        if (before) {
            rank += 1;
        }
    }
    textureStore(out_tex, at(lo + rank, line), color);
}
