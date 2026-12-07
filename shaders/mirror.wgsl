// SPDX-License-Identifier: GPL-3.0-or-later

// mirror — mirror / reflect: fold one side of the image across a line onto the
// other. `axis` picks the line orientation (0 = vertical line, mirror left↔
// right; 1 = horizontal line, mirror top↔bottom); `position` is where the line
// sits in [0,1]. Coords past the kept side are reflected; the Repeat sampler
// wraps anything that lands outside [0,1].

struct Uniforms {
    axis: f32,
    position: f32,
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
    var uv = in.uv;
    // Coordinate along the mirrored axis.
    var c = select(uv.x, uv.y, u.axis >= 0.5);
    // Reflect the far side back across the line.
    if (c > u.position) {
        c = 2.0 * u.position - c;
    }
    if (u.axis >= 0.5) {
        uv.y = c;
    } else {
        uv.x = c;
    }
    return textureSample(tex, samp, uv);
}
