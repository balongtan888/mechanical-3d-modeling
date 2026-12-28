//! Human-readable text rendering for the CLI.

use mechanical3d_cad::compare::CompareOut;
use mechanical3d_cad::formats::FormatSupport;
use mechanical3d_cad::inspect::InspectReport;
use mechanical3d_cad::measure::MeasureOut;
use mechanical3d_cad::recipe::CreateOut;
use mechanical3d_cad::ExportOut;

/// Formats a number with up to 3 decimals, trimming trailing zeros.
pub fn f(x: f64) -> String {
    if !x.is_finite() {
        return "n/a".into();
    }
    let s = format!("{x:.3}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0".into()
    } else {
        t.to_string()
    }
}

pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn join_counts(map: &std::collections::BTreeMap<String, usize>) -> String {
    map.iter()
        .filter(|(_, v)| **v > 0)
        .map(|(k, v)| format!("{k} {v}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn print_inspect(r: &InspectReport) {
    println!("{}", r.path);
    println!(
        "  format    {} · {} · {}",
        r.format,
        r.format_name,
        human_size(r.size_bytes)
    );
    if let Some(c) = &r.container {
        println!(
            "  container {} · {} entries · detected by {}",
            c.container_kind,
            c.entries.len(),
            c.format_id
        );
    }
    if let Some(s) = &r.step {
        if !s.header.file_schema.is_empty() {
            println!("  schema    {}", s.header.file_schema.join(", "));
        }
        if !s.header.originating_system.is_empty() || !s.header.preprocessor_version.is_empty() {
            println!(
                "  source    {} / {}",
                s.header.originating_system, s.header.preprocessor_version
            );
        }
        if !s.header.author.is_empty() || !s.header.organization.is_empty() {
            println!(
                "  author    {} · {}",
                s.header.author.join(", "),
                s.header.organization.join(", ")
            );
        }
        println!(
            "  step      {} solids · {} shells · {} faces · {} edges · {} vertices · {} entities",
            s.solids, s.shells, s.faces, s.edges, s.vertices, s.entities_total
        );
        println!(
            "  surfaces  plane {} · cylinder {} · cone {} · sphere {} · torus {} · bspline {} · other {}",
            s.planes, s.cylinders, s.cones, s.spheres, s.tori, s.bspline_surfaces, s.other_surfaces
        );
        if !s.cylinder_radii.is_empty() {
            let holes: Vec<String> = s
                .cylinder_radii
                .iter()
                .take(12)
                .map(|r| format!("Ø{} ×{}", f(r.diameter), r.count))
                .collect();
            println!("  cylinders {}", holes.join(" · "));
        }
        if !s.products.is_empty() {
            let p: Vec<String> = s.products.iter().take(10).cloned().collect();
            println!(
                "  products  {}{}",
                p.join(", "),
                if s.products.len() > 10 { " …" } else { "" }
            );
        }
        if s.assembly_usages > 0 {
            println!("  assembly  {} component links", s.assembly_usages);
        }
        if let Some(u) = &s.length_unit {
            println!("  unit      {u}");
        }
    }
    if let Some(m) = &r.model {
        println!(
            "  geometry  {} bodies · {} faces · {} edges · {} vertices",
            m.bodies, m.faces, m.edges, m.vertices
        );
        let sk = join_counts(&m.surface_kinds);
        if !sk.is_empty() {
            println!("  surfaces  {sk}");
        }
        let vol = m
            .volume_mm3
            .map(|v| format!("{} mm³", f(v)))
            .unwrap_or_else(|| "n/a".into());
        let area = m
            .area_mm2
            .map(|v| format!("{} mm²", f(v)))
            .unwrap_or_else(|| "n/a".into());
        println!("  measure   volume {vol} · area {area}");
        if let Some(b) = &m.bbox_mm {
            println!(
                "  bbox      {} × {} × {} mm (min {} {} {})",
                f(b.size[0]),
                f(b.size[1]),
                f(b.size[2]),
                f(b.min[0]),
                f(b.min[1]),
                f(b.min[2])
            );
        }
        for (i, b) in m.body_rows.iter().enumerate() {
            if i >= 12 {
                println!("    … {} more bodies", m.body_rows.len() - 12);
                break;
            }
            let name = b.name.clone().unwrap_or_else(|| b.id.clone());
            let vol = b
                .volume_mm3
                .map(|v| format!("{} mm³", f(v)))
                .unwrap_or_else(|| "volume n/a".into());
            let area = b
                .area_mm2
                .map(|v| format!("{} mm²", f(v)))
                .unwrap_or_default();
            println!(
                "    - {} [{}]  faces {} · {} · {}",
                name, b.kind, b.faces, vol, area
            );
        }
        if m.losses_total > 0 {
            println!(
                "  losses    {} (first: {})",
                m.losses_total,
                m.losses.first().map(|l| l.code.as_str()).unwrap_or("-")
            );
        }
    }
    if let Some(m) = &r.mesh {
        println!(
            "  mesh      {} vertices · {} triangles · {}",
            m.vertices,
            m.triangles,
            if m.watertight.closed {
                "watertight"
            } else {
                "open / non-manifold"
            }
        );
        if let Some(size) = &m.size_mm {
            println!(
                "  bbox      {} × {} × {} mm",
                f(size[0]),
                f(size[1]),
                f(size[2])
            );
        }
        println!(
            "  measure   volume {} mm³ · area {} mm²",
            f(m.volume_mm3),
            f(m.area_mm2)
        );
        if !m.watertight.closed {
            println!(
                "  open edges {} · non-manifold edges {}",
                m.watertight.boundary_edges, m.watertight.non_manifold_edges
            );
        }
    }
    for n in &r.notes {
        println!("  note      {n}");
    }
}

pub fn print_measure(path: &str, format: &str, m: &MeasureOut) {
    println!("{path}  [{format}]");
    let d = m
        .density_g_cm3
        .map(|d| format!("{} g/cm³", f(d)))
        .unwrap_or_else(|| "n/a".into());
    println!("  density   {d}");
    println!(
        "  volume    {} mm³ ({:.3} cm³)",
        m.volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
        m.volume_mm3.unwrap_or(0.0) / 1000.0
    );
    println!(
        "  area      {} mm²",
        m.area_mm2.map(f).unwrap_or_else(|| "n/a".into())
    );
    println!(
        "  mass      {} kg",
        m.mass_kg
            .map(|v| format!("{:.4}", v))
            .unwrap_or_else(|| "n/a".into())
    );
    if let Some(b) = &m.bbox_mm {
        println!(
            "  bbox      {} × {} × {} mm",
            f(b.size[0]),
            f(b.size[1]),
            f(b.size[2])
        );
    }
    println!("  bodies    {}", m.body_count);
    for (i, b) in m.bodies.iter().enumerate() {
        if i >= 20 {
            println!("    … {} more bodies", m.bodies.len() - 20);
            break;
        }
        let name = b.name.clone().unwrap_or_else(|| b.id.clone());
        print!(
            "    - {} [{}]  faces {} · volume {} mm³ · area {} mm²",
            name,
            b.kind,
            b.faces,
            b.volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
            b.area_mm2.map(f).unwrap_or_else(|| "n/a".into()),
        );
        if let Some(kg) = b.mass_kg {
            print!(" · mass {kg:.4} kg");
        }
        println!();
        if let Some(c) = &b.centroid_mm {
            println!("      centroid {} {} {} mm", f(c[0]), f(c[1]), f(c[2]));
        }
    }
    if m.caveat_count > 0 {
        println!("  caveats   {}", m.caveat_count);
    }
    for l in &m.losses {
        println!("  loss      {l}");
    }
}

pub fn print_export(e: &ExportOut) {
    println!(
        "{} [{}] → {} [{}]  ({})",
        e.input,
        e.input_format,
        e.output,
        e.output_format,
        human_size(e.bytes_written)
    );
    if let Some(t) = e.triangles {
        println!("  triangles {} · vertices {}", t, e.vertices.unwrap_or(0));
    }
    if let Some(m) = e.faces_meshed {
        println!(
            "  faces     meshed {} · refused {}",
            m,
            e.faces_refused.unwrap_or(0)
        );
    }
    if let Some(n) = &e.note {
        println!("  note      {n}");
    }
}

pub fn print_compare(c: &CompareOut) {
    println!("A  {}", c.a.path);
    println!(
        "   {} · {} · bodies {} · volume {} mm³ · area {} mm²",
        c.a.format,
        human_size(c.a.size_bytes),
        c.a.bodies,
        c.a.volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
        c.a.area_mm2.map(f).unwrap_or_else(|| "n/a".into()),
    );
    println!("B  {}", c.b.path);
    println!(
        "   {} · {} · bodies {} · volume {} mm³ · area {} mm²",
        c.b.format,
        human_size(c.b.size_bytes),
        c.b.bodies,
        c.b.volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
        c.b.area_mm2.map(f).unwrap_or_else(|| "n/a".into()),
    );
    if let Some(dv) = c.delta.volume_mm3 {
        println!(
            "Δ  volume {dv:+.3} mm³ ({:+.3}%) · area {:+} mm² ({:+.3}%)",
            c.delta.volume_pct.unwrap_or(0.0),
            c.delta.area_mm2.unwrap_or(0.0),
            c.delta.area_pct.unwrap_or(0.0)
        );
    }
    if !c.added_bodies.is_empty() {
        println!("+  bodies: {}", c.added_bodies.join(", "));
    }
    if !c.removed_bodies.is_empty() {
        println!("-  bodies: {}", c.removed_bodies.join(", "));
    }
    for b in &c.changed_bodies {
        println!(
            "~  {}: {} → {} mm³ ({:+.3})",
            b.name,
            b.a_volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
            b.b_volume_mm3.map(f).unwrap_or_else(|| "n/a".into()),
            b.delta_volume_mm3.unwrap_or(0.0)
        );
    }
    println!("verdict: {}", c.verdict);
    for n in &c.notes {
        println!("  note {n}");
    }
}

pub fn print_create(c: &CreateOut) {
    println!("part      {}", c.name);
    if let Some(s) = &c.step_path {
        println!("step      {s}");
    }
    if let Some(m) = &c.mesh_path {
        println!(
            "mesh      {m} · {} triangles · {} vertices",
            c.triangles, c.vertices
        );
    }
    println!("volume    {} mm³", f(c.volume_mm3));
    println!("area      {} mm²", f(c.area_mm2));
    if let Some(d) = c.density_g_cm3 {
        println!(
            "mass      {} kg (density {} g/cm³)",
            c.mass_kg
                .map(|v| format!("{v:.4}"))
                .unwrap_or_else(|| "n/a".into()),
            f(d)
        );
    }
    if let Some(b) = &c.bbox_mm {
        println!(
            "bbox      {} × {} × {} mm",
            f(b[1][0] - b[0][0]),
            f(b[1][1] - b[0][1]),
            f(b[1][2] - b[0][2])
        );
    }
}

pub fn print_formats(list: &[FormatSupport]) {
    println!(
        "{:<12} {:<12} {:<8} {:<6} {:<6} {}",
        "FORMAT", "FAMILY", "READ", "WRITE", "TIER", "NOTE"
    );
    for f in list {
        println!(
            "{:<12} {:<12} {:<8} {:<6} {:<6} {}",
            f.id,
            f.family,
            if f.read { "yes" } else { "no" },
            if f.write { "yes" } else { "no" },
            f.tier,
            f.note
        );
    }
}
