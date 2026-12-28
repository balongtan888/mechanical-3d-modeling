//! Tessellates the B-rep of a decoded model into a triangle mesh using
//! `cadmpeg-tessellate`.

use crate::decode::DecodedModel;
use anyhow::Result;
use cadmpeg_ir::ids::FaceId;
use cadmpeg_tessellate::{Options, Tessellator};
use mechanical3d_core::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TessellateOptions {
    /// Chordal deviation, in model units (mm).
    pub chord: f64,
    /// Angular deviation, in radians.
    pub angle: f64,
}

impl Default for TessellateOptions {
    fn default() -> Self {
        Self {
            chord: 0.05,
            angle: 0.3,
        }
    }
}

pub struct TessellateOut {
    pub mesh: Mesh,
    pub faces_total: usize,
    pub faces_meshed: usize,
    pub faces_refused: usize,
    pub refused_reasons: Vec<String>,
}

/// Tessellates every face in the document's model space and stitches the face
/// meshes into a single indexed triangle mesh.
pub fn tessellate_decoded(
    decoded: &DecodedModel,
    opts: &TessellateOptions,
) -> Result<TessellateOut> {
    let faces: Vec<&FaceId> = decoded
        .ir
        .model
        .faces
        .iter()
        .map(|f| &f.id)
        .collect();
    let faces_total = faces.len();
    let mut tess = Tessellator::new(
        &decoded.ir,
        Options {
            chord: opts.chord,
            angle: opts.angle,
            ..Options::default()
        },
    );
    let results: Vec<_> = faces.into_iter().map(|f| tess.face(f)).collect();

    let mut mesh = Mesh::new();
    mesh.name = decoded
        .path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model")
        .to_string();
    let mut dedup: HashMap<[u64; 3], u32> = HashMap::new();
    let mut faces_meshed = 0usize;
    let mut faces_refused = 0usize;
    let mut reasons: HashSet<String> = HashSet::new();

    for r in results {
        match r {
            Ok(fm) => {
                faces_meshed += 1;
                let mut local_to_global = Vec::with_capacity(fm.positions.len());
                for p in &fm.positions {
                    let p = [clean(p.x), clean(p.y), clean(p.z)];
                    let key = [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()];
                    let idx = match dedup.get(&key) {
                        Some(&i) => i,
                        None => {
                            let i = mesh.vertices.len() as u32;
                            mesh.vertices.push(p);
                            dedup.insert(key, i);
                            i
                        }
                    };
                    local_to_global.push(idx);
                }
                for t in &fm.triangles {
                    let tri = [
                        local_to_global[t[0]],
                        local_to_global[t[1]],
                        local_to_global[t[2]],
                    ];
                    if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
                        mesh.triangles.push(tri);
                    }
                }
            }
            Err(refusal) => {
                faces_refused += 1;
                if reasons.len() < 10 {
                    reasons.insert(refusal.reason().to_string());
                }
            }
        }
    }

    let mut refused_reasons: Vec<String> = reasons.into_iter().collect();
    refused_reasons.sort();
    Ok(TessellateOut {
        mesh,
        faces_total,
        faces_meshed,
        faces_refused,
        refused_reasons,
    })
}

fn clean(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}
