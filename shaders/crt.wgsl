// SPDX-License-Identifier: GPL-3.0-or-later

// crt — scanlines: darken the image in horizontal bands to fake a CRT raster.
// `count` sets how many scanlines span the image height; `strength` how deep
// the dark bands cut (0 = off, 1 = bands reach black).

struct Uniforms {
    count: f32,
    strength: f32,
    _p0: f32,
    _p1: f32,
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
    let pi = 3.14159265;
    // Raster wave: 1.0 on the bright line, dipping toward 0 between lines.
    let wave = 0.5 + 0.5 * cos(in.uv.y * max(u.count, 1.0) * 2.0 * pi);
    let s = clamp(u.strength, 0.0, 1.0);
    let mask = mix(1.0, wave, s);
    return vec4<f32>(c.rgb * mask, c.a);
}
