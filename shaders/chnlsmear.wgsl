// SPDX-License-Identifier: GPL-3.0-or-later

// rgb_smear - channel smear: the same compounding drag as `smear`, but each
// channel travels a different distance, so the trail separates into colour
// instead of staying grey. Red drags furthest, green less, blue least (scaled
// by `spread`), which is why a white highlight leaves a rainbow wake rather
// than a smudge.
//
// Run over several passes by the stack (see `Effect::passes`); each pass reads
// the previous one, so the channel separation grows along the path instead of
// being a fixed offset like `rgb_shift`.

struct Uniforms {
    // Smear direction in radians.
    angle: f32,
    // Base displacement per pass, in UV (red channel travels this far).
    step: f32,
    // How much of each pass is the dragged copy, 0..1.
    decay: f32,
    // How far green and blue fall behind red, 0 = no separation.
    spread: f32,
    // Iteration count. Read by the renderer, not used in the shader.
    passes: f32,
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
    let dims = vec2<f32>(textureDimensions(tex));
    let iso = vec2<f32>(1.0, dims.x / max(dims.y, 1.0));
    let dir = vec2<f32>(cos(u.angle), sin(u.angle)) * iso;

    let here = textureSample(tex, samp, in.uv);
    // Per-channel distance: red full, green and blue progressively shorter as
    // `spread` rises.
    let scale = vec3<f32>(1.0, 1.0 - u.spread * 0.5, 1.0 - u.spread);
    let r = textureSample(tex, samp, in.uv - dir * u.step * scale.r).r;
    let g = textureSample(tex, samp, in.uv - dir * u.step * scale.g).g;
    let b = textureSample(tex, samp, in.uv - dir * u.step * scale.b).b;

    return vec4<f32>(mix(here.rgb, vec3<f32>(r, g, b), u.decay), here.a);
}
