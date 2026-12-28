# AGENTS.md — notes for AI coding agents working on this repository

Mechanical 3D Modeling (机械三维建模) is a pure-Rust, AI-native mechanical 3D CAD toolkit.
This file tells AI agents (Codex, Cursor, ...) and human
maintainers how the project is organized and what the rules are.

## Repository map

```
crates/mechanical3d-core   format detection, mesh + 4 mesh formats, mass props, STEP census
crates/mechanical3d-cad    cadmpeg bridge: decode / measure / tessellate / compare / export / recipe
crates/mechanical3d-cli    `mechanical3d` binary: CLI subcommands + MCP stdio server (src/mcp.rs)
docs/                  architecture.md, formats.md, recipe.md, mcp.md, roadmap.md
examples/              ready-to-run recipe JSON files
tests/fixtures/        tiny redistributable sample CAD files
```

Dependency direction: `mechanical3d-cli` → `mechanical3d-cad` → `mechanical3d-core`.
Never add `cadmpeg`/`cad-kernel` dependencies to `mechanical3d-core`.

## Build & test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo run -p mechanical3d-cli -- inspect tests/fixtures/cube.step
```

The first build compiles the `cadmpeg` codec stack; give it several minutes
on a 2-core machine (use `-j2`). Do not run multiple cargo builds at once.

## Coding rules

- Pure Rust only; no FFI to C/C++ CAD kernels, no Python.
- Public JSON outputs are a compatibility surface: add fields, don't rename or
  remove them without a changelog entry.
- Any approximation, refused face, decode loss or unsupported transformation
  must be reported in the output (`losses`, `note`, `faces_refused`, ...) —
  never silently dropped.
- Units: model length is **millimetres**, volume mm³, area mm², density
  g/cm³, mass kg, inertia kg·m².
- Every new MCP tool must be added to `tools_list()` in
  `crates/mechanical3d-cli/src/mcp.rs` and documented in `docs/mcp.md`.
- Recipe node additions go into `Node` + `validate_node()` + `build_node()`
  in `crates/mechanical3d-cad/src/recipe.rs` and `docs/recipe.md`.

## Useful commands

```bash
# run the MCP server (newline-delimited JSON-RPC on stdio)
cargo run -p mechanical3d-cli -- mcp

# inspect a native file
cargo run -p mechanical3d-cli -- inspect path/to/part.sldprt --json

# build the demo part to STEP + STL
cargo run -p mechanical3d-cli -- create --example -o out/mounting_plate.step --mesh out/mounting_plate.stl
```

## Known limitations (v0.1)

See `docs/roadmap.md`. Highlights: assembly instances are measured/tessellated
in model space (occurrence transforms are not applied to exported meshes);
mesh → STEP is refused; only `mm` recipes; Creo/Inventor/ACIS/FreeCAD/Rhino
codecs are not compiled in the default build.
