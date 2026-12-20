//! Auto-Normalizer: unit-sphere normalization, missing normal synthesis, and MikkTSpace tangents.

use glam::Vec3;
use mikktspace::Geometry;

use crate::formcore_mesh::FormMesh;
use crate::optimize::{optimize_mesh, MeshOptimizationBudget, MeshOptimizationReport};

struct MikkTSpaceAdapter<'a> {
    mesh: &'a mut FormMesh,
}

impl<'a> Geometry for MikkTSpaceAdapter<'a> {
    fn num_faces(&self) -> usize {
        self.mesh.indices.len() / 3
    }

    fn num_vertices_of_face(&self, _face: usize) -> usize {
        3
    }

    fn position(&self, face: usize, vert: usize) -> [f32; 3] {
        self.mesh
            .indices
            .get(face * 3 + vert)
            .and_then(|&idx| self.mesh.vertices.get(idx as usize))
            .map(|v| v.position)
            .unwrap_or([0.0; 3])
    }

    fn normal(&self, face: usize, vert: usize) -> [f32; 3] {
        self.mesh
            .indices
            .get(face * 3 + vert)
            .and_then(|&idx| self.mesh.vertices.get(idx as usize))
            .map(|v| v.normal)
            .unwrap_or([0.0, 1.0, 0.0])
    }

    fn tex_coord(&self, face: usize, vert: usize) -> [f32; 2] {
        self.mesh
            .indices
            .get(face * 3 + vert)
            .and_then(|&idx| self.mesh.vertices.get(idx as usize))
            .map(|v| v.uv)
            .unwrap_or([0.0; 2])
    }

    fn set_tangent_encoded(&mut self, tangent: [f32; 4], face: usize, vert: usize) {
        let Some(&idx) = self.mesh.indices.get(face * 3 + vert) else {
            return;
        };
        let Some(v) = self.mesh.vertices.get_mut(idx as usize) else {
            return;
        };
        let t = Vec3::new(tangent[0], tangent[1], tangent[2]);
        if t.is_finite() && t.length_squared() > 1e-8 {
            let unit = t.normalize();
            let w = if tangent[3] < 0.0 { -1.0 } else { 1.0 };
            v.tangent = [unit.x, unit.y, unit.z, w];
        }
    }
}

/// Recomputes smooth area-weighted vertex normals if any vertex normal is missing/zero/NaN
/// (or unconditionally when `force_recompute` is true).
pub fn ensure_valid_normals(mesh: &mut FormMesh, force_recompute: bool) {
    let needs_recompute = force_recompute
        || mesh.vertices.iter().any(|v| {
            let n = Vec3::from_array(v.normal);
            !n.is_finite() || n.length_squared() < 1e-6
        });

    if !needs_recompute {
        for v in &mut mesh.vertices {
            let n = Vec3::from_array(v.normal).normalize_or_zero();
            v.normal = if n.length_squared() > 1e-6 {
                n.to_array()
            } else {
                [0.0, 1.0, 0.0]
            };
        }
        return;
    }

    let mut accum = vec![Vec3::ZERO; mesh.vertices.len()];
    for tri in mesh.indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= mesh.vertices.len() || i1 >= mesh.vertices.len() || i2 >= mesh.vertices.len() {
            continue;
        }
        let p0 = Vec3::from_array(mesh.vertices[i0].position);
        let p1 = Vec3::from_array(mesh.vertices[i1].position);
        let p2 = Vec3::from_array(mesh.vertices[i2].position);
        let fn_vec = (p1 - p0).cross(p2 - p0);
        if fn_vec.is_finite() {
            accum[i0] += fn_vec;
            accum[i1] += fn_vec;
            accum[i2] += fn_vec;
        }
    }

    for (v, n) in mesh.vertices.iter_mut().zip(accum.into_iter()) {
        let existing = Vec3::from_array(v.normal);
        if !force_recompute && existing.is_finite() && existing.length_squared() > 1e-6 {
            v.normal = existing.normalize().to_array();
        } else {
            let unit = n.normalize_or_zero();
            v.normal = if unit.length_squared() > 1e-6 {
                unit.to_array()
            } else {
                [0.0, 1.0, 0.0]
            };
        }
    }
}

/// Generates fallback orthogonal tangents when UVs are degenerate or MikkTSpace cannot compute them.
pub fn ensure_fallback_tangents(mesh: &mut FormMesh) {
    for v in &mut mesh.vertices {
        let t = Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]);
        if !t.is_finite() || t.length_squared() < 1e-6 {
            let n = Vec3::from_array(v.normal).normalize_or_zero();
            let axis = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
            let ortho = axis.cross(n).normalize_or_zero();
            let final_t = if ortho.length_squared() > 1e-6 {
                ortho
            } else {
                Vec3::X
            };
            v.tangent = [final_t.x, final_t.y, final_t.z, 1.0];
        }
    }
}

/// Runs normal validation/synthesis and MikkTSpace tangent generation without altering vertex positions.
pub fn finalize_normals_and_tangents(
    mesh: &mut FormMesh,
    recompute_missing_normals: bool,
    compute_mikktspace: bool,
) {
    if recompute_missing_normals {
        ensure_valid_normals(mesh, false);
    }
    if compute_mikktspace && mesh.indices.len() >= 3 {
        let mut adapter = MikkTSpaceAdapter { mesh };
        let _ = mikktspace::generate_tangents(&mut adapter);
    }
    ensure_fallback_tangents(mesh);
}

/// Runs the Auto-Normalizer + `meshoptimizer-rs` optimization pipeline.
pub fn normalize_and_optimize_mesh(
    mesh: &mut FormMesh,
    budget: MeshOptimizationBudget,
    unit_sphere: bool,
    recompute_missing_normals: bool,
    compute_mikktspace: bool,
) -> MeshOptimizationReport {
    let report = optimize_mesh(mesh, budget);
    if unit_sphere {
        mesh.normalize_to_unit_sphere();
    }
    finalize_normals_and_tangents(mesh, recompute_missing_normals, compute_mikktspace);
    report
}

/// Runs the Auto-Normalizer pipeline: unit-sphere centering/scaling, missing normal synthesis,
/// and MikkTSpace tangent generation (plus default vertex-cache/budget optimization).
pub fn normalize_mesh(
    mesh: &mut FormMesh,
    unit_sphere: bool,
    recompute_missing_normals: bool,
    compute_mikktspace: bool,
) {
    let _ = normalize_and_optimize_mesh(
        mesh,
        MeshOptimizationBudget::default(),
        unit_sphere,
        recompute_missing_normals,
        compute_mikktspace,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use formcore::FormVertex;

    #[test]
    fn normalizer_centers_scales_synthesizes_normals_and_mikktspace_tangents() {
        // Off-center scaled tetrahedron/triangle quad with zero normals & tangents
        let mut mesh = FormMesh::new(
            "test_quad",
            vec![
                FormVertex::new([10.0, 20.0, 30.0], [0.0; 3], [0.0; 4], [0.0, 0.0]),
                FormVertex::new([14.0, 20.0, 30.0], [0.0; 3], [0.0; 4], [1.0, 0.0]),
                FormVertex::new([14.0, 24.0, 30.0], [0.0; 3], [0.0; 4], [1.0, 1.0]),
                FormVertex::new([10.0, 24.0, 30.0], [0.0; 3], [0.0; 4], [0.0, 1.0]),
            ],
            vec![0, 1, 2, 0, 2, 3],
        );

        normalize_mesh(&mut mesh, true, true, true);

        for v in &mesh.vertices {
            let p = Vec3::from_array(v.position);
            let n = Vec3::from_array(v.normal);
            let t = Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]);
            assert!(p.length() <= 0.5001, "expected <= 0.5 radius, got {}", p.length());
            assert!((n - Vec3::Z).length() < 1e-4, "expected +Z normal, got {n:?}");
            assert!((t.length() - 1.0).abs() < 1e-4, "expected unit tangent, got {t:?}");
        }
    }
}
