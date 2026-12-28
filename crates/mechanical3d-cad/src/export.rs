//! `convert` pipeline: B-rep → STEP/IGES/mesh and mesh → mesh.

use crate::decode::{decode_file, encode_brep};
use crate::tessellate::{tessellate_decoded, TessellateOptions};
use anyhow::{anyhow, bail, Context, Result};
use mechanical3d_core::mesh_io::{read_mesh_as, write_mesh_as, MeshWriteOptions};
use mechanical3d_core::{detect_format, FileFormat};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOut {
    pub input: String,
    pub input_format: String,
    pub output: String,
    pub output_format: String,
    pub bytes_written: u64,
    pub triangles: Option<usize>,
    pub vertices: Option<usize>,
    pub faces_meshed: Option<usize>,
    pub faces_refused: Option<usize>,
    pub note: Option<String>,
}

fn format_from_output(path: &Path) -> Result<FileFormat> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    let f = match ext.as_str() {
        "step" | "stp" => FileFormat::Step,
        "igs" | "iges" => FileFormat::Iges,
        "stl" => FileFormat::Stl,
        "obj" => FileFormat::Obj,
        "ply" => FileFormat::Ply,
        "3mf" => FileFormat::ThreeMf,
        _ => bail!("cannot infer target format from output extension {ext:?} (use .step, .stp, .igs, .stl, .obj, .ply or .3mf)"),
    };
    Ok(f)
}

/// Converts `input` into `output`. The target format is inferred from the
/// output file extension.
pub fn export_path(
    input: &Path,
    output: &Path,
    ascii: bool,
    tess: &TessellateOptions,
) -> Result<ExportOut> {
    let in_fmt = detect_format(input);
    if in_fmt == FileFormat::Unknown {
        bail!("unrecognized input format: {}", input.display());
    }
    let out_fmt = format_from_output(output)?;
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut out = ExportOut {
        input: input.display().to_string(),
        input_format: in_fmt.id().to_string(),
        output: output.display().to_string(),
        output_format: out_fmt.id().to_string(),
        bytes_written: 0,
        triangles: None,
        vertices: None,
        faces_meshed: None,
        faces_refused: None,
        note: None,
    };

    if in_fmt.is_mesh() {
        let mesh = read_mesh_as(input, in_fmt)?;
        if out_fmt.is_mesh() {
            write_mesh_as(
                output,
                out_fmt,
                &mesh,
                &MeshWriteOptions { ascii },
            )?;
            out.triangles = Some(mesh.triangles.len());
            out.vertices = Some(mesh.vertices.len());
        } else {
            bail!(
                "mesh → {} conversion is not supported in v0.1: STEP/IGES output needs a B-rep source (use `mechanical3d create --recipe` to build an exact solid, or export STEP from the original CAD software)",
                out_fmt.display_name()
            );
        }
    } else if out_fmt.is_mesh() {
        let decoded = decode_file(input)?;
        if !decoded.geometry_transferred {
            bail!(
                "{} was decoded but no B-rep geometry was transferred (losses: {}); cannot tessellate",
                input.display(),
                decoded.loss_total
            );
        }
        let t = tessellate_decoded(&decoded, tess)?;
        write_mesh_as(
            output,
            out_fmt,
            &t.mesh,
            &MeshWriteOptions { ascii },
        )?;
        out.triangles = Some(t.mesh.triangles.len());
        out.vertices = Some(t.mesh.vertices.len());
        out.faces_meshed = Some(t.faces_meshed);
        out.faces_refused = Some(t.faces_refused);
        if t.faces_refused > 0 {
            out.note = Some(format!(
                "{} of {} faces could not be tessellated",
                t.faces_refused, t.faces_total
            ));
        }
    } else {
        // B-rep → B-rep (STEP/IGES) through the cadmpeg encoder.
        let target_name = match out_fmt {
            FileFormat::Step => "step",
            FileFormat::Iges => "iges",
            _ => unreachable!(),
        };
        let decoded = decode_file(input)?;
        if !decoded.geometry_transferred {
            bail!(
                "{} was decoded but no B-rep geometry was transferred; cannot write {}",
                input.display(),
                target_name.to_uppercase()
            );
        }
        if (out_fmt == FileFormat::Step && in_fmt == FileFormat::Step)
            || (out_fmt == FileFormat::Iges && in_fmt == FileFormat::Iges)
        {
            out.note = Some("same-format re-encode: source dialect is preserved where possible".into());
        }
        encode_brep(&decoded.ir, decoded.fidelity.as_ref(), target_name, output)
            .with_context(|| format!("writing {}", output.display()))?;
    }

    out.bytes_written = std::fs::metadata(output)
        .map_err(|e| anyhow!("output {} missing after export: {e}", output.display()))?
        .len();
    Ok(out)
}
