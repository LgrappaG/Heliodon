//! `crates/formcore-io` — Native `.glb`/`.gltf`, `.obj`, `.fbx` (`ufbx`), `.hdr`, Auto-Normalizer, and 64-joint rig mapper.

pub mod builtin;
pub mod hdr;
pub mod import_fbx;
pub mod import_gltf;
pub mod import_obj;
pub mod normalize;
pub mod optimize;
pub mod rig;

use std::collections::HashMap;
use std::path::Path;

pub use formcore as formcore_mesh;
use formcore::hand_rig::HandRigSkeleton;
use formcore::state::{is_valid_logical_asset_id, sanitize_asset_id};
use formcore::{generate_procedural, FormMesh};
use serde::Deserialize;

pub use builtin::{
    load_builtin_mesh, load_builtin_mesh_and_hand_rig, load_builtin_shared,
    resolve_builtin_head_alias, CachedBuiltinAsset,
};
pub use hdr::{load_radiance_hdr, HdrImage};
pub use normalize::{normalize_and_optimize_mesh, normalize_mesh};
pub use optimize::{optimize_mesh, MeshOptimizationBudget, MeshOptimizationReport};
pub use rig::{
    build_skinned_matrices, is_hand_joint_set, map_hand_joint_name, RigBoneMap, RigRegion,
};

#[derive(Debug)]
pub enum IoError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Import(String),
    EmptyGeometry(String),
    UnsupportedFormat(String),
    AssetNotFound(String),
}

impl core::fmt::Display for IoError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Json(e) => write!(f, "JSON error: {e}"),
            Self::Import(m) => write!(f, "{m}"),
            Self::EmptyGeometry(m) => write!(f, "{m}"),
            Self::UnsupportedFormat(ext) => write!(f, "unsupported asset extension '{ext}'"),
            Self::AssetNotFound(id) => write!(f, "asset '{id}' not found"),
        }
    }
}

impl std::error::Error for IoError {}

impl From<std::io::Error> for IoError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for IoError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

#[derive(Debug, Clone)]
pub struct LoadedAsset {
    pub mesh: FormMesh,
    pub rig_map: Option<RigBoneMap>,
    pub hand_rig: Option<HandRigSkeleton>,
    pub used_fallback: bool,
    pub optimization: Option<MeshOptimizationReport>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AssetManifest {
    pub schema_version: u32,
    pub user_assets_dir_rel: String,
    pub default_fallback_asset_id: String,
    #[serde(default)]
    pub user_supplied_assets: Vec<UserSuppliedAssetEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UserSuppliedAssetEntry {
    pub asset_id: String,
    pub relative_path: String,
    #[serde(default)]
    pub accepted_formats: Vec<String>,
    pub fallback_asset_id: String,
    #[serde(default)]
    pub bone_map: Option<HashMap<String, Vec<String>>>,
}

impl AssetManifest {
    pub fn from_json_str(json: &str) -> Result<Self, IoError> {
        Ok(serde_json::from_str(json)?)
    }

    pub fn from_embedded() -> Result<Self, IoError> {
        Self::from_json_str(include_str!("../../../assets/manifest.json"))
    }
}

/// Imports a `.glb`, `.gltf`, `.obj`, or `.fbx` file from disk, applying optimization + Auto-Normalizer
/// and extracting any matching 64-joint rig map.
pub fn import_mesh_from_file(
    path: &Path,
    asset_id: Option<&str>,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
) -> Result<LoadedAsset, IoError> {
    import_mesh_from_file_with_budget(
        path,
        asset_id,
        manifest_bone_map,
        MeshOptimizationBudget::default(),
    )
}

pub fn import_mesh_from_file_with_budget(
    path: &Path,
    asset_id: Option<&str>,
    manifest_bone_map: Option<&HashMap<String, Vec<String>>>,
    budget: MeshOptimizationBudget,
) -> Result<LoadedAsset, IoError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let id = asset_id
        .map(sanitize_asset_id)
        .or_else(|| {
            path.file_stem()
                .and_then(|s| s.to_str())
                .map(sanitize_asset_id)
        })
        .unwrap_or_else(|| "imported_asset".to_string());

    let (mesh, rig_map, hand_rig, optimization) = match ext.as_str() {
        "glb" | "gltf" => {
            import_gltf::load_gltf_file_full(path, &id, manifest_bone_map, budget)?
        }
        "obj" => {
            let (m, rep) = import_obj::load_obj_file_with_budget(path, &id, budget)?;
            (m, None, None, rep)
        }
        "fbx" => {
            let (m, r, rep) =
                import_fbx::load_fbx_file_with_budget(path, &id, manifest_bone_map, budget)?;
            (m, r, None, rep)
        }
        other => return Err(IoError::UnsupportedFormat(other.to_string())),
    };

    Ok(LoadedAsset {
        mesh,
        rig_map,
        hand_rig,
        used_fallback: false,
        optimization: Some(optimization),
    })
}

/// Resolves `asset_id` against embedded built-ins (`model1..5`), procedural primitives,
/// then user files in `user_dir`, falling back cleanly if absent.
pub fn load_asset_from_manifest(
    manifest: &AssetManifest,
    asset_id: &str,
    user_dir: &Path,
) -> Result<LoadedAsset, IoError> {
    if !is_valid_logical_asset_id(asset_id) {
        return Err(IoError::AssetNotFound(format!(
            "invalid logical asset_id '{asset_id}'"
        )));
    }

    // Direct embedded human head models (`model1..5`) and articulated hand (`hand_right`).
    if matches!(
        asset_id,
        "model1" | "model2" | "model3" | "model4" | "model5" | "hand_right"
    ) {
        if let Some((mesh, hand_rig)) = load_builtin_mesh_and_hand_rig(asset_id)? {
            return Ok(LoadedAsset {
                mesh,
                rig_map: None,
                hand_rig,
                used_fallback: false,
                optimization: None,
            });
        }
    }

    // Legacy head IDs: check user overrides first if present, else resolve embedded model1..3.
    if matches!(asset_id, "asaro_head" | "proc_bust_proxy" | "proc_planar_head") {
        for ext in ["glb", "gltf", "obj", "fbx"] {
            let p = user_dir.join(format!("{asset_id}.{ext}"));
            if p.is_file() {
                if let Ok(loaded) = import_mesh_from_file(&p, Some(asset_id), None) {
                    return Ok(loaded);
                }
            }
        }
        if let Some((mesh, hand_rig)) = load_builtin_mesh_and_hand_rig(asset_id)? {
            return Ok(LoadedAsset {
                mesh,
                rig_map: None,
                hand_rig,
                used_fallback: false,
                optimization: None,
            });
        }
    }

    if let Some(proc_mesh) = generate_procedural(asset_id) {
        return Ok(LoadedAsset {
            mesh: proc_mesh,
            rig_map: None,
            hand_rig: None,
            used_fallback: false,
            optimization: None,
        });
    }

    if let Some(entry) = manifest
        .user_supplied_assets
        .iter()
        .find(|e| e.asset_id == asset_id)
    {
        let primary_path = user_dir.join(&entry.relative_path);
        let mut candidate_paths = vec![primary_path.clone()];
        if let Some(stem) = Path::new(&entry.relative_path).file_stem() {
            for ext in &entry.accepted_formats {
                let alt = user_dir.join(format!("{}.{ext}", stem.to_string_lossy()));
                if alt != primary_path {
                    candidate_paths.push(alt);
                }
            }
        }

        for p in candidate_paths {
            if p.is_file() {
                if let Ok(loaded) =
                    import_mesh_from_file(&p, Some(&entry.asset_id), entry.bone_map.as_ref())
                {
                    return Ok(loaded);
                }
            }
        }

        let fallback_mesh = generate_procedural(&entry.fallback_asset_id)
            .or_else(|| generate_procedural(&manifest.default_fallback_asset_id))
            .ok_or_else(|| IoError::AssetNotFound(asset_id.to_string()))?;
        return Ok(LoadedAsset {
            mesh: fallback_mesh,
            rig_map: None,
            hand_rig: None,
            used_fallback: true,
            optimization: None,
        });
    }

    // Check if an ad-hoc file matching `<asset_id>.{glb,gltf,obj,fbx}` exists in `user_dir`.
    for ext in ["glb", "gltf", "obj", "fbx"] {
        let p = user_dir.join(format!("{asset_id}.{ext}"));
        if p.is_file() {
            return import_mesh_from_file(&p, Some(asset_id), None);
        }
    }

    let fallback = generate_procedural(&manifest.default_fallback_asset_id)
        .ok_or_else(|| IoError::AssetNotFound(asset_id.to_string()))?;
    Ok(LoadedAsset {
        mesh: fallback,
        rig_map: None,
        hand_rig: None,
        used_fallback: true,
        optimization: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn loads_five_builtin_models_and_falls_back_cleanly() {
        let manifest = AssetManifest::from_embedded().unwrap();
        let empty_dir = std::env::temp_dir().join("heliodon_empty_user_assets");
        let _ = std::fs::create_dir_all(&empty_dir);

        for (id, max_tris) in [
            ("model1", 35_000usize),
            ("model2", 6_000usize),
            ("model3", 1_200usize),
            ("model4", 35_000usize),
            ("model5", 35_000usize),
        ] {
            let loaded = load_asset_from_manifest(&manifest, id, &empty_dir).unwrap();
            assert!(!loaded.used_fallback);
            let tris = loaded.mesh.indices.len() / 3;
            assert!(tris > 100 && tris <= max_tris, "{id} tris={tris} exceeded {max_tris}");
            for v in &loaded.mesh.vertices {
                assert!(Vec3::from_array(v.position).length() <= 0.501);
            }
        }

        // Legacy asaro_head maps cleanly to embedded model1; unknown asset falls back to proc_sphere.
        let asaro = load_asset_from_manifest(&manifest, "asaro_head", &empty_dir).unwrap();
        assert!(!asaro.used_fallback);
        assert_eq!(asaro.mesh.indices.len() / 3, 30_000);

        let unknown = load_asset_from_manifest(&manifest, "missing_custom_bust", &empty_dir).unwrap();
        assert!(unknown.used_fallback);
        assert_eq!(unknown.mesh.asset_id, "proc_sphere");

        let obj_path = empty_dir.join("test_tri.obj");
        std::fs::write(
            &obj_path,
            "v 1.0 2.0 3.0\nv 3.0 2.0 3.0\nv 2.0 4.0 3.0\nf 1 2 3\n",
        )
        .unwrap();
        let imported = import_mesh_from_file(&obj_path, Some("test_tri"), None).unwrap();
        assert!(!imported.used_fallback);
        assert_eq!(imported.mesh.indices.len(), 3);
        for v in &imported.mesh.vertices {
            assert!(Vec3::from_array(v.position).length() <= 0.5001);
        }

        // Corrupt bytes return Err without panicking.
        let bad_obj = empty_dir.join("bad.glb");
        std::fs::write(&bad_obj, b"not_a_glb_file").unwrap();
        assert!(import_mesh_from_file(&bad_obj, None, None).is_err());

        let _ = std::fs::remove_dir_all(&empty_dir);
    }

    #[test]
    fn imports_in_memory_valid_glb_binary() {
        // Construct a minimal valid GLB v2 (1 triangle) in memory.
        let positions: [f32; 9] = [0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 2.0, 0.0];
        let mut bin = Vec::new();
        for f in positions {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let json = format!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"buffers\":[{{\"byteLength\":{}}}],\"bufferViews\":[{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":36}}],\"accessors\":[{{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[2,2,0]}}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}}}}]}}]}}",
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2_u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F534A_u32.to_le_bytes()); // JSON
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E4942_u32.to_le_bytes()); // BIN
        glb.extend_from_slice(&bin);

        let (mesh, _) = import_gltf::load_gltf_slice(&glb, "mini_glb", None).unwrap();
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        for v in &mesh.vertices {
            assert!(Vec3::from_array(v.position).length() <= 0.5001);
        }
    }

    #[test]
    fn loads_embedded_hand_right_rig_and_evaluates_all_presets() {
        use formcore::hand_rig::{
            evaluate_hand_rig, solve_thumb_ik_world, HandFinger, HandJointId,
        };
        use formcore::state::TurntableDeg;
        use formcore::uniforms::RIG_TIER_SKINNED_64;

        let manifest = AssetManifest::from_embedded().unwrap();
        let empty_dir = std::env::temp_dir().join("heliodon_hand_test_empty");
        let _ = std::fs::create_dir_all(&empty_dir);

        let loaded = load_asset_from_manifest(&manifest, "hand_right", &empty_dir).unwrap();
        assert!(!loaded.used_fallback);
        assert_eq!(loaded.mesh.rig_tier, RIG_TIER_SKINNED_64);
        assert!(loaded.mesh.vertices.len() > 10_000);
        for v in &loaded.mesh.vertices {
            let p = Vec3::from_array(v.position);
            assert!(p.is_finite() && p.length() <= 0.505, "unexpected vertex {p:?}");
            assert!(Vec3::from_array(v.normal).is_finite());
        }

        let skel = loaded.hand_rig.expect("hand_right must produce HandRigSkeleton");
        assert_eq!(skel.joints.len(), 22);
        assert!(
            skel.unmapped_joints.is_empty(),
            "all 22 deform bones should map cleanly, unmapped={:?}",
            skel.unmapped_joints
        );

        // Verify all 4 thumb joints have orthogonal local_flex_axis and local_splay_axis.
        for j in skel.joints.iter().filter(|j| j.joint_id.and_then(|id| id.finger()) == Some(HandFinger::Thumb)) {
            let f = Vec3::from_array(j.local_flex_axis);
            let s = Vec3::from_array(j.local_splay_axis);
            assert!(
                f.dot(s).abs() < 0.05,
                "thumb joint {} flex/splay axes are not orthogonal: dot={}",
                j.name,
                f.dot(s)
            );
        }

        let rest_pose = formcore::hand_rig::HandPoseState::default();
        let rest_eval = evaluate_hand_rig(&skel, &rest_pose, &TurntableDeg::default());
        assert_eq!(rest_eval.skinning.skin_meta[0], 22);
        assert_eq!(rest_eval.skinning.skin_meta[1], RIG_TIER_SKINNED_64);

        // At rest pose, every joint dual quaternion should represent identity (q or -q).
        for (ji, dq) in rest_eval
            .skinning
            .joint_dual_quats
            .iter()
            .take(22)
            .enumerate()
        {
            let w_abs = dq.real[3].abs();
            assert!(
                (w_abs - 1.0).abs() < 1e-3 && dq.dual.iter().all(|v| v.abs() < 1e-3),
                "rest skin dual_quat[{ji}]={dq:?} != identity",
            );
        }

        let tip_of = |eval: &formcore::hand_rig::HandEvalOutput, f: usize| -> Vec3 {
            eval.finger_tip_world_positions[f]
                .map(Vec3::from_array)
                .expect("finger tip position must be computed")
        };

        let rest_t03 = Vec3::from_array(
            rest_eval.joint_world_positions[rest_eval.finger_joint_indices[0][2].unwrap()],
        );

        // Evaluate all 8 presets: verify finite dual quats, Pinch proximity, no web-crater drop, and frontal wrap.
        for preset_id in ["relaxed", "open", "fist", "point", "pinch", "peace", "grasp", "cup"] {
            let mut p = rest_pose.clone();
            p.apply_preset(preset_id).unwrap();
            let ev = evaluate_hand_rig(&skel, &p, &TurntableDeg::default());
            for dq in ev.skinning.joint_dual_quats.iter().take(22) {
                let norm_sq: f32 = dq.real.iter().map(|v| v * v).sum();
                assert!(
                    (norm_sq - 1.0).abs() < 1e-4
                        && dq.real.iter().all(|v| v.is_finite())
                        && dq.dual.iter().all(|v| v.is_finite())
                );
            }
            if preset_id == "pinch" {
                let dist = (tip_of(&ev, 0) - tip_of(&ev, 1)).length();
                assert!(dist < 0.10, "pinch thumb-to-index distance too large: {dist}");
            }
            if matches!(preset_id, "fist" | "point" | "peace") {
                let t03 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][2].unwrap()],
                );
                assert!(
                    t03.y >= rest_t03.y - 0.04,
                    "{preset_id} thumb_03 plunged downward into web crater: t03.y={} vs rest={}",
                    t03.y,
                    rest_t03.y
                );
            }
            if preset_id == "fist" {
                let t03 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][2].unwrap()],
                );
                let idx_mcp = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[1][0].unwrap()],
                );
                let t04 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][3].unwrap()],
                );
                let t_tip = tip_of(&ev, 0);
                let idx_pip = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[1][1].unwrap()],
                );
                let mid_pip = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[2][1].unwrap()],
                );
                let rng_pip = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[3][1].unwrap()],
                );
                assert!(
                    t03.x > idx_mcp.x,
                    "fist outer thumb MCP knuckle x={} should stay radial/outside index_01 x={}",
                    t03.x,
                    idx_mcp.x
                );
                assert!(
                    t_tip.x > rng_pip.x,
                    "fist thumb tip x={} overshot ring_02 x={} (should stay short around middle)",
                    t_tip.x,
                    rng_pip.x
                );
                assert!(
                    t04.z > idx_pip.z && t04.z > mid_pip.z,
                    "fist thumb_04 z={} should sit in front of index_02 z={} and middle_02 z={}",
                    t04.z,
                    idx_pip.z,
                    mid_pip.z
                );
            }
            if preset_id == "point" {
                let t03 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][2].unwrap()],
                );
                let idx_mcp = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[1][0].unwrap()],
                );
                let t04 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][3].unwrap()],
                );
                let mid_pip = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[2][1].unwrap()],
                );
                assert!(
                    t03.x > idx_mcp.x,
                    "point outer thumb MCP knuckle x={} should stay radial/outside index_01 x={}",
                    t03.x,
                    idx_mcp.x
                );
                assert!(
                    t04.z > mid_pip.z,
                    "point thumb_04 z={} should sit in front of middle_02 z={}",
                    t04.z,
                    mid_pip.z
                );
            }
            if preset_id == "peace" {
                let t04 = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[0][3].unwrap()],
                );
                let rng_pip = Vec3::from_array(
                    ev.joint_world_positions[ev.finger_joint_indices[3][1].unwrap()],
                );
                assert!(
                    t04.z > rng_pip.z,
                    "peace thumb_04 z={} should sit in front of ring_02 z={}",
                    t04.z,
                    rng_pip.z
                );
            }
        }

        // Verify real-mesh thumb IK drives the thumb toward the relaxed index fingertip cleanly.
        let mut ik_pose = rest_pose.clone();
        ik_pose.fingers[1].curl = 0.45;
        let idx_ev = evaluate_hand_rig(&skel, &ik_pose, &TurntableDeg::default());
        let idx_tip = tip_of(&idx_ev, 1);
        let cmc_pos = Vec3::from_array(
            idx_ev.joint_world_positions[skel
                .joints
                .iter()
                .position(|j| j.joint_id == Some(HandJointId::PalmThumb))
                .unwrap()],
        );
        let target = idx_tip + (cmc_pos - idx_tip).normalize() * 0.03;
        let ik_err = solve_thumb_ik_world(&skel, &mut ik_pose, &TurntableDeg::default(), target);
        assert!(ik_err < 0.035, "real-mesh thumb IK error too large: {ik_err}");

        let mut wrist_bent = rest_pose;
        wrist_bent.wrist_tilt = 75.0;
        let bent_eval = evaluate_hand_rig(&skel, &wrist_bent, &TurntableDeg::default());
        for dq in bent_eval.skinning.joint_dual_quats.iter().take(22) {
            let norm_sq: f32 = dq.real.iter().map(|v| v * v).sum();
            assert!((norm_sq - 1.0).abs() < 1e-4 && dq.dual.iter().all(|v| v.is_finite()));
        }

        let _ = std::fs::remove_dir_all(&empty_dir);
    }

    #[test]
    #[ignore = "renders multi-angle PNG contact sheets for visual inspection"]
    fn render_hand_pose_contact_sheet() {
        use crate::import_gltf::load_gltf_file_full;
        use formcore::hand_rig::{evaluate_hand_rig, HandPoseState};
        use formcore::pipeline::{encode_rgba8_png, FormCoreEngine, HeadlessConfig};
        use formcore::state::{HeliodonState, TurntableDeg};

        let glb_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("builtin")
            .join("hand_right.glb");
        let (mesh, _rig, skel_opt, _rep) = load_gltf_file_full(
            &glb_path,
            "hand_right",
            None,
            MeshOptimizationBudget::default(),
        )
        .expect("hand_right.glb must load");
        let skel = skel_opt.expect("hand skeleton must be present");

        let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default())
            .expect("headless wgpu engine must initialize");
        engine.set_mesh(&mesh).expect("hand mesh must upload");

        let out_dir = std::env::var("HELIODON_HAND_SHEET_DIR").unwrap_or_else(|_| {
            std::env::temp_dir()
                .join("heliodon_hand_renders")
                .to_string_lossy()
                .into_owned()
        });
        std::fs::create_dir_all(&out_dir).expect("create output directory");

        let tile: u32 = 320;
        let views: [(&str, f32, f32); 3] = [
            ("front", 0.0, 6.0),
            ("three_quarter", 42.0, 8.0),
            ("side_radial", 82.0, 6.0),
        ];

        let mut render_sheet = |filename: &str, presets: &[Option<&str>]| {
            let sheet_w = tile * 3;
            let sheet_h = tile * (presets.len() as u32);
            let mut sheet_rgba = vec![0_u8; (sheet_w * sheet_h * 4) as usize];

            for (row, preset_opt) in presets.iter().enumerate() {
                let mut pose = HandPoseState::default();
                if let Some(pid) = preset_opt {
                    pose.apply_preset(pid).unwrap();
                }
                let eval = evaluate_hand_rig(&skel, &pose, &TurntableDeg::default());

                for (col, (_vname, yaw, pitch)) in views.iter().enumerate() {
                    let mut state = HeliodonState::default();
                    state.asset.asset_id = "hand_right".to_string();
                    state.asset.hand_pose = pose.clone();
                    state.camera.yaw_deg = *yaw;
                    state.camera.pitch_deg = *pitch;
                    state.camera.distance = 3.1;
                    state.camera.focal_length_mm = 85;
                    if let Some(light) = state.lighting.lights.first_mut() {
                        light.azimuth_deg = 35.0;
                        light.elevation_deg = 35.0;
                        light.intensity = 2.6;
                    }

                    let frame = engine
                        .render_full_to_rgba8(
                            &state,
                            Some(&eval.skinning),
                            None,
                            tile,
                            tile,
                            1.0,
                            false,
                        )
                        .expect("headless render must succeed");

                    for y in 0..tile {
                        let src_off = ((y * tile) * 4) as usize;
                        let dst_y = (row as u32) * tile + y;
                        let dst_x = (col as u32) * tile;
                        let dst_off = ((dst_y * sheet_w + dst_x) * 4) as usize;
                        let row_bytes = (tile * 4) as usize;
                        sheet_rgba[dst_off..dst_off + row_bytes]
                            .copy_from_slice(&frame.rgba8[src_off..src_off + row_bytes]);
                    }
                }
            }

            let png = encode_rgba8_png(sheet_w, sheet_h, &sheet_rgba).expect("encode PNG");
            let out_path = Path::new(&out_dir).join(filename);
            std::fs::write(&out_path, png).expect("write PNG");
            println!("Wrote {}", out_path.display());
        };

        render_sheet("sheet_a.png", &[None, Some("fist"), Some("point")]);
        render_sheet("sheet_b.png", &[Some("peace"), Some("pinch"), Some("grasp")]);
    }

    #[test]
    fn wave2_real_4slot_left_hand_pinch_pen_and_cup_render() {
        use formcore::hand_rig::{compute_hand_socket_transform, HandPoseState};
        use formcore::pipeline::{encode_rgba8_png, FormCoreEngine, HeadlessConfig};
        use formcore::state::{HandSocketKind, StateController};
        use glam::{Mat4, Vec3};
        use std::sync::Arc;

        let manifest = AssetManifest::from_embedded().unwrap();
        let empty_dir = std::env::temp_dir().join("heliodon_wave2_real_empty");
        let _ = std::fs::create_dir_all(&empty_dir);

        let head = load_asset_from_manifest(&manifest, "model1", &empty_dir).unwrap();
        let hand = load_asset_from_manifest(&manifest, "hand_right", &empty_dir).unwrap();
        let pen = load_asset_from_manifest(&manifest, "prop_pen", &empty_dir).unwrap();
        let cup = load_asset_from_manifest(&manifest, "prop_cup", &empty_dir).unwrap();
        assert!(!pen.used_fallback && !cup.used_fallback);

        let hand_rig = Arc::new(hand.hand_rig.expect("hand_right rig"));
        let mut pose = HandPoseState::default();
        pose.apply_preset("pinch").unwrap();
        pose.mirror_left = true;
        pose.wrist_tilt = 14.0;

        let hand_world = Mat4::from_translation(Vec3::new(-0.72, -0.08, 0.25));
        let pinch_m =
            compute_hand_socket_transform(&hand_rig, HandSocketKind::Pinch, &pose, hand_world)
                .expect("real Pinch socket matrix");
        let palm_m =
            compute_hand_socket_transform(&hand_rig, HandSocketKind::Palm, &pose, hand_world)
                .expect("real Palm socket matrix");
        assert!(pinch_m.is_finite() && pinch_m.determinant() > 0.0);
        assert!(palm_m.is_finite() && palm_m.determinant() > 0.0);

        let mut engine = FormCoreEngine::new_headless(HeadlessConfig::default()).unwrap();
        engine.set_slot_mesh(0, &head.mesh).unwrap();
        engine.set_slot_mesh(1, &hand.mesh).unwrap();
        engine.set_slot_hand_rig(1, Some(Arc::clone(&hand_rig)));
        engine.set_slot_mesh(2, &pen.mesh).unwrap();
        engine.set_slot_mesh(3, &cup.mesh).unwrap();

        let mut ctrl = StateController::default();
        ctrl.set_slot_asset(0, "model1", Some("Head")).unwrap();
        ctrl.set_slot_transform(0, [0.35, 0.05, 0.0], [0.0, -18.0, 0.0], 0.95)
            .unwrap();
        ctrl.set_slot_asset(1, "hand_right", Some("Left Hand")).unwrap();
        ctrl.set_slot_transform(1, [-0.62, -0.08, 0.25], [0.0, 22.0, 0.0], 0.85)
            .unwrap();
        ctrl.set_slot_asset(2, "prop_pen", Some("Stylus")).unwrap();
        ctrl.set_slot_socket(2, HandSocketKind::Pinch, Some(1)).unwrap();
        ctrl.set_slot_asset(3, "prop_cup", Some("Cup")).unwrap();
        ctrl.set_slot_transform(3, [0.0, -0.34, 0.55], [0.0, 15.0, 0.0], 1.0)
            .unwrap();

        let mut state = ctrl.state().clone();
        state.asset.hand_pose = pose;
        state.asset.ground_plane_enabled = true;
        state.camera.distance = 4.6;
        state.camera.pitch_deg = 16.0;
        state.lighting.lights[0].azimuth_deg = 42.0;
        state.lighting.lights[0].elevation_deg = 38.0;

        let frame = engine.render_to_rgba8(&state, 640, 480, false).unwrap();
        assert_eq!(frame.rgba8.len(), 640 * 480 * 4);
        assert!(frame.rgba8.chunks_exact(4).any(|p| p[0] > 120 || p[1] > 120));

        let out_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("tmp");
        std::fs::create_dir_all(&out_dir).unwrap();
        let out_png = out_dir.join("wave2_4slot_left_pinch.png");
        let png_bytes = encode_rgba8_png(frame.width, frame.height, &frame.rgba8).unwrap();
        std::fs::write(&out_png, png_bytes).unwrap();
        assert!(out_png.is_file());
        let _ = std::fs::remove_dir_all(&empty_dir);
    }
}
