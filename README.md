# pixrupt

GPU-accelerated glitch art studio for Linux — Rust, egui + wgpu.

pixrupt loads an image, renders it live on a wgpu canvas, and lets you corrupt
it with GPU effects in real time, then export the result. The first effect is
chromatic aberration: split the RGB channels by dragging directly on the image
or with sliders, optionally cycling the split around the edges, and save to PNG,
JPEG, BMP, or GIF at the source resolution.

## Features

- Live GPU preview — effects run in a WGSL shader, updated every frame.
- **Chromatic aberration**: X/Y split offset + strength.
- **Direct manipulation** — drag on the image to move the split; sliders stay in
  sync.
- **Cyclic mode** (toggle) — wrap the split around the image edges instead of
  clamping; the drag becomes effectively infinite.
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
- Drag on the image, or use the **X/Y offset** and **Strength** sliders, to set
  the chromatic split. **Reset** restores defaults.
- **Cycle edges (wrap)** — toggle wrap-around vs clamped edges.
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
