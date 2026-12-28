# Architecture

Mechanical 3D Modeling (机械三维建模) is a three-layer Rust workspace. Each layer has a
single responsibility and a strict dependency direction:

```
mechanical3d-cli  ──▶  mechanical3d-cad  ──▶  mechanical3d-core
(CLI + MCP)        (B-rep engine)      (formats, meshes, math)
```

```
mechanical3d-cad/
├── Cargo.toml                     workspace root
├── crates/
│   ├── mechanical3d-core/             no CAD-kernel dependency, fast to build
│   │   ├── format.rs              magic-number + extension detection
│   │   ├── mesh.rs                Mesh, BBox, mass properties (inertia tensor)
│   │   ├── mesh_io.rs             STL (bin/ascii), OBJ, PLY, 3MF read/write
│   │   └── step_census.rs         lightweight STEP Part 21 census
│   ├── mechanical3d-cad/
│   │   ├── decode.rs              cadmpeg decode, container inspection, B-rep encode
│   │   ├── measure.rs             exact B-rep measurement, mesh measurement
│   │   ├── tessellate.rs          B-rep → triangle mesh (cadmpeg Tessellator)
│   │   ├── inspect.rs             combined "what is this file" report
│   │   ├── compare.rs             revision diff (volume/area/bbox/bodies)
│   │   ├── export.rs              format conversion dispatcher
│   │   ├── recipe.rs              JSON CSG recipe → cad-kernel B-rep → STEP/mesh
│   │   └── formats.rs             capability table
│   └── mechanical3d-cli/
│       ├── main.rs                clap subcommands
│       ├── text.rs                human-readable output
│       └── mcp.rs                 MCP stdio server (JSON-RPC 2.0)
├── docs/                          this documentation set
├── examples/                      sample recipes
├── tests/fixtures/                small redistributable sample CAD files
└── scripts/mcp_smoke.sh           end-to-end MCP stdio smoke test
```

## Reading path

```
file bytes
   │
   ├─ mechanical3d-core::format::detect_path()      extension + magic number
   │
   ▼
cadmpeg InputCatalog::with_builtins()
   ├─ resolve_seekable_source()                 opens the file
   ├─ decode_with_context(DecodeOptions)        native/exchange decoder
   │      └─ (CadIr, DecodeReport, SourceFidelity)
   │            ├─ report.geometry_transferred() → exact B-rep available
   │            └─ report.container_only()       → structure only (no B-rep)
   ▼
┌───────────────────────┬──────────────────────────────┐
│ exact B-rep available │ mesh-only file (STL/OBJ/…)   │
├───────────────────────┼──────────────────────────────┤
│ Measurer::measure    │ mechanical3d_core::mesh_io::read │
│ Tessellator::faces   │ Mesh + mass_properties       │
│ encoder → STEP/IGES  │                              │
└───────────────────────┴──────────────────────────────┘
```

- **Exact path** (STEP, IGES, SolidWorks, CATIA V5, NX): `cadmpeg` decodes
  boundary-representation geometry; `Measurer` gives exact volume, area,
  centroid and per-face information; `Tessellator` produces triangle meshes
  for STL/OBJ/PLY/3MF export.
- **Mesh path** (STL, OBJ, PLY, 3MF): `mechanical3d-core` parses the mesh and
  computes mass properties by tetrahedron integration (signed volume, surface
  area, centroid, inertia tensor). Meshes cannot be turned into STEP.
- **Container path**: files that decode as metadata/feature structure without
  geometry are inspected for structure, and any conversion request fails with
  an explicit message instead of writing an empty model.

## Modeling path (recipe → exact STEP)

```
recipe JSON ──validate──▶ Node tree
                              │
                              ▼
        cad-kernel build::{block, prism+disc, prism+square, cone, sphere, torus}
        cad-kernel boolean::combined(Union | Cut | Common)
        cad-kernel rounds::rounded(edges, radius)
        cad-kernel geom::Rigid (translate / rotate)
                              │
                              ▼
                         Brep (exact)
               ├─ props::{volume, area} → report
               ├─ step::write(Fit::Exact) → .step / .stp
               └─ mesh::mesh(chord, angle) → STL / OBJ / PLY / 3MF
```

The recipe language is intentionally small and declarative so that an LLM can
write it reliably (see `docs/recipe.md`). Every operation works on exact
analytic B-rep geometry, not on triangles.

## Output contract

All commands with `--json` (and all MCP tool results) return JSON with stable
field names. Units are fixed:

| quantity            | unit     |
| ------------------- | -------- |
| length, bbox        | mm       |
| area                | mm²      |
| volume              | mm³      |
| density             | g/cm³    |
| mass                | kg       |
| moment of inertia   | kg·m²    |
| angle               | degrees (recipe) / radians (tessellation) |

Diagnostic fields (`losses`, `diagnostics`, `faces_refused`, `note`) are part
of the contract: whatever the decoder could not transfer is reported, never
silently dropped.

## Why these dependencies

| crate        | license          | role                                                        |
| ------------ | ---------------- | ----------------------------------------------------------- |
| `cadmpeg`    | Apache-2.0       | pure-Rust CAD codecs (STEP/IGES/SolidWorks/CATIA/NX) + measurement + tessellation |
| `cad-kernel` | MIT OR Apache-2.0| exact B-rep construction kernel (booleans, fillets, STEP writer) |
| `clap`       | MIT OR Apache-2.0| CLI parsing                                                  |
| `serde`      | MIT OR Apache-2.0| JSON (de)serialization                                       |
| `anyhow`     | MIT OR Apache-2.0| error context                                                |
| `zip`, `roxmltree` (core) | MIT OR Apache-2.0 | 3MF package read/write                              |

There is no C/C++ code in the dependency graph: `cargo build` needs only a
Rust toolchain.