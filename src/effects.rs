// SPDX-License-Identifier: GPL-3.0-or-later

use bytemuck::{Pod, Zeroable};

/// Effects whose parameters can be manipulated by dragging on the canvas
/// implement this. `du`/`dv` are normalized drag deltas in image space
/// (1.0 == one full image width / height), so behaviour is resolution- and
/// zoom-independent. This is the extension point for direct manipulation: each
/// new effect decides what a drag means for it (offset, center, angle, …); the
/// canvas code stays generic and just forwards the delta to the active effect.
pub trait CanvasDrag {
    fn drag(&mut self, du: f32, dv: f32);
}

/// Maximum magnitude of each chromatic offset component (UV space). Shared by
/// the sliders and the drag clamp so both agree on the range.
pub const CHROMATIC_OFFSET_LIMIT: f32 = 0.05;

/// Uniforms for the chromatic-aberration effect.
///
/// Layout must match the WGSL `Uniforms` struct exactly: two f32s of offset,
/// one f32 strength, one f32 of padding to reach 16-byte (vec4) alignment.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ChromaticUniforms {
    /// x/y RGB split offset in UV space (~0.0..0.05).
    pub offset: [f32; 2],
    /// Overall multiplier (0.0..1.0).
    pub strength: f32,
    /// Pad to 16 bytes.
    pub _pad: f32,
}

impl Default for ChromaticUniforms {
    fn default() -> Self {
        Self {
            offset: [0.005, 0.0],
            strength: 1.0,
            _pad: 0.0,
        }
    }
}

impl CanvasDrag for ChromaticUniforms {
    /// Dragging on the image pushes the RGB-split offset, clamped to
    /// [`CHROMATIC_OFFSET_LIMIT`] on each axis (same range as the sliders).
    fn drag(&mut self, du: f32, dv: f32) {
        let lim = CHROMATIC_OFFSET_LIMIT;
        self.offset[0] = (self.offset[0] + du).clamp(-lim, lim);
        self.offset[1] = (self.offset[1] + dv).clamp(-lim, lim);
    }
}
