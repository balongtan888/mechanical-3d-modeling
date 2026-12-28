//! # mechanical3d-cad
//!
//! The B-rep engine bridge of **Mechanical 3D Modeling (机械三维建模)**.
//!
//! * [`decode`] — native CAD decoding via the pure-Rust `cadmpeg` codecs
//!   (SolidWorks `.sldprt`/`.sldasm`, CATIA V5 `.CATPart`/`.CATProduct`,
//!   Siemens NX `.prt`, STEP, IGES) and STEP/IGES encoding
//! * [`measure`] — exact volume, area, bounding box, centroid, mass
//! * [`tessellate`] — B-rep → indexed triangle mesh
//! * [`inspect`] — one-shot structural report for AI / CLI
//! * [`compare`] — revision diff between two models
//! * [`export`] — format conversion pipeline
//! * [`recipe`] — parametric CSG modeling ("text-to-CAD") on `cad-kernel`
//! * [`formats`] — capability table

pub mod compare;
pub mod decode;
pub mod export;
pub mod formats;
pub mod inspect;
pub mod measure;
pub mod recipe;
pub mod tessellate;

pub use compare::{compare_paths, CompareOut};
pub use decode::{decode_file, DecodedModel};
pub use export::{export_path, ExportOut};
pub use formats::{supported_formats, FormatSupport};
pub use inspect::{inspect_path, InspectReport};
pub use measure::{measure_decoded, MeasureOut};
pub use recipe::{create_from_recipe, CreateOut, CreateTargets, Recipe};
pub use tessellate::{tessellate_decoded, TessellateOptions, TessellateOut};

/// Version string reported by the CLI and MCP server.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
