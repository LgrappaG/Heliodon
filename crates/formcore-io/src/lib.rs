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
use formcore::state::{is_valid_logical_asset_id, sanitize_asset_id};
use formcore::{generate_procedural, FormMesh};
use serde::Deserialize;

pub use builtin::{load_builtin_mesh, resolve_builtin_head_alias};
pub use hdr::{load_radiance_hdr, HdrImage};
pub use normalize::{normalize_and_optimize_mesh, normalize_mesh};
pub use optimize::{optimize_mesh, MeshOptimizationBudget, MeshOptimizationReport};
pub use rig::{build_skinned_matrices, RigBoneMap, RigRegion};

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

    let (mesh, rig_map, optimization) = match ext.as_str() {
        "glb" | "gltf" => import_gltf::load_gltf_file_with_budget(path, &id, manifest_bone_map, budget)?,
        "obj" => {
            let (m, rep) = import_obj::load_obj_file_with_budget(path, &id, budget)?;
            (m, None, rep)
        }
        "fbx" => import_fbx::load_fbx_file_with_budget(path, &id, manifest_bone_map, budget)?,
        other => return Err(IoError::UnsupportedFormat(other.to_string())),
    };

    Ok(LoadedAsset {
        mesh,
        rig_map,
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

    // Direct embedded human head models (`model1..5`).
    if matches!(asset_id, "model1" | "model2" | "model3" | "model4" | "model5") {
        if let Some(mesh) = load_builtin_mesh(asset_id)? {
            return Ok(LoadedAsset {
                mesh,
                rig_map: None,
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
        if let Some(mesh) = load_builtin_mesh(asset_id)? {
            return Ok(LoadedAsset {
                mesh,
                rig_map: None,
                used_fallback: false,
                optimization: None,
            });
        }
    }

    if let Some(proc_mesh) = generate_procedural(asset_id) {
        return Ok(LoadedAsset {
            mesh: proc_mesh,
            rig_map: None,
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
}
