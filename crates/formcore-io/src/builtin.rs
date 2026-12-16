//! Embedded pre-optimized human head models (`model1..model5.glb`).

use formcore::FormMesh;

use crate::import_gltf::load_gltf_slice_with_budget;
use crate::optimize::MeshOptimizationBudget;
use crate::IoError;

const MODEL1_GLB: &[u8] = include_bytes!("../../../assets/builtin/model1.glb");
const MODEL2_GLB: &[u8] = include_bytes!("../../../assets/builtin/model2.glb");
const MODEL3_GLB: &[u8] = include_bytes!("../../../assets/builtin/model3.glb");
const MODEL4_GLB: &[u8] = include_bytes!("../../../assets/builtin/model4.glb");
const MODEL5_GLB: &[u8] = include_bytes!("../../../assets/builtin/model5.glb");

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

/// Loads one of the 5 embedded pre-optimized human head GLBs (`model1`..`model5`).
pub fn load_builtin_mesh(asset_id: &str) -> Result<Option<FormMesh>, IoError> {
    let canonical = resolve_builtin_head_alias(asset_id);
    let bytes = match canonical {
        "model1" => MODEL1_GLB,
        "model2" => MODEL2_GLB,
        "model3" => MODEL3_GLB,
        "model4" => MODEL4_GLB,
        "model5" => MODEL5_GLB,
        _ => return Ok(None),
    };
    let no_decimate = MeshOptimizationBudget {
        enabled: false,
        ..Default::default()
    };
    let (mut mesh, _, _) = load_gltf_slice_with_budget(bytes, canonical, None, no_decimate)?;
    mesh.asset_id = asset_id.to_string();
    Ok(Some(mesh))
}
