// SPDX-License-Identifier: GPL-3.0-or-later

// block_shift — block displace: quantize UV to a block grid, hash each block to a
// pseudo-random direction, and offset that block's samples by hash *
// displacement. The Repeat sampler wraps offset coords, so no clamping.

struct Uniforms {
    blocks: f32,
    displacement: f32,
    seed: f32,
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

// 2D -> 2D hash in [0,1] (Dave Hoskins, hash22). Cheap, no texture lookup.
fn hash22(p: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.xx + p3.yz) * p3.zy);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let blocks = max(u.blocks, 1.0);
    // Block index this fragment falls in; hash it to a per-block offset.
    let cell = floor(in.uv * blocks);
    let h = hash22(cell + vec2<f32>(u.seed)) * 2.0 - 1.0;
    let uv = in.uv + h * u.displacement;
    return textureSample(tex, samp, uv);
}
