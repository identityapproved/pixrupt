// SPDX-License-Identifier: GPL-3.0-or-later

// w4v3 — sine wave distortion: displace UV along one axis by a sine of the
// perpendicular axis. axis 0 = shift x by sin(y); axis 1 = shift y by sin(x).
// The Repeat sampler wraps displaced coords, so no clamping is needed.

struct Uniforms {
    amplitude: f32,
    freq: f32,
    phase: f32,
    axis: f32,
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
    var uv = in.uv;
    if (u.axis < 0.5) {
        uv.x += sin(uv.y * u.freq + u.phase) * u.amplitude;
    } else {
        uv.y += sin(uv.x * u.freq + u.phase) * u.amplitude;
    }
    return textureSample(tex, samp, uv);
}
