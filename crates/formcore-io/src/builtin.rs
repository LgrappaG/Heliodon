//! Embedded pre-optimized human head models (`model1..model5.glb`) and articulated hand (`hand_right.glb`).

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use formcore::hand_rig::HandRigSkeleton;
use formcore::FormMesh;

use crate::import_gltf::load_gltf_slice_builtin;
use crate::IoError;

const MODEL1_GLB: &[u8] = include_bytes!("../../../assets/builtin/model1.glb");
const MODEL2_GLB: &[u8] = include_bytes!("../../../assets/builtin/model2.glb");
const MODEL3_GLB: &[u8] = include_bytes!("../../../assets/builtin/model3.glb");
const MODEL4_GLB: &[u8] = include_bytes!("../../../assets/builtin/model4.glb");
const MODEL5_GLB: &[u8] = include_bytes!("../../../assets/builtin/model5.glb");
const HAND_RIGHT_GLB: &[u8] = include_bytes!("../../../assets/builtin/hand_right.glb");

pub type CachedBuiltinAsset = (Arc<FormMesh>, Option<Arc<HandRigSkeleton>>);

/// Maps legacy human-head preset IDs (`asaro_head`, `proc_bust_proxy`, `proc_planar_head`)
/// onto the canonical `model1..5` IDs when resolving user-facing built-in models.
pub fn resolve_builtin_head_alias(asset_id: &str) -> &str {
    match asset_id {
        "asaro_head" => "model1",
        "proc_bust_proxy" => "model2",
        "proc_planar_head" => "model3",
        other => other,
    }
}

fn builtin_cache() -> &'static RwLock<HashMap<&'static str, CachedBuiltinAsset>> {
    static CACHE: OnceLock<RwLock<HashMap<&'static str, CachedBuiltinAsset>>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn canonical_builtin_key_and_bytes(canonical: &str) -> Option<(&'static str, &'static [u8])> {
    match canonical {
        "model1" => Some(("model1", MODEL1_GLB)),
        "model2" => Some(("model2", MODEL2_GLB)),
        "model3" => Some(("model3", MODEL3_GLB)),
        "model4" => Some(("model4", MODEL4_GLB)),
        "model5" => Some(("model5", MODEL5_GLB)),
        "hand_right" => Some(("hand_right", HAND_RIGHT_GLB)),
        _ => None,
    }
}

/// Loads and process-caches one of the embedded built-in GLBs (`model1`..`model5`, `hand_right`),
/// returning shared `Arc` handles with zero per-switch vertex cloning when `asset_id` is canonical.
pub fn load_builtin_shared(asset_id: &str) -> Result<Option<CachedBuiltinAsset>, IoError> {
    let canonical = resolve_builtin_head_alias(asset_id);
    let Some((key, bytes)) = canonical_builtin_key_and_bytes(canonical) else {
        return Ok(None);
    };

    let cache = builtin_cache();
    if let Ok(guard) = cache.read() {
        if let Some((mesh_arc, rig_arc)) = guard.get(key) {
            if asset_id == key {
                return Ok(Some((Arc::clone(mesh_arc), rig_arc.as_ref().map(Arc::clone))));
            }
            let mut cloned = (**mesh_arc).clone();
            cloned.asset_id = asset_id.to_string();
            return Ok(Some((Arc::new(cloned), rig_arc.as_ref().map(Arc::clone))));
        }
    }

    let (mesh, _, hand_rig, _) = load_gltf_slice_builtin(bytes, key)?;
    let entry: CachedBuiltinAsset = (Arc::new(mesh), hand_rig.map(Arc::new));
    if let Ok(mut guard) = cache.write() {
        let stored = guard.entry(key).or_insert_with(|| (Arc::clone(&entry.0), entry.1.as_ref().map(Arc::clone)));
        if asset_id == key {
            return Ok(Some((Arc::clone(&stored.0), stored.1.as_ref().map(Arc::clone))));
        }
        let mut cloned = (*stored.0).clone();
        cloned.asset_id = asset_id.to_string();
        return Ok(Some((Arc::new(cloned), stored.1.as_ref().map(Arc::clone))));
    }

    if asset_id == key {
        Ok(Some(entry))
    } else {
        let mut cloned = (*entry.0).clone();
        cloned.asset_id = asset_id.to_string();
        Ok(Some((Arc::new(cloned), entry.1)))
    }
}

/// Loads one of the embedded built-in GLBs (`model1`..`model5`, `hand_right`), returning both mesh and optional hand rig.
pub fn load_builtin_mesh_and_hand_rig(
    asset_id: &str,
) -> Result<Option<(FormMesh, Option<HandRigSkeleton>)>, IoError> {
    let Some((mesh_arc, rig_arc)) = load_builtin_shared(asset_id)? else {
        return Ok(None);
    };
    Ok(Some((
        (*mesh_arc).clone(),
        rig_arc.map(|r| (*r).clone()),
    )))
}

/// Loads one of the embedded built-in GLBs (`model1`..`model5`, `hand_right`).
pub fn load_builtin_mesh(asset_id: &str) -> Result<Option<FormMesh>, IoError> {
    Ok(load_builtin_shared(asset_id)?.map(|(m, _)| (*m).clone()))
}
