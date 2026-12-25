//! WASM-compatible Loomis cranial & facial landmark lookup backed by `assets/manifest.json`.
//!
//! Coordinate convention (normalized local mesh space, unit sphere `r <= 0.5`, `+Y` up, `+Z` front):
//! - `cranium_center_xyz`: `[cx, cy, cz]` center of the Loomis cranial ball.
//! - `sphere_radius_ratio`: `R`, radius of the Loomis cranial ball.
//! - `brow_ratio`, `nose_ratio`, `chin_ratio`: signed vertical offsets in units of `R` relative to `cy`:
//!   `y_feature = (cy + loomis_offset_y) + ratio * (R * loomis_scale)`.
//! - `center_axis_offset`: `[dx, dz]` facial midline offset relative to `(cx, cz)`.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

const EMBEDDED_MANIFEST_JSON: &str = include_str!("../../../assets/manifest.json");

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoomisLandmarks {
    pub cranium_center_xyz: [f32; 3],
    pub sphere_radius_ratio: f32,
    pub brow_ratio: f32,
    pub nose_ratio: f32,
    pub chin_ratio: f32,
    pub center_axis_offset: [f32; 2],
    #[serde(default)]
    pub facing_yaw_deg: f32,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    asset_id: String,
    #[serde(default)]
    loomis_landmarks: Option<LoomisLandmarks>,
}

#[derive(Debug, Deserialize)]
struct ManifestDoc {
    #[serde(default)]
    builtin_models: Vec<ManifestEntry>,
}

fn manifest_landmarks_map() -> &'static HashMap<String, LoomisLandmarks> {
    static MAP: OnceLock<HashMap<String, LoomisLandmarks>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut out = HashMap::new();
        if let Ok(doc) = serde_json::from_str::<ManifestDoc>(EMBEDDED_MANIFEST_JSON) {
            for entry in doc.builtin_models {
                if let Some(lm) = entry.loomis_landmarks {
                    out.insert(entry.asset_id, lm);
                }
            }
        }
        out
    })
}

/// Resolves Loomis landmark proportions for `asset_id`.
///
/// Returns `None` for articulated hands (`hand_right`) and non-head procedural primitives
/// (`proc_box`, `proc_cylinder`, `proc_cone`, `proc_torus`, `proc_cluster`) so Loomis
/// guides are automatically suppressed on non-head geometry.
pub fn landmarks_for_asset(asset_id: &str) -> Option<LoomisLandmarks> {
    if matches!(
        asset_id,
        "hand_right"
            | "proc_box"
            | "proc_cylinder"
            | "proc_cone"
            | "proc_torus"
            | "proc_cluster"
            | "prop_pen"
            | "prop_sphere"
            | "prop_cup"
    ) {
        return None;
    }

    if asset_id == "proc_sphere" {
        return Some(LoomisLandmarks {
            cranium_center_xyz: [0.0, 0.0, 0.0],
            sphere_radius_ratio: 0.5,
            brow_ratio: 0.0,
            nose_ratio: -0.667,
            chin_ratio: -1.333,
            center_axis_offset: [0.0, 0.0],
            facing_yaw_deg: 0.0,
        });
    }

    let canonical = match asset_id {
        "asaro_head" => "model1",
        "proc_bust_proxy" => "model2",
        "proc_planar_head" => "model3",
        other => other,
    };

    if let Some(&lm) = manifest_landmarks_map().get(canonical) {
        return Some(lm);
    }

    // Custom uploaded head fallback
    Some(LoomisLandmarks {
        cranium_center_xyz: [0.0, 0.16, 0.0],
        sphere_radius_ratio: 0.28,
        brow_ratio: 0.0,
        nose_ratio: -0.66,
        chin_ratio: -1.32,
        center_axis_offset: [0.0, 0.0],
        facing_yaw_deg: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_models_and_non_heads_resolve_correctly() {
        for id in ["model1", "model2", "model3", "model4", "model5"] {
            let lm = landmarks_for_asset(id).unwrap_or_else(|| panic!("missing landmarks for {id}"));
            assert!(lm.sphere_radius_ratio > 0.1 && lm.sphere_radius_ratio <= 0.5);
            assert!(lm.cranium_center_xyz[1] > 0.0, "{id} cranium center y should be > 0");
            assert!(lm.nose_ratio < lm.brow_ratio && lm.chin_ratio < lm.nose_ratio);
        }
        assert!(landmarks_for_asset("asaro_head").is_some());
        assert!(landmarks_for_asset("proc_bust_proxy").is_some());
        assert!(landmarks_for_asset("proc_planar_head").is_some());
        assert!(landmarks_for_asset("proc_sphere").is_some());
        assert!(landmarks_for_asset("custom_user_head").is_some());

        for non_head in [
            "hand_right",
            "proc_box",
            "proc_cylinder",
            "proc_cone",
            "proc_torus",
            "proc_cluster",
            "prop_pen",
            "prop_sphere",
            "prop_cup",
        ] {
            assert!(landmarks_for_asset(non_head).is_none(), "{non_head} must return None");
        }
    }
}
