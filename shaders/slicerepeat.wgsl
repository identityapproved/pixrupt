// SPDX-License-Identifier: GPL-3.0-or-later

// slice_repeat — slice repeat: freeze a 1-pixel slice (a column or row at
// `position`) and stretch it across the span `position .. position + extent`,
// like a window smearing while it drags. The rest of the image is untouched,
// so the far edge of the span is a hard glitch cut.

struct Uniforms {
    // 0.0 = vertical slice (column, stretches horizontally),
    // 1.0 = horizontal slice (row, stretches vertically).
    axis: f32,
    position: f32,
    // Signed span: positive stretches right/down, negative left/up.
    extent: f32,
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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let lo = min(u.position, u.position + u.extent);
    let hi = max(u.position, u.position + u.extent);
    var uv = in.uv;
    if (u.axis < 0.5) {
        if (uv.x >= lo && uv.x <= hi) {
            uv.x = u.position;
        }
    } else {
        if (uv.y >= lo && uv.y <= hi) {
            uv.y = u.position;
        }
    }
    return textureSample(tex, samp, uv);
}
