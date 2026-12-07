# Effects

The catalogue of every pixrupt effect, shipped and planned: name, phase,
status, and what it does. [`ROADMAP.md`](ROADMAP.md) says *when* and *how*
each one lands; this file is the one place to look up *what* it is.

**Names** are short lowercase identifiers: `[a-z0-9_]`, words joined by `_`,
no spaces, at most 12 characters. The name is the label the UI shows. The Rust
source keeps a clear enum (`EffectKind::ChannelShift`) mapped to the name by
`EffectKind::label()`. The name is display-only: `.pixrupt` files store the
serde variant name, so renaming an effect here never breaks a saved project.
Names stay unique across the whole catalogue.

Many planned names come from two reference lo-fi effect apps researched in
December 2026. When a reference effect matched one pixrupt already had or
planned, the two were **merged**: one name, with the reference's extra
parameters listed as that effect's upgrade.

**Status:** `shipped` (in the app), `planned` (in a roadmap phase),
`upgrade` (shipped, with planned additions in the given phase).

## channel & split

| name | phase | status | description |
| --- | --- | --- | --- |
| `chromatic` | v0.1 | shipped | Symmetric RGB split around a fixed green channel; drag pushes the offset. |
| `rgb_shift` | v0.2 | shipped | Independent per-channel offsets, RGB or CMY pairing; drag fans all three. |

## color & tone

| name | phase | status | description |
| --- | --- | --- | --- |
| `invert` | v0.2 | shipped | Invert colours. |
| `grayscale` | v0.2 | shipped | Luma grayscale. |
| `hue_rotate` | v0.2 | shipped | Rotate hue around the colour wheel. |
| `saturation` | v0.2 | shipped | Scale saturation from gray to oversaturated. |
| `brightness` | v0.2 | shipped | Lift or drop brightness. |
| `contrast` | v0.2 | shipped | Scale contrast around mid-gray. |
| `bloom_burn` | v0.5 | shipped | Blown, burnt-in highlight bloom. |
| `adjust` | v0.8 | planned | Exposure, gamma, black/white point, levels; the shared "preprocessing" step, placed first in the stack. |
| `gradient_map` | v0.8 | planned | Map luma, hue or saturation onto an N-stop ramp (chrome/gold/steel presets); repetitions, posterize, noise, snap to stops. |
| `palette_map` | v0.8 | planned | Snap every pixel to the nearest colour of a user list (linear RGB or OKLab), optional dither between the two nearest. |
| `channel_key` | v0.8 | planned | Grayscale mask from channel arithmetic, e.g. `(B - G) * 3`; feeds keys and masks downstream. |
| `recolor` | v0.8 | planned | Targeted colour replace: pick a colour, tolerance, replacement. |
| `night_vision` | v0.11 | planned | Preset: green tint, highlight bloom, lifted blacks, scanlines, grain. |
| `lofi` | v0.11 | planned | Preset: heavy grain, blown highlights, crushed blacks, chroma bleed, desaturated palette. |
| `vaporwave` | v0.11 | planned | Preset: gradient map, chromatic split, scanlines. |

## distortion

| name | phase | status | description |
| --- | --- | --- | --- |
| `wave` | v0.3 | shipped | Sine displacement along one axis: amplitude, frequency, phase. |
| `block_shift` | v0.3 | shipped | Seeded rectangular blocks shifted out of place. |
| `pixelate` | v0.3 | shipped | Mosaic cells. Upgrade (v0.8): cell size in pixels, square at any aspect. |
| `posterize` | v0.3 | shipped | Evenly spaced levels per channel inside pixel cells. |
| `mirror` | v0.3 | shipped | Reflect across a vertical or horizontal line; drag slides the line. |
| `warp` | v0.3 | shipped | Radial pinch/bulge around a centre; drag moves it. |
| `slice_repeat` | v0.5 | shipped | Repeat a slice of the image across the frame; drag-interactive. |
| `distort` | v0.5 | upgrade | Displace UVs along a map's gradient. Shipped with the painted mask as the map; v0.9 adds a loaded image as the map. |
| `micro_sort` | v0.6 | shipped | Sort only short runs; the speckled look (compute). |
| `pixel_sort` | v0.6 | shipped | Sort runs of any length by key; long smears (compute). |
| `mix_mingle` | v0.8 | planned | Cut on an irregular grid, swap pieces of similar size, warp each into its new cell. |
| `fckd_grid` | v0.8 | planned | Broken, jittered grid displacement. |
| `displace` | v0.8 | planned | Dot-grid displacement: step size, displacement, dot size. |
| `duplicator` | v0.8 | planned | Repeat the image in offset copies. |
| `transform` | v0.8 | planned | Rotate, mirror-copy, radial copy, infinite mirror. |
| `flood_fill` | v0.8 | planned | Click to seed, tolerance, replace the region with a two-colour gradient (compute, iterative). |
| `prism` | v0.8 | planned | Draggable polygon that samples the image through a slight normal-map warp. |

## analog

| name | phase | status | description |
| --- | --- | --- | --- |
| `tape` | v0.6 | shipped | VHS tape: tracking tears, head-switch band, chroma bleed. Tear shape rework open (v0.6.y). |
| `smear` | v0.6 | shipped | Directional smear (iterative). |
| `rgb_smear` | v0.6 | shipped | Per-channel smear (iterative). |
| `grain` | v0.6 | shipped | Seeded film grain. |
| `motion_blur` | v0.6 | shipped | Directional motion blur. |
| `moire` | v0.6 | shipped | Interference / moire patterns. |
| `blur` | v0.8 | planned | Separable Gaussian blur; also a pre-pass for keys and masks. |

## halftone & dither

| name | phase | status | description |
| --- | --- | --- | --- |
| `threshold` | v0.4 | shipped | Two-level cutoff. Upgrade (v0.11): adjustable colours, soft variant. |
| `dither` | v0.4 | upgrade | Ordered dither. v0.8 adds Floyd-Steinberg / Atkinson (serial compute), Bayer, blue noise, random, colour mode, pixel-unit cells. |
| `crt` | v0.4 | upgrade | Scanlines. v0.8 adds monitor / TV / LCD types, barrel distortion, glow, bloom modes, R/B convergence offsets. |
| `halftone` | v0.4 | upgrade | Dot screen. v0.8 adds regular / Benday grid, angle, min/max dot, corner radius, step, noise, element shape, paper/ink colours. |
| `stippling` | v0.8 | planned | Square-cell stipple on a regular or Benday grid: angle, X/Y squares, min/max square width. |
| `gradients` | v0.8 | planned | Blocky stepped lo-fi gradients, rect or ellipse cells. |
| `patterns` | v0.9 | planned | Fill threshold cells with geometric patterns or user tile images (texture input). |

## print & texture

| name | phase | status | description |
| --- | --- | --- | --- |
| `subpixel` | v0.8 | planned | Sample through an RGB-stripe / triad mask at sub-pixel offsets. |
| `edge` | v0.8 | planned | Sobel / Scharr edges; colour by angle or one colour; invert. |
| `erosion` | v0.8 | planned | Morphological erode/dilate, the distressed-stamp primitive. |
| `sketch` | v0.8 | planned | Graphite pencil: inverted-blur colour-dodge plus edge mix. |
| `camo` | v0.8 | planned | Camouflage generator: woodland, tiger stripe, splinter, digital, flecktarn, dazzle; misprint, wear, relief; follows the mask. |
| `distress` | v0.8 | planned | Seeded grunge/scratch mask as overlay or alpha punch-out. |
| `bevel` | v0.8 | planned | Relief from the luma gradient: depth, light angle, threshold. |
| `metallic` | v0.8 | planned | Inflated chrome/metal: bevel plus chrome ramp, scratches, patina, light angle. |
| `powder` | v0.8 | planned | Shape thrown as pigment powder: clumps, dust, radial spray, smoky haze. |
| `haze` | v0.8 | planned | Rough photocopied ink: blurred tone, smoky haze, chaotic stipple. |
| `speckle` | v0.8 | planned | Random ink speckle. |
| `receipt` | v0.8 | planned | Thermal-paper print failures: ghosting, streaking, faded bands. |
| `carbon_copy` | v0.8 | planned | Offset, ghosted carbon-copy print. |

## 3d

| name | phase | status | description |
| --- | --- | --- | --- |
| `heightfield` | v0.7 | planned | Luma as height over a tessellated quad; lines / grid / dots / solid modes; orbit + zoom drag. |

## composition

| name | phase | status | description |
| --- | --- | --- | --- |
| `text` | v0.9 | planned | Multi-line text overlay with bundled fonts: colour, size, position, rotation. |
| `collage` | v0.9 | planned | Second-image layer: blend mode, opacity, chroma key, crop + pixel offset, solid rectangles. |
| `frame` | v0.9 | planned | Pipeline output as a frame around a second image. |

## data corruption (CPU)

| name | phase | status | description |
| --- | --- | --- | --- |
| `jpeg_glitch` | v0.10 | planned | Re-encode, flip non-header bytes, decode: block bleed, chroma smear, macroblock drift. |
| `png_glitch` | v0.10 | planned | Re-encode, swap scanline filter bytes, optional IDAT truncation: long streaks. |
| `byte_bend` | v0.10 | planned | Raw bytes through small DSP (echo, low-pass, reverb). |
| `ascii` | v0.10 | planned | Character-cell mosaic: charset, columns/rows, copy-as-text export. |
| `emoji` | v0.10 | planned | Emoji mosaic from a precomputed colour lookup. |
| `madness` | v0.10 | planned | Overlapping, rotated clouds of ASCII glyphs. |
| `nasdaq` | v0.10 | planned | Dense stock-ticker typographic texture. |

## fractal

| name | phase | status | description |
| --- | --- | --- | --- |
| `escape_time` | v0.12 | planned | Mandelbrot / Julia / Burning Ship / Tricorn, source sampled at an orbit-trap point. |
| `kaleidoscope` | v0.12 | planned | Kaleidoscopic IFS: fold UV space N times and sample through it. |
| `droste` | v0.12 | planned | Logarithmic-spiral recursion of the image into itself. |
| `menger` | v0.12 | planned | Cantor / Sierpinski subdivision: sample or punch out. |
| `newton` | v0.12 | planned | Newton basins of `z^n - 1` pick hue, converged point samples the image. |

## shape

Effects that grow structure around or along a shape (threshold of the input,
painted mask, or `text` output), built on a shared distance-field prepass.

| name | phase | status | description |
| --- | --- | --- | --- |
| `aura` | v0.13 | planned | Electric aura: rings, bands, swollen silhouette, blocks; tight and wide layers. |
| `glitchy` | v0.13 | planned | Glitch displacement bounded by the shape. |
| `fingerprint` | v0.13 | planned | Ridge whorls following the shape. |
| `beads` | v0.13 | planned | Beads strung along the shape. |
| `ants` | v0.13 | planned | Ant trails crawling over the shape. |
| `lattice` | v0.13 | planned | Lattice structure filling the shape. |
| `airbrush` | v0.13 | planned | Soft airbrushed glow along the edges. |
| `vessel` | v0.13 | planned | Branching vessels through the shape. |
| `lightning` | v0.13 | planned | Lightning bolts arcing from the shape. |
| `webbing` | v0.13 | planned | Web strands spanning the shape. |
| `spikes` | v0.13 | planned | Biomechanical spikes per connected component. |
| `root_rot` | v0.13 | planned | Rotting roots growing out of the shape. |
| `hyphae` | v0.13 | planned | Fungal mycelium: branching, looping cords, rootlets, spores. |
| `strata` | v0.13 | planned | Layered contour bands following the shape. |
| `bones` | v0.13 | planned | Directional skeleton bones along the shape. |
| `mud` | v0.13 | planned | Thick mud coating the shape. |
| `noodles` | v0.13 | planned | Tangled noodle strokes filling the shape. |
| `crack` | v0.13 | planned | Cracks splitting the shape. |
| `comb` | v0.13 | planned | Parallel combed strokes following a flow field. |
| `bristle` | v0.13 | planned | Bristle-brush fibres. |
| `hairy` | v0.13 | planned | Hair growing from the edges. |
| `scribble` | v0.13 | planned | Scribbled pen fill. |
| `terrain` | v0.13 | planned | Terrain contour lines. |
| `wire_net` | v0.13 | planned | Wire mesh over the shape. |
| `acoustic` | v0.13 | planned | Chladni standing waves: nodal lines, or driven plate with settling sand. |
| `automata` | v0.13 | planned | Cellular automata (classic, larger-than-life): cell size, steps, survive/birth bounds. |
| `scatter` | v0.13 | planned | Scattered dots with Lloyd relaxation; user dot textures via texture input. |
