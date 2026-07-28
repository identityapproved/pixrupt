// SPDX-License-Identifier: GPL-3.0-or-later

// m0blur - directional motion blur: average N samples along a line at a given
// angle. `fade` slides the smear from symmetric (a camera shake, equal weight
// either side of the pixel) to a one-sided trail (a moving object leaving a
// streak behind it), which is the difference between "blurry" and "moving".

struct Uniforms {
    // Blur direction in radians.
    angle: f32,
    // Line length in UV units.
    distance: f32,
    // 0.0 = symmetric blur, 1.0 = one-sided decaying trail.
    fade: f32,
    _p0: f32,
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

const TAPS: i32 = 16;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // Aspect-correct the direction so a 45-degree blur reads as 45 degrees on
    // screen rather than being squashed by a non-square image.
    let dims = vec2<f32>(textureDimensions(tex));
    let iso = vec2<f32>(1.0, dims.x / max(dims.y, 1.0));
    let dir = vec2<f32>(cos(u.angle), sin(u.angle)) * iso;

    // Span endpoints: [-0.5, 0.5] when symmetric, [-1, 0] when fully trailed.
    let lo = mix(-0.5, -1.0, u.fade);
    let hi = mix(0.5, 0.0, u.fade);

    var acc = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = 0; i < TAPS; i++) {
        let t = f32(i) / f32(TAPS - 1);
        // Weight is flat when symmetric, ramping to the pixel when trailed.
        let w = mix(1.0, t, u.fade);
        acc += textureSample(tex, samp, in.uv + dir * mix(lo, hi, t) * u.distance) * w;
        total += w;
    }
    return acc / max(total, 1e-5);
}
