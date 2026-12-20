//! glTF 2.0 / `.glb` importer (`gltf 1.4.x`) with 64-joint skinning & articulated hand extraction.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use formcore::hand_rig::{HandJointId, HandRigJoint, HandRigSkeleton};
use formcore::uniforms::{IDENTITY_MAT4, MAX_JOINTS, RIG_TIER_SKINNED_64, RIG_TIER_STATIC_TURNTABLE};
use formcore::{FormMesh, FormVertex};
use glam::{Mat3, Mat4, Quat, Vec3, Vec3Swizzles};

use crate::normalize::{finalize_normals_and_tangents, normalize_and_optimize_mesh};
use crate::optimize::{MeshOptimizationBudget, MeshOptimizationReport};
use crate::rig::{is_hand_joint_set, map_hand_joint_name, RigBoneMap};
use crate::IoError;

pub type ImportedGltfFull = (
    FormMesh,
    Option<RigBoneMap>,
    Option<HandRigSkeleton>,
    MeshOptimizationReport,
);

pub fn load_gltf_file(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<(FormMesh, Option<RigBoneMap>), IoError> {
    let (m, r, _, _) = load_gltf_file_full(
        path,
        asset_id,
        manifest_bone_map,
        MeshOptimizationBudget::default(),
    )?;
    Ok((m, r))
}

pub fn load_gltf_file_with_budget(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<(FormMesh, Option<RigBoneMap>, MeshOptimizationReport), IoError> {
    let (m, r, _, rep) = load_gltf_file_full(path, asset_id, manifest_bone_map, budget)?;
    Ok((m, r, rep))
}

pub fn load_gltf_file_full(
    path: &Path,
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<ImportedGltfFull, IoError> {
    let (doc, buffers, _) =
        gltf::import(path).map_err(|e| IoError::Import(format!("glTF import failed: {e}")))?;
    extract_gltf_document(&doc, &buffers, asset_id, manifest_bone_map, budget, false)
}

pub fn load_gltf_slice(
    bytes: &[u8],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<(FormMesh, Option<RigBoneMap>), IoError> {
    let (m, r, _, _) = load_gltf_slice_full(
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
    let (m, r, _, rep) = load_gltf_slice_full(bytes, asset_id, manifest_bone_map, budget)?;
    Ok((m, r, rep))
}

pub fn load_gltf_slice_full(
    bytes: &[u8],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<ImportedGltfFull, IoError> {
    let (doc, buffers, _) = gltf::import_slice(bytes)
        .map_err(|e| IoError::Import(format!("glTF slice import failed: {e}")))?;
    extract_gltf_document(&doc, &buffers, asset_id, manifest_bone_map, budget, false)
}

/// Fast-path glTF loader for pre-optimized embedded built-in GLBs (skips re-welding and unused MikkTSpace).
pub fn load_gltf_slice_builtin(bytes: &[u8], asset_id: &str) -> Result<ImportedGltfFull, IoError> {
    let (doc, buffers, _) = gltf::import_slice(bytes)
        .map_err(|e| IoError::Import(format!("glTF slice import failed: {e}")))?;
    extract_gltf_document(
        &doc,
        &buffers,
        asset_id,
        None,
        MeshOptimizationBudget {
            enabled: false,
            ..Default::default()
        },
        true,
    )
}

fn extract_gltf_document(
    doc: &gltf::Document,
    buffers: &[gltf::buffer::Data],
    asset_id: &str,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
    builtin_fast: bool,
) -> Result<ImportedGltfFull, IoError> {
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

    let is_hand_rig = !joint_names.is_empty() && is_hand_joint_set(&joint_names);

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
            walk_nodes_iterative(
                node,
                &mut visited,
                doc.nodes().len(),
                buffers,
                &mut vertices,
                &mut indices,
            )?;
        }
    }

    if vertices.is_empty() || indices.is_empty() {
        return Err(IoError::EmptyGeometry("glTF contains no triangle geometry".into()));
    }

    let mut mesh = FormMesh::new(asset_id, vertices, indices);

    if is_hand_rig {
        if let Some(skin) = doc.skins().next() {
            let skeleton = build_hand_skeleton_and_normalize_mesh(doc, &skin, buffers, &mut mesh);
            mesh.rig_tier = RIG_TIER_SKINNED_64;
            finalize_normals_and_tangents(&mut mesh, true, !builtin_fast);
            let report = MeshOptimizationReport {
                original_verts: mesh.vertices.len(),
                original_tris: mesh.indices.len() / 3,
                final_verts: mesh.vertices.len(),
                final_tris: mesh.indices.len() / 3,
                was_decimated: false,
            };
            return Ok((mesh, None, Some(skeleton), report));
        }
    }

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

    let report = if builtin_fast {
        let original_verts = mesh.vertices.len();
        let original_tris = mesh.indices.len() / 3;
        mesh.normalize_to_unit_sphere();
        finalize_normals_and_tangents(&mut mesh, true, false);
        MeshOptimizationReport {
            original_verts,
            original_tris,
            final_verts: mesh.vertices.len(),
            final_tris: mesh.indices.len() / 3,
            was_decimated: false,
        }
    } else {
        normalize_and_optimize_mesh(&mut mesh, budget, true, true, true)
    };
    Ok((mesh, rig_map, None, report))
}

type NodeTrs = ([f32; 3], [f32; 4], [f32; 3]);

fn build_hand_skeleton_and_normalize_mesh(
    doc: &gltf::Document,
    skin: &gltf::Skin<'_>,
    buffers: &[gltf::buffer::Data],
    mesh: &mut FormMesh,
) -> HandRigSkeleton {
    let mut node_parent: HashMap<usize, usize> = HashMap::new();
    let mut node_local: HashMap<usize, Mat4> = HashMap::new();
    let mut node_trs: HashMap<usize, NodeTrs> = HashMap::new();

    for node in doc.nodes() {
        let (t, r, s) = node.transform().decomposed();
        node_trs.insert(node.index(), (t, r, s));
        node_local.insert(node.index(), Mat4::from_cols_array_2d(&node.transform().matrix()));
        for child in node.children() {
            node_parent.insert(child.index(), node.index());
        }
    }

    let joint_nodes: Vec<gltf::Node<'_>> = skin.joints().take(MAX_JOINTS).collect();
    let joint_names: Vec<String> = joint_nodes
        .iter()
        .map(|n| {
            n.name()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("joint_{}", n.index()))
        })
        .collect();
    let has_thumb_01 = joint_names.iter().any(|n| {
        let low = n.to_ascii_lowercase();
        low.contains("thumb_01") || low.contains("thumb1") || low.contains("thumb_proximal")
    });

    let mut node_to_joint: HashMap<usize, usize> = HashMap::new();
    for (ji, node) in joint_nodes.iter().enumerate() {
        node_to_joint.insert(node.index(), ji);
    }

    let skin_reader = skin.reader(|b| buffers.get(b.index()).map(|d| d.0.as_slice()));
    let ibms: Vec<[[f32; 4]; 4]> = skin_reader
        .read_inverse_bind_matrices()
        .map(|iter| iter.collect())
        .unwrap_or_default();

    let compute_node_world = |start_node: usize| -> Mat4 {
        let mut chain = Vec::new();
        let mut cur = Some(start_node);
        let mut guard = 0usize;
        while let Some(nid) = cur {
            chain.push(nid);
            cur = node_parent.get(&nid).copied();
            guard += 1;
            if guard > doc.nodes().len().max(1) {
                break;
            }
        }
        let mut m = Mat4::IDENTITY;
        for nid in chain.into_iter().rev() {
            if let Some(lm) = node_local.get(&nid) {
                m *= *lm;
            }
        }
        m
    };

    let mut root_pre_transform = IDENTITY_MAT4;
    for (ji, node) in joint_nodes.iter().enumerate() {
        let p_in_skin = node_parent
            .get(&node.index())
            .and_then(|pid| node_to_joint.get(pid).copied());
        if p_in_skin.is_none() && ji == 0 {
            if let Some(&anc_id) = node_parent.get(&node.index()) {
                root_pre_transform = compute_node_world(anc_id).to_cols_array_2d();
            }
        }
    }

    let mut joints = Vec::with_capacity(joint_nodes.len());
    let mut unmapped_joints = Vec::new();
    let mut rest_world_mats: Vec<Mat4> = Vec::with_capacity(joint_nodes.len());
    let mut rest_world_by_id: HashMap<HandJointId, Vec3> = HashMap::new();

    for (ji, node) in joint_nodes.iter().enumerate() {
        let name = joint_names[ji].clone();
        let joint_id = map_hand_joint_name(&name, has_thumb_01);
        if joint_id.is_none() {
            eprintln!("[formcore-io] unmapped hand deform joint: {name}");
            unmapped_joints.push(name.clone());
        }
        let parent = node_parent
            .get(&node.index())
            .and_then(|pid| node_to_joint.get(pid).copied());
        let (t, r, s) = node_trs
            .get(&node.index())
            .copied()
            .unwrap_or(([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]));
        let ibm = ibms.get(ji).copied().unwrap_or(IDENTITY_MAT4);
        let rw = compute_node_world(node.index());
        rest_world_mats.push(rw);
        if let Some(jid) = joint_id {
            rest_world_by_id.insert(jid, rw.w_axis.truncate());
        }
        joints.push(HandRigJoint {
            name,
            joint_id,
            parent,
            rest_translation: t,
            rest_rotation: r,
            rest_scale: s,
            inverse_bind_matrix: ibm,
            local_flex_axis: [-1.0, 0.0, 0.0],
            local_splay_axis: [0.0, 0.0, 1.0],
            local_twist_axis: [0.0, 1.0, 0.0],
        });
    }

    // Topological sort so parents always evaluate before children.
    let mut topo_order = Vec::with_capacity(joints.len());
    let mut placed = vec![false; joints.len()];
    for _ in 0..joints.len() {
        let mut progressed = false;
        for i in 0..joints.len() {
            if placed[i] {
                continue;
            }
            let ready = match joints[i].parent {
                None => true,
                Some(p) => p >= joints.len() || placed[p],
            };
            if ready {
                placed[i] = true;
                topo_order.push(i);
                progressed = true;
            }
        }
        if !progressed {
            for (i, is_placed) in placed.iter().enumerate() {
                if !*is_placed {
                    topo_order.push(i);
                }
            }
            break;
        }
    }

    // Compute similarity normalization M_norm = S(scale) * R_align * T(-center).
    let mut min_p = Vec3::splat(f32::INFINITY);
    let mut max_p = Vec3::splat(f32::NEG_INFINITY);
    for v in &mesh.vertices {
        let p = Vec3::from_array(v.position);
        min_p = min_p.min(p);
        max_p = max_p.max(p);
    }
    let center = 0.5 * (min_p + max_p);

    // Align true palm plane normal toward +Z (default camera), verified against finger curl direction.
    let curl_dir_raw = if let (Some(&m1), Some(&m2), Some(&m3)) = (
        rest_world_by_id.get(&HandJointId::Middle01),
        rest_world_by_id.get(&HandJointId::Middle02),
        rest_world_by_id.get(&HandJointId::Middle03),
    ) {
        let d12 = (m2 - m1).normalize_or_zero();
        let d23 = (m3 - m2).normalize_or_zero();
        (d23 - d12).normalize_or_zero()
    } else {
        Vec3::Z
    };

    let palm_n_raw = if let (Some(&pw), Some(&pi), Some(&pp)) = (
        rest_world_by_id.get(&HandJointId::Wrist),
        rest_world_by_id.get(&HandJointId::PalmIndex),
        rest_world_by_id.get(&HandJointId::PalmPinky),
    ) {
        let mut n = (pi - pw).cross(pp - pw).normalize_or_zero();
        if curl_dir_raw.length_squared() > 1e-4 && n.dot(curl_dir_raw) < 0.0 {
            n = -n;
        }
        if n.length_squared() > 1e-4 {
            n
        } else {
            curl_dir_raw
        }
    } else {
        curl_dir_raw
    };

    let yaw_align_rad = if palm_n_raw.xz().length_squared() > 1e-4 {
        -palm_n_raw.x.atan2(palm_n_raw.z)
    } else {
        (-42.0_f32).to_radians()
    };

    let r_align = Mat4::from_rotation_y(yaw_align_rad);
    let align_q = Quat::from_rotation_y(yaw_align_rad);

    // Compute orthonormal palm-aligned anatomical axes in each joint's local rest space.
    let palm_n_w = {
        let n = align_q.mul_vec3(palm_n_raw).normalize_or_zero();
        if n.length_squared() > 1e-4 { n } else { Vec3::Z }
    };
    let palm_radial_w = if let (Some(&pi), Some(&pp)) = (
        rest_world_by_id.get(&HandJointId::PalmIndex),
        rest_world_by_id.get(&HandJointId::PalmPinky),
    ) {
        let r = align_q.mul_vec3(pi - pp).normalize_or_zero();
        if r.length_squared() > 1e-4 { r } else { Vec3::X }
    } else {
        Vec3::X
    };

    for (ji, joint) in joints.iter_mut().enumerate() {
        let w_aligned = r_align * rest_world_mats[ji];
        let c0 = w_aligned.x_axis.truncate().normalize_or_zero();
        let c1 = w_aligned.y_axis.truncate().normalize_or_zero();
        let c2 = w_aligned.z_axis.truncate().normalize_or_zero();
        if c0.length_squared() < 1e-6 || c1.length_squared() < 1e-6 || c2.length_squared() < 1e-6 {
            continue;
        }
        let w_rot_inv = Quat::from_mat3(&Mat3::from_cols(c0, c1, c2)).inverse();
        let bone_dir_w = c1;

        let (flex_w, splay_w, twist_w) = match joint.joint_id {
            Some(HandJointId::Wrist) => {
                let f = bone_dir_w.cross(palm_n_w).normalize_or_zero();
                let s = bone_dir_w.cross(palm_radial_w).normalize_or_zero();
                (f, s, bone_dir_w)
            }
            Some(HandJointId::PalmThumb | HandJointId::Thumb01) => {
                // Palm-projected CMC saddle frame:
                // splay_w rotates bone_dir cleanly out of the palm toward +palm_n_w (palmar lift)
                // without dragging the metacarpal downward (-Y).
                // flex_w sweeps orthogonally across the palm toward -palm_radial_w (opposition/adduction).
                let s = bone_dir_w.cross(palm_n_w).normalize_or_zero();
                let mut f = s.cross(bone_dir_w).normalize_or_zero();
                if f.cross(bone_dir_w).dot(-palm_radial_w) < 0.0 {
                    f = -f;
                }
                if s.length_squared() > 1e-6 && f.length_squared() > 1e-6 {
                    (f, s, bone_dir_w)
                } else {
                    (-c0, c2, c1)
                }
            }
            Some(HandJointId::Thumb02 | HandJointId::Thumb03) => {
                // Distal thumb phalanx hinges keep the native local frame when aligned with pad/nail.
                let flex_move = (-c0).cross(c1);
                let lift_move = c2.cross(c1);
                let native_ok =
                    flex_move.dot(-palm_radial_w) > 0.35 && lift_move.dot(palm_n_w) > 0.25;
                if native_ok {
                    (-c0, c2, c1)
                } else {
                    let s = c1.cross(palm_n_w).normalize_or_zero();
                    let mut f = s.cross(c1).normalize_or_zero();
                    if f.cross(c1).dot(-palm_radial_w) < 0.0 {
                        f = -f;
                    }
                    (f, s, c1)
                }
            }
            Some(jid) => {
                // Subtle anatomical flexion convergence toward palm center so fingers never collide.
                let conv_deg: f32 = match jid {
                    HandJointId::Index01 | HandJointId::Index02 | HandJointId::Index03 => 2.5,
                    HandJointId::Middle01 | HandJointId::Middle02 | HandJointId::Middle03 => 0.0,
                    HandJointId::Ring01 | HandJointId::Ring02 | HandJointId::Ring03 | HandJointId::PalmRing => -2.0,
                    HandJointId::Pinky01 | HandJointId::Pinky02 | HandJointId::Pinky03 | HandJointId::PalmPinky => -4.0,
                    _ => 0.0,
                };
                let base_f = bone_dir_w.cross(palm_n_w).normalize_or_zero();
                let f = Quat::from_axis_angle(palm_n_w, conv_deg.to_radians())
                    .mul_vec3(base_f)
                    .normalize_or_zero();
                let s = bone_dir_w.cross(f).normalize_or_zero();
                (f, s, bone_dir_w)
            }
            None => continue,
        };

        if flex_w.length_squared() > 1e-6 {
            joint.local_flex_axis = w_rot_inv.mul_vec3(flex_w).normalize().to_array();
        }
        if splay_w.length_squared() > 1e-6 {
            joint.local_splay_axis = w_rot_inv.mul_vec3(splay_w).normalize().to_array();
        }
        if twist_w.length_squared() > 1e-6 {
            joint.local_twist_axis = w_rot_inv.mul_vec3(twist_w).normalize().to_array();
        }
    }

    let mut max_r = 0.0_f32;
    for v in &mesh.vertices {
        let p = Vec3::from_array(v.position) - center;
        max_r = max_r.max(r_align.transform_vector3(p).length());
    }
    let scale = if max_r > 1e-6 { 0.5 / max_r } else { 1.0 };
    let norm_m = Mat4::from_scale(Vec3::splat(scale)) * r_align * Mat4::from_translation(-center);
    let norm_inv_m = norm_m.inverse();

    for v in &mut mesh.vertices {
        v.position = norm_m.transform_point3(Vec3::from_array(v.position)).to_array();
        let n = Vec3::from_array(v.normal);
        if n.length_squared() > 1e-8 {
            v.normal = align_q.mul_vec3(n).normalize().to_array();
        }
        let t_vec = Vec3::new(v.tangent[0], v.tangent[1], v.tangent[2]);
        if t_vec.length_squared() > 1e-8 {
            let rt = align_q.mul_vec3(t_vec).normalize();
            v.tangent = [rt.x, rt.y, rt.z, v.tangent[3]];
        }
    }

    HandRigSkeleton {
        joints,
        topo_order,
        root_pre_transform,
        norm_matrix: norm_m.to_cols_array_2d(),
        norm_inv_matrix: norm_inv_m.to_cols_array_2d(),
        unmapped_joints,
    }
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
            // Per glTF 2.0 §3.7.3.2, skinned meshes ignore node transform; joints provide the skinning transform.
            let xform = if node.skin().is_some() {
                Mat4::IDENTITY
            } else {
                world
            };
            append_gltf_mesh(&mesh, xform, buffers, vertices, indices)?;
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
        let normals: Option<Vec<[f32; 3]>> = reader.read_normals().map(|iter| iter.collect());
        let tangents: Option<Vec<[f32; 4]>> = reader.read_tangents().map(|iter| iter.collect());
        let uvs: Option<Vec<[f32; 2]>> = reader.read_tex_coords(0).map(|tc| tc.into_f32().collect());
        let joints: Option<Vec<[u16; 4]>> = reader.read_joints(0).map(|j| j.into_u16().collect());
        let weights: Option<Vec<[f32; 4]>> = reader.read_weights(0).map(|w| w.into_f32().collect());

        let base_vertex = u32::try_from(out_verts.len())
            .map_err(|_| IoError::Import("glTF vertex count exceeds u32".into()))?;
        out_verts.reserve(positions.len());
        for (i, &pos) in positions.iter().enumerate() {
            let p = world.transform_point3(Vec3::from_array(pos));
            let n = if let Some(raw_n) = normals.as_ref().and_then(|v| v.get(i).copied()) {
                let raw_v = Vec3::from_array(raw_n);
                if raw_v.length_squared() > 1e-8 {
                    normal_mat.transform_vector3(raw_v).normalize_or_zero()
                } else {
                    Vec3::ZERO
                }
            } else {
                Vec3::ZERO
            };
            let t_raw = tangents
                .as_ref()
                .and_then(|v| v.get(i).copied())
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let t_vec = if tangents.is_some() {
                world.transform_vector3(Vec3::new(t_raw[0], t_raw[1], t_raw[2]))
            } else {
                Vec3::ZERO
            };
            let j = joints
                .as_ref()
                .and_then(|v| v.get(i).copied())
                .unwrap_or([0, 0, 0, 0]);
            let norm_w = if let Some(w) = weights.as_ref().and_then(|v| v.get(i).copied()) {
                let w_sum = w[0] + w[1] + w[2] + w[3];
                if w_sum > 1e-5 {
                    [w[0] / w_sum, w[1] / w_sum, w[2] / w_sum, w[3] / w_sum]
                } else {
                    [1.0, 0.0, 0.0, 0.0]
                }
            } else {
                [1.0, 0.0, 0.0, 0.0]
            };

            out_verts.push(FormVertex {
                position: p.to_array(),
                normal: n.to_array(),
                tangent: [t_vec.x, t_vec.y, t_vec.z, t_raw[3]],
                uv: uvs
                    .as_ref()
                    .and_then(|v| v.get(i).copied())
                    .unwrap_or([0.0, 0.0]),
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
