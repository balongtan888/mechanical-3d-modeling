# Recipe language (text-to-CAD)

A **recipe** is a small JSON document describing a mechanical part as a CSG /
feature tree. `mechanical3d create` (or the MCP tool `create_model`) evaluates it
with the exact B-rep kernel and writes a real STEP file — plus an optional
triangle mesh. This is the "text-to-CAD" surface of Mechanical 3D Modeling: an LLM can
generate a recipe, and get back an editable, measurable, manufacturable solid.

Get a machine-readable summary at any time:

```bash
mechanical3d recipe schema     # schema-style JSON description + worked example
mechanical3d recipe example    # the built-in demo recipe (mounting plate)
```

## Top level

```json
{
  "name": "mounting_plate",
  "unit": "mm",
  "density_g_cm3": 7.85,
  "solid": { "op": "box", "min": [0, 0, 0], "max": [100, 60, 12] }
}
```

| field           | required | meaning                                            |
| --------------- | -------- | -------------------------------------------------- |
| `name`          | no       | part name written into the STEP product header     |
| `unit`          | no       | must be `"mm"` (v0.1); default `"mm"`              |
| `density_g_cm3` | no       | density for mass output (steel 7.85, Al 2.70, Ti 4.51) |
| `solid`         | yes      | root node                                          |

All lengths are millimetres. All vectors are `[x, y, z]`.

## Nodes

Every node is an object with an `"op"` tag.

### Primitives

| op | fields | notes |
| -- | ------ | ----- |
| `box` | `min`, `max` | axis-aligned; `max > min` on every axis |
| `cylinder` | `base`, `axis`, `radius`, `height` | right circular cylinder from `base` along `axis` (axis is normalised; need not be unit length) |
| `cone` | `base`, `axis`, `r0`, `r1`, `height` | frustum: radius `r0` at `base`, `r1` at `base + axis·height`; either radius may be 0 (not both) |
| `sphere` | `center`, `radius` | |
| `torus` | `center`, `axis`, `major_radius`, `minor_radius` | `minor_radius < major_radius` |
| `square_prism` | `origin`, `normal`, `half`, `height` | square profile of half-width `half` through `origin` in the plane ⟂ `normal`, extruded `height` along `normal` (bolt heads, nuts, keys) |

### Booleans

| op | fields | result |
| -- | ------ | ------ |
| `union` | `a`, `b` | `a ∪ b` |
| `cut` | `a`, `b` | `a − b` |
| `intersect` | `a`, `b` | `a ∩ b` |

`a` and `b` are nested nodes. Note that `a` and `b` are **single nodes**, so a
cut with several tools is written as nested `union`s (see the example below).

### Features and transforms

| op | fields | notes |
| -- | ------ | ----- |
| `round` | `solid`, `edges`, `radius` | fillet/round the selected edges. `edges` is `"all"` (default) or a list of edge indices. Edge indices follow the kernel's edge order of `solid`; use `mechanical3d inspect` on an intermediate STEP to discover them, or `"all"` for boxes. |
| `translate` | `solid`, `by` | rigid translation by vector `by` |
| `rotate` | `solid`, `origin`, `axis`, `angle_deg` | right-hand rotation about the line through `origin` along `axis`; angle in **degrees** |
| `pattern_linear` | `solid`, `count`, `offset` | union of `count` (2–500) copies, copy `k` translated by `k · offset` — bolt rows / slots / repeated ribs |
| `pattern_polar` | `solid`, `center`, `axis`, `count`, `total_angle_deg` | union of `count` (2–500) copies rotated about the line through `center` along `axis`. `total_angle_deg` defaults to `360` (full turn, step = `360 / count`); a partial sweep `(0, 360)` spans both endpoints (step = `total_angle / (count - 1)`) — bolt circles / flanges |

### Patterns (`pattern_linear` / `pattern_polar`)

Patterns repeat any nested `solid` node and union the copies into one solid, so
they work both as positive features (bosses, fins) and as boolean tools (hole
rows / bolt circles):

```json
{
  "op": "pattern_polar",
  "solid": { "op": "cylinder", "base": [45, 0, -1], "axis": [0, 0, 1], "radius": 5, "height": 40 },
  "center": [0, 0, 0],
  "axis": [0, 0, 1],
  "count": 6
}
```

A full example is `examples/pattern_flange.json`: a Ø120 × 15 flange with a
Ø50 bore and six Ø10 holes on a Ø90 bolt circle, written with one
`pattern_polar` instead of five hand-nested `union`s.

## Worked example: mounting plate

The built-in example (`mechanical3d create --example`) — a 100 × 60 × 12 mm plate
with a Ø36 × 10 boss, a Ø16 through bore and four Ø9 (M9 clearance) holes:

```json
{
  "name": "mounting_plate",
  "unit": "mm",
  "density_g_cm3": 7.85,
  "solid": {
    "op": "cut",
    "a": {
      "op": "union",
      "a": { "op": "box", "min": [0, 0, 0], "max": [100, 60, 12] },
      "b": { "op": "cylinder", "base": [50, 30, 12], "axis": [0, 0, 1], "radius": 18, "height": 10 }
    },
    "b": {
      "op": "union",
      "a": { "op": "cylinder", "base": [50, 30, -1], "axis": [0, 0, 1], "radius": 8, "height": 40 },
      "b": {
        "op": "union",
        "a": { "op": "cylinder", "base": [12, 12, -1], "axis": [0, 0, 1], "radius": 4.5, "height": 30 },
        "b": {
          "op": "union",
          "a": { "op": "cylinder", "base": [88, 12, -1], "axis": [0, 0, 1], "radius": 4.5, "height": 30 },
          "b": {
            "op": "union",
            "a": { "op": "cylinder", "base": [12, 48, -1], "axis": [0, 0, 1], "radius": 4.5, "height": 30 },
            "b": { "op": "cylinder", "base": [88, 48, -1], "axis": [0, 0, 1], "radius": 4.5, "height": 30 }
          }
        }
      }
    }
  }
}
```

Build it:

```bash
mechanical3d create --example -o mounting_plate.step --mesh mounting_plate.stl
```

The command prints the resulting volume, area, bounding box, triangle count
and mass, and writes an exact STEP file (and optionally STL/OBJ/PLY/3MF).

## Gear node (`gear`)

Full-depth involute spur gear (no profile shift), extruded along `axis`.

```json
{ "op": "gear", "center": [0,0,0], "axis": [0,0,1], "module": 2.0, "teeth": 20,
  "thickness": 12.0, "pressure_angle_deg": 20.0, "bore_radius": 8.0 }
```

- `module` > 0: pitch diameter = `module * teeth`.
- `teeth`: integer 5–400.
- `thickness` > 0: face width along `axis`.
- `pressure_angle_deg`: optional, default 20 (allowed 14–35).
- `bore_radius`: optional central through-bore; must be smaller than the root
  radius `module * teeth / 2 - 1.25 * module`.

Geometry: addendum = `1.0 * module`, dedendum = `1.25 * module`. Each flank is
a true involute sampled at 12 points from base circle (or root circle when the
root is below the base circle, joined by a radial segment) to the tip circle,
tip and root arcs included; the closed polyline is extruded into an exact B-rep.
Typical volume ≈ `π * (pitch_radius)^2 * thickness` minus tooth-space material
(root radius region) minus the bore — always verify with `measure`.

Example recipe: `examples/gear_spur.json` (m2, z20, 20°, 12 mm, Ø16 bore).
Helical / bevel / internal / planetary gears are on the roadmap.

## Tips for AI agents writing recipes

1. **Model in millimetres, positive coordinates**, part sitting on Z = 0.
2. **Drill holes by cutting through-cylinders** that extend 1 mm beyond both
   faces (as in the example) — this avoids coplanar boolean faces.
3. **One tool per cut**: since `cut` takes one `b`, nest `union`s or apply
   successive `cut`s.
4. **Round after booleans**: apply `round` to the finished solid, or leave it
   off when unsure of edge indices.
5. **Verify**: after `create`, run `mechanical3d inspect part.step --json` and
   `mechanical3d measure part.step --json` to confirm volume, bbox and hole
   diameters. `inspect` lists every cylindrical face diameter.
6. **Densities** (g/cm³): steel 7.85, stainless 7.93, cast iron 7.20,
   aluminium 2.70, titanium 4.51, brass 8.50, copper 8.96, POM 1.41, ABS 1.04.

## Limits in v0.2

- Only `mm`; no parameters/expressions/variables (write concrete numbers).
- No sketch/extrude/revolve/sweep/loft; the primitive set above plus booleans,
  rounds and rigid transforms.
- Rounding needs a radius the kernel can resolve on the selected edges; an
  impossible radius returns a kernel error (try a smaller radius).
- Exact booleans can be slow or fail on tangent/degenerate contacts. Offsets of
  1 mm (see tip 2) avoid most of them.