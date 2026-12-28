# Roadmap

Mechanical 3D Modeling 0.1.0 is the first public cut: a working pure-Rust CLI + MCP
server that reads STEP / IGES / SolidWorks / CATIA V5 / Siemens NX / mesh
files, measures them exactly, tessellates and converts them, diffs revisions,
and builds exact parametric parts from JSON recipes.

## v0.1 (shipped)

- [x] Workspace: `mechanical3d-core` / `mechanical3d-cad` / `mechanical3d-cli`
- [x] `inspect`, `measure`, `convert`, `mesh`, `compare`, `create`, `formats`,
      `recipe schema|example`, `mcp`, `version`
- [x] MCP stdio server with 8 tools
- [x] Exact B-rep decoding via `cadmpeg`: STEP (L8), IGES (L9), SolidWorks
      (L4), CATIA V5 (L3), Siemens NX (L3)
- [x] Mesh I/O: STL (binary + ASCII), OBJ, PLY (ASCII), 3MF
- [x] Exact parametric modeling via `cad-kernel`: box, cylinder, cone, sphere,
      torus, square prism, union/cut/intersect, fillet (`round`), rigid
      transforms; exact STEP writer
- [x] STEP Part 21 census (header, entity histogram, cylinder diameters,
      product names, assembly links, units)
- [x] CI: fmt + clippy + test + release build (Linux, macOS, Windows) and an
      MCP stdio smoke test

## v0.2 — richer modeling and better AI ergonomics

- [x] Recipe: involute spur gear op `gear` (module / teeth / pressure angle /
      thickness / optional bore), involute flanks sampled and extruded to exact
      B-rep STEP — see `examples/gear_spur.json`

- [x] Recipe: linear/circular patterns (`pattern_linear`, `pattern_polar`) so
      bolt holes and flanges don't need hand-nested unions — see
      `examples/pattern_flange.json`
- [ ] Recipe: shell/hollow, chamfer, holes as a first-class feature with
      countersink/counterbore
- [ ] Recipe: `parameters` with simple expressions (e.g. `"t": 12`, `"hole_d": "t * 0.6"`)
- [ ] `mechanical3d inspect --brief` / `--holes-only` for token-efficient LLM context
- [ ] MCP resources: expose open documents and computed artifacts as resources
- [ ] MCP prompts: ready-made prompts ("model a flange from this drawing", ...)
- [ ] `compare` GD&T-style report: hole-table diff (added/removed/resized holes)
- [ ] IGES → STEP conversion in one step without measurement

## v0.3 — more formats, assemblies

- [ ] Enable additional pure-Rust codecs present in the `cadmpeg` stack:
      FreeCAD `.FCStd`, Rhino `.3dm`, ACIS SAT/SAB, Inventor
- [ ] Creo Parametric `.prt`/`.asm` (tier upgrade when the codec allows)
- [ ] Assembly occurrence transforms applied to tessellated meshes and
      per-instance volumes (today assembly bodies are reported in model space)
- [ ] Draco/glTF and binary PLY export for web viewers (for Three.js-style
      web viewers; GLB is the priority)
- [ ] FEA hand-off: export a CalculiX `.inp` (mesh + material + loads) from a
      `measure` / `mesh` result and re-import deflection summary
- [ ] Drawing/DXF 2D output (section views, bounding dimensions)

## Engineering self-check loop (AI ergonomics)

- [x] `create_model` → `inspect_model` → `measure_model` verification loop via MCP
- [ ] Automated geometry checks: wall thickness, interference between parts,
      hole/shaft clearance reports baked into `measure`
- [ ] Persistent project instructions recipe (`AGENTS.md` snippet) so an agent
      always verifies volume, bbox and holes before answering

## v1.0 — product-grade

- [ ] Persistent project file (parts + assembly tree + parameters)
- [ ] Feature tree round-trip: load a STEP, recover analytic features where
      possible, edit parameters
- [ ] Constraint/design-intent checks (mass budget, minimum wall thickness)
- [ ] Native desktop viewer (egui/wgpu) sharing the same core
- [ ] Published prebuilt binaries for Linux/macOS/Windows on every release

## Non-goals

- Writing proprietary native files (`.sldprt`, `.CATPart`, `.prt`) — these
  formats are closed; Mechanical 3D Modeling reads them and exports STEP/IGES.
- C/C++ geometry kernel bindings (OpenCASCADE, Parasolid, ACIS). The project
  is pure Rust end to end.
- CAM toolpath generation and FEA solving.

## How to help

Pick an item, open an issue first to discuss the design, and send a PR. See
`CONTRIBUTING.md`.