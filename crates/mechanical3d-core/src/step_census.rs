//! Lightweight STEP Part 21 "census": header metadata, entity counts,
//! analytic surface statistics and product names — no B-rep reconstruction.
//!
//! This is deliberately independent of the full B-rep decoder so `inspect` can
//! report on very large STEP files quickly and give the AI a trustworthy
//! structural overview (solids, faces, cylinder diameters, assembly links).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Parsed fields of the STEP `HEADER` section.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StepHeader {
    pub file_description: Vec<String>,
    pub implementation_level: String,
    pub file_name: String,
    pub time_stamp: String,
    pub author: Vec<String>,
    pub organization: Vec<String>,
    pub preprocessor_version: String,
    pub originating_system: String,
    pub file_schema: Vec<String>,
}

/// Counts and statistics extracted from a STEP file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StepCensus {
    pub header: StepHeader,
    pub entities_total: usize,
    /// Occurrences of every entity type, sorted by name.
    pub entity_counts: BTreeMap<String, usize>,
    /// Top entity types by count (descending, up to 20).
    pub top_entities: Vec<(String, usize)>,
    pub products: Vec<String>,
    pub assembly_usages: usize,
    pub solids: usize,
    pub shells: usize,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub planes: usize,
    pub cylinders: usize,
    pub cones: usize,
    pub spheres: usize,
    pub tori: usize,
    pub bspline_surfaces: usize,
    pub other_surfaces: usize,
    /// Distinct cylinder radii (mm) with occurrence counts, descending.
    pub cylinder_radii: Vec<RadiusCount>,
    /// Length unit detected in the file ("mm", "m", "inch", ...).
    pub length_unit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadiusCount {
    pub radius: f64,
    pub diameter: f64,
    pub count: usize,
}

/// Runs the STEP census over the raw text of a Part 21 file.
pub fn step_census(text: &str) -> StepCensus {
    let mut out = StepCensus {
        header: parse_header(text),
        ..Default::default()
    };

    let data_start = find_section(text, "DATA;").unwrap_or(0);
    let data_end = find_section_from(text, "ENDSEC;", data_start).unwrap_or(text.len());
    let data = &text[data_start.min(text.len())..data_end.min(text.len())];

    let mut radii: BTreeMap<u64, (f64, usize)> = BTreeMap::new();
    let mut products: Vec<String> = Vec::new();
    // HashMap for hot entity counting; converted once to the sorted BTreeMap
    // exposed in StepCensus.
    let mut counts: HashMap<String, usize> = HashMap::new();

    let bytes = data.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        // skip strings and comments in the outer scan
        if b == b'\'' {
            i = skip_string(bytes, i);
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            if let Some(rel) = data[i + 2..].find("*/") {
                i += 2 + rel + 2;
                continue;
            } else {
                break;
            }
        }
        if b.is_ascii_uppercase() {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_uppercase() || bytes[i].is_ascii_digit() || bytes[i] == b'_')
            {
                i += 1;
            }
            let name = &data[start..i];
            // must be followed by optional spaces then '('
            let mut j = i;
            while j < bytes.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if j >= bytes.len() || bytes[j] != b'(' {
                continue;
            }
            if let Some(count) = counts.get_mut(name) {
                *count += 1;
            } else {
                counts.insert(name.to_string(), 1);
            }
            match name {
                "PRODUCT" => {
                    if let Some(args) = call_args(data, j) {
                        if args.len() >= 2 {
                            if let Some(s) = unquote_step_string(args[1].trim()) {
                                if !s.is_empty() {
                                    products.push(s);
                                }
                            }
                        }
                    }
                }
                "CYLINDRICAL_SURFACE" => {
                    if let Some(args) = call_args(data, j) {
                        if let Some(r) = args.last().and_then(|a| a.trim().parse::<f64>().ok()) {
                            if r.is_finite() && r > 0.0 {
                                let key = (r * 1e6).round() as u64;
                                let e = radii.entry(key).or_insert((r, 0));
                                e.1 += 1;
                            }
                        }
                    }
                }
                _ => {}
            }
            i = j;
        } else {
            i += 1;
        }
    }

    out.entity_counts = counts.into_iter().collect();
    out.entities_total = out.entity_counts.values().sum();
    out.products = products;
    out.assembly_usages = *out
        .entity_counts
        .get("NEXT_ASSEMBLY_USAGE_OCCURRENCE")
        .unwrap_or(&0);
    let c = &out.entity_counts;
    let get = |k: &str| *c.get(k).unwrap_or(&0);
    out.solids = get("MANIFOLD_SOLID_BREP") + get("BREP_WITH_VOIDS") + get("FACETED_BREP");
    out.shells = get("CLOSED_SHELL") + get("OPEN_SHELL");
    out.faces = get("ADVANCED_FACE") + get("FACE_SURFACE");
    out.edges = get("EDGE_CURVE");
    out.vertices = get("VERTEX_POINT");
    out.planes = get("PLANE");
    out.cylinders = get("CYLINDRICAL_SURFACE");
    out.cones = get("CONICAL_SURFACE");
    out.spheres = get("SPHERICAL_SURFACE");
    out.tori = get("TOROIDAL_SURFACE");
    out.bspline_surfaces = get("B_SPLINE_SURFACE")
        + get("B_SPLINE_SURFACE_WITH_KNOTS")
        + get("RATIONAL_B_SPLINE_SURFACE");
    out.other_surfaces = out.faces.saturating_sub(
        out.planes + out.cylinders + out.cones + out.spheres + out.tori + out.bspline_surfaces,
    );

    let mut list: Vec<RadiusCount> = radii
        .values()
        .map(|(r, n)| RadiusCount {
            radius: *r,
            diameter: r * 2.0,
            count: *n,
        })
        .collect();
    list.sort_by(|a, b| b.count.cmp(&a.count).then(a.radius.total_cmp(&b.radius)));
    out.cylinder_radii = list;

    out.top_entities = {
        let mut v: Vec<(String, usize)> = out
            .entity_counts
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(20);
        v
    };

    out.length_unit = detect_length_unit(data);
    out
}

fn find_section(text: &str, needle: &str) -> Option<usize> {
    find_section_from(text, needle, 0)
}

fn find_section_from(text: &str, needle: &str, from: usize) -> Option<usize> {
    find_outside_literals(text, needle, from)
}

fn is_step_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Find `needle` outside STEP string literals and `/* ... */` comments.
/// RAW `.find()` would happily match `HEADER;`, `DATA;`, `ENDSEC;` or entity
/// names inside a file description or comment and corrupt the census slice.
fn find_outside_literals(text: &str, needle: &str, from: usize) -> Option<usize> {
    if needle.is_empty() || from >= text.len() {
        return None;
    }
    let bytes = text.as_bytes();
    let needle = needle.as_bytes();
    let mut i = from;
    while i + needle.len() <= bytes.len() {
        match bytes[i] {
            b'\'' => {
                i = skip_string(bytes, i);
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                let rel = text.get(i + 2..)?.find("*/")?;
                i += 2 + rel + 2;
                continue;
            }
            _ => {}
        }
        if &bytes[i..i + needle.len()] == needle {
            let end = i + needle.len();
            let check_before = is_step_word_byte(needle[0]);
            let check_after = is_step_word_byte(needle[needle.len() - 1]);
            let before_ok = !check_before || i == 0 || !is_step_word_byte(bytes[i - 1]);
            let after_ok = !check_after || end >= bytes.len() || !is_step_word_byte(bytes[end]);
            if before_ok && after_ok {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn contains_outside_literals(text: &str, needle: &str) -> bool {
    find_section(text, needle).is_some()
}

/// Find an exact STEP string literal value outside comments. Quoted unit names
/// such as `'INCH'` live inside string literals, so `contains_outside_literals`
/// can never match them; this helper scans strings instead of skipping them.
fn contains_step_string(text: &str, value: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                let end = skip_string(bytes, i);
                if let Some(s) = unquote_step_string(&text[i..end]) {
                    if s.eq_ignore_ascii_case(value) {
                        return true;
                    }
                }
                i = end;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                if let Some(rel) = text.get(i + 2..).and_then(|rest| rest.find("*/")) {
                    i += 2 + rel + 2;
                } else {
                    break;
                }
            }
            _ => i += 1,
        }
    }
    false
}

fn skip_string(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

/// Given the index of '(' in `text`, returns the top-level comma-separated
/// argument slices (trimmed of surrounding whitespace).
fn call_args(text: &str, open: usize) -> Option<Vec<&str>> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0i32;
    let mut i = open;
    let mut start = open + 1;
    let mut args = Vec::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                i = skip_string(bytes, i);
                continue;
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                let rel = text[i + 2..].find("*/")?;
                i += 2 + rel + 2;
                continue;
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    args.push(text[start..i].trim());
                    return Some(args);
                }
            }
            b',' if depth == 1 => {
                args.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn unquote_step_string(s: &str) -> Option<String> {
    let s = s.trim();
    if s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2 {
        Some(s[1..s.len() - 1].replace("''", "'"))
    } else {
        None
    }
}

fn parse_header(text: &str) -> StepHeader {
    let mut h = StepHeader::default();
    let header_start = find_section(text, "HEADER;").unwrap_or(0);
    let header_end = find_section_from(text, "ENDSEC;", header_start)
        .unwrap_or(text.len().min(header_start + 65536));
    let header = &text[header_start..header_end];

    if let Some(pos) = find_section(header, "FILE_DESCRIPTION") {
        if let Some(open) = find_section_from(header, "(", pos) {
            if let Some(args) = call_args(header, open) {
                if let Some(first) = args.first() {
                    h.file_description = parse_string_list(first);
                }
                if let Some(level) = args.get(1) {
                    h.implementation_level = unquote_step_string(level.trim()).unwrap_or_default();
                }
            }
        }
    }
    if let Some(pos) = find_section(header, "FILE_NAME") {
        if let Some(open) = find_section_from(header, "(", pos) {
            if let Some(args) = call_args(header, open) {
                let unq = |i: usize| -> String {
                    args.get(i)
                        .and_then(|a| unquote_step_string(a.trim()))
                        .unwrap_or_default()
                };
                h.file_name = unq(0);
                h.time_stamp = unq(1);
                h.author = args
                    .get(2)
                    .map(|a| parse_string_list(a))
                    .unwrap_or_default();
                h.organization = args
                    .get(3)
                    .map(|a| parse_string_list(a))
                    .unwrap_or_default();
                h.preprocessor_version = unq(4);
                h.originating_system = unq(5);
            }
        }
    }
    if let Some(pos) = find_section(header, "FILE_SCHEMA") {
        if let Some(open) = find_section_from(header, "(", pos) {
            if let Some(args) = call_args(header, open) {
                if let Some(first) = args.first() {
                    h.file_schema = parse_string_list(first);
                }
            }
        }
    }
    h
}

/// Parses `('a','b', 'c')` into `["a","b","c"]`.
fn parse_string_list(s: &str) -> Vec<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            let start = i;
            i = skip_string(bytes, i);
            if let Some(v) = unquote_step_string(&s[start..i]) {
                out.push(v);
            }
        } else {
            i += 1;
        }
    }
    out
}

/// True when an `SI_UNIT(prefix, .METRE.)` call outside strings/comments
/// matches `prefix`, tolerating arbitrary whitespace around tokens
/// (`SI_UNIT( .MILLI., .METRE. )` is valid STEP and common in exporters).
fn has_si_metre_unit(data: &str, prefix: &str) -> bool {
    let mut from = 0usize;
    while let Some(pos) = find_section_from(data, "SI_UNIT", from) {
        let after_name = pos + "SI_UNIT".len();
        if let Some(rel_open) = data[after_name..].find('(') {
            let open = after_name + rel_open;
            if data[after_name..open]
                .chars()
                .all(|c| c.is_ascii_whitespace())
            {
                if let Some(args) = call_args(data, open) {
                    if args.len() == 2
                        && args[0].trim().eq_ignore_ascii_case(prefix)
                        && args[1].trim().eq_ignore_ascii_case(".METRE.")
                    {
                        return true;
                    }
                }
            }
        }
        from = after_name;
    }
    false
}

fn detect_length_unit(data: &str) -> Option<String> {
    if has_si_metre_unit(data, ".MILLI.") {
        return Some("mm".into());
    }
    if has_si_metre_unit(data, "$") {
        return Some("m".into());
    }
    if has_si_metre_unit(data, ".CENTI.") {
        return Some("cm".into());
    }
    if has_si_metre_unit(data, ".MICRO.") {
        return Some("um".into());
    }
    if contains_outside_literals(data, "CONVERSION_BASED_UNIT") {
        for (name, unit) in [("INCH", "inch"), ("FOOT", "foot"), ("YARD", "yard")] {
            if contains_step_string(data, name) {
                return Some(unit.into());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('STEP AP214','mechanical design'),'2;1');
FILE_NAME('demo.step','2026-12-27T10:00:00',('Alice','Bob'),('JX MAKER'),'mechanical3d 0.1','mechanical3d-cad','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#1 = APPLICATION_CONTEXT('mechanical design');
#2 = PRODUCT('P-001','mounting_plate','Mounting Plate',(#1));
#3 = PRODUCT('P-002','bracket','Bracket',(#1));
#4 = NEXT_ASSEMBLY_USAGE_OCCURRENCE('1','plate in assembly','',#2,#3,$);
#5 = MANIFOLD_SOLID_BREP('solid',#6);
#6 = CLOSED_SHELL('',(#7,#8));
#7 = ADVANCED_FACE('',(#9),#20,.T.);
#8 = ADVANCED_FACE('',(#10),#21,.T.);
#9 = CYLINDRICAL_SURFACE('',#30,5.0);
#10 = CYLINDRICAL_SURFACE('',#31,2.5);
#20 = PLANE('',#40);
#30 = AXIS2_PLACEMENT_3D('',#50,#51,#52);
#40 = AXIS2_PLACEMENT_3D('',#50,#51,#52);
#50 = CARTESIAN_POINT('',(0.,0.,0.));
#60 = SI_UNIT(.MILLI.,.METRE.);
ENDSEC;
END-ISO-10303-21;
"#;

    #[test]
    fn census_skips_comments_and_handles_commas_in_strings() {
        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
#1 = PRODUCT('p','name(with) comma, inside','',(#2));
/* CYLINDRICAL_SURFACE('',#3,9.0); */
#2 = CYLINDRICAL_SURFACE('',#3,2.0);
ENDSEC;
END-ISO-10303-21;
"#;
        let c = step_census(src);
        assert_eq!(c.products, vec!["name(with) comma, inside"]);
        assert_eq!(c.cylinders, 1);
        assert_eq!(c.cylinder_radii.len(), 1);
        assert_eq!(c.cylinder_radii[0].radius, 2.0);
    }

    #[test]
    fn census_ignores_section_and_unit_tokens_inside_comments_and_strings() {
        let src = r#"ISO-10303-21;
/* HEADER; DATA; ENDSEC; SI_UNIT(.MILLI.,.METRE.) */
HEADER;
FILE_DESCRIPTION(('DESCRIPTION FILE_NAME( fake ) DATA; ENDSEC;'),'2;1');
FILE_NAME('real.step','2026-12-29T10:00:00',('Alice'),('Acme'),'pre','orig','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));
ENDSEC;
DATA;
/* DATA; CYLINDRICAL_SURFACE('',#3,99.0) SI_UNIT(.MILLI.,.METRE.) */
#1 = PRODUCT('P-1','name ENDSEC; comma, inside SI_UNIT(.MILLI.,.METRE.)','',(#2));
#2 = CYLINDRICAL_SURFACE('',#3,2.5);
#3 = MANIFOLD_SOLID_BREP('solid',#4);
#4 = AXIS2_PLACEMENT_3D('',#5,#6,#7);
ENDSEC;
END-ISO-10303-21;
"#;
        let c = step_census(src);
        assert_eq!(c.header.file_name, "real.step");
        assert_eq!(c.header.author, vec!["Alice"]);
        assert_eq!(
            c.products,
            vec!["name ENDSEC; comma, inside SI_UNIT(.MILLI.,.METRE.)"]
        );
        assert_eq!(c.cylinders, 1);
        assert_eq!(c.cylinder_radii.len(), 1);
        assert_eq!(c.cylinder_radii[0].radius, 2.5);
        assert_eq!(c.solids, 1);
        assert!(!c.entity_counts.contains_key("FILE_DESCRIPTION"));
        assert_eq!(c.length_unit, None);
    }

    #[test]
    fn census_detects_conversion_based_imperial_units() {
        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
#1 = CONVERSION_BASED_UNIT('INCH',#2);
#2 = LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#3);
ENDSEC;
END-ISO-10303-21;
"#;
        assert_eq!(step_census(src).length_unit.as_deref(), Some("inch"));

        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
/* CONVERSION_BASED_UNIT('FOOT',#2); */
#1 = SI_UNIT(.MILLI.,.METRE.);
ENDSEC;
END-ISO-10303-21;
"#;
        assert_eq!(step_census(src).length_unit.as_deref(), Some("mm"));
    }

    #[test]
    fn census_detects_si_units_with_extra_whitespace() {
        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
#1 = SI_UNIT( .MILLI., .METRE. );
ENDSEC;
END-ISO-10303-21;
"#;
        assert_eq!(step_census(src).length_unit.as_deref(), Some("mm"));

        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
#1 = SI_UNIT(
  $,
  .METRE.
);
ENDSEC;
END-ISO-10303-21;
"#;
        assert_eq!(step_census(src).length_unit.as_deref(), Some("m"));

        // Still ignored inside comments/strings.
        let src = r#"ISO-10303-21;
HEADER;
ENDSEC;
DATA;
#1 = PRODUCT('x','SI_UNIT( .MILLI., .METRE. )','',(#2));
ENDSEC;
END-ISO-10303-21;
"#;
        assert_eq!(step_census(src).length_unit, None);
    }

    #[test]
    fn census_basic_counts() {
        let c = step_census(SAMPLE);
        assert_eq!(c.products, vec!["mounting_plate", "bracket"]);
        assert_eq!(c.assembly_usages, 1);
        assert_eq!(c.solids, 1);
        assert_eq!(c.faces, 2);
        assert_eq!(c.planes, 1);
        assert_eq!(c.cylinders, 2);
        assert_eq!(c.cylinder_radii.len(), 2);
        let big = c.cylinder_radii.iter().find(|r| r.radius == 5.0).unwrap();
        assert_eq!(big.diameter, 10.0);
        assert_eq!(c.length_unit.as_deref(), Some("mm"));
        assert_eq!(c.header.author, vec!["Alice", "Bob"]);
        assert_eq!(c.header.file_schema.len(), 1);
    }
}
