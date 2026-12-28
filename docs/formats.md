# Supported formats (v0.1)

Mechanical 3D Modeling (机械三维建模) reads and converts mechanical CAD files with a pure
Rust pipeline. This page describes each format, what is decoded, the engine,
and the conformance tier reported by `mechanical3d formats`.

## Read / write matrix

| Format | Extensions | Read | Write | Engine |
| ------ | ---------- | ---- | ----- | ------ |
| STEP AP203/AP214/AP242 | `.step` `.stp` `.p21` | ✓ | ✓ | cadmpeg |
| IGES 5.3 | `.igs` `.iges` | ✓ | ✓ | cadmpeg |
| SolidWorks part / assembly | `.sldprt` `.sldasm` | ✓ | – | cadmpeg |
| CATIA V5 part / product | `.CATPart` `.CATProduct` | ✓ | – | cadmpeg |
| Siemens NX part | `.prt` | ✓ | – | cadmpeg |
| STL (binary / ASCII) | `.stl` | ✓ | ✓ | mechanical3d-core |
| OBJ | `.obj` | ✓ | ✓ | mechanical3d-core |
| PLY (ASCII) | `.ply` | ✓ | ✓ | mechanical3d-core |
| 3MF | `.3mf` | ✓ | ✓ | mechanical3d-core |

## Conformance tiers

The tier is the highest level of geometry the codec can transfer for that
format (higher = more exact information preserved):

- **L9 / L8 (exchange)**: IGES / STEP — exact B-rep (analytic + NURBS).
- **L4 (SolidWorks)**: exact B-rep faces, topology and assembly structure for
  commonly used features.
- **L3 (CATIA V5 / Siemens NX)**: B-rep with partial feature/topology
  coverage; decode losses are reported in `losses`.
- **Container-only**: files that decode without geometry are reported as
  structure/metadata; conversion is refused rather than writing an empty model.

## Format detection

`mechanical3d-core::format` detects formats content-first: a magic-number check
runs before the extension fallback, so a misnamed `.step` that is really binary
STL (or a `.SLDPRT` that starts with the OLE header) is identified correctly.
Binary STL sniffing requires `file_size == 84 + 50 * triangles` and is skipped
for native CAD extensions (`.sldprt`, `.sldasm`, `.CATPart`, `.CATProduct`,
`.prt`, `.ipt`, `.iam`, `.fcstd`, `.3dm`, `.sat`, `.sab`, `.smt`).

## Units

- Model length: **mm**; area mm²; volume mm³; density g/cm³; mass kg;
  inertia kg·m².
- STEP / IGES length units are read from the file header and converted to mm
  when needed.
- 3MF build transforms and its unit attribute are applied on read.

## Losses and diagnostics

Every decode returns a `losses` list (`area`, `volume`, `reason`, ...) and a
`diagnostics` block. Nothing is silently dropped: if a face is refused, a
surface is approximated or a container has no geometry, the report says so.

## Known limits (v0.1)

- Creo, Inventor, ACIS SAT/SAB, FreeCAD `.FCStd`, Rhino `.3dm` codecs are not
  compiled into the default build (see `docs/roadmap.md`).
- Mesh → STEP conversion is refused (meshes carry no B-rep).
- Writing proprietary native formats (`.sldprt`, `.CATPart`, `.prt`) is out of
  scope; write STEP or IGES instead.
