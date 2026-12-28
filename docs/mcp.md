# MCP server

`mechanical3d mcp` runs a **Model Context Protocol** server over stdio
(newline-delimited JSON-RPC 2.0 on stdin/stdout; logs go to stderr). Any MCP
client — Cursor, Windsurf, 豆包工作台, or your own agent —
can then inspect, measure, convert, compare and *create* mechanical CAD
models using natural language.

## Client configuration

`.mcp.json` in the repository root:

```json
{
  "mcpServers": {
    "mechanical3d": {
      "command": "mechanical3d",
      "args": ["mcp"]
    }
  }
}
```

If `mechanical3d` is not on `PATH`, use an absolute path:

```json
{
  "mcpServers": {
    "mechanical3d": {
      "command": "C:\\Users\\you\\AppData\\Local\\Programs\\mechanical3d\\mechanical3d.exe",
      "args": ["mcp"]
    }
  }
}
```

Protocol support: `initialize` (protocol versions `2024-11-05`, `2025-03-26`,
`2025-06-18`), `ping`, `tools/list`, `tools/call`, notifications
(`notifications/initialized`, `notifications/cancelled`, ...). Server info:
`name: mechanical3d-cad`, `title: Mechanical 3D Modeling`.

## Tools

### `list_formats`
No arguments. Returns the capability table (formats, read/write, engine, tier).

### `inspect_model`
`{ "path": "<file>" }`

Returns format, size, container summary, STEP header/entity census, topology
counts (bodies/faces/edges/vertices), surface kinds, per-body rows (volume,
area, faces, surface kinds), bounding box, decode losses.

### `measure_model`
`{ "path": "<file>", "density_g_cm3": 7.85 }`

Returns exact volume (mm³), area (mm²), bbox (mm), per-body volume/area/
centroid, mass (kg). `density_g_cm3` is optional (default steel 7.85).
For STL/OBJ/PLY/3MF inputs, mass properties are computed from the mesh.

### `mesh_model`
`{ "path": "<file>", "output": "<.stl|.obj|.ply|.3mf>", "chord": 0.05, "angle": 0.3, "ascii": false }`

Tessellates a B-rep file (or copies a mesh file) into the mesh format given by
`output`'s extension. `chord` in mm, `angle` in radians.

### `convert_model`
`{ "input": "<file>", "output": "<file>", "chord": 0.05, "angle": 0.3, "ascii": false }`

Converts between any supported formats. B-rep → STEP/IGES exact (via the
encoder), B-rep → mesh (tessellated), mesh → mesh. Mesh → STEP is refused
with a clear error.

### `compare_models`
`{ "a": "<old file>", "b": "<new file>" }`

Revision diff across any supported format pair (STEP vs SLDPRT is fine):
volume/area/bbox deltas, body count changes, per-body added/removed/changed
rows and a one-line verdict.

### `create_model`
`{ "recipe_path": "..." }` **or** `{ "recipe": { ... } }`, plus
`{ "output": "part.step", "mesh_output": "part.stl", "chord": 0.05, "angle": 0.3, "ascii": false }`

Builds an exact B-rep solid from a JSON recipe and writes STEP (required
`output`) and optionally a triangle mesh. Without `recipe`/`recipe_path` the
built-in mounting-plate example is built. Returns volume, area, bbox, triangle
count and mass. See `docs/recipe.md` and the `get_recipe_schema` tool.

### `get_recipe_schema`
No arguments. Returns the recipe language description plus the worked example.

## Example session (stdio)

```
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"demo","version":"0.1"}}}
← {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"mechanical3d-cad","title":"Mechanical 3D Modeling","version":"0.1.0"},"instructions":"..."}}
→ {"jsonrpc":"2.0","method":"notifications/initialized"}
→ {"jsonrpc":"2.0","id":2,"method":"tools/list"}
← {"jsonrpc":"2.0","id":2,"result":{"tools":[...8 tools...]}}
→ {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"create_model","arguments":{"output":"plate.step","mesh_output":"plate.stl"}}}
← {"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{...CreateOut JSON...}"}],"isError":false}}
```

Tool failures are returned as a normal result with `"isError": true` and an
`"Error: ..."` text message (never a protocol error), exactly as the MCP spec
requires.

## Security notes

- The server only touches files you pass in paths; it has no network access.
- Paths may be absolute or relative to the server's working directory.
- `scripts/mcp_smoke.sh` runs an end-to-end self-test of the server (used in CI).