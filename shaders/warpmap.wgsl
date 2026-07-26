// SPDX-License-Identifier: GPL-3.0-or-later

// w4rpm4p — painted warp: the entry's brush-painted R8 map is a height field,
// and pixels displace along its gradient. Positive strength pulls the image
// toward the painted ridges (pinch), negative pushes it away (bulge); flat
// regions — painted or not — stay put, so the warp lives at stroke edges and
// accumulates as strokes pile up. An unpainted map is all zero: passthrough.

struct Uniforms {
    // Peak displacement in UV units at a full-range (0 -> 1) height edge.
    strength: f32,
    // Gradient tap spacing in UV units: how wide an edge the warp feels.
    spread: f32,
    _p0: f32,
    _p1: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var map_tex: texture_2d<f32>;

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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let e = max(u.spread, 1e-3);
    let hx1 = textureSample(map_tex, samp, in.uv + vec2<f32>(e, 0.0)).r;
    let hx0 = textureSample(map_tex, samp, in.uv - vec2<f32>(e, 0.0)).r;
    let hy1 = textureSample(map_tex, samp, in.uv + vec2<f32>(0.0, e)).r;
    let hy0 = textureSample(map_tex, samp, in.uv - vec2<f32>(0.0, e)).r;
    // Height difference across each tap pair, in -1..1: the paint's slope.
    // Displacement is bounded by |strength| * 0.5 no matter how hard the edge.
    let slope = vec2<f32>(hx1 - hx0, hy1 - hy0) * 0.5;
    return textureSample(tex, samp, in.uv - slope * u.strength);
}
