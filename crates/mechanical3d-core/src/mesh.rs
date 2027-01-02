//! Triangle mesh with bounding box, topology checks and mass properties.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Axis-aligned bounding box in model units (mm).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl BBox {
    pub fn from_points(points: impl Iterator<Item = [f64; 3]>) -> Option<Self> {
        let mut b = Self::empty();
        for p in points {
            // Reject NaN/Inf on every axis explicitly: `add` compares with
            // `<`/`>`, so a NaN point would otherwise be silently ignored and
            // an infinite bound could leak through the axis-0 check.
            if !p.iter().all(|v| v.is_finite()) {
                return None;
            }
            b.add(p);
        }
        if b.is_empty() {
            None
        } else {
            Some(b)
        }
    }

    pub const fn empty() -> Self {
        Self {
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        }
    }

    pub fn add(&mut self, p: [f64; 3]) {
        for i in 0..3 {
            if p[i] < self.min[i] {
                self.min[i] = p[i];
            }
            if p[i] > self.max[i] {
                self.max[i] = p[i];
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.max[0] < self.min[0]
    }

    pub fn size(&self) -> [f64; 3] {
        if self.is_empty() {
            [0.0; 3]
        } else {
            [
                self.max[0] - self.min[0],
                self.max[1] - self.min[1],
                self.max[2] - self.min[2],
            ]
        }
    }

    pub fn center(&self) -> [f64; 3] {
        if self.is_empty() {
            [0.0; 3]
        } else {
            [
                midpoint(self.min[0], self.max[0]),
                midpoint(self.min[1], self.max[1]),
                midpoint(self.min[2], self.max[2]),
            ]
        }
    }

    pub fn diagonal(&self) -> f64 {
        let s = self.size();
        // `hypot` avoids intermediate overflow/underflow: squaring each
        // component of a huge-but-finite box (e.g. 1e155) would overflow to
        // infinity even though the diagonal itself is finite.
        s[0].hypot(s[1]).hypot(s[2])
    }
}

/// Midpoint that avoids `lo + hi` overflowing for large same-sign bounds.
fn midpoint(lo: f64, hi: f64) -> f64 {
    let diff = hi - lo;
    if diff.is_finite() {
        lo + diff / 2.0
    } else {
        lo / 2.0 + hi / 2.0
    }
}

/// Triangle mesh, units are millimetres.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mesh {
    #[serde(default)]
    pub name: String,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Mass properties derived from a closed triangle mesh.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MassProperties {
    /// Enclosed volume, mm³ (absolute value).
    pub volume_mm3: f64,
    /// Total surface area, mm².
    pub area_mm2: f64,
    /// Volume centroid, mm.
    pub centroid_mm: [f64; 3],
    /// Density used, g/cm³.
    pub density_g_cm3: f64,
    /// Mass, kg.
    pub mass_kg: f64,
    /// 3x3 inertia tensor about the centroid, kg·m², row-major.
    pub inertia_kg_m2: [[f64; 3]; 3],
}

/// Compact inspection summary for AI/CLI callers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSummary {
    pub vertices: usize,
    pub triangles: usize,
    pub invalid_triangles: usize,
    pub bounds_min: Option<[f64; 3]>,
    pub bounds_max: Option<[f64; 3]>,
    pub size_mm: Option<[f64; 3]>,
    pub surface_area_mm2: f64,
    pub volume_mm3: f64,
    pub watertight: bool,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
}

/// Result of a simple edge-manifold check.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct WatertightReport {
    pub closed: bool,
    pub edges: usize,
    /// Edges referenced by exactly one triangle.
    pub boundary_edges: usize,
    /// Edges referenced by more than two triangles.
    pub non_manifold_edges: usize,
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bounds(&self) -> Option<BBox> {
        BBox::from_points(self.vertices.iter().copied())
    }

    /// Total area of all triangles, mm².
    pub fn surface_area(&self) -> f64 {
        self.triangles
            .iter()
            .filter_map(|t| self.tri(t))
            .map(|[a, b, c]| {
                let ab = sub(b, a);
                let ac = sub(c, a);
                0.5 * cross(ab, ac).iter().map(|v| v * v).sum::<f64>().sqrt()
            })
            .sum()
    }

    /// Resolve a triangle's vertex positions. Triangles with an out-of-range
    /// index are skipped instead of being treated as touching the origin,
    /// which would silently corrupt volume, area and centroid results.
    #[inline]
    fn tri(&self, t: &[u32; 3]) -> Option<[[f64; 3]; 3]> {
        let a = *self.vertices.get(t[0] as usize)?;
        let b = *self.vertices.get(t[1] as usize)?;
        let c = *self.vertices.get(t[2] as usize)?;
        Some([a, b, c])
    }

    /// A reference point near the mesh used to keep volume and inertia
    /// integrals translation-invariant. Using the global origin makes a part
    /// translated far from (0,0,0) lose all precision to cancellation.
    fn reference_origin(&self) -> [f64; 3] {
        self.triangles
            .iter()
            .find_map(|t| self.tri(t))
            .map(|[a, _, _]| a)
            .unwrap_or([0.0; 3])
    }

    fn signed_volume_about(&self, origin: [f64; 3]) -> f64 {
        let mut v = 0.0;
        for t in &self.triangles {
            let Some([a, b, c]) = self.tri(t) else {
                continue;
            };
            let a = sub(a, origin);
            let b = sub(b, origin);
            let c = sub(c, origin);
            v += dot(a, cross(b, c));
        }
        v / 6.0
    }

    /// Signed volume (mm³) computed with the divergence theorem. Positive for
    /// outward-facing counter-clockwise triangles.
    pub fn signed_volume(&self) -> f64 {
        let origin = self.reference_origin();
        self.signed_volume_about(origin)
    }

    /// Enclosed volume, mm³.
    pub fn volume(&self) -> f64 {
        self.signed_volume().abs()
    }

    /// Volume centroid in mm (falls back to the bounding-box centre when the
    /// mesh is degenerate or open).
    pub fn centroid(&self) -> [f64; 3] {
        let origin = self.reference_origin();
        let mut num = [0.0; 3];
        let mut vol = 0.0;
        for t in &self.triangles {
            let Some([a, b, c]) = self.tri(t) else {
                continue;
            };
            let a = sub(a, origin);
            let b = sub(b, origin);
            let c = sub(c, origin);
            let tv = dot(a, cross(b, c)) / 6.0;
            vol += tv;
            for i in 0..3 {
                num[i] += tv * (a[i] + b[i] + c[i]) / 4.0;
            }
        }
        if vol.abs() > 1e-12 {
            let cx = num[0] / vol;
            let cy = num[1] / vol;
            let cz = num[2] / vol;
            [origin[0] + cx, origin[1] + cy, origin[2] + cz]
        } else {
            self.bounds().map(|b| b.center()).unwrap_or([0.0; 3])
        }
    }

    /// Checks whether every edge is shared by exactly two triangles.
    pub fn watertight(&self) -> WatertightReport {
        let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(self.triangles.len() * 2);
        for t in &self.triangles {
            // Match the other geometry queries: triangles with out-of-range
            // vertex indices and zero-area triangles with repeated indices do
            // not represent real faces and must not add phantom edges.
            if self.tri(t).is_none() {
                continue;
            }
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                continue;
            }
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let a = t[i].min(t[j]);
                let b = t[i].max(t[j]);
                *edges.entry((a, b)).or_insert(0) += 1;
            }
        }
        let boundary_edges = edges.values().filter(|c| **c == 1).count();
        let non_manifold_edges = edges.values().filter(|c| **c > 2).count();
        WatertightReport {
            closed: !edges.is_empty() && boundary_edges == 0 && non_manifold_edges == 0,
            edges: edges.len(),
            boundary_edges,
            non_manifold_edges,
        }
    }

    /// Mass properties for a solid of uniform density. The mesh is treated as
    /// a closed surface; for open meshes the volume-derived values are only
    /// meaningful when the mesh happens to form a closed shell.
    pub fn mass_properties(&self, density_g_cm3: f64) -> MassProperties {
        let origin = self.reference_origin();
        let signed_vol = self.signed_volume_about(origin);
        let volume_mm3 = signed_vol.abs();
        let centroid = self.centroid();

        // Second moment about the local reference origin (∫ x xᵀ dV) via
        // tetrahedra (origin,a,b,c). Working in local coordinates avoids the
        // catastrophic cancellation of parts placed far from the world origin.
        // Normalize the orientation first: an inside-out (clockwise) mesh has
        // negative signed tetrahedra, so its raw covariance would be negated
        // while volume/centroid are already sign-independent.
        let orientation = if signed_vol < 0.0 { -1.0 } else { 1.0 };
        let mut cov = [[0.0_f64; 3]; 3];
        for t in &self.triangles {
            let Some([a, b, c]) = self.tri(t) else {
                continue;
            };
            let a = sub(a, origin);
            let b = sub(b, origin);
            let c = sub(c, origin);
            let det = orientation * dot(a, cross(b, c));
            let s = add(add(a, b), c);
            for i in 0..3 {
                for j in 0..3 {
                    let sum_outer = a[i] * a[j] + b[i] * b[j] + c[i] * c[j];
                    cov[i][j] += det / 120.0 * (sum_outer + s[i] * s[j]);
                }
            }
        }
        let tr = cov[0][0] + cov[1][1] + cov[2][2];
        let mut i_origin = [[0.0_f64; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                i_origin[i][j] = if i == j { tr } else { 0.0 } - cov[i][j];
            }
        }
        // Parallel axis theorem: I_c = I_o − V (|c|² E − c cᵀ), with c measured
        // from the same local reference origin as I_o.
        let c = sub(centroid, origin);
        let c2 = dot(c, c);
        let mut i_c = [[0.0_f64; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                let shift = volume_mm3 * ((if i == j { c2 } else { 0.0 }) - c[i] * c[j]);
                i_c[i][j] = i_origin[i][j] - shift;
            }
        }
        // Convert mm^5 (unit density) to kg·m²: density g/cm³ = density*1e-6 kg/mm³;
        // mm² → m² is 1e-6. Net factor: density * 1e-12.
        let factor = density_g_cm3 * 1e-12;
        let inertia_kg_m2 = scale3(i_c, factor);
        let mass_kg = volume_mm3 / 1000.0 * density_g_cm3 / 1000.0;
        MassProperties {
            volume_mm3,
            area_mm2: self.surface_area(),
            centroid_mm: centroid,
            density_g_cm3,
            mass_kg,
            inertia_kg_m2,
        }
    }

    /// Appends another mesh, offsetting its triangle indices.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.triangles.extend(
            other
                .triangles
                .iter()
                .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
        );
    }

    /// Fallible append: validates the source mesh and the combined vertex count
    /// before mutating `self`, so existing geometry is never left corrupted.
    pub fn try_append(&mut self, other: &Mesh) -> Result<(), String> {
        if other
            .triangles
            .iter()
            .any(|t| t.iter().any(|&i| i as usize >= other.vertices.len()))
        {
            return Err("source mesh has a triangle index out of range".to_string());
        }
        let total = self
            .vertices
            .len()
            .checked_add(other.vertices.len())
            .ok_or_else(|| "vertex count overflow".to_string())?;
        if total > u32::MAX as usize {
            return Err("combined vertex count exceeds u32 index space".to_string());
        }
        let base = u32::try_from(self.vertices.len())
            .map_err(|_| "vertex count exceeds u32 index space".to_string())?;
        let shifted: Vec<[u32; 3]> = other
            .triangles
            .iter()
            .map(|t| [t[0] + base, t[1] + base, t[2] + base])
            .collect();
        self.vertices.extend_from_slice(&other.vertices);
        self.triangles.extend(shifted);
        Ok(())
    }

    /// Return a compact summary of counts, bounds, mass and topology.
    pub fn summary(&self) -> MeshSummary {
        let bounds = self.bounds();
        let report = self.watertight();
        let invalid_triangles = self.triangles.iter().filter(|t| self.tri(t).is_none()).count();
        let closed = report.closed && invalid_triangles == 0;
        MeshSummary {
            vertices: self.vertices.len(),
            triangles: self.triangles.len(),
            invalid_triangles,
            bounds_min: bounds.map(|b| b.min),
            bounds_max: bounds.map(|b| b.max),
            size_mm: bounds.map(|b| b.size()),
            surface_area_mm2: self.surface_area(),
            volume_mm3: self.volume(),
            watertight: closed,
            boundary_edges: report.boundary_edges,
            non_manifold_edges: report.non_manifold_edges,
        }
    }

    /// Returns a copy with vertices transformed by `f`.
    pub fn map_vertices(&self, mut f: impl FnMut([f64; 3]) -> [f64; 3]) -> Mesh {
        Mesh {
            name: self.name.clone(),
            vertices: self.vertices.iter().map(|v| f(*v)).collect(),
            triangles: self.triangles.clone(),
        }
    }
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn scale3(m: [[f64; 3]; 3], s: f64) -> [[f64; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            out[i][j] = m[i][j] * s;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unit cube (10 mm) with outward-facing triangles.
    pub fn cube_mesh(s: f64) -> Mesh {
        let v = vec![
            [0.0, 0.0, 0.0],
            [s, 0.0, 0.0],
            [s, s, 0.0],
            [0.0, s, 0.0],
            [0.0, 0.0, s],
            [s, 0.0, s],
            [s, s, s],
            [0.0, s, s],
        ];
        let t = vec![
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
        Mesh {
            name: "cube".into(),
            vertices: v,
            triangles: t,
        }
    }

    #[test]
    fn cube_properties() {
        let m = cube_mesh(10.0);
        assert!((m.volume() - 1000.0).abs() < 1e-9);
        assert!((m.surface_area() - 600.0).abs() < 1e-9);
        assert!(m.watertight().closed);
        let c = m.centroid();
        assert!((c[0] - 5.0).abs() < 1e-9);
        let mp = m.mass_properties(7.85);
        assert!((mp.mass_kg - 0.00785).abs() < 1e-12);
        // Cube inertia about centroid: I = m s² / 6 = m*(0.01²)/6
        let expect = mp.mass_kg * 0.01 * 0.01 / 6.0;
        assert!(
            (mp.inertia_kg_m2[0][0] - expect).abs() < 1e-15,
            "{} vs {}",
            mp.inertia_kg_m2[0][0],
            expect
        );
        assert!(mp.inertia_kg_m2[0][1].abs() < 1e-18);
    }
    #[test]
    fn bbox_rejects_non_finite_points_on_any_axis() {
        assert!(BBox::from_points(std::iter::empty()).is_none());
        assert!(BBox::from_points([[0.0, 0.0, 0.0], [1.0, f64::NAN, 2.0]].into_iter()).is_none());
        assert!(
            BBox::from_points([[0.0, 0.0, 0.0], [1.0, 2.0, f64::INFINITY]].into_iter()).is_none()
        );
        assert!(BBox::from_points([[f64::NEG_INFINITY, 0.0, 0.0]].into_iter()).is_none());
        let b = BBox::from_points([[0.0, 1.0, 2.0], [2.0, 4.0, 8.0]].into_iter()).unwrap();
        assert_eq!(b.min, [0.0, 1.0, 2.0]);
        assert_eq!(b.max, [2.0, 4.0, 8.0]);
    }

    #[test]
    fn bbox_center_avoids_overflow_for_extreme_finite_bounds() {
        let b = BBox {
            min: [1.0e308, -1.0e308, 1.0e308],
            max: [1.7e308, 1.0e308, 1.0e308],
        };
        let c = b.center();
        assert!(c.iter().all(|v| v.is_finite()), "{c:?}");
        assert!((c[0] - 1.35e308).abs() < 1e292, "{}", c[0]);
        assert_eq!(c[1], 0.0);
        assert_eq!(c[2], 1.0e308);

        let small = BBox {
            min: [1.0, 2.0, 3.0],
            max: [3.0, 4.0, 5.0],
        };
        assert_eq!(small.center(), [2.0, 3.0, 4.0]);
    }

    #[test]
    fn out_of_range_triangle_indices_are_ignored_not_zero_filled() {
        let clean = cube_mesh(10.0);
        let mut broken = cube_mesh(10.0);
        broken.triangles.push([0, 1, 99]);
        assert!((broken.volume() - clean.volume()).abs() < 1e-9);
        assert!((broken.surface_area() - clean.surface_area()).abs() < 1e-9);
        for (a, b) in broken.centroid().iter().zip(clean.centroid().iter()) {
            assert!((a - b).abs() < 1e-9);
        }
        let report = broken.watertight();
        assert!(report.closed, "invalid triangle must not open the shell: {report:?}");
        assert_eq!(report.boundary_edges, 0);
        assert_eq!(report.non_manifold_edges, 0);

        let mut with_degenerate = clean.clone();
        with_degenerate.triangles.push([0, 0, 0]);
        with_degenerate.triangles.push([1, 1, 2]);
        let report = with_degenerate.watertight();
        assert!(report.closed, "zero-area triangles must not add edges: {report:?}");
    }

    #[test]
    fn translated_mesh_preserves_mass_properties() {
        let base = cube_mesh(10.0);
        let offset = [1.0e9, -2.0e9, 3.0e9];
        let moved = base.map_vertices(|p| add(p, offset));
        assert!(
            (moved.signed_volume() - 1000.0).abs() < 1e-2,
            "volume was {}",
            moved.signed_volume()
        );
        let c = moved.centroid();
        for (i, expected) in [1.0e9 + 5.0, -2.0e9 + 5.0, 3.0e9 + 5.0]
            .into_iter()
            .enumerate()
        {
            assert!((c[i] - expected).abs() < 1e-3, "centroid[{i}]={}", c[i]);
        }
        let mp = moved.mass_properties(7.85);
        assert!((mp.volume_mm3 - 1000.0).abs() < 1e-2, "{}", mp.volume_mm3);
        assert!((mp.mass_kg - 0.00785).abs() < 1e-9, "{}", mp.mass_kg);
        let expect = mp.mass_kg * 0.01 * 0.01 / 6.0;
        for (i, row) in mp.inertia_kg_m2.iter().enumerate() {
            assert!(
                (row[i] - expect).abs() < expect * 1e-4,
                "I[{i}][{i}]={} expected {expect}",
                row[i]
            );
            for (j, value) in row.iter().enumerate() {
                if i != j {
                    assert!(
                        value.abs() < expect * 1e-4,
                        "I[{i}][{j}]={value}"
                    );
                }
            }
        }
    }

    #[test]
    fn inverted_mesh_has_same_positive_mass_properties() {
        let clean = cube_mesh(10.0);
        let mut inverted = cube_mesh(10.0);
        for t in &mut inverted.triangles {
            t.swap(1, 2);
        }
        assert!((inverted.signed_volume() + clean.signed_volume()).abs() < 1e-9);
        let a = clean.mass_properties(7.85);
        let b = inverted.mass_properties(7.85);
        assert!((a.volume_mm3 - b.volume_mm3).abs() < 1e-9);
        assert!((a.mass_kg - b.mass_kg).abs() < 1e-15);
        for i in 0..3 {
            assert!((a.centroid_mm[i] - b.centroid_mm[i]).abs() < 1e-9);
            for j in 0..3 {
                assert!((a.inertia_kg_m2[i][j] - b.inertia_kg_m2[i][j]).abs() < 1e-18);
            }
        }
        assert!(b.inertia_kg_m2[0][0] > 0.0);
        assert!(b.inertia_kg_m2[1][1] > 0.0);
        assert!(b.inertia_kg_m2[2][2] > 0.0);
    }

    #[test]
    fn bbox_diagonal_stays_finite_for_huge_finite_coordinates() {
        let b = BBox {
            min: [0.0, 0.0, 0.0],
            max: [1.0e155, 1.0e155, 1.0e155],
        };
        let d = b.diagonal();
        assert!(d.is_finite(), "diagonal overflowed: {d}");
        let expected = 1.0e155 * 3.0_f64.sqrt();
        assert!((d / expected - 1.0).abs() < 1e-12, "got {d}, expected {expected}");
    }

    #[test]
    fn summary_reports_geometry_and_topology() {
        let cube = cube_mesh(10.0);
        let summary = cube.summary();
        assert_eq!(summary.vertices, 8);
        assert_eq!(summary.triangles, 12);
        assert_eq!(summary.invalid_triangles, 0);
        assert_eq!(summary.bounds_min, Some([0.0, 0.0, 0.0]));
        assert_eq!(summary.bounds_max, Some([10.0, 10.0, 10.0]));
        assert_eq!(summary.size_mm, Some([10.0, 10.0, 10.0]));
        assert!((summary.surface_area_mm2 - 600.0).abs() < 1e-6);
        assert!((summary.volume_mm3 - 1000.0).abs() < 1e-6);
        assert!(summary.watertight);
        assert_eq!(summary.boundary_edges, 0);

        let mut broken = cube.clone();
        broken.triangles.push([0, 1, 99]);
        let broken_summary = broken.summary();
        assert_eq!(broken_summary.invalid_triangles, 1);
        assert!(!broken_summary.watertight);
    }

    #[test]
    fn try_append_offsets_indices_and_rejects_invalid_source_atomically() {
        let mut combined = cube_mesh(10.0);
        combined.try_append(&cube_mesh(10.0)).unwrap();
        assert_eq!(combined.vertices.len(), 16);
        assert_eq!(combined.triangles.len(), 24);
        assert!((combined.volume() - 2000.0).abs() < 1e-6);
        assert!(combined.watertight().closed);

        let mut invalid = Mesh::new();
        invalid.triangles.push([0, 1, 2]);
        let before_vertices = combined.vertices.len();
        let before_triangles = combined.triangles.len();
        assert!(combined.try_append(&invalid).is_err());
        assert_eq!(combined.vertices.len(), before_vertices);
        assert_eq!(combined.triangles.len(), before_triangles);
    }
}
