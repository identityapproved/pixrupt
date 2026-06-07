// SPDX-License-Identifier: GPL-3.0-or-later

use bytemuck::{Pod, Zeroable};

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
