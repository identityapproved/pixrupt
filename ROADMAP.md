# pixrupt Roadmap

Phased plan for pixrupt beyond the v0.1 milestone (the single-effect proof in
[`PLAN.md`](PLAN.md)). This document is the post-milestone roadmap: what ships
in each release, in an order where the architectural pieces land *before* the
features that need them.

All effect names here are generic, descriptive glitch-art terminology. pixrupt
is its own thing — not a clone of, and not positioned against, any specific
product.

Each effect leads with its **styled id** (the label shown in the UI), followed
by the plain name in parentheses. The styled ids are display strings only — some
use characters like `$` that are not identifier-safe; the Rust source keeps a
clear ascii enum (e.g. `Effect::ChannelShift`) and maps it to the styled label.

## Design principles

- **Shader-first.** Most effects are a single WGSL fragment shader on the wgpu
  canvas. Only a handful (pixel sort, byte-level corruption, ASCII/emoji
  mosaic, datamosh-style smear) need CPU-side buffer work.
- **Build the effect-stack pipeline early.** A multi-effect, reorderable,
  non-destructive stack is the keystone — every later effect plugs into it.
  Adding it after a pile of one-off effects means rewriting them.
- **Aspect ratio is first-class.** No square lock-in, ever. Export at the
  source resolution.
- **Local-first, offline, free.** GPL-3.0-or-later, single static binary, no
  telemetry, no accounts, no paywall.
- **Seeded & reproducible.** Every stochastic effect takes an explicit `u64`
  seed exposed as a regular parameter (with a randomize button). Same source +
  same stack + same seeds = the same image, bit-for-bit — which is what makes
  `.pixrupt` project files a full recipe, not a hint.
- **No AI, no video, no AR through v1.0.** These are large, separate problems
  (models, timelines, camera/landmarks) and are explicitly out of scope until
  after 1.0, if ever.

## Release discipline

Minimal ceremony, applied from v0.4 onward:

- Stay in `0.x` until the v1.0 phase. **Patch** bump (`0.x.y`) = new effects or
  fixes; **minor** bump (`0.x`) = architecture change (new trait, new file
  format, new pipeline stage).
- Tag the commit that completes a phase; add a one-line entry to
  `CHANGELOG.md` per tag. Nothing more.
- `main` always builds, always runs, goldens always green (once the harness
  exists — see the pre-v0.4 safety net below).

## Current state (done)

The v0.1 milestone plus several extras are already shipped:

- Load image (in-app file browser), live GPU preview via an `egui_wgpu` paint
  callback.
- **`chrmabrr8`** (Chromatic aberration) WGSL effect: X/Y split offset + strength.
- **Direct manipulation** — drag on the canvas drives the active effect through
  the `effects::CanvasDrag` trait; sliders stay in sync.
- **Cyclic mode** toggle — wrap samples past the edge (repeat sampler) vs clamp.
- **Export** to PNG / JPEG / BMP / GIF at native resolution, default name
  `pixrupt_<timestamp>.<source-ext>`, saved next to the source by default
  (in-app save dialog).

So the I/O and direct-manipulation groundwork the roadmap below assumes is
largely in place. The effect abstraction (v0.2), the distortion family (v0.3),
and the four halftone & dither shaders originally listed under v0.4 have since
shipped — 18 effects total. The next focus is the golden-image harness
(pre-v0.4 safety net), then the v0.4 effect-chain pipeline + undo/redo
keystone.

---

## v0.2 — Effect abstraction + channel/color basics — **SHIPPED**

**Goal:** turn the hard-coded single-effect path into a reusable pattern and add
the first cluster of cheap shader effects.

- **Architecture:** introduce an `Effect` trait (`apply(encoder, input_tex,
  output_tex, uniforms)`); the current chromatic path becomes the first impl.
  Add an effect-selection dropdown in the side panel.
- **Effects (WGSL fragment shaders):**
  - **`chnl$hft`** (Channel Shift) — generalize chromatic aberration to independent
    per-channel UV offsets (`r_offset`, `g_offset`, `b_offset`) with a
    channel-pairing mode (RGB / CMY / …).
  - **`1nvrt`** (Invert) — `1.0 - rgb` (full-image; brush-masked variant arrives in
    v0.5).
  - **Tone adjustments** (standard luma/HSV ops):
    - **`d3z2luma`** (Grayscale) — desaturate to luma.
    - **`h3u$hft`** (Hue rotate) — rotate hue around the color wheel.
    - **`s4tr8`** (Saturation) — scale chroma.
    - **`br1ghtns`** (Brightness) — additive/multiplicative luma.
    - **`cntrst`** (Contrast) — expand/compress around mid-gray.

## v0.3 — Distortion & displacement — **SHIPPED**

**Goal:** the shader-based distortion family.

- **Architecture:** settle the per-effect uniform-struct pattern (one
  `#[repr(C)]` struct + one WGSL file + register), so adding an effect is
  mechanical.
- **Effects:**
  - **`w4v3`** (Wave / Sine Distortion) — `uv.x += sin(uv.y * freq + phase) *
    amplitude`; axis-selectable.
  - **`blkdsp`** (Block Displace) — quantize UV to a block grid, hash each block,
    offset by `hash * displacement`. Uniforms: block size, displacement, seed.
  - **`pxl8`** (Pixelate) — `uv = floor(uv * n) / n`. Full-frame now; brush variant
    in v0.5.
  - **`palm0$`** (Palette Quantize / Mosaic) — pixelate with a configurable color
    count and optional grain/diffuse pre-pass.
  - **`mrr`** (Mirror / Reflect) — UV reflection across a configurable line.
  - **`w4rp`** (Warp) — radial-falloff UV displacement at a clicked point
    (brush-driven accumulation in v0.5).

## v0.3.x — Golden-image harness + toolchain pin — **pre-keystone safety net**

**Goal:** prove refactors are behavior-preserving *before* the v0.4 rewrite
touches every effect. Until this exists, "nothing broke" is a hope, not a
checkable claim.

- **Toolchain pin:** add `rust-toolchain.toml` (`Cargo.lock` is already
  committed). No dependency upgrades in this phase.
- **Golden harness** (`tests/golden.rs`):
  - Load a small fixture (`tests/fixtures/input.png`, ~256×256).
  - For each effect: offscreen render at fixed params (+ fixed seed once seeds
    exist) → `copy_texture_to_buffer` → readback (reusing the export path's
    256-byte row-padding handling) → compare against
    `tests/golden/<effect>.png`.
  - GPU output is compared with a small per-channel epsilon (driver/backend
    variance), not byte-exact.
  - `UPDATE_GOLDEN=1 cargo test` regenerates baselines; a regen must be a
    deliberate, reviewed act.
  - Runs on lavapipe (the dev laptop's software Vulkan), so CI-friendly.

## v0.4 — Effect-chain pipeline + undo/redo — **KEYSTONE**

**Goal:** the unlock. Until this exists, every later effect is a one-off.

- **Architecture:**
  - **Declarative effect params** — each effect declares a `&[ParamSpec]`
    (`key`, `label`, `kind`: slider / toggle / choice / color / **seed**, plus
    a default). The right panel is *generated* from the specs instead of a
    hand-written `ui()` match arm per effect; the same specs are the
    serialization schema for `.pixrupt` files and the target for `rndm`
    (randomize). Seed is a first-class param kind: `u64` + dice button.
    Adding an effect stops touching UI code.
  - **Effect stack** — ordered, named list of effect instances, each with its own
    uniforms, rendered by ping-ponging between two GPU textures.
  - **Sidebar** — per-entry sliders; drag to reorder; enable/disable; per-effect
    blend mode + opacity.
  - **Undo/redo** — command history over `(add | remove | reorder | param_change)`;
    snapshot uniforms only (not textures); debounce rapid slider changes.
    - TODO: the `r3$3t` button currently clears the single active effect to
      `None` (the app's default state). Once the stack + history land, reset
      should clear the whole chain (and be itself undoable), not just one effect.
  - **Project file** — `.pixrupt` = versioned JSON (image path/hash + ordered
    effect list + uniforms + canvas size).
- **Effects — SHIPPED EARLY** (landed as single-pass effects before the stack):
  **`crt`** (Scanlines / CRT), **`hlft`** (Halftone — Bayer + dot-screen),
  **`dthr`** (Dither — ordered Bayer; error-diffusion is CPU, see v0.6),
  **`thrsh`** (Threshold — 1-bit luma cut). Remaining v0.4 work is the
  stack / undo / project-file architecture itself.

## v0.5 — Brush-mask system + painted effects

**Goal:** the painted half of the interaction model.

- **Architecture:** an `R8` mask texture per effect, painted via mouse drag;
  brush settings (radius, hardness, flow, additive vs clamped accumulation);
  each stack entry gets an optional mask the shader multiplies against.
- **Effects:** **`bl00mbrn`** (Bloom/Burn — mask-driven saturation + bloom),
  accumulated **`w4rp`** (Warp — "warp map" texture), **`sl1c3rpt`** (Slice Repeat —
  sample a 1-D slice and stretch along the drag vector), painted **`1nvrt`** /
  **`chnl$hft`**.

## v0.6 — Pixel sort + analog pack (CPU-effect support)

**Goal:** the most-requested glitch-art effect plus the analog-tape family.

- **Architecture:** add **CPU-effect support** — an effect may declare itself
  CPU-side, in which case the orchestrator does `read_texture → CPU work →
  write_texture`. Opt-in so GPU throughput is preserved for shader effects.
- **Effects:**
  - **`pxlsrt`** (Pixel Sort) (CPU, `rayon` per row/column) — find runs of pixels
    above/below a brightness/saturation/hue threshold, sort each run by a chosen
    key. Threshold modes: by light, dark, bright-run, dark-run. Uniforms:
    direction, key, threshold, min/max run length.
  - **`t4p3`** (Analog Tape) — composite shader: chroma bleed (blur Cb/Cr
    horizontally), horizontal jitter, a head-switch tear band, fixed tape grain.
  - **`m0sh`** (Directional Smear) — iterative ping-pong; `current = mix(previous,
    current, decay)` displaced along a chosen direction; optional fade-to-gray
    variant.
  - **`chnlsmr`** (Channel Smear) — directional smear per channel, no gray fade.
  - **`1ntrf3rns`** (Moiré) — frequency-grid interference (`cos(uv.x*fx) *
    cos(uv.y*fy)`) mixed with the source.
  - **`gr41n`** (Grain) — seeded hash noise blended over the image. Uniforms:
    amount, size (1-px vs clumpy), monochrome vs per-channel, blend mode
    (overlay / soft-light / add), seed.
  - **`m0blur`** (Motion Blur) — directional N-sample line blur along an
    angle. Uniforms: angle, distance, optional asymmetric fade (trail).

## v0.7 — Pseudo-3D heightfield family

**Goal:** the visually distinctive 3D effects.

- **Architecture:** add a render-target type per effect (`Texture2D` vs
  `Mesh3D`); 3D effects request a depth buffer, allocated only on demand.
- **Effects:** **`zmap`** (heightfield 3D) — a shared vertex+fragment shader pair
  parameterized by render mode (**`lnz`** lines / **`grd`** mesh-grid / **`d0tz`**
  point-cloud / **`sld`** solid-extrusion); the image is a
  luminance height-map over a tessellated quad; color by source, a chosen
  foreground color, or a spectral LUT. Orbit + zoom camera via drag. Optional
  transparent extrusion.

## v0.8 — Color maps, gradients, subpixel, edges + print & texture pack

**Goal:** the color/geometry pass, plus the print-shop / texture family.

- **Effects:**
  - **`lut`** (Gradient Map) — luma-indexed 1-D LUT; two-color custom + preset
    gradients (incl. **chrome / gold / steel** multi-stop ramps — the classic
    airbrush-metal look, pairs with `txt` in v0.9); optional grain pre-pass.
  - **`sbpx`** (Subpixel Grid) — sample the source at sub-pixel offsets weighted by
    an RGB-stripe / triad mask; multiple stripe modes.
  - **`outln`** (Edge Detect) — Sobel/Scharr; colorize by edge angle or a single
    color; invert toggle.
  - **`fl00d`** (Flood Gradient Fill) (CPU) — click to seed, tolerance slider,
    replace the region with a vertical two-color gradient.
  - **`h3u$hft`** (Hue Rotate) — slider-driven HSV rotation.
  - **`prsm`** (Reflective Polygon Overlay) — draggable/resizable polygon that
    samples the image with a slight normal-map warp; background darken/solid-fill
    outside it.
- **Print & texture pack:**
  - **`3r0d3`** (Erosion / Dilation) — morphological min/max filter, the
    "distressed stamp" primitive. Uniforms: radius, iterations (multi-pass via
    the v0.4 ping-pong), erode vs dilate mode, optional pre-threshold for the
    eaten-away print look.
  - **`$k3tch`** (Sketch) — pencil-sketch: grayscale + inverted-blur
    color-dodge blend, optional edge-pass mix. Uniforms: detail, line weight,
    invert (chalk vs pencil).
  - **`hlft` upgrades** — extend the shipped halftone: screen angle, element
    shape (dot / line / square), grid (square / hex), foreground/background
    colors, invert.
  - **`c4m0`** (Camouflage / Pattern generator) — multi-octave value noise
    posterized into 3–5 palette bands. Uniforms: scale, octaves, palette
    (woodland / desert / urban / custom), softness, seed. First **generator**
    effect: works with *no* source image — requires a "new canvas" source
    option (blank canvas at a chosen size) alongside image load.
  - **`d$trss`** (Distress) — procedural grunge/scratch mask (seeded noise),
    applied as overlay or alpha punch-out (the vintage-tee print effect).
    Uniforms: texture preset, intensity, scale, mode, seed.

## v0.9 — Text + collage + frames + preset library

**Goal:** finish the composition surface.

- **Features:** **`txt`** — multi-line, multi-font text overlay (bundled
  CRT/pixel/monospace fonts) with color/size/position/rotation; **`c0mp`** —
  second-image layer (collage) with blend mode, opacity, and chroma-key removal;
  **`frm`** — frame mode (pipeline output as a frame around a second image);
  bundled `.pixrupt` preset library; UI grouping
  of effects by category (Channel / Distortion / Analog / 3D / Color /
  Halftone-Dither / Painted), with an alphabetical toggle.

## v0.10 — Data-corruption family (CPU, intentionally late)

**Goal:** authentic byte-level corruption — tedious to do well, so last.

- **Effects (all CPU, via the v0.6 hook; cache the encode/decode round-trip and
  debounce on a worker thread):**
  - **`jpgx`** (JPEG corruption) — re-encode the canvas, bit-flip/byte-shift random
    non-header bytes (respect segment markers to keep a "valid-invalid" file),
    decode back. Presets: block bleed, chroma smear, macroblock drift.
  - **`pngx`** (PNG stream corruption) — re-encode, swap filter bytes on random
    scanlines, optionally truncate IDAT, decode back (long horizontal streaks).
  - **`bytbnd`** (Raw Byte Bend) — run the raw image bytes through small built-in
    DSP (echo, low-pass, reverb) and write back — the real "audio-tool on a
    bitmap" technique.
  - **`4sc11`** (ASCII Mosaic) — downscale to character cells, pick a glyph per cell
    by luma, render with a bundled monospace font.
  - **`3moj`** (Emoji Mosaic) — same, using a precomputed emoji-color lookup table.

## v0.11 — Aesthetic preset packs

**Goal:** one-click finishing looks, mostly compositions of earlier effects.

- **Effects/presets:** refined **`thrsh`** (Threshold — adjustable colors + soft
  variant); **`n1ghtv1$`** (night-vision — green tint + highlight bloom + lifted
  blacks + scanlines + grain); **`l0fi`** (grunge/lo-fi — heavy grain, blown
  highlights, crushed blacks, NTSC chroma bleed, occasional tear, desaturated
  palette); **`v4por`** (cyberpunk / vaporwave — gradient map + chromatic
  aberration + scanlines). Shipped as `.pixrupt` presets.

## v1.0 — Polish + packaging

**Goal:** the public 1.0 release.

- **Polish:** full effect set present and named; preset library (≥30); first-run
  help/tour; i18n scaffold (English + structure for translations); performance
  pass (target 60 fps with ~5 stacked GPU effects on a 4K image, mid-range GPU).
- **Packaging:** Flatpak (Flathub); static x86_64 + aarch64 binaries (`cross`);
  AppImage fallback; Codeberg release artifacts + signed checksums; `man
  pixrupt` + `--help`.
- **Project files:** `.pixrupt` schema v1 finalized and documented; import a
  still from `.pixrupt`; export at any resolution as PNG / JPEG / WebP / TIFF.

---

## Beyond 1.0 (still image, still open-source-aligned)

- **v1.1** — GPU pixel sort (compute-shader port of the v0.6 CPU path).
- **v1.2** — non-destructive adjustment layers (each layer is its own stack).
- **v1.3** — selection tools (rectangle, lasso, color magic-wand); effects can be
  selection-limited as well as mask-limited.
- **v1.4** — tablet/pen-pressure support (libinput) for brush effects.
- **v1.5** — plugin API: user WGSL shaders in `~/.config/pixrupt/effects/`,
  hot-reloaded.
- **v1.6** — batch CLI (`pixrupt --apply preset.pixrupt --input *.jpg --output
  out/`).
- **v1.7** — color management (ICC awareness, sRGB ↔ Display P3 ↔ Rec.2020).

## Dependency graph

```
v0.1 (current)
   └── v0.2 (effect trait + channel/color)
         └── v0.3 (distortion shaders)
               └── v0.3.x (GOLDEN HARNESS + toolchain pin)  ← safety net
                     └── v0.4 (PIPELINE + UNDO + PARAM SPECS + PROJECT FILE)  ← keystone
                           ├── v0.5 (brush mask)
                           │     └── v0.6 (pixel sort + analog + grain/motion blur) [CPU-effect support]
                           │           └── v0.10 (byte corruption + ASCII) [CPU]
                           ├── v0.7 (3D heightfield) [depth buffer]
                           ├── v0.8 (gradient / subpixel / edges / fill + print & texture pack)
                           └── v0.9 (text + collage + presets) [needs v0.7, v0.8]
                                       └── v0.11 (aesthetic packs)
                                             └── v1.0 (polish + packaging)
```

The hard dependency is **v0.4 before v0.5+**, with the golden harness landing
first so the v0.4 refactor is provably behavior-preserving. The CPU-effect hook
(v0.6) and the depth-buffer support (v0.7) are the other two architectural
gates.

## Explicitly out of scope (through v1.0)

- **Video.** A frame-by-frame timeline over the same effect stack is a possible
  v2.0 (shell out to `ffmpeg` for muxing). Most effects work per-frame already;
  smear/sort would need temporal modes. Not before 1.0.
- **AI features.** Diffusion-based restylers need bundled models or a remote
  API — neither fits "single binary, offline." Not planned.
- **AR / face tracking.** Needs camera input + landmark detection. Out of scope
  for a still-image editor.
- **Background segmentation.** Needs a segmentation model; at most an optional
  v2.x add-on, never a headline feature.
- **Cloud sync / online preset sharing / social.** Local-first by design.
- **Subscription / paywall.** pixrupt is GPL-3.0-or-later and free.
