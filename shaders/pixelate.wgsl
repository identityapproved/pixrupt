// SPDX-License-Identifier: GPL-3.0-or-later

// pixelate — pixelate: quantize UV to an n-cell grid and sample each cell's centre,
// collapsing every fragment in a cell to one colour. Unit-space grid, so cells
// are square in UV (rectangular on non-square images), matching block_shift.

struct Uniforms {
    cells: f32,
    // Three scalar pads (not a vec3, which would force 16-byte alignment and
    // push these to offset 16) so the block stays byte-identical to the Rust
    // `PixelateUniforms { cells, _pad: [f32; 3] }`.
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
    let n = max(u.cells, 1.0);
    // Sample the cell centre, not its corner, to avoid a half-cell bias.
    let uv = (floor(in.uv * n) + 0.5) / n;
    return textureSample(tex, samp, uv);
}
