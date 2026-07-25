// SPDX-License-Identifier: GPL-3.0-or-later

// Mask compose pass: out = mix(prev, effected, mask). Runs after a masked
// stack entry's effect pass, blending the effect's output back over its input
// by the painted R8 mask — 1.0 shows the effect, 0.0 keeps the source. Doing
// the masking as a generic compose keeps every effect shader mask-free: any
// effect (present or future) is maskable without touching its WGSL.

@group(0) @binding(0) var prev_tex: texture_2d<f32>;
@group(0) @binding(1) var eff_tex: texture_2d<f32>;
@group(0) @binding(2) var mask_tex: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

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
    let prev = textureSample(prev_tex, samp, in.uv);
    let eff = textureSample(eff_tex, samp, in.uv);
    let m = textureSample(mask_tex, samp, in.uv).r;
    return mix(prev, eff, m);
}
