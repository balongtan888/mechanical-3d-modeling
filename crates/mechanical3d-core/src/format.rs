//! Content- and extension-based file format detection.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// Broad class of a CAD file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatFamily {
    /// Boundary-representation exchange formats (STEP, IGES).
    Exchange,
    /// Triangle mesh formats (STL, OBJ, PLY, 3MF).
    Mesh,
    /// Native parametric CAD files (SolidWorks, CATIA, NX, ...).
    Native,
    /// Mechanical 3D Modeling intermediate JSON.
    Cadir,
    /// Not recognized.
    Unknown,
}

/// A recognized CAD file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileFormat {
    Step,
    Iges,
    Stl,
    Obj,
    Ply,
    ThreeMf,
    Sldprt,
    Sldasm,
    CatPart,
    CatProduct,
    NxPrt,
    CreoPrt,
    InventorPart,
    InventorAssembly,
    FreeCad,
    Rhino,
    Sat,
    Acis,
    Cadir,
    Unknown,
}

impl FileFormat {
    /// Stable short identifier (also used in JSON output).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Step => "step",
            Self::Iges => "iges",
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::Ply => "ply",
            Self::ThreeMf => "3mf",
            Self::Sldprt => "sldprt",
            Self::Sldasm => "sldasm",
            Self::CatPart => "catpart",
            Self::CatProduct => "catproduct",
            Self::NxPrt => "nx-prt",
            Self::CreoPrt => "creo-prt",
            Self::InventorPart => "ipt",
            Self::InventorAssembly => "iam",
            Self::FreeCad => "fcstd",
            Self::Rhino => "3dm",
            Self::Sat => "sat",
            Self::Acis => "acis",
            Self::Cadir => "cadir",
            Self::Unknown => "unknown",
        }
    }

    /// Human readable name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Step => "STEP (ISO 10303-21)",
            Self::Iges => "IGES (5.3 fixed ASCII)",
            Self::Stl => "STL (STereoLithography)",
            Self::Obj => "Wavefront OBJ",
            Self::Ply => "Stanford PLY (ASCII)",
            Self::ThreeMf => "3MF (3D Manufacturing Format)",
            Self::Sldprt => "SolidWorks part (.sldprt)",
            Self::Sldasm => "SolidWorks assembly (.sldasm)",
            Self::CatPart => "CATIA V5 part (.CATPart)",
            Self::CatProduct => "CATIA V5 assembly (.CATProduct)",
            Self::NxPrt => "Siemens NX part (.prt)",
            Self::CreoPrt => "Creo Parametric part (.prt)",
            Self::InventorPart => "Autodesk Inventor part (.ipt)",
            Self::InventorAssembly => "Autodesk Inventor assembly (.iam)",
            Self::FreeCad => "FreeCAD document (.FCStd)",
            Self::Rhino => "Rhino 3DM (.3dm)",
            Self::Sat => "ACIS SAT (.sat)",
            Self::Acis => "ACIS SAB/SMT (.sab/.smt)",
            Self::Cadir => "Mechanical 3D Modeling CADIR JSON (.cadir.json)",
            Self::Unknown => "unknown",
        }
    }

    /// File extensions (lowercase, without dot).
    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Step => &["step", "stp", "p21"],
            Self::Iges => &["igs", "iges"],
            Self::Stl => &["stl"],
            Self::Obj => &["obj"],
            Self::Ply => &["ply"],
            Self::ThreeMf => &["3mf"],
            Self::Sldprt => &["sldprt"],
            Self::Sldasm => &["sldasm"],
            Self::CatPart => &["catpart"],
            Self::CatProduct => &["catproduct"],
            Self::NxPrt => &["prt"],
            Self::CreoPrt => &["prt"],
            Self::InventorPart => &["ipt"],
            Self::InventorAssembly => &["iam"],
            Self::FreeCad => &["fcstd"],
            Self::Rhino => &["3dm"],
            Self::Sat => &["sat"],
            Self::Acis => &["sab", "smt"],
            Self::Cadir => &["json"],
            Self::Unknown => &[],
        }
    }

    pub const fn family(self) -> FormatFamily {
        match self {
            Self::Step | Self::Iges => FormatFamily::Exchange,
            Self::Stl | Self::Obj | Self::Ply | Self::ThreeMf => FormatFamily::Mesh,
            Self::Sldprt
            | Self::Sldasm
            | Self::CatPart
            | Self::CatProduct
            | Self::NxPrt
            | Self::CreoPrt
            | Self::InventorPart
            | Self::InventorAssembly
            | Self::FreeCad
            | Self::Rhino
            | Self::Sat
            | Self::Acis => FormatFamily::Native,
            Self::Cadir => FormatFamily::Cadir,
            Self::Unknown => FormatFamily::Unknown,
        }
    }

    /// True when the file is a triangle mesh format understood natively by
    /// `mechanical3d-core` without the B-rep engine.
    pub const fn is_mesh(self) -> bool {
        matches!(self, Self::Stl | Self::Obj | Self::Ply | Self::ThreeMf)
    }
}

impl fmt::Display for FileFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Reads up to `n` leading bytes of a file (never fails hard).
pub fn read_head(path: &Path, n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    let Ok(mut f) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut total = 0;
    while total < n {
        match f.read(&mut buf[total..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => total += k,
        }
    }
    buf.truncate(total);
    buf
}

fn ext_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Detects a file format from magic bytes first, then the extension.
pub fn detect_format(path: &Path) -> FileFormat {
    let head = read_head(path, 4096);
    let ext = ext_of(path);

    // --- content-first detection -------------------------------------------
    if head.starts_with(b"ISO-10303-21") {
        return FileFormat::Step;
    }
    if head.len() >= 80 && (head[72] == b'S' || head[72] == b'C') && looks_like_iges(&head) {
        return FileFormat::Iges;
    }
    if head.starts_with(b"ply") && (head.starts_with(b"ply\n") || head.starts_with(b"ply\r\n")) {
        return FileFormat::Ply;
    }
    if head.starts_with(b"V5_CFV2") {
        return if ext == "catproduct" {
            FileFormat::CatProduct
        } else {
            FileFormat::CatPart
        };
    }
    if head.starts_with(b"SPLM") || head.starts_with(b"HEADER") || head.starts_with(b"SPLMSSTR") {
        return FileFormat::NxPrt;
    }
    if head.starts_with(b"ACIS") || head.starts_with(b"ASM BinaryFile") {
        return if ext == "sab" || ext == "smb" {
            FileFormat::Acis
        } else {
            FileFormat::Sat
        };
    }
    if head.starts_with(b"PK\x03\x04") {
        return match ext.as_str() {
            "3mf" => FileFormat::ThreeMf,
            "fcstd" => FileFormat::FreeCad,
            _ => FileFormat::ThreeMf,
        };
    }
    // Mesh sniffing only applies when the extension does not already name a
    // native or exchange CAD format: SolidWorks/CATIA/NX files are binary
    // containers whose bytes at offset 80 can accidentally look like an STL
    // triangle count.
    let ext_is_native = matches!(
        ext.as_str(),
        "sldprt"
            | "sldasm"
            | "catpart"
            | "catproduct"
            | "prt"
            | "ipt"
            | "iam"
            | "fcstd"
            | "3dm"
            | "sat"
            | "sab"
            | "smt"
    );
    if !ext_is_native {
        if looks_like_ascii_stl(&head) {
            return FileFormat::Stl;
        }
        let file_len = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if looks_like_binary_stl(&head, file_len) {
            return FileFormat::Stl;
        }
        if looks_like_obj(&head) {
            return FileFormat::Obj;
        }
    }

    // --- extension fallback -------------------------------------------------
    match ext.as_str() {
        "step" | "stp" | "p21" => FileFormat::Step,
        "igs" | "iges" => FileFormat::Iges,
        "stl" => FileFormat::Stl,
        "obj" => FileFormat::Obj,
        "ply" => FileFormat::Ply,
        "3mf" => FileFormat::ThreeMf,
        "sldprt" => FileFormat::Sldprt,
        "sldasm" => FileFormat::Sldasm,
        "catpart" => FileFormat::CatPart,
        "catproduct" => FileFormat::CatProduct,
        "ipt" => FileFormat::InventorPart,
        "iam" => FileFormat::InventorAssembly,
        "prt" => {
            // NX and Creo share `.prt`; the magic check above settles NX.
            if head.starts_with(b"\xD0\xCF\x11\xE0") {
                FileFormat::NxPrt
            } else {
                FileFormat::CreoPrt
            }
        }
        "fcstd" => FileFormat::FreeCad,
        "3dm" => FileFormat::Rhino,
        "sat" => FileFormat::Sat,
        "sab" | "smt" | "smb" => FileFormat::Acis,
        "json" => {
            if head
                .iter()
                .find(|b| !b.is_ascii_whitespace())
                .is_some_and(|b| *b == b'{')
            {
                FileFormat::Cadir
            } else {
                FileFormat::Unknown
            }
        }
        _ => FileFormat::Unknown,
    }
}

fn looks_like_iges(head: &[u8]) -> bool {
    // IGES records are 80 columns; column 73 (0-based 72) carries the section
    // letter: S(tart), G(lobal), D(irectory), P(arameter), T(erminate).
    head.len() >= 80 && matches!(head[72], b'S' | b'G' | b'D' | b'P' | b'T')
}

fn looks_like_ascii_stl(head: &[u8]) -> bool {
    // Lossy decoding tolerates a prefix that ends in the middle of a UTF-8
    // character in the `solid` name; strict `from_utf8` would reject a valid
    // ASCII STL solely because byte 512 split a multibyte character.
    let text = String::from_utf8_lossy(&head[..head.len().min(512)]);
    let trimmed = text.trim_start();
    trimmed.starts_with("solid") && (text.contains("facet") || text.contains("endsolid"))
}

fn looks_like_binary_stl(head: &[u8], file_len: u64) -> bool {
    if head.len() < 84 {
        return false;
    }
    let n = u32::from_le_bytes([head[80], head[81], head[82], head[83]]) as u64;
    // A binary STL is exactly 84 + 50*n bytes. Some exporters put "solid" in
    // the 80-byte binary header, so do not reject that prefix once the exact
    // size matches; arbitrary containers (OLE .sldprt, .prt, archives) still
    // cannot match the exact byte count by accident.
    n > 0 && file_len == 84 + 50 * n
}

fn looks_like_obj(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&head[..head.len().min(1024)]);
    let mut has_v = false;
    let mut has_f = false;
    for line in text.lines().take(64) {
        // OBJ directives are whitespace-delimited (`v	...` / `f ...`).
        match line.split_whitespace().next() {
            Some("v") => has_v = true,
            Some("f") => has_f = true,
            _ => {}
        }
    }
    has_v && has_f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_are_lowercase() {
        for f in [FileFormat::Step, FileFormat::Sldprt, FileFormat::ThreeMf] {
            assert!(f.extensions().iter().all(|e| *e == e.to_ascii_lowercase()));
        }
    }

    #[test]
    fn detects_binary_stl_even_when_header_starts_with_solid() {
        let dir = std::env::temp_dir().join(format!(
            "mechanical3d-format-solid-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("part.bin");
        let mut bytes = vec![0u8; 84];
        bytes[..20].copy_from_slice(b"solid binary header ");
        bytes[80..84].copy_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 50]);
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(detect_format(&path), FileFormat::Stl);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ascii_stl_detection_tolerates_utf8_split_at_probe_boundary() {
        let dir = std::env::temp_dir().join(format!(
            "mechanical3d-format-utf8-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("part.dat");
        let mut bytes = b"solid demo facet ".to_vec();
        bytes.resize(511, b' ');
        bytes.extend_from_slice("模型".as_bytes());
        bytes.extend_from_slice(b"\nendsolid demo\n");
        assert!(std::str::from_utf8(&bytes[..512]).is_err());
        std::fs::write(&path, &bytes).unwrap();
        assert_eq!(detect_format(&path), FileFormat::Stl);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
