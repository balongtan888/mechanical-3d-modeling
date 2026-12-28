//! Parametric "text-to-CAD" modeling: a small JSON recipe language that
//! builds exact B-rep solids with the `cad-kernel` kernel and exports STEP and
//! triangle meshes.
//!
//! See `docs/recipe.md` for the full reference.

use anyhow::{anyhow, bail, Context, Result};
use cad_kernel::boolean::{combined, Op};
use cad_kernel::build::{self, Profile, ProfileEdge};
use cad_kernel::geom::{tolerance, Frame, Rigid};
use cad_kernel::mesh::mesh as kernel_mesh;
use cad_kernel::props;
use cad_kernel::rounds::rounded;
use cad_kernel::step::{self, Fit};
use cad_kernel::topo::Brep;
use mechanical3d_core::mesh_io::{write_3mf, write_obj, write_ply, write_stl, MeshWriteOptions};
use mechanical3d_core::{FileFormat, Mesh};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// A parametric part description.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Recipe {
    #[serde(default)]
    pub name: Option<String>,
    /// Length unit. Only `mm` is supported in v0.1.
    #[serde(default = "default_unit")]
    pub unit: String,
    /// Optional density in g/cm³, used to report mass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density_g_cm3: Option<f64>,
    pub solid: Node,
}

fn default_unit() -> String {
    "mm".into()
}

fn default_pressure_angle_deg() -> f64 {
    20.0
}

/// A CSG / feature tree node.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Node {
    /// Axis-aligned box from `min` to `max`.
    Box {
        min: [f64; 3],
        max: [f64; 3],
    },
    /// Right circular cylinder starting at `base`, extruded along `axis`.
    Cylinder {
        base: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        height: f64,
    },
    /// Cone / frustum: radius `r0` at `base`, `r1` at `base + axis * height`.
    Cone {
        base: [f64; 3],
        axis: [f64; 3],
        r0: f64,
        r1: f64,
        height: f64,
    },
    Sphere {
        center: [f64; 3],
        radius: f64,
    },
    Torus {
        center: [f64; 3],
        axis: [f64; 3],
        major_radius: f64,
        minor_radius: f64,
    },
    /// Square prism: profile is a square of half-width `half` through `origin`
    /// in the plane normal to `normal`, extruded by `height` along `normal`.
    SquarePrism {
        origin: [f64; 3],
        normal: [f64; 3],
        half: f64,
        height: f64,
    },
    /// Involute spur gear (full-depth, no profile shift): pitch diameter =
    /// `module * teeth`, addendum = `module`, dedendum = `1.25 * module`,
    /// optional central bore. Extruded along `axis` by `thickness`.
    Gear {
        center: [f64; 3],
        axis: [f64; 3],
        module: f64,
        teeth: u32,
        thickness: f64,
        #[serde(default = "default_pressure_angle_deg")]
        pressure_angle_deg: f64,
        #[serde(default)]
        bore_radius: Option<f64>,
    },
    Union {
        a: Box<Node>,
        b: Box<Node>,
    },
    Cut {
        a: Box<Node>,
        b: Box<Node>,
    },
    Intersect {
        a: Box<Node>,
        b: Box<Node>,
    },
    /// Rounds (fillets) the selected edges with radius `radius`.
    Round {
        solid: Box<Node>,
        #[serde(default)]
        edges: EdgeSelection,
        radius: f64,
    },
    Translate {
        solid: Box<Node>,
        by: [f64; 3],
    },
    Rotate {
        solid: Box<Node>,
        origin: [f64; 3],
        axis: [f64; 3],
        angle_deg: f64,
    },
    /// Linear pattern: repeats `solid` `count` times, copy `k` translated by
    /// `k * offset`, and unions the copies into one solid.
    PatternLinear {
        solid: Box<Node>,
        count: usize,
        offset: [f64; 3],
    },
    /// Circular pattern: repeats `solid` `count` times around the line through
    /// `center` along `axis`, and unions the copies. With the default
    /// `total_angle_deg = 360` the copies are evenly spaced over a full turn
    /// (`step = 360 / count`); for a partial sweep copies span `0..=total_angle`
    /// (`step = total_angle / (count - 1)`).
    PatternPolar {
        solid: Box<Node>,
        center: [f64; 3],
        axis: [f64; 3],
        count: usize,
        #[serde(default = "default_pattern_total_angle_deg")]
        total_angle_deg: f64,
    },
}

fn default_pattern_total_angle_deg() -> f64 {
    360.0
}

/// Which edges a `round` applies to: `"all"` or a list of edge indices.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EdgeSelection {
    All(String),
    Indices(Vec<usize>),
}

impl Default for EdgeSelection {
    fn default() -> Self {
        EdgeSelection::All("all".into())
    }
}

/// Result of building a recipe and writing its outputs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateOut {
    pub name: String,
    pub step_path: Option<String>,
    pub mesh_path: Option<String>,
    pub volume_mm3: f64,
    pub area_mm2: f64,
    pub bbox_mm: Option<[[f64; 3]; 2]>,
    pub triangles: usize,
    pub vertices: usize,
    pub density_g_cm3: Option<f64>,
    pub mass_kg: Option<f64>,
    pub round_edge_count: usize,
}

/// Loads a recipe from a JSON file.
pub fn load_recipe(path: &Path) -> Result<Recipe> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading recipe {}", path.display()))?;
    parse_recipe(&text)
}

/// Parses a recipe from JSON text.
pub fn parse_recipe(text: &str) -> Result<Recipe> {
    let recipe: Recipe = serde_json::from_str(text).context("invalid recipe JSON")?;
    validate_recipe(&recipe)?;
    Ok(recipe)
}

fn validate_recipe(r: &Recipe) -> Result<()> {
    if !r.unit.eq_ignore_ascii_case("mm") {
        bail!("only unit \"mm\" is supported in v0.1, got {:?}", r.unit);
    }
    if let Some(d) = r.density_g_cm3 {
        if !(d.is_finite() && d > 0.0) {
            bail!("density_g_cm3 must be positive");
        }
    }
    validate_node(&r.solid)?;
    Ok(())
}

fn validate_node(n: &Node) -> Result<()> {
    let positive = |v: f64, what: &str| -> Result<()> {
        if v.is_finite() && v > 0.0 {
            Ok(())
        } else {
            bail!("{what} must be a positive number, got {v}")
        }
    };
    let finite3 = |v: [f64; 3], what: &str| -> Result<()> {
        if v.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            bail!("{what} must contain finite numbers")
        }
    };
    let non_zero = |v: [f64; 3], what: &str| -> Result<()> {
        finite3(v, what)?;
        if v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 0.0 {
            Ok(())
        } else {
            bail!("{what} must not be the zero vector")
        }
    };
    match n {
        Node::Box { min, max } => {
            finite3(*min, "min")?;
            finite3(*max, "max")?;
            for k in 0..3 {
                if !(max[k] > min[k]) {
                    bail!("box max must be greater than min on every axis");
                }
            }
        }
        Node::Cylinder {
            base,
            axis,
            radius,
            height,
        } => {
            finite3(*base, "base")?;
            non_zero(*axis, "axis")?;
            positive(*radius, "radius")?;
            positive(*height, "height")?;
        }
        Node::Cone {
            base,
            axis,
            r0,
            r1,
            height,
        } => {
            finite3(*base, "base")?;
            non_zero(*axis, "axis")?;
            if !r0.is_finite()
                || *r0 < 0.0
                || !r1.is_finite()
                || *r1 < 0.0
                || (*r0 == 0.0 && *r1 == 0.0)
            {
                bail!("cone radii must be non-negative and not both zero");
            }
            positive(*height, "height")?;
        }
        Node::Sphere { center, radius } => {
            finite3(*center, "center")?;
            positive(*radius, "radius")?;
        }
        Node::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => {
            finite3(*center, "center")?;
            non_zero(*axis, "axis")?;
            positive(*major_radius, "major_radius")?;
            positive(*minor_radius, "minor_radius")?;
            if minor_radius >= major_radius {
                bail!("minor_radius must be smaller than major_radius");
            }
        }
        Node::SquarePrism {
            origin,
            normal,
            half,
            height,
        } => {
            finite3(*origin, "origin")?;
            non_zero(*normal, "normal")?;
            positive(*half, "half")?;
            positive(*height, "height")?;
        }
        Node::Gear {
            center,
            axis,
            module,
            teeth,
            thickness,
            pressure_angle_deg,
            bore_radius,
        } => {
            finite3(*center, "center")?;
            non_zero(*axis, "axis")?;
            positive(*module, "module")?;
            positive(*thickness, "thickness")?;
            if !(5..=400).contains(teeth) {
                bail!("gear teeth must be between 5 and 400, got {teeth}");
            }
            if !(pressure_angle_deg.is_finite() && (14.0..=35.0).contains(pressure_angle_deg)) {
                bail!("gear pressure_angle_deg must be between 14 and 35 degrees, got {pressure_angle_deg}");
            }
            let root_radius = *module * f64::from(*teeth) / 2.0 - 1.25 * *module;
            if let Some(b) = bore_radius {
                positive(*b, "bore_radius")?;
                if *b >= root_radius {
                    bail!(
                        "gear bore_radius {b} must be smaller than the root radius {root_radius} (module {} × {teeth} teeth)",
                        *module
                    );
                }
            }
        }
        Node::Union { a, b } | Node::Cut { a, b } | Node::Intersect { a, b } => {
            validate_node(a)?;
            validate_node(b)?;
        }
        Node::Round {
            solid,
            edges,
            radius,
        } => {
            validate_node(solid)?;
            positive(*radius, "radius")?;
            if let EdgeSelection::All(s) = edges {
                if !s.eq_ignore_ascii_case("all") {
                    bail!("edges must be \"all\" or a list of indices, got {s:?}");
                }
            }
        }
        Node::Translate { solid, by } => {
            validate_node(solid)?;
            finite3(*by, "by")?;
        }
        Node::Rotate {
            solid,
            origin,
            axis,
            angle_deg,
        } => {
            validate_node(solid)?;
            finite3(*origin, "origin")?;
            non_zero(*axis, "axis")?;
            if !angle_deg.is_finite() {
                bail!("angle_deg must be finite");
            }
        }
        Node::PatternLinear {
            solid,
            count,
            offset,
        } => {
            validate_node(solid)?;
            if !(2..=500).contains(count) {
                bail!("pattern_linear count must be between 2 and 500, got {count}");
            }
            non_zero(*offset, "offset")?;
        }
        Node::PatternPolar {
            solid,
            center,
            axis,
            count,
            total_angle_deg,
        } => {
            validate_node(solid)?;
            finite3(*center, "center")?;
            non_zero(*axis, "axis")?;
            if !(2..=500).contains(count) {
                bail!("pattern_polar count must be between 2 and 500, got {count}");
            }
            if !(total_angle_deg.is_finite() && *total_angle_deg > 0.0 && *total_angle_deg <= 360.0)
            {
                bail!("pattern_polar total_angle_deg must be in (0, 360], got {total_angle_deg}");
            }
        }
    }
    Ok(())
}

/// What a built solid should be written to.
#[derive(Debug, Clone, Default)]
pub struct CreateTargets {
    pub step_path: Option<std::path::PathBuf>,
    pub mesh_path: Option<std::path::PathBuf>,
    pub mesh_format: Option<FileFormat>,
    pub ascii_stl: bool,
    pub chord: f64,
    pub angle: f64,
}

impl CreateTargets {
    pub fn new() -> Self {
        Self {
            chord: 0.05,
            angle: 0.3,
            ..Default::default()
        }
    }
}

/// Builds the solid described by `recipe` and writes requested outputs.
pub fn create_from_recipe(recipe: &Recipe, targets: &CreateTargets) -> Result<CreateOut> {
    validate_recipe(recipe)?;
    let mut edge_count = 0usize;
    let brep = build_node(&recipe.solid, &mut edge_count)?;
    let name = recipe.name.clone().unwrap_or_else(|| "part".to_string());

    let volume = props::volume(&brep);
    let area_sum: f64 = brep.faces().iter().map(|f| props::area(&brep, f)).sum();
    let mut out = CreateOut {
        name: name.clone(),
        step_path: None,
        mesh_path: None,
        volume_mm3: volume,
        area_mm2: area_sum,
        bbox_mm: None,
        triangles: 0,
        vertices: 0,
        density_g_cm3: recipe.density_g_cm3,
        mass_kg: recipe.density_g_cm3.map(|d| volume / 1000.0 * d / 1000.0),
        round_edge_count: edge_count,
    };

    if let Some(step_path) = &targets.step_path {
        let text = step::write(&brep, &name, 1e-6, Fit::Exact)
            .map_err(|e| anyhow!("STEP export failed: {e}"))?;
        if let Some(parent) = step_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(step_path, text)
            .with_context(|| format!("writing {}", step_path.display()))?;
        out.step_path = Some(step_path.display().to_string());
    }

    if let Some(mesh_path) = &targets.mesh_path {
        let m = kernel_mesh(&brep, targets.chord, targets.angle)
            .map_err(|e| anyhow!("meshing failed: {e}"))?;
        let mesh = Mesh {
            name: name.clone(),
            vertices: m.pts.iter().map(|p| [p[0], p[1], p[2]]).collect(),
            triangles: m.tris.clone(),
        };
        out.triangles = mesh.triangles.len();
        out.vertices = mesh.vertices.len();
        out.bbox_mm = mesh.bounds().map(|b| [b.min, b.max]);
        let format = targets
            .mesh_format
            .or_else(|| {
                mesh_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .and_then(|e| match e.to_ascii_lowercase().as_str() {
                        "stl" => Some(FileFormat::Stl),
                        "obj" => Some(FileFormat::Obj),
                        "ply" => Some(FileFormat::Ply),
                        "3mf" => Some(FileFormat::ThreeMf),
                        _ => None,
                    })
            })
            .ok_or_else(|| {
                anyhow!(
                    "cannot infer mesh format from {} (use .stl, .obj, .ply or .3mf)",
                    mesh_path.display()
                )
            })?;
        if let Some(parent) = mesh_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let bytes = match format {
            FileFormat::Stl => write_stl(&mesh, targets.ascii_stl),
            FileFormat::Obj => write_obj(&mesh),
            FileFormat::Ply => write_ply(&mesh),
            FileFormat::ThreeMf => write_3mf(&mesh)?,
            _ => unreachable!(),
        };
        std::fs::write(mesh_path, bytes)
            .with_context(|| format!("writing {}", mesh_path.display()))?;
        out.mesh_path = Some(mesh_path.display().to_string());
    }

    if out.bbox_mm.is_none() {
        let pts: Vec<[f64; 3]> = brep.vertices().iter().map(|v| v.p).collect();
        let b = mechanical3d_core::BBox::from_points(pts.into_iter());
        out.bbox_mm = b.map(|b| [b.min, b.max]);
    }

    Ok(out)
}

fn build_node(n: &Node, rounds: &mut usize) -> Result<Brep> {
    let kerr = |e: cad_kernel::KernelError| anyhow!("kernel error: {e}");
    match n {
        Node::Box { min, max } => build::block(*min, *max).map_err(kerr),
        Node::Cylinder {
            base,
            axis,
            radius,
            height,
        } => {
            let profile = build::disc(*base, *axis, *radius);
            build::prism(&profile, 0.0, *height).map_err(kerr)
        }
        Node::Cone {
            base,
            axis,
            r0,
            r1,
            height,
        } => build::cone(*base, *axis, *r0, *r1, *height).map_err(kerr),
        Node::Sphere { center, radius } => {
            build::sphere(*center, [0.0, 0.0, 1.0], *radius).map_err(kerr)
        }
        Node::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => build::torus(*center, *axis, *major_radius, *minor_radius).map_err(kerr),
        Node::SquarePrism {
            origin,
            normal,
            half,
            height,
        } => {
            let profile = build::square(*origin, *normal, *half);
            build::prism(&profile, 0.0, *height).map_err(kerr)
        }
        Node::Gear {
            center,
            axis,
            module,
            teeth,
            thickness,
            pressure_angle_deg,
            bore_radius,
        } => {
            let profile = spur_gear_profile(
                *center,
                *axis,
                *module,
                *teeth,
                *pressure_angle_deg,
                *bore_radius,
            );
            build::prism(&profile, 0.0, *thickness).map_err(kerr)
        }
        Node::Union { a, b } => {
            let (x, y) = (build_node(a, rounds)?, build_node(b, rounds)?);
            combined(&x, &y, Op::Union, 1e-7).map_err(kerr)
        }
        Node::Cut { a, b } => {
            let (x, y) = (build_node(a, rounds)?, build_node(b, rounds)?);
            combined(&x, &y, Op::Cut, 1e-7).map_err(kerr)
        }
        Node::Intersect { a, b } => {
            let (x, y) = (build_node(a, rounds)?, build_node(b, rounds)?);
            combined(&x, &y, Op::Common, 1e-7).map_err(kerr)
        }
        Node::Round {
            solid,
            edges,
            radius,
        } => {
            let b = build_node(solid, rounds)?;
            let ids: Vec<usize> = match edges {
                EdgeSelection::All(_) => (0..b.edges().len()).collect(),
                EdgeSelection::Indices(v) => {
                    let n = b.edges().len();
                    if let Some(bad) = v.iter().find(|i| **i >= n) {
                        bail!("round: edge index {bad} out of range (solid has {n} edges)");
                    }
                    v.clone()
                }
            };
            *rounds += ids.len();
            let tol = tolerance(b.size());
            rounded(&b, &ids, *radius, tol).map_err(kerr)
        }
        Node::Translate { solid, by } => {
            let b = build_node(solid, rounds)?;
            let mut m = Rigid::identity();
            m.t = *by;
            Ok(b.moved(&m))
        }
        Node::Rotate {
            solid,
            origin,
            axis,
            angle_deg,
        } => {
            let b = build_node(solid, rounds)?;
            let m = Rigid::turn(*origin, *axis, angle_deg.to_radians());
            Ok(b.moved(&m))
        }
        Node::PatternLinear {
            solid,
            count,
            offset,
        } => {
            let base = build_node(solid, rounds)?;
            let mut acc = base.moved(&Rigid::identity());
            for k in 1..*count {
                let mut m = Rigid::identity();
                let f = k as f64;
                m.t = [offset[0] * f, offset[1] * f, offset[2] * f];
                let copy = base.moved(&m);
                acc = combined(&acc, &copy, Op::Union, 1e-7).map_err(kerr)?;
            }
            Ok(acc)
        }
        Node::PatternPolar {
            solid,
            center,
            axis,
            count,
            total_angle_deg,
        } => {
            let base = build_node(solid, rounds)?;
            let full_turn = (*total_angle_deg - 360.0).abs() <= 1e-9;
            let step_deg = if full_turn {
                total_angle_deg / *count as f64
            } else {
                total_angle_deg / (*count - 1) as f64
            };
            let mut acc = base.moved(&Rigid::identity());
            for k in 1..*count {
                let m = Rigid::turn(*center, *axis, (step_deg * k as f64).to_radians());
                let copy = base.moved(&m);
                acc = combined(&acc, &copy, Op::Union, 1e-7).map_err(kerr)?;
            }
            Ok(acc)
        }
    }
}

/// Involute function inv(α) = tan α − α.
fn involute(alpha: f64) -> f64 {
    alpha.tan() - alpha
}

/// Half angular tooth thickness of an involute flank at radius `rho` (≥ base
/// radius), in radians, for a gear with `z` teeth and pitch involute `inv_p`.
fn involute_half_angle(z: f64, rb: f64, inv_p: f64, rho: f64) -> f64 {
    let alpha = (rb / rho).clamp(-1.0, 1.0).acos();
    (std::f64::consts::PI / (2.0 * z) + inv_p - involute(alpha)).max(0.0)
}

/// Builds the planar outline of a full-depth involute spur gear (plus an
/// optional circular bore) as a closed polyline of `ProfileEdge::Line`.
fn spur_gear_profile(
    center: [f64; 3],
    axis: [f64; 3],
    module: f64,
    teeth: u32,
    pressure_angle_deg: f64,
    bore_radius: Option<f64>,
) -> Profile {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let n = [axis[0] / len, axis[1] / len, axis[2] / len];
    let frame = Frame::about(center, n);
    let at = |rho: f64, ang: f64| frame.at([rho * ang.cos(), rho * ang.sin(), 0.0]);

    let z = f64::from(teeth);
    let m = module;
    let alpha = pressure_angle_deg.to_radians();
    let r = m * z / 2.0; // pitch radius
    let rb = r * alpha.cos(); // base radius
    let ra = r + m; // tip (addendum) radius
    let rf = (r - 1.25 * m).max(0.05 * m); // root (dedendum) radius
    let inv_p = involute(alpha);
    let psi_root = if rf < rb {
        // flank runs radially from rf up to rb at this fixed angle
        std::f64::consts::PI / (2.0 * z) + inv_p
    } else {
        involute_half_angle(z, rb, inv_p, rf)
    };
    let psi_tip = involute_half_angle(z, rb, inv_p, ra);
    let tau = std::f64::consts::TAU;

    const N_INV: usize = 12;
    const N_ROOT_ARC: usize = 3;
    const N_TIP_ARC: usize = 3;

    let mut pts: Vec<[f64; 3]> = Vec::with_capacity(teeth as usize * 32);
    let mut push = |p: [f64; 3]| {
        if let Some(last) = pts.last() {
            let d = (p[0] - last[0]).abs() + (p[1] - last[1]).abs() + (p[2] - last[2]).abs();
            if d < 1e-9 {
                return;
            }
        }
        pts.push(p);
    };

    for k in 0..teeth {
        let theta = tau * f64::from(k) / z;
        // Root arc from the previous tooth's + flank to this tooth's − flank.
        let a0 = theta - tau / z + psi_root;
        let a1 = theta - psi_root;
        for i in 0..=N_ROOT_ARC {
            let t = i as f64 / N_ROOT_ARC as f64;
            push(at(rf, a0 + (a1 - a0) * t));
        }
        // − flank, root → tip.
        if rf < rb {
            push(at(rb, theta - psi_root));
            for i in 1..=N_INV {
                let rho = rb + (ra - rb) * i as f64 / N_INV as f64;
                push(at(rho, theta - involute_half_angle(z, rb, inv_p, rho)));
            }
        } else {
            for i in 1..=N_INV {
                let rho = rf + (ra - rf) * i as f64 / N_INV as f64;
                push(at(rho, theta - involute_half_angle(z, rb, inv_p, rho)));
            }
        }
        // Tip arc, − tip angle → + tip angle.
        for i in 1..N_TIP_ARC {
            let t = i as f64 / N_TIP_ARC as f64;
            push(at(ra, theta - psi_tip + 2.0 * psi_tip * t));
        }
        // + flank, tip → root.
        if rf < rb {
            for i in 1..=N_INV {
                let rho = ra - (ra - rb) * i as f64 / N_INV as f64;
                push(at(rho, theta + involute_half_angle(z, rb, inv_p, rho)));
            }
            push(at(rf, theta + psi_root));
        } else {
            for i in 1..=N_INV {
                let rho = ra - (ra - rf) * i as f64 / N_INV as f64;
                push(at(rho, theta + involute_half_angle(z, rb, inv_p, rho)));
            }
        }
    }

    let mut edges: Vec<ProfileEdge> = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let d = (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs();
        if d > 1e-9 {
            edges.push(ProfileEdge::Line { a, b });
        }
    }
    let mut loops = vec![edges];
    if let Some(bore) = bore_radius {
        loops.push(vec![ProfileEdge::Arc {
            frame: Frame::about(center, n),
            r: bore,
            span: None,
        }]);
    }
    Profile {
        origin: center,
        normal: n,
        loops,
        names: Vec::new(),
    }
}

/// A demo recipe: a mounting plate with four M9 clearance holes, a central
/// boss and a through bore. Serves as `mechanical3d create --example`.
pub fn example_recipe() -> String {
    let v: serde_json::Value = serde_json::json!({
        "name": "mounting_plate",
        "unit": "mm",
        "density_g_cm3": 7.85,
        "solid": {
            "op": "cut",
            "a": {
                "op": "union",
                "a": {
                    "op": "box",
                    "min": [0, 0, 0],
                    "max": [100, 60, 12]
                },
                "b": {
                    "op": "cylinder",
                    "base": [50, 30, 12],
                    "axis": [0, 0, 1],
                    "radius": 18,
                    "height": 10
                }
            },
            "b": {
                "op": "union",
                "a": {
                    "op": "cylinder",
                    "base": [50, 30, -1],
                    "axis": [0, 0, 1],
                    "radius": 8,
                    "height": 40
                },
                "b": {
                    "op": "union",
                    "a": {
                        "op": "cylinder",
                        "base": [12, 12, -1],
                        "axis": [0, 0, 1],
                        "radius": 4.5,
                        "height": 30
                    },
                    "b": {
                        "op": "union",
                        "a": {
                            "op": "cylinder",
                            "base": [88, 12, -1],
                            "axis": [0, 0, 1],
                            "radius": 4.5,
                            "height": 30
                        },
                        "b": {
                            "op": "union",
                            "a": {
                                "op": "cylinder",
                                "base": [12, 48, -1],
                                "axis": [0, 0, 1],
                                "radius": 4.5,
                                "height": 30
                            },
                            "b": {
                                "op": "cylinder",
                                "base": [88, 48, -1],
                                "axis": [0, 0, 1],
                                "radius": 4.5,
                                "height": 30
                            }
                        }
                    }
                }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

/// JSON Schema–style description of the recipe language (returned by the MCP
/// `get_recipe_schema` tool and `mechanical3d recipe schema`).
pub fn recipe_schema() -> serde_json::Value {
    serde_json::json!({
        "title": "Mechanical 3D Modeling recipe v0.2",
        "description": "A JSON CSG/feature tree. Units are millimetres. Every node is an object with an \"op\" tag. Booleans take nested nodes in \"a\" and \"b\"; \"cut\" subtracts \"b\" from \"a\".",
        "top_level": {
            "name": "optional part name",
            "unit": "must be \"mm\"",
            "density_g_cm3": "optional density for mass output (e.g. 7.85 steel, 2.70 aluminium)",
            "solid": "root node (required)"
        },
        "nodes": {
            "box": {"min": "[x,y,z]", "max": "[x,y,z]"},
            "cylinder": {"base": "[x,y,z]", "axis": "[x,y,z]", "radius": "> 0", "height": "> 0"},
            "cone": {"base": "[x,y,z]", "axis": "[x,y,z]", "r0": ">= 0", "r1": ">= 0", "height": "> 0"},
            "sphere": {"center": "[x,y,z]", "radius": "> 0"},
            "torus": {"center": "[x,y,z]", "axis": "[x,y,z]", "major_radius": "> minor_radius", "minor_radius": "> 0"},
            "square_prism": {"origin": "[x,y,z]", "normal": "[x,y,z]", "half": "> 0", "height": "> 0"},
            "gear": {"center": "[x,y,z]", "axis": "[x,y,z]", "module": "> 0 (pitch diameter = module * teeth)", "teeth": "5..400", "thickness": "> 0", "pressure_angle_deg": "14..35, default 20", "bore_radius": "optional central bore, < root radius"},
            "union | cut | intersect": {"a": "node", "b": "node"},
            "round": {"solid": "node", "edges": "\"all\" or [edge indices]", "radius": "> 0"},
            "translate": {"solid": "node", "by": "[dx,dy,dz]"},
            "rotate": {"solid": "node", "origin": "[x,y,z]", "axis": "[x,y,z]", "angle_deg": "degrees"},
            "pattern_linear": {"solid": "node", "count": "2..500", "offset": "[dx,dy,dz] per copy"},
            "pattern_polar": {"solid": "node", "center": "[x,y,z]", "axis": "[x,y,z]", "count": "2..500", "total_angle_deg": "(0, 360], default 360 (full circle: step = total/count; partial sweep: step = total/(count-1))"}
        },
        "example": serde_json::from_str::<serde_json::Value>(&example_recipe()).unwrap_or(serde_json::Value::Null)
    })
}

/// Unused helper kept for callers that just need default mesh write options.
pub fn default_mesh_write_options() -> MeshWriteOptions {
    MeshWriteOptions::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume_of(recipe_json: &str) -> CreateOut {
        let recipe = parse_recipe(recipe_json).expect("valid recipe");
        create_from_recipe(&recipe, &CreateTargets::new()).expect("build recipe")
    }

    #[test]
    fn pattern_linear_repeats_and_translates() {
        let out = volume_of(
            r#"{
              "name": "strip",
              "solid": {
                "op": "pattern_linear",
                "solid": {"op": "box", "min": [0,0,0], "max": [10,10,10]},
                "count": 3,
                "offset": [20, 0, 0]
              }
            }"#,
        );
        assert!(
            (out.volume_mm3 - 3000.0).abs() < 1e-3,
            "volume {}",
            out.volume_mm3
        );
        let bbox = out.bbox_mm.expect("bbox");
        assert!((bbox[0][0] - 0.0).abs() < 1e-6);
        assert!((bbox[1][0] - 50.0).abs() < 1e-6, "xmax {}", bbox[1][0]);
    }

    #[test]
    fn pattern_polar_full_turn_spaces_copies_evenly() {
        let out = volume_of(
            r#"{
              "name": "bolt_circle",
              "solid": {
                "op": "pattern_polar",
                "solid": {"op": "cylinder", "base": [20,0,0], "axis": [0,0,1], "radius": 2, "height": 3},
                "center": [0,0,0],
                "axis": [0,0,1],
                "count": 4
              }
            }"#,
        );
        let expected = 4.0 * std::f64::consts::PI * 4.0 * 3.0;
        let err = (out.volume_mm3 - expected).abs() / expected;
        assert!(err < 1e-5, "volume {} expected {expected}", out.volume_mm3);
        let bbox = out.bbox_mm.expect("bbox");
        assert!((bbox[1][0] - 22.0).abs() < 1e-4);
        assert!((bbox[1][1] - 22.0).abs() < 1e-4);
    }

    #[test]
    fn pattern_polar_partial_sweep_includes_endpoints() {
        let out = volume_of(
            r#"{
              "name": "arc",
              "solid": {
                "op": "pattern_polar",
                "solid": {"op": "box", "min": [10,-1,0], "max": [12,1,2]},
                "center": [0,0,0],
                "axis": [0,0,1],
                "count": 3,
                "total_angle_deg": 90
              }
            }"#,
        );
        // Copies at 0°, 45° and 90°: 3 disjoint 2×2×2 boxes.
        assert!(
            (out.volume_mm3 - 24.0).abs() < 1e-3,
            "volume {}",
            out.volume_mm3
        );
        let bbox = out.bbox_mm.expect("bbox");
        assert!((bbox[1][0] - 12.0).abs() < 1e-5);
        assert!((bbox[1][1] - 12.0).abs() < 1e-5);
    }

    #[test]
    fn pattern_validation_rejects_bad_counts() {
        let bad = r#"{
          "solid": {
            "op": "pattern_linear",
            "solid": {"op": "box", "min": [0,0,0], "max": [1,1,1]},
            "count": 1,
            "offset": [2, 0, 0]
          }
        }"#;
        assert!(parse_recipe(bad).is_err());
    }
}
