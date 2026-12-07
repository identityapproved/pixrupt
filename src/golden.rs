// SPDX-License-Identifier: GPL-3.0-or-later

//! Golden-image regression harness (v0.3.x safety net, see ROADMAP.md).
//!
//! Renders every effect at default params over a committed fixture image,
//! reads the pixels back off the GPU, and compares them against baseline PNGs
//! in `tests/golden/`. A refactor (like the v0.4 stack) that changes any
//! effect's output turns the harness red instead of relying on eyeballs.
//!
//! `UPDATE_GOLDEN=1 cargo test golden` regenerates the active adapter's
//! baselines (and the fixture, if missing). A regen must be a deliberate,
//! reviewed act — diff the PNGs before committing.
//!
//! Lives in `src/` as a test-only module (not `tests/golden.rs`) because the
//! crate is a binary without a lib target; a unit-test module reaches the
//! renderer directly. GPU output is compared with a small per-channel
//! tolerance, not byte-exact. Stable differences beyond that tolerance use
//! sparse adapter profiles under `tests/golden/<driver>-<vendor>-<device>/`.

use std::path::{Path, PathBuf};

use eframe::wgpu;

use crate::effects::{self, Effect, EffectKind};
use crate::renderer::{EffectInstance, MaskUpload, RenderResources, TextureUpload, SAVE_FORMAT};

/// Max tolerated per-channel difference before a pixel counts as bad.
const CHANNEL_TOLERANCE: u8 = 2;
/// Fraction of bad pixels tolerated per image. Step edges (threshold, dither
/// cells, halftone dot rims) can flip a full pixel on a sub-ulp float
/// difference between drivers; a real regression moves far more than this.
const BAD_PIXEL_FRACTION: f64 = 0.002;

const FIXTURE_SIZE: u32 = 256;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture_path() -> PathBuf {
    repo_root().join("tests/fixtures/input.png")
}

fn golden_dir() -> PathBuf {
    repo_root().join("tests/golden")
}

/// Deterministic fixture: hue-ish two-axis gradient, a dark disc, a light
/// ring, checker tiles, and a hash-noise band — enough luma range, color
/// variety, and hard edges to exercise every effect family. Only used to
/// (re)create `tests/fixtures/input.png`; the committed PNG is the contract.
fn fixture_rgba(w: u32, h: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity((w * h * 4) as usize);
    let (cx, cy) = (w as i64 / 2, h as i64 / 2);
    for y in 0..h {
        for x in 0..w {
            let mut r = (x * 255 / w.max(1)) as u8;
            let mut g = (y * 255 / h.max(1)) as u8;
            let mut b = (((x + y) * 255) / (w + h).max(1)) as u8;

            // Dark disc and light ring around the centre.
            let (dx, dy) = (x as i64 - cx, y as i64 - cy);
            let d2 = dx * dx + dy * dy;
            let disc = (w as i64 / 5) * (w as i64 / 5);
            let ring = (w as i64 / 3) * (w as i64 / 3);
            if d2 < disc {
                r /= 4;
                g /= 4;
                b /= 4;
            } else if d2 < ring && d2 > ring - ring / 4 {
                r = r.saturating_add(120);
                g = g.saturating_add(120);
                b = b.saturating_add(120);
            }

            // Checker tiles in the top-left quarter.
            if x < w / 2 && y < h / 2 && ((x / 16 + y / 16) % 2 == 0) {
                b = 255 - b;
            }

            // Hash-noise band along the bottom eighth.
            if y > h - h / 8 {
                let mut n = (x as u64)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add((y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
                n ^= n >> 31;
                r = (n & 0xFF) as u8;
                g = ((n >> 8) & 0xFF) as u8;
                b = ((n >> 16) & 0xFF) as u8;
            }

            buf.extend_from_slice(&[r, g, b, 255]);
        }
    }
    buf
}

/// Headless device: any available adapter (lavapipe on the original dev laptop).
/// `pub(crate)` so other test modules can borrow the same setup.
pub(crate) fn gpu() -> (wgpu::Device, wgpu::Queue, wgpu::AdapterInfo) {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::from_env_or_default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .expect("no wgpu adapter available (needs a Vulkan driver, e.g. lavapipe)");
    let info = adapter.get_info();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
            .expect("wgpu device request failed");
    (device, queue, info)
}

/// CPU adapters use the legacy reference set. Hardware adapters get sparse
/// overrides keyed by driver and PCI id, because shader float/derivative
/// results are stable per adapter but not necessarily portable across them.
fn baseline_profile(info: &wgpu::AdapterInfo) -> Option<String> {
    if info.device_type == wgpu::DeviceType::Cpu {
        return None;
    }
    let driver: String = info
        .driver
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let driver = driver.trim_matches('-');
    let driver = if driver.is_empty() { "gpu" } else { driver };
    Some(format!("{driver}-{:04x}-{:04x}", info.vendor, info.device))
}

fn reference_path(name: &str) -> PathBuf {
    golden_dir().join(format!("{name}.png"))
}

fn profile_path(profile: &str, name: &str) -> PathBuf {
    golden_dir().join(profile).join(format!("{name}.png"))
}

fn comparison_path(profile: Option<&str>, name: &str) -> PathBuf {
    if let Some(profile) = profile {
        let path = profile_path(profile, name);
        if path.exists() {
            return path;
        }
    }
    reference_path(name)
}

fn save_png(path: &Path, rgba: &[u8], w: u32, h: u32) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create dir");
    }
    image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .expect("buffer size mismatch")
        .save(path)
        .unwrap_or_else(|e| panic!("saving {} failed: {e}", path.display()));
}

/// Compare a rendered image against its golden. `None` = pass, `Some` = a
/// human-readable failure line.
fn compare(name: &str, rendered: &[u8], golden_path: &Path, w: u32, h: u32) -> Option<String> {
    let golden = match image::open(golden_path) {
        Ok(img) => img.to_rgba8(),
        Err(e) => return Some(format!("{name}: golden missing/unreadable ({e})")),
    };
    if golden.dimensions() != (w, h) {
        return Some(format!(
            "{name}: golden is {:?}, rendered is {:?}",
            golden.dimensions(),
            (w, h)
        ));
    }
    let gbytes = golden.as_raw();
    let mut bad = 0u64;
    let mut max_diff = 0u8;
    for (px, gpx) in rendered.chunks_exact(4).zip(gbytes.chunks_exact(4)) {
        let mut pixel_bad = false;
        for (a, b) in px.iter().zip(gpx) {
            let diff = a.abs_diff(*b);
            max_diff = max_diff.max(diff);
            pixel_bad |= diff > CHANNEL_TOLERANCE;
        }
        bad += pixel_bad as u64;
    }
    let frac = bad as f64 / (w as u64 * h as u64) as f64;
    if frac > BAD_PIXEL_FRACTION {
        Some(format!(
            "{name}: {bad} pixels ({:.3}%) differ by more than {CHANNEL_TOLERANCE} \
             (max channel diff {max_diff}) — if intentional, regen with \
             UPDATE_GOLDEN=1 cargo test golden",
            frac * 100.0
        ))
    } else {
        None
    }
}

/// Render every effect at default params over the fixture and diff against
/// the committed goldens (or rewrite them under `UPDATE_GOLDEN=1`).
#[test]
fn golden_images() {
    let update = std::env::var_os("UPDATE_GOLDEN").is_some_and(|v| v != "0");

    let fix = fixture_path();
    if !fix.exists() {
        assert!(
            update,
            "fixture {} missing — generate it with UPDATE_GOLDEN=1 cargo test golden",
            fix.display()
        );
        let rgba = fixture_rgba(FIXTURE_SIZE, FIXTURE_SIZE);
        save_png(&fix, &rgba, FIXTURE_SIZE, FIXTURE_SIZE);
    }
    let img = image::open(&fix)
        .unwrap_or_else(|e| panic!("loading fixture {} failed: {e}", fix.display()))
        .to_rgba8();
    let (w, h) = img.dimensions();

    let (device, queue, adapter_info) = gpu();
    let profile = baseline_profile(&adapter_info);
    let mut res = RenderResources::new(&device, SAVE_FORMAT);
    res.upload_texture(
        &device,
        &queue,
        &TextureUpload {
            rgba: img.into_raw(),
            width: w,
            height: h,
        },
    );

    // A synthetic mask for the compose-path case: left half clear (0), right
    // half solid (255), so the masked effect must appear on exactly one side.
    let mask_side = 64u32;
    let mask: Vec<u8> = (0..mask_side * mask_side)
        .map(|i| {
            if i % mask_side < mask_side / 2 {
                0
            } else {
                255
            }
        })
        .collect();
    res.upload_mask(
        &device,
        &queue,
        &MaskUpload {
            id: 1,
            r8: mask,
            width: mask_side,
            height: mask_side,
        },
    );

    // Every effect alone at default params, one multi-effect stack case
    // covering the ping-pong chain (chromatic feeding invert), and one
    // masked case covering the compose path (invert through the half mask).
    let mut cases: Vec<(String, Vec<EffectInstance>)> = EffectKind::ALL
        .iter()
        .map(|kind| {
            (
                kind.slug(),
                vec![EffectInstance::unmasked(kind.default_effect())],
            )
        })
        .collect();
    cases.push((
        "stack_chromatic_invert".into(),
        vec![
            EffectInstance::unmasked(EffectKind::Chromatic.default_effect()),
            EffectInstance::unmasked(EffectKind::Invert.default_effect()),
        ],
    ));
    cases.push((
        "masked_invert".into(),
        vec![EffectInstance {
            effect: EffectKind::Invert.default_effect(),
            mask: Some(1),
        }],
    ));
    // Micro sort at parameters that actually sort: the default `max_run`
    // rejects the fixture's long smooth gradients, so this case widens the
    // run cap and drops the threshold to make the speckle visible.
    cases.push((
        "microsort_strong".into(),
        vec![EffectInstance::unmasked(Effect::MicroSort(
            effects::MicroSortUniforms {
                threshold: 0.35,
                min_run: 2.0,
                max_run: 400.0,
                ..Default::default()
            },
        ))],
    ));
    // The same parameters through `micro_sort`, which must leave long runs
    // untouched because a full-width run exceeds its cap. Pins the contract
    // that separates the two sort effects.
    cases.push((
        "microsort_whole_line".into(),
        vec![EffectInstance::unmasked(Effect::MicroSort(
            effects::MicroSortUniforms {
                threshold: 0.0,
                min_run: 24.0,
                ..Default::default()
            },
        ))],
    ));
    // The decisive case for the split: a threshold of 0 puts every pixel in a
    // run, so each line is one full-width span. `pixel_sort` sorts it end to end
    // (long smears); `micro_sort` above skips it as over-long.
    cases.push((
        "pixelsort_whole_line".into(),
        vec![EffectInstance::unmasked(Effect::PixelSort(
            effects::PixelSortUniforms {
                threshold: 0.0,
                min_run: 24.0,
                ..Default::default()
            },
        ))],
    ));
    // Vertical axis with the hue key, reversed: covers the column path, the
    // branchiest key, and the mirrored bucket index in one case.
    cases.push((
        "pixelsort_vertical_hue".into(),
        vec![EffectInstance::unmasked(Effect::PixelSort(
            effects::PixelSortUniforms {
                axis: 1.0,
                key: 2.0,
                threshold: 0.2,
                min_run: 8.0,
                reverse: 1.0,
                ..Default::default()
            },
        ))],
    ));
    // Tape at the tear cap with even spacing: covers the `even` branch and
    // the loop's upper bound in one case.
    cases.push((
        "tape_even_tears".into(),
        vec![EffectInstance::unmasked(Effect::Tape(
            effects::TapeUniforms {
                tears: 8.0,
                even: 1.0,
                tear_size: 0.6,
                ..Default::default()
            },
        ))],
    ));
    // Iterative machinery: one pass must differ from the default six (the
    // trail compounds), and a masked iterative entry exercises the alternation
    // that has to land in `tmp` for the compose instead of in ping/pong.
    cases.push((
        "smear_single_pass".into(),
        vec![EffectInstance::unmasked(Effect::Smear(
            effects::SmearUniforms {
                passes: 1.0,
                ..Default::default()
            },
        ))],
    ));
    cases.push((
        "smear_masked".into(),
        vec![EffectInstance {
            effect: Effect::Smear(Default::default()),
            mask: Some(1),
        }],
    ));
    // Compute + mask: a compute entry must still compose through its mask
    // (dispatch -> copy into tmp -> mix), so the sort lands on one half only.
    cases.push((
        "microsort_masked".into(),
        vec![EffectInstance {
            effect: Effect::MicroSort(effects::MicroSortUniforms {
                threshold: 0.35,
                min_run: 2.0,
                max_run: 400.0,
                ..Default::default()
            }),
            mask: Some(1),
        }],
    ));
    // Map path: the same half mask consumed as a warp height field — the
    // displacement lives along the mask's seam.
    cases.push((
        "warpmap_painted".into(),
        vec![EffectInstance {
            effect: EffectKind::WarpMap.default_effect(),
            mask: Some(1),
        }],
    ));

    let mut failures = Vec::new();
    for (name, effects) in &cases {
        let rendered = res
            .render_to_rgba(&device, &queue, w, h, effects)
            .unwrap_or_else(|e| panic!("{name}: render failed: {e}"));
        if update {
            let reference = reference_path(name);
            if let Some(profile) = profile.as_deref() {
                let alternative = profile_path(profile, name);
                if reference.exists() && compare(name, &rendered, &reference, w, h).is_none() {
                    if alternative.exists() {
                        std::fs::remove_file(&alternative).unwrap_or_else(|e| {
                            panic!("removing stale {} failed: {e}", alternative.display())
                        });
                    }
                } else {
                    save_png(&alternative, &rendered, w, h);
                }
            } else {
                save_png(&reference, &rendered, w, h);
            }
        } else if let Some(fail) = compare(
            name,
            &rendered,
            &comparison_path(profile.as_deref(), name),
            w,
            h,
        ) {
            failures.push(fail);
        }
    }

    assert!(
        failures.is_empty(),
        "golden mismatches on {adapter_info:?} (profile {}):\n{}",
        profile.as_deref().unwrap_or("reference"),
        failures.join("\n")
    );
}
