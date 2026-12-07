# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project rules

- **Track every changed file in `REVIEW.md`.** Whenever you create, modify, or delete a file in this repo, append an entry to `REVIEW.md` at the repo root so the user can review all code changes in one place. Each entry is a markdown checkbox linking the file (`- [ ] [\`path\`](path) — what changed and why`), grouped under a dated task heading. Leave the box unchecked (`[ ]`); the user checks it off after reviewing. This is for human review — keep it accurate and current; do not skip files.
- **Write `REVIEW.md` entries short and technical.** They are a code-review
  aid, not a narrative. Concretely:
  - Section preamble: **at most 2-3 sentences**, and only for what the per-file
    lines cannot carry (a cross-file design decision, a deliberate deviation, a
    measured result). If the file lines say it, do not repeat it. No essays, no
    restating the task, no re-explaining the architecture.
  - Per-file lines: name the **symbols** that changed -- types, fields,
    functions, constants, match arms, spec tables, shader entry points -- plus
    counts where they matter (`ALL` 27 -> 28). Prefer `added X, renamed Y -> Z`
    over prose about intent.
  - Rationale belongs in **code comments** (permanent, next to the code) and the
    **commit message** (why this change), not here. Numbers worth keeping (a
    benchmark, a tolerance) go in one clause, not a paragraph.
  - **ASCII punctuation only** in new entries (`--`, `->`, `<=`): the review
    editor mangles multi-byte characters and has corrupted the file before.
- **`REVIEW.md` is an append-only developer journal.** Never edit or delete entries from a previous day, or any entry that has already been committed or pushed. Only append new dated sections at the top. The sole allowed change to existing entries is the user checking a box (`[ ]` → `[x]`). Today's still-uncommitted entries may be revised; once committed or pushed, they are frozen history.

## Branching & workflow

- **`main` is the integration branch.** It must always build (`cargo build`) and stay clippy-clean. Do **not** commit feature or fix work directly to `main`.
- **All work happens on short-lived topic branches** cut from the latest `main`, one logical change per branch. When asked to implement a step/feature/fix, Claude must create or switch to an appropriately named branch **first**, then work — never on `main`. (Governance-only edits — this file, `LICENSE`, `CLA.md` — may go straight to `main`.)
- **Branch naming:** `<type>/<area>-<slug>`, lowercase kebab-case.
  - `<type>`: `feat`, `fix`, `refactor`, `perf`, `docs`, `chore`, `test`.
  - `<area>` = the app part touched: `effects`, `renderer`, `shaders`, `ui`, `io`, `build`, `meta`.
  - Examples: `feat/io-png-export`, `feat/effects-pixel-sort`, `feat/ui-effect-dropdown`, `refactor/renderer-generic-uniforms`, `fix/picker-hidden-dirs`, `docs/readme-roadmap`.
- **Merging:** open a Forgejo merge request into `main` (solo: a local `git merge --no-ff <branch>` is fine). Delete the branch after merge. Keep branches short-lived to limit drift.
- **Commits:** imperative subject ("Add…", "Fix…"); sign off every commit (`git commit -s`) per the [CLA](CLA.md). Stage by path, never `git add .`.
- **`REVIEW.md` across branches:** each branch appends its own dated section at the top of `REVIEW.md`. Because every branch edits that same top region, expect merge conflicts there — resolve by keeping **all** sections (it is append-only); merge branches promptly to minimise this.

## Status

The v0.1 milestone (`PLAN.md`'s 7-step order) is **complete**: load image → wgpu canvas → chromatic-aberration WGSL effect → live egui sliders → export. Extras shipped on top: drag-to-manipulate (`effects::CanvasDrag`), cyclic-edge toggle, and multi-format export (PNG/JPEG/BMP/GIF) at native resolution.

v0.2 (effect abstraction + channel/color effects) is **complete**: the single-effect path is now a dispatch enum (`effects::Effect` / `EffectKind`), one WGSL file + uniform struct per effect, one pipeline per kind, an effect-selection dropdown grouped by category. The UI label is the effect's short name (`EffectKind::label()`, `[a-z0-9_]`, <=12 chars; leet ids dropped 2026-12-07); [`EFFECTS.md`](EFFECTS.md) is the catalogue of every shipped and planned effect.

v0.3 (distortion & displacement) is **complete**: `wave`, `block_shift` (block displace), `pixelate`, `posterize` (palette quantize), `mirror`, `warp`. `mirror`/`warp` are drag-interactive via `effects::CanvasDrag`.

The v0.4 shader effects shipped early (before the effect-stack keystone), as single-pass effects under a new "halftone & dither" category: `threshold`, `dither` (ordered dither), `crt` (scanlines), `halftone`.

Effects shipped so far (29): channel/split `chromatic`, `rgb_shift` (channel shift); color/tone `invert`, `grayscale`, `hue_rotate`, `saturation`, `brightness`, `contrast`, `bloom_burn`; distortion `wave`, `block_shift`, `pixelate`, `posterize`, `mirror`, `warp`, `slice_repeat` (drag-interactive), `distort` (painted warp map), `micro_sort` (sorts only short runs, compute), `pixel_sort` (sorts runs of any length, compute); analog `tape` (analog tape), `smear` (directional smear, iterative), `rgb_smear` (channel smear, iterative), `grain`, `motion_blur`, `moire`; halftone/dither `threshold`, `dither`, `crt`, `halftone`.

The post-milestone phased plan (v0.2 → v1.0 and beyond) lives in [`ROADMAP.md`](ROADMAP.md). `PLAN.md` remains the detailed spec for the v0.1 milestone.

The v0.3.x safety net is **complete**: golden-image regression harness (`src/golden.rs`, test-only module; lavapipe references plus sparse hardware overrides under `tests/golden/`; `UPDATE_GOLDEN=1 cargo test golden` regenerates the active adapter profile) and `rust-toolchain.toml` pin (1.96.0).

The v0.4 keystone is **complete** (tagged `v0.4.0`): declarative param specs (`effects::ParamSpec` — generated right panel, randomize, multiplier gating, serialization schema), stack renderer (ping-pong intermediates + dynamic-offset uniforms, `renderer::MAX_STACK`), multi-effect stack UI (checkbox picker appends/removes; right panel reorder/enable/remove/target), snapshot undo/redo (structural edits = own steps, param drags coalesce per pointer-release; Ctrl+Z / Ctrl+Shift+Z), and `.pixrupt` project files (`src/project.rs`, versioned JSON via spec keys; load/save dispatch on the extension in the existing dialogs). Release discipline is live: tag per phase + one-line `CHANGELOG.md` entry.

The v0.5 brush-mask phase is **complete** (tagged `v0.5.0`): masking is a generic compose pass (`shaders/mask_mix.wgsl`, `out = mix(prev, effected, mask)`) so every effect is maskable with zero WGSL changes; per-entry R8 masks keyed by stable `StackEntry.id`, painted by a CPU brush (`src/brush.rs`: hardness core + smoothstep falloff, flow, erase, gap-free strokes, 1024 long-edge cap); per-entry brush/fill/empty/off controls and canvas paint routing in `main.rs`; masks live app-side for the session (outside undo and `.pixrupt` v1 by design). Map effects (`EffectKind::uses_map()`) consume the same painted texture inside the effect pass via a 4-binding pipeline layout instead of composing. New effects: `bloom_burn`, `slice_repeat` (drag-interactive), `distort`; painted `invert`/`rgb_shift` come free via generic masking.

The v0.6 compute/analog phase is **complete** (tagged `v0.6.0`): compute-pass support (`EffectKind::is_compute()`, storage-texture dispatch in the same encoder), per-instance iterative fragment passes (`Effect::passes()`), `micro_sort` / `pixel_sort`, `tape`, `smear`, `rgb_smear`, `moire`, `grain`, and `motion_blur`. Image processing stays fully GPU; the only planned CPU stage is v0.10 byte corruption, which needs real JPEG/PNG codecs.

**Next:** finish the required v0.6.x pixel-sort optimization phase before v0.7: the key prepass and bounded preview resolution remain (per-line dispatch, cache/recompute-on-release, and compute colour precision are done). The open v0.6.y tape-tear shape work and the v0.6.z UI redesign (terminal look, dark/light themes) are nonblocking. New effects from the December 2026 reference research sit in v0.8 / v0.9 / v0.10 and the new v0.13 shape-growth phase.

**Sort effects:** the original `pixel_sort` only ever sorted runs *shorter* than `max_run` and skipped longer ones, which speckles instead of smearing; it was renamed **`micro_sort`** (that look is worth keeping) and a true **`pixel_sort`** added that sorts runs of any length via a 256-bucket counting sort. Both are compute, `ComputeDispatch::PerLine`.

**`pixel_sort` performance:** three of ROADMAP.md's **v0.6.x** items have landed. Per-line dispatch: one compute invocation per *line* instead of per pixel, measured 950ms -> 260ms per frame at 1920x1080 on lavapipe. Compute cache: preview reuses a compute entry's result until its inputs change and recomputes on pointer release (export/goldens always dispatch fresh). Colour precision: `STORE_FORMAT` is `Rgba16Float` and neither sort packs colour (`pixel_sort` scratch is a bare `u32` key, `micro_sort` stores (source index, key)), ~8% slower on an RX 580. Still the most expensive effect in the app; the remaining items (key prepass, bounded preview resolution) still block v0.7. The lavapipe goldens for the seven compute cases were not regenerated after the precision change: rerun `UPDATE_GOLDEN=1 cargo test golden` on the lavapipe machine.

Dev-machine note: the build laptop (Bay Trail Atom, Void) has no usable hardware Vulkan and wgpu's GL backend is broken on its driver, so it runs on Mesa lavapipe software Vulkan (`mesa-vulkan-lavapipe`). See project memory `gpu-backend-bay-trail`.

## Build / run

```bash
cargo run --release
```

Targets Linux/Wayland natively, falls back to X11 (winit defaults). Needs a working Vulkan driver (Mesa for AMD). File load/save use an in-app `egui` browser (`src/picker.rs`), not a native portal dialog.

```bash
cargo build          # debug build
cargo test           # run tests
cargo test <name>    # run a single test by name substring
cargo fmt            # format
cargo clippy         # lint
```

## Architecture (target design)

The app is **egui (controls) + wgpu (GPU rendering)**, integrated via **eframe** with a custom `egui_wgpu` render callback. eframe owns the window and event loop — do NOT write a custom winit loop. The custom wgpu draw is painted into the egui frame via a paint callback.

Planned module split (`src/`):

- `main.rs` — eframe entry point, `pixrupt` state, egui side panel + central canvas.
- `renderer.rs` — wgpu pipeline, texture upload, the `egui_wgpu::Callback` (`prepare` writes uniforms / reloads texture; `paint` binds resources and draws).
- `effects.rs` — effect param structs and uniform layouts (e.g. `ChromaticUniforms`, `#[repr(C)]` + `bytemuck::Pod`).
- `shaders/*.wgsl` — effect logic. The shader carries the actual glitch math.

Key design points:

- **Renderer is generic over the current uniform buffer**, not hardcoded to chromatic-aberration fields. Adding effect #2 should mean: add a WGSL file + a uniform struct + a dropdown — not rewriting the renderer. Do not over-abstract beyond what one effect needs.
- **Direct manipulation (mouse) is an effect concern, not canvas-specific.** The central canvas senses drags and forwards a resolution-normalized delta (`du`/`dv`, 1.0 == full image) to the active effect via the `effects::CanvasDrag` trait. Each effect decides what a drag means (chromatic: push the RGB-split offset; future effects: move a center, rotate, etc.). The canvas code stays generic — adding drag support to a new effect = `impl CanvasDrag`, not touching `main.rs`'s canvas routing.
- Pipeline resources are built once and stashed in `wgpu_render_state.renderer.write().callback_resources` (egui's type-map).
- **Fullscreen triangle**: no vertex/index buffers — the vertex shader emits 3 verts from `@builtin(vertex_index)` and computes UVs from clip position (flip Y).
- Bind group layout: binding 0 = uniform buffer, binding 1 = `texture_2d<f32>`, binding 2 = sampler (filtering, **repeat** address mode so large effect offsets wrap/cycle rather than smear the edge — the shader must not clamp sample coords). Target = egui surface format, no depth, no blend.
- **Uniform structs must match the WGSL struct layout exactly** — pad to 16-byte (vec4-friendly) alignment.
- **PNG save** renders the effect to an offscreen texture at native image resolution, then `copy_texture_to_buffer` → map → encode. Gotcha: `bytes_per_row` must be padded to a multiple of 256; strip the padding when copying rows into the final image buffer.

## Dependencies (when scaffolding)

eframe (feature `wgpu`), egui, egui-wgpu, wgpu, image, rfd, bytemuck (feature `derive`), pollster, anyhow. **egui / eframe / egui-wgpu / wgpu versions must be a mutually-compatible set** (they release in lockstep) — pin actual versions, leave no `"*"` wildcards in the committed `Cargo.toml`.

## Scope of first milestone

In: load image, live preview, three sliders (X/Y offset, strength), reset, save PNG. Out: CLI/headless, effect chaining, multiple simultaneous effects, video, presets, AUR packaging.
