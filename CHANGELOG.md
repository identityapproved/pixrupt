# Changelog

One line per tagged phase; see "Release discipline" in [ROADMAP.md](ROADMAP.md).

## 0.6.0 - 2026-08-16

GPU compute and iterative-pass support; true and micro pixel sorting, analog tape, directional/channel smear, grain, motion blur, and moire; sparse adapter-specific golden baselines.

## 0.5.0 - 2026-07-26

Brush-mask system: per-entry R8 masks painted by mouse (generic compose pass, every effect maskable), CPU brush with hardness/flow/erase, map effects consuming paint as a warp height field; new effects `bl00mbrn`, `sl1c3rpt`, `w4rpm4p`.

## 0.4.0 - 2026-07-25

The keystone: multi-effect stack pipeline (ping-pong render, reorderable, per-entry enable), undo/redo (coalesced param drags), declarative param specs (generated UI + serialization schema), `.pixrupt` project files, plus the pre-keystone safety net (golden-image harness, toolchain pin).

## Earlier, untagged

- 0.3 - distortion family (`w4v3`, `blkdsp`, `pxl8`, `palm0$`, `mrr`, `w4rp`) and the halftone & dither pack (`thrsh`, `dthr`, `crt`, `hlft`) shipped early.
- 0.2 - effect dispatch abstraction + channel/color effects (`chnl$hft`, `1nvrt`, `d3z2luma`, `h3u$hft`, `s4tr8`, `br1ghtns`, `cntrst`).
- 0.1 - first milestone: load image, live wgpu preview, `chrmabrr8` with drag manipulation, multi-format export.
