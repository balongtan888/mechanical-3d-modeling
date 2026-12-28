//! # mechanical3d-core
//!
//! Lightweight, dependency-light building blocks of **Mechanical 3D Modeling**:
//!
//! * [`format`] — content-first CAD file format detection
//! * [`mesh`] — triangle mesh, bounding box, watertight check, mass properties
//! * [`mesh_io`] — STL (binary/ASCII), OBJ, PLY (ASCII), 3MF read/write
//! * [`step_census`] — fast STEP Part 21 structural census (no full B-rep)
//!
//! Heavier B-rep decoding, measurement, tessellation and parametric modeling
//! live in the `mechanical3d-cad` crate.

pub mod format;
pub mod mesh;
pub mod mesh_io;
pub mod step_census;

pub use format::{detect_format, FileFormat, FormatFamily};
pub use mesh::{BBox, MassProperties, Mesh, WatertightReport};
pub use mesh_io::{read_mesh_as, write_mesh_as, MeshWriteOptions};
pub use step_census::{step_census, StepCensus, StepHeader};
