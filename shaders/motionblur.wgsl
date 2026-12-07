// SPDX-License-Identifier: GPL-3.0-or-later

// motion_blur - directional motion blur: average N samples along a line at a given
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
    // Tap count. This is the cost knob: every tap is a texture sample per
    // pixel, and the taps are spread far apart, so they miss the texture
    // cache. Fewer taps are cheaper but band into visible ghost copies once
    // `distance` is large - which is a usable look in its own right.
    samples: f32,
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
    // No displacement means no blur: skip the whole tap loop rather than
    // sampling the same texel N times.
    if (u.distance <= 1e-5) {
        return textureSample(tex, samp, in.uv);
    }
    let taps = i32(clamp(u.samples, 2.0, 64.0));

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
    for (var i = 0; i < taps; i++) {
        let t = f32(i) / f32(taps - 1);
        // Weight is flat when symmetric, ramping to the pixel when trailed.
        let w = mix(1.0, t, u.fade);
        acc += textureSample(tex, samp, in.uv + dir * mix(lo, hi, t) * u.distance) * w;
        total += w;
    }
    return acc / max(total, 1e-5);
}
