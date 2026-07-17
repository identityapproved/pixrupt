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

/// `n0n3` — passthrough / no effect. No parameters; carries one vec4 of
/// padding so it shares the common 16-byte uniform shape (the shader ignores
/// it). This is the startup default, so the canvas shows the raw image.
#[repr(C)]
#[derive(Copy, Clone, Default, Pod, Zeroable)]
pub struct NoneUniforms {
    pub _pad: [f32; 4],
}

/// `chrmabrr8` — chromatic aberration. 16 bytes (one vec4).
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

/// `chnl$hft` — channel shift: independent per-channel UV offset. 36 bytes.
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

/// `1nvrt` — invert. Single scalar + padding to one vec4 (16 bytes). The other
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

/// `d3z2luma` — grayscale (luma desaturate).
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

/// `h3u$hft` — hue rotate (luminance-preserving, radians).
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

/// `s4tr8` — saturation scale.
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

/// `br1ghtns` — brightness (additive).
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

/// `cntrst` — contrast (expand/compress around mid-gray).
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

/// `w4v3` — sine wave distortion. 16 bytes (one vec4).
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

/// `blkdsp` — block displace. 16 bytes (one vec4).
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

/// `pxl8` — pixelate. 16 bytes (one vec4).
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

/// `palm0$` — palette quantize / mosaic. 16 bytes (one vec4).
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

/// `mrr` — mirror / reflect across a line. 16 bytes (one vec4).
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

/// `w4rp` — radial warp around a point. 16 bytes (one vec4).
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

/// `thrsh` — threshold (1-bit luma cut). 16 bytes (one vec4).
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

/// `dthr` — ordered (Bayer) dither. 16 bytes (one vec4).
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

/// `hlft` — halftone dot screen. 16 bytes (one vec4).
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

// ---------------------------------------------------------------------------
// Effect dispatch.
// ---------------------------------------------------------------------------

/// Tag identifying each effect, independent of its parameters. Drives the
/// dropdown, the per-kind pipeline lookup in the renderer, and shader
/// selection. `label` is the styled UI id; `subtitle` is the plain name.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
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
    pub const ALL: [EffectKind; 19] = [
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
    ];

    /// Styled id shown in the UI.
    pub fn label(self) -> &'static str {
        match self {
            EffectKind::None => "n0n3",
            EffectKind::Chromatic => "chrmabrr8",
            EffectKind::ChannelShift => "chnl$hft",
            EffectKind::Invert => "1nvrt",
            EffectKind::Grayscale => "d3z2luma",
            EffectKind::HueRotate => "h3u$hft",
            EffectKind::Saturation => "s4tr8",
            EffectKind::Brightness => "br1ghtns",
            EffectKind::Contrast => "cntrst",
            EffectKind::Wave => "w4v3",
            EffectKind::BlockDisplace => "blkdsp",
            EffectKind::Pixelate => "pxl8",
            EffectKind::Palette => "palm0$",
            EffectKind::Mirror => "mrr",
            EffectKind::Warp => "w4rp",
            EffectKind::Threshold => "thrsh",
            EffectKind::Dither => "dthr",
            EffectKind::Crt => "crt",
            EffectKind::Halftone => "hlft",
        }
    }

    /// Plain-language name shown as a subtitle.
    pub fn subtitle(self) -> &'static str {
        match self {
            EffectKind::None => "no effect",
            EffectKind::Chromatic => "chromatic aberration",
            EffectKind::ChannelShift => "channel shift",
            EffectKind::Invert => "invert",
            EffectKind::Grayscale => "grayscale",
            EffectKind::HueRotate => "hue rotate",
            EffectKind::Saturation => "saturation",
            EffectKind::Brightness => "brightness",
            EffectKind::Contrast => "contrast",
            EffectKind::Wave => "wave distortion",
            EffectKind::BlockDisplace => "block displace",
            EffectKind::Pixelate => "pixelate",
            EffectKind::Palette => "palette quantize",
            EffectKind::Mirror => "mirror",
            EffectKind::Warp => "warp",
            EffectKind::Threshold => "threshold",
            EffectKind::Dither => "ordered dither",
            EffectKind::Crt => "scanlines",
            EffectKind::Halftone => "halftone",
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
        }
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
        }
    }

    /// Return a copy with every slider-backed magnitude multiplied by `m`,
    /// leaving toggle fields (axis / cycle / mode) and padding untouched. The
    /// app applies this just before handing uniforms to the GPU, so the sliders
    /// keep showing their base values while the effect runs `m`× stronger and
    /// can exceed the normal slider range.
    pub fn scaled(self, m: f32) -> Effect {
        match self {
            // No parameters to scale.
            Effect::None(u) => Effect::None(u),
            Effect::Chromatic(mut u) => {
                u.offset[0] *= m;
                u.offset[1] *= m;
                u.strength *= m;
                Effect::Chromatic(u)
            }
            Effect::ChannelShift(mut u) => {
                u.r_offset[0] *= m;
                u.r_offset[1] *= m;
                u.g_offset[0] *= m;
                u.g_offset[1] *= m;
                u.b_offset[0] *= m;
                u.b_offset[1] *= m;
                u.strength *= m;
                Effect::ChannelShift(u)
            }
            Effect::Invert(mut u) => {
                u.amount *= m;
                Effect::Invert(u)
            }
            Effect::Grayscale(mut u) => {
                u.amount *= m;
                Effect::Grayscale(u)
            }
            Effect::HueRotate(mut u) => {
                u.angle *= m;
                Effect::HueRotate(u)
            }
            Effect::Saturation(mut u) => {
                u.sat *= m;
                Effect::Saturation(u)
            }
            Effect::Brightness(mut u) => {
                u.brightness *= m;
                Effect::Brightness(u)
            }
            Effect::Contrast(mut u) => {
                u.contrast *= m;
                Effect::Contrast(u)
            }
            Effect::Wave(mut u) => {
                u.amplitude *= m;
                u.freq *= m;
                u.phase *= m;
                Effect::Wave(u)
            }
            Effect::BlockDisplace(mut u) => {
                u.blocks *= m;
                u.displacement *= m;
                u.seed *= m;
                Effect::BlockDisplace(u)
            }
            Effect::Pixelate(mut u) => {
                u.cells *= m;
                Effect::Pixelate(u)
            }
            Effect::Palette(mut u) => {
                // Scale the mosaic resolution; leave `levels` (a count) intact.
                u.cells *= m;
                Effect::Palette(u)
            }
            // Mirror has no magnitude to scale: `position` is a location and
            // `axis` a flag, so the multiplier is a no-op.
            Effect::Mirror(u) => Effect::Mirror(u),
            Effect::Warp(mut u) => {
                // Scale the warp magnitude only. `radius` is a spatial extent
                // (like pixelate cells / mirror position) and `center` a
                // location — scaling `radius` too would just blanket the whole
                // image at high multipliers instead of warping harder.
                u.strength *= m;
                Effect::Warp(u)
            }
            // Threshold `cutoff` is a luma level, not a magnitude: no-op.
            Effect::Threshold(u) => Effect::Threshold(u),
            // Dither `levels` is a count: no-op.
            Effect::Dither(u) => Effect::Dither(u),
            Effect::Crt(mut u) => {
                // Scale the band depth; leave `count` (a frequency) intact.
                u.strength *= m;
                Effect::Crt(u)
            }
            Effect::Halftone(mut u) => {
                u.cells *= m;
                Effect::Halftone(u)
            }
        }
    }

    /// Whether [`scaled`](Effect::scaled) actually changes anything for this
    /// effect — i.e. it has a slider-backed *magnitude*, not just level/count/
    /// location params. Drives whether the UI shows the global multiplier: for
    /// effects with nothing to scale (threshold cutoff, dither levels, mirror
    /// position) the multiplier is a no-op, so the panel hides it.
    pub fn scalable(&self) -> bool {
        !matches!(
            self,
            Effect::None(_)
                | Effect::Threshold(_)
                | Effect::Dither(_)
                | Effect::Mirror(_)
        )
    }

    /// Randomize the current effect's parameters in place (keeps the active
    /// kind). Each slider-backed value is drawn uniformly from its UI range and
    /// each toggle is flipped at random. Drives both the "rndm" button and a
    /// click on the canvas.
    pub fn randomize(&mut self, rng: &mut Rng) {
        use std::f32::consts::PI;
        let r = CHROMATIC_OFFSET_RANGE;
        match self {
            // Nothing to randomize.
            Effect::None(_) => {}
            Effect::Chromatic(u) => {
                u.offset[0] = rng.range(-r, r);
                u.offset[1] = rng.range(-r, r);
                u.strength = rng.range(0.0, 1.0);
                u.cycle = rng.flag();
            }
            Effect::ChannelShift(u) => {
                u.r_offset[0] = rng.range(-r, r);
                u.r_offset[1] = rng.range(-r, r);
                u.g_offset[0] = rng.range(-r, r);
                u.g_offset[1] = rng.range(-r, r);
                u.b_offset[0] = rng.range(-r, r);
                u.b_offset[1] = rng.range(-r, r);
                u.strength = rng.range(0.0, 1.0);
                u.cycle = rng.flag();
                u.mode = rng.flag();
            }
            Effect::Invert(u) => u.amount = rng.range(0.0, 1.0),
            Effect::Grayscale(u) => u.amount = rng.range(0.0, 1.0),
            Effect::HueRotate(u) => u.angle = rng.range(-PI, PI),
            Effect::Saturation(u) => u.sat = rng.range(0.0, 2.0),
            Effect::Brightness(u) => u.brightness = rng.range(-1.0, 1.0),
            Effect::Contrast(u) => u.contrast = rng.range(0.0, 2.0),
            Effect::Wave(u) => {
                u.amplitude = rng.range(0.0, 0.2);
                u.freq = rng.range(0.0, 100.0);
                u.phase = rng.range(0.0, 2.0 * PI);
                u.axis = rng.flag();
            }
            Effect::BlockDisplace(u) => {
                u.blocks = rng.range(2.0, 128.0);
                u.displacement = rng.range(0.0, 0.2);
                u.seed = rng.range(0.0, 100.0);
            }
            Effect::Pixelate(u) => u.cells = rng.range(4.0, 512.0),
            Effect::Palette(u) => {
                u.cells = rng.range(1.0, 256.0);
                u.levels = rng.range(2.0, 32.0);
            }
            Effect::Mirror(u) => {
                u.position = rng.range(0.0, 1.0);
                u.axis = rng.flag();
            }
            Effect::Threshold(u) => u.cutoff = rng.range(0.1, 0.9),
            Effect::Dither(u) => {
                u.cells = rng.range(32.0, 256.0);
                u.levels = rng.range(2.0, 7.0);
            }
            Effect::Crt(u) => {
                u.count = rng.range(60.0, 600.0);
                u.strength = rng.range(0.0, 1.0);
            }
            Effect::Halftone(u) => u.cells = rng.range(16.0, 200.0),
            Effect::Warp(u) => {
                u.center[0] = rng.range(0.0, 1.0);
                u.center[1] = rng.range(0.0, 1.0);
                u.radius = rng.range(0.05, 1.0);
                u.strength = rng.range(-1.0, 1.0);
            }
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
            _ => {}
        }
    }

    /// Whether the active effect responds to canvas drags (drives the cursor
    /// affordance and the "drag on the image" hint).
    pub fn draggable(&self) -> bool {
        matches!(
            self,
            Effect::Chromatic(_) | Effect::ChannelShift(_) | Effect::Mirror(_) | Effect::Warp(_)
        )
    }

    /// Draw the active effect's parameter controls into the side panel.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let r = CHROMATIC_OFFSET_RANGE;
        match self {
            Effect::None(_) => {
                ui.label("No effect — pick one above.");
            }
            Effect::Chromatic(u) => {
                labeled_slider(ui, &mut u.offset[0], -r..=r, "X offset");
                labeled_slider(ui, &mut u.offset[1], -r..=r, "Y offset");
                labeled_slider(ui, &mut u.strength, 0.0..=1.0, "Strength");
                cycle_checkbox(ui, &mut u.cycle);
            }
            Effect::ChannelShift(u) => {
                // Channel-pairing mode. RGB shifts the three primaries; CMY
                // shifts the secondaries, so the slider labels follow suit.
                let mut cmy = u.mode >= 0.5;
                ui.horizontal(|ui| {
                    ui.label("Pairing");
                    ui.selectable_value(&mut cmy, false, "RGB");
                    ui.selectable_value(&mut cmy, true, "CMY");
                });
                u.mode = if cmy { 1.0 } else { 0.0 };
                let (l0, l1, l2) = if cmy {
                    ("C", "M", "Y")
                } else {
                    ("R", "G", "B")
                };
                labeled_slider(ui, &mut u.r_offset[0], -r..=r, format!("{l0} x"));
                labeled_slider(ui, &mut u.r_offset[1], -r..=r, format!("{l0} y"));
                labeled_slider(ui, &mut u.g_offset[0], -r..=r, format!("{l1} x"));
                labeled_slider(ui, &mut u.g_offset[1], -r..=r, format!("{l1} y"));
                labeled_slider(ui, &mut u.b_offset[0], -r..=r, format!("{l2} x"));
                labeled_slider(ui, &mut u.b_offset[1], -r..=r, format!("{l2} y"));
                labeled_slider(ui, &mut u.strength, 0.0..=1.0, "Strength");
                cycle_checkbox(ui, &mut u.cycle);
            }
            Effect::Invert(u) => {
                labeled_slider(ui, &mut u.amount, 0.0..=1.0, "Amount");
            }
            Effect::Grayscale(u) => {
                labeled_slider(ui, &mut u.amount, 0.0..=1.0, "Amount");
            }
            Effect::HueRotate(u) => {
                use std::f32::consts::PI;
                labeled_slider(ui, &mut u.angle, -PI..=PI, "Angle (rad)");
            }
            Effect::Saturation(u) => {
                labeled_slider(ui, &mut u.sat, 0.0..=2.0, "Saturation");
            }
            Effect::Brightness(u) => {
                labeled_slider(ui, &mut u.brightness, -1.0..=1.0, "Brightness");
            }
            Effect::Contrast(u) => {
                labeled_slider(ui, &mut u.contrast, 0.0..=2.0, "Contrast");
            }
            Effect::Wave(u) => {
                let mut vertical = u.axis >= 0.5;
                ui.horizontal(|ui| {
                    ui.label("Axis");
                    ui.selectable_value(&mut vertical, false, "Horizontal");
                    ui.selectable_value(&mut vertical, true, "Vertical");
                });
                u.axis = if vertical { 1.0 } else { 0.0 };
                labeled_slider(ui, &mut u.amplitude, 0.0..=0.2, "Amplitude");
                labeled_slider(ui, &mut u.freq, 0.0..=100.0, "Frequency");
                use std::f32::consts::PI;
                labeled_slider(ui, &mut u.phase, 0.0..=2.0 * PI, "Phase");
            }
            Effect::BlockDisplace(u) => {
                labeled_slider(ui, &mut u.blocks, 2.0..=128.0, "Blocks");
                labeled_slider(ui, &mut u.displacement, 0.0..=0.2, "Displacement");
                labeled_slider(ui, &mut u.seed, 0.0..=100.0, "Seed");
            }
            Effect::Pixelate(u) => {
                labeled_slider(ui, &mut u.cells, 4.0..=512.0, "Cells");
            }
            Effect::Palette(u) => {
                labeled_slider(ui, &mut u.cells, 1.0..=256.0, "Cells");
                labeled_slider(ui, &mut u.levels, 2.0..=32.0, "Levels");
            }
            Effect::Mirror(u) => {
                let mut horizontal = u.axis >= 0.5;
                ui.horizontal(|ui| {
                    ui.label("Line");
                    ui.selectable_value(&mut horizontal, false, "Vertical");
                    ui.selectable_value(&mut horizontal, true, "Horizontal");
                });
                u.axis = if horizontal { 1.0 } else { 0.0 };
                labeled_slider(ui, &mut u.position, 0.0..=1.0, "Position");
            }
            Effect::Warp(u) => {
                labeled_slider(ui, &mut u.center[0], 0.0..=1.0, "Center X");
                labeled_slider(ui, &mut u.center[1], 0.0..=1.0, "Center Y");
                labeled_slider(ui, &mut u.radius, 0.0..=1.0, "Radius");
                labeled_slider(ui, &mut u.strength, -1.0..=1.0, "Strength");
            }
            Effect::Threshold(u) => {
                labeled_slider(ui, &mut u.cutoff, 0.0..=1.0, "Cutoff");
            }
            Effect::Dither(u) => {
                // Grid resolution: drag down for chunkier, more obvious dots.
                labeled_slider(ui, &mut u.cells, 16.0..=512.0, "Cells");
                // Fewer levels = coarser quantization = stronger dither, which
                // reads backwards on a slider. Expose an "Amount" that grows
                // with the effect (amount 1 -> 8 levels/subtle, amount 6 -> 2
                // levels/strong) and map it back to the shader's level count.
                let mut amount = 8.0 - u.levels;
                labeled_slider(ui, &mut amount, 1.0..=6.0, "Amount");
                u.levels = 8.0 - amount;
            }
            Effect::Crt(u) => {
                labeled_slider(ui, &mut u.count, 20.0..=800.0, "Scanlines");
                labeled_slider(ui, &mut u.strength, 0.0..=1.0, "Strength");
            }
            Effect::Halftone(u) => {
                labeled_slider(ui, &mut u.cells, 8.0..=300.0, "Cells");
            }
        }
    }
}

/// A parameter slider with its caption on the line above and the track filling
/// the panel width. egui's inline `Slider::text` places the caption to the
/// right of the track, which overruns the fixed-width control panel for longer
/// labels (e.g. "Angle (rad)", "Displacement") and spills into the canvas.
/// Putting the label on its own line removes that horizontal contention.
fn labeled_slider(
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

/// Shared "Cycle edges (wrap)" checkbox for the offset-based effects. The flag
/// lives in the uniform as f32 (1.0 wrap / 0.0 clamp); mirror it through a bool.
fn cycle_checkbox(ui: &mut egui::Ui, cycle: &mut f32) {
    let mut on = *cycle >= 0.5;
    if ui.checkbox(&mut on, "Cycle edges (wrap)").changed() {
        *cycle = if on { 1.0 } else { 0.0 };
    }
}
