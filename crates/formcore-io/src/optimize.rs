//! Pure-Rust (`meshoptimizer-rs`) mesh welding, QEM decimation, and GPU cache/fetch optimization.

use std::mem::size_of;

use bytemuck::cast_slice;
use formcore::uniforms::RIG_TIER_SKINNED_64;
use formcore::{FormMesh, FormVertex};
use meshoptimizer_rs::{
    generate_vertex_remap, optimize_overdraw, optimize_vertex_cache, optimize_vertex_fetch,
    remap_index_buffer, simplify_with_attributes, Attributes, Positions, SimplifyOptions,
    SimplifySettings, VertexStream, Workspace,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeshOptimizationBudget {
    pub enabled: bool,
    pub max_tris: usize,
    pub target_error: f32,
}

impl Default for MeshOptimizationBudget {
    fn default() -> Self {
        Self {
            enabled: true,
            max_tris: 45_000,
            target_error: 0.02,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshOptimizationReport {
    pub original_verts: usize,
    pub original_tris: usize,
    pub final_verts: usize,
    pub final_tris: usize,
    pub was_decimated: bool,
}

#[inline]
fn quantize_f32(v: f32, scale: f32) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    (v * scale).round() as i32
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct WeldKey {
    pos: [i32; 3],
    norm: [i32; 3],
    uv: [i32; 2],
    joints: [u32; 4],
    weights: [i32; 4],
}

fn build_weld_keys(vertices: &[FormVertex]) -> Vec<WeldKey> {
    vertices
        .iter()
        .map(|v| WeldKey {
            pos: [
                quantize_f32(v.position[0], 100_000.0),
                quantize_f32(v.position[1], 100_000.0),
                quantize_f32(v.position[2], 100_000.0),
            ],
            norm: [
                quantize_f32(v.normal[0], 1_000.0),
                quantize_f32(v.normal[1], 1_000.0),
                quantize_f32(v.normal[2], 1_000.0),
            ],
            uv: [
                quantize_f32(v.uv[0], 10_000.0),
                quantize_f32(v.uv[1], 10_000.0),
            ],
            joints: v.joint_indices,
            weights: [
                quantize_f32(v.joint_weights[0], 1_000.0),
                quantize_f32(v.joint_weights[1], 1_000.0),
                quantize_f32(v.joint_weights[2], 1_000.0),
                quantize_f32(v.joint_weights[3], 1_000.0),
            ],
        })
        .collect()
}

fn compact_unreferenced(mesh: &mut FormMesh) {
    let mut remap = vec![u32::MAX; mesh.vertices.len()];
    let mut new_verts = Vec::with_capacity(mesh.vertices.len());
    for idx in &mut mesh.indices {
        let i = *idx as usize;
        if i >= remap.len() {
            continue;
        }
        if remap[i] == u32::MAX {
            remap[i] = new_verts.len() as u32;
            new_verts.push(mesh.vertices[i]);
        }
        *idx = remap[i];
    }
    mesh.vertices = new_verts;
}

/// Runs vertex welding, degenerate removal, optional normal-weighted QEM decimation,
/// and vertex-cache/overdraw/fetch optimization.
pub fn optimize_mesh(mesh: &mut FormMesh, budget: MeshOptimizationBudget) -> MeshOptimizationReport {
    let original_verts = mesh.vertices.len();
    let original_tris = mesh.indices.len() / 3;
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 {
        return MeshOptimizationReport {
            original_verts,
            original_tris,
            final_verts: original_verts,
            final_tris: original_tris,
            was_decimated: false,
        };
    }

    let mut ws = Workspace::default();

    // 1. Vertex welding (eliminates un-indexed triangle soup while preserving hard planar splits).
    let weld_keys = build_weld_keys(&mesh.vertices);
    if let Ok(stream) = VertexStream::packed(cast_slice(&weld_keys), size_of::<WeldKey>()) {
        if let Ok(vr) = generate_vertex_remap(Some(&mesh.indices), stream, &mut ws) {
            if let Ok(remapped_idx) = remap_index_buffer(Some(&mesh.indices), &vr.remap, &mut ws) {
                let mut welded_verts = vec![
                    FormVertex::new([0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0, 1.0], [0.0; 2]);
                    vr.vertex_count
                ];
                for (old_i, &new_i) in vr.remap.iter().enumerate() {
                    if new_i != u32::MAX && (new_i as usize) < welded_verts.len() {
                        welded_verts[new_i as usize] = mesh.vertices[old_i];
                    }
                }
                mesh.vertices = welded_verts;
                mesh.indices = remapped_idx;
            }
        }
    }

    // 2. Strip degenerate triangles.
    let mut clean_indices = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.chunks_exact(3) {
        if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
            clean_indices.extend_from_slice(tri);
        }
    }
    if !clean_indices.is_empty() {
        mesh.indices = clean_indices;
    }

    // 3. Unit-sphere scale first so simplification error is scale-invariant.
    mesh.normalize_to_unit_sphere();

    // 4. Auto-decimate dense meshes exceeding budget (preserve skinned rigs' weights).
    let mut was_decimated = false;
    let cur_tris = mesh.indices.len() / 3;
    if budget.enabled
        && budget.max_tris >= 100
        && cur_tris > budget.max_tris
        && mesh.rig_tier != RIG_TIER_SKINNED_64
    {
        let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
        let normals_flat: Vec<f32> = mesh.vertices.iter().flat_map(|v| v.normal).collect();
        let target_index_count = budget.max_tris.saturating_mul(3);
        let options = SimplifyOptions::LOCK_BORDER | SimplifyOptions::REGULARIZE_LIGHT;
        let attr_weights = [0.35_f32, 0.35, 0.35];

        if let Ok(attrs) =
            Attributes::from_interleaved(&normals_flat, mesh.vertices.len(), 3, 3, 0)
        {
            let mut simplified = simplify_with_attributes(
                &mesh.indices,
                Positions::from_packed(&positions),
                attrs,
                &attr_weights,
                None,
                SimplifySettings {
                    target_index_count,
                    target_error: budget.target_error.clamp(0.001, 0.25),
                    options,
                },
                &mut ws,
            );

            // If tight error prevented hitting budget on an ultra-dense sculpt, allow a slightly looser pass.
            if let Ok(ref res) = simplified {
                if res.indices.len() > target_index_count + (target_index_count / 4) {
                    if let Ok(attrs2) =
                        Attributes::from_interleaved(&normals_flat, mesh.vertices.len(), 3, 3, 0)
                    {
                        if let Ok(looser) = simplify_with_attributes(
                            &mesh.indices,
                            Positions::from_packed(&positions),
                            attrs2,
                            &attr_weights,
                            None,
                            SimplifySettings {
                                target_index_count,
                                target_error: (budget.target_error * 4.0).clamp(0.05, 0.25),
                                options,
                            },
                            &mut ws,
                        ) {
                            if looser.indices.len() >= 3 && looser.indices.len() < res.indices.len() {
                                simplified = Ok(looser);
                            }
                        }
                    }
                }
            }

            if let Ok(res) = simplified {
                if res.indices.len() >= 3 && res.indices.len() < mesh.indices.len() {
                    mesh.indices = res.indices;
                    compact_unreferenced(mesh);
                    was_decimated = true;
                }
            }
        }
    }

    // 5. GPU vertex cache + overdraw + vertex fetch optimization.
    if let Ok(cached) = optimize_vertex_cache(&mesh.indices, mesh.vertices.len(), &mut ws) {
        mesh.indices = cached;
    }
    let positions: Vec<[f32; 3]> = mesh.vertices.iter().map(|v| v.position).collect();
    if let Ok(overdrawn) = optimize_overdraw(
        &mesh.indices,
        Positions::from_packed(&positions),
        1.05,
        &mut ws,
    ) {
        mesh.indices = overdrawn;
    }
    if let Ok(stream) = VertexStream::packed(cast_slice(&mesh.vertices), size_of::<FormVertex>()) {
        if let Ok(fetched) = optimize_vertex_fetch(&mesh.indices, stream, &mut ws) {
            let new_verts: &[FormVertex] = cast_slice(&fetched.vertices);
            if new_verts.len() == fetched.vertex_count && !new_verts.is_empty() {
                mesh.vertices = new_verts.to_vec();
                mesh.indices = fetched.indices;
            }
        }
    }

    MeshOptimizationReport {
        original_verts,
        original_tris,
        final_verts: mesh.vertices.len(),
        final_tris: mesh.indices.len() / 3,
        was_decimated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_dense_grid_mesh(n: usize) -> FormMesh {
        // n x n grid -> 2*n*n triangles stored as un-indexed triangle soup (6*n*n verts).
        let mut verts = Vec::with_capacity(n * n * 6);
        let mut indices = Vec::with_capacity(n * n * 6);
        let mut idx = 0_u32;
        for y in 0..n {
            for x in 0..n {
                let x0 = x as f32 / n as f32;
                let y0 = y as f32 / n as f32;
                let x1 = (x + 1) as f32 / n as f32;
                let y1 = (y + 1) as f32 / n as f32;
                let z_at = |vx: f32, vy: f32| ((vx * 6.0).sin() + (vy * 6.0).cos()) * 0.08;
                let corners = [
                    [x0, y0, z_at(x0, y0)],
                    [x1, y0, z_at(x1, y0)],
                    [x1, y1, z_at(x1, y1)],
                    [x0, y0, z_at(x0, y0)],
                    [x1, y1, z_at(x1, y1)],
                    [x0, y1, z_at(x0, y1)],
                ];
                for p in corners {
                    verts.push(FormVertex::new(p, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0], [p[0], p[1]]));
                    indices.push(idx);
                    idx += 1;
                }
            }
        }
        FormMesh::new("dense_grid", verts, indices)
    }

    #[test]
    fn welds_unindexed_soup_and_decimates_above_budget() {
        let mut mesh = make_dense_grid_mesh(170); // 57,800 tris, 173,400 un-indexed verts
        let report = optimize_mesh(
            &mut mesh,
            MeshOptimizationBudget {
                enabled: true,
                max_tris: 20_000,
                target_error: 0.04,
            },
        );
        assert_eq!(report.original_tris, 57_800);
        assert!(report.was_decimated);
        assert!(
            report.final_tris <= 24_000,
            "expected decimation near <=20k tris, got {}",
            report.final_tris
        );
        assert!(report.final_verts < report.original_verts / 4);
    }

    #[test]
    fn respects_disabled_decimation_while_still_welding() {
        let mut mesh = make_dense_grid_mesh(60); // 7,200 tris, 21,600 un-indexed verts
        let report = optimize_mesh(
            &mut mesh,
            MeshOptimizationBudget {
                enabled: false,
                max_tris: 1_000,
                target_error: 0.02,
            },
        );
        assert!(!report.was_decimated);
        assert_eq!(report.final_tris, 7_200);
        assert!(report.final_verts < report.original_verts);
    }
}
