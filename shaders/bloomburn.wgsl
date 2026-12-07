// SPDX-License-Identifier: GPL-3.0-or-later

// bloom_burn — bloom/burn: highlights above a luma threshold bleed outward as a
// soft glow (two rings of taps around each pixel), then the whole result is
// pushed toward overexposure and oversaturation — a burned-in CRT look.
// Painted through a mask, it torches just the strokes.

struct Uniforms {
    threshold: f32,
    radius: f32,
    bloom: f32,
    burn: f32,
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

const LUMA: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);
const TAU: f32 = 6.28318530718;

// One tap's contribution to the glow: only what exceeds the threshold,
// renormalized so lowering the threshold doesn't dim the glow.
fn highlight(uv: vec2<f32>) -> vec3<f32> {
    let c = textureSample(tex, samp, uv).rgb;
    return max(c - vec3<f32>(u.threshold), vec3<f32>(0.0)) / max(1.0 - u.threshold, 1e-3);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let base = textureSample(tex, samp, in.uv);
    // Radius is in UV-x units; stretch the y offset by the aspect ratio so the
    // glow stays circular in pixels on non-square images.
    let dims = vec2<f32>(textureDimensions(tex));
    let iso = vec2<f32>(1.0, dims.x / max(dims.y, 1.0));
    var glow = vec3<f32>(0.0);
    // Two rings of 8 taps, the inner ring rotated half a step to fill the gaps.
    for (var i = 0u; i < 8u; i++) {
        let a = (f32(i) / 8.0) * TAU;
        let dir = vec2<f32>(cos(a), sin(a)) * iso;
        glow += highlight(in.uv + dir * u.radius);
        let b = a + TAU / 16.0;
        let dir2 = vec2<f32>(cos(b), sin(b)) * iso;
        glow += highlight(in.uv + dir2 * u.radius * 0.5);
    }
    glow /= 16.0;
    var col = base.rgb + glow * u.bloom;
    // Burn: overexpose, then push saturation past neutral.
    col *= 1.0 + u.burn * 0.5;
    let l = dot(col, LUMA);
    col = mix(vec3<f32>(l), col, 1.0 + u.burn);
    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), base.a);
}
