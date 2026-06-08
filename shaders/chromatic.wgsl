// SPDX-License-Identifier: GPL-3.0-or-later

struct Uniforms {
    offset: vec2<f32>,
    strength: f32,
    _pad: f32,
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
    // Fullscreen triangle (3 verts, no vertex buffer).
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VsOut;
    let xy = p[vi];
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    // Clip space -> UV, flip Y so the image is upright.
    out.uv = vec2<f32>((xy.x + 1.0) * 0.5, 1.0 - (xy.y + 1.0) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = u.offset * u.strength;
    // No coordinate clamp: the sampler uses Repeat address mode, so shifted
    // samples wrap around the image (cyclic glitch) instead of smearing the
    // edge. This is what lets the drag offset go arbitrarily far.
    let r = textureSample(tex, samp, in.uv + d).r;
    let g = textureSample(tex, samp, in.uv).g;
    let b = textureSample(tex, samp, in.uv - d).b;
    let a = textureSample(tex, samp, in.uv).a;
    return vec4<f32>(r, g, b, a);
}
