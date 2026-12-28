//! `mechanical3d` — Mechanical 3D Modeling command line interface.

mod mcp;
mod text;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use mechanical3d_cad::inspect::inspect_path;
use mechanical3d_cad::measure::measure_path;
use mechanical3d_cad::recipe::{
    create_from_recipe, example_recipe, load_recipe, parse_recipe, recipe_schema, CreateTargets,
};
use mechanical3d_cad::{compare_paths, export_path, supported_formats, TessellateOptions, VERSION};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "mechanical3d",
    version = VERSION,
    about = "Mechanical 3D Modeling 机械三维建模 — AI-native mechanical 3D CAD CLI: inspect / measure / convert / compare / create"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Inspect a CAD file (format, topology, surfaces, hole diameters, bodies)
    Inspect {
        /// CAD file (STEP, IGES, SLDPRT, SLDASM, CATPart, CATProduct, NX .prt, STL, OBJ, PLY, 3MF)
        file: PathBuf,
        /// Print machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Measure a CAD file (exact B-rep volume/area/bbox/mass, or mesh properties)
    Measure {
        file: PathBuf,
        /// Material density in g/cm³ (default 7.85 = Q235 steel; Al 2.70, Ti 4.51)
        #[arg(long, default_value_t = 7.85)]
        density: f64,
        #[arg(long)]
        json: bool,
    },
    /// Convert between CAD formats (output format inferred from -o extension)
    Convert {
        input: PathBuf,
        /// Output path (.step/.stp/.igs/.iges/.stl/.obj/.ply/.3mf)
        #[arg(short, long)]
        output: PathBuf,
        /// Write ASCII STL instead of binary (only for .stl output)
        #[arg(long)]
        ascii: bool,
        /// Chordal tolerance in mm for mesh output (default 0.05)
        #[arg(long, default_value_t = 0.05)]
        chord: f64,
        /// Angular tolerance in radians for mesh output (default 0.3)
        #[arg(long, default_value_t = 0.3)]
        angle: f64,
        #[arg(long)]
        json: bool,
    },
    /// Tessellate a B-rep CAD file into a triangle mesh (STL/OBJ/PLY/3MF)
    Mesh {
        input: PathBuf,
        /// Output mesh path (.stl/.obj/.ply/.3mf)
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        ascii: bool,
        #[arg(long, default_value_t = 0.05)]
        chord: f64,
        #[arg(long, default_value_t = 0.3)]
        angle: f64,
        #[arg(long)]
        json: bool,
    },
    /// Compare two CAD revisions (volume/area/bbox deltas, body-level diff)
    Compare {
        a: PathBuf,
        b: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Build an exact B-rep part from a JSON recipe and export STEP (+ optional mesh)
    Create {
        /// Recipe JSON file
        #[arg(long)]
        recipe: Option<PathBuf>,
        /// Use the built-in demo part recipe (mounting plate)
        #[arg(long)]
        example: bool,
        /// Output STEP file
        #[arg(short, long)]
        output: PathBuf,
        /// Optional mesh output (.stl/.obj/.ply/.3mf)
        #[arg(long)]
        mesh: Option<PathBuf>,
        /// Override recipe density (g/cm³)
        #[arg(long)]
        density: Option<f64>,
        #[arg(long)]
        ascii: bool,
        #[arg(long, default_value_t = 0.05)]
        chord: f64,
        #[arg(long, default_value_t = 0.3)]
        angle: f64,
        #[arg(long)]
        json: bool,
    },
    /// List supported formats (read/write, engine, conformance tier)
    Formats {
        #[arg(long)]
        json: bool,
    },
    /// Recipe language helpers
    Recipe {
        #[command(subcommand)]
        cmd: RecipeCmd,
    },
    /// Run the MCP (Model Context Protocol) stdio server for AI agents
    Mcp,
    /// Print version and build information
    Version,
}

#[derive(Subcommand)]
enum RecipeCmd {
    /// Print the JSON schema-style description of the recipe language
    Schema,
    /// Print a complete worked example recipe (mounting plate)
    Example,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli.cmd) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn print_json<T: Serialize>(v: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn run(cmd: Cmd) -> Result<()> {
    match cmd {
        Cmd::Inspect { file, json } => {
            let r = inspect_path(&file)?;
            if json {
                print_json(&r)?;
            } else {
                text::print_inspect(&r);
            }
        }
        Cmd::Measure {
            file,
            density,
            json,
        } => {
            if !(density.is_finite() && density > 0.0) {
                bail!("--density must be a positive number (g/cm³)");
            }
            let (fmt, m) = measure_path(&file, Some(density))?;
            if json {
                print_json(&serde_json::json!({ "format": fmt, "measure": m }))?;
            } else {
                text::print_measure(&file.display().to_string(), &fmt, &m);
            }
        }
        Cmd::Convert {
            input,
            output,
            ascii,
            chord,
            angle,
            json,
        } => {
            check_tess(chord, angle)?;
            let out = export_path(&input, &output, ascii, &TessellateOptions { chord, angle })?;
            if json {
                print_json(&out)?;
            } else {
                text::print_export(&out);
            }
        }
        Cmd::Mesh {
            input,
            output,
            ascii,
            chord,
            angle,
            json,
        } => {
            check_tess(chord, angle)?;
            let ext = output
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "stl" | "obj" | "ply" | "3mf") {
                bail!("mesh output must end in .stl, .obj, .ply or .3mf");
            }
            let out = export_path(&input, &output, ascii, &TessellateOptions { chord, angle })?;
            if json {
                print_json(&out)?;
            } else {
                text::print_export(&out);
            }
        }
        Cmd::Compare { a, b, json } => {
            let out = compare_paths(&a, &b)?;
            if json {
                print_json(&out)?;
            } else {
                text::print_compare(&out);
            }
        }
        Cmd::Create {
            recipe,
            example,
            output,
            mesh,
            density,
            ascii,
            chord,
            angle,
            json,
        } => {
            check_tess(chord, angle)?;
            let mut recipe = match (recipe, example) {
                (Some(path), false) => load_recipe(&path)?,
                (None, true) => parse_recipe(&example_recipe())?,
                (Some(_), true) => bail!("pass either --recipe or --example, not both"),
                (None, false) => bail!("pass --recipe <file.json> or --example"),
            };
            if let Some(d) = density {
                if !(d.is_finite() && d > 0.0) {
                    bail!("--density must be positive");
                }
                recipe.density_g_cm3 = Some(d);
            }
            let ext = output
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(ext.as_str(), "step" | "stp") {
                bail!("create writes an exact B-rep STEP file: -o must end in .step or .stp");
            }
            let targets = CreateTargets {
                step_path: Some(output),
                mesh_path: mesh,
                mesh_format: None,
                ascii_stl: ascii,
                chord,
                angle,
            };
            let out = create_from_recipe(&recipe, &targets)?;
            if json {
                print_json(&out)?;
            } else {
                text::print_create(&out);
            }
        }
        Cmd::Formats { json } => {
            let list = supported_formats();
            if json {
                print_json(&list)?;
            } else {
                text::print_formats(&list);
            }
        }
        Cmd::Recipe { cmd } => match cmd {
            RecipeCmd::Schema => {
                println!("{}", serde_json::to_string_pretty(&recipe_schema())?);
            }
            RecipeCmd::Example => {
                println!("{}", example_recipe());
            }
        },
        Cmd::Mcp => {
            mcp::serve()?;
        }
        Cmd::Version => {
            println!("mechanical3d {VERSION}");
        }
    }
    Ok(())
}

fn check_tess(chord: f64, angle: f64) -> Result<()> {
    if !(chord.is_finite() && chord > 0.0) {
        bail!("--chord must be a positive number (mm)");
    }
    if !(angle.is_finite() && angle > 0.0) {
        bail!("--angle must be a positive number (radians)");
    }
    Ok(())
}
