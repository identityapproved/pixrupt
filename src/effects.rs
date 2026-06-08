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

/// Half-range of each chromatic offset slider (UV space). The sampler repeats
/// with period 1.0, so every distinct split lives in `[-0.5, 0.5]`; the slider
/// spans exactly one period. Drag is not bounded by this — it wraps (see
/// [`wrap_unit`]).
pub const CHROMATIC_OFFSET_RANGE: f32 = 0.5;

/// Wrap a UV offset into `(-0.5, 0.5]` (period 1.0). Because the texture
/// sampler repeats, an offset and `offset + 1.0` are visually identical, so
/// wrapping lets a drag accumulate forever without a hard wall or float drift.
fn wrap_unit(v: f32) -> f32 {
    v - (v + 0.5).floor()
}

/// Uniforms for the chromatic-aberration effect.
///
/// Layout must match the WGSL `Uniforms` struct exactly: two f32s of offset,
/// one f32 strength, one f32 cycle flag — 16 bytes (vec4 alignment).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ChromaticUniforms {
    /// x/y RGB split offset in UV space.
    pub offset: [f32; 2],
    /// Overall multiplier (0.0..1.0).
    pub strength: f32,
    /// Cycle flag: `1.0` wraps samples past the edge (cyclic), `0.0` clamps to
    /// the edge (no wrap seam). Boolean carried as f32 for the uniform layout.
    pub cycle: f32,
}

impl Default for ChromaticUniforms {
    fn default() -> Self {
        Self {
            offset: [0.005, 0.0],
            strength: 1.0,
            // Cycling off by default: no wrapped edges unless the user opts in.
            cycle: 0.0,
        }
    }
}

impl CanvasDrag for ChromaticUniforms {
    /// Dragging on the image pushes the RGB-split offset. The offset wraps
    /// (period 1.0) rather than clamping, so the drag is effectively infinite
    /// and cycles through the image seamlessly.
    fn drag(&mut self, du: f32, dv: f32) {
        self.offset[0] = wrap_unit(self.offset[0] + du);
        self.offset[1] = wrap_unit(self.offset[1] + dv);
    }
}
