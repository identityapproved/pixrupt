# pixrupt — Starter Build Plan

A minimal, open-source glitch art GUI for Linux, written in Rust using **egui** (controls) + **wgpu** (GPU rendering). This document is the spec for a first runnable version: load an image, render it on a wgpu canvas, apply **one** glitch effect (chromatic aberration) via a WGSL fragment shader, and adjust it live with sliders. No CLI.

---

## Goal of this milestone

A single binary that:

1. Opens a window.
2. Loads an image from a file path (hardcoded default + a "Load image" button).
3. Uploads the image to the GPU as a texture.
4. Renders it full-canvas through a WGSL fragment shader.
5. Applies a chromatic aberration effect whose strength + direction are driven by egui sliders, updated live every frame.
6. Lets the user save the currently-displayed (glitched) result to a PNG.

Anything beyond this (more effects, effect chaining, presets, video) is explicitly out of scope for now.

---

## Tech decisions (already settled — do not re-litigate)

- Language: **Rust** (2021 edition).
- GUI: **egui** for the control panel.
- GPU: **wgpu** for the image canvas and shaders.
- Integration: **eframe** (egui's app framework) with a custom wgpu render callback (`egui_wgpu`), so egui owns the window/event loop and we paint our textured quad into the egui frame.
- Shaders: **WGSL**.
- Platform target: Linux / Wayland (Arch). Must also build on X11 via winit defaults. Single static-ish binary.
- License: **open source** — use MIT OR Apache-2.0 dual license (Rust ecosystem convention). Add both license files.

> Rationale recap: glitch art needs an instant visual feedback loop, so GUI over TUI. egui+wgpu keeps it a single Rust binary, packages cleanly on AUR, and the WGSL shader carries the actual effect logic.

---

## Crate dependencies

Pin to recent compatible versions. egui/eframe/egui-wgpu versions MUST match each other — verify the latest mutually-compatible set when scaffolding (they release in lockstep).

```toml
[dependencies]
eframe = { version = "*", features = ["wgpu"] }   # pulls egui + egui-wgpu + winit + wgpu
egui = "*"
egui-wgpu = "*"
wgpu = "*"
image = "*"        # decode PNG/JPEG, encode PNG on save
rfd = "*"          # native file dialogs (open/save) — works on Wayland via xdg-portal
bytemuck = { version = "*", features = ["derive"] }  # cast uniform struct to bytes
pollster = "*"     # block_on for any async wgpu setup if needed
anyhow = "*"       # error handling
```

When generating, replace each `"*"` with the actual latest compatible pinned versions and confirm `cargo build` succeeds. Do not leave wildcards in the committed Cargo.toml.

---

## Project structure

```
pixrupt/
├── Cargo.toml
├── LICENSE-MIT
├── LICENSE-APACHE
├── README.md
├── assets/
│   └── sample.png          # a small bundled test image
├── shaders/
│   └── chromatic.wgsl      # the effect shader (vertex + fragment)
└── src/
    ├── main.rs             # eframe entry point, app state, egui UI
    ├── renderer.rs         # wgpu pipeline, texture upload, render callback
    └── effects.rs          # effect params struct + uniform layout
```

Keep the effect parameters isolated in `effects.rs` so adding effect #2 later means adding a struct + a shader, not rewriting the renderer. Design the renderer to take a generic "current uniform buffer" rather than hardcoding chromatic-aberration fields everywhere.

---

## Data model

### `effects.rs`

```rust
// Uniforms passed to the shader. Must match the WGSL struct layout exactly.
// std140-ish alignment: keep it to vec4-friendly sizes. Pad to 16 bytes.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ChromaticUniforms {
    pub offset: [f32; 2],   // x/y RGB split offset in UV space (e.g. 0.0..0.05)
    pub strength: f32,      // overall multiplier 0.0..1.0
    pub _pad: f32,          // pad to 16 bytes
}

impl Default for ChromaticUniforms {
    fn default() -> Self {
        Self { offset: [0.005, 0.0], strength: 1.0, _pad: 0.0 }
    }
}
```

### App state (`main.rs`)

```rust
struct GlitchApp {
    params: ChromaticUniforms,   // live-edited by sliders
    image_size: [u32; 2],        // loaded image dimensions
    needs_texture_reload: bool,  // set true when a new image is loaded
    pending_image: Option<image::RgbaImage>, // decoded CPU-side, awaiting GPU upload
    // renderer resources live behind eframe's wgpu render state (see renderer.rs)
}
```

---

## Rendering approach (the important part)

We are NOT writing our own winit loop. eframe owns it. To draw custom wgpu inside egui:

1. On app creation, grab the `eframe::CreationContext`'s `wgpu_render_state` (the shared `wgpu::Device`, `Queue`, target format).
2. Build our pipeline once and stash it in `wgpu_render_state.renderer.write().callback_resources` (egui's type-map for paint-callback resources).
3. Each frame, in the central panel, allocate a rect and add an `egui_wgpu::Callback` that:
   - In `prepare`: writes the current `ChromaticUniforms` into the uniform buffer (`queue.write_buffer`), and if `needs_texture_reload`, (re)creates the texture + bind group from `pending_image`.
   - In `paint`: sets the pipeline, binds the texture + sampler + uniforms, draws a fullscreen triangle (3 verts, no vertex buffer — generate positions in the vertex shader from `vertex_index`).

### Fullscreen triangle trick

No vertex/index buffers. The vertex shader emits 3 vertices covering the screen and computes UVs from clip position. Standard pattern — generate it.

### Pipeline pieces

- Bind group layout: binding 0 = uniform buffer (`ChromaticUniforms`), binding 1 = sampled texture (`texture_2d<f32>`), binding 2 = sampler (filtering, clamp-to-edge).
- One render pipeline, one shader module from `shaders/chromatic.wgsl`, target = egui's surface format, no depth, no blending needed (opaque draw filling the rect).

---

## The shader — `shaders/chromatic.wgsl`

Implements vertex (fullscreen triangle) + fragment (chromatic aberration). The fragment shader samples the texture three times — red channel shifted by `+offset`, blue by `-offset`, green unshifted — scaled by `strength`. Clamp sample coords. This is the canonical chromatic-aberration glitch.

```wgsl
struct Uniforms {
    offset: vec2<f32>,
    strength: f32,
    _pad: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> VsOut {
    // Fullscreen triangle
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0),
    );
    var out: VsOut;
    let xy = p[vi];
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    // Map clip space to UV (flip Y so image isn't upside down)
    out.uv = vec2<f32>((xy.x + 1.0) * 0.5, 1.0 - (xy.y + 1.0) * 0.5);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = u.offset * u.strength;
    let r = textureSample(tex, samp, clamp(in.uv + d, vec2<f32>(0.0), vec2<f32>(1.0))).r;
    let g = textureSample(tex, samp, in.uv).g;
    let b = textureSample(tex, samp, clamp(in.uv - d, vec2<f32>(0.0), vec2<f32>(1.0))).b;
    let a = textureSample(tex, samp, in.uv).a;
    return vec4<f32>(r, g, b, a);
}
```

---

## UI layout (egui)

A simple two-region layout:

- **Side panel (left):**
  - "Load image…" button → `rfd::FileDialog` → decode with `image` crate → store in `pending_image`, set `needs_texture_reload = true`.
  - Slider: **X offset** (`params.offset[0]`, range 0.0..0.05).
  - Slider: **Y offset** (`params.offset[1]`, range 0.0..0.05).
  - Slider: **Strength** (`params.strength`, range 0.0..1.0).
  - "Reset" button → `params = Default`.
  - "Save PNG…" button → triggers a readback + save (see below).
- **Central panel:** the wgpu canvas filling available space, preserving image aspect ratio (letterbox if needed — compute the rect so it doesn't stretch).

---

## Saving output (PNG)

Save the _glitched_ result, not the source. Approach:

- Render the effect into an offscreen `wgpu::Texture` (same size as source image) instead of/in addition to the screen, then copy texture → buffer (`copy_texture_to_buffer`, respecting `bytes_per_row` 256-byte alignment), map the buffer, and encode with `image::RgbaImage` → `save()`.
- For this first milestone it's acceptable to keep it simpler: render once to an offscreen target at native image resolution on save-click, do the readback, write PNG via `rfd` save dialog path.
- Note the alignment gotcha explicitly in code comments (`bytes_per_row` must be padded to a multiple of 256; strip padding when copying rows into the final image buffer).

If full offscreen readback proves fiddly in the first pass, ship the milestone with load + live preview + sliders working, and leave a clearly-marked `// TODO: save` stub — but attempt the save path first.

---

## Build / run

```bash
cargo run --release
```

Targets Wayland natively; falls back to X11. On Arch, no special setup beyond a working Vulkan driver (Mesa for AMD — already present on the target machine). `rfd` file dialogs use the XDG desktop portal on Wayland.

---

## README.md contents

Generate a README with: project description (open-source Linux glitch art studio), screenshot placeholder, build/run instructions, dependency list, the one current effect, a "Roadmap" section listing future effects (pixel sort, RGB channel shift as separate effect, scanlines, datamosh, effect chaining), and the dual MIT/Apache license note.

---

## Explicit non-goals for this milestone

- No CLI / headless mode.
- No effect chaining or multiple simultaneous effects.
- No video input.
- No presets/save-load of parameters.
- No packaging (AUR PKGBUILD) yet.

Keep the renderer abstraction clean enough that effect #2 is "add a WGSL file + a uniform struct + a dropdown," but do not build that abstraction speculatively beyond what one effect needs.

---

## Order of implementation (do in this sequence)

1. `cargo init`, add deps, resolve compatible egui/eframe/egui-wgpu/wgpu versions, get an empty eframe window running.
2. Add the side panel + sliders bound to `ChromaticUniforms` (no rendering yet — just print values).
3. Stand up the wgpu pipeline + fullscreen triangle, render the raw loaded texture (no effect) into the central panel via `egui_wgpu::Callback`.
4. Wire the uniforms + chromatic shader; confirm sliders change the image live.
5. Add "Load image…" with `rfd` + texture reload.
6. Add "Save PNG…" offscreen readback.
7. Write README + license files + bundle a small `assets/sample.png`.

Build and verify at each step before moving on.
