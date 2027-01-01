//! Readers and writers for triangle mesh formats: STL, OBJ, PLY (ASCII) and 3MF.

use crate::format::FileFormat;
use crate::mesh::Mesh;
use anyhow::{anyhow, bail, Context, Result};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;

/// Options for writing mesh files.
#[derive(Debug, Clone, Copy, Default)]
pub struct MeshWriteOptions {
    /// ASCII STL (binary STL is the default); ignored by other formats.
    pub ascii: bool,
}

/// Reads a triangle mesh, dispatching on `format`.
pub fn read_mesh_as(path: &Path, format: FileFormat) -> Result<Mesh> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let mut mesh = match format {
        FileFormat::Stl => read_stl(&bytes)?,
        FileFormat::Obj => read_obj(&bytes)?,
        FileFormat::Ply => read_ply(&bytes)?,
        FileFormat::ThreeMf => read_3mf(&bytes)?,
        other => bail!("{other} is not a mesh format"),
    };
    if mesh.name.is_empty() {
        mesh.name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("mesh")
            .to_string();
    }
    Ok(mesh)
}

/// Reject meshes that would serialize invalid geometry (NaN/Inf coordinates
/// or triangle indices outside the vertex array) instead of writing zeroed or
/// non-finite data into an exchange file.
fn validate_mesh_for_write(mesh: &Mesh) -> Result<()> {
    for (i, v) in mesh.vertices.iter().enumerate() {
        if !v.iter().all(|x| x.is_finite()) {
            bail!("mesh vertex {i} has a non-finite coordinate");
        }
    }
    let vertex_count = mesh.vertices.len();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for &ix in t {
            if ix as usize >= vertex_count {
                bail!("mesh triangle {i} index {ix} out of range ({vertex_count} vertices)");
            }
        }
    }
    Ok(())
}

/// Writes a triangle mesh, dispatching on `format`.
pub fn write_mesh_as(
    path: &Path,
    format: FileFormat,
    mesh: &Mesh,
    opts: &MeshWriteOptions,
) -> Result<()> {
    validate_mesh_for_write(mesh)?;
    if format == FileFormat::Stl && !opts.ascii {
        for (i, v) in mesh.vertices.iter().enumerate() {
            if v.iter().any(|x| !(*x as f32).is_finite()) {
                bail!("mesh vertex {i} exceeds the finite f32 range required by binary STL");
            }
        }
    }
    let bytes = match format {
        FileFormat::Stl => write_stl(mesh, opts.ascii),
        FileFormat::Obj => write_obj(mesh),
        FileFormat::Ply => write_ply(mesh),
        FileFormat::ThreeMf => write_3mf(mesh)?,
        other => bail!("{other} is not a mesh format"),
    };
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// STL
// ---------------------------------------------------------------------------

/// Parses binary or ASCII STL.
pub fn read_stl(bytes: &[u8]) -> Result<Mesh> {
    if is_ascii_stl(bytes) {
        read_stl_ascii(bytes)
    } else {
        read_stl_binary(bytes)
    }
}

fn is_ascii_stl(bytes: &[u8]) -> bool {
    // A binary STL's byte length is exactly 84 + 50 * count.
    if bytes.len() >= 84 {
        let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if 84usize.saturating_add(50usize.saturating_mul(n)) == bytes.len() {
            return false;
        }
    }
    let head = &bytes[..bytes.len().min(512)];
    // Lossy decoding is safe here: a 512-byte prefix can cut a multi-byte
    // UTF-8 character in an ASCII STL header, which used to misclassify it as
    // binary.
    let head_text = String::from_utf8_lossy(head);
    if !head_text.trim_start().starts_with("solid") {
        return false;
    }
    head_text.contains("facet")
        || std::str::from_utf8(bytes)
            .map(|t| t.contains("facet"))
            .unwrap_or(false)
}

fn read_stl_binary(bytes: &[u8]) -> Result<Mesh> {
    if bytes.len() < 84 {
        bail!("STL: file too short for binary STL ({} bytes)", bytes.len());
    }
    let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
    let need = 84usize
        .checked_add(
            50usize
                .checked_mul(count)
                .ok_or_else(|| anyhow!("STL: triangle count overflow"))?,
        )
        .ok_or_else(|| anyhow!("STL: triangle count overflow"))?;
    if bytes.len() < need {
        bail!(
            "STL: truncated binary STL (declared {count} triangles, need {need} bytes, got {})",
            bytes.len()
        );
    }
    let mut dedup: HashMap<[u32; 3], u32> = HashMap::with_capacity(count / 2);
    let mut vertices: Vec<[f64; 3]> = Vec::with_capacity(count / 2);
    let mut triangles: Vec<[u32; 3]> = Vec::with_capacity(count);
    let push = |p: [f32; 3], dedup: &mut HashMap<[u32; 3], u32>, vertices: &mut Vec<[f64; 3]>| {
        let key = [f32_key(p[0]), f32_key(p[1]), f32_key(p[2])];
        *dedup.entry(key).or_insert_with(|| {
            vertices.push([p[0] as f64, p[1] as f64, p[2] as f64]);
            (vertices.len() - 1) as u32
        })
    };
    for i in 0..count {
        let off = 84 + i * 50;
        // 12 bytes normal are skipped.
        let f = |k: usize| -> f32 {
            let o = off + 12 + k * 4;
            f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        let a_pt = [f(0), f(1), f(2)];
        let b_pt = [f(3), f(4), f(5)];
        let c_pt = [f(6), f(7), f(8)];
        if [a_pt, b_pt, c_pt].iter().flatten().any(|x| !x.is_finite()) {
            bail!("STL: non-finite vertex coordinate in binary STL");
        }
        let a = push(a_pt, &mut dedup, &mut vertices);
        let b = push(b_pt, &mut dedup, &mut vertices);
        let c = push(c_pt, &mut dedup, &mut vertices);
        triangles.push([a, b, c]);
    }
    Ok(Mesh {
        name: String::new(),
        vertices,
        triangles,
    })
}

/// Canonical bit key for vertex welding: `+0.0` and `-0.0` are the same
/// point, so they must not split a vertex into duplicate boundary edges.
fn f32_key(v: f32) -> u32 {
    if v == 0.0 {
        0
    } else {
        v.to_bits()
    }
}

fn f64_key(v: f64) -> u64 {
    if v == 0.0 {
        0
    } else {
        v.to_bits()
    }
}

fn read_stl_ascii(bytes: &[u8]) -> Result<Mesh> {
    let text = std::str::from_utf8(bytes).context("STL: ASCII STL is not valid UTF-8")?;
    let mut dedup: HashMap<[u64; 3], u32> = HashMap::new();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut corner: Vec<u32> = Vec::with_capacity(3);
    let mut name = String::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match it.next() {
            Some("solid") => {
                if name.is_empty() {
                    name = it.collect::<Vec<_>>().join(" ");
                }
            }
            Some("vertex") => {
                let mut c = [0.0_f64; 3];
                for slot in c.iter_mut() {
                    let tok = it
                        .next()
                        .ok_or_else(|| anyhow!("STL: vertex with fewer than 3 coordinates"))?;
                    let value: f64 = tok.parse().context("STL: invalid vertex coordinate")?;
                    if !value.is_finite() {
                        bail!("STL: non-finite vertex coordinate {tok}");
                    }
                    *slot = value;
                }
                let key = [f64_key(c[0]), f64_key(c[1]), f64_key(c[2])];
                let idx = *dedup.entry(key).or_insert_with(|| {
                    vertices.push(c);
                    (vertices.len() - 1) as u32
                });
                corner.push(idx);
            }
            Some("endfacet") | Some("endloop") => {
                if corner.len() == 3 {
                    triangles.push([corner[0], corner[1], corner[2]]);
                }
                corner.clear();
            }
            _ => {}
        }
    }
    if triangles.is_empty() {
        bail!("STL: no triangles found in ASCII STL");
    }
    Ok(Mesh {
        name: name.trim().to_string(),
        vertices,
        triangles,
    })
}

/// Writes an STL file (binary by default, ASCII when `ascii` is true).
pub fn write_stl(mesh: &Mesh, ascii: bool) -> Vec<u8> {
    if ascii {
        use std::fmt::Write as _;
        let mut s = String::with_capacity(64 + mesh.triangles.len() * 160);
        let name = if mesh.name.is_empty() {
            "model"
        } else {
            &mesh.name
        };
        let _ = writeln!(s, "solid {name}");
        for t in &mesh.triangles {
            let [a, b, c] = pick(mesh, t);
            let n = normal(a, b, c);
            let _ = writeln!(s, "  facet normal {:.6e} {:.6e} {:.6e}", n[0], n[1], n[2]);
            s.push_str("    outer loop\n");
            for p in [a, b, c] {
                let _ = writeln!(s, "      vertex {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
            }
            s.push_str("    endloop\n  endfacet\n");
        }
        let _ = writeln!(s, "endsolid {name}");
        return s.into_bytes();
    }
    let mut out = Vec::with_capacity(84 + mesh.triangles.len() * 50);
    let mut header = [0u8; 80];
    let tag = b"Mechanical 3D Modeling binary STL";
    header[..tag.len()].copy_from_slice(tag);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(mesh.triangles.len() as u32).to_le_bytes());
    for t in &mesh.triangles {
        let [a, b, c] = pick(mesh, t);
        let n = normal(a, b, c);
        for v in [n, a, b, c] {
            for x in v {
                out.extend_from_slice(&(x as f32).to_le_bytes());
            }
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
    out
}

fn pick(mesh: &Mesh, t: &[u32; 3]) -> [[f64; 3]; 3] {
    let g = |i: u32| mesh.vertices.get(i as usize).copied().unwrap_or([0.0; 3]);
    [g(t[0]), g(t[1]), g(t[2])]
}

fn normal(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    // Scale both edge vectors before the cross product so huge or tiny
    // finite coordinates neither overflow nor underflow the normal to NaN/0.
    let scale = u
        .iter()
        .chain(v.iter())
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    if !scale.is_finite() || scale == 0.0 {
        return [0.0; 3];
    }
    let u = [u[0] / scale, u[1] / scale, u[2] / scale];
    let v = [v[0] / scale, v[1] / scale, v[2] / scale];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len.is_finite() && len > 0.0 {
        [n[0] / len, n[1] / len, n[2] / len]
    } else {
        [0.0; 3]
    }
}

// ---------------------------------------------------------------------------
// OBJ
// ---------------------------------------------------------------------------

pub fn read_obj(bytes: &[u8]) -> Result<Mesh> {
    let text = std::str::from_utf8(bytes).context("OBJ: file is not valid UTF-8")?;
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut name = String::new();
    for (ln, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let mut c = [0.0_f64; 3];
                for slot in c.iter_mut() {
                    let Some(tok) = it.next() else {
                        bail!("OBJ line {}: vertex needs 3 coordinates", ln + 1);
                    };
                    let value: f64 = tok.parse().with_context(|| {
                        format!("OBJ line {}: invalid vertex coordinate {tok}", ln + 1)
                    })?;
                    if !value.is_finite() {
                        bail!("OBJ line {}: non-finite vertex coordinate {tok}", ln + 1);
                    }
                    *slot = value;
                }
                vertices.push(c);
            }
            Some("f") => {
                let mut face: Vec<u32> = Vec::new();
                for tok in it {
                    let idx_s = tok.split('/').next().unwrap_or("");
                    let raw: i64 = idx_s
                        .parse()
                        .with_context(|| format!("OBJ line {}: bad face index {tok}", ln + 1))?;
                    let idx = if raw > 0 {
                        raw - 1
                    } else if raw < 0 {
                        vertices.len() as i64 + raw
                    } else {
                        bail!("OBJ line {}: face index 0 is invalid", ln + 1);
                    };
                    if idx < 0 || idx >= vertices.len() as i64 {
                        bail!("OBJ line {}: face index out of range", ln + 1);
                    }
                    face.push(idx as u32);
                }
                if face.len() < 3 {
                    bail!(
                        "OBJ line {}: face needs at least 3 vertices, got {}",
                        ln + 1,
                        face.len()
                    );
                }
                // fan triangulation of convex polygons
                for k in 1..face.len() - 1 {
                    triangles.push([face[0], face[k], face[k + 1]]);
                }
            }
            Some("o") | Some("g") if name.is_empty() => {
                name = it.collect::<Vec<_>>().join(" ");
            }
            _ => {}
        }
    }
    if triangles.is_empty() {
        bail!("OBJ: no faces found");
    }
    Ok(Mesh {
        name,
        vertices,
        triangles,
    })
}

pub fn write_obj(mesh: &Mesh) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(64 + mesh.vertices.len() * 36 + mesh.triangles.len() * 20);
    s.push_str("# generated by Mechanical 3D Modeling (mechanical3d-cad)\n");
    let _ = writeln!(
        s,
        "o {}",
        if mesh.name.is_empty() {
            "model"
        } else {
            &mesh.name
        }
    );
    for v in &mesh.vertices {
        let _ = writeln!(s, "v {:.6} {:.6} {:.6}", v[0], v[1], v[2]);
    }
    for t in &mesh.triangles {
        let _ = writeln!(s, "f {} {} {}", t[0] + 1, t[1] + 1, t[2] + 1);
    }
    s.into_bytes()
}

// ---------------------------------------------------------------------------
// PLY (ASCII subset)
// ---------------------------------------------------------------------------

pub fn read_ply(bytes: &[u8]) -> Result<Mesh> {
    let text = std::str::from_utf8(bytes).context("PLY: file is not valid UTF-8")?;
    let mut lines = text.lines();
    let magic = lines.next().map(str::trim).unwrap_or("");
    if magic != "ply" {
        bail!("PLY: missing `ply` magic header (got {magic:?})");
    }
    let mut vertex_count = 0usize;
    let mut face_count = 0usize;
    let mut saw_format = false;
    let mut saw_end = false;
    for line in &mut lines {
        let t = line.trim();
        if t == "end_header" {
            saw_end = true;
            break;
        }
        let mut it = t.split_whitespace();
        match it.next() {
            Some("format") => {
                saw_format = true;
                if it.next() != Some("ascii") {
                    bail!("PLY: only ASCII PLY is supported by mechanical3d-core (use `convert` for binary PLY)");
                }
            }
            Some("element") => {
                let kind = it.next().unwrap_or("");
                let Some(count_tok) = it.next() else {
                    bail!("PLY: element {kind} is missing a count");
                };
                let n: usize = count_tok.parse().with_context(|| {
                    format!("PLY: element {kind} has invalid count {count_tok}")
                })?;
                if kind == "vertex" {
                    vertex_count = n;
                } else if kind == "face" {
                    face_count = n;
                }
            }
            _ => {}
        }
    }
    if !saw_format {
        bail!("PLY: missing format declaration");
    }
    if !saw_end {
        bail!("PLY: missing end_header");
    }
    // Do not trust header counts for preallocation: a malformed file can
    // declare billions of elements in a few bytes.
    let mut vertices = Vec::with_capacity(vertex_count.min(4096));
    for vi in 0..vertex_count {
        let Some(line) = lines.next() else {
            bail!("PLY: truncated vertex data: expected {vertex_count} vertices, got {vi}");
        };
        let mut it = line.split_whitespace();
        let mut c = [0.0_f64; 3];
        for slot in c.iter_mut() {
            let tok = it
                .next()
                .ok_or_else(|| anyhow!("PLY: vertex {} has fewer than 3 coordinates", vi + 1))?;
            let value: f64 = tok
                .parse()
                .with_context(|| format!("PLY: invalid vertex {} coordinate {tok}", vi + 1))?;
            if !value.is_finite() {
                bail!("PLY: non-finite vertex {} coordinate {tok}", vi + 1);
            }
            *slot = value;
        }
        vertices.push(c);
    }
    let mut triangles = Vec::with_capacity(face_count.min(4096));
    for fi in 0..face_count {
        let Some(line) = lines.next() else {
            bail!("PLY: truncated face data: expected {face_count} faces, got {fi}");
        };
        let mut it = line.split_whitespace();
        let Some(count_tok) = it.next() else {
            bail!("PLY: face {} is empty", fi + 1);
        };
        let n: usize = count_tok.parse().with_context(|| {
            format!("PLY: face {} has invalid vertex count {count_tok}", fi + 1)
        })?;
        let mut idx: Vec<u32> = Vec::with_capacity(n.min(16));
        for _ in 0..n {
            let tok = it.next().ok_or_else(|| {
                anyhow!(
                    "PLY: face {} lists fewer indices than its count {}",
                    fi + 1,
                    n
                )
            })?;
            let raw: i64 = tok
                .parse()
                .with_context(|| format!("PLY: face {} has invalid index {tok}", fi + 1))?;
            if raw < 0 || raw as usize >= vertices.len() {
                bail!(
                    "PLY: face {} index {} out of range ({} vertices)",
                    fi + 1,
                    raw,
                    vertices.len()
                );
            }
            idx.push(raw as u32);
        }
        if idx.len() >= 3 {
            for k in 1..idx.len() - 1 {
                triangles.push([idx[0], idx[k], idx[k + 1]]);
            }
        }
    }
    Ok(Mesh {
        name: String::new(),
        vertices,
        triangles,
    })
}

pub fn write_ply(mesh: &Mesh) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut s = String::with_capacity(256 + mesh.vertices.len() * 36 + mesh.triangles.len() * 20);
    s.push_str("ply\nformat ascii 1.0\n");
    let _ = writeln!(
        s,
        "comment generated by Mechanical 3D Modeling {}",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(s, "element vertex {}", mesh.vertices.len());
    s.push_str("property float x\nproperty float y\nproperty float z\n");
    let _ = writeln!(s, "element face {}", mesh.triangles.len());
    s.push_str("property list uchar int vertex_indices\nend_header\n");
    for v in &mesh.vertices {
        let _ = writeln!(s, "{:.6} {:.6} {:.6}", v[0], v[1], v[2]);
    }
    for t in &mesh.triangles {
        let _ = writeln!(s, "3 {} {} {}", t[0], t[1], t[2]);
    }
    s.into_bytes()
}

// ---------------------------------------------------------------------------
// 3MF
// ---------------------------------------------------------------------------

const MODEL_PATH: &str = "3D/3dmodel.model";

pub fn read_3mf(bytes: &[u8]) -> Result<Mesh> {
    let cursor = std::io::Cursor::new(bytes);
    let mut zip = zip::ZipArchive::new(cursor).context("3MF: not a valid ZIP archive")?;
    // Prefer the canonical model part; fall back to any *.model entry.
    let mut model_name = None;
    for i in 0..zip.len() {
        let name = zip.by_index(i)?.name().to_string();
        if name == MODEL_PATH {
            model_name = Some(name);
            break;
        }
        if model_name.is_none() && name.to_ascii_lowercase().ends_with(".model") {
            model_name = Some(name);
        }
    }
    let model_name = model_name.ok_or_else(|| anyhow!("3MF: no 3D model part found in archive"))?;
    let mut xml = String::new();
    zip.by_name(&model_name)?
        .read_to_string(&mut xml)
        .context("3MF: model part is not UTF-8")?;
    parse_3mf_xml(&xml)
}

fn parse_3mf_xml(xml: &str) -> Result<Mesh> {
    let doc = roxmltree::Document::parse(xml).context("3MF: invalid XML")?;
    let root = doc.root_element();
    let unit = root.attribute("unit").unwrap_or("millimeter");
    let scale: f64 = match unit {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        _ => 1.0,
    };
    let mut objects: HashMap<String, roxmltree::Node<'_, '_>> = HashMap::new();
    let mut object_order: Vec<String> = Vec::new();
    if let Some(resources) = root.children().find(|n| n.has_tag_name("resources")) {
        for obj in resources.children().filter(|n| n.has_tag_name("object")) {
            if let Some(id) = obj.attribute("id") {
                let id = id.to_string();
                if !objects.contains_key(&id) {
                    object_order.push(id.clone());
                }
                objects.insert(id, obj);
            }
        }
    }
    let mut out = Mesh::default();
    if let Some(build) = root.children().find(|n| n.has_tag_name("build")) {
        for item in build.children().filter(|n| n.has_tag_name("item")) {
            let Some(id) = item.attribute("objectid") else {
                continue;
            };
            let transform = item
                .attribute("transform")
                .map(parse_transform)
                .transpose()?;
            collect_object(id, transform, &objects, scale, &mut out, 0)?;
        }
    }
    if out.triangles.is_empty() {
        // No build items: fall back to the first object in document order
        // (HashMap iteration order is randomized and made this non-deterministic).
        let mut last_err = None;
        for id in &object_order {
            let Some(obj) = objects.get(id) else {
                continue;
            };
            if obj.attribute("type") == Some("other") {
                continue;
            }
            let mut candidate = Mesh::default();
            match collect_object(id, None, &objects, scale, &mut candidate, 0) {
                Ok(()) if !candidate.triangles.is_empty() => {
                    out = candidate;
                    break;
                }
                Ok(()) => {}
                Err(err) => last_err = Some(err),
            }
        }
        if out.triangles.is_empty() {
            if let Some(err) = last_err {
                return Err(err);
            }
        }
    }
    if out.triangles.is_empty() {
        bail!("3MF: no triangles found");
    }
    Ok(out)
}

fn collect_object(
    id: &str,
    transform: Option<[[f64; 3]; 4]>,
    objects: &HashMap<String, roxmltree::Node<'_, '_>>,
    scale: f64,
    out: &mut Mesh,
    depth: usize,
) -> Result<()> {
    if depth > 32 {
        bail!("3MF: component nesting too deep");
    }
    let obj = objects
        .get(id)
        .ok_or_else(|| anyhow!("3MF: object id {id} not found"))?;
    let local = obj
        .attribute("transform")
        .map(parse_transform)
        .transpose()?;
    let combined = compose(transform, local);

    if let Some(mesh) = obj.children().find(|n| n.has_tag_name("mesh")) {
        let mut local_v: Vec<[f64; 3]> = Vec::new();
        if let Some(verts) = mesh.children().find(|n| n.has_tag_name("vertices")) {
            for v in verts.children().filter(|n| n.has_tag_name("vertex")) {
                let x = attr_f64(v, "x")?;
                let y = attr_f64(v, "y")?;
                let z = attr_f64(v, "z")?;
                local_v.push([x, y, z]);
            }
        }
        let local_count = local_v.len();
        let base = u32::try_from(out.vertices.len())
            .map_err(|_| anyhow!("3MF: vertex count exceeds u32::MAX"))?;
        for p in &local_v {
            let scaled = [p[0] * scale, p[1] * scale, p[2] * scale];
            let q = match combined {
                Some(m) => apply(m, scaled),
                None => scaled,
            };
            if !q.iter().all(|x| x.is_finite()) {
                bail!("3MF: transformed vertex has a non-finite coordinate");
            }
            out.vertices.push(q);
        }
        if let Some(tris) = mesh.children().find(|n| n.has_tag_name("triangles")) {
            for t in tris.children().filter(|n| n.has_tag_name("triangle")) {
                let a = triangle_index(t, "v1", local_count)?;
                let b = triangle_index(t, "v2", local_count)?;
                let c = triangle_index(t, "v3", local_count)?;
                let add = |ix: u32| -> Result<u32> {
                    base.checked_add(ix)
                        .ok_or_else(|| anyhow!("3MF: triangle vertex index overflow"))
                };
                out.triangles.push([add(a)?, add(b)?, add(c)?]);
            }
        }
    }
    if let Some(comps) = obj.children().find(|n| n.has_tag_name("components")) {
        for comp in comps.children().filter(|n| n.has_tag_name("component")) {
            let cid = comp
                .attribute("objectid")
                .ok_or_else(|| anyhow!("3MF: component missing objectid"))?;
            let ct = comp
                .attribute("transform")
                .map(parse_transform)
                .transpose()?;
            collect_object(cid, compose(combined, ct), objects, scale, out, depth + 1)?;
        }
    }
    Ok(())
}

fn attr_f64(node: roxmltree::Node<'_, '_>, name: &str) -> Result<f64> {
    let raw = node
        .attribute(name)
        .ok_or_else(|| anyhow!("3MF: vertex missing {name}"))?;
    let value: f64 = raw
        .parse()
        .with_context(|| format!("3MF: invalid {name}"))?;
    if !value.is_finite() {
        bail!("3MF: non-finite vertex {name}");
    }
    Ok(value)
}

fn triangle_index(node: roxmltree::Node<'_, '_>, attr: &str, local_count: usize) -> Result<u32> {
    let raw = node
        .attribute(attr)
        .ok_or_else(|| anyhow!("3MF: triangle missing {attr}"))?;
    let idx: u32 = raw
        .parse()
        .with_context(|| format!("3MF: invalid {attr} index {raw}"))?;
    if idx as usize >= local_count {
        bail!(
            "3MF: triangle {attr}={idx} out of range ({} vertices)",
            local_count
        );
    }
    Ok(idx)
}

/// 3MF transform: 12 numbers `m00 m01 m02 m10 m11 m12 m20 m21 m22 m30 m31 m32`,
/// stored as a 4x3 row-major matrix where the last row is the translation.
fn parse_transform(s: &str) -> Result<[[f64; 3]; 4]> {
    let nums: Vec<f64> = s
        .split_whitespace()
        .map(|x| x.parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .context("3MF: invalid transform")?;
    if nums.len() != 12 {
        bail!("3MF: transform needs 12 numbers, got {}", nums.len());
    }
    if nums.iter().any(|x| !x.is_finite()) {
        bail!("3MF: transform contains non-finite values");
    }
    Ok([
        [nums[0], nums[1], nums[2]],
        [nums[3], nums[4], nums[5]],
        [nums[6], nums[7], nums[8]],
        [nums[9], nums[10], nums[11]],
    ])
}

fn compose(parent: Option<[[f64; 3]; 4]>, local: Option<[[f64; 3]; 4]>) -> Option<[[f64; 3]; 4]> {
    match (parent, local) {
        (None, None) => None,
        (Some(p), None) => Some(p),
        (None, Some(l)) => Some(l),
        (Some(p), Some(l)) => Some(mul(l, p)),
    }
}

/// Matrix product `first · second`: apply `first`, then `second`
/// (row-vector convention, translation in the last row).
fn mul(first: [[f64; 3]; 4], second: [[f64; 3]; 4]) -> [[f64; 3]; 4] {
    let mut r = [[0.0_f64; 3]; 4];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = (0..3).map(|k| first[i][k] * second[k][j]).sum();
        }
    }
    for j in 0..3 {
        r[3][j] = (0..3).map(|k| first[3][k] * second[k][j]).sum::<f64>() + second[3][j];
    }
    r
}

fn apply(m: [[f64; 3]; 4], p: [f64; 3]) -> [f64; 3] {
    [
        p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0] + m[3][0],
        p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1] + m[3][1],
        p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2] + m[3][2],
    ]
}

pub fn write_3mf(mesh: &Mesh) -> Result<Vec<u8>> {
    validate_mesh_for_write(mesh)?;
    use std::fmt::Write as _;
    let name = xml_escape(if mesh.name.is_empty() {
        "model"
    } else {
        &mesh.name
    });
    let mut model = String::new();
    model.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    model.push_str("<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n");
    let _ = writeln!(model, " <metadata name=\"Title\">{name}</metadata>");
    let _ = write!(model, " <resources>\n  <object id=\"1\" type=\"model\" name=\"{name}\">\n   <mesh>\n    <vertices>\n");
    for v in &mesh.vertices {
        let _ = writeln!(
            model,
            "     <vertex x=\"{:.6}\" y=\"{:.6}\" z=\"{:.6}\" />",
            v[0], v[1], v[2]
        );
    }
    model.push_str("    </vertices>\n    <triangles>\n");
    for t in &mesh.triangles {
        let _ = writeln!(
            model,
            "     <triangle v1=\"{}\" v2=\"{}\" v3=\"{}\" />",
            t[0], t[1], t[2]
        );
    }
    model.push_str("    </triangles>\n   </mesh>\n  </object>\n </resources>\n <build>\n  <item objectid=\"1\" />\n </build>\n</model>\n");

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\" />\n <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\" />\n</Types>\n";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\" />\n</Relationships>\n";

    let cursor = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(cursor);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("[Content_Types].xml", opts)?;
    zip.write_all(content_types.as_bytes())?;
    zip.start_file("_rels/.rels", opts)?;
    zip.write_all(rels.as_bytes())?;
    zip.start_file(MODEL_PATH, opts)?;
    zip.write_all(model.as_bytes())?;
    let cursor = zip.finish()?;
    Ok(cursor.into_inner())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Mesh;

    fn cube() -> Mesh {
        let mut m = Mesh::new();
        m.name = "cube".into();
        m.vertices = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ];
        m.triangles = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        m
    }

    #[test]
    fn stl_roundtrip_binary_and_ascii() {
        let m = cube();
        for ascii in [false, true] {
            let bytes = write_stl(&m, ascii);
            let r = read_stl(&bytes).unwrap();
            assert_eq!(r.triangles.len(), 12);
            assert!((r.volume() - 1000.0).abs() < 1e-3);
            assert!(r.watertight().closed);
        }
    }

    #[test]
    fn ascii_stl_with_multibyte_header_beyond_512_bytes() {
        let name = "模型".repeat(100);
        let text = format!(
            "solid {name}\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid {name}\n"
        );
        let bytes = text.as_bytes();
        assert!(
            std::str::from_utf8(&bytes[..512]).is_err(),
            "test must cut a UTF-8 char at byte 512"
        );
        let mesh = read_stl(bytes).unwrap();
        assert_eq!(mesh.triangles.len(), 1);
        assert_eq!(mesh.vertices.len(), 3);
    }

    #[test]
    fn obj_roundtrip() {
        let m = cube();
        let r = read_obj(&write_obj(&m)).unwrap();
        assert_eq!(r.triangles.len(), 12);
        assert!((r.volume() - 1000.0).abs() < 1e-6);
    }

    #[test]
    fn obj_triangulates_polygon_with_negative_indices() {
        let obj = b"o quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf -4 -3 -2 -1\n";
        let m = read_obj(obj).unwrap();
        assert_eq!(m.name, "quad");
        assert_eq!(m.triangles.len(), 2);
        assert_eq!(m.triangles[0], [0, 1, 2]);
        assert_eq!(m.triangles[1], [0, 2, 3]);
    }

    #[test]
    fn obj_rejects_non_numeric_vertex_coordinates() {
        let obj = b"v 1.0 nope 2.0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 2 3 4\n";
        let err = read_obj(obj).unwrap_err().to_string();
        assert!(err.contains("invalid vertex coordinate"), "{err}");
    }

    #[test]
    fn ply_rejects_negative_and_out_of_range_face_indices() {
        let header = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
        let mut negative = header.to_vec();
        negative.extend_from_slice(b"0 0 0\n1 0 0\n0 1 0\n3 0 1 -2\n");
        let err = read_ply(&negative).unwrap_err().to_string();
        assert!(err.contains("out of range"), "{err}");
        let mut beyond = header.to_vec();
        beyond.extend_from_slice(b"0 0 0\n1 0 0\n0 1 0\n3 0 1 3\n");
        let err = read_ply(&beyond).unwrap_err().to_string();
        assert!(err.contains("out of range"), "{err}");
    }

    #[test]
    fn ply_rejects_missing_magic_or_format_header() {
        let err = read_ply(b"not-ply\nformat ascii 1.0\nend_header\n").unwrap_err();
        assert!(err.to_string().contains("magic"), "{err}");
        let err = read_ply(b"ply\nend_header\n").unwrap_err();
        assert!(err.to_string().contains("format"), "{err}");
        // A valid minimal PLY still parses.
        let ok = read_ply(b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n").unwrap();
        assert_eq!(ok.triangles.len(), 1);
    }

    #[test]
    fn obj_rejects_face_with_fewer_than_three_vertices() {
        let err = read_obj(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf 1 2\n").unwrap_err();
        assert!(err.to_string().contains("at least 3"), "{err}");
        let ok = read_obj(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nf 1 2 3 4\n").unwrap();
        assert_eq!(ok.triangles.len(), 2);
    }

    #[test]
    fn ply_roundtrip() {
        let m = cube();
        let r = read_ply(&write_ply(&m)).unwrap();
        assert_eq!(r.triangles.len(), 12);
        assert!((r.volume() - 1000.0).abs() < 1e-6);
    }

    #[test]
    fn three_mf_roundtrip() {
        let m = cube();
        let bytes = write_3mf(&m).unwrap();
        let r = read_3mf(&bytes).unwrap();
        assert_eq!(r.triangles.len(), 12);
        assert!((r.volume() - 1000.0).abs() < 1e-6);
    }

    #[test]
    fn write_rejects_out_of_range_indices_and_non_finite_vertices() {
        let path = std::env::temp_dir().join(format!(
            "mechanical3d-write-invalid-{}.stl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        let mut bad_index = cube();
        bad_index.triangles[0] = [0, 1, 99];
        let err = write_mesh_as(
            &path,
            FileFormat::Stl,
            &bad_index,
            &MeshWriteOptions::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("out of range"), "{err}");
        assert!(
            !path.exists(),
            "invalid mesh must not create the target file"
        );

        let mut bad_vertex = cube();
        bad_vertex.vertices[0][2] = f64::NAN;
        let err = write_mesh_as(
            &path,
            FileFormat::Obj,
            &bad_vertex,
            &MeshWriteOptions::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("non-finite"), "{err}");
        assert!(!path.exists());

        let err = write_3mf(&bad_index).unwrap_err().to_string();
        assert!(err.contains("out of range"), "{err}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn binary_stl_rejects_coordinates_outside_f32_range() {
        let path = std::env::temp_dir().join(format!(
            "mechanical3d-write-f32-overflow-{}.stl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let mut huge = cube();
        huge.vertices[0][0] = 1.0e300;
        let err = write_mesh_as(&path, FileFormat::Stl, &huge, &MeshWriteOptions::default())
            .unwrap_err()
            .to_string();
        assert!(err.contains("f32 range"), "{err}");
        assert!(
            !path.exists(),
            "invalid binary STL must not create target file"
        );
        // ASCII STL stores f64 and is allowed, but its facets must carry
        // finite unit normals rather than NaN from overflow.
        let mut tri = Mesh {
            name: "huge".into(),
            vertices: vec![[0.0, 0.0, 0.0], [1.0e200, 0.0, 0.0], [0.0, 1.0e200, 0.0]],
            triangles: vec![[0, 1, 2]],
        };
        let ascii = write_stl(&tri, true);
        let text = String::from_utf8(ascii.clone()).unwrap();
        assert!(
            text.contains("facet normal 0.000000e0 0.000000e0 1.000000e0"),
            "{text}"
        );
        assert!(!text.contains("NaN"), "{text}");
        let parsed = read_stl(&ascii).unwrap();
        assert_eq!(parsed.triangles.len(), 1);
        tri.vertices[1] = [1.0e-200, 0.0, 0.0];
        tri.vertices[2] = [0.0, 1.0e-200, 0.0];
        let n = normal(tri.vertices[0], tri.vertices[1], tri.vertices[2]);
        assert_eq!(n, [0.0, 0.0, 1.0]);
    }

    #[test]
    fn three_mf_rejects_non_finite_transformed_vertices() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model">
      <mesh>
        <vertices>
          <vertex x="1e308" y="0" z="0" />
          <vertex x="0" y="1" z="0" />
          <vertex x="0" y="0" z="1" />
        </vertices>
        <triangles><triangle v1="0" v2="1" v3="2" /></triangles>
      </mesh>
    </object>
  </resources>
  <build>
    <item objectid="1" transform="1e308 0 0 0 1 0 0 0 1 0 0 0" />
  </build>
</model>"#;
        let err = parse_3mf_xml(xml).unwrap_err();
        assert!(
            err.to_string().contains("non-finite"),
            "overflowing transform must be rejected: {err}"
        );
    }

    #[test]
    fn stl_welds_positive_and_negative_zero_coordinates() {
        let stl = "solid tetra
facet normal 0 0 1
outer loop
vertex 0 0 0
vertex 0 1 0
vertex 1 0 0
endloop
endfacet
facet normal 0 -1 0
outer loop
vertex -0.0 0.0 0.0
vertex 0 0 1
vertex 1 0 0
endloop
endfacet
facet normal -1 0 0
outer loop
vertex 0 0 0
vertex 0 1 0
vertex 0 0 1
endloop
endfacet
facet normal 1 1 1
outer loop
vertex 1 0 0
vertex 0 1 0
vertex 0 0 1
endloop
endfacet
endsolid tetra
";
        let mesh = read_stl(stl.as_bytes()).unwrap();
        assert_eq!(mesh.vertices.len(), 4, "-0.0 and 0.0 must weld to one vertex");
        assert_eq!(mesh.triangles.len(), 4);
        let report = mesh.watertight();
        assert!(report.closed, "signed-zero spellings must not split edges: {report:?}");
    }

    #[test]
    fn three_mf_without_build_items_picks_first_mesh_in_document_order() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources>
  <object id="z-first" type="model">
   <mesh>
    <vertices>
     <vertex x="111" y="0" z="0" /><vertex x="112" y="0" z="0" /><vertex x="111" y="1" z="0" />
    </vertices>
    <triangles><triangle v1="0" v2="1" v3="2" /></triangles>
   </mesh>
  </object>
  <object id="a-second" type="model">
   <mesh>
    <vertices>
     <vertex x="222" y="0" z="0" /><vertex x="223" y="0" z="0" /><vertex x="222" y="1" z="0" />
     <vertex x="224" y="1" z="1" />
    </vertices>
    <triangles>
     <triangle v1="0" v2="1" v3="2" /><triangle v1="0" v2="1" v3="3" />
    </triangles>
   </mesh>
  </object>
 </resources>
 <build />
</model>"#;
        let mesh = parse_3mf_xml(xml).unwrap();
        assert_eq!(mesh.triangles.len(), 1, "document-first object must win");
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.vertices[0][0], 111.0);
        // Repeated parses must return the same candidate every time.
        for _ in 0..16 {
            let again = parse_3mf_xml(xml).unwrap();
            assert_eq!(again.vertices[0][0], 111.0);
        }
    }

    #[test]
    fn three_mf_rejects_triangle_index_out_of_range() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources><object id="1" type="model"><mesh>
  <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="3"/></triangles>
 </mesh></object></resources>
 <build><item objectid="1"/></build>
</model>"#;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(MODEL_PATH, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let err = read_3mf(&bytes).unwrap_err().to_string();
        assert!(err.contains("out of range"), "{err}");
    }

    #[test]
    fn mesh_parsers_reject_non_finite_coordinates() {
        let stl = b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 NaN\nendloop\nendfacet\nendsolid x\n";
        let err = read_stl(stl).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");

        let mut binary = vec![0u8; 84];
        binary[80..84].copy_from_slice(&1u32.to_le_bytes());
        binary.extend_from_slice(&[0u8; 50]);
        let nan = f32::NAN.to_le_bytes();
        binary[84 + 12..84 + 16].copy_from_slice(&nan);
        let err = read_stl(&binary).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");

        let obj = b"v NaN 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
        let err = read_obj(obj).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");

        let mut ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n".to_vec();
        ply.extend_from_slice(b"inf 0 0\n1 0 0\n0 1 0\n3 0 1 2\n");
        let err = read_ply(&ply).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");

        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
 <resources><object id="1" type="model"><mesh>
  <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="NaN" z="0"/></vertices>
  <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
 </mesh></object></resources>
 <build><item objectid="1"/></build>
</model>"#;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file(MODEL_PATH, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let err = read_3mf(&bytes).unwrap_err().to_string();
        assert!(err.contains("non-finite"), "{err}");
    }

    #[test]
    fn ply_rejects_truncated_sections_and_huge_counts() {
        let header = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
        let mut short_vertices = header.to_vec();
        short_vertices.extend_from_slice(b"0 0 0\n1 0 0\n");
        let err = read_ply(&short_vertices).unwrap_err().to_string();
        assert!(err.contains("truncated vertex data"), "{err}");

        let mut short_faces = header.to_vec();
        short_faces.extend_from_slice(b"0 0 0\n1 0 0\n0 1 0\n");
        let err = read_ply(&short_faces).unwrap_err().to_string();
        assert!(err.contains("truncated face data"), "{err}");

        let mut huge_count = header.to_vec();
        huge_count.extend_from_slice(b"0 0 0\n1 0 0\n0 1 0\n4294967295 0 1 2\n");
        let err = read_ply(&huge_count).unwrap_err().to_string();
        assert!(err.contains("fewer indices"), "{err}");
    }
}
