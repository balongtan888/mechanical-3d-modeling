//! Minimal, spec-compliant MCP (Model Context Protocol) stdio server.
//!
//! Transport: newline-delimited JSON-RPC 2.0 on stdin/stdout (the MCP stdio
//! transport). Logs go to stderr only. Supports `initialize`, `ping`,
//! `tools/list`, `tools/call` and the standard notifications.

use anyhow::Result;
use mechanical3d_cad::inspect::inspect_path;
use mechanical3d_cad::measure::measure_path;
use mechanical3d_cad::recipe::{
    create_from_recipe, example_recipe, load_recipe, parse_recipe, recipe_schema, CreateTargets,
};
use mechanical3d_cad::{compare_paths, export_path, supported_formats, TessellateOptions, VERSION};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

pub fn serve() -> Result<()> {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    eprintln!("mechanical3d mcp server {VERSION} ready (stdio)");
    for line in BufReader::new(stdin.lock()).lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let resp = json!({
                    "jsonrpc": "2.0", "id": null,
                    "error": {"code": -32700, "message": format!("Parse error: {e}")}
                });
                writeln!(out, "{resp}")?;
                out.flush()?;
                continue;
            }
        };
        if let Some(resp) = handle_message(&msg) {
            writeln!(out, "{}", serde_json::to_string(&resp)?)?;
            out.flush()?;
        }
    }
    Ok(())
}

fn handle_message(msg: &Value) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    // Requests without an id are notifications; never answer them (unless they
    // are malformed requests that still carry an id).
    match method {
        "initialize" => id.map(|id| {
            let requested = msg
                .get("params")
                .and_then(|p| p.get("protocolVersion"))
                .and_then(|v| v.as_str())
                .unwrap_or("2024-11-05");
            let version = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => requested,
                _ => "2025-06-18",
            };
            ok(id, json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "mechanical3d-cad", "title": "Mechanical 3D Modeling", "version": VERSION },
                "instructions": "Mechanical 3D Modeling (机械三维建模) — AI-native mechanical 3D CAD tools. Use inspect_model to understand a CAD file (STEP/IGES/SolidWorks .sldprt/.sldasm/CATIA V5 .CATPart/.CATProduct/Siemens NX .prt/STL/OBJ/PLY/3MF), measure_model for exact volume/area/bbox/mass, mesh_model or convert_model to export, compare_models for revision diffs, and create_model with a recipe (see get_recipe_schema) to build exact B-rep parts from JSON and export STEP/mesh. File paths may be absolute or relative to the server working directory."
            }))
        }),
        "notifications/initialized" | "notifications/cancelled" | "notifications/progress" => None,
        "ping" => id.map(|id| ok(id, json!({}))),
        "tools/list" => id.map(|id| ok(id, json!({ "tools": tools_list() }))),
        "tools/call" => {
            let Some(id) = id else { return None };
            let name = msg
                .get("params")
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("");
            let args = msg
                .get("params")
                .and_then(|p| p.get("arguments"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(name, &args) {
                Ok(result) => Some(ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&result).unwrap_or_default() }],
                        "isError": false
                    }),
                )),
                Err(e) => Some(ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": format!("Error: {e}") }],
                        "isError": true
                    }),
                )),
            }
        }
        other => {
            // Unknown notification → ignore; unknown request → JSON-RPC error.
            id.map(|id| {
                json!({
                    "jsonrpc": "2.0", "id": id,
                    "error": {"code": -32601, "message": format!("Method not found: {other}")}
                })
            })
        }
    }
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn tools_list() -> Vec<Value> {
    vec![
        tool(
            "list_formats",
            "List CAD formats supported by this build (read/write, engine, conformance tier).",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        tool(
            "inspect_model",
            "Inspect a CAD file: format, STEP header/entity census, exact topology counts, surface kinds (plane/cylinder/cone/sphere/torus/BSpline), cylinder diameters (hole table), per-body volumes, bounding box and decode diagnostics. Works for STEP, IGES, SolidWorks .sldprt/.sldasm, CATIA V5 .CATPart/.CATProduct, Siemens NX .prt, STL, OBJ, PLY, 3MF.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Path to the CAD file" } },
                "required": ["path"], "additionalProperties": false
            }),
        ),
        tool(
            "measure_model",
            "Measure a CAD file: exact volume (mm³), surface area (mm²), bounding box, per-body volume/area/centroid, mass and density. B-rep files use exact B-rep measurement; mesh files use mesh mass properties. Default density is 7.85 g/cm³ (steel).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to the CAD file" },
                    "density_g_cm3": { "type": "number", "description": "Material density in g/cm³ (default 7.85 steel; aluminium 2.70, titanium 4.51, POM 1.41)" }
                },
                "required": ["path"], "additionalProperties": false
            }),
        ),
        tool(
            "mesh_model",
            "Tessellate a B-rep CAD file (or read a mesh file) and write a triangle mesh to STL/OBJ/PLY/3MF. The output format is inferred from the output path extension. Tune chord (mm, default 0.05) and angle (radians, default 0.3) for accuracy vs size.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Input CAD file" },
                    "output": { "type": "string", "description": "Output path ending in .stl, .obj, .ply or .3mf" },
                    "chord": { "type": "number", "description": "Chordal tolerance in mm (default 0.05)" },
                    "angle": { "type": "number", "description": "Angular tolerance in radians (default 0.3)" },
                    "ascii": { "type": "boolean", "description": "Write ASCII STL when the output is .stl (default false = binary)" }
                },
                "required": ["path", "output"], "additionalProperties": false
            }),
        ),
        tool(
            "convert_model",
            "Convert between CAD formats. B-rep inputs (STEP/IGES/SolidWorks/CATIA/NX) can become STEP, IGES, STL, OBJ, PLY or 3MF; mesh inputs convert between mesh formats. The output format is inferred from the output path extension.",
            json!({
                "type": "object",
                "properties": {
                    "input": { "type": "string", "description": "Input file" },
                    "output": { "type": "string", "description": "Output path (.step/.stp/.igs/.iges/.stl/.obj/.ply/.3mf)" },
                    "chord": { "type": "number", "description": "Chordal tolerance in mm for mesh outputs (default 0.05)" },
                    "angle": { "type": "number", "description": "Angular tolerance in radians for mesh outputs (default 0.3)" },
                    "ascii": { "type": "boolean", "description": "Write ASCII STL when the output is .stl" }
                },
                "required": ["input", "output"], "additionalProperties": false
            }),
        ),
        tool(
            "compare_models",
            "Compare two CAD revisions (any supported formats, mixed allowed): volume/area/bounding-box deltas, body count changes, added/removed/changed bodies and a verdict line.",
            json!({
                "type": "object",
                "properties": {
                    "a": { "type": "string", "description": "Path to the base/old model" },
                    "b": { "type": "string", "description": "Path to the new model" }
                },
                "required": ["a", "b"], "additionalProperties": false
            }),
        ),
        tool(
            "create_model",
            "Build an exact B-rep mechanical part from a JSON CSG/feature recipe (box, cylinder, cone, sphere, torus, square_prism, union/cut/intersect, round/fillet, translate, rotate) and export STEP and optionally a triangle mesh. Call get_recipe_schema first for the recipe format. Returns volume, area, bbox, mass.",
            json!({
                "type": "object",
                "properties": {
                    "recipe_path": { "type": "string", "description": "Path to a recipe JSON file" },
                    "recipe": { "type": "object", "description": "Inline recipe object (alternative to recipe_path)" },
                    "output": { "type": "string", "description": "Output STEP path (.step or .stp)" },
                    "mesh_output": { "type": "string", "description": "Optional mesh output path (.stl/.obj/.ply/.3mf)" },
                    "chord": { "type": "number", "description": "Chordal tolerance in mm for mesh output (default 0.05)" },
                    "angle": { "type": "number", "description": "Angular tolerance in radians for mesh output (default 0.3)" },
                    "ascii": { "type": "boolean", "description": "Write ASCII STL when mesh_output is .stl" }
                },
                "required": ["output"], "additionalProperties": false
            }),
        ),
        tool(
            "get_recipe_schema",
            "Return the Mechanical 3D Modeling recipe language description (node types, fields, constraints) plus a complete worked example recipe.",
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
    ]
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({ "name": name, "description": description, "inputSchema": input_schema })
}

fn arg_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| format!("missing required string argument `{key}`"))
}

fn arg_f64(args: &Value, key: &str, default: f64) -> Result<f64, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .ok_or_else(|| format!("argument `{key}` must be a number")),
    }
}

fn arg_bool(args: &Value, key: &str) -> bool {
    args.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn tess(args: &Value) -> Result<TessellateOptions, String> {
    let chord = arg_f64(args, "chord", 0.05)?;
    let angle = arg_f64(args, "angle", 0.3)?;
    if !(chord > 0.0) || !(angle > 0.0) {
        return Err("chord and angle must be positive".into());
    }
    Ok(TessellateOptions { chord, angle })
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    let r = match name {
        "list_formats" => json!(supported_formats()),
        "inspect_model" => {
            let path = PathBuf::from(arg_str(args, "path")?);
            let report = inspect_path(&path).map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(report).map_err(|e| e.to_string())?
        }
        "measure_model" => {
            let path = PathBuf::from(arg_str(args, "path")?);
            let density = arg_f64(args, "density_g_cm3", 7.85)?;
            let (format, m) = measure_path(&path, Some(density)).map_err(|e| format!("{e:#}"))?;
            json!({ "format": format, "measure": m })
        }
        "mesh_model" => {
            let path = PathBuf::from(arg_str(args, "path")?);
            let output = PathBuf::from(arg_str(args, "output")?);
            let ext = output
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "stl" | "obj" | "ply" | "3mf") {
                return Err("mesh_model output must end in .stl, .obj, .ply or .3mf".into());
            }
            let t = tess(args)?;
            let out = export_path(&path, &output, arg_bool(args, "ascii"), &t)
                .map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(out).map_err(|e| e.to_string())?
        }
        "convert_model" => {
            let input = PathBuf::from(arg_str(args, "input")?);
            let output = PathBuf::from(arg_str(args, "output")?);
            let t = tess(args)?;
            let out = export_path(&input, &output, arg_bool(args, "ascii"), &t)
                .map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(out).map_err(|e| e.to_string())?
        }
        "compare_models" => {
            let a = PathBuf::from(arg_str(args, "a")?);
            let b = PathBuf::from(arg_str(args, "b")?);
            let out = compare_paths(&a, &b).map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(out).map_err(|e| e.to_string())?
        }
        "create_model" => {
            let output = PathBuf::from(arg_str(args, "output")?);
            let recipe = if let Some(rp) = args.get("recipe_path").and_then(|v| v.as_str()) {
                load_recipe(&PathBuf::from(rp)).map_err(|e| format!("{e:#}"))?
            } else if let Some(r) = args.get("recipe") {
                let text = if let Some(s) = r.as_str() {
                    s.to_string()
                } else {
                    serde_json::to_string(r).map_err(|e| e.to_string())?
                };
                parse_recipe(&text).map_err(|e| format!("{e:#}"))?
            } else {
                let example = example_recipe();
                parse_recipe(&example).map_err(|e| format!("{e:#}"))?
            };
            let mesh_output = args
                .get("mesh_output")
                .and_then(|v| v.as_str())
                .map(PathBuf::from);
            let t = tess(args)?;
            let targets = CreateTargets {
                step_path: Some(output),
                mesh_path: mesh_output,
                mesh_format: None,
                ascii_stl: arg_bool(args, "ascii"),
                chord: t.chord,
                angle: t.angle,
            };
            let out = create_from_recipe(&recipe, &targets).map_err(|e| format!("{e:#}"))?;
            serde_json::to_value(out).map_err(|e| e.to_string())?
        }
        "get_recipe_schema" => recipe_schema(),
        other => return Err(format!("unknown tool `{other}`")),
    };
    Ok(r)
}
