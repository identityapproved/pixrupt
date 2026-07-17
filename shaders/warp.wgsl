// SPDX-License-Identifier: GPL-3.0-or-later

// w4rp — radial warp: pinch or punch the image around a centre point. Fragments
// within `radius` of the centre are pulled toward it (strength > 0) or pushed
// out (strength < 0), with a linear falloff to zero at the radius edge. Distance
// is measured in image-square space (the x delta scaled by the aspect ratio) so
// the falloff is a true circle on non-square images, not an ellipse. The pull
// direction stays along the raw UV delta.

struct Uniforms {
    center: vec2<f32>,
    radius: f32,
    strength: f32,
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
    let d = in.uv - u.center;
    // Measure the radius in image-square units (scale x by aspect) so the
    // falloff is circular regardless of image proportions.
    let dims = vec2<f32>(textureDimensions(tex));
    let aspect = dims.x / max(dims.y, 1.0);
    let r = length(vec2<f32>(d.x * aspect, d.y));
    // Linear falloff: 1 at the centre, 0 at the radius edge and beyond.
    let fall = max(0.0, 1.0 - r / max(u.radius, 1e-4));
    // Displace along the raw UV delta (the aspect scaling was only for measuring
    // the falloff, not for moving samples).
    let uv = u.center + d * (1.0 - u.strength * fall);
    return textureSample(tex, samp, uv);
}
