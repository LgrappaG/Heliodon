//! Autodesk `.fbx` importer via optional `ufbx 0.11.x` (`fbx` Cargo feature).

use std::collections::HashMap;
use std::path::Path;

#[cfg(feature = "fbx")]
use formcore::uniforms::{MAX_JOINTS, RIG_TIER_SKINNED_64, RIG_TIER_STATIC_TURNTABLE};
use formcore::FormMesh;
#[cfg(feature = "fbx")]
use formcore::FormVertex;
#[cfg(feature = "fbx")]
use glam::{DMat4, DVec3};

#[cfg(feature = "fbx")]
use crate::normalize::normalize_and_optimize_mesh;
use crate::optimize::{MeshOptimizationBudget, MeshOptimizationReport};
use crate::rig::RigBoneMap;
use crate::IoError;

#[cfg(feature = "fbx")]
fn ufbx_matrix_to_dmat4(m: &ufbx::Matrix) -> DMat4 {
    DMat4::from_cols_array(&[
        m.m00, m.m10, m.m20, 0.0,
        m.m01, m.m11, m.m21, 0.0,
        m.m02, m.m12, m.m22, 0.0,
        m.m03, m.m13, m.m23, 1.0,
    ])
}

pub fn load_fbx_file(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<(FormMesh, Option<RigBoneMap>), IoError> {
    let (mesh, rig_map, _) =
        load_fbx_file_with_budget(path, asset_id, manifest_bone_map, MeshOptimizationBudget::default())?;
    Ok((mesh, rig_map))
}

#[cfg(feature = "fbx")]
pub fn load_fbx_file_with_budget(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    let path_str = path
        .to_str()
        .ok_or_else(|| IoError::Import("non-UTF8 FBX path".into()))?;

    let opts = ufbx::LoadOpts {
        target_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.0,
        generate_missing_normals: true,
        normalize_normals: true,
        space_conversion: ufbx::SpaceConversion::TransformRoot,
        ..Default::default()
    };

    let scene = ufbx::load_file(path_str, opts)
        .map_err(|e| IoError::Import(format!("ufbx load failed: {}", e.description)))?;

    let mut out_verts = Vec::new();
    let mut out_indices = Vec::new();
    let mut joint_names: Vec<String> = Vec::new();
    let mut cluster_name_to_idx: HashMap<String, u32> = HashMap::new();

    for node in &scene.nodes {
        let Some(ref mesh) = node.mesh else {
            continue;
        };
        let world = ufbx_matrix_to_dmat4(&node.geometry_to_world);
        let normal_mat = world.inverse().transpose();

        // Map skin deformer clusters to compact 0..64 joint indices.
        let skin = mesh.skin_deformers.first();
        let mut local_cluster_map: Vec<u32> = Vec::new();
        if let Some(skin) = skin {
            for cluster in &skin.clusters {
                let bone_name = cluster
                    .bone_node
                    .as_ref()
                    .map(|n| n.element.name.to_string())
                    .unwrap_or_else(|| cluster.element.name.to_string());
                let global_idx = if let Some(&existing) = cluster_name_to_idx.get(&bone_name) {
                    existing
                } else if joint_names.len() < MAX_JOINTS {
                    let idx = joint_names.len() as u32;
                    joint_names.push(bone_name.clone());
                    cluster_name_to_idx.insert(bone_name, idx);
                    idx
                } else {
                    0
                };
                local_cluster_map.push(global_idx);
            }
        }

        let mut tri_corners = Vec::new();
        for &face in &mesh.faces {
            let num_tris = ufbx::triangulate_face_vec(&mut tri_corners, mesh, face);
            let corner_count = (num_tris as usize).saturating_mul(3).min(tri_corners.len());
            if corner_count == 0 {
                continue;
            }
            for &corner_idx in &tri_corners[..corner_count] {
                let ci = corner_idx as usize;
                if !mesh.vertex_position.exists {
                    continue;
                }
                let Some(&pos_idx) = mesh.vertex_position.indices.get(ci) else {
                    continue;
                };
                let Some(&raw_p) = mesh.vertex_position.values.get(pos_idx as usize) else {
                    continue;
                };
                let p = world.transform_point3(DVec3::new(raw_p.x, raw_p.y, raw_p.z));

                let n = if mesh.vertex_normal.exists {
                    mesh.vertex_normal
                        .indices
                        .get(ci)
                        .and_then(|&ni| mesh.vertex_normal.values.get(ni as usize))
                        .map(|rn| {
                            normal_mat
                                .transform_vector3(DVec3::new(rn.x, rn.y, rn.z))
                                .normalize_or_zero()
                        })
                        .unwrap_or(DVec3::ZERO)
                } else {
                    DVec3::ZERO
                };

                let uv = if mesh.vertex_uv.exists {
                    mesh.vertex_uv
                        .indices
                        .get(ci)
                        .and_then(|&ui| mesh.vertex_uv.values.get(ui as usize))
                        .map(|ruv| [ruv.x as f32, 1.0 - ruv.y as f32])
                        .unwrap_or([0.0, 0.0])
                } else {
                    [0.0, 0.0]
                };

                let mut j_idx = [0_u32; 4];
                let mut j_w = [1.0_f32, 0.0, 0.0, 0.0];
                if let Some(skin) = skin {
                    if let Some(&raw_v_idx) = mesh.vertex_indices.get(ci) {
                        if let Some(sv) = skin.vertices.get(raw_v_idx as usize) {
                            let start = sv.weight_begin as usize;
                            let count = (sv.num_weights as usize).min(4);
                            if count > 0
                                && start
                                    .checked_add(count)
                                    .is_some_and(|end| end <= skin.weights.len())
                            {
                                j_w = [0.0; 4];
                                let mut sum = 0.0_f32;
                                for k in 0..count {
                                    let sw = &skin.weights[start + k];
                                    let mapped = local_cluster_map
                                        .get(sw.cluster_index as usize)
                                        .copied()
                                        .unwrap_or(0);
                                    j_idx[k] = mapped;
                                    j_w[k] = sw.weight as f32;
                                    sum += j_w[k];
                                }
                                if sum > 1e-5 {
                                    for w in &mut j_w {
                                        *w /= sum;
                                    }
                                } else {
                                    j_w = [1.0, 0.0, 0.0, 0.0];
                                }
                            }
                        }
                    }
                }

                let idx = u32::try_from(out_verts.len())
                    .map_err(|_| IoError::Import("FBX vertex count exceeds u32".into()))?;
                out_verts.push(FormVertex {
                    position: [p.x as f32, p.y as f32, p.z as f32],
                    normal: [n.x as f32, n.y as f32, n.z as f32],
                    tangent: [0.0; 4],
                    uv,
                    joint_indices: j_idx,
                    joint_weights: j_w,
                });
                out_indices.push(idx);
            }
        }
    }

    if out_verts.is_empty() || out_indices.is_empty() {
        return Err(IoError::EmptyGeometry("FBX contains no triangle geometry".into()));
    }

    let mut mesh = FormMesh::new(asset_id, out_verts, out_indices);
    let rig_map = if !joint_names.is_empty() {
        let map = RigBoneMap::from_joints(joint_names, manifest_bone_map);
        if map.is_skinned() {
            mesh.rig_tier = RIG_TIER_SKINNED_64;
            Some(map)
        } else {
            mesh.rig_tier = RIG_TIER_STATIC_TURNTABLE;
            None
        }
    } else {
        None
    };

    let report = normalize_and_optimize_mesh(&mut mesh, budget, true, true, true);
    Ok((mesh, rig_map, report))
}

#[cfg(not(feature = "fbx"))]
pub fn load_fbx_file_with_budget(
    _path: &Path,
    _asset_id: &str,
    _manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    _budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    Err(IoError::UnsupportedFormat(
        "fbx (compiled without 'fbx' feature)".to_string(),
    ))
}
