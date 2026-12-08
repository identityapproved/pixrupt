# pixrupt Roadmap

Phased plan for pixrupt beyond the v0.1 milestone (the single-effect proof:
load an image, one live WGSL effect, export). This document is the post-milestone roadmap: what ships
in each release, in an order where the architectural pieces land *before* the
features that need them.

All effect names here are generic, descriptive glitch-art terminology. pixrupt
is its own thing — not a clone of, and not positioned against, any specific
product.

Each effect leads with its **name** (the label shown in the UI), followed by a
longer description in parentheses. Names are short lowercase identifiers
(`[a-z0-9_]`, words joined by `_`, at most 12 chars); the Rust source keeps a
clear ascii enum (e.g. `Effect::ChannelShift`) and maps it to the name. The
full catalogue, shipped and planned, lives in [`EFFECTS.md`](EFFECTS.md);
add an effect there when it enters a phase here.

**Picking this up cold?** Read [Current state](#current-state-done) for what
exists, then the [Implementation playbook](#implementation-playbook) — a
codebase map, step-by-step recipes for the two kinds of effect, the invariants
that must not break, and the per-branch workflow. The phase sections below are
the *what*; the playbook is the *how*, and following it literally is enough to
keep the architecture intact.

## Design principles

- **GPU-only image processing.** Every effect runs on the GPU. Most are a
  single WGSL fragment shader on the wgpu canvas; the few that are awkward as
  a fragment pass (pixel sort, flood fill) become **compute** shaders in the
  same pipeline — still one execution model, still no readback. The single
  exception is byte-level corruption (v0.10), which has to run an actual
  JPEG/PNG codec and therefore cannot be a shader at all. CPU code otherwise
  exists only for *authoring input* — the brush turning mouse drags into mask
  texels (`src/brush.rs`) — never for pixels in the effect chain.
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
- `main` always builds, always runs, goldens always green (`cargo test` —
  the harness has existed since v0.3.x).

## Distribution & funding (parallel track)

Runs beside the feature phases from v0.6 on; nothing here blocks or waits
for an effect phase. The big announcement waits for the first downloadable
build.

**Model (decided 2026-12-08):**

- Source is free, always (GPL-3.0-or-later; GitHub canonical with issues, CI
  and releases since 2026-12-08, Codeberg a read-only mirror). The CLA keeps
  the copyright with the project, which keeps paid stores and a later
  commercial licence possible.
- **Linux binaries are free**: GitHub Releases, AUR, Flathub,
  Gentoo, Void, Nix.
- **itch.io**: every official build pay-what-you-want, as an "in
  development" page with devlogs per release.
- **Donations**: Liberapay, Ko-fi, GitHub Sponsors; a README "Support"
  section and `FUNDING.yml` once the accounts exist.
- **Windows** builds ship unsigned first (SmartScreen warns until the file
  gains reputation); code signing only if sales justify it. **Steam** later
  needs the $100 Steam Direct fee but no code signing.
- **macOS** is long-term (needs a Mac to test and a paid Apple developer
  account to notarize).

**Groundwork, in order:**

- **Repo basics** -- forge descriptions and topics pairing "pixrupt glitch
  art" (the bare name is taken by an unrelated app), `Cargo.toml`
  keywords/categories, README status line. Hero screenshot and
  before/after examples once own or CC0 source images exist (`docs/media/`).
- **Linux release binaries** -- tag-triggered GitHub Actions: x86_64 build +
  sha256 checksums attached to the GitHub Release.
- **Windows build** -- builds and runs (home dir lookup, paths, file
  chooser), CI artifact, upload to itch with `butler`.
- **Packages** -- AUR (`pixrupt` source + `pixrupt-bin`), Flathub, Gentoo
  ebuild (overlay first), Void `xbps-src` template, Nix (flake, then
  nixpkgs), crates.io (`cargo install pixrupt`; trim the package with an
  `include` list, goldens stay out).
- **Home page** -- one page on GitHub Pages (gallery, downloads, features),
  submitted to Google Search Console.
- **Announce with the first binary release** -- art communities with images
  made in pixrupt (r/glitch_art, r/generative, Mastodon #glitchart); r/rust
  weekly thread, r/linux, This Week in Rust, egui showcase, Show HN /
  Lobsters; AlternativeTo (vs Photomosh, Glitch Lab) and awesome lists.

## Current state (done)

Everything through **v0.6.0** is shipped and tagged: image I/O with in-app
dialogs, the multi-effect stack pipeline (ping-pong intermediates,
dynamic-offset uniforms), declarative param specs driving a generated UI +
randomize + `.pixrupt` serialization, snapshot undo/redo, the golden-image
regression harness, the brush-mask system (generic compose pass + CPU brush +
map effects), compute and iterative passes, and 29 effects across five
categories. [`EFFECTS.md`](EFFECTS.md) lists every effect; `CHANGELOG.md`
the tag history. The next required work is **v0.6.x** (pixel-sort performance
and compute colour precision), which blocks v0.7.

## Implementation playbook

How to continue this codebase without re-deriving its conventions. The
architecture is deliberately mechanical: most future work is one of the
recipes below. Follow them literally; the compiler and the test suite enforce
most of the invariants.

### Codebase map

Seven source files, ~6k lines. What lives where, and what each one is allowed
to know about:

- `src/main.rs` (~1.3k) — eframe app struct `Pixrupt` + all UI. Owns the stack
  (`Vec<StackEntry>`), undo/redo history, session masks (`HashMap<u64, Mask>`),
  brush settings, the picker/save dialogs, canvas interaction routing (paint vs
  drag vs randomize), and keyboard shortcuts. This is the only file that knows
  about egui layout.
- `src/effects.rs` (~1.5k) — every uniform struct, the `Effect` / `EffectKind`
  dispatch enums, the `ParamSpec` system, the generated param UI, randomize,
  the multiplier, and `CanvasDrag`. No GPU types beyond `bytemuck`. This is
  where an effect *is*.
- `src/renderer.rs` (~1k) — all wgpu: pipelines per kind, bind-group layouts,
  the ping-pong `StackTargets`, mask/map textures, `encode_stack`, offscreen
  `render_to_rgba` for export, and the `egui_wgpu` callback. Knows nothing
  about which effect does what — it only moves bytes and binds textures.
- `src/brush.rs` (~200) — pure CPU: `Mask` (R8 + dirty flag), `Brush`
  (radius/hardness/flow/erase), dab and stroke math. No GPU, no UI, fully
  unit-testable.
- `src/project.rs` (~230) — `.pixrupt` (de)serialization over `ParamSpec` keys,
  schema versioning, image hashing.
- `src/picker.rs` (~265) — the in-app file browser (load + save dialogs).
- `src/golden.rs` (~270) — test-only regression harness (headless wgpu device,
  fixture generator, render/readback/compare, `UPDATE_GOLDEN` regen).

The layering rule that keeps this mechanical: **`renderer.rs` never matches on
a specific effect**, and **`effects.rs` never touches wgpu**. Every crossing
between them goes through `uniform_bytes()`, `EffectKind::ALL`, and
`shader_source()`.

### Slicing a phase into branches

Phases ship as a sequence of small topic branches, each independently
reviewable and mergeable, in dependency order: **architecture first, then the
features that consume it**. v0.4 went pipeline -> stack UI -> undo -> project
file; v0.5 went mask compose (renderer only, no user-visible change) -> brush
painting (UI) -> one branch per new effect. Keep to that shape: a branch that
changes the renderer should land and be verified by goldens *before* the
branch that adds a feature on top of it. One logical change per branch, and a
branch that only adds an effect should touch only the files in the recipe
above.

### Recipe: add a single-pass GPU effect

This is ~90% of all remaining effect work. Every dispatch point enumerates
`EffectKind::ALL`, so the renderer, golden harness, picker UI, and `.pixrupt`
round-trip all pick a new effect up from the enum arms alone. Copy the most
recent effect (`SliceRepeat` is a clean template; `git show` its branch
merge) and adjust:

- `shaders/<slug>.wgsl` — copy an existing shader; keep the `Uniforms` struct,
  the three bindings (`0` uniform, `1` texture, `2` sampler), and the
  fullscreen-triangle `vs_main` verbatim; write only `fs_main`.
- `src/effects.rs`, in order of appearance in the file:
  - `<Name>Uniforms` struct: `#[repr(C)]`, `derive(Copy, Clone, Pod,
    Zeroable)`, **every field `f32`** (specs address fields by f32 slot
    index), padded to a 16-byte multiple, total size **at most 64 bytes**
    (`renderer::UNIFORM_BUFFER_SIZE` — one dynamic-offset slice per entry).
    Field order must match the WGSL `Uniforms` block byte-for-byte. Booleans
    and choices are f32-encoded (`0.0` / `1.0` / option index).
  - `impl Default` with tasteful defaults — the defaults are the golden
    baseline and the first thing a user sees.
  - `EffectKind` variant + arms in: `CATEGORIES` (picker grouping), `ALL`
    (bump the array length literal), `label()` (name from `EFFECTS.md`), `subtitle()`
    (one-line description), `shader_source()` (`include_str!`), `default_effect()`,
    `specs()`.
  - Spec table in `specs()`: a **named `const`** (`const FOO: &[ParamSpec]`)
    — a bare `&[...]` of const-fn calls does not promote to `'static`. Mark
    magnitude params `.scales()` (global multiplier applies); leave counts,
    levels, positions, toggles unscaled. Override randomize ranges with
    `.rand(lo, hi)` where the full slider range would be obnoxious.
  - `Effect` enum variant + arms in `kind()`, `uniform_bytes()`,
    `uniform_bytes_mut()`.
  - Optional: `impl CanvasDrag for <Name>Uniforms` + arms in `Effect::drag()`
    and `Effect::draggable()` if a canvas drag should manipulate it.
  - The `#[cfg(test)] mod tests` **must stay the last item in the file**
    (clippy `items_after_test_module`).
- Golden baseline: `UPDATE_GOLDEN=1 cargo test golden` writes the active
  adapter's baseline. CPU/lavapipe uses `tests/golden/<slug>.png`; hardware
  adapters write sparse overrides under
  `tests/golden/<driver>-<vendor>-<device>/` only when they exceed the
  reference tolerance. **Every pre-existing baseline for that adapter must
  come out byte-identical** -- `git status tests/` showing only the new file is
  the proof the change touched nothing else. Commit the new PNG.
- `EFFECTS.md`: set the effect's status to `shipped`; `README.md`: bump the
  effect count.
- Verify: `cargo test` (the `specs_match_uniform_layouts` test catches
  spec/struct drift), `cargo clippy`, `cargo fmt`.

What you do **not** touch: `renderer.rs`, `main.rs`, `project.rs`, the picker,
undo, serialization. If adding an effect seems to need edits there, stop —
either it is a map or compute effect (below) or the design is wrong.

### Recipe: add a map effect (painted texture as input)

For effects that consume the entry's brush-painted R8 texture as data (like
`distort`'s height field) rather than as a compose mask:

- Add the kind to `EffectKind::uses_map()`. That alone routes it: the
  renderer builds its pipelines on the 4-binding `map_layout` (common three +
  map at `@binding(3)`) and binds the entry's painted texture — or the 1x1
  zero map while nothing is painted — into the effect pass, skipping the
  mask compose.
- The shader declares `@group(0) @binding(3) var map_tex: texture_2d<f32>;`
  and must be an exact passthrough when the map is all zero (that invariant
  is what the `warpmap.png == none.png` baseline check proved).
- No `main.rs` changes: the brush button, dirty-upload, and id plumbing on
  every stack entry already feed it.

### Invariants (do not break)

- `main` always builds, clippy-clean, goldens green. Golden regens are a
  deliberate act: regenerate, then verify pre-existing files are
  byte-identical before committing.
- Uniform structs: all-f32, 16-byte-multiple size, <= 64 bytes, WGSL-layout
  identical. `vec2<f32>` fields sit at 8-byte-aligned offsets.
- The sampler repeats (cyclic glitch aesthetic) — shaders must **not** clamp
  sample coordinates.
- Masks/maps are session-side data keyed by `StackEntry.id` (`0` =
  unassigned; `main.rs` allocates from `next_id`). They stay **outside** undo
  history and outside `.pixrupt` schema v1 by design.
- `.pixrupt` compatibility: spec `key` strings are the serialization schema.
  Never rename a shipped key or reuse a kind slug; unknown keys are ignored
  on load, unknown kinds error by name, newer `pixrupt` field refuses.
- Undo: structural stack edits (add / remove / reorder / toggle / clear) are
  immediate own steps; param edits coalesce until pointer release
  (`history_tick` in `main.rs`). New UI that mutates the stack must go
  through `push_undo` the same way.
- Styled ids (`bloom_burn`) are display strings only; Rust enums, slugs, file
  names, and branch names stay plain ascii.

### Workflow ritual (per branch)

- Cut `<type>/<area>-<slug>` from latest `main`; never commit work to `main`
  directly (governance files `LICENSE` / `CLA.md` excepted).
- Commit with `git commit -s`, imperative subject, staged **by path**. No
  `Co-Authored-By` trailers.
- Hand the branch to the user for review, and stop. On their go-ahead,
  `git merge --no-ff` into `main`, delete the branch, re-run tests +
  clippy on `main`.
- The user pushes from their own terminal (the session has no ssh-agent) and
  approves any new dependency or network operation **before** it happens.
- Phase complete = release: `chore/meta-release-v0-x` branch, `Cargo.toml`
  bump (patch = effects, minor = architecture), one-line `CHANGELOG.md`
  entry, `README.md` status refresh, merge, annotated tag `v0.x.0` on the
  merge commit.

---

## v0.2 — Effect abstraction + channel/color basics — **SHIPPED**

**Goal:** turn the hard-coded single-effect path into a reusable pattern and add
the first cluster of cheap shader effects.

- **Architecture:** introduce an `Effect` trait (`apply(encoder, input_tex,
  output_tex, uniforms)`); the current chromatic path becomes the first impl.
  Add an effect-selection dropdown in the side panel.
- **Effects (WGSL fragment shaders):**
  - **`rgb_shift`** (Channel Shift) — generalize chromatic aberration to independent
    per-channel UV offsets (`r_offset`, `g_offset`, `b_offset`) with a
    channel-pairing mode (RGB / CMY / …).
  - **`invert`** (Invert) — `1.0 - rgb` (full-image; brush-masked variant arrives in
    v0.5).
  - **Tone adjustments** (standard luma/HSV ops):
    - **`grayscale`** (Grayscale) — desaturate to luma.
    - **`hue_rotate`** (Hue rotate) — rotate hue around the color wheel.
    - **`saturation`** (Saturation) — scale chroma.
    - **`brightness`** (Brightness) — additive/multiplicative luma.
    - **`contrast`** (Contrast) — expand/compress around mid-gray.

## v0.3 — Distortion & displacement — **SHIPPED**

**Goal:** the shader-based distortion family.

- **Architecture:** settle the per-effect uniform-struct pattern (one
  `#[repr(C)]` struct + one WGSL file + register), so adding an effect is
  mechanical.
- **Effects:**
  - **`wave`** (Wave / Sine Distortion) — `uv.x += sin(uv.y * freq + phase) *
    amplitude`; axis-selectable.
  - **`block_shift`** (Block Displace) — quantize UV to a block grid, hash each block,
    offset by `hash * displacement`. Uniforms: block size, displacement, seed.
  - **`pixelate`** (Pixelate) — `uv = floor(uv * n) / n`. Full-frame now; brush variant
    in v0.5.
  - **`posterize`** (Palette Quantize / Mosaic) — pixelate with a configurable color
    count and optional grain/diffuse pre-pass.
  - **`mirror`** (Mirror / Reflect) — UV reflection across a configurable line.
  - **`warp`** (Warp) — radial-falloff UV displacement at a clicked point
    (brush-driven accumulation in v0.5).

## v0.3.x — Golden-image harness + toolchain pin — **SHIPPED**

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
    variance), not byte-exact. Larger stable differences use sparse adapter
    profiles keyed by driver and PCI id, falling back to the lavapipe reference
    for images without an override.
  - `UPDATE_GOLDEN=1 cargo test` regenerates the active adapter's baselines; a
    regen must be a deliberate, reviewed act.
  - The reference set runs on lavapipe (the original dev laptop's software
    Vulkan); hardware profiles keep the same checks usable on other machines.

## v0.4 — Effect-chain pipeline + undo/redo — **SHIPPED** (keystone)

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
  - **Undo/redo** — history over `(add | remove | reorder | toggle |
    param_change)`; snapshots of the (small, `Copy`) stack, not textures;
    param changes coalesce per pointer-drag so a slider sweep is one step.
    - DONE: reset became the stack panel's `clear` button — clears the whole
      chain and is itself undoable (the old single-effect `reset` TODO).
  - **Project file** — `.pixrupt` = versioned JSON (image path/hash + ordered
    effect list + uniforms + canvas size).
- **Effects — SHIPPED EARLY** (landed as single-pass effects before the stack):
  **`crt`** (Scanlines / CRT), **`halftone`** (Halftone — Bayer + dot-screen),
  **`dither`** (Dither — ordered Bayer; error-diffusion is serial and stays
  unshipped until it can be a compute pass, see v0.6),
  **`threshold`** (Threshold — 1-bit luma cut). Remaining v0.4 work is the
  stack / undo / project-file architecture itself.

## v0.5 — Brush-mask system + painted effects — **SHIPPED**

**Goal:** the painted half of the interaction model.

- **Architecture:** an `R8` mask texture per effect, painted via mouse drag;
  brush settings (radius, hardness, flow, additive vs clamped accumulation);
  each stack entry gets an optional mask the shader multiplies against.
- **Effects:** **`bloom_burn`** (Bloom/Burn — mask-driven saturation + bloom),
  accumulated **`distort`** (Warp map — painted "warp map" texture), **`slice_repeat`** (Slice Repeat —
  sample a 1-D slice and stretch along the drag vector), painted **`invert`** /
  **`rgb_shift`**.
- **As built:** masking became a generic compose pass (`shaders/mask_mix.wgsl`,
  `out = mix(prev, effected, mask)`) instead of per-shader mask code, so
  *every* effect is maskable with zero WGSL changes — "painted `invert` /
  `rgb_shift`" fell out for free. The accumulated warp shipped as **`distort`**:
  the painted texture consumed as a height field via the map-effect path
  (`EffectKind::uses_map()`), displacing UVs along the paint's gradient.
  Brush engine is CPU-side (`src/brush.rs`), masks capped at 1024 long edge.

## v0.6 — Pixel sort + analog pack (compute-pass support) — **SHIPPED**

**Goal:** the most-requested glitch-art effect plus the analog-tape family.

- **Architecture:** add **compute-pass support** — an effect may declare itself
  compute-side, in which case the stack dispatches a compute pipeline over a
  storage texture instead of drawing a fullscreen triangle. Opt-in per kind;
  the fragment path is untouched.
- **Why compute and not CPU:** pixel sort is the only v0.6 effect that does not
  fit a fragment shader, because a fragment shader cannot write a whole run of
  pixels from one invocation. That is a *parallelism* mismatch, not a reason to
  leave the GPU. Going through the CPU would mean a blocking readback, a
  cache-and-invalidate layer, an upload back, and eventually a worker thread —
  a large amount of machinery to make something slower. A compute pass stays in
  the same encoder, same submit, no readback, and reuses everything the stack
  already does.
- **Design sketch (the part to get right before writing any effect):**
  - Declare it like the map path: `EffectKind::is_compute()`, a `matches!` next
    to `uses_map()`. Everything else keys off that one predicate.
  - Compute entries need `STORAGE_BINDING` added to the intermediates' usage
    flags in `upload_texture`, and a storage-texture bind-group layout
    (`texture_storage_2d<rgba8unorm, write>` for the output, a sampled texture
    for the input) alongside the existing effect layout.
  - `encode_stack` grows a branch: `begin_compute_pass` +
    `dispatch_workgroups(w.div_ceil(gx), h.div_ceil(gy), 1)` instead of
    `begin_render_pass` + `draw`. Same input/output intermediates, same
    ping-pong parity, same uniform slice with its dynamic offset — so masking
    and chaining keep working unchanged.
  - Storage textures cannot be sRGB. The intermediates are `Rgba8UnormSrgb`
    today; a compute entry either writes through an `Rgba8Unorm` view of the
    same texture (add it to `view_formats`) and does the sRGB transfer in the
    shader, or the intermediates move to linear with the conversion at the
    final resample. Decide this **on the architecture branch** — it is the one
    thing that can silently shift every existing golden.
  - **`pixel_sort` shape:** one invocation per row (or column), looping the row
    serially — dispatch `height / 64` workgroups of 64. Runs are
    threshold-bounded and short, so an insertion sort per run is fine; no
    bitonic machinery. Sorting in place needs the row readable and writable,
    so either use a storage buffer for the working row or ping-pong through
    `tmp`.
  - Goldens cover compute effects for free — same `render_to_rgba` path, since
    the dispatch is just another entry in the encoder.
- **Suggested branch order:** `refactor/renderer-compute-stage` (the hook
  alone, `is_compute()` false for every kind, all goldens byte-identical — a
  no-op change the harness can prove, including the sRGB decision above) ->
  `feat/effects-pixel-sort` (`pixel_sort`, first compute effect) -> one branch per
  fragment effect below. `smear` / `rgb_smear` additionally want an effect to run
  its own pipeline N times; if so, land that as a small
  `refactor/renderer-iterative-passes` branch (an `Effect::passes()` count the
  stack loop honours) before the effects that need it. *Landed* alongside
  `smear`/`rgb_smear`: the count reads from the instance uniforms so it is a
  slider, clamped to `renderer::MAX_PASSES`.
- **Effects:**
  - **`pixel_sort`** (Pixel Sort) (compute) — find runs of pixels above/below a
    brightness/saturation/hue threshold, sort each run by a chosen key.
    Threshold modes: by light, dark, bright-run, dark-run. Uniforms:
    direction, key, threshold, min/max run length. **Shipped with a known
    performance problem — see v0.6.x below; it must be optimized before v0.7.**
  - **`tape`** (Analog Tape) — composite shader: chroma bleed (blur Cb/Cr
    horizontally), horizontal jitter, a head-switch tear band, fixed tape grain.
  - **`smear`** (Directional Smear) — iterative ping-pong; `current = mix(previous,
    current, decay)` displaced along a chosen direction; optional fade-to-gray
    variant.
  - **`rgb_smear`** (Channel Smear) — directional smear per channel, no gray fade.
  - **`moire`** (Moiré) — frequency-grid interference (`cos(uv.x*fx) *
    cos(uv.y*fy)`) mixed with the source.
  - **`grain`** (Grain) — seeded hash noise blended over the image. Uniforms:
    amount, size (1-px vs clumpy), monochrome vs per-channel, blend mode
    (overlay / soft-light / add), seed.
  - **`motion_blur`** (Motion Blur) — directional N-sample line blur along an
    angle. Uniforms: angle, distance, optional asymmetric fade (trail).

## v0.6.x — `pixel_sort` optimization — **REQUIRED, blocks v0.7**

**Goal:** make pixel sort usable on modest hardware. As shipped it stalls the
whole app on a low-power laptop (the dev machine, on software Vulkan), which
makes the flagship v0.6 effect effectively unusable there. This is not a
polish item to defer to the v1.0 performance pass.

**Why it is slow.** The shipped shader runs one invocation per *pixel*, and
each invocation walks its whole run twice (to find both ends) and then reads
every run member again to compute its rank — roughly `3 * max_run` texture
loads per pixel. At the default `max_run` of 96 on a 1080p image that is on
the order of 600M texture loads per frame, re-done every frame the canvas
repaints. The work is also almost entirely redundant: every member of a run
independently rediscovers the same run bounds and re-ranks the same members,
so the same run is processed `run_len` times over.

**Fixes, in order of payoff:**

- **DONE — One invocation per row (or column), not per pixel.** The algorithmic fix,
  and the one that removes the redundancy: a per-row invocation walks the line
  once, finds each run once, sorts it once, and writes the results. That is a
  factor of `run_len` less work — around two orders of magnitude at default
  settings. It needs somewhere to hold a working row: a storage buffer sized
  `w * h` (8 bytes per pixel: packed colour + key) is the simple choice, or
  workgroup shared memory for lines short enough to fit its 16 KB budget.
  Dispatch becomes `lines / workgroup_size` instead of a 2-D tile grid.
  *Landed:* a `vec2<u32>` (packed colour + bitcast key) scratch buffer per
  pixel, `ComputeDispatch::PerLine` so the renderer picks the 1-D dispatch
  without knowing the effect, and a stable insertion sort per run — which
  reproduces the per-pixel version's permutation exactly, so all three
  `pixelsort*.png` baselines passed untouched. Measured 950ms -> 260ms per
  frame at 1920x1080 on lavapipe (3.7x). Less than the two orders of magnitude
  predicted above: the sort itself is now the cost, not the run walking, and
  per-line parallelism is far narrower (1080 invocations instead of 2M), which
  matters more on a wide GPU than on software Vulkan.
- **Precompute the sort key into its own texture.** A cheap fully-parallel
  pass writes one scalar per pixel (`R32Float`), so the walk and the sort read
  a single channel instead of re-deriving luma/saturation/hue from RGB on
  every one of those loads. Cuts the per-load cost, and removes the hue
  branch from the hot path.
- **DONE — Cache the result and recompute on pointer release.** A compute entry's
  output is a pure function of its input pixels and its uniform bytes, so
  cache the produced texture and invalidate on a hash of those. The undo
  history already has exactly the signal needed (`history_tick`'s
  pointer-release coalescing), so dragging a slider would recompute once on
  release instead of every frame. This is general — it helps every expensive
  effect, not just this one — and is the single biggest win for *interactive*
  feel as opposed to raw throughput.
  *Landed:* `RenderResources::plan_compute` walks the stack once per frame
  building a *chain* hash — each entry folds in the previous entry's hash plus
  its own kind, uniform bytes, pass count and mask generation — so an entry's
  key changes exactly when the pixels feeding it do. Each compute entry gets
  its own `STORE_FORMAT` cache texture (rather than sharing `store_view`, which
  a later compute entry would clobber) and the dispatch writes straight into
  it, so a hit costs nothing beyond the copy pass that was always there. The
  pointer-up signal is passed through `EffectCallback::settled`: a stale cache
  is shown as-is for the length of a gesture and recomputed once on release,
  except on the very first frame, where there is nothing to show yet. Export
  and the goldens pass `use_cache: false` to `encode_stack` and always
  dispatch, so every baseline is unchanged.
- **Bounded preview resolution.** Render the interactive preview at a capped
  long edge and export at native resolution. This was deliberately dropped
  when the external plan was merged (v0.3.x), on the grounds that the stack
  should stay honest about what it renders; a stalling app on modest hardware
  is the evidence that argues for reconsidering it. If adopted, it must apply
  to the preview only, with export always at source resolution, and the
  goldens must keep testing the native path.
- **DONE — Compute colour precision.** A compute entry's result goes through an 8-bit
  *linear* hop (the `Rgba8Unorm` storage scratch, plus any 8-bit packing the
  shader does), and 8-bit linear is coarse in the shadows where 8-bit sRGB is
  fine. Measured: a compute effect that passes its input straight through still
  differs from the source by up to 6/255 per channel, concentrated almost
  entirely in the darkest fifth of the image (~4400 pixels of a 256x256 fixture
  vs 11 in the brightest fifth). Fix: move `STORE_FORMAT` to `Rgba16Float`
  (storage-capable in core WebGPU) and stop packing colour to 8 bits in
  scratch - keeping scratch at 8 bytes per pixel by storing (source index,
  key) and re-loading the texel at scatter time, rather than widening it.
  Affects every compute effect, not just the sorts.
  *Landed:* `STORE_FORMAT` is `Rgba16Float`, and neither sort packs colour any
  more. `micro_sort` stores (source index, key) as sketched, because it permutes
  its slice in place and the index has to travel with the key; `pixel_sort` never
  permutes — its scatter reads the slice in source order, so slot `k` always
  describes pixel `k` — and its scratch drops to a bare `u32` key.
  `COMPUTE_SCRATCH_STRIDE` stays at 8, sized for the wider of the two.
  A compute passthrough over a full 256x256 per-channel sweep now reproduces
  its input exactly: worst delta 0/255 and no pixel off at all, against 6/255
  and 34403 of 65536 pixels off before, pinned by
  `compute_passthrough_preserves_colour`. Cost is ~8% throughput (37.3ms ->
  40.4ms for `pixel_sort` at 1920x1080 on an RX 580) and doubled store/cache
  texture memory. The seven compute goldens moved by exactly the quantization
  being removed — bisected: with the new scratch scheme and the old 8-bit
  store every baseline still passed, so the sort permutation is bit-identical
  and the whole delta is colour.
- **Interim mitigations, cheap to land immediately:** lower the default
  `max_run` (each halving is a direct halving of cost), and/or scale the
  effective cap by image resolution so the per-frame budget stays roughly
  constant as images get bigger.

**Verification:** the goldens pin correctness, so the optimization is provable
— an invocation-per-row rewrite must reproduce `pixelsort*.png` within
tolerance. Land the algorithmic fix and the caching as separate branches, each
with the baselines unchanged.

## v0.6.y — `tape` tear shape — open, not blocking

**User feedback (2026-07-30, deferred to the next machine):** the *number* and
placement of tracking tears is right, but the tear itself does not look right.
Reworking the band's shape is open work; it does not block v0.7.

**What is there now** (`shaders/tape.wgsl`): each tear is a horizontal band of
hashed position and height, applying a horizontal `shift` that ramps linearly
from full magnitude at the band's top edge to zero at its bottom
(`1.0 - db / height`). Constant across the band's width, no vertical
displacement, both band edges perfectly horizontal.

**Why that reads wrong, and what to try** — each is independent, so land them
one at a time and judge each on its own:

- **Envelope.** A real tracking error snaps in and recovers slowly. Replace the
  linear ramp with an asymmetric envelope (near-instant attack over the first
  line or two, exponential decay over the rest).
- **Torn edges.** The band's top and bottom are currently exact scanlines. A
  tear starts and ends part-way along a line, so the boundary should be a
  jagged/diagonal edge — jitter the per-line shift onset with a hash of `y`, or
  displace the band's boundary by a low-frequency noise of `x`.
- **Vertical pull.** Only `x` moves today. A mistracked head also pulls content
  from a neighbouring field, so the band should sample a `y` offset as well —
  which is what makes a tear look like torn *tape* rather than a smeared row.
- **Dropout at the leading edge.** Signal is lost where the tear begins:
  a bright, desaturated, noise-filled streak on the first line or two, before
  the shifted content resumes.
- **Non-uniform magnitude within a band.** `shift` is one value per line; a
  slow horizontal wobble across the band's width would stop it reading as a
  rigid rectangle sliding sideways.

The head-switch band (`tear_pos`) stays fixed and stays a separate artifact —
see the shader header. Any rework here applies to the tracking tears only.
Goldens `tape.png` and `tape_even_tears.png` will need regenerating; check them
visually, since the whole point of the change is that the old look was wrong.

## v0.6.z -- UI redesign (terminal look, dark/light) -- open, not blocking

**Goal:** a keyboard-first, terminal-styled interface. Adapted from two
reference lo-fi effect apps researched in December 2026 (patterns, not their
look or names: pixrupt keeps its own palette and font choice). Every item is
egui and app state only -- no renderer change, goldens untouched -- so this
phase runs alongside v0.6.x and blocks nothing. One `ui` branch per item;
kittest UI tests follow each change.

- **`feat/ui-theme-chrome`** -- theme and panel chrome landed as one branch.
  `src/theme.rs`: Iosevka Term subset bundled from `assets/fonts/` (Latin,
  punctuation, arrows, box drawing; ~100 KB per weight, OFL in
  `assets/fonts/OFL.md`); `theme::Palette` with `LIGHT` / `DARK` (mono + one
  red accent, contrast-tested); square, shadowless `Visuals`; window follows
  the system theme, top-bar `[DARK]` / `[LIGHT]` flips it. Chrome: caps
  labels, `/EFFECTS` and `/STACK` headers, `[ ]` / `[*]` toggle rows,
  `[+]` / `[-]` category groups, solid `/LOAD` and `/EXPORT` buttons, text
  buttons (`[CLEAR]`, `[ON]`, `[X]`, `[RNDM]`), dashed panel edges,
  `theme::rule_slider` (dashed rule + block cursor + number box, click to
  focus, arrows step 1%). File chooser rewritten as a modal TUI list
  (`src/picker.rs`): `/LOAD` with cursor row, type-to-filter, j/k and arrow
  keys, sizes (long names elided); fixed-size panel; the list fills it, and
  narrows to 300 px on a file to show its preview beside it (decoded up
  to 1024 px on a worker thread after the cursor rests 150 ms, cached;
  `.pixrupt` shows its stack and source image); `/SAVE` with a list/name zone on Tab. Still
  open from the chrome list: `[X]` close on panels and the `new` badge
  (needs per-effect "added in" data).
- **Theme switcher** (later) -- more `theme::Palette` consts (catppuccin,
  dracula, rose-pine, ...) and a picker; the palette roles stay the same.
- **`feat/ui-param-rows`** -- rows read `label value+unit`: a unit field on
  `ParamSpec` (`px`, `%`, `x` multiplier, none). Drag to scrub, or type a value
  past the slider's soft range; cost knobs (iterations, samples, `max_run`)
  stay hard-clamped in the shader, per the v0.6.x lesson. Colours render as
  `#hex` inline once v0.8's colour param kind exists.
- **`feat/ui-history-panel`** -- `/history` lists the existing snapshot stack
  (`history_tick` in `main.rs`): click an entry to jump, pin and name one; the
  live head shows as `draft`. Session-only, like masks (outside `.pixrupt` v1).
- **`feat/ui-before-after`** -- a `[ ] show effect` toggle plus a hold key that
  renders the source with the stack bypassed. No stack mutation, no undo step.
- **`feat/ui-keyboard-hints`** -- Ctrl+O load and Ctrl+S export, with key-cap
  hints printed on the buttons; the empty canvas shows the flow line
  `load image -> stack effects -> export`.
- **`feat/ui-category-grouping`** -- moved here from v0.9: picker grouped by
  category with an alphabetical toggle.

## v0.7 — Pseudo-3D heightfield family

**Goal:** the visually distinctive 3D effects.

- **Architecture:** add a render-target type per effect (`Texture2D` vs
  `Mesh3D`); 3D effects request a depth buffer, allocated only on demand.
- **Design sketch:** the third and last architectural gate. A `Mesh3D` entry
  breaks two current assumptions: it needs a **vertex shader that is not the
  fullscreen triangle** (so `build_pipeline` grows a vertex-layout parameter
  and the primitive topology stops being the default triangle list) and a
  **depth attachment** on its pass. Keep both opt-in per kind, exactly like
  `uses_map()`, so the 2D path's descriptors are untouched — the goldens for
  every existing effect must stay byte-identical across this branch. The
  camera (orbit + zoom) is per-entry state that belongs in the uniform struct,
  driven through the existing `CanvasDrag` trait; a 3D entry still reads its
  input intermediate and writes the next one, so it composes with the stack
  and with masks like anything else.
- **Effects:** **`heightfield`** (heightfield 3D) — a shared vertex+fragment shader pair
  parameterized by render mode (**`lines`** lines / **`grid`** mesh-grid / **`dots`**
  point-cloud / **`solid`** solid-extrusion); the image is a
  luminance height-map over a tessellated quad; color by source, a chosen
  foreground color, or a spectral LUT. Orbit + zoom camera via drag. Optional
  transparent extrusion.

## v0.8 — Color maps, gradients, subpixel, edges + print & texture pack

**Goal:** the color/geometry pass, plus the print-shop / texture family.

- **Two prerequisites to land first, each its own small branch:**
  - **A colour param kind.** `ParamKind` has no `Color` variant yet, and
    `gradient_map` / `halftone` upgrades / `distress` all need one. It has to stay f32-slot
    addressed (three or four consecutive slots), keep `.pixrupt`
    round-tripping through spec keys, and pick a sane randomize behaviour.
    Do it as `refactor/effects-color-param` with an existing effect converted
    as the proof, not inside a new effect's branch.
  - **A blank-canvas source.** `camo` is the first **generator** — it needs no
    input image, so `main.rs` needs a "new canvas" option (size + fill colour)
    alongside image load, and the golden harness needs a case for it. Until
    that lands, generators cannot ship.
- **Exact-palette workflow.** Gaps found recolouring a logo into a fixed
  theme palette (8-stop ramps of given hex values) and building GRUB theme
  assets, a job that still needed ImageMagick: a mask from channel math, square
  10px pixel blocks, a gradient map, a remap that leaves only palette colours,
  and an RGB PNG for GRUB. Items below are marked *(exact-palette)*; the colour
  param kind gates the ones that take colours.
  - **Pixel-unit grid cells** *(exact-palette)* -- `pixelate`, `posterize` and `dither`
    size cells in UV (`floor(uv * n)`), so cells are rectangular on non-square
    images. Add a cell-size-in-pixels mode (square cells, any aspect) next to
    the existing cell count. Shared helper, one branch
    (`refactor/effects-pixel-cells`), existing goldens unchanged in UV mode.
  - **RGB PNG export** *(exact-palette)* -- export writes RGBA for everything
    but JPEG (`main.rs` save path). Add a "no alpha" option that writes
    8-bit RGB (PNG colour type 2); GRUB theme images and some other consumers
    reject or mis-render RGBA.
- **Export metadata: strip + tag.** Every exported image carries no source
  metadata (EXIF incl. GPS/camera/timestamps, XMP, IPTC, ICC, text chunks)
  and one pixrupt tag, `CORRUPTED WITH PIXRUPT XDD`. Today the strip holds by
  accident -- `save_image` encodes the raw readback via `image::save_buffer`,
  so nothing from the decoded source survives -- but nothing guarantees it,
  and v0.10 codec round-trips plus v1.0 WebP/TIFF export are where it would
  leak. Branch `feat/io-export-metadata`:
  - Tag per format: PNG `tEXt` `Software` + `Comment`; JPEG `COM` segment;
    GIF comment extension; WebP/TIFF (v1.0) EXIF `Software` /
    `ImageDescription`; BMP has no field, skip. Check what the `image` 0.25
    encoders expose first; fall back to the `png` crate already in the tree,
    or a post-encode splice of the JPEG `COM` segment after `SOI`.
  - Regression test: export each format, re-parse the container, assert the
    only metadata present is the tag (no `eXIf`/`iCCP`/`APP1`/`APP2`).
  - *Corrupt-metadata mode* (option, off by default): instead of empty, write
    a junk EXIF block (random tags, garbage values, the tag as `Make`) that
    still parses. Fits v0.10's "valid-invalid file" theme; can ship there if
    it outgrows this branch.
- **Effects:**
  - **`gradient_map`** (Gradient Map) — luma-indexed 1-D LUT; two-color custom + preset
    gradients (incl. **chrome / gold / steel** multi-stop ramps — the classic
    airbrush-metal look, pairs with `text` in v0.9); optional grain pre-pass.
    *(exact-palette)* Custom ramps must take N user stops (at least 8, hex
    entry), not just two colours, with an option to snap to the stops instead
    of interpolating between them.
  - **Palette remap** `palette_map` *(exact-palette)* -- snap every
    pixel to the nearest colour of a user list (hex entry, up to 16 slots),
    distance in linear RGB or OKLab; optional ordered dither between the two
    nearest entries. Unlike `posterize` (evenly spaced levels per channel), the
    output holds only the listed colours. Palette saved in `.pixrupt` via
    spec keys.
  - **Channel key** `channel_key` *(exact-palette)* -- grayscale mask from channel
    arithmetic, `clamp((a*R + b*G + c*B + offset) * gain)`, e.g.
    `(B - G) * 3` to pull a violet logo off white. Feeds `gradient_map` / palette
    remap downstream; output as luma, or into the entry's mask texture.
  - **Gaussian blur** `blur` *(exact-palette)* -- separable two-pass blur,
    radius slider. Pre-pass for keys and masks (`motion_blur` is directional only).
  - **`subpixel`** (Subpixel Grid) — sample the source at sub-pixel offsets weighted by
    an RGB-stripe / triad mask; multiple stripe modes.
  - **`edge`** (Edge Detect) — Sobel/Scharr; colorize by edge angle or a single
    color; invert toggle.
  - **`flood_fill`** (Flood Gradient Fill) (compute, iterative) — click to seed,
    tolerance slider, replace the region with a vertical two-color gradient.
    The region grows by ping-ponging a dilation pass until it stops changing
    (bounded iteration count), rather than a CPU queue walk.
  - **`hue_rotate`** (Hue Rotate) — slider-driven HSV rotation.
  - **`prism`** (Reflective Polygon Overlay) — draggable/resizable polygon that
    samples the image with a slight normal-map warp; background darken/solid-fill
    outside it.
- **Print & texture pack:**
  - **`erosion`** (Erosion / Dilation) — morphological min/max filter, the
    "distressed stamp" primitive. Uniforms: radius, iterations (multi-pass via
    the v0.4 ping-pong), erode vs dilate mode, optional pre-threshold for the
    eaten-away print look.
  - **`sketch`** (Sketch) — pencil-sketch: grayscale + inverted-blur
    color-dodge blend, optional edge-pass mix. Uniforms: detail, line weight,
    invert (chalk vs pencil).
  - **`halftone` upgrades** — extend the shipped halftone: screen angle, element
    shape (dot / line / square), grid (square / hex), foreground/background
    colors, invert.
  - **`camo`** (Camouflage / Pattern generator) — multi-octave value noise
    posterized into 3–5 palette bands. Uniforms: scale, octaves, palette
    (woodland / desert / urban / custom), softness, seed. First **generator**
    effect: works with *no* source image — requires a "new canvas" source
    option (blank canvas at a chosen size) alongside image load.
  - **`distress`** (Distress) — procedural grunge/scratch mask (seeded noise),
    applied as overlay or alpha punch-out (the vintage-tee print effect).
    Uniforms: texture preset, intensity, scale, mode, seed.
- **Reference-research additions** (December 2026; see `EFFECTS.md`). Same
  rules as the rest of v0.8: colour-taking effects wait for the colour param
  kind, mask-following ones use the existing per-entry mask.
  - **`adjust`** -- exposure, gamma, black point, white point, levels. Covers
    the "shared preprocessing" idea without new machinery: put `adjust`,
    `blur` and `grain` first in the stack.
  - **`recolor`** -- targeted colour replace: pick a colour, tolerance,
    replacement colour.
  - **`bevel`** -- relief lit from the luma gradient: depth, light angle,
    threshold. **`metallic`** builds on it: bevel + chrome `gradient_map` ramp +
    seeded scratches and patina, light angle.
  - Print failures: **`powder`** (clumps, dust, radial spray, haze),
    **`haze`** (photocopy toner: blurred tone, smoky haze, chaotic stipple),
    **`speckle`**, **`receipt`** (thermal ghosting, streaks, faded bands),
    **`carbon_copy`** (offset ghost print). All seeded.
  - Geometry: **`mix_mingle`** (irregular grid, swap similar-size pieces, warp
    each into its new cell), **`fckd_grid`** (jittered broken-grid
    displacement), **`displace`** (dot-grid displacement), **`duplicator`**
    (offset copies), **`transform`** (rotate, mirror-copy, radial copy,
    infinite mirror).
  - Screens: **`stippling`** (square cells on a regular or Benday grid: angle,
    X/Y squares, min/max width), **`gradients`** (blocky stepped gradients,
    rect or ellipse cells).
  - Merged upgrades to shipped/planned effects: **`halftone`** (regular /
    Benday grid, min/max dot, corner radius, step, noise, paper colour -- on
    top of the upgrades above); **`crt`** (monitor / TV / LCD type, barrel
    distortion, glow, bloom modes, R/B convergence offsets); **`dither`**
    (Floyd-Steinberg / Atkinson as a serial compute pass -- cost like
    `pixel_sort`, so it relies on the compute cache -- Bayer, a bundled
    blue-noise tile, random, colour mode); **`gradient_map`** (map by luma,
    hue or saturation, repetitions, posterize + noise); **`camo`** (woodland,
    tiger stripe, splinter, digital, flecktarn, dazzle; misprint, wear,
    relief; pattern follows the mask).

## v0.9 — Text + collage + frames + preset library

**Goal:** finish the composition surface.

- **Features:** **`text`** — multi-line, multi-font text overlay (bundled
  CRT/pixel/monospace fonts) with color/size/position/rotation; **`collage`** —
  second-image layer (collage) with blend mode, opacity, and chroma-key removal;
  **`frame`** — frame mode (pipeline output as a frame around a second image);
  *(exact-palette)* `collage` layer **crop + pixel offset** (place a crop of an
  image at x,y on a blank canvas) and a **solid rectangle** shape (fill colour,
  pixel rect) for laying out panels;
  bundled `.pixrupt` preset library. (Category grouping moved to v0.6.z.)
- **Texture input** (prerequisite, lands with `collage`'s second-image
  loading): generalize the 4-binding `map_layout` path
  (`EffectKind::uses_map()`) so an entry's map can be a loaded image, not only
  its painted mask. Unlocks `distort` driven by an image displacement map,
  **`patterns`** (geometric or user tile images in threshold cells), and user
  dot textures for `scatter` (v0.13). The image path is stored in `.pixrupt`
  next to the source reference.

## v0.10 — Data-corruption family (the one CPU phase, intentionally late)

**Goal:** authentic byte-level corruption — tedious to do well, so last.

**This is the only phase that leaves the GPU, and only because it must:** these
effects run a real JPEG/PNG codec over the encoded byte stream, which no shader
can do. That is why it sits last — the readback / cache / worker-thread
machinery a CPU stage needs is built once, here, for the effects that genuinely
require it, instead of being imposed on the whole pipeline in v0.6. Expect a
`refactor/renderer-cpu-stage` branch (stack split at a CPU entry, blocking
readback reusing the export path's row-padding handling, result cached and
invalidated on a hash of the entry's uniforms plus a source generation counter)
before the first effect below, and a `src/cpu.rs` of pure
`fn(&mut [u8], w, h, &Uniforms)` functions — no GPU, no UI types, unit-testable
like `brush.rs`.

- **Effects (all CPU; cache the encode/decode round-trip and debounce on a
  worker thread):**
  - **`jpeg_glitch`** (JPEG corruption) — re-encode the canvas, bit-flip/byte-shift random
    non-header bytes (respect segment markers to keep a "valid-invalid" file),
    decode back. Presets: block bleed, chroma smear, macroblock drift.
  - **`png_glitch`** (PNG stream corruption) — re-encode, swap filter bytes on random
    scanlines, optionally truncate IDAT, decode back (long horizontal streaks).
  - **`byte_bend`** (Raw Byte Bend) — run the raw image bytes through small built-in
    DSP (echo, low-pass, reverb) and write back — the real "audio-tool on a
    bitmap" technique.
  - **`ascii`** (ASCII Mosaic) — downscale to character cells, pick a glyph per cell
    by luma, render with a bundled monospace font.
  - **`emoji`** (Emoji Mosaic) — same, using a precomputed emoji-color lookup table.
  - `ascii` upgrades: character-set choice, columns/rows, optional borders,
    and copy-as-text export to the clipboard.
  - **`madness`** -- overlapping, rotated clouds of ASCII glyphs; **`nasdaq`**
    -- dense stock-ticker typographic texture. Both share `ascii`'s glyph
    rendering.

## v0.11 — Aesthetic preset packs

**Goal:** one-click finishing looks, mostly compositions of earlier effects.

- **Effects/presets:** refined **`threshold`** (Threshold — adjustable colors + soft
  variant); **`night_vision`** (night-vision — green tint + highlight bloom + lifted
  blacks + scanlines + grain); **`lofi`** (grunge/lo-fi — heavy grain, blown
  highlights, crushed blacks, NTSC chroma bleed, occasional tear, desaturated
  palette); **`vaporwave`** (cyberpunk / vaporwave — gradient map + chromatic
  aberration + scanlines). Shipped as `.pixrupt` presets.

## v0.12 — Fractal pack (image-driven fractals)

**Goal:** turn the source image into fractal structure, rather than generating
fractals that merely sit next to it. Every effect here is a single fragment
pass, so the pack needs **no new architecture** — it is placed late only
because two of its effects want v0.8's colour param kind and blank-canvas
source. It could move earlier if wanted; nothing after v0.8 blocks it.

**The idea that makes these "from image" and not wallpaper:** a fractal
iteration produces, for every output pixel, a *trajectory* through the complex
plane. Use a point on that trajectory as a texture coordinate and sample the
source there. The photo is then smeared along the fractal's own structure —
self-similar, infinitely detailed, and unmistakably made of the original
image. Escape-time colouring (iteration count -> palette) is the fallback for
the parts of the plane that never escape, not the main event.

- **Architecture notes (small, but decide them before writing shaders):**
  - **Iteration count is a cost knob**, exactly like `motion_blur`'s `samples` and
    `pixel_sort`'s `max_run`: it is a per-pixel loop, so expose it as a parameter
    and **hard-clamp it in the shader** so no slider position can hang the GPU.
    That lesson is already paid for once — see v0.6.x.
  - **f32 limits zoom to about 1e5** before the plane visibly quantizes into
    blocks. WGSL has no f64, and perturbation-based deep zoom is a project of
    its own. Clamp the zoom slider to the honest range and document why rather
    than shipping mush at the far end.
  - Escape-time effects at high iteration counts cost the same order as
    `pixel_sort`, so they benefit directly from v0.6.x's cache-and-recompute-on-
    release item. Land that first if it has not already happened.
  - Masking, stacking, drag and `.pixrupt` all come for free. A new `fractal`
    category joins `CATEGORIES`.
- **Effects:**
  - **`escape_time`** (Escape-time, image-trapped) — one shader covering the escape-time
    family through a `formula` choice: Mandelbrot, Julia, Burning Ship,
    Tricorn. A `trap` choice picks which point of the orbit becomes the sample
    coordinate: nearest approach to the origin (the classic orbit trap, gives
    soft organic petals), the last point before escape (harder, more shattered),
    or smooth-iteration blend. Drag moves the centre, or `c` in Julia mode —
    which is the single most satisfying direct-manipulation in the whole app,
    so it should be in from the start. Uniforms: formula, trap, centre x/y,
    zoom, `c` real/imag, iterations, escape radius, sample scale.
  - **`kaleidoscope`** (Kaleidoscopic IFS) — fold UV space N times: translate, rotate,
    `abs()`, scale. Sampling the source through the folded coordinate turns any
    photo into Koch-like or kaleidoscopic self-similar tiling; it is the
    cheapest effect here (a handful of ops per iteration, no escape test) and
    the most reliably good-looking on arbitrary input. Uniforms: iterations,
    rotation per step, scale per step, fold offset x/y, mirror mode.
  - **`droste`** (Droste) — logarithmic-spiral self-similarity: the image
    recurses into itself, the way a picture containing its own frame does. A
    conformal `log`/`exp` map with periodicity set by the zoom ratio and a
    twist for the spiral strands. The most photo-friendly effect of the pack —
    it reads as a deliberate composition rather than a filter. Uniforms: inner
    and outer radius, strands, twist, repeats, centre.
  - **`menger`** (Recursive subdivision) — Cantor / Sierpinski-family recursion
    on UV: subdivide into an N x N grid, keep or drop cells by a pattern, recurse
    into the survivors. Sample the source at the deepest surviving level, or use
    the survivor set as an alpha punch-out over the image. Uniforms: levels,
    subdivision (2/3/4), pattern (carpet / dust / triangle), mode (sample vs
    punch), gap softness.
  - **`newton`** (Newton basins) — Newton's method on `z^n - 1` (degree as a
    parameter): the basin a pixel converges to picks a hue rotation or palette
    entry, while the converged point samples the image. Produces the smooth
    interlocking petal boundaries that look nothing like escape-time fractals,
    so it earns its place beside `escape_time`. Uniforms: degree, iterations,
    relaxation, basin colouring, sample scale.

## v0.13 -- Shape-growth pack

**Goal:** effects that treat the image as a *shape* and grow structure around
or along it, rather than filtering its pixels -- the reference apps' biggest
family. Placed after v0.12 because it wants `text` (v0.9) as a shape source
and the colour param kind (v0.8).

- **Architecture (land first, own branches, goldens unchanged):**
  - **Shape source** -- per entry: threshold or `channel_key` of the entry's
    input, the painted mask, or the output of a `text` entry. A binary/soft
    R8 texture, reusing the mask plumbing.
  - **Distance-field prepass** -- jump flood (log2(n) compute passes) from the
    shape edge, cached like any compute result; every effect here reads it.
  - Growth simulations (branching, cracking, settling) are iterative compute
    with **bounded, shader-clamped** iteration counts and explicit seeds, and
    reuse the v0.6.x cache-and-recompute-on-release. New `shape` category.
- **Effects:** `aura` (rings, bands, swollen silhouette, blocks; tight and
  wide layers), `glitchy`, `fingerprint`, `beads`, `ants`, `lattice`,
  `airbrush`, `vessel`, `lightning`, `webbing`, `spikes` (per connected
  component), `root_rot`, `hyphae` (branching, looping cords, rootlets,
  spores), `strata`, `bones`, `mud`, `noodles`, `crack`; stroke/fibre family
  on a flow field: `comb`, `bristle`, `hairy`, `scribble`, `terrain`,
  `wire_net`; plus `acoustic` (Chladni standing waves, nodal or driven plate
  with settling sand), `automata` (cellular automata: classic and
  larger-than-life, survive/birth bounds), and `scatter` (dots with Lloyd
  relaxation via jump-flood Voronoi). One-line descriptions in `EFFECTS.md`.

## v1.0 — Polish + packaging

**Goal:** the public 1.0 release.

- **Polish:** full effect set present and named; preset library (≥30); first-run
  help/tour; i18n scaffold (English + structure for translations); performance
  pass (target 60 fps with ~5 stacked GPU effects on a 4K image, mid-range GPU)
  — the per-effect cost work starts much earlier, in v0.6.x.
- **Packaging:** the distribution track above ships binaries and packages
  well before 1.0; v1.0 adds static aarch64 binaries (`cross`), an AppImage
  fallback, signed checksums, and `man pixrupt` + `--help`.
- **Project files:** `.pixrupt` schema v1 finalized and documented; import a
  still from `.pixrupt`; export at any resolution as PNG / JPEG / WebP / TIFF.
- **SVG export** for shape-based effects (`halftone`, `stippling`, `dither`,
  `edge`, `scatter`): geometry derived on the CPU from a readback at export
  time, like PNG encoding -- never part of the effect chain.

---

## Beyond 1.0 (still image, still open-source-aligned)

- **v1.1** — pixel-sort refinements (multi-key sorts, angled sort axes) on the
  v0.6 compute path.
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
v0.1 .. v0.3 (effect trait, channel/color, distortion)            SHIPPED
   └── v0.3.x (GOLDEN HARNESS + toolchain pin)  ← safety net      SHIPPED
         └── v0.4 (PIPELINE + UNDO + PARAM SPECS + PROJECT FILE)  SHIPPED
               ├── v0.5 (brush mask + map effects)                SHIPPED
               │     └── v0.6 (pixel sort + analog pack)  ← next  [compute-pass support]
               │           ├── v0.6.x (pixel_sort OPTIMIZATION)  ← required before v0.7
               │           ├── v0.6.y (tape tear shape)  ← open, not blocking
               │           ├── v0.6.z (UI redesign, dark/light)  ← open, not blocking
               │           └── v0.10 (byte corruption + ASCII) [CPU stage - codecs only]
               ├── v0.7 (3D heightfield) [depth buffer + non-fullscreen vertex stage]
               ├── v0.8 (gradient / subpixel / edges / fill + print & texture pack)
               │         [colour param kind + blank-canvas source]
               │         └── v0.12 (fractal pack) [no new architecture]
               │               └── v0.13 (shape-growth pack)
               │                     [shape source + distance-field prepass]
               └── v0.9 (text + collage + presets) [needs v0.7, v0.8]
                           [texture input: loaded image as a map]
                           └── v0.11 (aesthetic packs)
                                 └── v1.0 (polish + packaging)
```

Three architectural gates were planned; one remains unbuilt in each of the
next two phases. **v0.4 before v0.5+** is done (the golden harness landed
first, which is what made both big refactors provably behaviour-preserving).
Still ahead: **compute-pass support** (v0.6) and **depth-buffer / mesh support**
(v0.7), plus two smaller prerequisites inside v0.8 (a colour param kind and a
blank-canvas source). Land each gate as its own branch, with the goldens
unchanged, *before* the effects that need it — that ordering is the reason the
per-effect branches have stayed mechanical.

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
- **Animation modes.** The reference apps' image-to-loop modes (orbiting
  textured planes, card stacks) and video input fall under the video rule.
