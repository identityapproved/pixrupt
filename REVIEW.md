# Review Log

Tracks every file changed, per task, for human review. Newest task on top.

Check a box once you have reviewed that file: `[ ]` unreviewed, `[x]` reviewed.
The boxes are informational only ""- there is no push guard. Each item links to
the file, so `gf` (or your markdown link-follow) jumps straight to it.

## 2026-12-07 -- effect catalogue, plain names, v0.6.z/v0.13 roadmap (branch `docs/meta-effects-catalogue`)

Leet ids dropped for every effect in favour of short `[a-z0-9_]` names (<=12 chars); the code labels still show the old ids until the follow-up branch `refactor/ui-plain-effect-names`. New effects come from external research on two reference lo-fi apps; same-name overlaps were merged as upgrades.

- [ ] [`EFFECTS.md`](EFFECTS.md) -- `git mv NAMING.md EFFECTS.md`, rewritten from the id worksheet to a catalogue: 104 names in 12 category tables (`| name | phase | status | description |`), status `shipped` / `planned` / `upgrade`.
- [ ] [`ROADMAP.md`](ROADMAP.md) -- naming paragraph rewritten (names + link to `EFFECTS.md`); 95 leet ids -> names (incl. `w4rpm4p` -> `distort`, `lut` -> `gradient_map`, `zmap` modes -> `lines`/`grid`/`dots`/`solid`); id TBD -> `palette_map`, `channel_key`, `blur`; added v0.6.z (7 `feat/ui-*` branches, dark/light theme); v0.8 reference-research block (16 new effects + `halftone`/`crt`/`dither`/`gradient_map`/`camo` upgrades); v0.9 texture input (`map_layout` from a loaded image, `patterns`), category grouping moved out; v0.10 `ascii` upgrades + `madness`/`nasdaq`; new v0.13 shape-growth (shape source, jump-flood distance prepass, 27 effects); v1.0 SVG export; out-of-scope animation modes; dependency graph +v0.6.z, +v0.13, +texture input.
- [ ] [`CLAUDE.md`](CLAUDE.md) -- status effect lists -> names; styled-id sentence -> name rule + `EFFECTS.md`; Next: v0.6.z nonblocking, research effects in v0.8/v0.9/v0.10/v0.13.
- [ ] [`README.md`](README.md) -- features: link `EFFECTS.md`; roadmap: v0.6.z UI redesign, dropped the done compute-precision item.

## 2026-12-07 -- status: v0.6.x progress (main)

- [ ] [`CLAUDE.md`](CLAUDE.md) -- Status: `Next:` drops cache and colour precision (done), lists key prepass + bounded preview resolution; `pxlsrt` performance paragraph covers per-line dispatch, compute cache, `Rgba16Float` store, scratch layouts, and the pending lavapipe golden regen.

## 2026-10-22 -- roadmap: exact-palette gaps (branch `docs/meta-roadmap-palette-gaps`)

Gaps from redoing an ImageMagick lain-palette recolour + GRUB asset job in pixrupt terms; docs only.

- [ ] [`ROADMAP.md`](ROADMAP.md) -- v0.8: added "Exact-palette workflow" block (pixel-unit grid cells for `pxl8`/`palm0$`/`dthr`, RGB PNG export); `lut` N-stop custom ramps + snap-to-stops; new effects palette remap, channel key, gaussian blur (ids TBD). v0.9: `c0mp` crop + pixel offset, solid rectangle shape. v0.8: added "Export metadata: strip + tag" item (`feat/io-export-metadata`; per-format `CORRUPTED WITH PIXRUPT XDD` tag, metadata-absence test, optional corrupt-EXIF mode).

## 2026-08-21 -- compute colour precision (branch `perf/renderer-compute-precision`)

Bisected: with the new scratch scheme and the old 8-bit store every golden
still passed, so the sort permutation is bit-identical and the whole baseline
delta is the store format. Passthrough error 6/255 over 34403 of 65536 pixels
-> 0/255 over none; ~8% slower (37.3ms -> 40.4ms, `pxlsrt` 1920x1080, RX 580).

- [ ] [`src/renderer.rs`](src/renderer.rs) -- `STORE_FORMAT` `Rgba8Unorm` -> `Rgba16Float`; `COMPUTE_SCRATCH_STRIDE` doc now states it is sized for the wider shader. Test: added `compute_passthrough_preserves_colour` (full 256x256 per-channel sweep through `pxlsrt` with `threshold: 2.0`, error bucketed by luma quintile).
- [ ] [`shaders/pixelsort.wgsl`](shaders/pixelsort.wgsl) -- `out_tex` -> `texture_storage_2d<rgba16float, write>`; `scratch` `array<vec2<u32>>` -> `array<u32>` (bare key, no index -- the slice is never permuted); dropped `pack4x8unorm`/`unpack4x8unorm`, all four `textureStore` sites now re-load the texel via `textureLoad(tex, at(k, line), 0)`.
- [ ] [`shaders/microsort.wgsl`](shaders/microsort.wgsl) -- `out_tex` -> `texture_storage_2d<rgba16float, write>`; `scratch` `vec2<u32>` payload packed colour -> source index; write-back re-loads the named texel. `sort_range` unchanged -- it moves whole `vec2<u32>`s.
- [ ] [`tests/golden/radv-1002-67df/`](tests/golden/radv-1002-67df/) -- regenerated `microsort.png`, `microsort_masked.png`, `microsort_strong.png`, `microsort_whole_line.png`, `pixelsort.png`, `pixelsort_vertical_hue.png`, `pixelsort_whole_line.png`. The lavapipe reference set is NOT regenerated (no lavapipe adapter here) and will flag on that profile until someone reruns it there.
- [ ] [`ROADMAP.md`](ROADMAP.md) -- v0.6.x colour-precision item marked DONE with the as-built note and the deviation from the `(source index, key)` sketch.

## 2026-08-21 -- compute result cache (branch `perf/renderer-compute-cache`)

Preview only: `encode_stack` grew a `use_cache` flag and export/goldens pass
`false`, so what leaves the app is always freshly dispatched and every baseline
is untouched. Cache slots are full-res `STORE_FORMAT` textures, one per compute
entry in the stack, so a second compute entry cannot clobber the first.

- [ ] [`src/renderer.rs`](src/renderer.rs) -- added `ComputeCache` (sample_bg, compute_bgs[3], key, dispatch), `RenderResources::compute_cache: HashMap<usize, ComputeCache>` + `mask_generation`, `plan_compute()` (chain hash over kind/uniform_bytes/passes/mask, cache-slot alloc + prune, dispatch decision), `new_compute_cache()`, `make_compute_bg()` (extracted from `upload_texture`'s local closure, now also called by `new_compute_cache`), `StackTargets::scratch` (buffer kept so cache bind groups can be built later); `MaskRes.generation`; `encode_stack(.., use_cache: bool)` selects cache vs shared `store_bg` and skips the dispatch on a hit; `EffectCallback.settled`; `upload_texture` clears the cache. Test: added `compute_cache_tracks_its_inputs` (first plan dispatches, unchanged reuses, mid-drag change holds, release recomputes, upstream change invalidates, reorder moves the slot, removal prunes).
- [ ] [`src/main.rs`](src/main.rs) -- callback construction passes `settled: !pointer.any_down()`.
- [ ] [`src/golden.rs`](src/golden.rs) -- `gpu()` -> `pub(crate)` for reuse by the renderer test.
- [ ] [`ROADMAP.md`](ROADMAP.md) -- v0.6.x caching item marked DONE with the as-built note.

## 2026-08-16 -- release v0.6.0 (branch `chore/meta-release-v0-6`)

Compute and iterative passes complete the pixel-sort/analog phase. Status now points to the required v0.6.x optimization work before v0.7.

- [x] [`Cargo.toml`](Cargo.toml), [`Cargo.lock`](Cargo.lock) -- package version 0.5.0 -> 0.6.0.
- [x] [`CHANGELOG.md`](CHANGELOG.md) -- 0.6.0 line for compute/iterative support, eight effects, and adapter-specific goldens.
- [x] [`CLAUDE.md`](CLAUDE.md) -- v0.6 marked complete; Next -> required v0.6.x work; v0.6.y remains nonblocking.
- [x] [`ROADMAP.md`](ROADMAP.md) -- current state 0.5.0/21 -> 0.6.0/29; v0.6 marked SHIPPED; next blocker set to v0.6.x.
- [x] [`README.md`](README.md) -- features and usage updated for the stack, masks, undo/redo, projects, compute/iterative effects, and current roadmap.

## 2026-08-16 -- tape RADV baselines (branch `feat/effects-tape-tears`)

- [x] [`tests/golden/radv-1002-67df/tape.png`](tests/golden/radv-1002-67df/tape.png), [`tape_even_tears.png`](tests/golden/radv-1002-67df/tape_even_tears.png) -- RX 580 overrides for the three-tear default and capped/even test case.

## 2026-08-16 -- iterative RADV baselines (branch `refactor/renderer-iterative-passes`)

- [x] [`tests/golden/radv-1002-67df/smear.png`](tests/golden/radv-1002-67df/smear.png), [`channelsmear.png`](tests/golden/radv-1002-67df/channelsmear.png), [`smear_masked.png`](tests/golden/radv-1002-67df/smear_masked.png) -- RX 580 overrides for the iterative defaults and masked compose path; `smear_single_pass` stays within reference tolerance.

## 2026-08-16 -- adapter-specific golden baselines (branch `fix/build-backend-goldens`)

The lavapipe root set remains the reference. Hardware adapters use sparse overrides only for outputs beyond the existing tolerance; RX 580 RADV needs 13.

- [x] [`src/golden.rs`](src/golden.rs) -- `gpu()` returns `AdapterInfo`; new `baseline_profile`, `reference_path`, `profile_path`, and `comparison_path`; update mode creates/removes sparse adapter overrides; failures report adapter/profile.
- [x] [`tests/golden/radv-1002-67df/`](tests/golden/radv-1002-67df/) -- 13 RX 580 / RADV alternatives for derivative, compute-sort, multi-pass, and sampled-map output variance.
- [x] [`ROADMAP.md`](ROADMAP.md) -- golden recipe and v0.3.x as-built notes describe reference fallback plus sparse adapter profiles.
- [x] [`CLAUDE.md`](CLAUDE.md) -- safety-net status records active-adapter regeneration and hardware overrides.

## 2026-07-30 -- note the t4p3 tear-shape complaint (branch `feat/effects-tape-tears`)

Plan-only, on the same branch as the tears work so the note travels with it across the machine move. Records that the tear count/placement is accepted but the band's shape is not.

- [ ] [`ROADMAP.md`](ROADMAP.md) -- new **v0.6.y** section (open, not blocking) describing the current band model (`1.0 - db / height` linear ramp, horizontal-only, straight edges) and five independent candidate fixes: asymmetric envelope, torn edges, vertical pull, leading-edge dropout, within-band magnitude wobble; dependency graph gains a `v0.6.y` line.

## 2026-07-30 -- t4p3: multiple tracking tears (branch `feat/effects-tape-tears`)

Branched off `main`, so it does not depend on the pending `refactor/renderer-iterative-passes`; expect a `REVIEW.md` conflict in the top region when both merge (keep both sections). The fixed head-switch band stays fixed on purpose -- real heads always swap at the same point in the field -- so the new bands are tracking errors layered on top, with per-band position, height and signed drag, and overlapping bands simply summing their drags.

- [x] [`shaders/tape.wgsl`](shaders/tape.wgsl) -- `MAX_TEARS = 8`; bounded per-pixel loop over tracking tears hashed from `seed` (position, height, direction, magnitude), `even` branch replacing hashed positions with `(b + 0.5) / n`; header updated.
- [x] [`src/effects.rs`](src/effects.rs) -- `TapeUniforms` gains `tears` / `tear_size` / `even` (pad `[f32; 2]` -> `[f32; 3]`, 32 -> 48 bytes); `TAPE` spec table gains three entries; defaults `tears: 3.0`, `tear_size: 1.0`.
- [x] [`src/golden.rs`](src/golden.rs) -- new `tape_even_tears` case (8 tears, even spacing) covering the loop bound and the `even` branch.
- [x] [`tests/golden/tape.png`](tests/golden/tape.png) -- regenerated for the new default of 3 tears.
- [x] [`tests/golden/tape_even_tears.png`](tests/golden/tape_even_tears.png) -- new baseline.

## 2026-07-30 -- iterative passes + m0sh, chnlsmr (branch `refactor/renderer-iterative-passes`)

Hook and its two consumers in one branch, not two: `passes()` returning 1 everywhere would be untestable dead code. Every pre-existing baseline stayed byte-identical, which is the proof that `passes == 1` collapses to the old single-pass encoding.

- [ ] [`src/renderer.rs`](src/renderer.rs) -- `MAX_PASSES = 16`; `StackTargets.tmp_bg` + `out_bg(i)`; `encode_stack` plain path now loops `inst.effect.passes()` times ping-ponging against `tmp`, alternation derived backwards from the required final target (`writes_tmp`) so the masked compose still finds its result in `tmp`.
- [ ] [`src/effects.rs`](src/effects.rs) -- `Effect::passes()` (reads instance uniforms, not the kind, so it is a slider); `SmearUniforms` + `ChannelSmearUniforms` with `CanvasDrag` impls; `EffectKind::Smear`/`ChannelSmear` + all match arms; `ALL` 28 -> 30; `SMEAR`/`CHANNEL_SMEAR` spec tables; both added to `drag`/`draggable`.
- [ ] [`shaders/smear.wgsl`](shaders/smear.wgsl) -- new: per-pass drag + `mix(here, dragged, decay)` with luma fade.
- [ ] [`shaders/chnlsmear.wgsl`](shaders/chnlsmear.wgsl) -- new: same, per-channel distances scaled by `spread`.
- [ ] [`src/golden.rs`](src/golden.rs) -- cases `smear_single_pass` (1 vs 6 passes differ by 163505 subpixels) and `smear_masked` (covers the `ends_in_tmp` alternation).
- [ ] `tests/golden/smear*.png`, `tests/golden/channelsmear.png` -- four new baselines.
- [ ] [`CLAUDE.md`](CLAUDE.md) -- effect count 27 -> 29, both smears listed.
- [ ] [`ROADMAP.md`](ROADMAP.md) -- v0.6 branch-order note marked landed, `EffectKind::passes()` corrected to `Effect::passes()`.

## 2026-07-30 -- REVIEW.md entry style rule (branch `docs/meta-review-style`)

Docs only. Entries had grown into multi-paragraph essays; the rule now caps the preamble at 2-3 sentences and pushes rationale to code comments and commit messages. This entry follows it.

- [x] [`CLAUDE.md`](CLAUDE.md) -- new project rule under "Project rules": preamble limit, symbol-naming for per-file lines, rationale belongs in comments/commit messages, ascii-only (promoted from practice to rule).
- [x] [`ROADMAP.md`](ROADMAP.md) -- playbook "Workflow ritual" bullet updated to match, cross-referencing `CLAUDE.md`.

## 2026-07-30 -- plan a fractal pack (branch `docs/meta-fractal-plan`)

Plan-only, on user request for a big new feature: fractals made _from_ the image. New **v0.12** phase.

The framing that keeps this from being wallpaper generation is written down first, because it decides every effect in the pack: a fractal iteration gives each output pixel a _trajectory_ through the complex plane, so use a point on that trajectory as a texture coordinate and sample the source there. The photo then gets smeared along the fractal's own self-similar structure instead of sitting beside a generated pattern; escape-time palette colouring is the fallback for non-escaping regions, not the main event.

Five effects: **`m4ndl`** (one escape-time shader covering Mandelbrot / Julia / Burning Ship / Tricorn via a formula choice, with a trap choice selecting which orbit point becomes the sample coordinate -- nearest approach, last-before-escape, or smooth blend -- and drag moving the centre or Julia's `c`); **`kifs`** (fold UV space N times by translate/rotate/abs/scale -- cheapest of the pack, no escape test, and the most reliably good-looking on arbitrary photos); **`dr0st3`** (logarithmic-spiral recursion, the image inside itself, the most photo-friendly of the five); **`m3ngr`** (Cantor/Sierpinski recursive subdivision, either sampling at the deepest surviving level or punching the survivor set out of the image); **`n3wtn`** (Newton basins on `z^n - 1`, whose smooth interlocking petal boundaries look nothing like escape-time output, which is what earns it a place next to `m4ndl`). New `fractal` category.

Three architecture notes recorded so they are decided before any shader gets written: iteration count is a per-pixel cost knob and must be both exposed _and_ hard-clamped in-shader so no slider position can hang the GPU (that lesson is already paid for -- see v0.6.x); f32 caps usable zoom around 1e5 since WGSL has no f64 and perturbation-based deep zoom is its own project, so the slider should be clamped honestly rather than shipping mush at the far end; and the escape-time effects cost the same order as `pxlsrt`, so they want v0.6.x's cache-and-recompute-on-release to land first. Placed at v0.12 rather than earlier only because two effects want v0.8's colour param kind and blank-canvas source -- the pack needs no new architecture and the phase says so explicitly, so it can move up.

- [x] [`ROADMAP.md`](ROADMAP.md) -- new v0.12 fractal pack phase (framing, five effects with uniforms, three architecture notes), dependency graph updated.

## 2026-07-30 -- split the sorts: m1cr0srt + a true pxlsrt (branch `feat/effects-true-pixel-sort`)

Stacked on `perf/renderer-pixel-sort-rows`, which is still pending review -- merge that one first.

On user report that `pxlsrt` looked like grain/speckle rather than pixel sorting. **This was a design bug in the original effect, not in the per-line rewrite** (the goldens passing unchanged proves the rewrite preserved behaviour): `max_run` was introduced as a cost bound with _skip_ semantics -- `n <= cap` -- so runs longer than 96 were passed through untouched while `min_run` of 4 let tiny noisy runs sort. That is exactly inverted. Long runs are what produce pixel sorting's smooth banded smears, and they were the ones being discarded; only the short noisy ones were scrambled, which is why it read as speckle. It was only visible now because the 3.7x speedup finally made the output watchable.

Per the user's request the old look is kept as its own effect rather than deleted. **`pxlsrt` -> `m1cr0srt`** (micro sort), shader renamed to `microsort.wgsl`, behaviour and all three baselines unchanged (the golden renames are pure content-identical renames). Its header now describes the speckle look honestly instead of claiming to be pixel sort.

New **`pxlsrt`** sorts runs of _any_ length -- no `max_run` at all, because unbounded runs are the effect. That is affordable thanks to a **256-bucket counting sort** instead of a comparison sort: O(n) per run rather than O(n^2), so a run spanning the whole line costs the same per pixel as a short one. Measured at 1920x1080: whole-line sorting is 261ms/frame, i.e. **the same as m1cr0srt's 260ms while sorting 1920-pixel runs instead of <=96-pixel ones**; the default (thresholded) is 292ms, slightly more because every run pays a 256-bucket prefix sum. Keys are 0..1 and derive from 8-bit colour, so 256 buckets is effectively exact, and within-bucket order is preserved, keeping the sort stable. The scatter writes straight to the output texture, so no second scratch region is needed.

Default threshold is 0.25, not 0.55: keys are computed on **linear** (sRGB-decoded) values, so 0.55 catches only highlights and the effect would look like almost nothing happened -- 0.25 linear is about 0.54 as displayed and puts midtones in a run. Documented in both the shader and the uniform, since it is a genuine trap.

Three goldens for the new effect, including the decisive pair: `pixelsort_whole_line` (threshold 0 -> one full-width run per line -> end-to-end smears, 142731 subpixels changed) and `microsort_whole_line` (same params -> skipped as over-long). Also `pixelsort_vertical_hue`, which covers the column path, the branchiest key, and the mirrored bucket index at once.

**Also found, not fixed here:** a compute effect that passes its input straight through still differs from the source by up to 6/255 per channel, concentrated in the shadows (~4400 pixels of the fixture's darkest fifth vs 11 of the brightest). That is the 8-bit _linear_ store hop, and it affects every compute effect. Recorded as a v0.6.x item with a fix that keeps scratch at 8 bytes per pixel.

**Compatibility:** the `pixelsort` slug now means the new effect, so a `.pixrupt` file saved during v0.6 testing will load `pxlsrt` with different-looking output. Acceptable only because v0.6 is untagged -- the "never reuse a kind slug" invariant applies from the tag onward.

- [x] [`shaders/microsort.wgsl`](shaders/microsort.wgsl) -- renamed from `pixelsort.wgsl`, header rewritten to describe the short-runs-only look; logic unchanged.
- [x] [`shaders/pixelsort.wgsl`](shaders/pixelsort.wgsl) -- new shader: unbounded runs, 256-bucket stable counting sort, scatter direct to the output, linear-key note.
- [x] [`src/effects.rs`](src/effects.rs) -- `PixelSortUniforms` -> `MicroSortUniforms` and `EffectKind`/`Effect::PixelSort` -> `MicroSort` throughout; new `PixelSortUniforms` (6 params, no `max_run`) + `EffectKind::PixelSort` and all match arms; `ALL` 27 -> 28; `MICRO_SORT` / `PIXEL_SORT` spec tables; both in `is_compute` and `PerLine`.
- [x] [`src/golden.rs`](src/golden.rs) -- cases renamed to `microsort_*`; new `microsort_whole_line`, `pixelsort_whole_line`, `pixelsort_vertical_hue`.
- [x] `tests/golden/microsort*.png` -- three renamed (content identical) plus the new whole-line case.
- [x] `tests/golden/pixelsort*.png` -- three new baselines (default, whole-line, vertical hue).
- [x] [`ROADMAP.md`](ROADMAP.md) -- new v0.6.x item for compute colour precision, with the measurement and a fix that avoids widening scratch.
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 26 -> 27, both sorts in the list, note on why they were split.

## 2026-07-30 -- pxlsrt: sort per line, not per pixel (branch `perf/renderer-pixel-sort-rows`)

First fix of the v0.6.x optimization phase: the algorithmic one. `pxlsrt` now runs **one compute invocation per line** (row, or column when the axis is vertical) instead of one per pixel. Each invocation copies its line once into its own slice of a new scratch buffer as `vec2<u32>` (packed colour + bitcast key), finds runs in a single left-to-right walk, insertion-sorts each qualifying run in place, then writes the slice back. Every pixel is now read once and written once, and each run is walked and sorted once instead of `run_len` times over.

**Measured 950ms -> 260ms per frame at 1920x1080 on lavapipe (3.7x)**, via a throwaway probe at realistic resolution (the 256x256 golden fixture badly understates it); the probe was removed before committing. That is well short of the ~100x the plan predicted, and the reason is worth recording: the run _walking_ was the redundant part and is gone, but the sort itself remains and is now the dominant cost, while per-line work is far narrower in parallelism (1080 invocations instead of 2M) -- which costs little on software Vulkan but would cost more on a wide GPU.

**Correctness is proven, not assumed:** the per-pixel version ranked each member by (key, index), i.e. a stable ascending sort, and a stable insertion sort produces the same permutation -- so all three `pixelsort*.png` baselines passed **unchanged**, with no regeneration. That was the whole point of having them.

Renderer stays generic: the dispatch shape is new effect metadata (`ComputeDispatch::PerPixel` / `PerLine` in `effects.rs`), and `encode_stack` matches on that enum rather than on the kind, so the layering rule holds. The scratch buffer is allocated per image at 8 bytes per pixel and shared by all compute effects; if an image needs more than the device's `max_storage_buffer_binding_size`, the buffer is skipped and compute entries fall back to a passthrough copy so the rest of the chain still renders.

- [x] [`shaders/pixelsort.wgsl`](shaders/pixelsort.wgsl) -- rewritten: per-line invocation, scratch load pass, single run walk, stable insertion sort, write-back pass.
- [x] [`src/effects.rs`](src/effects.rs) -- new `ComputeDispatch` enum + `EffectKind::compute_dispatch()`.
- [x] [`src/renderer.rs`](src/renderer.rs) -- scratch storage buffer (binding 3, `COMPUTE_SCRATCH_STRIDE`) with a device-limit guard and passthrough fallback, `COMPUTE_LINE_GROUP`, dispatch shape selected from `ComputeDispatch`, `compute_bgs` now `Option`.
- [x] [`ROADMAP.md`](ROADMAP.md) -- v0.6.x first item marked DONE with the measured result and why it fell short of the estimate.
- [x] [`CLAUDE.md`](CLAUDE.md) -- known-issue note updated: this fix landed, remaining v0.6.x items still block v0.7.

## 2026-07-30 -- plan a required pxlsrt optimization phase (branch `feat/effects-grain-blur-moire`)

Kept on this branch rather than its own, since it continues the same perf thread as the m0blur entry below and avoids a pointless REVIEW.md merge conflict against main.

On user report that `pxlsrt` slows/stalls the whole app on a low-power laptop: recorded as a **required v0.6.x phase that blocks v0.7**, not a v1.0 polish item. The measurement written down so nobody has to rediscover it: the shipped shader runs one invocation per pixel, each walking its whole run twice to find both ends and then re-reading every member to compute its rank -- about `3 * max_run` texture loads per pixel, on the order of 600M loads per frame at the default `max_run` of 96 on a 1080p image, redone on every repaint. The deeper problem is redundancy: every member of a run independently rediscovers the same bounds and re-ranks the same members, so each run is processed `run_len` times over.

Four fixes recorded in payoff order: one invocation per _row_ instead of per pixel (the algorithmic fix -- removes the redundancy, roughly two orders of magnitude less work, needs a storage-buffer or workgroup-memory working row and a 1-D dispatch); a key prepass into an `R32Float` texture so the hot loads read one scalar instead of re-deriving luma/saturation/hue; caching the compute output keyed on input + uniform hash and recomputing on the pointer-release signal the undo history already produces (general to every expensive effect, and the biggest win for interactive feel); and a bounded preview resolution, explicitly flagged as a reversal of the v0.3.x decision to drop it, with export staying native. Interim mitigations noted too (lower the default `max_run`, or scale the cap by resolution). The existing `pixelsort*.png` baselines make the rewrite provable, so the plan says to land the algorithm and the caching as separate branches with baselines unchanged.

- [x] [`ROADMAP.md`](ROADMAP.md) -- new v0.6.x optimization phase (cause, four ranked fixes, interim mitigations, verification), `pxlsrt` bullet flagged, v1.0 perf-pass cross-reference, dependency graph updated.
- [x] [`CLAUDE.md`](CLAUDE.md) -- known-issue note under the status so a fresh session sees it immediately.

## 2026-07-28 -- m0blur cost knob (branch `feat/effects-grain-blur-moire`)

Follow-up to the entry below, on user report that `m0blur` slows the whole app. Confirmed genuine per-frame shader cost, not a repaint bug (the app has no `request_repaint`, so it only redraws on input). The cause is that motion blur's taps are spread over the full blur distance, so unlike the other multi-tap effects -- `bl00mbrn` samples a small radius, `t4p3` a narrow chroma window, both cache-friendly -- every tap lands far from the last and misses the texture cache. 16 taps was hardcoded with no way to trade quality for speed.

Tap count is now a `samples` parameter (2-32, default 8, so the default costs half what it did), plus an early-out that skips the loop entirely when `distance` is ~0 instead of sampling the same texel N times. Fewer taps band into visible ghost copies at large distances, which is a usable glitch look rather than only a downgrade. Same pattern as `pxlsrt`'s `max_run`: the expensive dimension is exposed as a slider instead of being a fixed cost the user cannot see. `motionblur.png` regenerated for the new default; every other baseline unchanged.

- [x] [`shaders/motionblur.wgsl`](shaders/motionblur.wgsl) -- `samples` uniform replaces the hardcoded `TAPS`, dynamic loop bound, zero-distance early-out.
- [x] [`src/effects.rs`](src/effects.rs) -- `MotionBlurUniforms.samples` (replacing the pad slot), default 8, `Samples` spec entry.
- [x] [`tests/golden/motionblur.png`](tests/golden/motionblur.png) -- regenerated for the 8-tap default.

## 2026-07-28 -- grain, motion blur, moire (branch `feat/effects-grain-blur-moire`)

Third v0.6 branch: the three remaining single-pass analog effects, grouped like the v0.4 halftone pack because none of them needs anything new -- pure recipe work, renderer untouched. `gr41n` hashes on _pixel cells_ rather than UV so grain size is resolution-independent, quantized by a size slider (1 = per-pixel, larger clumps it), monochrome or per-channel, blended by overlay / soft light (Pegtop's branchless curve) / add with the noise centred so it darkens as much as it lightens. `m0blur` averages 16 taps along an angled line, aspect-corrected so 45 degrees reads as 45 degrees on a non-square image; `fade` slides the span from symmetric ([-0.5, 0.5], camera shake) to a one-sided decaying trail ([-1, 0], a moving object) -- that parameter is the difference between "blurry" and "moving". `1ntrf3rns` beats a rotatable cos*cos grid against the image, rotating about the centre so turning it does not slide it, and *modulates\* rather than overwrites so the image stays readable through the bands; the rotation is the point, since an axis-aligned grid is just a screen door. All three joined the "analog" category. Golden regen added only the three new files, every existing baseline byte-identical.

- [x] [`shaders/grain.wgsl`](shaders/grain.wgsl) -- new shader: cell-quantized seeded hash noise, mono/per-channel, three blend modes.
- [x] [`shaders/motionblur.wgsl`](shaders/motionblur.wgsl) -- new shader: 16-tap directional line blur, aspect-corrected, symmetric-to-trail weighting.
- [x] [`shaders/interference.wgsl`](shaders/interference.wgsl) -- new shader: centre-rotated cos\*cos grid modulating the source.
- [x] [`src/effects.rs`](src/effects.rs) -- `GrainUniforms` / `MotionBlurUniforms` / `InterferenceUniforms`, three `EffectKind` variants + all match arms, `ALL` 24 -> 27, spec tables `GRAIN` / `MOTION_BLUR` / `INTERFERENCE`, "analog" category extended.
- [x] `tests/golden/grain.png`, `tests/golden/motionblur.png`, `tests/golden/interference.png` -- new baselines (defaults on the fixture).
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 23 -> 26, three effects added to the shipped list.

## 2026-07-28 -- analog tape effect (branch `feat/effects-analog-tape`)

Second v0.6 branch: `t4p3` (analog tape), back to the plain fragment recipe now that the compute gate is built. One shader stacking the four composite-video artefacts: per-scanline horizontal jitter (hash per line, not per pixel, so a whole line shifts together and straight edges go ragged); a head-switch tear band whose drag ramps to full at the top of the band and releases over its height, leaving the torn diagonal edge; chroma bleed done properly in YCbCr -- luma comes from the sharp sample while Cb/Cr are averaged over a triangular-weighted horizontal window, because composite carries colour at a fraction of the luma bandwidth; and monochrome tape grain riding on luma only. Band height and tap count are fixed constants (properties of the format, not worth sliders). Params: chroma bleed, line jitter, tear position, tear drag (signed), grain, seed. New "analog" category, the first since v0.2. Golden regen added only `tape.png`, all existing baselines byte-identical.

- [x] [`shaders/tape.wgsl`](shaders/tape.wgsl) -- new shader: line jitter, head-switch tear, YCbCr chroma bleed, luma grain.
- [x] [`src/effects.rs`](src/effects.rs) -- `TapeUniforms` (6 params, two vec4), `EffectKind::Tape` + all match arms, `ALL` 23 -> 24, spec table `TAPE`, new "analog" category.
- [x] [`tests/golden/tape.png`](tests/golden/tape.png) -- new baseline (defaults on the fixture).
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 22 -> 23, `t4p3` added to the shipped list.

## 2026-07-26 -- compute stage + pixel sort (branch `feat/effects-pixel-sort`)

First v0.6 branch, two commits: the compute-pass architecture, then `pxlsrt` on top of it. **Deviation from the roadmap's suggested order, on purpose:** it proposed a stage-only branch with `is_compute()` false everywhere, but that would have landed a compute pipeline no test can reach -- unprovable dead code. Folding the first compute effect in makes every new line exercised by a golden, and the two commits keep the review granular.

**Stage.** `EffectKind::is_compute()` next to `uses_map()`; compute kinds get a `ComputePipeline` (entry point `cs_main`) on their own 3-binding layout (uniform with dynamic offset, input texture, write-only storage output -- no sampler, compute uses `textureLoad`) and no render pipeline at all. The sRGB question the roadmap flagged is settled: storage textures cannot be sRGB, so a compute entry writes a linear `Rgba8Unorm` scratch (`STORE_FORMAT`) and an identity pass copies it onward -- the shader reads sRGB-decoded values and stores them raw, the copy samples them raw and the sRGB render target re-encodes, so colour is preserved and the only cost is 8-bit linear quantization for that one hop. Intermediates keep their format, which is why all 24 pre-existing baselines came back byte-identical. Masked compute entries route through the existing compose pass (dispatch -> copy into `tmp` -> mix) rather than bypassing it, so "every effect is maskable" still holds.

**Effect.** `pxlsrt` finds runs of contiguous pixels whose key (luma / saturation / hue) sits on the chosen side of a threshold and sorts each run by that key. Each invocation handles one pixel: it walks its run, counts how many members sort before it, and scatters itself to `run_start + rank` -- ranks are a permutation, so every destination is written exactly once and no scratch buffer, workgroup memory, or read-write storage is needed. Run bounds are threshold-only so all members agree on the span, and `max_run` both filters over-long runs and bounds the walk, making it the cost knob. Params: axis, sort key, run side, threshold, min/max run, reverse.

- [x] [`shaders/pixelsort.wgsl`](shaders/pixelsort.wgsl) -- new compute shader: key extraction (luma/saturation/hue), run walk, rank-and-scatter sort.
- [x] [`src/renderer.rs`](src/renderer.rs) -- `STORE_FORMAT`, `COMPUTE_WORKGROUP`, `compute_layout` + `compute_pipelines`, storage scratch + `store_bg` + `compute_bgs` in `StackTargets`, compute dispatch branch in `encode_stack` with the masked path routed through compose.
- [x] [`src/effects.rs`](src/effects.rs) -- `PixelSortUniforms` (7 params, two vec4), `EffectKind::is_compute()`, `EffectKind::PixelSort` + all match arms, `ALL` 22 -> 23, spec table `PIXEL_SORT`, "distortion" category entry.
- [x] [`src/golden.rs`](src/golden.rs) -- `pixelsort_strong` (params that actually sort the fixture) and `pixelsort_masked` (proves compute composes through a mask) cases.
- [x] `tests/golden/pixelsort*.png` -- three new baselines (default, strong, masked).
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 21 -> 22, `pxlsrt` added to the shipped list.

## 2026-07-26 -- roadmap: GPU-only correction (branch `docs/meta-handoff`)

Correction to the entry below, on user challenge: the roadmap still carried the CPU-effect model inherited from the external plan merged in at the start of v0.3.x, which contradicts the project being GPU-first. Pixel sort does not need the CPU -- it needs a different parallelism shape (a whole run of pixels written from one invocation), which is what compute shaders are for. v0.6's architecture is now **compute-pass support** (`EffectKind::is_compute()`, storage-texture dispatch inside the same encoder) instead of a CPU stage: no blocking readback, no cache/invalidate layer, no upload-back, no worker thread, and masking/chaining/goldens keep working unchanged. Design sketch rewritten accordingly, including the one trap that can silently move every existing baseline (storage textures cannot be sRGB -- decide the view-format vs linear-intermediates question on the architecture branch). `pxlsrt` becomes one invocation per row with an insertion sort per run; `fl00d` becomes an iterative dilation instead of a CPU queue walk. The CPU stage moves to v0.10, where byte corruption genuinely requires running JPEG/PNG codecs -- so that phase now carries the readback/cache/`src/cpu.rs` machinery it alone needs. Design principle restated: GPU-only image processing; CPU exists solely for authoring input (`src/brush.rs` turning drags into mask texels), never for pixels in the effect chain.

- [x] [`ROADMAP.md`](ROADMAP.md) -- GPU-only design principle; v0.6 recast as compute-pass support (rationale, sRGB storage-texture trap, pxlsrt shape, branch order); `fl00d` iterative-GPU; v0.10 as the sole CPU phase with its own hook; v1.1 no longer a "port from CPU"; dependency-graph annotations.
- [x] [`CLAUDE.md`](CLAUDE.md) -- next-phase line: compute-pass support, GPU-only note.

## 2026-07-26 -- roadmap handoff expansion (branch `docs/meta-handoff`)

Docs-only. Makes `ROADMAP.md` self-sufficient so any future session (or a less capable model) can continue in the same architecture without re-deriving conventions from the diff history. New "Implementation playbook" section: a codebase map (seven files, what each may know about, and the layering rule that renderer.rs never matches on an effect while effects.rs never touches wgpu), a step-by-step recipe for adding a single-pass GPU effect (every dispatch point in order, the all-f32 / <= 64 byte uniform rules, named-const spec tables, the byte-identical-baselines proof, and the explicit list of files NOT to touch), a recipe for map effects, the hard invariants, how to slice a phase into branches, and the per-branch workflow ritual (REVIEW.md ascii-only, commit -s, review gate, mojibake recovery, user-side push, release/tag steps). Status refreshed to v0.5.0 shipped with an as-built note on v0.5 (compose pass generalized masking; accumulated warp shipped as the `w4rpm4p` map path). Forward phases gained the design work needed before code: v0.6 CPU-effect hook (stack splitting at CPU entries, blocking readback reuse, the caching requirement, src/cpu.rs placement, rayon needs approval, suggested branch order), v0.7 3D gate (non-fullscreen vertex stage + opt-in depth attachment), v0.8 prerequisites (a colour ParamKind and a blank-canvas source for generators). Dependency graph redrawn to show shipped vs remaining gates.

- [x] [`ROADMAP.md`](ROADMAP.md) -- playbook (codebase map, effect recipes, invariants, branch slicing, workflow ritual), current-state refresh, v0.5 as-built note, phase markers, v0.6/v0.7/v0.8 design sketches, redrawn dependency graph.

## 2026-07-26 -- release v0.5.0 (branch `chore/meta-release-v0-5`)

v0.5 complete; per release discipline: version bump, one-line changelog entry, status refresh, annotated tag `v0.5.0` on the merge.

- [ ] [`Cargo.toml`](Cargo.toml) / [`Cargo.lock`](Cargo.lock) -- version 0.4.0 -> 0.5.0.
- [ ] [`CHANGELOG.md`](CHANGELOG.md) -- 0.5.0 line: brush masks, compose pass, map effects, three new effects.
- [ ] [`CLAUDE.md`](CLAUDE.md) -- status: v0.5 complete (what shipped, where); next = v0.6 CPU-effect support + pixel sort/analog pack.

## 2026-07-26 -- painted warp map effect (branch `feat/effects-warp-accumulate`)

Fifth and last v0.5 branch: `w4rpm4p` (painted warp map), the roadmap's "accumulated w4rp". The entry's brush-painted R8 texture is consumed as a height field: the shader displaces UVs along its gradient (4 taps at `spread` distance), so positive strength pulls the image toward painted ridges (pinch), negative pushes away (bulge); flat regions stay put and strokes accumulate through the existing brush flow. Displacement is bounded by |strength| \* 0.5 regardless of edge hardness. Renderer grows a map path: `EffectKind::uses_map()` kinds get pipelines on a 4-binding layout (common three + map at binding 3); `MaskRes` carries map bind groups alongside compose ones; a 1x1 zero map (wgpu zero-init, no write) backs unpainted entries so they render as exact passthrough -- proven by `warpmap.png` being byte-identical to `none.png` while `warpmap_painted.png` (half mask as height field) shows the seam displacement. Map effects skip the mask compose: the paint IS the effect. No main.rs changes -- the existing brush button, upload, and id plumbing just work.

- [x] [`shaders/warpmap.wgsl`](shaders/warpmap.wgsl) -- new shader: 4-tap gradient of the painted map, UV displacement along it.
- [x] [`src/effects.rs`](src/effects.rs) -- `WarpMapUniforms` (strength/spread, one vec4), `EffectKind::WarpMap` + all match arms, `ALL` 21 -> 22, spec table `WARP_MAP`, `EffectKind::uses_map()`, "distortion" category entry.
- [x] [`src/renderer.rs`](src/renderer.rs) -- `bind_group_layout_entries()` extracted; `map_layout` + per-kind pipeline layout pick; `zero_map_view`/`zero_map_bgs`; `MaskRes.map_bgs` + `make_map_bgs`; map branch in `encode_stack` (single pass, no compose); rebuilds on image upload.
- [x] [`src/golden.rs`](src/golden.rs) -- new `warpmap_painted` case (half mask as height field).
- [x] [`tests/golden/warpmap.png`](tests/golden/warpmap.png) / [`tests/golden/warpmap_painted.png`](tests/golden/warpmap_painted.png) -- new baselines.
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 20 -> 21, `w4rpm4p` added to the shipped list.

## 2026-07-26 -- slice repeat effect (branch `feat/effects-slice-repeat`)

Fourth v0.5 branch: `sl1c3rpt` (slice repeat), second of the painted-effect trio. Freezes a 1-pixel slice (column or row at `position`) and stretches it across the signed span `position .. position + extent` -- the window-smear glitch; the far edge of the span is a hard cut, the rest of the image untouched. Drag-interactive (`CanvasDrag`): the along-axis drag component grows/shrinks the smear (the roadmap's "stretch along the drag vector"), the cross-axis component slides the frozen slice. Params: axis choice (Vertical/Horizontal), position (0..1), extent (-1..1, scales, rand -0.5..0.5). Lives under "distortion". Golden regen added only `slicerepeat.png`, all existing baselines byte-identical.

- [x] [`shaders/slicerepeat.wgsl`](shaders/slicerepeat.wgsl) -- new shader: clamp span coordinate to the frozen slice, single sample.
- [x] [`src/effects.rs`](src/effects.rs) -- `SliceRepeatUniforms` (axis/position/extent, one vec4) + `CanvasDrag` impl, `EffectKind::SliceRepeat` + all match arms, `ALL` 20 -> 21, spec table `SLICE_REPEAT`, "distortion" category entry, drag/draggable dispatch.
- [x] [`tests/golden/slicerepeat.png`](tests/golden/slicerepeat.png) -- new baseline (defaults on the fixture).
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 19 -> 20, `sl1c3rpt` added to the shipped list.

## 2026-07-26 -- bloom burn effect (branch `feat/effects-bloomburn`)

Third v0.5 branch: `bl00mbrn` (bloom burn), first of the painted-effect trio. Single-pass shader: highlights above a luma threshold bleed outward as a soft glow (two rings of 8 taps, inner ring rotated half a step, aspect-corrected so the glow stays circular in pixels), then the result is pushed toward overexposure and oversaturation -- burned-in CRT look. Thresholded taps renormalize by `1 - threshold` so lowering the cutoff widens the glow without dimming it. Params: threshold (rand 0.3-0.9), radius (UV, scales), bloom strength (scales), burn (scales). Lives under "color & tone". Every dispatch point enumerates `EffectKind::ALL`, so pipelines, golden cases, and `.pixrupt` round-trip picked it up from the enum arms alone; golden regen added only `bloomburn.png`, all existing baselines byte-identical.

- [x] [`shaders/bloomburn.wgsl`](shaders/bloomburn.wgsl) -- new shader: thresholded 16-tap glow + burn push.
- [x] [`src/effects.rs`](src/effects.rs) -- `BloomBurnUniforms` (threshold/radius/bloom/burn, one vec4), `EffectKind::BloomBurn` + all match arms, `ALL` 19 -> 20, spec table `BLOOM_BURN`, "color & tone" category entry.
- [x] [`tests/golden/bloomburn.png`](tests/golden/bloomburn.png) -- new baseline (defaults on the fixture).
- [x] [`CLAUDE.md`](CLAUDE.md) -- effect count 18 -> 19, `bl00mbrn` added to the shipped list.

## 2026-07-25 -- brush painting (branch `feat/ui-brush-painting`)

Second v0.5 branch: the painted half of the interaction model. New `src/brush.rs`: CPU brush (radius in mask texels, hardness core + smoothstep falloff, flow, erase) stamping dabs along drag segments (quarter-radius spacing, no gaps) into per-entry R8 masks capped at 1024 long edge (~1 MB uploads, soft masks don't need image res). Stack panel: per-entry "brush" toggle (creates an all-zero mask -- effect hidden until painted in), fill / empty / off buttons, brush sliders while painting. Canvas: brush mode reroutes clicks+drags to painting (crosshair cursor); normal randomize/drag routing untouched otherwise. Masks live app-side keyed by `StackEntry.id` for the whole session (undo can resurrect an entry, mask intact); dirty masks upload once per change, and masks returning to the live set (undo resurrect / eye re-enable) re-dirty so the renderer re-uploads what it pruned. New image load clears masks (painted against old geometry). Masks stay outside undo history and `.pixrupt` v1 by design.

- [x] [`src/brush.rs`](src/brush.rs) -- new module: `Mask`, `Brush`, `mask_size` cap, dab/stroke math; tests for cap, dab shape/erase/clipping, gap-free strokes.
- [x] [`src/main.rs`](src/main.rs) -- mask/brush/painting/next_id/prev_mask_ids/stroke_last state; picker assigns entry ids; `mask_controls_ui` per entry; canvas paint routing; `drain_mask_uploads` (dirty + resurrect); `active_stack` carries mask ids; image load clears masks; project load assigns fresh ids; test `active_stack_carries_mask_ids`.
- [x] [`src/effects.rs`](src/effects.rs) -- `labeled_slider` widened to pub(crate) (brush sliders share the look); `id` allow(dead_code) dropped.
- [x] [`src/renderer.rs`](src/renderer.rs) -- `EffectInstance::unmasked` marked test-only-use.

## 2026-07-25 -- renderer mask compose (branch `refactor/renderer-mask-compose`)

First v0.5 branch: mask plumbing in the renderer. Masking is a generic compose pass (`out = mix(prev, effected, mask)`, `shaders/mask_mix.wgsl`) rather than per-shader mask code -- every effect, present and future, is maskable without touching its WGSL. A masked entry renders in two passes: effect into a new third scratch intermediate (`tmp`), then the compose blend into the normal ping/pong output, so chain parity is unchanged. Masks are R8 textures keyed by a new stable `StackEntry.id` (survives reorders; side data stays out of the Copy struct), cached renderer-side with three prebuilt compose bind groups (source/ping/pong inputs), rebuilt on image upload, pruned when entries drop their ids. The stack API moves from `Vec<Effect>` to `EffectInstance { effect, mask: Option<u64> }`; the app passes unmasked instances until the brush branch. All 21 existing goldens pass unchanged; new `masked_invert` golden (half-mask -> invert on exactly one side) covers the compose path; `mask_mix.wgsl` joined shader validation.

- [x] [`shaders/mask_mix.wgsl`](shaders/mask_mix.wgsl) -- new compose shader (prev + effected + mask -> mix).
- [x] [`src/renderer.rs`](src/renderer.rs) -- `EffectInstance`/`MaskUpload` types, compose layout+pipeline, `StackTargets` gains source/tmp views + input helpers, `MaskRes` cache with `upload_mask`/`prune_masks`/bind-group rebuild, `encode_stack` two-pass masked path, `encode_pass` helper, callback gains `mask_uploads`.
- [x] [`src/effects.rs`](src/effects.rs) -- `StackEntry.id` (stable identity for side data; allow(dead_code) until the brush branch).
- [x] [`src/main.rs`](src/main.rs) -- `active_stack()` returns unmasked `EffectInstance`s; callback passes empty `mask_uploads`.
- [x] [`src/project.rs`](src/project.rs) -- loaded entries get `id: 0` (masks not serialized in schema v1).
- [x] [`src/golden.rs`](src/golden.rs) -- cases carry instances; synthetic half-mask + `masked_invert` case.
- [x] [`tests/golden/masked_invert.png`](tests/golden/masked_invert.png) -- new baseline (left half source, right half inverted).

## 2026-07-25 -- release v0.4.0 (branch `chore/meta-release-v0-4`)

v0.4 keystone complete: version bump, first CHANGELOG, status sync, annotated tag `v0.4.0` on the merge.

- [ ] [`Cargo.toml`](Cargo.toml) / [`Cargo.lock`](Cargo.lock) -- version 0.1.0 -> 0.4.0.
- [ ] [`CHANGELOG.md`](CHANGELOG.md) -- new; one line per tagged phase, retroactive lines for untagged 0.1-0.3.
- [ ] [`CLAUDE.md`](CLAUDE.md) -- status: v0.4 complete (what shipped, where); next = v0.5 brush masks.

## 2026-07-25 -- .pixrupt project files (branch `feat/io-project-file`)

Final v0.4 keystone branch: versioned JSON project files. The ParamSpec keys become the serialization schema -- each stack entry stores its kind slug, enable flag, and a key->f32 param map, plus an image reference (absolute path + FNV-1a 64 content hash, no hashing dep) and the global multiplier. No new buttons: the load picker now lists `.pixrupt` files (dispatches on extension), and typing a `.pixrupt` name in the save dialog writes the project instead of an image (hover texts say so). Loading restores stack + multiplier and reloads the referenced image; a missing image (with a fallback try next to the project file) or hash mismatch warns but still applies the stack; loading is a structural edit, so it is undoable. Forward compat: unknown param keys ignored, missing params keep defaults, unknown effect kinds error by name, newer schema versions refuse cleanly. First new deps since scaffold: serde + serde_json (approved).

- [x] [`Cargo.toml`](Cargo.toml) / [`Cargo.lock`](Cargo.lock) -- serde (derive) + serde_json.
- [x] [`src/project.rs`](src/project.rs) -- new module: schema structs, FNV-1a 64 hashing, `to_file`/`to_stack`/`save`/`load`, round-trip + unknown-handling tests.
- [x] [`src/effects.rs`](src/effects.rs) -- `EffectKind::slug`/`from_slug`; `fields`/`fields_mut` widened to pub(crate); `key` allow(dead_code) removed.
- [x] [`src/main.rs`](src/main.rs) -- `source_path` field; load/save dispatch on the `.pixrupt` extension; `save_project`/`load_project`; hover texts.
- [x] [`src/picker.rs`](src/picker.rs) -- `.pixrupt` added to the listed extensions.
- [x] [`src/golden.rs`](src/golden.rs) -- golden filenames now come from `EffectKind::slug` (same strings as before).

## 2026-07-25 -- undo/redo (branch `feat/effects-undo-redo`)

Fourth v0.4 keystone branch: snapshot-based history over the effect stack. A snapshot is at most 16 Copy entries (~40 bytes each), so states are stored whole -- no command objects. Structural edits (add/remove/reorder/enable-toggle/clear) commit immediately as their own steps; param-only edits open a coalescing window that commits once the pointer is released, so a whole slider or canvas drag undoes as one step (no timer needed). Depth capped at 64. Undo also closes any open param window first, returning to the pre-drag state. UI: top-bar undo/redo buttons (enabled-state aware, reachable even when the stack panel is hidden), Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y shortcuts (redo matched before undo so the extra Shift can't fall through), and a "clear" button in the stack panel header -- the r3$3t successor from the ROADMAP TODO, undoable like any structural edit. Multiplier stays a view knob outside history.

- [x] [`src/main.rs`](src/main.rs) -- history fields (undo/redo/baseline/last_stack/pending), `stacks_eq`/`stacks_differ_structurally` helpers, `history_tick` (end-of-frame change detector), `undo`/`redo`/`push_undo`, top-bar buttons, shortcuts in `update`, stack-panel "clear", tests `history_structural_undo_redo` + `history_coalesces_param_drag`.
- [x] [`ROADMAP.md`](ROADMAP.md) -- v0.4 undo bullet updated to the shipped snapshot/coalescing design; r3$3t TODO marked done.

## 2026-07-25 -- effect stack UI (branch `feat/ui-effect-stack`)

Third v0.4 keystone branch: the app state becomes a real multi-effect stack. The picker checkboxes now append (with randomized params, becoming the canvas target) or remove entries -- one instance per kind for now, since a checkbox can't express duplicates; the stack caps at the renderer's `MAX_STACK` (16) with a red error label when full. The right panel becomes the stack list: one collapsible section per entry with enable ("on") toggle, move up/down, remove, per-entry rndm, a "canvas target" radio (image clicks/drags route to that entry), and the generated param sliders; the global multiplier now scales every enabled entry and hides only when nothing scalable is enabled. Reorder/remove ops are collected during the draw and applied after the loop, keeping the selection on the same logical entry.

- [ ] [`src/effects.rs`](src/effects.rs) -- new `StackEntry` (effect + enabled flag), the unit the stack/undo/project-file work shares.
- [ ] [`src/main.rs`](src/main.rs) -- `effect: Effect` state replaced by `stack: Vec<StackEntry>` + `selected`; picker append/remove wiring; `params_ui` -> `stack_ui` + `StackOp`/`apply_stack_op`; canvas click/drag/cursor route to the selected entry; `active_stack()` filters enabled entries; tests reworked (`picker_appends_pixelate`, `unchecking_removes_entry`, new `stack_ops_track_selection`).

## 2026-07-25 -- renderer stack pipeline (branch `refactor/renderer-stack-pipeline`)

Second v0.4 keystone branch: the renderer now renders an ordered `&[Effect]` list instead of one effect. Pass i samples the previous output (the source image for pass 0) and renders into one of two ping-pong intermediate textures at source resolution; the on-screen canvas and the export path both resample the final intermediate through the identity (`n0n3`) pipeline. Per-pass params ride a dynamically-offset uniform buffer (one 64-byte slice per entry at the device's offset alignment, `MAX_STACK` = 16), so N passes share one submit without last-write-wins clobbering. The app still drives a single active effect (`active_stack()` returns 0 or 1 entries); the stack UI is the next branch. Behavior-preserving: all 19 goldens pass unchanged (a regen reproduced byte-identical files); a new `stack_chromatic_invert` golden covers the multi-pass chain.

- [x] [`src/renderer.rs`](src/renderer.rs) -- `StackTargets` (source bind group + ping/pong views/bind groups), dynamic-offset uniform layout + per-entry `write_uniforms`, `encode_stack` pass loop, `render_to_rgba` takes `&[Effect]` and finishes with an identity resample, `EffectCallback.effect` -> `effects: Vec<Effect>` (prepare encodes stack passes; paint resamples final output), `MAX_STACK` const.
- [x] [`src/main.rs`](src/main.rs) -- new `active_stack()` helper (empty for `n0n3`, else one multiplier-scaled entry); callback + save call sites updated.
- [x] [`src/golden.rs`](src/golden.rs) -- cases become (name, stack) pairs; new `stack_chromatic_invert` case.
- [x] [`tests/golden/stack_chromatic_invert.png`](tests/golden/stack_chromatic_invert.png) -- new baseline (chromatic feeding invert).

## 2026-07-25 -- declarative param specs (branch `refactor/effects-param-specs`)

First v0.4 keystone branch. Each effect now declares its parameters as a static `&[ParamSpec]` table (key, label, control kind, f32 slot index, scales flag, randomize-range override); the right panel, `rndm`, and the global multiplier are generic loops over the specs instead of four hand-written 19-arm match blocks. Uniform structs are untouched (still the Pod GPU layer) -- since every field is f32, a spec addresses its field by slot index via bytemuck casts. Control kinds: Slider, InvertedSlider (dither's backwards Amount), Toggle, Choice (pairing/axis/line rows), Seed (slider + reroll button; f32-backed until CPU-effect u64 seeds). Channel shift's R/G/B -> C/M/Y relabeling survives via per-spec alt labels keyed off the Choice param. Behavior-preserving: goldens green, scalable/scaled/randomize semantics identical. The `key` field is the serialization hook for the `.pixrupt` branch.

- [x] [`src/effects.rs`](src/effects.rs) -- new ParamKind/ParamSpec types + const-fn builders; per-kind spec tables; generic `ui`/`randomize`/`scaled`/`scalable`; `uniform_bytes_mut`/`fields`/`fields_mut` accessors; hand-written match blocks and `cycle_checkbox` removed; new tests `specs_match_uniform_layouts` + `randomize_stays_in_spec_ranges`.
- [x] [`src/main.rs`](src/main.rs) -- `effect.ui(ui, &mut self.rng)` (rng feeds the seed reroll button).

## 2026-07-25 -- status: v0.3.x complete (main, governance edit)

- [ ] [`CLAUDE.md`](CLAUDE.md) -- status notes the v0.3.x safety net as complete; "Next" now points at the v0.4 keystone and its release-discipline start.

## 2026-07-25 -- toolchain pin (branch `chore/build-toolchain-pin`)

Second half of the v0.3.x safety net: pin the compiler so goldens, clippy, and fmt always run against a known toolchain. Pinned to 1.96.0 (the current stable on the dev machine) with rustfmt + clippy components. Bumps are deliberate, own-commit acts. Build, tests (4/4 incl. goldens), clippy, fmt all verified under the pin.

- [x] [`rust-toolchain.toml`](rust-toolchain.toml) -- new; channel 1.96.0, components rustfmt + clippy.

## 2026-07-25 ""- golden-image harness (branch `test/effects-golden-harness`)

The v0.3.x pre-keystone safety net from `ROADMAP.md`: render every effect at default params over a committed 256×256 fixture, read pixels back off the GPU, compare against baseline PNGs with a small tolerance (per-channel diff "�� 2, "�� 0.2% bad pixels ""- step-edge effects can flip whole pixels on driver float variance). `UPDATE_GOLDEN=1 cargo test golden` regenerates. Lives as a test-only `src/golden.rs` module (crate is a binary without a lib target, so `tests/golden.rs` can't import the renderer); `tests/` holds only the fixture and baselines. Baselines generated on lavapipe.

- [x] [`src/golden.rs`](src/golden.rs) ""- new test-only module: deterministic fixture generator, headless wgpu device, render"�-readback"�-compare loop, `UPDATE_GOLDEN` regen path.
- [x] [`src/main.rs`](src/main.rs) ""- register `#[cfg(test)] mod golden`.
- [x] [`src/renderer.rs`](src/renderer.rs) ""- `upload_texture` widened to `pub(crate)` so the harness can feed the fixture directly.
- [x] [`src/effects.rs`](src/effects.rs) ""- `EffectKind` derives `Debug` (golden filenames); pre-existing rustfmt drift in `scalable()` folded in.
- [x] [`tests/fixtures/input.png`](tests/fixtures/input.png) ""- committed fixture: gradients + disc + ring + checker + noise band.
- [x] `tests/golden/*.png` ""- 19 baseline images, one per effect (incl. `none` passthrough).

## 2026-07-25 ""- merge external plan into roadmap (branch `docs/meta-roadmap-merge`)

Fold the useful parts of an externally written plan (files.zip: pixrupt-plan.md + throwie-footprint.md) into `ROADMAP.md`, treating the current GPU-first codebase as source of truth. Adopted: golden-image regression harness + toolchain pin as a pre-v0.4 safety net; declarative param specs (generated UI, seed as first-class param kind) folded into the v0.4 keystone; release discipline (0.x tags + one-line CHANGELOG); seeded-reproducibility design principle; new effects folded into existing phases ""- grain `gr41n` + motion blur `m0blur` into v0.6, print & texture pack (`3r0d3` erosion, `$k3tch` sketch, `hlft` upgrades, `c4m0` camo generator w/ "new canvas" source, `d$trss` distress, chrome/gold/steel `lut` ramps) into v0.8. Dropped as already-covered or contradicting the codebase: CPU-first effect model, preview-downscale pipeline, one-screen UX phase, squash-merge workflow.

- [ ] [`ROADMAP.md`](ROADMAP.md) ""- new "Release discipline" section, seeded-reproducibility principle, v0.3.x golden-harness phase, v0.4 param-spec architecture + shipped-early note, v0.6/v0.8 effect additions, updated current-state (18 effects) and dependency graph.
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- "Next" now points at the v0.3.x golden harness before the v0.4 keystone, and the keystone gains the param-spec refactor.

## 2026-07-17 ""- hide dead multiplier (branch `feat/effects-expand`)

The global Multiplier is a no-op for effects whose only params are levels/counts/locations (dither `levels`, threshold `cutoff`, mirror `position`) ""- `scaled()` leaves them untouched ""- so it read as broken. Add `Effect::scalable()` and only show the Multiplier when the active effect actually has a magnitude to scale.

- [ ] [`src/effects.rs`](src/effects.rs) ""- new `Effect::scalable()` (false for None/Threshold/Dither/Mirror).
- [ ] [`src/main.rs`](src/main.rs) ""- `params_ui` gates the Multiplier label+slider+separator behind `effect.scalable()`.

## 2026-07-17 ""- warp: circular falloff (branch `feat/effects-expand`)

Audit of all shaders for aspect/aliasing issues after the halftone fix. Only `w4rp` shared the class: `length(uv - center)` measured the falloff in uv, so the warp region was an ellipse on non-square images. Measure the radius in image-square space (x delta scaled by `textureDimensions` aspect) for a true circle; displacement still follows the raw uv delta. Blocky effects (`pxl8`/`palm0$`/`blkdsp`) keep their rectangular-in-uv cells by design; `crt`'s smooth cosine can still shimmer at extreme scanline counts (needs display resolution to fix ""- left as-is).

- [ ] [`shaders/warp.wgsl`](shaders/warp.wgsl) ""- radius measured in aspect-corrected space; comment updated.
- [ ] [`src/effects.rs`](src/effects.rs) ""- `scaled` Warp: multiply `strength` only, not `radius` (scaling the radius blanketed the whole image at high multipliers instead of warping harder).

## 2026-07-17 ""- halftone: round dots + anti-alias (branch `feat/effects-expand`)

`hlft` dots were elliptical on non-square images (square-in-uv cells) and the hard `step()` edge aliased the varying dot grid into moiré rings ("mandala" look). Square the cells in image space via `textureDimensions` aspect (columns = `cells`, rows = `cells / aspect`) so dots are circular, and anti-alias the disc edge with `smoothstep` over ~one screen pixel (`fwidth`) to kill the moiré.

- [ ] [`shaders/halftone.wgsl`](shaders/halftone.wgsl) ""- aspect-square grid; `step()` "�- `smoothstep` AA edge.

## 2026-07-17 ""- dither: per-cell grid + slider direction (branch `feat/effects-expand`)

Two `dthr` fixes. (1) The Bayer threshold was taken per **device pixel**, so on a large canvas the pattern collapsed into near-invisible high-frequency noise. Rewrite to bucket the image into a `cells`-wide uv grid and sample+dither per cell ""- resolution-independent, visibly chunky; a new "Cells" slider sets dot size. (2) The `levels` slider ran backwards (raising it = finer quantization = closer to original); expose an "Amount" (1..6) that grows with the effect, mapped to `levels = 8 - amount`.

- [ ] [`shaders/dither.wgsl`](shaders/dither.wgsl) ""- `Uniforms` gains `cells`; sample+Bayer per uv cell instead of per `@builtin(position)` pixel.
- [ ] [`src/effects.rs`](src/effects.rs) ""- `DitherUniforms` gains `cells` (default 128, levels default 3); `ui` adds "Cells" (16..512) slider and keeps inverted "Amount" (1..6); randomize sets `cells 32..256`, `levels 2..7`.

## 2026-07-17 ""- halftone & dither effects (branch `feat/effects-expand`)

Add the v0.4 effect quartet as single-pass WGSL effects (no stack needed), under a new "halftone & dither" picker category: `thrsh` (threshold ""- 1-bit Rec.601 luma cut), `dthr` (ordered 4x4 Bayer dither, per-channel quantize to N levels, device-pixel-locked pattern), `crt` (scanlines ""- cosine raster darkening, count + strength), `hlft` (halftone dot screen ""- per-cell luma drives black-ink disc radius on white). Each follows the established per-effect pattern (uniform struct + WGSL + enum arms); the renderer auto-builds a pipeline per kind and `all_shaders_validate` covers the new shaders.

- [ ] [`shaders/threshold.wgsl`](shaders/threshold.wgsl) ""- new; 1-bit luma cut at `cutoff`.
- [ ] [`shaders/dither.wgsl`](shaders/dither.wgsl) ""- new; 4x4 Bayer ordered dither, `levels` steps/channel, Bayer index from `@builtin(position)`.
- [ ] [`shaders/crt.wgsl`](shaders/crt.wgsl) ""- new; cosine scanline mask, `count` lines × `strength` depth.
- [ ] [`shaders/halftone.wgsl`](shaders/halftone.wgsl) ""- new; per-cell luma "�- ink-disc radius, black dots on white.
- [ ] [`src/effects.rs`](src/effects.rs) ""- four uniform structs (`Threshold/Dither/Crt/HalftoneUniforms`); `EffectKind` + `Effect` variants; new "halftone & dither" `CATEGORIES` group; `ALL` (15"�-19); `label`/`subtitle`/`shader_source`/`default_effect`/`kind`/`uniform_bytes`/`scaled`/`randomize`/`ui` arms. None are draggable. `scaled`: crt scales `strength`, halftone scales `cells`; threshold `cutoff` / dither `levels` are level/count no-ops.
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- status: effect count 14"�-18, list the four new ids, note the v0.4 shader effects shipped ahead of the stack keystone.

## 2026-06-17 ""- left-panel action bar (branch `feat/ui-action-buttons`)

Panel rework. Window-wide top bar holds the app name (left) and an exit button (right, sends `ViewportCommand::Close`). Load/save move out of the controls top into a bottom-pinned action bar: three square, icon-only buttons (load �"-�, save �"-�, options "'') with hover tooltips. Options is a placeholder (no action yet). Side panel nests a `TopBottomPanel::bottom` for the action bar over a scrollable `CentralPanel` for the controls. The effect list becomes one collapsible list per category (collapsed by default), each effect a checkbox (anticipating future multi-select; for now ticking one swaps to it and unticks the rest). Ticking a box randomizes that effect's parameters; unticking the active box returns to no-effect ""- this replaces the r3$3t button, which is removed. The action bar is now just the three square icon buttons; rndm moves to the right params panel (only shown while an effect is active). The canvas is centered in its panel (letterbox bars split evenly on both sides) instead of pinned top-left, with drag/click sensing bound to the image rect only. Everything belonging to the chosen effect (name, hints, sliders, multiplier) moves to a right panel that only appears once an effect is picked.

- [ ] [`src/main.rs`](src/main.rs) ""- new `top_bar_ui` (app name + right-aligned exit) shown via `TopBottomPanel::top`; new `actions_ui` (3 square icon buttons only ""- rndm moved to `params_ui`); removed app-name heading and top load/save horizontal from `controls_ui` (error label kept); effect picker is now one `CollapsingHeader` per category (channel & split / color & tone / distortion), collapsed by default, each effect a `checkbox` ""- ticking swaps to that effect and randomizes its params, unticking the active box clears to `None` (checkboxes chosen over radio/selectable to anticipate future multi-select); dropped the `n0n3` picker row (None is now the default state, not a pickable effect); removed the `r3$3t` button (uncheck replaces it); new `params_ui` (effect id + subtitle, drag/click hints, per-effect sliders, multiplier, rndm button) moved out of `controls_ui`/`actions_ui` into a right `SidePanel`, shown only while `effect.kind() != None`; tests: harness drives `actions_ui` too, `picker_selects_pixelate` expands the `distortion` list then asserts the kind (params now randomized), `reset_clears_to_none` replaced by `unchecking_clears_to_none`; `update` nests bottom action panel + scrollable controls inside the side panel; canvas now claims the panel then centers the image rect via `Rect::from_center_size` + `ui.interact` (sensing bound to the image, not the letterbox bars).
- [ ] [`src/effects.rs`](src/effects.rs) ""- removed now-unused `Effect::reset` (reset is handled in `actions_ui` by swapping to `None`).
- [ ] [`ROADMAP.md`](ROADMAP.md) ""- v0.4 note: once the effect-stack + history land, `r3$3t` should clear the whole chain and be undoable, not just the one active effect.

## 2026-06-10 ""- fix slider label overflow (branch `fix/ui-slider-overflow`)

egui's inline `Slider::text` puts the caption right of the track, so long labels (e.g. "Angle (rad)", "Displacement") overran the fixed-width panel and spilled into the canvas. Move captions to their own line above a width-filling track. Verified in-app with h3u$hft.

- [ ] [`src/effects.rs`](src/effects.rs) ""- new `labeled_slider` helper (caption above, `slider_width` filled to available); all ~29 `Effect::ui` sliders converted from `.text(..)` to `labeled_slider`.
- [ ] [`src/main.rs`](src/main.rs) ""- multiplier slider converted to the same label-above style.

## 2026-06-10 ""- pin control panel width (branch `fix/ui-panel-width`)

The left panel re-fit its width (shoving the canvas) when switching to an effect with longer slider labels. Pin it with `exact_width` so content no longer drives panel size.

- [ ] [`src/main.rs`](src/main.rs) ""- `SidePanel::left` `default_width(220.0)` "�- `exact_width(220.0)`.

## 2026-06-10 ""- no effect by default (n0n3 passthrough) (branch `feat/effects-none`)

Startup should show the raw image, no effect. Add a passthrough `n0n3` effect as the new `Effect::default()`; picker gets a standalone "no effect" row above the category groups (the way back to a clean image).

- [ ] [`shaders/identity.wgsl`](shaders/identity.wgsl) ""- new passthrough shader: sample the image unchanged (binding 0 declared for layout parity, unused).
- [ ] [`src/effects.rs`](src/effects.rs) ""- new `NoneUniforms` (16B pad); `EffectKind::None` leads `ALL` ("�-15) but is excluded from `CATEGORIES`; arms for label `n0n3`/subtitle/shader_source/default_effect/kind/uniform_bytes/scaled (no-op)/randomize (no-op)/ui (hint label); `Effect::default()` "�- `None`.
- [ ] [`src/main.rs`](src/main.rs) ""- `controls_ui` draws a `n0n3` selectable above the groups; new test `picker_selects_none`; `picker_selects_pixelate` precondition updated (startup is now None).

## 2026-06-10 ""- egui_kittest headless UI tests (branch `test/ui-kittest-pxl8`)

Wire up egui_kittest to drive the control panel headless (no window/compositor, no input-injection tool). Extracted the side panel into `Pixrupt::controls_ui` so it runs in a kittest `Harness`. Two interaction tests cover the dropdown"�-effect and r3$3t"�-reset wiring that the manual GUI check couldn't reach.

- [ ] [`Cargo.toml`](Cargo.toml) ""- add `[dev-dependencies] egui_kittest = "0.31"`; add `accesskit` to eframe features (egui_kittest enables egui/accesskit; without it, feature unification breaks egui-winit's `PlatformOutput` destructure ""- E0027).
- [ ] [`Cargo.lock`](Cargo.lock) ""- egui_kittest + transitive dev-deps locked.
- [ ] [`src/main.rs`](src/main.rs) ""- extract side-panel body into `controls_ui(&mut self, &mut egui::Ui)` (called from `update`); add `#[cfg(test)]` headless `Pixrupt` constructor + two kittest tests: `picker_selects_pixelate` (click `pxl8` "�- kind Pixelate, cells 64) and `reset_restores_pixelate_defaults` (click `r3$3t` "�- cells back to 64).

## 2026-06-10 ""- fix pixelate shader uniform padding (branch `fix/shaders-pixelate-pad`)

unsafe-checker audit: `pixelate.wgsl`'s `_pad: vec3<f32>` forces 16-byte alignment (pad at offset 16, struct 32B), diverging from the Rust `PixelateUniforms { cells, _pad: [f32;3] }` (pad at 4, 16B). Harmless today (pad unread, `cells` at offset 0) but breaks the exact-layout rule. Switch to three scalar pads (invert.wgsl convention) "�- byte-identical, 16B.

- [ ] [`shaders/pixelate.wgsl`](shaders/pixelate.wgsl) ""- `_pad: vec3<f32>` "�- `_p0/_p1/_p2: f32` so the WGSL block matches the Rust struct byte-for-byte.

## 2026-06-10 ""- restyle Reset button label (branch `fix/ui-reset-label`)

Match the glitch-id aesthetic (cf. "rndm"): rename the Reset button label to `r3$3t`. Label only; behaviour unchanged.

- [ ] [`src/main.rs`](src/main.rs) ""- button text `"Reset"` "�- `"r3$3t"`.

## 2026-06-10 ""- status docs: v0.2 + v0.3 shipped (main)

Mark v0.2 (effect abstraction) and v0.3 (distortion family) complete now that all six distortion effects are merged. Governance docs, edited on `main`.

- [ ] [`CLAUDE.md`](CLAUDE.md) ""- Status section: v0.2/v0.3 marked complete, full 14-effect list, Next "�- v0.4 keystone.
- [ ] [`ROADMAP.md`](ROADMAP.md) ""- v0.2 + v0.3 headings tagged **SHIPPED**; "current state" closing line updated to point at v0.4.

## 2026-06-10 ""- w4rp warp effect (branch `feat/effects-warp`)

v0.3 distortion: radial warp. Pinch (strength>0) or punch (strength<0) the image around a centre point with linear falloff to `radius`. Drag-interactive (moves the centre); randomizable. Completes the v0.3 distortion family.

- [ ] [`shaders/warp.wgsl`](shaders/warp.wgsl) ""- new shader: `fall = max(0, 1 - r/radius)`, `uv = center + d*(1 - strength*fall)`, sample.
- [ ] [`src/effects.rs`](src/effects.rs) ""- new `WarpUniforms { center[2], radius, strength }` (default centre 0.5/0.5, r 0.3, s 0.5) + `CanvasDrag` (moves centre, clamped); `EffectKind::Warp` wired through CATEGORIES (distortion), ALL ("�-14), label `w4rp`, subtitle, shader_source, default_effect, kind, uniform_bytes, scaled (radius/strength \*= m, centre left), randomize, ui (Center X/Y, Radius, Strength); added to `drag` dispatch and `draggable()`.

## 2026-06-10 ""- mrr mirror/reflect effect (branch `feat/effects-mirror`)

v0.3 distortion: mirror/reflect. Fold one side of the image across a line onto the other; line orientation (vertical/horizontal) + position. Drag-interactive (slides the line); randomizable.

- [ ] [`shaders/mirror.wgsl`](shaders/mirror.wgsl) ""- new shader: pick axis coord, reflect coords past `position` back across the line (`2*position - c`), sample; Repeat sampler wraps out-of-range.
- [ ] [`src/effects.rs`](src/effects.rs) ""- new `MirrorUniforms { axis, position, _pad[2] }` (default vertical/0.5) + `CanvasDrag` (slides `position` along the axis, clamped); `EffectKind::Mirror` wired through CATEGORIES (distortion), ALL ("�-13), label `mrr`, subtitle, shader_source, default_effect, kind, uniform_bytes, scaled (no-op), randomize, ui (Line axis + Position); added to `drag` dispatch and `draggable()`.

## 2026-06-10 ""- palm0$ palette quantize effect (branch `feat/effects-palette`)

v0.3 distortion: palette quantize / mosaic. Pixelate to an n-cell grid, then posterize each channel to `levels` steps. Two sliders (Cells, Levels); not draggable. (Grain pre-pass from ROADMAP deferred.)

- [ ] [`shaders/palette.wgsl`](shaders/palette.wgsl) ""- new shader: cell-centre pixelate, then `round(rgb*(l-1))/(l-1)` per-channel quantize; alpha preserved.
- [ ] [`src/effects.rs`](src/effects.rs) ""- new `PaletteUniforms { cells, levels, _pad[2] }` (default 64/6); `EffectKind::Palette` wired through CATEGORIES (distortion), ALL ("�-12), label `palm0$`, subtitle, shader_source, default_effect, kind, uniform_bytes, scaled (`cells *= m`, levels left), randomize (cells 1..256, levels 2..32), ui (Cells, Levels).

## 2026-06-10 ""- pxl8 pixelate effect (branch `feat/effects-pixelate`)

v0.3 distortion: pixelate. Quantize UV to an n-cell grid, sample each cell centre. One "Cells" slider; not draggable.

- [ ] [`shaders/pixelate.wgsl`](shaders/pixelate.wgsl) ""- new shader: `uv = (floor(uv*n)+0.5)/n` then sample (cell-centre to avoid half-cell bias).
- [ ] [`src/effects.rs`](src/effects.rs) ""- new `PixelateUniforms { cells, _pad[3] }` (default 64); `EffectKind::Pixelate` wired through CATEGORIES (distortion), ALL ("�-11), label `pxl8`, subtitle, shader_source, default_effect, kind, uniform_bytes, scaled (`cells *= m`), randomize (`4..512`), ui (Cells 4..=512).

## 2026-06-10 ""- README GitHub mirror note (branch `docs/meta-readme-github-mirror`)

Note that Codeberg is canonical and the GitHub repo is a read-only backup mirror (added after migrating the repo from SHA-256 to SHA-1 so GitHub could host it).

- [ ] [`README.md`](README.md) ""- add a **Source** blockquote after the intro: canonical repo = Codeberg, GitHub = backup mirror; develop/issues/PRs on Codeberg.

## 2026-06-09 ""- randomizer (branch `feat/effects-randomizer`)

Randomize all of the active effect's values, two ways: a "rndm" button (beside Reset) and a click on the canvas. Each slider param is drawn uniformly from its UI range; toggles flip at random. Self-contained xorshift64\* PRNG ""- no `rand` dependency.

- [ ] [`src/effects.rs`](src/effects.rs) ""- new `Rng` (xorshift64\*, `new`/`unit`/`range`/`flag`); new `Effect::randomize(&mut self, &mut Rng)` per-variant drawing each param from its slider range and flipping toggles.
- [ ] [`src/main.rs`](src/main.rs) ""- `Pixrupt.rng: Rng` seeded from the wall clock at startup; canvas `Sense::drag()` "�- `click_and_drag()`, `response.clicked()` randomizes; "rndm" button next to Reset (now in a `horizontal` row); "Click the image to randomize." hint.

## 2026-06-09 ""- block displace effect (branch `feat/effects-block-displace`)

Second v0.3 distortion effect: `blkdsp` (block displace). Quantizes UV to a block grid, hashes each block (Dave Hoskins hash22) to a pseudo-random direction, offsets that block's samples by hash × displacement. Repeat sampler wraps offsets. Sliders: block count, displacement, seed.

- [ ] [`shaders/block.wgsl`](shaders/block.wgsl) ""- new: `cell = floor(uv*blocks)`, `hash22(cell+seed)*2-1` direction, `uv += h*displacement`.
- [ ] [`src/effects.rs`](src/effects.rs) ""- `BlockDisplaceUniforms { blocks, displacement, seed, _pad }` (16 B) + default; `EffectKind::BlockDisplace` ("blkdsp" / "block displace") wired through `ALL` (now 10), `CATEGORIES` distortion group, `label`/`subtitle`/`shader_source`/`default_effect`; `Effect::BlockDisplace` through `kind`/`uniform_bytes`/`scaled` (multiplies blocks+displacement+seed)/`ui` (3 sliders).

## 2026-06-09 ""- multiplier dropdown "�- slider (branch `feat/ui-multiplier-slider`)

Replaced the x1..x5 multiplier `ComboBox` with a 1..100 integer slider that also takes manual entry. `SliderClamping::Always` is the safeguard: both drag and typed values are clamped into [1,100], so an overflowing/huge number can't blow up the multiplier.

- [ ] [`src/main.rs`](src/main.rs) ""- multiplier `ComboBox` "�- `egui::Slider` `1.0..=100.0`, `step_by(1.0)`, `max_decimals(0)`, `clamping(SliderClamping::Always)`. Field doc updated (1..100). `scaled`/apply sites unchanged.

## 2026-06-09 ""- value multiplier dropdown (branch `feat/ui-value-multiplier`)

Added a global value multiplier (x1..x5) in the side panel. Scales the active effect's slider-backed magnitude params on their way to the GPU; sliders keep their base values, so an effect can be pushed past its normal slider range. Toggle fields (axis / cycle / mode) are left untouched. Applies to both live preview and save.

- [ ] [`src/effects.rs`](src/effects.rs) ""- new `Effect::scaled(self, m) -> Effect`: per-variant multiply of magnitude fields (offsets, strength, amount, angle, sat, brightness, contrast, amplitude/freq/phase), skipping flag fields and padding.
- [ ] [`src/main.rs`](src/main.rs) ""- `Pixrupt.multiplier: f32` (default 1.0); `Multiplier` `ComboBox` (x1..x5) below the per-effect controls; preview callback and `save_image` now pass `self.effect.scaled(self.multiplier)` instead of the raw effect.

## 2026-06-09 ""- v0.3 start: wave distortion (branch `feat/effects-wave-distortion`)

First v0.3 distortion effect: `w4v3` (wave). Displaces UV along one axis by a sine of the perpendicular axis; axis-selectable (horizontal/vertical), amplitude/frequency/phase sliders. Repeat sampler wraps displaced coords (no clamp). New "distortion" category in the picker list.

- [ ] [`shaders/wave.wgsl`](shaders/wave.wgsl) ""- new: `uv.x += sin(uv.y*freq + phase)*amplitude` (axis 0) or the y/x transpose (axis 1).
- [ ] [`src/effects.rs`](src/effects.rs) ""- `WaveUniforms { amplitude, freq, phase, axis }` (16 B, one vec4) + default; `EffectKind::Wave` ("w4v3" / "wave distortion") wired through `ALL` (now 9), `CATEGORIES` (new "distortion" group), `label`/`subtitle`/`shader_source`/`default_effect`; `Effect::Wave` through `kind`/`uniform_bytes`/`ui` (axis toggle + 3 sliders).

## 2026-06-09 ""- channel shift: RGB/CMY pairing mode (branch `feat/effects-channel-pairing`)

Finishes the v0.2 channel-shift stretch: a channel-pairing mode toggle. RGB (existing) shifts the three primaries at their own offsets; CMY treats the three offsets as cyan/magenta/yellow shifts and rebuilds each primary from the two secondaries it belongs to (R from M+Y, G from C+Y, B from C+M, averaged). Slider labels follow the mode (R/G/B vs C/M/Y).

- [ ] [`src/effects.rs`](src/effects.rs) ""- `ChannelShiftUniforms` gains `mode: f32` (0 = RGB, 1 = CMY), now 36 bytes (still fits the shared 64-byte buffer; all-f32, no Pod padding). Default `mode: 0.0`. UI: a `Pairing` RGB/CMY `selectable_value` pair; offset slider labels switch R/G/B "�- C/M/Y with the mode.
- [ ] [`shaders/chnlshft.wgsl`](shaders/chnlshft.wgsl) ""- `Uniforms` gains `mode: f32`; `fs_main` takes the three shifted samples once, then branches on `mode`: RGB picks each primary from its own sample; CMY averages the two secondaries containing each primary.

## 2026-06-09 ""- UI: group effect list by category (branch `feat/ui-effect-groups`)

Grouped the effect picker list under category headings (highlighted: strong + accent color). Two groups: "channel & split" (chromatic, channel shift) and "color & tone" (invert, grayscale, hue, saturation, brightness, contrast).

- [ ] [`src/effects.rs`](src/effects.rs) ""- added `EffectKind::CATEGORIES`: `&[(&str, &[EffectKind])]` of group heading + kinds in display order (flattens to same order as `ALL`).
- [ ] [`src/main.rs`](src/main.rs) ""- effect picker iterates `CATEGORIES`: per group, a highlighted `RichText` heading (strong + `hyperlink_color`) then a `selectable_label` per kind. Replaces the flat `ALL` loop.

## 2026-06-09 ""- UI: effect list instead of dropdown (branch `feat/ui-effect-list`)

Replaced the `Effect` ComboBox with an always-visible clickable list: one `selectable_label` per `EffectKind`, highlighting the active kind. Clicking a different row swaps in that effect's defaults (same behaviour as before). All effects now visible at a glance, no menu to open.

- [ ] [`src/main.rs`](src/main.rs) ""- side panel: `ComboBox` effect picker "�- `ui.label("Effect")` + a `selectable_label` per `EffectKind::ALL`; click a non-active row to switch via `k.default_effect()`. Subtitle now reads from the (possibly just-changed) active kind.

## 2026-06-09 ""- v0.2: Effect trait + channel/color effects (branch `feat/effects-trait-color`)

Turned the hard-coded single-effect path into a dispatch enum with an effect-selection dropdown, then added the v0.2 channel/color cluster. One WGSL file + one uniform struct per effect; the renderer builds one pipeline per `EffectKind` (shared bind-group layout, sampler, uniform buffer) ""- adding an effect is mechanical, no renderer rewrite. UI shows the styled id; source enum stays ascii.

- [ ] [`src/effects.rs`](src/effects.rs) ""- rewritten: per-effect `#[repr(C)]` Pod uniform structs (`ChromaticUniforms`, `ChannelShiftUniforms`, `Invert/Grayscale/Hue/Saturation/Brightness/ContrastUniforms`); `EffectKind` enum (`ALL`, `label`, `subtitle`, `shader_source`, `default_effect`); `Effect` dispatch enum (`kind`, `uniform_bytes`, `reset`, `drag`, `draggable`, `ui`). `CanvasDrag` kept; chromatic + channel-shift impl it (wrap-cycle). Channel shift is deliberately distinct from chromatic: non-zero green offset (3-way fan default), and its drag fans all three channels (green perpendicular at half) ""- chromatic can only do a symmetric R/B split around a fixed green. Shared `cycle_checkbox` helper.
- [ ] [`src/renderer.rs`](src/renderer.rs) ""- `RenderResources` now holds `HashMap<EffectKind, EffectPipeline>` (on-screen + offscreen pair built per kind in `new`); one shared 64-byte uniform buffer (sized to the largest struct). `ChromaticCallback` "�- `EffectCallback { effect, upload }`; `prepare`/`paint`/`render_to_rgba` pick the pipeline by `effect.kind()` and write `effect.uniform_bytes()`. Added a `naga` test (`all_shaders_validate`) that parses + validates every effect's WGSL (uniform layout included) without a GPU.
- [ ] [`src/main.rs`](src/main.rs) ""- `params: ChromaticUniforms` "�- `effect: Effect`; `ComboBox` effect picker (styled id + plain subtitle); per-effect controls via `effect.ui(ui)`; drag routes through `effect.drag()` gated on `effect.draggable()`; `Reset` calls `effect.reset()`; save uses `self.effect`.
- [ ] [`shaders/chnlshft.wgsl`](shaders/chnlshft.wgsl) ""- new: per-channel UV offset sample with cycle clamp.
- [ ] [`shaders/invert.wgsl`](shaders/invert.wgsl) ""- new: `mix(c, 1-c, amount)`.
- [ ] [`shaders/grayscale.wgsl`](shaders/grayscale.wgsl) ""- new: luma desaturate, `amount` mix.
- [ ] [`shaders/hue.wgsl`](shaders/hue.wgsl) ""- new: luminance-preserving hue rotation (SVG feColorMatrix coefficients).
- [ ] [`shaders/saturation.wgsl`](shaders/saturation.wgsl) ""- new: scale chroma around luma.
- [ ] [`shaders/brightness.wgsl`](shaders/brightness.wgsl) ""- new: additive, clamped.
- [ ] [`shaders/contrast.wgsl`](shaders/contrast.wgsl) ""- new: expand/compress around mid-gray.
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- Status: v0.2 in progress, effects listed; Next points to v0.3.
- [ ] [`README.md`](README.md) ""- Features/Usage updated for the effect dropdown + the eight channel/color effects.

## 2026-06-09 ""- Apply chosen effect ids to roadmap (branch `docs/roadmap`)

User picked the styled ids in `NAMING.md`; applied them into the roadmap.

- [ ] [`ROADMAP.md`](ROADMAP.md) ""- each effect bullet now leads with its chosen styled id + plain name in parens (`chrmabrr8`, `chnl$hft`, `1nvrt`, tone ops `d3z2luma`/`h3u$hft`/`s4tr8`/`br1ghtns`/`cntrst`, `w4v3`, `blkdsp`, `pxl8`, `palm0$`, `mrr`, `w4rp`, `crt`, `hlft`, `dthr`, `thrsh`, `bl00mbrn`, `sl1c3rpt`, `pxlsrt`, `t4p3`, `m0sh`, `chnlsmr`, `1ntrf3rns`, `zmap`+`lnz`/`grd`/`d0tz`/`sld`, `lut`, `sbpx`, `outln`, `fl00d`, `prsm`, `txt`, `c0mp`, `frm`, `jpgx`, `pngx`, `bytbnd`, `4sc11`, `3moj`, `n1ghtv1$`, `l0fi`, `v4por`). Added a note that styled ids are display-only; source enum stays ascii.
- [ ] [`NAMING.md`](NAMING.md) ""- user-filled selections (boxes ticked).

## 2026-06-08 ""- Effect naming worksheet (branch `docs/roadmap`)

- [ ] [`NAMING.md`](NAMING.md) ""- checkbox worksheet of styled (lowercase, vowel-dropped, light-leet) id suggestions per effect, for the user to manually pick. Originals only (avoids other apps' tokens). To be applied to ROADMAP/code once chosen.

## 2026-06-08 ""- Roadmap (brand-clean, generic naming) (branch `docs/roadmap`)

Distilled the research notes into an own-voice roadmap; removed all third-party product/brand references and proprietary/trademarked effect names so there's no legal exposure. (The raw research artifact `compass_artifact_*.md` was deleted from the repo, not committed.)

- [ ] [`ROADMAP.md`](ROADMAP.md) ""- new: phased plan v0.2 "�- v1.0 + beyond, aligned to current state (v0.1 + drag/cyclic/multi-format export done). Generic effect names only (channel shift, block displace, pixel sort, halftone, dither, threshold, analog tape, directional smear, heightfield 3D, gradient map, edge detect, byte corruption, ASCII/emoji mosaic, ""�). Design principles, dependency graph, explicit out-of-scope (video/AI/AR/segmentation/cloud/paywall).
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- Status refreshed: v0.1 milestone complete + extras; points to `ROADMAP.md` for the phased plan; fixed stale `rfd`/portal note (now in-app `egui` browser).

## 2026-06-08 ""- Step 7: README (branch `docs/readme`)

- [ ] [`README.md`](README.md) ""- expanded from stub: description, Features, Build & run, Usage, kept Requirements, Roadmap, Contributing, License. No screenshot/sample assets until v1.0.

## 2026-06-08 ""- Cycle on/off toggle (default off) (branch `feat/ui-canvas-mouse-drag`)

Cycling is now opt-in: off by default (no wrapped edge seam), toggled by a checkbox. The Repeat sampler stays; a per-draw flag decides wrap vs clamp.

- [ ] [`src/effects.rs`](src/effects.rs) ""- `ChromaticUniforms._pad` "�- `cycle: f32` (1.0 wrap / 0.0 clamp); `Default` sets `cycle = 0.0`.
- [ ] [`shaders/chromatic.wgsl`](shaders/chromatic.wgsl) ""- `Uniforms._pad` "�- `cycle`; fragment clamps the R/B sample coords to [0,1] when `cycle < 0.5`, samples raw (wraps via Repeat) when on.
- [ ] [`src/main.rs`](src/main.rs) ""- "Cycle edges (wrap)" checkbox mirrored through `params.cycle` (f32 "�- bool).

## 2026-06-08 ""- Cyclic/infinite drag (wrap + repeat sampler) (branch `feat/ui-canvas-mouse-drag`)

Drag offset no longer hits a wall: the sampler wraps and the offset cycles (period 1.0), so dragging is effectively infinite and seamless.

- [ ] [`shaders/chromatic.wgsl`](shaders/chromatic.wgsl) ""- removed the `clamp(uv ± d, 0, 1)` on the R/B sample coords; samples raw `uv ± d` so the Repeat sampler wraps (cyclic) instead of edge-smearing.
- [ ] [`src/renderer.rs`](src/renderer.rs) ""- sampler address mode `ClampToEdge` "�- `Repeat` (u/v/w).
- [ ] [`src/effects.rs`](src/effects.rs) ""- `CanvasDrag::drag` now wraps each offset component into `(-0.5, 0.5]` via new `wrap_unit` (period 1.0) instead of clamping; const `CHROMATIC_OFFSET_LIMIT` (0.05) "�- `CHROMATIC_OFFSET_RANGE` (0.5, one full period).
- [ ] [`src/main.rs`](src/main.rs) ""- slider range uses `CHROMATIC_OFFSET_RANGE` ("�0.5, one period).
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- sampler note updated: repeat address mode + shader must not clamp coords.

## 2026-06-08 ""- Mouse drag on canvas to manipulate effects (branch `feat/ui-canvas-mouse-drag`)

Major feature: the image canvas is now a direct-manipulation surface. Built as a reusable extension point for all future effects, wired up for chromatic aberration first.

- [ ] [`src/effects.rs`](src/effects.rs) ""- new `CanvasDrag` trait (`drag(&mut self, du, dv)` with resolution-normalized deltas, 1.0 == full image) + `CHROMATIC_OFFSET_LIMIT` const. `impl CanvasDrag for ChromaticUniforms` pushes the RGB-split offset, clamped to "�limit.
- [ ] [`src/main.rs`](src/main.rs) ""- canvas allocated with `Sense::drag()`; a drag forwards the rect-normalized delta to `self.params.drag(...)`; Grab/Grabbing cursor on hover/drag. Sliders widened to symmetric `-limit..=limit` so they stay in sync with drag; added "Drag on the image""�" hint.
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- architecture note: direct manipulation is an effect concern via `CanvasDrag`; new effects add drag by `impl CanvasDrag`, canvas routing stays generic.

## 2026-06-08 ""- Save dialog defaults to source image's directory (branch `fix/io-save-default-dir`)

- [ ] [`src/picker.rs`](src/picker.rs) ""- `SaveDialog::open` gains a `start_dir: Option<PathBuf>` arg; when `Some`, the browser opens there, else keeps the last-used dir.
- [ ] [`src/main.rs`](src/main.rs) ""- track `source_dir` (parent of the loaded image, set in `load_image`); pass it to `save_dialog.open` so saving defaults to the original picture's folder. `None` (home/last-used) until a real image is loaded.

## 2026-06-08 ""- Remove review push gate (branch `feat/io-png-export`)

- [ ] [`.githooks/pre-push`](.githooks/pre-push) ""- deleted; unset `git config core.hooksPath` so no pre-push hook runs. REVIEW.md kept as a plain journal (checkboxes now informational, not enforced).
- [ ] [`CLAUDE.md`](CLAUDE.md) ""- dropped the pre-push-guard bullet from the Branching & workflow section.
- [ ] [`REVIEW.md`](REVIEW.md) ""- header no longer describes a guard; notes boxes are informational only.

## 2026-06-08 ""- Save: timestamped default name, multi-format, preserve source (branch `feat/io-png-export`)

- [ ] [`src/main.rs`](src/main.rs) ""- `source_ext` field (loaded image's extension, lowercased; `"png"` for placeholder) set in `load_image`. New pure-std `timestamp()` (`YYYYMMDD-HHMMSS` UTC, Hinnant civil-date ""- no chrono). Save button seeds default name `pixrupt_<timestamp>.<source_ext>` and passes it to the dialog. `save_png` "�- `save_image`: format chosen from the output path's extension; native resolution preserved; JPEG path drops alpha (RGBA"�-RGB), others encode RGBA.
- [ ] [`src/picker.rs`](src/picker.rs) ""- `SaveDialog` no longer forces `.png`: `open(suggested_name, fallback_ext)` seeds the field; on save the user's typed extension is kept, `fallback_ext` appended only when none is typed. Window/title renamed "Save image"; added a hint that the extension picks the format.

## 2026-06-08 ""- Step 6: save PNG (branch `feat/io-png-export`)

- [ ] [`src/renderer.rs`](src/renderer.rs) ""- added offscreen PNG export. New `SAVE_FORMAT` (`Rgba8UnormSrgb`, no swizzle on readback), factored pipeline creation into `build_pipeline`, added second `offscreen_pipeline` targeting `SAVE_FORMAT`. New `render_to_rgba(device, queue, w, h, params)`: renders the effect into a native-res offscreen texture, `copy_texture_to_buffer` with 256-byte-aligned `bytes_per_row` (`div_ceil`), maps the readback buffer (blocks on `poll(Wait)`), strips row padding "�- tightly-packed RGBA. Errs if no image loaded.
- [ ] [`src/picker.rs`](src/picker.rs) ""- added `SaveDialog` (dir browse + editable filename, `.png` extension enforced) returning the chosen output path; factored shared `default_dir()` and `subdirs()` helpers (FilePicker::new now uses `default_dir`).
- [ ] [`src/main.rs`](src/main.rs) ""- `save_dialog: SaveDialog` field; "Save PNG""�" button beside "Load image""�"; `save_png(path, frame)` pulls the wgpu render state from `eframe::Frame`, calls `render_to_rgba` under the renderer read-lock, encodes via `image::save_buffer` (Rgba8); errors shown in the red panel label. Build + clippy clean.

## 2026-06-08 ""- Document branching & workflow

- [ ] [`CLAUDE.md`](CLAUDE.md) ""- new "Branching & workflow" section: `main` is integration-only (must build + clippy-clean, no direct feature commits); all work on short-lived topic branches named `<type>/<area>-<slug>` (types feat/fix/refactor/perf/docs/chore/test; areas effects/renderer/shaders/ui/io/build/meta) with examples; merge via Forgejo MR or local `--no-ff`, delete after; sign-off commits; `REVIEW.md` top-region merge-conflict guidance (keep all sections); guard/box reminder. Governance-only files may bypass branching.

## 2026-06-08 ""- Switch DCO "�- CLA (solo project, retain relicensing control)

License unchanged (GPL-3.0-or-later). Replaced the inbound-contribution process: DCO (which forbids relicensing) "�- a CLA that grants the maintainer the right to relicense, so a solo author keeps full licensing control.

- [x] [`CLA.md`](CLA.md) ""- new: Individual CLA, adapted from Apache ICLA v2.0 (license-grant style ""- contributor retains copyright). Broad copyright + patent license to the Project Owner, explicit right to relicense/dual-license (GPL/other OSS/proprietary), third-party-material clause, AS-IS. Top-of-file unvetted-template disclaimer (lawyer review before commercial use). Acceptance is manual via a statement in the first merge-request description (no Forgejo CLA bot) ""- not a `Signed-off-by` trailer.
- [x] [`CONTRIBUTING.md`](CONTRIBUTING.md) ""- rewritten: solo project, external contributions not solicited / accepted only by invitation, bug reports via issues; CLA (not DCO) covers any accepted code, agreed by acknowledging it in the first merge-request description (Forgejo terminology, no sign-off).
- [x] [`DCO`](DCO) ""- deleted (replaced by CLA).
- [x] [`README.md`](README.md) ""- Contributing section reworded: solo project, points at CLA instead of DCO sign-off.
- [x] [`.githooks/pre-push`](.githooks/pre-push) ""- exempt-paths list `DCO` "�- `CLA.md`.

## 2026-06-08 ""- Clippy fixes

- [x] [`src/picker.rs`](src/picker.rs) ""- `clippy::unnecessary_sort_by`: `sort_by(|a,b| a.0.to_lowercase().cmp(&b.0.to_lowercase()))` "�- `sort_by_key(|a| a.0.to_lowercase())` for both `dirs` and `files`.
- [x] [`src/main.rs`](src/main.rs) ""- `clippy::doc_overindented_list_items`: dedented the wrapped continuation line of the module-doc "this file" bullet to 4 spaces. Clippy now clean.

## 2026-06-08 ""- Add rustfmt config

- [x] [`rustfmt.toml`](rustfmt.toml) ""- new: `max_width = 100`, `newline_style = "Unix"` (stable); `wrap_comments`, `comment_width = 80`, `format_code_in_doc_comments` (nightly-only ""- need `cargo +nightly fmt`, stable ignores with a warning).
- [x] [`src/main.rs`](src/main.rs) ""- reformatted by `cargo fmt` under new config (slider `ui.add(...)` calls joined to single lines, import order). No logic change.
- [x] [`src/renderer.rs`](src/renderer.rs) ""- reformatted by `cargo fmt` under new config. No logic change.

## 2026-06-08 ""- README: GPU/Vulkan requirements

- [x] [`README.md`](README.md) ""- added Requirements section: modern HW uses hardware Vulkan automatically; old HW without HW Vulkan (e.g. Bay Trail) needs Mesa lavapipe (`sudo xbps-install -S mesa-vulkan-lavapipe` on Void), software-rendered fallback; note that the GL backend is unusable (wgpu 24 EGL robust-access rejected by those drivers).

## 2026-06-08 ""- Extract file picker into its own module

- [x] [`src/picker.rs`](src/picker.rs) ""- new module: `FilePicker` struct (owns `open` flag + browsed `dir`), `new`/`open`/`show`. `show` renders the egui window and returns `Option<PathBuf>` (the chosen file this frame); moved `PICKER_EXTS`, dir scan/sort, and the deferred-action borrow pattern here from `main.rs`. No behavior change.
- [x] [`src/main.rs`](src/main.rs) ""- `mod picker; use picker::FilePicker;`. Replaced `picker_open`/`picker_dir` fields + inline `show_picker`/`PICKER_EXTS` with a single `picker: FilePicker`. Button calls `self.picker.open()`; `update` calls `self.picker.show(ctx)` and loads any returned path. Builds clean.

## 2026-06-07 ""- Document main.rs

- [x] [`src/main.rs`](src/main.rs) ""- added module-level doc comment (eframe ownership model, module split) and detailed inline comments across `Pixrupt`, `new` (type-map stash rationale), `show_picker` (immediate-mode deferred-action pattern, dir scan/sort), `load_image` (CPU-decode vs deferred GPU-upload split), and `update` (panels, aspect-fit math, paint callback). Comments only ""- no logic change; builds clean.

## 2026-06-07 ""- Replace rfd with in-app egui file picker

- [x] [`src/main.rs`](src/main.rs) ""- dropped `rfd::FileDialog` (xdg-portal FileChooser unimplemented on this wlroots/dwl session ""- only wlr portal backend installed, no FileChooser impl, so `pick_file()` returned `None` and nothing opened). Added a minimal in-app picker: `picker_open`/`picker_dir` state, `PICKER_EXTS`, `show_picker()` renders an `egui::Window` browsing dirs (`../`, sorted subdirs) + image files via `std::fs::read_dir`, hidden entries skipped; clicking a file calls `load_image` and closes. Zero new deps. Builds clean.
- [x] [`Cargo.toml`](Cargo.toml) ""- removed `rfd = "0.15"` dependency.

## 2026-06-06 ""- Step 5: load image via file dialog

- [x] [`src/main.rs`](src/main.rs) ""- "Load image""�" button opens `rfd::FileDialog` (png/jpg/jpeg/bmp/gif/webp), decodes via `image::open` "�- RGBA8, updates `image_size` + queues `pending_upload` for next-frame GPU reload; decode errors shown as a red panel label (`error` field). Builds clean.

## 2026-06-06 ""- Step 3+4: wgpu canvas + chromatic shader

- [x] [`shaders/chromatic.wgsl`](shaders/chromatic.wgsl) ""- fullscreen-triangle vertex shader (3 verts from `vertex_index`, Y-flipped UVs) + chromatic-aberration fragment (R/+offset, G/center, B/-offset, scaled by strength, clamped).
- [x] [`src/renderer.rs`](src/renderer.rs) ""- new module: `RenderResources` (pipeline, bind group layout [uniform/texture/sampler], clamp+linear sampler, uniform buffer); `TextureUpload`; `ChromaticCallback` impl `CallbackTrait` (`prepare` writes uniforms + uploads pending image, `paint` binds + draws 3 verts); `default_image` gradient+checker placeholder.
- [x] [`src/main.rs`](src/main.rs) ""- `mod renderer`; `Pixrupt::new(cc)` builds resources into `callback_resources`; central panel aspect-fits a rect and adds the `egui_wgpu::Callback`; sliders drive `params` live. Builds clean.

## 2026-06-06 ""- Step 2: effect params + side-panel sliders

- [x] [`src/effects.rs`](src/effects.rs) ""- new module: `ChromaticUniforms` (`#[repr(C)]`, `Pod`/`Zeroable`, 16-byte padded) + `Default` (offset `[0.005, 0.0]`, strength `1.0`).
- [x] [`src/main.rs`](src/main.rs) ""- `mod effects`; app holds `params: ChromaticUniforms`; left `SidePanel` with X/Y offset + strength sliders and a Reset button; central panel prints live values (no GPU yet). Compiles clean.

## 2026-06-04 ""- Step 1: scaffold + empty eframe window

- [x] [`Cargo.toml`](Cargo.toml) ""- package metadata + `license = "GPL-3.0-or-later"`; pinned dep set (eframe/egui/egui-wgpu 0.31, wgpu 24, image 0.25, rfd 0.15, bytemuck 1, pollster 0.4, anyhow 1). wgpu features `angle`("�-gles) + `vulkan-portability`("�-vulkan) added: default build compiled only dx12/metal/webgpu "�- no Linux backend "�- `NoSuitableAdapterFound`. Note: GL still unusable on this Bay Trail laptop (wgpu 24 hardcodes EGL robust-access "�- `EGL_BAD_MATCH`); dev runs on lavapipe software Vulkan.
- [x] [`src/main.rs`](src/main.rs) ""- eframe entry, forces `Renderer::Wgpu`, draws empty `CentralPanel`. SPDX header.
- [x] [`CLAUDE.md`](CLAUDE.md) ""- Status updated: pre-code "�- in-progress, step 1 done / step 2 next; dev-machine lavapipe note.
- [x] [`Cargo.lock`](Cargo.lock) ""- generated lockfile (pinned dep graph).

## 2026-06-04 ""- Checkbox-gated guard + append-only journal rule

- [x] [`.githooks/pre-push`](.githooks/pre-push) ""- guard now requires a _checked_ box (`- [x]`) for each changed file; recorded-but-unchecked and missing both block the push.
- [x] [`CLAUDE.md`](CLAUDE.md) ""- entries now link the file (`[\`path\`](path)`); added rule that `REVIEW.md` is an append-only journal (never edit/delete prior-day or committed/pushed entries; only append + check boxes).

## 2026-06-04 ""- Review-log push guard (pre-push hook)

- [x] [`.githooks/pre-push`](.githooks/pre-push) ""- blocks `git push` unless every changed file has a checked box here. Locates the log via `git config pixrupt.reviewfile`, else `REVIEW.md`, else a `REVIEW*` search; matches by path substring so the log can be moved/restructured. Exempts the log itself, `.githooks/*`, `.gitignore`, `LICENSE*`, `DCO`, `*.lock`. Bypass: `git push --no-verify`.

## 2026-06-04 ""- GPL-3.0-or-later licensing + DCO contribution process

- [x] [`DCO`](DCO) ""- verbatim Developer Certificate of Origin v1.1 (canonical Linux Foundation text).
- [x] [`CONTRIBUTING.md`](CONTRIBUTING.md) ""- Codeberg/Forgejo contribution flow (merge requests), DCO sign-off requirement + how-to (`git commit -s`, `--amend -s`, `rebase --signoff`), short non-committal future-CLA note.
- [x] [`README.md`](README.md) ""- added License section (GPL-3.0-or-later, link to LICENSE) and Contributing pointer.
- [x] [`LICENSE`](LICENSE) ""- unchanged; already full verbatim GPLv3.
- [x] Skipped (do not exist yet): `Cargo.toml` (license field), `src/*.rs` (SPDX headers).

## 2026-06-04 ""- Project bootstrap (CLAUDE.md, plan, review log)

- [x] [`PLAN.md`](PLAN.md) ""- stored the full pixrupt starter build plan (egui + wgpu chromatic-aberration milestone spec).
- [x] [`CLAUDE.md`](CLAUDE.md) ""- guidance for future Claude sessions: build/run commands, target architecture, dependency constraints, and the project rule to track all changed files here.
- [x] [`REVIEW.md`](REVIEW.md) ""- this review log.
