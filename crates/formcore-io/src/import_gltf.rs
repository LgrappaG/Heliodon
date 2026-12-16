//! glTF 2.0 / `.glb` importer (`gltf 1.4.x`) with optional 64-joint skinning extraction.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use formcore::uniforms::{MAX_JOINTS, RIG_TIER_SKINNED_64, RIG_TIER_STATIC_TURNTABLE};
use formcore::{FormMesh, FormVertex};
use glam::{Mat4, Vec3};

use crate::normalize::normalize_and_optimize_mesh;
use crate::optimize::{MeshOptimizationBudget, MeshOptimizationReport};
use crate::rig::RigBoneMap;
use crate::IoError;

pub fn load_gltf_file(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<(FormMesh, Option<RigBoneMap>), IoError> {
    let (m, r, _) =
        load_gltf_file_with_budget(path, asset_id, manifest_bone_map, MeshOptimizationBudget::default())?;
    Ok((m, r))
}

pub fn load_gltf_file_with_budget(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    let (doc, buffers, _) =
        gltf::import(path).map_err(|e| IoError::Import(format!("glTF import failed: {e}")))?;
    extract_gltf_document(&doc, &buffers, asset_id, manifest_bone_map, budget)
}

pub fn load_gltf_slice(
    bytes: &[u8],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<(FormMesh, Option<RigBoneMap>), IoError> {
    let (m, r, _) = load_gltf_slice_with_budget(
        bytes,
        asset_id,
        manifest_bone_map,
        MeshOptimizationBudget::default(),
    )?;
    Ok((m, r))
}

pub fn load_gltf_slice_with_budget(
    bytes: &[u8],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    let (doc, buffers, _) = gltf::import_slice(bytes)
        .map_err(|e| IoError::Import(format!("glTF slice import failed: {e}")))?;
    extract_gltf_document(&doc, &buffers, asset_id, manifest_bone_map, budget)
}

fn extract_gltf_document(
    doc: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut joint_names = Vec::new();

    if let Some(skin) = doc.skins().next() {
        for joint in skin.joints().take(MAX_JOINTS) {
            let name = joint
                .name()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("joint_{}", joint.index()));
            joint_names.push(name);
        }
    }

    let scene_nodes: Vec<gltf::Node<'_>> = doc
        .default_scene()
        .or_else(|| doc.scenes().next())
        .map(|s| s.nodes().collect())
        .unwrap_or_default();

    if scene_nodes.is_empty() {
        for mesh in doc.meshes() {
            append_gltf_mesh(&mesh, Mat4::IDENTITY, buffers, &mut vertices, &mut indices)?;
        }
    } else {
        let mut visited = HashSet::new();
        for node in scene_nodes {
            walk_nodes_iterative(node, &mut visited, doc.nodes().len(), buffers, &mut vertices, &mut indices)?;
        }
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(IoError::EmptyGeometry("glTF contains no triangle geometry".into()));
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);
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

fn walk_nodes_iterative<'a>(
    root: gltf::Node<'a>,
    visited: &mut HashSet<usize>,
    max_nodes: usize,
    buffers: &[gltf::buffer::Data],
    vertices: &mut Vec<FormVertex>,
    indices: &mut Vec<u32>,
) -> Result<(), IoError> {
    let mut stack = vec![(root, Mat4::IDENTITY)];
    while let Some((node, parent_xform)) = stack.pop() {
        if !visited.insert(node.index()) || visited.len() > max_nodes.max(1) {
            return Err(IoError::Import("cyclic or malformed glTF node hierarchy".into()));
        }
        let local = Mat4::from_cols_array_2d(&node.transform().matrix());
        let world = parent_xform * local;
        if let Some(mesh) = node.mesh() {
            append_gltf_mesh(&mesh, world, buffers, vertices, indices)?;
        }
        for child in node.children() {
            stack.push((child, world));
        }
    }
    Ok(())
}

fn append_gltf_mesh(
    mesh: &gltf::Mesh<'_>,
    world: Mat4,
    buffers: &[gltf::buffer::Data],
    out_verts: &mut Vec<FormVertex>,
    out_indices: &mut Vec<u32>,
) -> Result<(), IoError> {
    let normal_mat = world.inverse().transpose();
    for prim in mesh.primitives() {
        if prim.mode() != gltf::mesh::Mode::Triangles {
            continue;
        }
        let reader = prim.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
        let positions: Vec<[f32; 3]> = reader
            .read_positions()
            .ok_or_else(|| IoError::Import("glTF primitive missing POSITION attribute".into()))?
            .collect();
        let normals: Vec<[f32; 3]> = reader
            .read_normals()
            .map(|iter| iter.collect())
            .unwrap_or_else(|| vec![[0.0, 0.0, 0.0]; positions.len()]);
        let tangents: Vec<[f32; 4]> = reader
            .read_tangents()
            .map(|iter| iter.collect())
            .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0]; positions.len()]);
        let uvs: Vec<[f32; 2]> = reader
            .read_tex_coords(0)
            .map(|tc| tc.into_f32().collect())
            .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);
        let joints: Vec<[u16; 4]> = reader
            .read_joints(0)
            .map(|j| j.into_u16().collect())
            .unwrap_or_else(|| vec![[0, 0, 0, 0]; positions.len()]);
        let weights: Vec<[f32; 4]> = reader
            .read_weights(0)
            .map(|w| w.into_f32().collect())
            .unwrap_or_else(|| vec![[1.0, 0.0, 0.0, 0.0]; positions.len()]);

        let base_vertex = u32::try_from(out_verts.len())
            .map_err(|_| IoError::Import("glTF vertex count exceeds u32".into()))?;
        for (i, &pos) in positions.iter().enumerate() {
            let p = world.transform_point3(Vec3::from_array(pos));
            let raw_n = Vec3::from_array(normals.get(i).copied().unwrap_or([0.0, 0.0, 0.0]));
            let n = if raw_n.length_squared() > 1e-8 {
                normal_mat.transform_vector3(raw_n).normalize_or_zero()
            } else {
                Vec3::ZERO
            };
            let t_raw = tangents.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let t_vec = world.transform_vector3(Vec3::new(t_raw[0], t_raw[1], t_raw[2]));
            let j = joints.get(i).copied().unwrap_or([0, 0, 0, 0]);
            let w = weights.get(i).copied().unwrap_or([1.0, 0.0, 0.0, 0.0]);
            let w_sum = w[0] + w[1] + w[2] + w[3];
            let norm_w = if w_sum > 1e-5 {
                [w[0] / w_sum, w[1] / w_sum, w[2] / w_sum, w[3] / w_sum]
            } else {
                [1.0, 0.0, 0.0, 0.0]
            };

            out_verts.push(FormVertex {
                position: p.to_array(),
                normal: n.to_array(),
                tangent: [t_vec.x, t_vec.y, t_vec.z, t_raw[3]],
                uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]),
                joint_indices: [
                    (j[0] as u32).min((MAX_JOINTS - 1) as u32),
                    (j[1] as u32).min((MAX_JOINTS - 1) as u32),
                    (j[2] as u32).min((MAX_JOINTS - 1) as u32),
                    (j[3] as u32).min((MAX_JOINTS - 1) as u32),
                ],
                joint_weights: norm_w,
            });
        }

        let pos_len = positions.len() as u32;
        if let Some(idx_reader) = reader.read_indices() {
            for idx in idx_reader.into_u32() {
                if idx >= pos_len {
                    return Err(IoError::Import(format!(
                        "glTF index {idx} out of bounds for {pos_len} vertices"
                    )));
                }
                let abs_idx = base_vertex
                    .checked_add(idx)
                    .ok_or_else(|| IoError::Import("glTF index overflow".into()))?;
                out_indices.push(abs_idx);
            }
        } else {
            for i in 0..pos_len {
                let abs_idx = base_vertex
                    .checked_add(i)
                    .ok_or_else(|| IoError::Import("glTF index overflow".into()))?;
                out_indices.push(abs_idx);
            }
        }
    }
    Ok(())
}
