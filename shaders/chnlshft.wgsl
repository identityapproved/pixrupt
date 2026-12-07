// SPDX-License-Identifier: GPL-3.0-or-later

// rgb_shift — channel shift: each channel sampled at its own UV offset.
// mode 0 = RGB (shift primaries); mode 1 = CMY (shift secondaries).

struct Uniforms {
    r_offset: vec2<f32>,
    g_offset: vec2<f32>,
    b_offset: vec2<f32>,
    strength: f32,
    cycle: f32,
    mode: f32,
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
    let a = textureSample(tex, samp, in.uv).a;
    let s0 = sample_at(in.uv, u.r_offset);
    let s1 = sample_at(in.uv, u.g_offset);
    let s2 = sample_at(in.uv, u.b_offset);
    if (u.mode < 0.5) {
        // RGB: each primary taken from its own shifted sample.
        return vec4<f32>(s0.r, s1.g, s2.b, a);
    }
    // CMY: offsets drive the secondaries — s0=cyan, s1=magenta, s2=yellow.
    // Each primary blends the two secondaries it belongs to: R from M+Y,
    // G from C+Y, B from C+M.
    let r = (s1.r + s2.r) * 0.5;
    let g = (s0.g + s2.g) * 0.5;
    let b = (s0.b + s1.b) * 0.5;
    return vec4<f32>(r, g, b, a);
}
