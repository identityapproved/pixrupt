// SPDX-License-Identifier: GPL-3.0-or-later

// gr41n - film/tape grain: seeded hash noise blended over the image. Grain is
// quantized to a cell size (so it can be clumpy rather than always 1-pixel),
// optionally per-channel instead of monochrome, and blended in one of three
// modes - add is flat, overlay keeps the extremes, soft-light is the gentlest.

struct Uniforms {
    // Blend strength, 0 = untouched.
    amount: f32,
    // Grain cell size in pixels. 1 = per-pixel; larger clumps it.
    size: f32,
    // 0.0 = monochrome (one value for RGB), 1.0 = independent per channel.
    mono: f32,
    // Blend mode: 0.0 overlay, 1.0 soft light, 2.0 add.
    blend: f32,
    seed: f32,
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

fn hash31(p: vec3<f32>) -> f32 {
    var p3 = fract(p * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return fract((p3.x + p3.y) * p3.z);
}

fn overlay(base: f32, blend: f32) -> f32 {
    if (base < 0.5) {
        return 2.0 * base * blend;
    }
    return 1.0 - 2.0 * (1.0 - base) * (1.0 - blend);
}

// Pegtop's soft light - one expression, no branch, close enough to the
// Photoshop curve for grain.
fn soft_light(base: f32, blend: f32) -> f32 {
    return (1.0 - 2.0 * blend) * base * base + 2.0 * blend * base;
}

fn apply_blend(base: f32, n: f32) -> f32 {
    if (u.blend < 0.5) {
        return overlay(base, n);
    }
    if (u.blend < 1.5) {
        return soft_light(base, n);
    }
    // Add: noise centred on zero so it darkens as much as it lightens.
    return base + (n - 0.5);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let c = textureSample(tex, samp, in.uv);
    // Hash on pixel cells, not UV, so grain size is resolution-independent.
    let px = in.uv * vec2<f32>(textureDimensions(tex));
    let cell = floor(px / max(u.size, 1.0));

    let n0 = hash31(vec3<f32>(cell, u.seed));
    var n = vec3<f32>(n0);
    if (u.mono >= 0.5) {
        n = vec3<f32>(
            n0,
            hash31(vec3<f32>(cell, u.seed + 19.0)),
            hash31(vec3<f32>(cell, u.seed + 47.0)),
        );
    }

    let grained = vec3<f32>(
        apply_blend(c.r, n.r),
        apply_blend(c.g, n.g),
        apply_blend(c.b, n.b),
    );
    let out = mix(c.rgb, grained, u.amount);
    return vec4<f32>(clamp(out, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
