// SPDX-License-Identifier: GPL-3.0-or-later

// posterize — palette quantize / mosaic: pixelate to an n-cell grid, then quantize
// each colour channel to `levels` discrete steps. The pixelation gives the
// mosaic blocks; the level reduction gives the limited-palette / posterized
// look. Unit-space grid, square cells in UV (matches pixelate / block_shift).

struct Uniforms {
    cells: f32,
    levels: f32,
    _pad: vec2<f32>,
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
    let uv = (floor(in.uv * n) + 0.5) / n;
    let c = textureSample(tex, samp, uv);
    // Quantize each channel to `levels` evenly-spaced values across [0,1].
    let l = max(u.levels, 2.0);
    let rgb = round(c.rgb * (l - 1.0)) / (l - 1.0);
    return vec4<f32>(rgb, c.a);
}
