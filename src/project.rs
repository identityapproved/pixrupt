// SPDX-License-Identifier: GPL-3.0-or-later

//! `.pixrupt` project files: a versioned JSON snapshot of the effect stack.
//!
//! Because every effect declares its parameters as [`ParamSpec`]s, the file
//! stores params as a `key -> f32` map per entry — the same specs that
//! generate the UI are the serialization schema. Seeded + declarative means a
//! project file fully reproduces an image from its source.
//!
//! Forward compatibility: unknown param keys are ignored on load (missing
//! ones keep their defaults); an unknown effect kind is an error naming the
//! kind, since silently dropping an entry would change the image.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::effects::{EffectKind, StackEntry};

/// Current `.pixrupt` schema version, bumped on breaking layout changes.
pub const SCHEMA_VERSION: u32 = 1;

/// Top-level file layout (`pixrupt` doubles as magic + schema version).
#[derive(Serialize, Deserialize)]
pub struct ProjectFile {
    pub pixrupt: u32,
    pub image: ImageRef,
    pub multiplier: f32,
    pub stack: Vec<EntryDto>,
}

/// Reference to the source image the stack was authored against.
#[derive(Serialize, Deserialize)]
pub struct ImageRef {
    /// Absolute path at save time; empty for the built-in placeholder. On
    /// load, a missing path falls back to the file's own directory + name.
    pub path: String,
    /// FNV-1a 64 of the image file bytes (hex), or empty when unknown. A
    /// mismatch on load warns but does not block — the stack still applies.
    pub hash: String,
}

/// One stack entry: the effect kind's stable slug, the enable flag, and its
/// params keyed by [`ParamSpec::key`].
#[derive(Serialize, Deserialize)]
pub struct EntryDto {
    pub kind: String,
    pub enabled: bool,
    pub params: BTreeMap<String, f32>,
}

/// FNV-1a 64-bit over a byte slice. Not cryptographic — just a cheap "is this
/// still the same image file" check without a hashing dependency.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

/// Hash a file on disk for [`ImageRef::hash`]; empty string if unreadable.
pub fn hash_file(path: &Path) -> String {
    std::fs::read(path)
        .map(|b| format!("{:016x}", fnv1a64(&b)))
        .unwrap_or_default()
}

/// Snapshot the live stack into a serializable file structure.
pub fn to_file(
    image_path: &str,
    image_hash: String,
    multiplier: f32,
    stack: &[StackEntry],
) -> ProjectFile {
    let entries = stack
        .iter()
        .map(|entry| {
            let kind = entry.effect.kind();
            let fields = entry.effect.fields();
            let params = kind
                .specs()
                .iter()
                .map(|spec| (spec.key.to_string(), fields[spec.index]))
                .collect();
            EntryDto {
                kind: kind.slug(),
                enabled: entry.enabled,
                params,
            }
        })
        .collect();
    ProjectFile {
        pixrupt: SCHEMA_VERSION,
        image: ImageRef {
            path: image_path.to_string(),
            hash: image_hash,
        },
        multiplier,
        stack: entries,
    }
}

/// Rebuild a live stack from a parsed file. Unknown kinds error; unknown
/// param keys are skipped; missing params keep their defaults.
pub fn to_stack(file: &ProjectFile) -> Result<Vec<StackEntry>, String> {
    if file.pixrupt > SCHEMA_VERSION {
        return Err(format!(
            "project schema v{} is newer than this pixrupt (v{SCHEMA_VERSION})",
            file.pixrupt
        ));
    }
    file.stack
        .iter()
        .map(|dto| {
            let kind = EffectKind::from_slug(&dto.kind)
                .ok_or_else(|| format!("unknown effect kind `{}`", dto.kind))?;
            let mut effect = kind.default_effect();
            let fields = effect.fields_mut();
            for spec in kind.specs() {
                if let Some(v) = dto.params.get(spec.key) {
                    fields[spec.index] = *v;
                }
            }
            Ok(StackEntry {
                effect,
                enabled: dto.enabled,
                // Masks are not serialized (v1 schema); the app assigns fresh
                // ids after load.
                id: 0,
            })
        })
        .collect()
}

/// Write a project file as pretty JSON (diff- and VCS-friendly).
pub fn save(path: &Path, file: &ProjectFile) -> Result<(), String> {
    let json = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// Read and parse a project file.
pub fn load(path: &Path) -> Result<ProjectFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{Effect, Rng};

    /// Save -> parse -> rebuild reproduces every entry bit-for-bit (kinds,
    /// enable flags, and uniform bytes), across randomized params for every
    /// effect kind.
    #[test]
    fn project_round_trips_every_kind() {
        let mut rng = Rng::new(0xB1D5);
        let mut stack: Vec<StackEntry> = EffectKind::ALL
            .into_iter()
            .filter(|k| *k != EffectKind::None)
            .map(|k| {
                let mut e = k.default_effect();
                e.randomize(&mut rng);
                let mut entry = StackEntry::new(e);
                entry.enabled = rng.flag() >= 0.5;
                entry
            })
            .collect();
        stack[2].enabled = false; // ensure at least one disabled entry

        let file = to_file("/tmp/img.png", "deadbeef".into(), 3.0, &stack);
        let json = serde_json::to_string(&file).unwrap();
        let parsed: ProjectFile = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.pixrupt, SCHEMA_VERSION);
        assert_eq!(parsed.multiplier, 3.0);
        assert_eq!(parsed.image.path, "/tmp/img.png");

        let rebuilt = to_stack(&parsed).unwrap();
        assert_eq!(rebuilt.len(), stack.len());
        for (a, b) in stack.iter().zip(&rebuilt) {
            assert_eq!(a.effect.kind(), b.effect.kind());
            assert_eq!(a.enabled, b.enabled);
            assert_eq!(
                a.effect.uniform_bytes(),
                b.effect.uniform_bytes(),
                "{} params drifted through the file",
                a.effect.kind().label()
            );
        }
    }

    /// Unknown kinds error by name; unknown/missing params degrade gracefully
    /// (ignored / defaulted) so newer files mostly open in older builds.
    #[test]
    fn project_tolerates_unknowns_in_params_only() {
        let json = r#"{
            "pixrupt": 1,
            "image": { "path": "", "hash": "" },
            "multiplier": 1.0,
            "stack": [
                { "kind": "pixelate", "enabled": true,
                  "params": { "cells": 99.0, "from_the_future": 7.0 } }
            ]
        }"#;
        let parsed: ProjectFile = serde_json::from_str(json).unwrap();
        let stack = to_stack(&parsed).unwrap();
        assert_eq!(stack.len(), 1);
        match &stack[0].effect {
            Effect::Pixelate(u) => assert_eq!(u.cells, 99.0),
            other => panic!("expected pixelate, got {:?}", other.kind()),
        }

        let bad = r#"{
            "pixrupt": 1,
            "image": { "path": "", "hash": "" },
            "multiplier": 1.0,
            "stack": [ { "kind": "hologram", "enabled": true, "params": {} } ]
        }"#;
        let parsed: ProjectFile = serde_json::from_str(bad).unwrap();
        // (no unwrap_err: StackEntry deliberately has no Debug impl)
        let err = match to_stack(&parsed) {
            Err(e) => e,
            Ok(_) => panic!("unknown kind must be an error"),
        };
        assert!(
            err.contains("hologram"),
            "error should name the kind: {err}"
        );
    }
}
