// SPDX-License-Identifier: GPL-3.0-or-later

// hue_rotate — luminance-preserving hue rotation (SVG feColorMatrix coefficients).

struct Uniforms {
    angle: f32,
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
    let cs = cos(u.angle);
    let sn = sin(u.angle);
    let r = c.r * (0.213 + cs * 0.787 - sn * 0.213)
          + c.g * (0.715 - cs * 0.715 - sn * 0.715)
          + c.b * (0.072 - cs * 0.072 + sn * 0.928);
    let g = c.r * (0.213 - cs * 0.213 + sn * 0.143)
          + c.g * (0.715 + cs * 0.285 + sn * 0.140)
          + c.b * (0.072 - cs * 0.072 - sn * 0.283);
    let b = c.r * (0.213 - cs * 0.213 - sn * 0.787)
          + c.g * (0.715 - cs * 0.715 + sn * 0.715)
          + c.b * (0.072 + cs * 0.928 + sn * 0.072);
    return vec4<f32>(r, g, b, c.a);
}
