# Review Log

Tracks every file changed, per task, for human review. Newest task on top.

Check a box once you have reviewed that file: `[ ]` unreviewed, `[x]` reviewed.
The pre-push guard ([`.githooks/pre-push`](.githooks/pre-push)) blocks pushing any
changed file whose box is still `[ ]` or missing. Each item links to the file, so
`gf` (or your markdown link-follow) jumps straight to it.

## 2026-06-04 — Step 1: scaffold + empty eframe window

- [ ] [`Cargo.toml`](Cargo.toml) — package metadata + `license = "GPL-3.0-or-later"`; pinned dep set (eframe/egui/egui-wgpu 0.31, wgpu 24, image 0.25, rfd 0.15, bytemuck 1, pollster 0.4, anyhow 1). wgpu features `angle`(→gles) + `vulkan-portability`(→vulkan) added: default build compiled only dx12/metal/webgpu → no Linux backend → `NoSuitableAdapterFound`. Note: GL still unusable on this Bay Trail laptop (wgpu 24 hardcodes EGL robust-access → `EGL_BAD_MATCH`); dev runs on lavapipe software Vulkan.
- [ ] [`src/main.rs`](src/main.rs) — eframe entry, forces `Renderer::Wgpu`, draws empty `CentralPanel`. SPDX header.
- [ ] [`CLAUDE.md`](CLAUDE.md) — Status updated: pre-code → in-progress, step 1 done / step 2 next; dev-machine lavapipe note.
- [ ] [`Cargo.lock`](Cargo.lock) — generated lockfile (pinned dep graph).

## 2026-06-04 — Checkbox-gated guard + append-only journal rule

- [x] [`.githooks/pre-push`](.githooks/pre-push) — guard now requires a _checked_ box (`- [x]`) for each changed file; recorded-but-unchecked and missing both block the push.
- [x] [`CLAUDE.md`](CLAUDE.md) — entries now link the file (`[\`path\`](path)`); added rule that `REVIEW.md` is an append-only journal (never edit/delete prior-day or committed/pushed entries; only append + check boxes).

## 2026-06-04 — Review-log push guard (pre-push hook)

- [x] [`.githooks/pre-push`](.githooks/pre-push) — blocks `git push` unless every changed file has a checked box here. Locates the log via `git config pixrupt.reviewfile`, else `REVIEW.md`, else a `REVIEW*` search; matches by path substring so the log can be moved/restructured. Exempts the log itself, `.githooks/*`, `.gitignore`, `LICENSE*`, `DCO`, `*.lock`. Bypass: `git push --no-verify`.

## 2026-06-04 — GPL-3.0-or-later licensing + DCO contribution process

- [x] [`DCO`](DCO) — verbatim Developer Certificate of Origin v1.1 (canonical Linux Foundation text).
- [x] [`CONTRIBUTING.md`](CONTRIBUTING.md) — Codeberg/Forgejo contribution flow (merge requests), DCO sign-off requirement + how-to (`git commit -s`, `--amend -s`, `rebase --signoff`), short non-committal future-CLA note.
- [x] [`README.md`](README.md) — added License section (GPL-3.0-or-later, link to LICENSE) and Contributing pointer.
- [x] [`LICENSE`](LICENSE) — unchanged; already full verbatim GPLv3.
- [x] Skipped (do not exist yet): `Cargo.toml` (license field), `src/*.rs` (SPDX headers).

## 2026-06-04 — Project bootstrap (CLAUDE.md, plan, review log)

- [x] [`PLAN.md`](PLAN.md) — stored the full pixrupt starter build plan (egui + wgpu chromatic-aberration milestone spec).
- [x] [`CLAUDE.md`](CLAUDE.md) — guidance for future Claude sessions: build/run commands, target architecture, dependency constraints, and the project rule to track all changed files here.
- [x] [`REVIEW.md`](REVIEW.md) — this review log.
