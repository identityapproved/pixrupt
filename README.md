# pixrupt

**pixrupt** is a GPU-accelerated glitch art studio for Linux: pixel sorting,
channel shifts, analog tape, smear, halftone and dither effects in a live,
reorderable stack. Rust, egui + wgpu. Free and open source (GPL-3.0).

> **Status:** in development (v0.6). Linux only for now; no prebuilt
> binaries yet, build from source below.

<!-- Hero: a screenshot of the UI and before/after examples go here once
     example images (own or CC0 sources) exist under docs/media/. -->

pixrupt loads an image, renders it live on a wgpu canvas, and lets you corrupt
it through a reorderable GPU effect stack, then export the result. Build a
stack from 29 effects, tune each entry live, paint per-effect masks, and save
the image at source resolution or preserve the recipe as a `.pixrupt` project.

> **Source:** the canonical repository is on
> [GitHub](https://github.com/identityapproved/pixrupt): issues, pull
> requests and releases live there. The
> [Codeberg repository](https://codeberg.org/identityapproved/pixrupt) is a
> read-only mirror.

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
- Keyboard-driven in-app file chooser with type-to-filter and image preview,
  plus a save dialog (no native portal dependency).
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

- `/LOAD` opens the file chooser for an image or `.pixrupt` project: arrows
  or j/k move, typing filters, Enter opens, Backspace goes up, Esc closes.
- Expand a category in the left picker and check effects to add them to the
  stack. Unchecking removes that effect.
- Use the right stack panel to enable, reorder, remove, randomize, and choose
  the canvas target; adjust the generated controls below each entry.
- Drag the canvas for drag-aware effects, click it to randomize the selected
  entry, or enable brush mode to paint that entry's mask.
- Undo with Ctrl+Z; redo with Ctrl+Shift+Z or Ctrl+Y.
- `/EXPORT` saves a rendered image (the extension picks PNG, JPEG, BMP or
  GIF), or `.pixrupt` to save the editable project.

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
v0.7 heightfield/3D phase; the terminal-style UI redesign (v0.6.z) continues
alongside it. Prebuilt binaries come next on a parallel distribution track:
free Linux builds and packages, pay-what-you-want builds on itch.io. See
[`ROADMAP.md`](ROADMAP.md) for the phased plan through v1.0 and beyond.

## Contributing

pixrupt is a solo project; external contributions are not solicited. Bug reports
are welcome via issues. See [`CONTRIBUTING.md`](CONTRIBUTING.md) — any code accepted
by invitation is subject to the project's [Contributor License Agreement](CLA.md).

## License

Licensed under **GPL-3.0-or-later**. See [`LICENSE`](LICENSE) for the full text.
