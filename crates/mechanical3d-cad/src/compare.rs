//! `compare`: revision diff of two CAD files by exact volume, area, bounding
//! box, topology counts and per-body volumes.

use crate::decode::decode_file;
use crate::measure::{measure_decoded, BBoxOut};
use anyhow::{Context, Result};
use mechanical3d_core::mesh_io::read_mesh_as;
use mechanical3d_core::{detect_format, FileFormat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareSide {
    pub path: String,
    pub format: String,
    pub size_bytes: u64,
    pub bodies: usize,
    pub faces: Option<usize>,
    pub triangles: Option<usize>,
    pub volume_mm3: Option<f64>,
    pub area_mm2: Option<f64>,
    pub bbox_mm: Option<BBoxOut>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareDelta {
    pub volume_mm3: Option<f64>,
    pub volume_pct: Option<f64>,
    pub area_mm2: Option<f64>,
    pub area_pct: Option<f64>,
    pub bbox_size_mm: Option<[f64; 3]>,
    pub bbox_center_mm: Option<[f64; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyChange {
    pub name: String,
    pub a_volume_mm3: Option<f64>,
    pub b_volume_mm3: Option<f64>,
    pub delta_volume_mm3: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareOut {
    pub a: CompareSide,
    pub b: CompareSide,
    pub delta: CompareDelta,
    pub added_bodies: Vec<String>,
    pub removed_bodies: Vec<String>,
    pub changed_bodies: Vec<BodyChange>,
    pub verdict: String,
    pub notes: Vec<String>,
}

struct Loaded {
    format: FileFormat,
    size_bytes: u64,
    bodies: usize,
    faces: Option<usize>,
    triangles: Option<usize>,
    volume_mm3: Option<f64>,
    area_mm2: Option<f64>,
    bbox_mm: Option<BBoxOut>,
    /// name (or body id) → volume, for the body-level diff.
    body_volumes: BTreeMap<String, Option<f64>>,
    notes: Vec<String>,
}

fn load(path: &Path) -> Result<Loaded> {
    let fmt = detect_format(path);
    if fmt == FileFormat::Unknown {
        anyhow::bail!("unrecognized CAD format: {}", path.display());
    }
    let size_bytes = std::fs::metadata(path)
        .with_context(|| format!("reading metadata of {}", path.display()))?
        .len();
    if fmt.is_mesh() {
        let mesh = read_mesh_as(path, fmt)?;
        let mp = mesh.mass_properties(1.0);
        let bbox = mesh.bounds().map(|b| BBoxOut {
            min: b.min,
            max: b.max,
            size: b.size(),
        });
        let mut body_volumes = BTreeMap::new();
        body_volumes.insert("mesh".to_string(), Some(mp.volume_mm3));
        return Ok(Loaded {
            format: fmt,
            size_bytes,
            bodies: 1,
            faces: None,
            triangles: Some(mesh.triangles.len()),
            volume_mm3: Some(mp.volume_mm3),
            area_mm2: Some(mp.area_mm2),
            bbox_mm: bbox,
            body_volumes,
            notes: Vec::new(),
        });
    }
    if fmt == FileFormat::Cadir {
        anyhow::bail!("CADIR JSON input is not supported by compare in v0.1");
    }
    let decoded = decode_file(path)?;
    let m = measure_decoded(&decoded, None)?;
    let mut body_volumes = BTreeMap::new();
    for (i, b) in m.bodies.iter().enumerate() {
        let key = b
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("{}#{}", b.kind, i + 1));
        body_volumes.insert(key, b.volume_mm3);
    }
    Ok(Loaded {
        format: fmt,
        size_bytes,
        bodies: m.body_count,
        faces: Some(m.bodies.iter().map(|b| b.faces).sum()),
        triangles: None,
        volume_mm3: m.volume_mm3,
        area_mm2: m.area_mm2,
        bbox_mm: m.bbox_mm,
        body_volumes,
        notes: decoded
            .losses
            .iter()
            .take(5)
            .map(|l| format!("{}: {}", l.code, l.message))
            .collect(),
    })
}

fn pct(a: f64, b: f64) -> Option<f64> {
    if a.abs() > 1e-12 {
        Some((b - a) / a * 100.0)
    } else {
        None
    }
}

/// Compares two CAD files. Works across formats: mesh files use mesh mass
/// properties, B-rep files use exact measurement.
pub fn compare_paths(a_path: &Path, b_path: &Path) -> Result<CompareOut> {
    let a = load(a_path)?;
    let b = load(b_path)?;
    let side = |path: &Path, l: &Loaded| CompareSide {
        path: path.display().to_string(),
        format: l.format.id().to_string(),
        size_bytes: l.size_bytes,
        bodies: l.bodies,
        faces: l.faces,
        triangles: l.triangles,
        volume_mm3: l.volume_mm3,
        area_mm2: l.area_mm2,
        bbox_mm: l.bbox_mm.clone(),
    };
    let delta = CompareDelta {
        volume_mm3: match (a.volume_mm3, b.volume_mm3) {
            (Some(x), Some(y)) => Some(y - x),
            _ => None,
        },
        volume_pct: match (a.volume_mm3, b.volume_mm3) {
            (Some(x), Some(y)) => pct(x, y),
            _ => None,
        },
        area_mm2: match (a.area_mm2, b.area_mm2) {
            (Some(x), Some(y)) => Some(y - x),
            _ => None,
        },
        area_pct: match (a.area_mm2, b.area_mm2) {
            (Some(x), Some(y)) => pct(x, y),
            _ => None,
        },
        bbox_size_mm: match (&a.bbox_mm, &b.bbox_mm) {
            (Some(x), Some(y)) => Some([
                y.size[0] - x.size[0],
                y.size[1] - x.size[1],
                y.size[2] - x.size[2],
            ]),
            _ => None,
        },
        bbox_center_mm: match (&a.bbox_mm, &b.bbox_mm) {
            (Some(x), Some(y)) => {
                let cx = |s: &BBoxOut| {
                    [
                        (s.min[0] + s.max[0]) / 2.0,
                        (s.min[1] + s.max[1]) / 2.0,
                        (s.min[2] + s.max[2]) / 2.0,
                    ]
                };
                let ca = cx(x);
                let cb = cx(y);
                Some([cb[0] - ca[0], cb[1] - ca[1], cb[2] - ca[2]])
            }
            _ => None,
        },
    };

    let names_a: BTreeSet<&String> = a.body_volumes.keys().collect();
    let names_b: BTreeSet<&String> = b.body_volumes.keys().collect();
    let added_bodies: Vec<String> = names_b.difference(&names_a).map(|s| (*s).clone()).collect();
    let removed_bodies: Vec<String> = names_a.difference(&names_b).map(|s| (*s).clone()).collect();
    let mut changed_bodies = Vec::new();
    for name in names_a.intersection(&names_b) {
        let va = a.body_volumes.get(*name).copied().flatten();
        let vb = b.body_volumes.get(*name).copied().flatten();
        let dv = match (va, vb) {
            (Some(x), Some(y)) => Some(y - x),
            _ => None,
        };
        let changed = match dv {
            Some(d) => d.abs() > (va.unwrap_or(0.0).abs().max(1.0) * 1e-4).max(1e-6),
            None => va != vb,
        };
        if changed {
            changed_bodies.push(BodyChange {
                name: (*name).clone(),
                a_volume_mm3: va,
                b_volume_mm3: vb,
                delta_volume_mm3: dv,
            });
        }
    }

    let mut notes = Vec::new();
    for (tag, l) in [("a", &a), ("b", &b)] {
        for n in &l.notes {
            notes.push(format!("{tag}: {n}"));
        }
    }

    let verdict = verdict(&a, &b, &added_bodies, &removed_bodies, &changed_bodies);
    Ok(CompareOut {
        a: side(a_path, &a),
        b: side(b_path, &b),
        delta,
        added_bodies,
        removed_bodies,
        changed_bodies,
        verdict,
        notes,
    })
}

fn verdict(
    a: &Loaded,
    b: &Loaded,
    added: &[String],
    removed: &[String],
    changed: &[BodyChange],
) -> String {
    let mut tags: Vec<String> = Vec::new();
    match (a.volume_mm3, b.volume_mm3) {
        (Some(x), Some(y)) => {
            let d = y - x;
            if d.abs() <= x.abs().max(1.0) * 1e-6 {
                tags.push("volume: identical".into());
            } else {
                tags.push(format!(
                    "volume: Δ {d:+.3} mm³ ({:+.3}%)",
                    pct(x, y).unwrap_or(0.0)
                ));
            }
        }
        _ => tags.push("volume: unavailable on at least one side".into()),
    }
    if a.bodies != b.bodies {
        tags.push(format!("bodies: {} → {}", a.bodies, b.bodies));
    }
    if !added.is_empty() {
        tags.push(format!("+{} bodies", added.len()));
    }
    if !removed.is_empty() {
        tags.push(format!("-{} bodies", removed.len()));
    }
    if !changed.is_empty() {
        tags.push(format!("~{} bodies changed", changed.len()));
    }
    tags.join("; ")
}
