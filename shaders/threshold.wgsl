// SPDX-License-Identifier: GPL-3.0-or-later

// threshold — threshold: 1-bit luma cut. Compute Rec.601 luma and hard-cut to
// black or white at `cutoff`; every fragment becomes pure black or white.

struct Uniforms {
    cutoff: f32,
    // Three scalar pads (not a vec3) so the block stays byte-identical to the
    // Rust `ThresholdUniforms { cutoff, _pad: [f32; 3] }`.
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
    let c = textureSample(tex, samp, in.uv);
    let luma = dot(c.rgb, vec3<f32>(0.299, 0.587, 0.114));
    let bit = step(u.cutoff, luma);
    return vec4<f32>(vec3<f32>(bit), c.a);
}
