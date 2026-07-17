// SPDX-License-Identifier: GPL-3.0-or-later

// dthr — ordered dither: quantize each channel to `levels` steps, using a 4x4
// Bayer matrix as a per-pixel threshold so the quantization error is diffused
// into a stable crosshatch pattern rather than flat banding. The Bayer index
// comes from the screen-pixel coordinate (`@builtin(position)`), so the dot
// grid is device-pixel-locked, matching the classic look.

struct Uniforms {
    levels: f32,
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

// Normalized 4x4 Bayer matrix, centred on 0: values in (-0.5, 0.5).
fn bayer(px: vec2<i32>) -> f32 {
    var m = array<f32, 16>(
        0.0,  8.0,  2.0, 10.0,
        12.0, 4.0, 14.0,  6.0,
        3.0, 11.0,  1.0,  9.0,
        15.0, 7.0, 13.0,  5.0,
    );
    let ix = ((px.x % 4) + 4) % 4;
    let iy = ((px.y % 4) + 4) % 4;
    return (m[iy * 4 + ix] + 0.5) / 16.0 - 0.5;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);
    let n = max(u.levels, 2.0);
    let steps = n - 1.0;
    let t = bayer(vec2<i32>(i32(in.pos.x), i32(in.pos.y)));
    // Add the Bayer threshold before snapping to the nearest level.
    let q = floor(c.rgb * steps + 0.5 + t) / steps;
    return vec4<f32>(clamp(q, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
