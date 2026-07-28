// SPDX-License-Identifier: GPL-3.0-or-later

// 1ntrf3rns - moire: a rotatable frequency grid (cos * cos) beaten against the
// image. Rotation is the point - an axis-aligned grid just looks like a screen
// door, while an angled one interferes with whatever structure the image
// already has and produces the shimmering bands moire is named for.

struct Uniforms {
    // Grid frequency along each axis, in cycles across the image.
    freq_x: f32,
    freq_y: f32,
    // Grid rotation in radians.
    angle: f32,
    // Mix strength, 0 = untouched.
    amount: f32,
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

const TAU: f32 = 6.28318530718;

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);

    // Rotate about the image centre so turning the grid doesn't slide it.
    let p = in.uv - vec2<f32>(0.5);
    let s = sin(u.angle);
    let co = cos(u.angle);
    let r = vec2<f32>(p.x * co - p.y * s, p.x * s + p.y * co);

    // Product of two cosines: the classic interference grid, in -1..1.
    let grid = cos(r.x * u.freq_x * TAU) * cos(r.y * u.freq_y * TAU);

    // Modulate rather than overwrite, so the image stays readable through it.
    let out = c.rgb * (1.0 + grid * u.amount);
    return vec4<f32>(clamp(out, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
