# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project rules

- **Track every changed file in `REVIEW.md`.** Whenever you create, modify, or delete a file in this repo, append an entry to `REVIEW.md` at the repo root so the user can review all code changes in one place. Each entry is a markdown checkbox linking the file (`- [ ] [\`path\`](path) — what changed and why`), grouped under a dated task heading. Leave the box unchecked (`[ ]`); the user checks it off after reviewing. This is for human review — keep it accurate and current; do not skip files.
- **`REVIEW.md` is an append-only developer journal.** Never edit or delete entries from a previous day, or any entry that has already been committed or pushed. Only append new dated sections at the top. The sole allowed change to existing entries is the user checking a box (`[ ]` → `[x]`). Today's still-uncommitted entries may be revised; once committed or pushed, they are frozen history.

## Status

In progress. The full intended architecture lives in the build plan (`PLAN.md`). The first milestone is a single binary that loads an image, renders it on a wgpu canvas, applies a chromatic-aberration WGSL shader driven by egui sliders live, and saves the glitched result to PNG. Implementation follows `PLAN.md`'s 7-step order.

**Done:** step 1 — scaffold (`Cargo.toml`, `src/main.rs`), empty eframe window on the wgpu backend.
**Next:** step 2 — `effects.rs` (`ChromaticUniforms`) + left side-panel sliders.

Dev-machine note: the build laptop (Bay Trail Atom, Void) has no usable hardware Vulkan and wgpu's GL backend is broken on its driver, so it runs on Mesa lavapipe software Vulkan (`mesa-vulkan-lavapipe`). See project memory `gpu-backend-bay-trail`.

## Build / run

```bash
cargo run --release
```

Targets Linux/Wayland natively, falls back to X11 (winit defaults). Needs a working Vulkan driver (Mesa for AMD). `rfd` file dialogs use the XDG desktop portal on Wayland.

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
- Pipeline resources are built once and stashed in `wgpu_render_state.renderer.write().callback_resources` (egui's type-map).
- **Fullscreen triangle**: no vertex/index buffers — the vertex shader emits 3 verts from `@builtin(vertex_index)` and computes UVs from clip position (flip Y).
- Bind group layout: binding 0 = uniform buffer, binding 1 = `texture_2d<f32>`, binding 2 = sampler (filtering, clamp-to-edge). Target = egui surface format, no depth, no blend.
- **Uniform structs must match the WGSL struct layout exactly** — pad to 16-byte (vec4-friendly) alignment.
- **PNG save** renders the effect to an offscreen texture at native image resolution, then `copy_texture_to_buffer` → map → encode. Gotcha: `bytes_per_row` must be padded to a multiple of 256; strip the padding when copying rows into the final image buffer.

## Dependencies (when scaffolding)

eframe (feature `wgpu`), egui, egui-wgpu, wgpu, image, rfd, bytemuck (feature `derive`), pollster, anyhow. **egui / eframe / egui-wgpu / wgpu versions must be a mutually-compatible set** (they release in lockstep) — pin actual versions, leave no `"*"` wildcards in the committed `Cargo.toml`.

## Scope of first milestone

In: load image, live preview, three sliders (X/Y offset, strength), reset, save PNG. Out: CLI/headless, effect chaining, multiple simultaneous effects, video, presets, AUR packaging.
