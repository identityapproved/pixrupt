# pixrupt

GPU-accelerated glitch art studio for Linux — Rust, egui + wgpu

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

## License

Licensed under **GPL-3.0-or-later**. See [`LICENSE`](LICENSE) for the full text.

## Contributing

pixrupt is a solo project; external contributions are not solicited. Bug reports
are welcome via issues. See [`CONTRIBUTING.md`](CONTRIBUTING.md) — any code accepted
by invitation is subject to the project's [Contributor License Agreement](CLA.md).