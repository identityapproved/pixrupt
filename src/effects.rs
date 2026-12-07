// SPDX-License-Identifier: GPL-3.0-or-later

//! Effect parameter structs, GPU uniform layouts, and the [`Effect`] dispatch
//! enum that ties them to the renderer and the UI.
//!
//! Each effect owns a `#[repr(C)]` + `bytemuck::Pod` uniform struct whose field
//! layout matches the `Uniforms` block of its WGSL shader exactly (pad to
//! 16-byte / vec4-friendly alignment). Adding an effect is mechanical: add the
//! struct here, a `shaders/<id>.wgsl` file, a variant to [`Effect`] /
//! [`EffectKind`], and wire the match arms. The renderer stays generic — it
//! builds one pipeline per [`EffectKind`] and writes whatever bytes the active
//! effect hands it.

use bytemuck::{Pod, Zeroable};
use eframe::egui;

/// Effects whose parameters can be manipulated by dragging on the canvas
/// implement this. `du`/`dv` are normalized drag deltas in image space
/// (1.0 == one full image width / height), so behaviour is resolution- and
/// zoom-independent. This is the extension point for direct manipulation: each
/// new effect decides what a drag means for it (offset, center, angle, …); the
/// canvas code stays generic and just forwards the delta to the active effect.
pub trait CanvasDrag {
    fn drag(&mut self, du: f32, dv: f32);
}

/// Half-range of each chromatic / channel-shift offset slider (UV space). The
/// sampler repeats with period 1.0, so every distinct split lives in
/// `[-0.5, 0.5]`; the slider spans exactly one period. Drag is not bounded by
/// this — it wraps (see [`wrap_unit`]).
pub const CHROMATIC_OFFSET_RANGE: f32 = 0.5;

/// Wrap a UV offset into `(-0.5, 0.5]` (period 1.0). Because the texture
/// sampler repeats, an offset and `offset + 1.0` are visually identical, so
/// wrapping lets a drag accumulate forever without a hard wall or float drift.
fn wrap_unit(v: f32) -> f32 {
    v - (v + 0.5).floor()
}

/// Tiny self-contained PRNG (xorshift64*) for the randomizer. Avoids pulling in
/// the `rand` crate for what is just "pick uniform values in a slider range".
/// Not cryptographic — fine for glitch parameters.
pub struct Rng(u64);

impl Rng {
    /// Seed the generator. Any non-zero seed works; a zero seed is nudged to 1
    /// (xorshift is stuck at 0).
    pub fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform `f32` in `[0, 1)` (24 random mantissa bits).
    pub fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Uniform `f32` in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }

    /// Random `0.0`/`1.0` flag (for the f32-encoded toggles).
    pub fn flag(&mut self) -> f32 {
        (self.next_u64() & 1) as f32
    }
}

// ---------------------------------------------------------------------------
// Per-effect uniform structs. Each maps 1:1 to a WGSL `Uniforms` block.
// ---------------------------------------------------------------------------

/// `none` — passthrough / no effect. No parameters; carries one vec4 of
/// padding so it shares the common 16-byte uniform shape (the shader ignores
/// it). This is the startup default, so the canvas shows the raw image.
#[repr(C)]
#[derive(Copy, Clone, Default, Pod, Zeroable)]
pub struct NoneUniforms {
    pub _pad: [f32; 4],
}

/// `chromatic` — chromatic aberration. 16 bytes (one vec4).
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

/// `rgb_shift` — channel shift: independent per-channel UV offset. 36 bytes.
/// vec2 fields are 8-byte aligned in WGSL; placing them at offsets 0/8/16
/// keeps the Rust `[f32; 2]` layout (4-byte align) byte-identical.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ChannelShiftUniforms {
    pub r_offset: [f32; 2],
    pub g_offset: [f32; 2],
    pub b_offset: [f32; 2],
    /// Overall multiplier (0.0..1.0).
    pub strength: f32,
    /// Cycle flag (see [`ChromaticUniforms::cycle`]).
    pub cycle: f32,
    /// Channel-pairing mode: `0.0` = RGB (the three offsets shift the primaries
    /// R/G/B), `1.0` = CMY (the offsets shift the secondaries cyan/magenta/
    /// yellow, and each primary blends the two secondaries it belongs to).
    /// Boolean carried as f32 for the uniform layout.
    pub mode: f32,
}

impl Default for ChannelShiftUniforms {
    fn default() -> Self {
        // A 3-way fan, not a symmetric R/B split: R goes right, G drops down,
        // B goes left. The non-zero *green* offset is what sets this apart from
        // chromatic aberration (which can only split R/B around a fixed green).
        Self {
            r_offset: [0.02, 0.0],
            g_offset: [0.0, 0.01],
            b_offset: [-0.02, 0.0],
            strength: 1.0,
            cycle: 0.0,
            mode: 0.0,
        }
    }
}

impl CanvasDrag for ChannelShiftUniforms {
    /// Drag fans all three channels out along the drag vector, each by a
    /// different amount: R follows fully, G follows perpendicular at half, B
    /// goes opposite. Because green moves too, a drag leaves a three-colour
    /// trail rather than chromatic's two-colour symmetric split. Each component
    /// wraps independently (period 1.0), so the drag is effectively infinite.
    fn drag(&mut self, du: f32, dv: f32) {
        self.r_offset[0] = wrap_unit(self.r_offset[0] + du);
        self.r_offset[1] = wrap_unit(self.r_offset[1] + dv);
        // Green tracks the perpendicular of the drag (half strength) so it
        // streaks across the R/B axis instead of along it.
        self.g_offset[0] = wrap_unit(self.g_offset[0] - dv * 0.5);
        self.g_offset[1] = wrap_unit(self.g_offset[1] + du * 0.5);
        self.b_offset[0] = wrap_unit(self.b_offset[0] - du);
        self.b_offset[1] = wrap_unit(self.b_offset[1] - dv);
    }
}

/// `invert` — invert. Single scalar + padding to one vec4 (16 bytes). The other
/// scalar color ops share this exact layout but keep distinct named types so
/// each effect's parameter reads clearly at the call site.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct InvertUniforms {
    /// Mix between source (0.0) and fully inverted (1.0).
    pub amount: f32,
    pub _pad: [f32; 3],
}

impl Default for InvertUniforms {
    fn default() -> Self {
        Self {
            amount: 1.0,
            _pad: [0.0; 3],
        }
    }
}

/// `grayscale` — grayscale (luma desaturate).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct GrayscaleUniforms {
    /// Mix between source (0.0) and full luma gray (1.0).
    pub amount: f32,
    pub _pad: [f32; 3],
}

impl Default for GrayscaleUniforms {
    fn default() -> Self {
        Self {
            amount: 1.0,
            _pad: [0.0; 3],
        }
    }
}

/// `hue_rotate` — hue rotate (luminance-preserving, radians).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct HueUniforms {
    /// Rotation angle in radians.
    pub angle: f32,
    pub _pad: [f32; 3],
}

impl Default for HueUniforms {
    fn default() -> Self {
        Self {
            angle: 0.0,
            _pad: [0.0; 3],
        }
    }
}

/// `saturation` — saturation scale.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct SaturationUniforms {
    /// 0.0 = grayscale, 1.0 = unchanged, >1.0 = boosted.
    pub sat: f32,
    pub _pad: [f32; 3],
}

impl Default for SaturationUniforms {
    fn default() -> Self {
        Self {
            sat: 1.0,
            _pad: [0.0; 3],
        }
    }
}

/// `brightness` — brightness (additive).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct BrightnessUniforms {
    /// Added to each channel, `[-1.0, 1.0]`.
    pub brightness: f32,
    pub _pad: [f32; 3],
}

impl Default for BrightnessUniforms {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            _pad: [0.0; 3],
        }
    }
}

/// `contrast` — contrast (expand/compress around mid-gray).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ContrastUniforms {
    /// 1.0 = unchanged, <1.0 flattens, >1.0 steepens.
    pub contrast: f32,
    pub _pad: [f32; 3],
}

impl Default for ContrastUniforms {
    fn default() -> Self {
        Self {
            contrast: 1.0,
            _pad: [0.0; 3],
        }
    }
}

/// `wave` — sine wave distortion. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct WaveUniforms {
    /// Peak UV displacement.
    pub amplitude: f32,
    /// Spatial frequency (waves across the image).
    pub freq: f32,
    /// Phase offset in radians (slides the wave along its axis).
    pub phase: f32,
    /// Axis flag: `0.0` shifts x by a sine of y; `1.0` shifts y by a sine of x.
    pub axis: f32,
}

impl Default for WaveUniforms {
    fn default() -> Self {
        Self {
            amplitude: 0.02,
            freq: 20.0,
            phase: 0.0,
            axis: 0.0,
        }
    }
}

/// `block_shift` — block displace. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct BlockDisplaceUniforms {
    /// Grid resolution: number of blocks across the image.
    pub blocks: f32,
    /// Peak per-block UV offset.
    pub displacement: f32,
    /// Hash seed; changing it reshuffles which blocks go where.
    pub seed: f32,
    pub _pad: f32,
}

impl Default for BlockDisplaceUniforms {
    fn default() -> Self {
        Self {
            blocks: 24.0,
            displacement: 0.02,
            seed: 0.0,
            _pad: 0.0,
        }
    }
}

/// `pixelate` — pixelate. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct PixelateUniforms {
    /// Grid resolution: number of cells across the image.
    pub cells: f32,
    pub _pad: [f32; 3],
}

impl Default for PixelateUniforms {
    fn default() -> Self {
        Self {
            cells: 64.0,
            _pad: [0.0; 3],
        }
    }
}

/// `posterize` — palette quantize / mosaic. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct PaletteUniforms {
    /// Grid resolution: number of mosaic cells across the image.
    pub cells: f32,
    /// Quantization steps per color channel (2 = 1-bit-ish, higher = subtler).
    pub levels: f32,
    pub _pad: [f32; 2],
}

impl Default for PaletteUniforms {
    fn default() -> Self {
        Self {
            cells: 64.0,
            levels: 6.0,
            _pad: [0.0; 2],
        }
    }
}

/// `mirror` — mirror / reflect across a line. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct MirrorUniforms {
    /// Line orientation: `0.0` = vertical (mirror left/right), `1.0` =
    /// horizontal (mirror top/bottom). Boolean carried as f32.
    pub axis: f32,
    /// Mirror-line position along the axis, in `[0, 1]`.
    pub position: f32,
    pub _pad: [f32; 2],
}

impl Default for MirrorUniforms {
    fn default() -> Self {
        Self {
            axis: 0.0,
            position: 0.5,
            _pad: [0.0; 2],
        }
    }
}

impl CanvasDrag for MirrorUniforms {
    /// Dragging slides the mirror line along its axis (x for a vertical line,
    /// y for a horizontal one), clamped to the image.
    fn drag(&mut self, du: f32, dv: f32) {
        let d = if self.axis >= 0.5 { dv } else { du };
        self.position = (self.position + d).clamp(0.0, 1.0);
    }
}

/// `warp` — radial warp around a point. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct WarpUniforms {
    /// Warp centre in UV space.
    pub center: [f32; 2],
    /// Falloff radius in UV space.
    pub radius: f32,
    /// Signed pull: `>0` pinches toward the centre, `<0` pushes outward.
    pub strength: f32,
}

impl Default for WarpUniforms {
    fn default() -> Self {
        Self {
            center: [0.5, 0.5],
            radius: 0.3,
            strength: 0.5,
        }
    }
}

impl CanvasDrag for WarpUniforms {
    /// Dragging moves the warp centre, clamped to the image.
    fn drag(&mut self, du: f32, dv: f32) {
        self.center[0] = (self.center[0] + du).clamp(0.0, 1.0);
        self.center[1] = (self.center[1] + dv).clamp(0.0, 1.0);
    }
}

/// `threshold` — threshold (1-bit luma cut). 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ThresholdUniforms {
    /// Luma level (0..1) below which a fragment goes black, above which white.
    pub cutoff: f32,
    pub _pad: [f32; 3],
}

impl Default for ThresholdUniforms {
    fn default() -> Self {
        Self {
            cutoff: 0.5,
            _pad: [0.0; 3],
        }
    }
}

/// `dither` — ordered (Bayer) dither. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct DitherUniforms {
    /// Dither grid resolution: number of cells across the image. Fewer cells =
    /// chunkier, more visible dither dots. Dithering happens per cell (not per
    /// device pixel), so the pattern is resolution-independent and stays coarse
    /// enough to read on large canvases.
    pub cells: f32,
    /// Quantization steps per channel (2 = 1-bit per channel / 8 colors).
    pub levels: f32,
    pub _pad: [f32; 2],
}

impl Default for DitherUniforms {
    fn default() -> Self {
        Self {
            cells: 128.0,
            levels: 3.0,
            _pad: [0.0; 2],
        }
    }
}

/// `crt` — scanlines / CRT raster. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct CrtUniforms {
    /// Number of scanlines spanning the image height.
    pub count: f32,
    /// Band depth: `0.0` off, `1.0` bands reach black.
    pub strength: f32,
    pub _pad: [f32; 2],
}

impl Default for CrtUniforms {
    fn default() -> Self {
        Self {
            count: 240.0,
            strength: 0.5,
            _pad: [0.0; 2],
        }
    }
}

/// `halftone` — halftone dot screen. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct HalftoneUniforms {
    /// Grid resolution: number of dot cells across the image.
    pub cells: f32,
    pub _pad: [f32; 3],
}

impl Default for HalftoneUniforms {
    fn default() -> Self {
        Self {
            cells: 80.0,
            _pad: [0.0; 3],
        }
    }
}

/// `bloom_burn` — bloom/burn. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct BloomBurnUniforms {
    /// Luma cutoff: only pixels brighter than this feed the glow.
    pub threshold: f32,
    /// Glow radius in UV units (1.0 = full image width).
    pub radius: f32,
    /// Glow strength added on top of the base image.
    pub bloom: f32,
    /// Overexposure + oversaturation push, `0.0` off.
    pub burn: f32,
}

impl Default for BloomBurnUniforms {
    fn default() -> Self {
        Self {
            threshold: 0.6,
            radius: 0.02,
            bloom: 0.8,
            burn: 0.25,
        }
    }
}

/// `slice_repeat` — slice repeat. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct SliceRepeatUniforms {
    /// `0.0` = vertical slice (a column, stretched horizontally), `1.0` =
    /// horizontal slice (a row, stretched vertically). f32-encoded choice.
    pub axis: f32,
    /// Where the frozen slice sits along the stretch axis (UV, 0..1).
    pub position: f32,
    /// Signed stretch span: the slice fills `position .. position + extent`.
    pub extent: f32,
    pub _pad: f32,
}

impl Default for SliceRepeatUniforms {
    fn default() -> Self {
        Self {
            axis: 0.0,
            position: 0.5,
            extent: 0.25,
            _pad: 0.0,
        }
    }
}

/// `distort` — painted warp map. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct WarpMapUniforms {
    /// Peak displacement in UV units at a full-range height edge. Signed:
    /// positive pulls the image toward painted ridges, negative pushes away.
    pub strength: f32,
    /// Gradient tap spacing in UV units (how wide an edge the warp feels).
    pub spread: f32,
    pub _pad: [f32; 2],
}

impl Default for WarpMapUniforms {
    fn default() -> Self {
        Self {
            strength: 0.2,
            spread: 0.02,
            _pad: [0.0; 2],
        }
    }
}

/// `pixel_sort` — true pixel sort: sorts runs of any length. 32 bytes (two vec4).
/// Deliberately has no `max_run`: unbounded runs are the effect, and the
/// shader's counting sort makes them cheap. See [`MicroSortUniforms`] for the
/// short-runs-only variant this was split from.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct PixelSortUniforms {
    /// `0.0` = sort along rows, `1.0` = along columns. f32-encoded choice.
    pub axis: f32,
    /// Sort key: `0.0` luma, `1.0` saturation, `2.0` hue.
    pub key: f32,
    /// Which side of the threshold forms a run: `0.0` brighter, `1.0` darker.
    pub mode: f32,
    /// Key cutoff separating run pixels from untouched ones.
    pub threshold: f32,
    /// Runs shorter than this stay put — the knob that stops image noise from
    /// turning into speckle.
    pub min_run: f32,
    /// `1.0` reverses the sort direction.
    pub reverse: f32,
    pub _pad: [f32; 2],
}

impl Default for PixelSortUniforms {
    fn default() -> Self {
        Self {
            axis: 0.0,
            key: 0.0,
            mode: 0.0,
            // Keys are computed on linear (sRGB-decoded) values, so this is
            // lower than sRGB intuition suggests: 0.25 linear is about 0.54
            // as displayed, which puts midtones in a run and gives the long
            // spans the effect is for. A highlights-only default would look
            // like almost nothing happened.
            threshold: 0.25,
            // High enough that photo noise is ignored and only real spans
            // sort — the difference between smears and speckle.
            min_run: 24.0,
            reverse: 0.0,
            _pad: [0.0; 2],
        }
    }
}

/// `smear` — directional smear. 32 bytes (two vec4). Iterative: see
/// [`Effect::passes`].
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct SmearUniforms {
    /// Smear direction in radians.
    pub angle: f32,
    /// Displacement per pass, in UV.
    pub step: f32,
    /// How much of each pass is the dragged copy.
    pub decay: f32,
    /// Desaturation applied to the dragged copy.
    pub gray: f32,
    /// Iteration count, read by the renderer (clamped to `MAX_PASSES`).
    pub passes: f32,
    pub _pad: [f32; 3],
}

impl Default for SmearUniforms {
    fn default() -> Self {
        Self {
            angle: 0.0,
            step: 0.006,
            decay: 0.6,
            gray: 0.2,
            passes: 6.0,
            _pad: [0.0; 3],
        }
    }
}

impl CanvasDrag for SmearUniforms {
    /// Dragging sets the smear direction from the drag vector, and its length
    /// from how far the pointer moved — so the trail follows the gesture.
    fn drag(&mut self, du: f32, dv: f32) {
        if du.abs() + dv.abs() > 1e-6 {
            self.angle = dv.atan2(du);
            self.step = (self.step + (du * du + dv * dv).sqrt() * 0.1).clamp(0.0, 0.05);
        }
    }
}

/// `rgb_smear` — per-channel directional smear. 32 bytes (two vec4). Iterative.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct ChannelSmearUniforms {
    /// Smear direction in radians.
    pub angle: f32,
    /// Base displacement per pass (red travels this far), in UV.
    pub step: f32,
    /// How much of each pass is the dragged copy.
    pub decay: f32,
    /// How far green and blue fall behind red.
    pub spread: f32,
    /// Iteration count, read by the renderer (clamped to `MAX_PASSES`).
    pub passes: f32,
    pub _pad: [f32; 3],
}

impl Default for ChannelSmearUniforms {
    fn default() -> Self {
        Self {
            angle: 0.0,
            step: 0.006,
            decay: 0.6,
            spread: 0.5,
            passes: 6.0,
            _pad: [0.0; 3],
        }
    }
}

impl CanvasDrag for ChannelSmearUniforms {
    /// Same gesture as [`SmearUniforms`]: direction and length from the drag.
    fn drag(&mut self, du: f32, dv: f32) {
        if du.abs() + dv.abs() > 1e-6 {
            self.angle = dv.atan2(du);
            self.step = (self.step + (du * du + dv * dv).sqrt() * 0.1).clamp(0.0, 0.05);
        }
    }
}

/// `tape` — analog tape. 32 bytes (two vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct TapeUniforms {
    /// Horizontal chroma smear half-width, in UV.
    pub bleed: f32,
    /// Per-scanline jitter amplitude, in UV.
    pub jitter: f32,
    /// Where the head-switch tear band sits (v, 0..1).
    pub tear_pos: f32,
    /// How far the tear band drags sideways, in UV.
    pub tear: f32,
    /// Luma noise amount.
    pub grain: f32,
    /// Hash seed for the jitter, grain and tracking-tear placement.
    pub seed: f32,
    /// Tracking tears on top of the fixed head-switch band.
    pub tears: f32,
    /// Height scale for those tears.
    pub tear_size: f32,
    /// `1.0` spaces the tracking tears evenly instead of hashing positions.
    pub even: f32,
    pub _pad: [f32; 3],
}

impl Default for TapeUniforms {
    fn default() -> Self {
        Self {
            bleed: 0.02,
            jitter: 0.004,
            tear_pos: 0.8,
            tear: 0.05,
            grain: 0.08,
            seed: 7.0,
            tears: 3.0,
            tear_size: 1.0,
            even: 0.0,
            _pad: [0.0; 3],
        }
    }
}

/// `grain` — film/tape grain. 32 bytes (two vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct GrainUniforms {
    /// Blend strength; `0.0` leaves the image untouched.
    pub amount: f32,
    /// Grain cell size in pixels (`1.0` = per-pixel, larger clumps it).
    pub size: f32,
    /// `0.0` monochrome grain, `1.0` independent per channel.
    pub mono: f32,
    /// Blend mode: `0.0` overlay, `1.0` soft light, `2.0` add.
    pub blend: f32,
    pub seed: f32,
    pub _pad: [f32; 3],
}

impl Default for GrainUniforms {
    fn default() -> Self {
        Self {
            amount: 0.4,
            size: 1.0,
            mono: 0.0,
            blend: 1.0,
            seed: 3.0,
            _pad: [0.0; 3],
        }
    }
}

/// `motion_blur` — directional motion blur. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct MotionBlurUniforms {
    /// Blur direction in radians.
    pub angle: f32,
    /// Line length in UV units.
    pub distance: f32,
    /// `0.0` symmetric blur, `1.0` one-sided decaying trail.
    pub fade: f32,
    /// Tap count, and the effect's cost knob: each tap is a widely-spaced
    /// texture sample, so this dominates the per-pixel cost.
    pub samples: f32,
}

impl Default for MotionBlurUniforms {
    fn default() -> Self {
        Self {
            angle: 0.0,
            distance: 0.03,
            fade: 0.0,
            samples: 8.0,
        }
    }
}

/// `moire` — moire interference grid. 16 bytes (one vec4).
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct InterferenceUniforms {
    /// Grid frequency in cycles across the image.
    pub freq_x: f32,
    pub freq_y: f32,
    /// Grid rotation in radians — what turns a screen door into moire.
    pub angle: f32,
    /// Mix strength.
    pub amount: f32,
}

impl Default for InterferenceUniforms {
    fn default() -> Self {
        Self {
            freq_x: 60.0,
            freq_y: 60.0,
            angle: 0.15,
            amount: 0.5,
        }
    }
}

/// `micro_sort` — micro sort. 32 bytes (two vec4). The first compute effect: see
/// `shaders/pixelsort.wgsl` for why sorting cannot be a fragment pass.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct MicroSortUniforms {
    /// `0.0` = sort along rows, `1.0` = along columns. f32-encoded choice.
    pub axis: f32,
    /// Sort key: `0.0` luma, `1.0` saturation, `2.0` hue.
    pub key: f32,
    /// Which side of the threshold forms a run: `0.0` brighter, `1.0` darker.
    pub mode: f32,
    /// Key cutoff separating run pixels from untouched ones.
    pub threshold: f32,
    /// Runs shorter than this stay put.
    pub min_run: f32,
    /// Runs longer than this stay put; also bounds the per-pixel walk, so it
    /// is the effect's cost knob.
    pub max_run: f32,
    /// `1.0` reverses the sort direction.
    pub reverse: f32,
    pub _pad: f32,
}

impl Default for MicroSortUniforms {
    fn default() -> Self {
        Self {
            axis: 0.0,
            key: 0.0,
            mode: 0.0,
            threshold: 0.55,
            min_run: 4.0,
            max_run: 96.0,
            reverse: 0.0,
            _pad: 0.0,
        }
    }
}

impl CanvasDrag for SliceRepeatUniforms {
    /// Dragging along the stretch axis grows/shrinks the smear (the roadmap's
    /// "stretch along the drag vector"); the cross-axis component slides the
    /// frozen slice itself.
    fn drag(&mut self, du: f32, dv: f32) {
        let (along, across) = if self.axis < 0.5 { (du, dv) } else { (dv, du) };
        self.extent = (self.extent + along).clamp(-1.0, 1.0);
        self.position = (self.position + across).clamp(0.0, 1.0);
    }
}

// ---------------------------------------------------------------------------
// Declarative parameter specs.
// ---------------------------------------------------------------------------

/// What kind of control a parameter is, and its value encoding. Every
/// parameter is backed by one f32 field in the effect's uniform struct.
#[derive(Copy, Clone)]
pub enum ParamKind {
    /// Plain slider over `min..=max`.
    Slider { min: f32, max: f32 },
    /// Slider whose *displayed* value runs opposite to the stored one:
    /// `displayed = pivot - stored`, shown over `min..=max` (display units).
    /// Used where "more effect" means a smaller stored value (dither levels).
    InvertedSlider { pivot: f32, min: f32, max: f32 },
    /// Checkbox stored as 0.0 / 1.0.
    Toggle,
    /// One-of-N selector stored as the option index (0.0, 1.0, …).
    Choice(&'static [&'static str]),
    /// Hash seed in `0..=max` with a reroll button. f32-backed for now; the
    /// roadmap's u64 seeds arrive with the CPU-effect work.
    Seed { max: f32 },
}

/// One declared effect parameter: UI label, control kind, and which f32 slot
/// of the uniform struct it drives. The spec tables are the single source of
/// truth for the generated param panel, `rndm`, the global multiplier, and
/// (v0.4) `.pixrupt` serialization — adding an effect never touches UI code.
#[derive(Copy, Clone)]
pub struct ParamSpec {
    /// Stable snake_case identifier (the `.pixrupt` serialization key).
    pub key: &'static str,
    /// UI label.
    pub label: &'static str,
    /// Alternate label used while the effect's (first) `Choice` param is set
    /// to a non-zero option — channel shift relabels R/G/B to C/M/Y.
    pub alt_label: Option<&'static str>,
    pub kind: ParamKind,
    /// f32 offset into the uniform struct (all uniform fields are f32).
    pub index: usize,
    /// Whether the global multiplier scales this value (magnitudes yes;
    /// levels, counts, locations, extents, toggles no).
    pub scales: bool,
    /// Randomize range override; defaults to the control's own range.
    pub rand: Option<(f32, f32)>,
}

impl ParamSpec {
    pub const fn slider(
        key: &'static str,
        label: &'static str,
        index: usize,
        min: f32,
        max: f32,
    ) -> Self {
        Self {
            key,
            label,
            alt_label: None,
            kind: ParamKind::Slider { min, max },
            index,
            scales: false,
            rand: None,
        }
    }

    pub const fn inverted(
        key: &'static str,
        label: &'static str,
        index: usize,
        pivot: f32,
        min: f32,
        max: f32,
    ) -> Self {
        Self {
            key,
            label,
            alt_label: None,
            kind: ParamKind::InvertedSlider { pivot, min, max },
            index,
            scales: false,
            rand: None,
        }
    }

    pub const fn toggle(key: &'static str, label: &'static str, index: usize) -> Self {
        Self {
            key,
            label,
            alt_label: None,
            kind: ParamKind::Toggle,
            index,
            scales: false,
            rand: None,
        }
    }

    pub const fn choice(
        key: &'static str,
        label: &'static str,
        index: usize,
        options: &'static [&'static str],
    ) -> Self {
        Self {
            key,
            label,
            alt_label: None,
            kind: ParamKind::Choice(options),
            index,
            scales: false,
            rand: None,
        }
    }

    pub const fn seed(key: &'static str, label: &'static str, index: usize, max: f32) -> Self {
        Self {
            key,
            label,
            alt_label: None,
            kind: ParamKind::Seed { max },
            index,
            scales: false,
            rand: None,
        }
    }

    /// Mark this param as scaled by the global multiplier.
    pub const fn scales(mut self) -> Self {
        self.scales = true;
        self
    }

    /// Override the randomize range (stored-value units).
    pub const fn rand(mut self, lo: f32, hi: f32) -> Self {
        self.rand = Some((lo, hi));
        self
    }

    /// Set the alternate label (see [`ParamSpec::alt_label`]).
    pub const fn alt(mut self, label: &'static str) -> Self {
        self.alt_label = Some(label);
        self
    }
}

// ---------------------------------------------------------------------------
// Effect dispatch.
// ---------------------------------------------------------------------------

/// How a compute effect wants its invocations laid out. The renderer turns
/// this into a `dispatch_workgroups` call without knowing which effect it is.
#[derive(Copy, Clone, PartialEq, Eq)]
pub enum ComputeDispatch {
    /// One invocation per pixel, over a 2-D tile grid.
    PerPixel,
    /// One invocation per image line — a row, or a column if the effect reads
    /// its axis parameter that way. Dispatched 1-D over the longer edge, so
    /// the shader must ignore lines past its own axis length.
    PerLine,
}

/// Tag identifying each effect, independent of its parameters. Drives the
/// dropdown, the per-kind pipeline lookup in the renderer, and shader
/// selection. `label` is the styled UI id; `subtitle` is the plain name.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum EffectKind {
    None,
    Chromatic,
    ChannelShift,
    Invert,
    Grayscale,
    HueRotate,
    Saturation,
    Brightness,
    Contrast,
    Wave,
    BlockDisplace,
    Pixelate,
    Palette,
    Mirror,
    Warp,
    Threshold,
    Dither,
    Crt,
    Halftone,
    BloomBurn,
    SliceRepeat,
    WarpMap,
    MicroSort,
    PixelSort,
    Tape,
    Smear,
    ChannelSmear,
    Grain,
    MotionBlur,
    Interference,
}

impl EffectKind {
    /// Effects grouped by category, for the picker list. Each entry is a group
    /// heading and the kinds under it, in display order. [`None`](EffectKind::None)
    /// is not listed here — the picker draws it as a standalone "no effect" row
    /// above the groups — so this is [`ALL`](EffectKind::ALL) minus `None`.
    pub const CATEGORIES: &'static [(&'static str, &'static [EffectKind])] = &[
        (
            "channel & split",
            &[EffectKind::Chromatic, EffectKind::ChannelShift],
        ),
        (
            "color & tone",
            &[
                EffectKind::Invert,
                EffectKind::Grayscale,
                EffectKind::HueRotate,
                EffectKind::Saturation,
                EffectKind::Brightness,
                EffectKind::Contrast,
                EffectKind::BloomBurn,
            ],
        ),
        (
            "distortion",
            &[
                EffectKind::Wave,
                EffectKind::BlockDisplace,
                EffectKind::Pixelate,
                EffectKind::Palette,
                EffectKind::Mirror,
                EffectKind::Warp,
                EffectKind::SliceRepeat,
                EffectKind::WarpMap,
                EffectKind::MicroSort,
                EffectKind::PixelSort,
            ],
        ),
        (
            "analog",
            &[
                EffectKind::Tape,
                EffectKind::Smear,
                EffectKind::ChannelSmear,
                EffectKind::Grain,
                EffectKind::MotionBlur,
                EffectKind::Interference,
            ],
        ),
        (
            "halftone & dither",
            &[
                EffectKind::Threshold,
                EffectKind::Dither,
                EffectKind::Crt,
                EffectKind::Halftone,
            ],
        ),
    ];

    /// All effects, in dropdown order. `None` (passthrough) leads — it is the
    /// startup default and the "no effect" choice.
    pub const ALL: [EffectKind; 30] = [
        EffectKind::None,
        EffectKind::Chromatic,
        EffectKind::ChannelShift,
        EffectKind::Invert,
        EffectKind::Grayscale,
        EffectKind::HueRotate,
        EffectKind::Saturation,
        EffectKind::Brightness,
        EffectKind::Contrast,
        EffectKind::Wave,
        EffectKind::BlockDisplace,
        EffectKind::Pixelate,
        EffectKind::Palette,
        EffectKind::Mirror,
        EffectKind::Warp,
        EffectKind::Threshold,
        EffectKind::Dither,
        EffectKind::Crt,
        EffectKind::Halftone,
        EffectKind::BloomBurn,
        EffectKind::SliceRepeat,
        EffectKind::WarpMap,
        EffectKind::MicroSort,
        EffectKind::PixelSort,
        EffectKind::Tape,
        EffectKind::Smear,
        EffectKind::ChannelSmear,
        EffectKind::Grain,
        EffectKind::MotionBlur,
        EffectKind::Interference,
    ];

    /// Short name shown in the UI: `[a-z0-9_]`, at most 12 chars, unique.
    pub fn label(self) -> &'static str {
        match self {
            EffectKind::None => "none",
            EffectKind::Chromatic => "chromatic",
            EffectKind::ChannelShift => "rgb_shift",
            EffectKind::Invert => "invert",
            EffectKind::Grayscale => "grayscale",
            EffectKind::HueRotate => "hue_rotate",
            EffectKind::Saturation => "saturation",
            EffectKind::Brightness => "brightness",
            EffectKind::Contrast => "contrast",
            EffectKind::Wave => "wave",
            EffectKind::BlockDisplace => "block_shift",
            EffectKind::Pixelate => "pixelate",
            EffectKind::Palette => "posterize",
            EffectKind::Mirror => "mirror",
            EffectKind::Warp => "warp",
            EffectKind::Threshold => "threshold",
            EffectKind::Dither => "dither",
            EffectKind::Crt => "crt",
            EffectKind::Halftone => "halftone",
            EffectKind::BloomBurn => "bloom_burn",
            EffectKind::SliceRepeat => "slice_repeat",
            EffectKind::WarpMap => "distort",
            EffectKind::MicroSort => "micro_sort",
            EffectKind::PixelSort => "pixel_sort",
            EffectKind::Tape => "tape",
            EffectKind::Smear => "smear",
            EffectKind::ChannelSmear => "rgb_smear",
            EffectKind::Grain => "grain",
            EffectKind::MotionBlur => "motion_blur",
            EffectKind::Interference => "moire",
        }
    }

    /// One-line description shown under the name (catalogue: `EFFECTS.md`).
    pub fn subtitle(self) -> &'static str {
        match self {
            EffectKind::None => "no effect",
            EffectKind::Chromatic => "symmetric RGB split",
            EffectKind::ChannelShift => "per-channel offsets",
            EffectKind::Invert => "invert colours",
            EffectKind::Grayscale => "luma desaturate",
            EffectKind::HueRotate => "rotate hue",
            EffectKind::Saturation => "scale chroma",
            EffectKind::Brightness => "additive brightness",
            EffectKind::Contrast => "contrast around mid-gray",
            EffectKind::Wave => "sine displacement",
            EffectKind::BlockDisplace => "shifted blocks",
            EffectKind::Pixelate => "mosaic cells",
            EffectKind::Palette => "quantized levels per channel",
            EffectKind::Mirror => "reflect across a line",
            EffectKind::Warp => "radial pinch / punch",
            EffectKind::Threshold => "1-bit luma cut",
            EffectKind::Dither => "ordered dither",
            EffectKind::Crt => "scanlines",
            EffectKind::Halftone => "dot screen",
            EffectKind::BloomBurn => "burnt highlight bloom",
            EffectKind::SliceRepeat => "repeat one slice",
            EffectKind::WarpMap => "painted displacement map",
            EffectKind::MicroSort => "sort short runs only",
            EffectKind::PixelSort => "sort runs of any length",
            EffectKind::Tape => "analog tape",
            EffectKind::Smear => "directional smear",
            EffectKind::ChannelSmear => "per-channel smear",
            EffectKind::Grain => "film grain",
            EffectKind::MotionBlur => "directional blur",
            EffectKind::Interference => "moire interference",
        }
    }

    /// WGSL source for this effect's shader (compiled into one pipeline each).
    pub fn shader_source(self) -> &'static str {
        match self {
            EffectKind::None => include_str!("../shaders/identity.wgsl"),
            EffectKind::Chromatic => include_str!("../shaders/chromatic.wgsl"),
            EffectKind::ChannelShift => include_str!("../shaders/chnlshft.wgsl"),
            EffectKind::Invert => include_str!("../shaders/invert.wgsl"),
            EffectKind::Grayscale => include_str!("../shaders/grayscale.wgsl"),
            EffectKind::HueRotate => include_str!("../shaders/hue.wgsl"),
            EffectKind::Saturation => include_str!("../shaders/saturation.wgsl"),
            EffectKind::Brightness => include_str!("../shaders/brightness.wgsl"),
            EffectKind::Contrast => include_str!("../shaders/contrast.wgsl"),
            EffectKind::Wave => include_str!("../shaders/wave.wgsl"),
            EffectKind::BlockDisplace => include_str!("../shaders/block.wgsl"),
            EffectKind::Pixelate => include_str!("../shaders/pixelate.wgsl"),
            EffectKind::Palette => include_str!("../shaders/palette.wgsl"),
            EffectKind::Mirror => include_str!("../shaders/mirror.wgsl"),
            EffectKind::Warp => include_str!("../shaders/warp.wgsl"),
            EffectKind::Threshold => include_str!("../shaders/threshold.wgsl"),
            EffectKind::Dither => include_str!("../shaders/dither.wgsl"),
            EffectKind::Crt => include_str!("../shaders/crt.wgsl"),
            EffectKind::Halftone => include_str!("../shaders/halftone.wgsl"),
            EffectKind::BloomBurn => include_str!("../shaders/bloomburn.wgsl"),
            EffectKind::SliceRepeat => include_str!("../shaders/slicerepeat.wgsl"),
            EffectKind::WarpMap => include_str!("../shaders/warpmap.wgsl"),
            EffectKind::MicroSort => include_str!("../shaders/microsort.wgsl"),
            EffectKind::PixelSort => include_str!("../shaders/pixelsort.wgsl"),
            EffectKind::Tape => include_str!("../shaders/tape.wgsl"),
            EffectKind::Smear => include_str!("../shaders/smear.wgsl"),
            EffectKind::ChannelSmear => include_str!("../shaders/chnlsmear.wgsl"),
            EffectKind::Grain => include_str!("../shaders/grain.wgsl"),
            EffectKind::MotionBlur => include_str!("../shaders/motionblur.wgsl"),
            EffectKind::Interference => include_str!("../shaders/interference.wgsl"),
        }
    }

    /// Stable lowercase identifier for `.pixrupt` files and golden filenames
    /// (the `Debug` name, lowercased — ascii, unlike the styled `label`).
    pub fn slug(self) -> String {
        format!("{self:?}").to_lowercase()
    }

    /// Reverse of [`slug`](EffectKind::slug). `None` for unknown names (a
    /// project file from a newer pixrupt).
    pub fn from_slug(s: &str) -> Option<EffectKind> {
        EffectKind::ALL.into_iter().find(|k| k.slug() == s)
    }

    /// Invocation layout a compute effect wants. The renderer matches on this
    /// rather than on the kind, so effect-specific knowledge stays here.
    pub fn compute_dispatch(self) -> ComputeDispatch {
        match self {
            // Pixel sort works a whole line at a time (see the shader).
            EffectKind::MicroSort | EffectKind::PixelSort => ComputeDispatch::PerLine,
            _ => ComputeDispatch::PerPixel,
        }
    }

    /// Whether this effect runs as a compute dispatch instead of a fragment
    /// pass. Compute kinds write a storage scratch texture which the renderer
    /// then copies into the normal ping/pong output, so they chain and mask
    /// like any other entry. Use this only where a fragment invocation
    /// genuinely cannot express the work (pixel sort moves a pixel to a
    /// position decided by its whole run).
    pub fn is_compute(self) -> bool {
        matches!(self, EffectKind::MicroSort | EffectKind::PixelSort)
    }

    /// Whether this effect consumes the entry's painted texture as a warp /
    /// displacement map instead of a compose mask. The renderer binds the
    /// texture into the effect pass itself and skips the mask compose.
    pub fn uses_map(self) -> bool {
        matches!(self, EffectKind::WarpMap)
    }

    /// A fresh effect of this kind with default parameters.
    pub fn default_effect(self) -> Effect {
        match self {
            EffectKind::None => Effect::None(Default::default()),
            EffectKind::Chromatic => Effect::Chromatic(Default::default()),
            EffectKind::ChannelShift => Effect::ChannelShift(Default::default()),
            EffectKind::Invert => Effect::Invert(Default::default()),
            EffectKind::Grayscale => Effect::Grayscale(Default::default()),
            EffectKind::HueRotate => Effect::HueRotate(Default::default()),
            EffectKind::Saturation => Effect::Saturation(Default::default()),
            EffectKind::Brightness => Effect::Brightness(Default::default()),
            EffectKind::Contrast => Effect::Contrast(Default::default()),
            EffectKind::Wave => Effect::Wave(Default::default()),
            EffectKind::BlockDisplace => Effect::BlockDisplace(Default::default()),
            EffectKind::Pixelate => Effect::Pixelate(Default::default()),
            EffectKind::Palette => Effect::Palette(Default::default()),
            EffectKind::Mirror => Effect::Mirror(Default::default()),
            EffectKind::Warp => Effect::Warp(Default::default()),
            EffectKind::Threshold => Effect::Threshold(Default::default()),
            EffectKind::Dither => Effect::Dither(Default::default()),
            EffectKind::Crt => Effect::Crt(Default::default()),
            EffectKind::Halftone => Effect::Halftone(Default::default()),
            EffectKind::BloomBurn => Effect::BloomBurn(Default::default()),
            EffectKind::SliceRepeat => Effect::SliceRepeat(Default::default()),
            EffectKind::WarpMap => Effect::WarpMap(Default::default()),
            EffectKind::MicroSort => Effect::MicroSort(Default::default()),
            EffectKind::PixelSort => Effect::PixelSort(Default::default()),
            EffectKind::Tape => Effect::Tape(Default::default()),
            EffectKind::Smear => Effect::Smear(Default::default()),
            EffectKind::ChannelSmear => Effect::ChannelSmear(Default::default()),
            EffectKind::Grain => Effect::Grain(Default::default()),
            EffectKind::MotionBlur => Effect::MotionBlur(Default::default()),
            EffectKind::Interference => Effect::Interference(Default::default()),
        }
    }

    /// Declared parameters for this effect, in panel order. Indices are f32
    /// offsets into the kind's uniform struct — keep them in sync with the
    /// struct definitions above (padding fields are simply never listed).
    /// (Named `const` tables: a `&[...]` of const-fn calls is not promoted to
    /// `'static` on its own.)
    pub fn specs(self) -> &'static [ParamSpec] {
        use std::f32::consts::{PI, TAU};
        const R: f32 = CHROMATIC_OFFSET_RANGE;
        const CHROMATIC: &[ParamSpec] = &[
            ParamSpec::slider("x_offset", "X offset", 0, -R, R).scales(),
            ParamSpec::slider("y_offset", "Y offset", 1, -R, R).scales(),
            ParamSpec::slider("strength", "Strength", 2, 0.0, 1.0).scales(),
            ParamSpec::toggle("cycle", "Cycle edges (wrap)", 3),
        ];
        const CHANNEL_SHIFT: &[ParamSpec] = &[
            ParamSpec::choice("pairing", "Pairing", 8, &["RGB", "CMY"]),
            ParamSpec::slider("r_x", "R x", 0, -R, R)
                .scales()
                .alt("C x"),
            ParamSpec::slider("r_y", "R y", 1, -R, R)
                .scales()
                .alt("C y"),
            ParamSpec::slider("g_x", "G x", 2, -R, R)
                .scales()
                .alt("M x"),
            ParamSpec::slider("g_y", "G y", 3, -R, R)
                .scales()
                .alt("M y"),
            ParamSpec::slider("b_x", "B x", 4, -R, R)
                .scales()
                .alt("Y x"),
            ParamSpec::slider("b_y", "B y", 5, -R, R)
                .scales()
                .alt("Y y"),
            ParamSpec::slider("strength", "Strength", 6, 0.0, 1.0).scales(),
            ParamSpec::toggle("cycle", "Cycle edges (wrap)", 7),
        ];
        const AMOUNT: &[ParamSpec] = &[ParamSpec::slider("amount", "Amount", 0, 0.0, 1.0).scales()];
        const HUE: &[ParamSpec] = &[ParamSpec::slider("angle", "Angle (rad)", 0, -PI, PI).scales()];
        const SATURATION: &[ParamSpec] =
            &[ParamSpec::slider("saturation", "Saturation", 0, 0.0, 2.0).scales()];
        const BRIGHTNESS: &[ParamSpec] =
            &[ParamSpec::slider("brightness", "Brightness", 0, -1.0, 1.0).scales()];
        const CONTRAST: &[ParamSpec] =
            &[ParamSpec::slider("contrast", "Contrast", 0, 0.0, 2.0).scales()];
        const WAVE: &[ParamSpec] = &[
            ParamSpec::choice("axis", "Axis", 3, &["Horizontal", "Vertical"]),
            ParamSpec::slider("amplitude", "Amplitude", 0, 0.0, 0.2).scales(),
            ParamSpec::slider("frequency", "Frequency", 1, 0.0, 100.0).scales(),
            ParamSpec::slider("phase", "Phase", 2, 0.0, TAU).scales(),
        ];
        const BLOCK_DISPLACE: &[ParamSpec] = &[
            ParamSpec::slider("blocks", "Blocks", 0, 2.0, 128.0).scales(),
            ParamSpec::slider("displacement", "Displacement", 1, 0.0, 0.2).scales(),
            ParamSpec::seed("seed", "Seed", 2, 100.0).scales(),
        ];
        const PIXELATE: &[ParamSpec] =
            &[ParamSpec::slider("cells", "Cells", 0, 4.0, 512.0).scales()];
        const PALETTE: &[ParamSpec] = &[
            ParamSpec::slider("cells", "Cells", 0, 1.0, 256.0).scales(),
            ParamSpec::slider("levels", "Levels", 1, 2.0, 32.0),
        ];
        const MIRROR: &[ParamSpec] = &[
            ParamSpec::choice("line", "Line", 0, &["Vertical", "Horizontal"]),
            ParamSpec::slider("position", "Position", 1, 0.0, 1.0),
        ];
        const WARP: &[ParamSpec] = &[
            ParamSpec::slider("center_x", "Center X", 0, 0.0, 1.0),
            ParamSpec::slider("center_y", "Center Y", 1, 0.0, 1.0),
            ParamSpec::slider("radius", "Radius", 2, 0.0, 1.0).rand(0.05, 1.0),
            ParamSpec::slider("strength", "Strength", 3, -1.0, 1.0).scales(),
        ];
        const THRESHOLD: &[ParamSpec] =
            &[ParamSpec::slider("cutoff", "Cutoff", 0, 0.0, 1.0).rand(0.1, 0.9)];
        // Fewer levels = stronger dither, which reads backwards on a slider;
        // display `amount = 8 - levels` instead.
        const DITHER: &[ParamSpec] = &[
            ParamSpec::slider("cells", "Cells", 0, 16.0, 512.0).rand(32.0, 256.0),
            ParamSpec::inverted("amount", "Amount", 1, 8.0, 1.0, 6.0),
        ];
        const CRT: &[ParamSpec] = &[
            ParamSpec::slider("scanlines", "Scanlines", 0, 20.0, 800.0).rand(60.0, 600.0),
            ParamSpec::slider("strength", "Strength", 1, 0.0, 1.0).scales(),
        ];
        const HALFTONE: &[ParamSpec] = &[ParamSpec::slider("cells", "Cells", 0, 8.0, 300.0)
            .rand(16.0, 200.0)
            .scales()];
        const BLOOM_BURN: &[ParamSpec] = &[
            ParamSpec::slider("threshold", "Threshold", 0, 0.0, 1.0).rand(0.3, 0.9),
            ParamSpec::slider("radius", "Radius", 1, 0.0, 0.1).scales(),
            ParamSpec::slider("bloom", "Bloom", 2, 0.0, 2.0).scales(),
            ParamSpec::slider("burn", "Burn", 3, 0.0, 1.0).scales(),
        ];
        const SLICE_REPEAT: &[ParamSpec] = &[
            ParamSpec::choice("axis", "Axis", 0, &["Vertical", "Horizontal"]),
            ParamSpec::slider("position", "Position", 1, 0.0, 1.0),
            ParamSpec::slider("extent", "Extent", 2, -1.0, 1.0)
                .scales()
                .rand(-0.5, 0.5),
        ];
        const WARP_MAP: &[ParamSpec] = &[
            ParamSpec::slider("strength", "Strength", 0, -0.5, 0.5).scales(),
            ParamSpec::slider("spread", "Spread", 1, 0.005, 0.1),
        ];
        const MICRO_SORT: &[ParamSpec] = &[
            ParamSpec::choice("axis", "Axis", 0, &["Horizontal", "Vertical"]),
            ParamSpec::choice("key", "Sort by", 1, &["Luma", "Saturation", "Hue"]),
            ParamSpec::choice("mode", "Runs", 2, &["Brighter than", "Darker than"]),
            ParamSpec::slider("threshold", "Threshold", 3, 0.0, 1.0).rand(0.2, 0.8),
            ParamSpec::slider("min_run", "Min run", 4, 2.0, 64.0),
            ParamSpec::slider("max_run", "Max run", 5, 8.0, 512.0)
                .scales()
                .rand(32.0, 256.0),
            ParamSpec::toggle("reverse", "Reverse", 6),
        ];
        const PIXEL_SORT: &[ParamSpec] = &[
            ParamSpec::choice("axis", "Axis", 0, &["Horizontal", "Vertical"]),
            ParamSpec::choice("key", "Sort by", 1, &["Luma", "Saturation", "Hue"]),
            ParamSpec::choice("mode", "Runs", 2, &["Brighter than", "Darker than"]),
            ParamSpec::slider("threshold", "Threshold", 3, 0.0, 1.0).rand(0.2, 0.8),
            ParamSpec::slider("min_run", "Min run", 4, 2.0, 256.0).rand(8.0, 64.0),
            ParamSpec::toggle("reverse", "Reverse", 5),
        ];
        const TAPE: &[ParamSpec] = &[
            ParamSpec::slider("bleed", "Chroma bleed", 0, 0.0, 0.1).scales(),
            ParamSpec::slider("jitter", "Line jitter", 1, 0.0, 0.03).scales(),
            ParamSpec::slider("tear_pos", "Tear position", 2, 0.0, 1.0),
            ParamSpec::slider("tear", "Tear drag", 3, -0.2, 0.2).scales(),
            ParamSpec::slider("grain", "Grain", 4, 0.0, 0.4).scales(),
            ParamSpec::seed("seed", "Seed", 5, 100.0),
            ParamSpec::slider("tears", "Tracking tears", 6, 0.0, 8.0),
            ParamSpec::slider("tear_size", "Tear height", 7, 0.1, 4.0),
            ParamSpec::toggle("even", "Even spacing", 8),
        ];
        const SMEAR: &[ParamSpec] = &[
            ParamSpec::slider("angle", "Angle (rad)", 0, 0.0, TAU),
            ParamSpec::slider("step", "Step", 1, 0.0, 0.05).scales(),
            ParamSpec::slider("decay", "Decay", 2, 0.0, 1.0),
            ParamSpec::slider("gray", "Fade to gray", 3, 0.0, 1.0),
            ParamSpec::slider("passes", "Passes", 4, 1.0, 16.0),
        ];
        const CHANNEL_SMEAR: &[ParamSpec] = &[
            ParamSpec::slider("angle", "Angle (rad)", 0, 0.0, TAU),
            ParamSpec::slider("step", "Step", 1, 0.0, 0.05).scales(),
            ParamSpec::slider("decay", "Decay", 2, 0.0, 1.0),
            ParamSpec::slider("spread", "Channel spread", 3, 0.0, 1.0),
            ParamSpec::slider("passes", "Passes", 4, 1.0, 16.0),
        ];
        const GRAIN: &[ParamSpec] = &[
            ParamSpec::slider("amount", "Amount", 0, 0.0, 1.0).scales(),
            ParamSpec::slider("size", "Size", 1, 1.0, 16.0),
            ParamSpec::toggle("mono", "Per channel", 2),
            ParamSpec::choice("blend", "Blend", 3, &["Overlay", "Soft light", "Add"]),
            ParamSpec::seed("seed", "Seed", 4, 100.0),
        ];
        const MOTION_BLUR: &[ParamSpec] = &[
            ParamSpec::slider("angle", "Angle (rad)", 0, 0.0, TAU),
            ParamSpec::slider("distance", "Distance", 1, 0.0, 0.2).scales(),
            ParamSpec::slider("fade", "Trail", 2, 0.0, 1.0),
            ParamSpec::slider("samples", "Samples", 3, 2.0, 32.0).rand(4.0, 16.0),
        ];
        const INTERFERENCE: &[ParamSpec] = &[
            ParamSpec::slider("freq_x", "Frequency X", 0, 1.0, 300.0).rand(10.0, 200.0),
            ParamSpec::slider("freq_y", "Frequency Y", 1, 1.0, 300.0).rand(10.0, 200.0),
            ParamSpec::slider("angle", "Angle (rad)", 2, 0.0, PI),
            ParamSpec::slider("amount", "Amount", 3, 0.0, 1.0).scales(),
        ];
        match self {
            EffectKind::None => &[],
            EffectKind::Chromatic => CHROMATIC,
            EffectKind::ChannelShift => CHANNEL_SHIFT,
            EffectKind::Invert | EffectKind::Grayscale => AMOUNT,
            EffectKind::HueRotate => HUE,
            EffectKind::Saturation => SATURATION,
            EffectKind::Brightness => BRIGHTNESS,
            EffectKind::Contrast => CONTRAST,
            EffectKind::Wave => WAVE,
            EffectKind::BlockDisplace => BLOCK_DISPLACE,
            EffectKind::Pixelate => PIXELATE,
            EffectKind::Palette => PALETTE,
            EffectKind::Mirror => MIRROR,
            EffectKind::Warp => WARP,
            EffectKind::Threshold => THRESHOLD,
            EffectKind::Dither => DITHER,
            EffectKind::Crt => CRT,
            EffectKind::Halftone => HALFTONE,
            EffectKind::BloomBurn => BLOOM_BURN,
            EffectKind::SliceRepeat => SLICE_REPEAT,
            EffectKind::WarpMap => WARP_MAP,
            EffectKind::MicroSort => MICRO_SORT,
            EffectKind::PixelSort => PIXEL_SORT,
            EffectKind::Tape => TAPE,
            EffectKind::Smear => SMEAR,
            EffectKind::ChannelSmear => CHANNEL_SMEAR,
            EffectKind::Grain => GRAIN,
            EffectKind::MotionBlur => MOTION_BLUR,
            EffectKind::Interference => INTERFERENCE,
        }
    }
}

/// One entry in the effect stack: an effect instance plus per-entry state
/// that is not a shader parameter. The stack (v0.4) renders entries in order;
/// this is also the unit the upcoming undo history and `.pixrupt` files talk
/// about.
#[derive(Copy, Clone)]
pub struct StackEntry {
    pub effect: Effect,
    /// Eye toggle: a disabled entry stays in the list (params intact) but is
    /// skipped at render time.
    pub enabled: bool,
    /// Stable identity that survives reorders — keys per-entry side data that
    /// lives outside this Copy struct (the painted mask). `0` = unassigned
    /// (entries that never got side data); the app allocates real ids.
    pub id: u64,
}

impl StackEntry {
    pub fn new(effect: Effect) -> Self {
        Self {
            effect,
            enabled: true,
            id: 0,
        }
    }
}

/// The active effect plus its live parameters. `Copy` so it can be handed to
/// the paint callback by value each frame, like the old single-effect path.
#[derive(Copy, Clone)]
pub enum Effect {
    None(NoneUniforms),
    Chromatic(ChromaticUniforms),
    ChannelShift(ChannelShiftUniforms),
    Invert(InvertUniforms),
    Grayscale(GrayscaleUniforms),
    HueRotate(HueUniforms),
    Saturation(SaturationUniforms),
    Brightness(BrightnessUniforms),
    Contrast(ContrastUniforms),
    Wave(WaveUniforms),
    BlockDisplace(BlockDisplaceUniforms),
    Pixelate(PixelateUniforms),
    Palette(PaletteUniforms),
    Mirror(MirrorUniforms),
    Warp(WarpUniforms),
    Threshold(ThresholdUniforms),
    Dither(DitherUniforms),
    Crt(CrtUniforms),
    Halftone(HalftoneUniforms),
    BloomBurn(BloomBurnUniforms),
    SliceRepeat(SliceRepeatUniforms),
    WarpMap(WarpMapUniforms),
    MicroSort(MicroSortUniforms),
    PixelSort(PixelSortUniforms),
    Tape(TapeUniforms),
    Smear(SmearUniforms),
    ChannelSmear(ChannelSmearUniforms),
    Grain(GrainUniforms),
    MotionBlur(MotionBlurUniforms),
    Interference(InterferenceUniforms),
}

impl Default for Effect {
    fn default() -> Self {
        // Startup: no effect — show the raw image until the user picks one.
        Effect::None(Default::default())
    }
}

impl Effect {
    /// Tag for the active variant.
    pub fn kind(&self) -> EffectKind {
        match self {
            Effect::None(_) => EffectKind::None,
            Effect::Chromatic(_) => EffectKind::Chromatic,
            Effect::ChannelShift(_) => EffectKind::ChannelShift,
            Effect::Invert(_) => EffectKind::Invert,
            Effect::Grayscale(_) => EffectKind::Grayscale,
            Effect::HueRotate(_) => EffectKind::HueRotate,
            Effect::Saturation(_) => EffectKind::Saturation,
            Effect::Brightness(_) => EffectKind::Brightness,
            Effect::Contrast(_) => EffectKind::Contrast,
            Effect::Wave(_) => EffectKind::Wave,
            Effect::BlockDisplace(_) => EffectKind::BlockDisplace,
            Effect::Pixelate(_) => EffectKind::Pixelate,
            Effect::Palette(_) => EffectKind::Palette,
            Effect::Mirror(_) => EffectKind::Mirror,
            Effect::Warp(_) => EffectKind::Warp,
            Effect::Threshold(_) => EffectKind::Threshold,
            Effect::Dither(_) => EffectKind::Dither,
            Effect::Crt(_) => EffectKind::Crt,
            Effect::Halftone(_) => EffectKind::Halftone,
            Effect::BloomBurn(_) => EffectKind::BloomBurn,
            Effect::SliceRepeat(_) => EffectKind::SliceRepeat,
            Effect::WarpMap(_) => EffectKind::WarpMap,
            Effect::MicroSort(_) => EffectKind::MicroSort,
            Effect::PixelSort(_) => EffectKind::PixelSort,
            Effect::Tape(_) => EffectKind::Tape,
            Effect::Smear(_) => EffectKind::Smear,
            Effect::ChannelSmear(_) => EffectKind::ChannelSmear,
            Effect::Grain(_) => EffectKind::Grain,
            Effect::MotionBlur(_) => EffectKind::MotionBlur,
            Effect::Interference(_) => EffectKind::Interference,
        }
    }

    /// The active variant's uniform bytes, ready for `queue.write_buffer`.
    /// Borrows `self`, so no allocation.
    pub fn uniform_bytes(&self) -> &[u8] {
        match self {
            Effect::None(u) => bytemuck::bytes_of(u),
            Effect::Chromatic(u) => bytemuck::bytes_of(u),
            Effect::ChannelShift(u) => bytemuck::bytes_of(u),
            Effect::Invert(u) => bytemuck::bytes_of(u),
            Effect::Grayscale(u) => bytemuck::bytes_of(u),
            Effect::HueRotate(u) => bytemuck::bytes_of(u),
            Effect::Saturation(u) => bytemuck::bytes_of(u),
            Effect::Brightness(u) => bytemuck::bytes_of(u),
            Effect::Contrast(u) => bytemuck::bytes_of(u),
            Effect::Wave(u) => bytemuck::bytes_of(u),
            Effect::BlockDisplace(u) => bytemuck::bytes_of(u),
            Effect::Pixelate(u) => bytemuck::bytes_of(u),
            Effect::Palette(u) => bytemuck::bytes_of(u),
            Effect::Mirror(u) => bytemuck::bytes_of(u),
            Effect::Warp(u) => bytemuck::bytes_of(u),
            Effect::Threshold(u) => bytemuck::bytes_of(u),
            Effect::Dither(u) => bytemuck::bytes_of(u),
            Effect::Crt(u) => bytemuck::bytes_of(u),
            Effect::Halftone(u) => bytemuck::bytes_of(u),
            Effect::BloomBurn(u) => bytemuck::bytes_of(u),
            Effect::SliceRepeat(u) => bytemuck::bytes_of(u),
            Effect::WarpMap(u) => bytemuck::bytes_of(u),
            Effect::MicroSort(u) => bytemuck::bytes_of(u),
            Effect::PixelSort(u) => bytemuck::bytes_of(u),
            Effect::Tape(u) => bytemuck::bytes_of(u),
            Effect::Smear(u) => bytemuck::bytes_of(u),
            Effect::ChannelSmear(u) => bytemuck::bytes_of(u),
            Effect::Grain(u) => bytemuck::bytes_of(u),
            Effect::MotionBlur(u) => bytemuck::bytes_of(u),
            Effect::Interference(u) => bytemuck::bytes_of(u),
        }
    }

    /// The active variant's uniform bytes, mutably (for the generic param
    /// engine below).
    fn uniform_bytes_mut(&mut self) -> &mut [u8] {
        match self {
            Effect::None(u) => bytemuck::bytes_of_mut(u),
            Effect::Chromatic(u) => bytemuck::bytes_of_mut(u),
            Effect::ChannelShift(u) => bytemuck::bytes_of_mut(u),
            Effect::Invert(u) => bytemuck::bytes_of_mut(u),
            Effect::Grayscale(u) => bytemuck::bytes_of_mut(u),
            Effect::HueRotate(u) => bytemuck::bytes_of_mut(u),
            Effect::Saturation(u) => bytemuck::bytes_of_mut(u),
            Effect::Brightness(u) => bytemuck::bytes_of_mut(u),
            Effect::Contrast(u) => bytemuck::bytes_of_mut(u),
            Effect::Wave(u) => bytemuck::bytes_of_mut(u),
            Effect::BlockDisplace(u) => bytemuck::bytes_of_mut(u),
            Effect::Pixelate(u) => bytemuck::bytes_of_mut(u),
            Effect::Palette(u) => bytemuck::bytes_of_mut(u),
            Effect::Mirror(u) => bytemuck::bytes_of_mut(u),
            Effect::Warp(u) => bytemuck::bytes_of_mut(u),
            Effect::Threshold(u) => bytemuck::bytes_of_mut(u),
            Effect::Dither(u) => bytemuck::bytes_of_mut(u),
            Effect::Crt(u) => bytemuck::bytes_of_mut(u),
            Effect::Halftone(u) => bytemuck::bytes_of_mut(u),
            Effect::BloomBurn(u) => bytemuck::bytes_of_mut(u),
            Effect::SliceRepeat(u) => bytemuck::bytes_of_mut(u),
            Effect::WarpMap(u) => bytemuck::bytes_of_mut(u),
            Effect::MicroSort(u) => bytemuck::bytes_of_mut(u),
            Effect::PixelSort(u) => bytemuck::bytes_of_mut(u),
            Effect::Tape(u) => bytemuck::bytes_of_mut(u),
            Effect::Smear(u) => bytemuck::bytes_of_mut(u),
            Effect::ChannelSmear(u) => bytemuck::bytes_of_mut(u),
            Effect::Grain(u) => bytemuck::bytes_of_mut(u),
            Effect::MotionBlur(u) => bytemuck::bytes_of_mut(u),
            Effect::Interference(u) => bytemuck::bytes_of_mut(u),
        }
    }

    /// The uniform struct viewed as f32 slots — every uniform field is f32,
    /// so a [`ParamSpec::index`] addresses one slot directly. `pub(crate)`
    /// for the `.pixrupt` (de)serializer.
    pub(crate) fn fields(&self) -> &[f32] {
        bytemuck::cast_slice(self.uniform_bytes())
    }

    pub(crate) fn fields_mut(&mut self) -> &mut [f32] {
        bytemuck::cast_slice_mut(self.uniform_bytes_mut())
    }

    /// Return a copy with every `scales`-flagged parameter multiplied by `m`
    /// (see [`ParamSpec::scales`]), leaving toggles/choices/levels/locations
    /// and padding untouched. The app applies this just before handing
    /// uniforms to the GPU, so the sliders keep showing their base values
    /// while the effect runs `m`× stronger and can exceed the slider range.
    pub fn scaled(self, m: f32) -> Effect {
        let mut e = self;
        let specs = e.kind().specs();
        let fields = e.fields_mut();
        for spec in specs {
            if spec.scales {
                fields[spec.index] *= m;
            }
        }
        e
    }

    /// Whether [`scaled`](Effect::scaled) actually changes anything for this
    /// effect — i.e. some declared param carries the `scales` flag. Drives
    /// whether the UI shows the global multiplier.
    pub fn scalable(&self) -> bool {
        self.kind().specs().iter().any(|s| s.scales)
    }

    /// Randomize the parameters in place (keeps the active kind): each
    /// declared param is drawn uniformly from its randomize range (the
    /// control range unless [`ParamSpec::rand`] overrides it); toggles flip
    /// and choices pick a random option. Drives the "rndm" button and a click
    /// on the canvas.
    pub fn randomize(&mut self, rng: &mut Rng) {
        let specs = self.kind().specs();
        let fields = self.fields_mut();
        for spec in specs {
            fields[spec.index] = match spec.kind {
                ParamKind::Slider { min, max } => {
                    let (lo, hi) = spec.rand.unwrap_or((min, max));
                    rng.range(lo, hi)
                }
                ParamKind::InvertedSlider { pivot, min, max } => {
                    // Display range mapped back to stored units.
                    let (lo, hi) = spec.rand.unwrap_or((pivot - max, pivot - min));
                    rng.range(lo, hi)
                }
                ParamKind::Toggle => rng.flag(),
                ParamKind::Choice(options) => (rng.range(0.0, options.len() as f32))
                    .floor()
                    .min(options.len() as f32 - 1.0),
                ParamKind::Seed { max } => {
                    let (lo, hi) = spec.rand.unwrap_or((0.0, max));
                    rng.range(lo, hi)
                }
            };
        }
    }

    /// How many times the stack should run this effect's pipeline, each pass
    /// reading the previous pass's output. Read from the instance (not the
    /// kind) so it can be a slider: iteration count is a cost knob, and the
    /// renderer clamps it to [`renderer::MAX_PASSES`](crate::renderer::MAX_PASSES).
    /// Effects that are a single pass — nearly all of them — return 1.
    ///
    /// Only honoured on the plain fragment path; map and compute entries are
    /// always single-pass.
    pub fn passes(&self) -> u32 {
        match self {
            Effect::Smear(u) => u.passes as u32,
            Effect::ChannelSmear(u) => u.passes as u32,
            _ => 1,
        }
    }

    /// Forward a canvas drag to the active effect. Effects that don't support
    /// direct manipulation ignore it.
    pub fn drag(&mut self, du: f32, dv: f32) {
        match self {
            Effect::Chromatic(u) => u.drag(du, dv),
            Effect::ChannelShift(u) => u.drag(du, dv),
            Effect::Mirror(u) => u.drag(du, dv),
            Effect::Warp(u) => u.drag(du, dv),
            Effect::SliceRepeat(u) => u.drag(du, dv),
            Effect::Smear(u) => u.drag(du, dv),
            Effect::ChannelSmear(u) => u.drag(du, dv),
            _ => {}
        }
    }

    /// Whether the active effect responds to canvas drags (drives the cursor
    /// affordance and the "drag on the image" hint).
    pub fn draggable(&self) -> bool {
        matches!(
            self,
            Effect::Chromatic(_)
                | Effect::ChannelShift(_)
                | Effect::Mirror(_)
                | Effect::Warp(_)
                | Effect::SliceRepeat(_)
                | Effect::Smear(_)
                | Effect::ChannelSmear(_)
        )
    }

    /// Draw the parameter controls into the side panel, generated from the
    /// kind's [`ParamSpec`] table. `rng` feeds the per-seed reroll button.
    pub fn ui(&mut self, ui: &mut egui::Ui, rng: &mut Rng) {
        let specs = self.kind().specs();
        // Alternate labels apply while the (first) choice param sits on a
        // non-zero option — channel shift's R/G/B -> C/M/Y relabeling.
        let alt = specs
            .iter()
            .find(|s| matches!(s.kind, ParamKind::Choice(_)))
            .map(|s| self.fields()[s.index] >= 0.5)
            .unwrap_or(false);
        let fields = self.fields_mut();
        for spec in specs {
            let label = if alt {
                spec.alt_label.unwrap_or(spec.label)
            } else {
                spec.label
            };
            match spec.kind {
                ParamKind::Slider { min, max } => {
                    labeled_slider(ui, &mut fields[spec.index], min..=max, label);
                }
                ParamKind::InvertedSlider { pivot, min, max } => {
                    let mut shown = pivot - fields[spec.index];
                    labeled_slider(ui, &mut shown, min..=max, label);
                    fields[spec.index] = pivot - shown;
                }
                ParamKind::Toggle => {
                    let mut on = fields[spec.index] >= 0.5;
                    if ui.checkbox(&mut on, label).changed() {
                        fields[spec.index] = if on { 1.0 } else { 0.0 };
                    }
                }
                ParamKind::Choice(options) => {
                    let mut sel = (fields[spec.index].round() as usize).min(options.len() - 1);
                    ui.horizontal(|ui| {
                        ui.label(label);
                        for (i, option) in options.iter().enumerate() {
                            ui.selectable_value(&mut sel, i, *option);
                        }
                    });
                    fields[spec.index] = sel as f32;
                }
                ParamKind::Seed { max } => {
                    labeled_slider(ui, &mut fields[spec.index], 0.0..=max, label);
                    if ui.button("reroll seed").clicked() {
                        fields[spec.index] = rng.range(0.0, max);
                    }
                }
            }
        }
    }
}

/// A parameter slider with its caption on the line above and the track filling
/// the panel width. egui's inline `Slider::text` places the caption to the
/// right of the track, which overruns the fixed-width control panel for longer
/// labels (e.g. "Angle (rad)", "Displacement") and spills into the canvas.
/// Putting the label on its own line removes that horizontal contention.
/// `pub(crate)`: the brush controls in `main` share the same look.
pub(crate) fn labeled_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: impl Into<egui::WidgetText>,
) {
    ui.label(label);
    // Fill the remaining row width with the track, leaving room for the value
    // box; clamp so it stays usable if the panel is ever very narrow.
    ui.spacing_mut().slider_width = (ui.available_width() - 56.0).max(80.0);
    ui.add(egui::Slider::new(value, range));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI names follow the `EFFECTS.md` rule: lowercase `[a-z0-9_]`, 1..=12
    /// chars, unique across kinds.
    #[test]
    fn labels_are_plain_ids() {
        let mut seen = Vec::new();
        for kind in EffectKind::ALL {
            let label = kind.label();
            assert!(
                (1..=12).contains(&label.len())
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{label:?} breaks the name rule",
            );
            assert!(!seen.contains(&label), "duplicate label {label:?}");
            seen.push(label);
        }
    }

    /// Every spec index must land inside its kind's uniform struct, hit no
    /// padding-only tail slot twice, and use a unique key — the spec tables
    /// and the `#[repr(C)]` structs are maintained by hand and can drift.
    #[test]
    fn specs_match_uniform_layouts() {
        for kind in EffectKind::ALL {
            let mut effect = kind.default_effect();
            let slots = effect.fields_mut().len();
            let specs = kind.specs();
            let mut seen_indices = Vec::new();
            let mut seen_keys = Vec::new();
            for spec in specs {
                assert!(
                    spec.index < slots,
                    "{}: param `{}` indexes slot {} but the uniform has {slots}",
                    kind.label(),
                    spec.key,
                    spec.index,
                );
                assert!(
                    !seen_indices.contains(&spec.index),
                    "{}: two params share slot {}",
                    kind.label(),
                    spec.index,
                );
                assert!(
                    !seen_keys.contains(&spec.key),
                    "{}: duplicate param key `{}`",
                    kind.label(),
                    spec.key,
                );
                seen_indices.push(spec.index);
                seen_keys.push(spec.key);
            }
        }
    }

    /// Randomize must keep every param inside its declared randomize range
    /// (and therefore inside the uniform's sane envelope).
    #[test]
    fn randomize_stays_in_spec_ranges() {
        let mut rng = Rng::new(0xDECAF);
        for kind in EffectKind::ALL {
            let mut effect = kind.default_effect();
            for _ in 0..8 {
                effect.randomize(&mut rng);
                let fields: Vec<f32> = effect.fields_mut().to_vec();
                for spec in kind.specs() {
                    let v = fields[spec.index];
                    let (lo, hi) = match spec.kind {
                        ParamKind::Slider { min, max } => spec.rand.unwrap_or((min, max)),
                        ParamKind::InvertedSlider { pivot, min, max } => {
                            spec.rand.unwrap_or((pivot - max, pivot - min))
                        }
                        ParamKind::Toggle => (0.0, 1.0),
                        ParamKind::Choice(options) => (0.0, options.len() as f32 - 1.0),
                        ParamKind::Seed { max } => spec.rand.unwrap_or((0.0, max)),
                    };
                    assert!(
                        v >= lo && v <= hi,
                        "{}: `{}` randomized to {v}, outside {lo}..={hi}",
                        kind.label(),
                        spec.key,
                    );
                }
            }
        }
    }
}
