// SPDX-License-Identifier: GPL-3.0-or-later

//! CPU brush painting into per-entry R8 masks.
//!
//! The mask is a plain `Vec<u8>` (0 = effect hidden, 255 = full effect) at a
//! capped resolution — masks are soft blends sampled with a linear filter, so
//! they don't need source-image resolution, and the cap keeps per-stroke
//! uploads cheap on software Vulkan. Strokes stamp circular dabs along the
//! drag segment; the renderer picks dirtied masks up as [`MaskUpload`]s.
//!
//! Masks are deliberately outside the undo history (ROADMAP v0.4: snapshot
//! uniforms, not textures) and outside `.pixrupt` schema v1.

/// Longest mask edge. 1024 is plenty for a blend mask and keeps a full-mask
/// upload at ~1 MB.
pub const MASK_MAX_EDGE: u32 = 1024;

/// Mask resolution for a given image: the image size scaled down (never up)
/// so the longer edge is at most [`MASK_MAX_EDGE`], aspect preserved.
pub fn mask_size(img_w: u32, img_h: u32) -> (u32, u32) {
    let long = img_w.max(img_h).max(1);
    if long <= MASK_MAX_EDGE {
        return (img_w.max(1), img_h.max(1));
    }
    let scale = MASK_MAX_EDGE as f64 / long as f64;
    let w = ((img_w as f64 * scale).round() as u32).max(1);
    let h = ((img_h as f64 * scale).round() as u32).max(1);
    (w, h)
}

/// One painted mask: R8 texels plus a dirty flag the uploader drains.
pub struct Mask {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Set by strokes/fills; cleared when the mask is queued for GPU upload.
    pub dirty: bool,
}

impl Mask {
    /// A fresh all-zero mask (effect fully hidden until painted in).
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            data: vec![0; (width * height) as usize],
            width,
            height,
            dirty: true,
        }
    }

    /// Set every texel (0 = hide effect everywhere, 255 = show everywhere).
    pub fn fill(&mut self, value: u8) {
        self.data.fill(value);
        self.dirty = true;
    }
}

/// Brush settings, shared across entries. Radius is in mask texels.
pub struct Brush {
    pub radius: f32,
    /// 0.0 = fully soft falloff from the center, 1.0 = hard-edged disc.
    pub hardness: f32,
    /// Per-dab opacity, 0..1.
    pub flow: f32,
    /// Erase mode subtracts instead of adds.
    pub erase: bool,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            radius: 48.0,
            hardness: 0.5,
            flow: 0.6,
            erase: false,
        }
    }
}

/// `smoothstep(e0, e1, x)` — same curve the shaders use for soft edges.
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Brush {
    /// Stamp one circular dab centered at `(cx, cy)` (mask texels, may be
    /// outside the mask — the overlap clips).
    pub fn dab(&self, mask: &mut Mask, cx: f32, cy: f32) {
        let r = self.radius.max(0.5);
        let x0 = ((cx - r).floor() as i64).max(0);
        let x1 = ((cx + r).ceil() as i64).min(mask.width as i64 - 1);
        let y0 = ((cy - r).floor() as i64).max(0);
        let y1 = ((cy + r).ceil() as i64).min(mask.height as i64 - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let t = (dx * dx + dy * dy).sqrt() / r;
                if t > 1.0 {
                    continue;
                }
                // Full strength inside the hardness core, smooth falloff to
                // the rim outside it.
                let alpha = self.flow * (1.0 - smoothstep(self.hardness, 1.0, t));
                if alpha <= 0.0 {
                    continue;
                }
                let idx = (y as u32 * mask.width + x as u32) as usize;
                let delta = (alpha * 255.0).round() as i32;
                let v = mask.data[idx] as i32;
                mask.data[idx] = if self.erase {
                    (v - delta).max(0) as u8
                } else {
                    (v + delta).min(255) as u8
                };
            }
        }
        mask.dirty = true;
    }

    /// Stamp dabs along the segment `from -> to` (mask texels), spaced at a
    /// quarter radius so fast drags leave a solid stroke, not dots.
    pub fn stroke(&self, mask: &mut Mask, from: (f32, f32), to: (f32, f32)) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let spacing = (self.radius * 0.25).max(1.0);
        let steps = (dist / spacing).ceil() as u32;
        if steps == 0 {
            self.dab(mask, to.0, to.1);
            return;
        }
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            self.dab(mask, from.0 + dx * t, from.1 + dy * t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_size_caps_long_edge() {
        assert_eq!(mask_size(512, 512), (512, 512));
        assert_eq!(mask_size(2048, 1024), (1024, 512));
        assert_eq!(mask_size(1000, 4000), (256, 1024));
        // Never zero, never upscaled.
        assert_eq!(mask_size(1, 1), (1, 1));
        assert_eq!(mask_size(0, 0), (1, 1));
    }

    /// A dab writes its strongest value at the center, weaker at the rim,
    /// nothing outside the radius; erase reverses it; edges clip safely.
    #[test]
    fn dab_shape_and_erase() {
        let mut mask = Mask::new(64, 64);
        let brush = Brush {
            radius: 10.0,
            hardness: 0.5,
            flow: 1.0,
            erase: false,
        };
        fn at(mask: &Mask, x: u32, y: u32) -> u8 {
            mask.data[(y * mask.width + x) as usize]
        }
        brush.dab(&mut mask, 32.0, 32.0);
        assert_eq!(at(&mask, 32, 32), 255, "center at full flow");
        let rim = at(&mask, 39, 32);
        assert!(rim > 0 && rim < 255, "soft rim");
        assert_eq!(at(&mask, 43, 32), 0, "outside the radius untouched");
        assert!(mask.dirty);

        // Erase takes it back down.
        let eraser = Brush {
            erase: true,
            ..brush
        };
        eraser.dab(&mut mask, 32.0, 32.0);
        assert_eq!(at(&mask, 32, 32), 0, "erased center");

        // A dab clipped by the corner must not panic or wrap.
        brush.dab(&mut mask, 0.0, 0.0);
        assert!(at(&mask, 0, 0) > 0);
        brush.dab(&mut mask, 63.0, 63.0);
        assert!(at(&mask, 63, 63) > 0);
    }

    /// Fast drags leave a continuous stroke: every point along the segment
    /// ends up painted, not just the endpoints.
    #[test]
    fn stroke_has_no_gaps() {
        let mut mask = Mask::new(128, 32);
        let brush = Brush {
            radius: 4.0,
            hardness: 1.0,
            flow: 1.0,
            erase: false,
        };
        brush.stroke(&mut mask, (8.0, 16.0), (120.0, 16.0));
        for x in 8..=120u32 {
            assert!(
                mask.data[(16 * 128 + x) as usize] > 0,
                "gap in stroke at x={x}"
            );
        }
    }
}
