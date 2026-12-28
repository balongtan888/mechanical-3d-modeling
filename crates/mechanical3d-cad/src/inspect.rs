//! The `inspect` report: one JSON document that tells an AI (or a human)
//! everything cheap and useful about a CAD file.

use crate::decode::{decode_file, inspect_container, DecodedModel, InspectInfo, LossInfo};
use crate::measure::{measure_decoded, BBoxOut};
use anyhow::{Context, Result};
use mechanical3d_core::format::{detect_format, FileFormat};
use mechanical3d_core::mesh::{MassProperties, Mesh, WatertightReport};
use mechanical3d_core::step_census::{step_census, StepCensus};
use mechanical3d_core::{read_mesh_as, BBox};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectReport {
    pub path: String,
    pub size_bytes: u64,
    pub format: String,
    pub format_name: String,
    pub family: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<InspectInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<StepCensus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelDigest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh: Option<MeshDigest>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDigest {
    pub geometry_transferred: bool,
    pub bodies: usize,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub area_mm2: Option<f64>,
    pub volume_mm3: Option<f64>,
    pub bbox_mm: Option<BBoxOut>,
    pub surface_kinds: BTreeMap<String, usize>,
    pub body_rows: Vec<BodyDigest>,
    pub losses_total: usize,
    pub losses: Vec<LossInfo>,
    pub decode_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyDigest {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub faces: usize,
    pub area_mm2: Option<f64>,
    pub volume_mm3: Option<f64>,
    pub surface_kinds: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshDigest {
    pub vertices: usize,
    pub triangles: usize,
    pub bbox_mm: Option<[[f64; 3]; 2]>,
    pub size_mm: Option<[f64; 3]>,
    pub area_mm2: f64,
    pub volume_mm3: f64,
    pub centroid_mm: [f64; 3],
    pub watertight: WatertightReport,
}

pub fn to_bbox_out(b: &BBox) -> BBoxOut {
    BBoxOut {
        min: b.min,
        max: b.max,
        size: b.size(),
    }
}

/// Builds the digest of a decoded B-rep model (without density).
pub fn summarize_decoded(decoded: &DecodedModel) -> Result<ModelDigest> {
    let m = measure_decoded(decoded, None)?;
    let mut surface_kinds: BTreeMap<String, usize> = BTreeMap::new();
    for b in &m.bodies {
        for (k, v) in &b.surface_kinds {
            *surface_kinds.entry(k.clone()).or_insert(0) += v;
        }
    }
    let body_rows = m
        .bodies
        .iter()
        .map(|b| BodyDigest {
            id: b.id.clone(),
            name: b.name.clone(),
            kind: b.kind.clone(),
            faces: b.faces,
            area_mm2: b.area_mm2,
            volume_mm3: b.volume_mm3,
            surface_kinds: b.surface_kinds.clone(),
        })
        .collect();
    let mut losses = decoded.losses.clone();
    losses.truncate(15);
    Ok(ModelDigest {
        geometry_transferred: decoded.geometry_transferred,
        bodies: m.body_count,
        faces: m.bodies.iter().map(|b| b.faces).sum(),
        edges: m.bodies.iter().map(|b| b.edges).sum(),
        vertices: m.bodies.iter().map(|b| b.vertices).sum(),
        area_mm2: m.area_mm2,
        volume_mm3: m.volume_mm3,
        bbox_mm: m.bbox_mm,
        surface_kinds,
        body_rows,
        losses_total: decoded.loss_total,
        losses,
        decode_notes: decoded.notes.clone(),
    })
}

/// Mesh summary used by `inspect` on STL/OBJ/PLY/3MF files.
pub fn digest_mesh(mesh: &Mesh) -> MeshDigest {
    let bounds = mesh.bounds();
    let mp: MassProperties = mesh.mass_properties(1.0);
    MeshDigest {
        vertices: mesh.vertices.len(),
        triangles: mesh.triangles.len(),
        bbox_mm: bounds.map(|b| [b.min, b.max]),
        size_mm: bounds.map(|b| b.size()),
        area_mm2: mp.area_mm2,
        volume_mm3: mp.volume_mm3,
        centroid_mm: mp.centroid_mm,
        watertight: mesh.watertight(),
    }
}

/// Full inspect report for any supported file.
pub fn inspect_path(path: &Path) -> Result<InspectReport> {
    let meta = std::fs::metadata(path)
        .with_context(|| format!("reading metadata of {}", path.display()))?;
    let format = detect_format(path);
    if format == FileFormat::Unknown {
        anyhow::bail!(
            "unrecognized CAD format: {} (run `mechanical3d formats` to see supported formats)",
            path.display()
        );
    }
    let mut report = InspectReport {
        path: path.display().to_string(),
        size_bytes: meta.len(),
        format: format.id().to_string(),
        format_name: format.display_name().to_string(),
        family: format!("{:?}", format.family()).to_lowercase(),
        container: None,
        step: None,
        model: None,
        mesh: None,
        notes: Vec::new(),
    };

    if format.is_mesh() {
        let mesh = read_mesh_as(path, format)?;
        report.mesh = Some(digest_mesh(&mesh));
        return Ok(report);
    }

    if format == FileFormat::Cadir {
        report
            .notes
            .push("CADIR JSON input: inspect is not implemented for this format yet".into());
        return Ok(report);
    }

    // Container summary (best effort).
    match inspect_container(path) {
        Ok(info) => report.container = info,
        Err(e) => report
            .notes
            .push(format!("container inspection skipped: {e}")),
    }

    // STEP text census (best effort, independent of the B-rep decode).
    if format == FileFormat::Step {
        match std::fs::read(path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                report.step = Some(step_census(&text));
            }
            Err(e) => report.notes.push(format!("STEP census skipped: {e}")),
        }
    }

    // Native B-rep decode + digest (best effort; report notes on failure so a
    // structural summary is still returned).
    match decode_file(path) {
        Ok(decoded) => match summarize_decoded(&decoded) {
            Ok(digest) => report.model = Some(digest),
            Err(e) => report.notes.push(format!("model measurement skipped: {e}")),
        },
        Err(e) => report.notes.push(format!("B-rep decode unavailable: {e}")),
    }

    Ok(report)
}
