// SPDX-License-Identifier: GPL-3.0-or-later

// smear - directional smear: drag the image along a direction, a little per
// pass, mixing the dragged copy back over the current one. The stack runs this
// shader `passes` times (see `Effect::passes`), each pass reading the previous
// pass's output, so the trail compounds - which is what a single-pass blur
// cannot do: pixels keep getting re-dragged, so colour bleeds along the whole
// path instead of averaging over a fixed window.
//
// `decay` is how much of each pass is the dragged copy: low values leave a
// short greasy trail, high values stretch colour across the frame. `gray`
// desaturates as the trail travels, so old smear reads as washed-out ghosting
// rather than saturated colour.

struct Uniforms {
    // Smear direction in radians.
    angle: f32,
    // Displacement per pass, in UV.
    step: f32,
    // How much of each pass is the dragged copy, 0..1.
    decay: f32,
    // Desaturation applied to the dragged copy, 0..1.
    gray: f32,
    // Iteration count. Read by the renderer, not used in the shader - each
    // invocation only knows about one pass.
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

const LUMA: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    // Aspect-correct so the smear angle reads true on non-square images.
    let dims = vec2<f32>(textureDimensions(tex));
    let iso = vec2<f32>(1.0, dims.x / max(dims.y, 1.0));
    let dir = vec2<f32>(cos(u.angle), sin(u.angle)) * iso;

    let here = textureSample(tex, samp, in.uv);
    var dragged = textureSample(tex, samp, in.uv - dir * u.step);
    let l = dot(dragged.rgb, LUMA);
    let faded = mix(dragged.rgb, vec3<f32>(l), u.gray);

    return vec4<f32>(mix(here.rgb, faded, u.decay), here.a);
}
