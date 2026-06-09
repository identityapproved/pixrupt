# Effect Naming Worksheet

Pick one styled id per effect (tick a box). Primary suggestion is listed first.
Use the `other:` line to write your own. Originals only — avoid tokens used by
other apps (`thrshld`, `hlftn`, `chnnls`, `pxlgrid`, `pixlt`, …).

**Style:** lowercase, ≤6 chars, dropped vowels, sparing leet
(`a→4 e→3 i→1 o→0 s→5/z t→7`) where still legible.
**Convention:** source keeps a clear enum (e.g. `Effect::ChannelShift`); the UI
shows the styled id + a plain subtitle (e.g. `rgbx — channel split`).

---

## v0.2 — channel + color

### chromatic aberration — current effect, RGB split

- [x] `chrmabrr8`
- [ ] `abrr8`
- [ ] `chrm`
- [ ] other: `________`

### channel shift — per-channel RGB offset, mode cycle

- [ ] `rgbx`
- [ ] `chrmx`
- [x] `chnl$hft`
- [ ] other: `________`

### invert — invert colors

- [ ] `nvrt`
- [x] `1nvrt`
- [ ] other: `________`

### grayscale — desaturate to luma

- [ ] `grysc`
- [ ] `gr4y`
- [ ] `dchrm`
- [x] other: `d3z2luma`

### hue rotate — rotate hue

- [ ] `hueshft`
- [x] `h3u$hft`
- [ ] `spnhue`
- [ ] other: `________`

### saturation

- [x] `s4tr8`
- [ ] `s4t`
- [ ] other: `________`

### brightness

- [ ] `lumn`
- [x] `br1ghtns`
- [ ] other: `________`

### contrast

- [x] `cntrst`
- [ ] `ctrst`
- [ ] other: `________`

---

## v0.3 — distortion & displacement

### wave / sine distortion

- [ ] `wv`
- [x] `w4v3`
- [ ] `s1ne`
- [ ] other: `________`

### block displace — quantize + per-block offset

- [ ] `bl0x`
- [x] `blkdsp`
- [ ] other: `________`

### pixelate

- [x] `pxl8`
- [ ] `px8`
- [ ] other: `________`

### palette quantize / mosaic

- [ ] `qntz`
- [x] `palm0$`
- [ ] other: `________`

### mirror / reflect

- [x] `mrr`
- [ ] `flp`
- [ ] other: `________`

### warp — radial UV displacement

- [ ] `wrp`
- [x] `w4rp`
- [ ] other: `________`

---

## v0.4 — pipeline-era cheap effects

### scanlines / CRT

- [ ] `scnln`
- [x] `crt`
- [ ] other: `________`

### halftone — dot-screen

- [ ] `dotz`
- [x] `hlft`
- [ ] `bnd4y`
- [ ] other: `________`

### dither — ordered / error-diffusion

- [x] `dthr`
- [ ] `d1th`
- [ ] other: `________`

### threshold — 1-bit luma cut

- [ ] `1bit`
- [x] `thrsh`
- [ ] `cut`
- [ ] other: `________`

---

## v0.5 — painted effects

### bloom / burn — mask-driven saturation + bloom

- [ ] `brn`
- [ ] `melt`
- [ ] `bloom`
- [x] other: `bl00mbrn`

### slice repeat — sample a 1-D slice, stretch along drag

- [ ] `rpt`
- [x] `sl1c3rpt`
- [ ] other: `________`

---

## v0.6 — pixel sort + analog

### pixel sort

- [x] `pxlsrt`
- [ ] `srt`
- [ ] other: `________`

### analog tape — chroma bleed, jitter, tear, grain

- [x] `t4p3`
- [ ] `nlg`
- [ ] `mgtp`
- [ ] other: `________`

### directional smear — iterative smear, optional fade-to-gray

- [x] `m0sh`
- [ ] `smr`
- [ ] other: `________`

### channel smear — directional smear per channel

- [ ] `bnd`
- [x] `chnlsmr`
- [ ] other: `________`

### moiré — frequency-grid interference

- [ ] `mr3`
- [ ] `moir`
- [x] `1ntrf3rns`
- [ ] other: `________`

---

## v0.7 — pseudo-3D heightfield

### heightfield 3D — luminance height map (submodes below)

- [ ] `xtrd`
- [ ] `hght`
- [x] `zmap`
- [ ] other: `________`

Submode ids (lines / grid / points / solid):

- [x] `lnz` / `grd` / `d0tz` / `sld`
- [ ] other: `________`

---

## v0.8 — color maps, gradients, edges

### gradient map — luma-indexed LUT

- [ ] `grdmp`
- [x] `lut`
- [ ] `grad`
- [ ] other: `________`

### subpixel grid — RGB-stripe / triad sampling

- [x] `sbpx`
- [ ] `rgbgrd`
- [ ] other: `________`

### edge detect — Sobel/Scharr, colorize

- [ ] `edgz`
- [ ] `sobl`
- [x] `outln`
- [ ] other: `________`

### flood gradient fill — click-seed, replace with gradient

- [x] `fl00d`
- [ ] `floodz`
- [ ] other: `________`

### reflective polygon overlay

- [x] `prsm`
- [ ] `shard`
- [ ] `plygn`
- [ ] other: `________`

---

## v0.9 — composition

### text overlay

- [x] `txt`
- [ ] `crttxt`
- [ ] other: `________`

### collage / second-image layer

- [ ] `layr`
- [ ] `clg`
- [x] `c0mp`
- [ ] other: `________`

### frame

- [x] `frm`
- [ ] other: `________`

---

## v0.10 — data corruption (CPU)

### JPEG corruption

- [x] `jpgx`
- [ ] `jpgrkt`
- [ ] other: `________`

### PNG corruption

- [x] `pngx`
- [ ] `pngrkt`
- [ ] other: `________`

### raw byte bend — DSP on raw bytes

- [x] `bytbnd`
- [ ] `dbnd`
- [ ] `r4w`
- [ ] other: `________`

### ASCII mosaic

- [x] `4sc11`
- [ ] `ascz`
- [ ] other: `________`

### emoji mosaic

- [x] `3moj`
- [ ] `emjz`
- [ ] other: `________`

---

## v0.11 — aesthetic packs

### night vision

- [x] `n1ghtv1$`
- [ ] `nvg`
- [ ] other: `________`

### grunge / lo-fi

- [x] `l0fi`
- [ ] `grng`
- [ ] other: `________`

### cyberpunk / vaporwave

- [ ] `vprwv`
- [ ] `cybr`
- [x] `v4por`
- [ ] other: `________`
