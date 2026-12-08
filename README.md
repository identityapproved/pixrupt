# pixrupt

GPU-accelerated glitch art studio for Linux — Rust, egui + wgpu.

pixrupt loads an image, renders it live on a wgpu canvas, and lets you corrupt
it through a reorderable GPU effect stack, then export the result. Build a
stack from 29 effects, tune each entry live, paint per-effect masks, and save
the image at source resolution or preserve the recipe as a `.pixrupt` project.

> **Source:** the canonical repository is on
> [Codeberg](https://codeberg.org/identityapproved/pixrupt). The
> [GitHub repository](https://github.com/identityapproved/pixrupt) is a
> read-only backup mirror — develop, file issues, and open pull/merge requests
> on Codeberg.

## Features

- Live GPU preview with a reorderable, enable/disable effect stack.
- Terminal-style monospace UI (bundled Iosevka Term) with light and dark
  themes; follows the system theme, toggle in the top bar.
- 29 effects across channel/split, color/tone, distortion, analog, and
  halftone/dither categories, including compute pixel sort and iterative smear.
  [`EFFECTS.md`](EFFECTS.md) lists every shipped and planned effect.
- Generated parameter controls, per-entry randomize, a global multiplier, and
  direct canvas manipulation for drag-aware effects.
- Per-entry brush masks with radius, hardness, flow, erase, fill, and clear;
  painted map effects consume the same mask texture as effect data.
- Snapshot undo/redo for stack structure and coalesced parameter drags.
- Versioned `.pixrupt` project files storing the source reference and complete
  effect stack.
- In-app file browser (load) and save dialog (no native portal dependency).
- Export to PNG, JPEG, BMP, or GIF at the original resolution; default name
  `pixrupt_<timestamp>.<source-ext>`, saved next to the source by default.

## Build & run

```bash
cargo run --release
```

Development:

```bash
cargo build          # debug build
cargo test           # unit, shader-validation, UI, and golden-image tests
cargo clippy         # lint
cargo fmt            # format (cargo +nightly fmt for comment wrapping)
```

## Usage

- Use the folder button to load an image or `.pixrupt` project.
- Expand a category in the left picker and check effects to add them to the
  stack. Unchecking removes that effect.
- Use the right stack panel to enable, reorder, remove, randomize, and choose
  the canvas target; adjust the generated controls below each entry.
- Drag the canvas for drag-aware effects, click it to randomize the selected
  entry, or enable brush mode to paint that entry's mask.
- Undo with Ctrl+Z; redo with Ctrl+Shift+Z or Ctrl+Y.
- Use the save button and choose an image extension for a rendered export, or
  use `.pixrupt` to save the editable project.

## Requirements

pixrupt renders through **wgpu**, which needs a working **Vulkan** driver:

- **Modern hardware** (AMD / Intel / Nvidia): use your distro's Vulkan driver
  (e.g. Mesa for AMD/Intel). wgpu picks hardware Vulkan automatically — nothing
  extra to install.
- **Old hardware without hardware Vulkan** (e.g. Intel Bay Trail / gen-7): install
  the Mesa **lavapipe** software-Vulkan driver and pixrupt will fall back to it
  (CPU-rendered, slower but functional). On Void Linux:

  ```bash
  sudo xbps-install -S mesa-vulkan-lavapipe
  ```

  (Other distros: e.g. `mesa-vulkan-drivers` / `vulkan-lavapipe`.)

The OpenGL backend is not a usable fallback on these old machines — wgpu 24
requires EGL robust-access, which their drivers reject. Vulkan (hardware or
lavapipe) is the supported path.

## Roadmap

v0.6 is complete. The required next work is pixel-sort performance before the
v0.7 heightfield/3D phase; a terminal-style UI redesign with dark/light themes
(v0.6.z) runs alongside it. See [`ROADMAP.md`](ROADMAP.md) for the phased plan
through v1.0 and beyond.

## Contributing

pixrupt is a solo project; external contributions are not solicited. Bug reports
are welcome via issues. See [`CONTRIBUTING.md`](CONTRIBUTING.md) — any code accepted
by invitation is subject to the project's [Contributor License Agreement](CLA.md).

## License

Licensed under **GPL-3.0-or-later**. See [`LICENSE`](LICENSE) for the full text.
