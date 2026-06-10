# pixrupt

GPU-accelerated glitch art studio for Linux — Rust, egui + wgpu.

pixrupt loads an image, renders it live on a wgpu canvas, and lets you corrupt
it with GPU effects in real time, then export the result. Pick an effect from
the dropdown, tune it with sliders (and drag directly on the image for the
offset-based ones), then save to PNG, JPEG, BMP, or GIF at the source
resolution.

> **Source:** the canonical repository is on
> [Codeberg](https://codeberg.org/identityapproved/pixrupt). The
> [GitHub repository](https://github.com/identityapproved/pixrupt) is a
> read-only backup mirror — develop, file issues, and open pull/merge requests
> on Codeberg.

## Features

- Live GPU preview — each effect is a WGSL shader, updated every frame.
- **Effect picker** — channel/color effects, one shader + uniform struct each:
  chromatic aberration, channel shift, invert, grayscale, hue rotate,
  saturation, brightness, contrast.
- **Direct manipulation** — drag on the image to move the split (chromatic /
  channel shift); sliders stay in sync.
- **Cyclic mode** (toggle, offset effects) — wrap the split around the image
  edges instead of clamping; the drag becomes effectively infinite.
- In-app file browser (load) and save dialog (no native portal dependency).
- Export to **PNG / JPEG / BMP / GIF** at the original resolution; default name
  `pixrupt_<timestamp>.<source-ext>`, saved next to the source by default.

## Build & run

```bash
cargo run --release
```

Development:

```bash
cargo build          # debug build
cargo clippy         # lint
cargo fmt            # format (cargo +nightly fmt for comment wrapping)
```

## Usage

- **Load image…** — pick a file in the in-app browser.
- **Effect** dropdown — choose the active effect; its controls appear below.
- Tune with the sliders, or drag on the image for offset-based effects.
  **Reset** restores that effect's defaults.
- **Cycle edges (wrap)** (offset effects) — toggle wrap-around vs clamped edges.
- **Save image…** — choose a folder and name; the extension selects the output
  format.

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

- More effects (pixel sort, displacement, datamosh-style glitches), each as a
  WGSL file + uniform struct + a `CanvasDrag` impl.
- Effect selection (dropdown) and, later, effect chaining.
- Presets.

## Contributing

pixrupt is a solo project; external contributions are not solicited. Bug reports
are welcome via issues. See [`CONTRIBUTING.md`](CONTRIBUTING.md) — any code accepted
by invitation is subject to the project's [Contributor License Agreement](CLA.md).

## License

Licensed under **GPL-3.0-or-later**. See [`LICENSE`](LICENSE) for the full text.
