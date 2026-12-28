# Prior art & inspiration (借鉴与同类项目)

Mechanical 3D Modeling is an independent pure-Rust project, but it stands on the
shoulders of the open-source mechanical-engineering ecosystem. This page lists
the projects that inspired its design and tells you exactly *what* we borrow
from each — and what is different here.

The list was compiled from Zzaro's thread
["SOLIDWORKS IS COOKED"](https://x.com/mrzzaro/status/2136871627098923057)
(15 GitHub repos that turn an AI coding agent into a mechanical-engineering
assistant), plus the codec stack we build on.

## Direct inspiration for Mechanical 3D Modeling

| Project | What it is | What we borrow | What is different in Mechanical 3D Modeling |
| ------- | ---------- | -------------- | --------------------------------- |
| [solidcraft](https://github.com/tangency-labs/solidcraft) | Open-source parametric CAD engine in Rust with MCP support for AI agents | Same bet: Rust + parametric modeling + MCP as the AI interface; "preserve the editable parametric source" | Mechanical 3D Modeling focuses on **reading the files engineers already have** (SolidWorks / CATIA V5 / NX / STEP / IGES) and on an LLM-friendly declarative JSON recipe, plus revision diffing (`compare`) |
| [CadQuery](https://github.com/CadQuery/cadquery) | Python-scripted parametric CAD that exports STEP | "Code is the CAD model": text → exact STEP | Recipe JSON instead of Python — no interpreter, runs as a single Rust binary, callable over MCP |
| [build123d](https://github.com/build123d/build123d) | Python builder API for mechanical parts (shafts, bearing seats, mounting plates) | The vocabulary of engineering features (plate, boss, bore, hole patterns) drives `examples/` and the roadmap | Pure Rust, one self-contained binary |
| [cq_gears](https://github.com/meadiode/cq_gears) | Parametric helical, bevel, herringbone gears and planetary gearsets (Python) | Inspiration for **parametric gears** as first-class recipe ops (involute spur gear implemented as recipe op `gear`, see `docs/recipe.md` and `examples/gear_spur.json`); helical/bevel/planetary on the roadmap | Native Rust geometry in the same recipe language as the rest of the part — a gear can be boolean-unioned, cut and measured directly |
| [py_gearworks](https://github.com/GarryBGoode/py_gearworks) | Geometrically accurate gears and gear pairs on build123d | Emphasis on correct involute math (pitch/base/addendum/dedendum circles, pressure angle) | Same involute equations implemented inside the recipe builder |
| [freecad.gears](https://github.com/looooo/freecad.gears) | Involute gears, worm gears, racks, bevels inside FreeCAD | Feature coverage list for future gear work | — |
| [FreeCAD](https://github.com/FreeCAD/FreeCAD) | Full open-source CAD environment (Python automation, drawings, CAM) | The "open source can do pro CAD" proof point | Not a GUI; an engine for agents and scripts |
| [OpenSCAD](https://github.com/openscad/openscad) | Script-based solid modeling | Declarative CSG modeling for everyone | Real B-rep (exact STEP) instead of mesh output |

## Simulation, visualization, CAM (roadmap & interop)

| Project | What it is | How it connects to Mechanical 3D Modeling |
| ------- | ---------- | ------------------------------- |
| [Three.js](https://github.com/mrdoob/three.js) | WebGL 3D for interactive mechanical animations | Exported meshes (STL/OBJ/PLY/3MF) load directly; **GLB/glTF export** is on the v0.3 roadmap for one-file Three.js scenes |
| [CalculiX](https://github.com/Dhondtguido/CalculiX) | Open-source FEM solver (deformation, stress) | Exact B-rep measure + STEP export feed a CalculiX/FEA hand-off (roadmap: stress budget checks) |
| [OpenMill](https://github.com/charlatanshost/OpenMill) | Rust 5-axis CAM platform | Proof that Rust reaches CAM; CAM toolpaths are a non-goal for v0.1 |
| [OpenCAMLib](https://github.com/aewallin/opencamlib) | Cutter-contact points and 3D milling toolpaths | STEP from `create` can be fed to external CAM |
| [Kiri:Moto](https://github.com/GridSpace/grid-apps) | Browser CAM/slicer | Mesh output (STL/3MF) is directly consumable |
| [LinuxCNC](https://github.com/LinuxCNC/linuxcnc) | Machine motion control | Downstream of CAM, out of scope |
| [Universal G-Code Sender](https://github.com/winder/Universal-G-Code-Sender) | G-code sender / visualizer | Downstream of CAM, out of scope |

## The workflow insight we adopt

The thread ends with the part that matters most for an AI-era CAD tool:

> "The biggest unlock is teaching Claude how to check its own engineering work:
> persistent project instructions, automated geometry checks, independent code
> review, correction loops."

Mechanical 3D Modeling is built around that loop:

1. **Persistent project instructions** — `AGENTS.md` at the repository root
   tells any coding agent how the codebase is organized and what the rules are.
2. **Automated geometry checks** — after every `create`, run `inspect` and
   `measure` on the resulting STEP: topology counts, cylinder diameters (hole
   table), volume/area/bbox, watertightness. `compare` diffs two revisions
   body by body. All of it is available as MCP tools so the agent can verify
   its own model before showing it to you.
3. **Correction loops** — the recipe language is small and validated; a failed
   boolean or impossible fillet returns a precise kernel error, so the agent
   can adjust numbers and rebuild.

## Our codec foundation

Native SolidWorks / CATIA V5 / Siemens NX / STEP / IGES decoding is provided
by the pure-Rust [cadmpeg](https://github.com/cadmpeg/cadmpeg) codec stack
(Apache-2.0); exact parametric modeling uses
[cad-kernel](https://crates.io/crates/cad-kernel) (MIT OR Apache-2.0).
Mechanical 3D Modeling is the orchestration layer: CLI, MCP server, recipe language,
measurement/diff reports and the agent-oriented output contract.

## Attribution

All third-party names and projects are the property of their respective
owners. Links are provided for reference; Mechanical 3D Modeling does not include code
from these projects (except the two crates listed as dependencies in
`Cargo.toml` and the CC0 test fixtures credited in `tests/fixtures/README.md`).