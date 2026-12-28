//! Exact B-rep measurement via `cadmpeg-measure`.

use crate::decode::DecodedModel;
use anyhow::{anyhow, Result};
use cadmpeg_core::decode::{DecodeArena, DecodeContext, DecodeDepth, DecodePolicy};
use cadmpeg_measure::report::BodyMeasures;
use cadmpeg_measure::value::{BoxValue, Point, Quantity, Scalar};
use cadmpeg_measure::{Density, MeasureInput, MeasureOptions, Measurer, Selection, WorkProfile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeasureOut {
    pub density_g_cm3: Option<f64>,
    pub body_count: usize,
    pub area_mm2: Option<f64>,
    pub volume_mm3: Option<f64>,
    pub mass_kg: Option<f64>,
    pub bbox_mm: Option<BBoxOut>,
    pub bodies: Vec<BodyMeasureOut>,
    pub caveat_count: usize,
    pub losses: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BBoxOut {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub size: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyMeasureOut {
    pub id: String,
    pub name: Option<String>,
    pub kind: String,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub area_mm2: Option<f64>,
    pub volume_mm3: Option<f64>,
    pub mass_kg: Option<f64>,
    pub centroid_mm: Option<[f64; 3]>,
    pub bbox_mm: Option<BBoxOut>,
    pub surface_kinds: BTreeMap<String, usize>,
}

fn scalar(q: &Option<Quantity<Scalar>>) -> Option<f64> {
    q.as_ref()?.measured().map(|m| m.value().value.get())
}

fn point(q: &Option<Quantity<Point>>) -> Option<[f64; 3]> {
    let m = q.as_ref()?.measured()?;
    let p = m.value().value.get();
    Some([p.x, p.y, p.z])
}

fn bbox_from_value(b: &BoxValue) -> BBoxOut {
    let lo = b.min.get();
    let hi = b.max.get();
    let min = [lo.x, lo.y, lo.z];
    let max = [hi.x, hi.y, hi.z];
    BBoxOut {
        min,
        max,
        size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]],
    }
}

fn bbox(q: &Option<Quantity<BoxValue>>) -> Option<BBoxOut> {
    q.as_ref()?.measured().map(|m| bbox_from_value(m.value()))
}

fn bbox_req(q: &Quantity<BoxValue>) -> Option<BBoxOut> {
    q.measured().map(|m| bbox_from_value(m.value()))
}

/// Measures all bodies of a decoded document. `density_g_cm3` (e.g. 7.85 for
/// steel) enables mass and inertia rows.
pub fn measure_decoded(decoded: &DecodedModel, density_g_cm3: Option<f64>) -> Result<MeasureOut> {
    let density = match density_g_cm3 {
        Some(d) if d.is_finite() && d > 0.0 => {
            Some(Density::new(d * 1000.0).ok_or_else(|| anyhow!("invalid density {d}"))?)
        }
        Some(d) => return Err(anyhow!("density must be a positive number, got {d}")),
        None => None,
    };
    let options = MeasureOptions {
        work: WorkProfile::Desktop,
        density,
    };
    let input = MeasureInput {
        ir: &decoded.ir,
        fidelity: decoded.fidelity.as_ref(),
        geometry_transferred: decoded.geometry_transferred,
    };
    let measurer = Measurer::new(input, options);
    let selection = Selection::default();
    let arena = DecodeArena::new();
    let policy = DecodePolicy::desktop();
    let ctx = DecodeContext::new(&arena, &policy, DecodeDepth::Full);
    let report = measurer
        .measure(&ctx, &selection)
        .map_err(|e| anyhow!("measurement failed: {e}"))?;

    let doc = report.document();
    let bodies: Vec<BodyMeasureOut> = report.bodies().iter().map(body_row).collect();
    let total_volume = scalar(doc.closed_volume());
    let mass_kg = match (density_g_cm3, total_volume) {
        (Some(d), Some(v)) => Some(v / 1000.0 * d / 1000.0),
        _ => None,
    };
    let losses = report
        .caveats()
        .iter()
        .take(20)
        .map(|c| match serde_json::to_value(c) {
            Ok(v) => {
                let msg = v.get("message").and_then(|m| m.as_str()).unwrap_or("");
                if msg.is_empty() {
                    format!("{:?}", c.code())
                } else {
                    format!("{:?}: {msg}", c.code())
                }
            }
            Err(_) => format!("{:?}", c.code()),
        })
        .collect();

    Ok(MeasureOut {
        density_g_cm3,
        body_count: *doc.bodies(),
        area_mm2: scalar(doc.area()),
        volume_mm3: total_volume,
        mass_kg,
        bbox_mm: bbox(doc.bbox()),
        bodies,
        caveat_count: report.caveats().len(),
        losses,
    })
}

/// Measures any supported file: B-rep files use exact B-rep measurement,
/// mesh files use triangle-mesh mass properties.
pub fn measure_path(
    path: &std::path::Path,
    density_g_cm3: Option<f64>,
) -> Result<(String, MeasureOut)> {
    use mechanical3d_core::detect_format;
    let fmt = detect_format(path);
    if fmt == mechanical3d_core::FileFormat::Unknown {
        anyhow::bail!("unrecognized CAD format: {}", path.display());
    }
    if fmt.is_mesh() {
        let mesh = mechanical3d_core::read_mesh_as(path, fmt)?;
        let mp = mesh.mass_properties(density_g_cm3.unwrap_or(1.0));
        let bounds = mesh.bounds();
        let bbox_mm = bounds.map(|b| BBoxOut {
            min: b.min,
            max: b.max,
            size: b.size(),
        });
        let mass_kg = density_g_cm3.map(|_| mp.mass_kg);
        let watertight = mesh.watertight();
        let body = BodyMeasureOut {
            id: "mesh".into(),
            name: if mesh.name.is_empty() {
                None
            } else {
                Some(mesh.name.clone())
            },
            kind: "mesh".into(),
            faces: mesh.triangles.len(),
            edges: watertight.edges,
            vertices: mesh.vertices.len(),
            area_mm2: Some(mp.area_mm2),
            volume_mm3: Some(mp.volume_mm3),
            mass_kg,
            centroid_mm: Some(mp.centroid_mm),
            bbox_mm: bbox_mm.clone(),
            surface_kinds: BTreeMap::new(),
        };
        let mut losses = Vec::new();
        if !watertight.closed {
            losses.push(format!(
                "mesh is not watertight: {} boundary edges, {} non-manifold edges (volume is an estimate)",
                watertight.boundary_edges, watertight.non_manifold_edges
            ));
        }
        return Ok((
            fmt.id().to_string(),
            MeasureOut {
                density_g_cm3,
                body_count: 1,
                area_mm2: Some(mp.area_mm2),
                volume_mm3: Some(mp.volume_mm3),
                mass_kg,
                bbox_mm,
                bodies: vec![body],
                caveat_count: 0,
                losses,
            },
        ));
    }
    let decoded = crate::decode::decode_file(path)?;
    let format = decoded.format_id.clone();
    let out = measure_decoded(&decoded, density_g_cm3)?;
    Ok((format, out))
}

fn body_row(b: &BodyMeasures) -> BodyMeasureOut {
    BodyMeasureOut {
        id: b.body().to_string(),
        name: b.name().clone(),
        kind: format!("{:?}", b.kind()).to_lowercase(),
        faces: *b.faces(),
        edges: *b.edges(),
        vertices: *b.vertices(),
        area_mm2: scalar(b.area()),
        volume_mm3: scalar(b.volume()),
        mass_kg: scalar(b.mass()),
        centroid_mm: point(b.centroid()),
        bbox_mm: bbox_req(b.bbox()),
        surface_kinds: b
            .surface_kinds()
            .iter()
            .map(|(k, v)| (format!("{k:?}").to_lowercase(), *v))
            .collect(),
    }
}
