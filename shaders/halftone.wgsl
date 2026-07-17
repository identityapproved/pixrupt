// SPDX-License-Identifier: GPL-3.0-or-later

// hlft — halftone: reprint the image as a grid of black ink dots on white, the
// dot area growing as the local tone darkens (classic newspaper screen). Each
// cell samples the source at its centre, converts to Rec.601 luma, and draws a
// filled disc whose radius tracks the ink coverage `sqrt(1 - luma)`.

struct Uniforms {
    cells: f32,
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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let n = max(u.cells, 1.0);
    let cell = floor(in.uv * n);
    let center = (cell + 0.5) / n;
    let c = textureSample(tex, samp, center);
    let luma = dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114));
    // Position within the cell, in cell units, centred on the dot.
    let local = in.uv * n - (cell + 0.5);
    let dist = length(local);
    // Darker tone -> larger ink disc. 0.5 fills the cell to its inscribed edge.
    let radius = sqrt(clamp(1.0 - luma, 0.0, 1.0)) * 0.5;
    let ink = step(dist, radius);
    return vec4<f32>(vec3<f32>(1.0 - ink), c.a);
}
