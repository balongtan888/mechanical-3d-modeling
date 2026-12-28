//! Native CAD decoding bridge over the pure-Rust `cadmpeg` codec stack.
//!
//! Supports STEP, IGES, SolidWorks `.sldprt`, CATIA V5 `.CATPart` and
//! Siemens NX `.prt` (see [`crate::supported_formats`] for exact tiers).

use anyhow::{anyhow, bail, Context, Result};
use cadmpeg_container::compound::read_detection_prefix;
use cadmpeg_core::decode::{
    DecodeArena, DecodeContext, DecodeDepth, DecodePolicy, ResourceLimits, View,
};
use cadmpeg_ir::codec::write::{target::TargetRequest, EncodeInput};
use cadmpeg_ir::{CadIr, DecodeOptions, SourceFidelity};
use cadmpeg_registry::{build_encoder, InputCatalog, ResolvedSource, DETECTION_PREFIX_LEN};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;

/// A decoded model together with the information needed for measurement,
/// tessellation and export.
pub struct DecodedModel {
    pub path: std::path::PathBuf,
    /// cadmpeg format id, e.g. `step`, `sldprt`, `catia`, `nx`, `iges`.
    pub format_id: String,
    pub ir: CadIr,
    pub fidelity: Option<SourceFidelity>,
    pub geometry_transferred: bool,
    pub selection: String,
    pub losses: Vec<LossInfo>,
    pub loss_total: usize,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LossInfo {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectInfo {
    pub format_id: String,
    pub selection: String,
    pub container_kind: String,
    pub entries: Vec<ContainerEntryInfo>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerEntryInfo {
    pub name: String,
    pub role: String,
    pub stored_size: Option<u64>,
    pub expanded_size: Option<u64>,
    pub attributes: std::collections::BTreeMap<String, String>,
}

fn catalog() -> InputCatalog {
    InputCatalog::with_builtins()
}

fn decode_options() -> DecodeOptions {
    DecodeOptions {
        depth: DecodeDepth::Full,
        policy: DecodePolicy::desktop(),
    }
}

/// Inspects the container summary of a native CAD file without a full decode.
/// Returns `Ok(None)` when no native codec recognizes the file.
pub fn inspect_container(path: &Path) -> Result<Option<InspectInfo>> {
    let catalog = catalog();
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let options = cadmpeg_core::decode::InspectOptions {
        limits: ResourceLimits::desktop(),
    };
    match cadmpeg_registry::resolve_and_inspect_with(&catalog, &mut file, None, &options) {
        Ok(inspected) => {
            let s = &inspected.summary;
            Ok(Some(InspectInfo {
                format_id: inspected.format.as_str().to_string(),
                selection: format!("{:?}", inspected.selection).to_lowercase(),
                container_kind: format!("{:?}", s.container_kind),
                entries: s
                    .entries
                    .iter()
                    .take(200)
                    .map(|e| ContainerEntryInfo {
                        name: e.name.clone(),
                        role: format!("{:?}", e.role),
                        stored_size: e.stored_size(),
                        expanded_size: e.expanded_size(),
                        attributes: e.attributes.clone(),
                    })
                    .collect(),
                notes: s.notes.clone(),
            }))
        }
        Err(cadmpeg_registry::InspectError::Cadir)
        | Err(cadmpeg_registry::InspectError::Unrecognized) => Ok(None),
        Err(e) => Err(anyhow!("container inspection failed: {e}")),
    }
}

/// Decodes a native CAD file into the neutral CADIR document.
pub fn decode_file(path: &Path) -> Result<DecodedModel> {
    let catalog = catalog();
    let options = decode_options();
    let arena = DecodeArena::new();
    let ctx = DecodeContext::new(&arena, &options.policy, options.depth);
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut prefix =
        read_detection_prefix(&ctx, &mut file, DETECTION_PREFIX_LEN).map_err(|e| anyhow!(e))?;
    let resolved = catalog
        .resolve_seekable_source(&ctx, View::over_retained(&prefix), &mut file, None)
        .map_err(|e| anyhow!("format detection failed: {e}"))?;
    let (codec, selection) = match resolved {
        ResolvedSource::Native { codec, selection } => (codec, selection),
        ResolvedSource::Cadir => {
            bail!("this file is CADIR JSON; use a native CAD / STEP / IGES / mesh input here")
        }
        ResolvedSource::Unrecognized => {
            bail!(
                "no native CAD codec recognized {} (supported: STEP, IGES, SolidWorks .sldprt, CATIA V5 .CATPart, Siemens NX .prt; mesh files are handled by the mesh pipeline)",
                path.display()
            )
        }
    };
    let format_id = codec.id();
    ctx.complete_input(&mut file, &mut prefix)
        .map_err(|e| anyhow!(e))?;
    let result = codec.decode_with_context(&ctx, View::over_retained(&prefix));
    ctx.finish_session().map_err(|e| anyhow!(e))?;
    let result = result.map_err(|e| anyhow!("decoding failed: {e:?}"))?;

    let report = result.report();
    let geometry_transferred = report.geometry_transferred() && !report.container_only();
    let losses_all: Vec<LossInfo> = report
        .losses
        .iter()
        .map(|l| LossInfo {
            code: l.code.to_string(),
            message: l.message.clone(),
        })
        .collect();
    let loss_total = losses_all.len();
    let losses: Vec<LossInfo> = losses_all.into_iter().take(40).collect();
    let notes: Vec<String> = report.notes.iter().take(40).cloned().collect();

    let (ir, _report, fidelity) = result.into_parts();
    Ok(DecodedModel {
        path: path.to_path_buf(),
        format_id: format_id.as_str().to_string(),
        ir,
        fidelity: Some(fidelity),
        geometry_transferred,
        selection: format!("{selection:?}").to_lowercase(),
        losses,
        loss_total,
        notes,
    })
}

/// Encodes a decoded IR document as STEP or IGES.
pub fn encode_brep(
    ir: &CadIr,
    fidelity: Option<&SourceFidelity>,
    target_format: &str,
    out_path: &Path,
) -> Result<()> {
    let format = cadmpeg_registry::Format::from_name(target_format)
        .map_err(|e| anyhow!("unknown target format {target_format}: {e}"))?
        .ok_or_else(|| anyhow!("target format {target_format} is not compiled into this build"))?;
    let encoder = build_encoder(format);
    // Cross-format exports use the encoder's catalog default target (e.g.
    // `step:ap242-e3`); dialect-free encoders fall back to `Inherit`.
    let target = encoder
        .targets()
        .default()
        .map(|(_, d)| d.id.as_str().to_string());
    let request = match target.as_deref() {
        Some(id) => TargetRequest::Explicit(id),
        None => TargetRequest::Inherit,
    };
    let input = EncodeInput::new(ir, fidelity);
    let plan = encoder
        .plan(input, request)
        .map_err(|e| anyhow!("encoding plan failed: {e}"))?;
    let mut file = std::io::BufWriter::new(
        File::create(out_path).with_context(|| format!("creating {}", out_path.display()))?,
    );
    plan.write_to(&mut file)
        .map_err(|e| anyhow!("encode failed: {e}"))?;
    use std::io::Write;
    file.flush().ok();
    Ok(())
}
