//! Wavefront `.obj` importer (`tobj 4.0.x`).

use std::path::Path;

use formcore::{FormMesh, FormVertex};

use crate::normalize::normalize_and_optimize_mesh;
use crate::optimize::{MeshOptimizationBudget, MeshOptimizationReport};
use crate::IoError;

pub fn load_obj_file(path: &Path, asset_id: &str) -> Result<FormMesh, IoError> {
    let (m, _) = load_obj_file_with_budget(path, asset_id, MeshOptimizationBudget::default())?;
    Ok(m)
}

pub fn load_obj_file_with_budget(
    path: &Path,
    asset_id: &str,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, MeshOptimizationReport), IoError> {
    let opts = tobj::LoadOptions {
        single_index: true,
        triangulate: true,
        ignore_points: true,
        ignore_lines: true,
    };
    let (models, _) =
        tobj::load_obj(path, &opts).map_err(|e| IoError::Import(format!("OBJ import failed: {e}")))?;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();

    for model in models {
        let m = &model.mesh;
        if m.positions.len() % 3 != 0 || m.indices.is_empty() {
            continue;
        }
        let v_count = m.positions.len() / 3;
        let has_normals = m.normals.len() == m.positions.len();
        let has_uvs = m.texcoords.len() == v_count * 2;
        let base = vertices.len() as u32;

        for i in 0..v_count {
            let pos = [
                m.positions[i * 3],
                m.positions[i * 3 + 1],
                m.positions[i * 3 + 2],
            ];
            let norm = if has_normals {
                [m.normals[i * 3], m.normals[i * 3 + 1], m.normals[i * 3 + 2]]
            } else {
                [0.0, 0.0, 0.0]
            };
            let uv = if has_uvs {
                [m.texcoords[i * 2], 1.0 - m.texcoords[i * 2 + 1]]
            } else {
                [0.0, 0.0]
            };
            vertices.push(FormVertex::new(pos, norm, [0.0; 4], uv));
        }

        for &idx in &m.indices {
            if (idx as usize) < v_count {
                indices.push(base + idx);
            }
        }
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(IoError::EmptyGeometry("OBJ contains no triangle geometry".into()));
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
    let report = normalize_and_optimize_mesh(&mut mesh, budget, true, true, true);
    Ok((mesh, report))
}
