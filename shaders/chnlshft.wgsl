// SPDX-License-Identifier: GPL-3.0-or-later

// chnl$hft — channel shift: each RGB channel sampled at its own UV offset.

struct Uniforms {
    r_offset: vec2<f32>,
    g_offset: vec2<f32>,
    b_offset: vec2<f32>,
    strength: f32,
    cycle: f32,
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

// Sample one channel at a shifted coord. With cycling off the coord is clamped
// to [0,1] (edge held); on, the Repeat sampler wraps it (cyclic glitch).
fn sample_at(uv: vec2<f32>, off: vec2<f32>) -> vec4<f32> {
    var c = uv + off * u.strength;
    if (u.cycle < 0.5) {
        c = clamp(c, vec2<f32>(0.0), vec2<f32>(1.0));
    }
    return textureSample(tex, samp, c);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let r = sample_at(in.uv, u.r_offset).r;
    let g = sample_at(in.uv, u.g_offset).g;
    let b = sample_at(in.uv, u.b_offset).b;
    let a = textureSample(tex, samp, in.uv).a;
    return vec4<f32>(r, g, b, a);
}
