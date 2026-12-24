//! Heliodon (ProjectY) — Locked Rust Mirror of `contracts/gpu_uniforms.wgsl`.
//!
//! All uniform structs are `#[repr(C)]`, strictly 16-byte `std140`/WebGPU aligned,
//! and verified at compile time with `size_of`, `align_of`, and `offset_of!`.
//! In `crates/formcore`, enable feature `bytemuck` (`#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]`).
//! Standalone contract test: `rustc --test contracts/gpu_uniforms.rs`.

use std::mem::{align_of, offset_of, size_of};

pub const MAX_LIGHTS: usize = 4;
pub const MAX_JOINTS: usize = 64;
pub const MAX_SCENE_SLOTS: usize = 4;
pub const WEBGPU_MIN_UNIFORM_SIZE_LIMIT: usize = 16_384;

pub const SLOT_FLAG_SKINNED: u32 = 1 << 0;
pub const SLOT_FLAG_MIRROR_X: u32 = 1 << 1;
pub const SLOT_FLAG_SELECTED: u32 = 1 << 2;
pub const SLOT_FLAG_MULTI_ACTIVE: u32 = 1 << 3;

pub const LIGHT_KIND_KEY: u32 = 0;
pub const LIGHT_KIND_FILL: u32 = 1;
pub const LIGHT_KIND_RIM: u32 = 2;
pub const LIGHT_KIND_AREA: u32 = 3;
pub const LIGHT_KIND_POINT: u32 = 4;

pub const LIGHT_FLAG_ENABLED: u32 = 1 << 0;
pub const LIGHT_FLAG_MUTED: u32 = 1 << 1;
pub const LIGHT_FLAG_SOLO: u32 = 1 << 2;
pub const LIGHT_FLAG_CASTS_SHADOW: u32 = 1 << 3;

pub const MATERIAL_PRESET_MATTE_CLAY: u32 = 0;
pub const MATERIAL_PRESET_SKIN_SSS: u32 = 1;
pub const MATERIAL_PRESET_METALLIC: u32 = 2;
pub const MATERIAL_PRESET_FRESNEL: u32 = 3;
pub const MATERIAL_PRESET_CUSTOM: u32 = 4;
pub const MATERIAL_PRESET_TOON: u32 = 5;
pub const MATERIAL_PRESET_HAIR: u32 = 6;
pub const MATERIAL_PRESET_CLOTH: u32 = 7;
pub const MATERIAL_PRESET_CERAMIC: u32 = 8;
pub const MATERIAL_PRESET_MATCAP: u32 = 9;

pub const GOBO_MODE_OFF: u32 = 0;
pub const GOBO_MODE_WINDOW: u32 = 1;
pub const GOBO_MODE_BLINDS: u32 = 2;
pub const GOBO_MODE_FOLIAGE: u32 = 3;
pub const GOBO_MODE_ARCH: u32 = 4;
pub const GOBO_MODE_CUSTOM: u32 = 5;

pub const MATERIAL_FLAG_PLANAR_SHADING: u32 = 1 << 0;
pub const MATERIAL_FLAG_GROUND_PLANE: u32 = 1 << 1;

pub const TONEMAP_NEUTRAL: u32 = 0;
pub const TONEMAP_AGX: u32 = 1;

pub const VALUE_MODE_OFF: u32 = 0;
pub const VALUE_MODE_REC709: u32 = 1;
pub const VALUE_MODE_OKLAB_L: u32 = 2;
pub const VALUE_MODE_NOTAN_2T: u32 = 3;
pub const VALUE_MODE_NOTAN_3T: u32 = 4;
pub const VALUE_MODE_NOTAN_5T: u32 = 5;
pub const VALUE_MODE_SILHOUETTE: u32 = 6;

pub const POST_OVERLAY_TERMINATOR: u32 = 1 << 0;
pub const POST_OVERLAY_CALIBRATED_GRAY_FRAME: u32 = 1 << 1;
pub const POST_OVERLAY_CALIBRATED_GRAY_BG: u32 = 1 << 2;
pub const POST_OVERLAY_FLIP_H: u32 = 1 << 3;
pub const POST_OVERLAY_GIZMOS_ACTIVE: u32 = 1 << 4;
pub const POST_OVERLAY_FORM_VS_CAST_SHADOW: u32 = 1 << 5;

pub const GIZMO_STATE_SELECTED: u32 = 1 << 0;
pub const GIZMO_STATE_HOVERED: u32 = 1 << 1;
pub const GIZMO_STATE_DRAGGING: u32 = 1 << 2;
pub const GIZMO_STATE_MUTED: u32 = 1 << 3;
pub const GIZMO_STATE_SOLO: u32 = 1 << 4;
pub const GIZMO_STATE_SHOW_GAUGE: u32 = 1 << 5;

pub const REF_VIEW_OFF: u32 = 0;
pub const REF_VIEW_UNDERLAY: u32 = 1;
pub const REF_VIEW_OVERLAY: u32 = 2;
pub const REF_VIEW_DIPTYCH: u32 = 3;

pub const REF_FLAG_FILTER_TOO: u32 = 1 << 0;
pub const REF_FLAG_HAS_TEX: u32 = 1 << 1;
pub const REF_FLAG_FLIP_H: u32 = 1 << 2;

pub const GUIDE_PASS_FRONT: u32 = 0;
pub const GUIDE_PASS_BACK: u32 = 1;

pub const RIG_TIER_STATIC_TURNTABLE: u32 = 0;
pub const RIG_TIER_SKINNED_64: u32 = 1;

pub const SKIN_FLAG_MIRROR_X: u32 = 1 << 0;

/// 32-byte rigid dual quaternion for volume-preserving GPU skinning.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct DualQuat {
    pub real: [f32; 4], // unit rotation quaternion (x, y, z, w)
    pub dual: [f32; 4], // 0.5 * quat_mul([tx, ty, tz, 0.0], real)
}

pub const IDENTITY_DUAL_QUAT: DualQuat = DualQuat {
    real: [0.0, 0.0, 0.0, 1.0],
    dual: [0.0, 0.0, 0.0, 0.0],
};

impl Default for DualQuat {
    fn default() -> Self {
        IDENTITY_DUAL_QUAT
    }
}

impl DualQuat {
    /// Builds a unit rigid dual quaternion from rotation quaternion `(x, y, z, w)` and translation `[tx, ty, tz]`.
    pub fn from_rotation_translation(rotation: [f32; 4], translation: [f32; 3]) -> Self {
        if rotation.iter().any(|v| !v.is_finite()) || translation.iter().any(|v| !v.is_finite()) {
            return IDENTITY_DUAL_QUAT;
        }
        let len_sq = rotation[0] * rotation[0]
            + rotation[1] * rotation[1]
            + rotation[2] * rotation[2]
            + rotation[3] * rotation[3];
        if !len_sq.is_finite() || len_sq <= 1e-12 {
            return IDENTITY_DUAL_QUAT;
        }
        let inv_len = 1.0 / len_sq.sqrt();
        let rx = rotation[0] * inv_len;
        let ry = rotation[1] * inv_len;
        let rz = rotation[2] * inv_len;
        let rw = rotation[3] * inv_len;

        let [tx, ty, tz] = translation;
        let dx = 0.5 * (tx * rw + ty * rz - tz * ry);
        let dy = 0.5 * (-tx * rz + ty * rw + tz * rx);
        let dz = 0.5 * (tx * ry - ty * rx + tz * rw);
        let dw = 0.5 * (-tx * rx - ty * ry - tz * rz);

        let dual = [dx, dy, dz, dw];
        if dual.iter().any(|v| !v.is_finite()) {
            return IDENTITY_DUAL_QUAT;
        }
        Self {
            real: [rx, ry, rz, rw],
            dual,
        }
    }
}

pub const IDENTITY_MAT4: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Mirror of WGSL `CameraUniforms` (256 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct CameraUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub inv_view_proj: [[f32; 4]; 4],
    pub view: [[f32; 4]; 4],
    pub camera_pos_fov: [f32; 4],
    pub viewport_params: [f32; 4],
    pub clip_and_proj: [f32; 4],
    pub model_turntable: [f32; 4],
}

/// Mirror of WGSL `LightGpu` (64 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct LightGpu {
    pub position_or_dir: [f32; 4],
    pub color_intensity: [f32; 4],
    pub area_tangent_height: [f32; 4],
    pub flags_and_meta: [u32; 4],
}

/// Mirror of WGSL `LightRigUniforms` (528 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct LightRigUniforms {
    pub key_light_view_proj: [[f32; 4]; 4],
    pub lights: [LightGpu; MAX_LIGHTS],
    pub hdri_params: [f32; 4],
    pub shadow_params: [f32; 4],
    pub rig_counts: [u32; 4],
    pub canvas_key_tint: [f32; 4],
    pub canvas_shadow_tint: [f32; 4],
    pub hemi_sky_intensity: [f32; 4],
    pub hemi_ground_enabled: [f32; 4],
    pub blocker_params: [f32; 4],
    pub gobo_proj: [[f32; 4]; 4],
    pub gobo_params: [f32; 4],
}

/// Mirror of WGSL `MaterialUniforms` (96 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct MaterialUniforms {
    pub base_color_roughness: [f32; 4],
    pub surface_params: [f32; 4],
    pub sss_scatter_color: [f32; 4],
    pub material_flags: [u32; 4],
    pub params0: [f32; 4],
    pub params1: [f32; 4],
}

/// Mirror of WGSL `PostProcessUniforms` (128 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct PostProcessUniforms {
    pub backdrop_color_alpha: [f32; 4],
    pub value_notan_params: [f32; 4],
    pub terminator_color_squint: [f32; 4],
    pub modes_packed: [u32; 4],
    pub resolution_info: [f32; 4],
    pub ref_params0: [f32; 4],
    pub ref_params1: [f32; 4],
    pub ref_modes: [u32; 4],
}

/// Mirror of WGSL `SkinningUniforms` (2064 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct SkinningUniforms {
    pub joint_dual_quats: [DualQuat; MAX_JOINTS],
    pub skin_meta: [u32; 4],
}

/// Mirror of WGSL `GizmoLightGpu` (64 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct GizmoLightGpu {
    pub world_pos_radius: [f32; 4],
    pub color_alpha: [f32; 4],
    pub aim_dir_intensity: [f32; 4],
    pub kind_state: [u32; 4],
}

/// Mirror of WGSL `GizmoUniforms` (272 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct GizmoUniforms {
    pub gizmos: [GizmoLightGpu; MAX_LIGHTS],
    pub gizmo_meta: [u32; 4],
}

/// Mirror of WGSL `GuideUniforms` (32 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct GuideUniforms {
    pub guide_meta: [u32; 4],
    pub guide_params: [f32; 4],
}

/// Mirror of WGSL `SlotTransformUniforms` (144 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct SlotTransformUniforms {
    pub model_matrix: [[f32; 4]; 4],
    pub normal_matrix: [[f32; 4]; 4],
    pub slot_flags: [u32; 4],
}

impl Default for SlotTransformUniforms {
    fn default() -> Self {
        Self {
            model_matrix: IDENTITY_MAT4,
            normal_matrix: IDENTITY_MAT4,
            slot_flags: [0; 4],
        }
    }
}

impl Default for LightGpu {
    fn default() -> Self {
        Self {
            position_or_dir: [0.0; 4],
            color_intensity: [0.0; 4],
            area_tangent_height: [0.0; 4],
            flags_and_meta: [0; 4],
        }
    }
}

impl Default for GizmoLightGpu {
    fn default() -> Self {
        Self {
            world_pos_radius: [0.0; 4],
            color_alpha: [0.0; 4],
            aim_dir_intensity: [0.0; 4],
            kind_state: [0; 4],
        }
    }
}

impl Default for GizmoUniforms {
    fn default() -> Self {
        Self {
            gizmos: [GizmoLightGpu::default(); MAX_LIGHTS],
            gizmo_meta: [0; 4],
        }
    }
}

impl Default for SkinningUniforms {
    fn default() -> Self {
        Self {
            joint_dual_quats: [IDENTITY_DUAL_QUAT; MAX_JOINTS],
            skin_meta: [0, RIG_TIER_STATIC_TURNTABLE, 0, 0],
        }
    }
}

// Compile-time layout assertions matching WGSL std140 rules.
const _: () = {
    assert!(size_of::<CameraUniforms>() == 256);
    assert!(align_of::<CameraUniforms>() == 4);
    assert!(size_of::<CameraUniforms>() % 16 == 0);
    assert!(size_of::<CameraUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(CameraUniforms, view_proj) == 0);
    assert!(offset_of!(CameraUniforms, inv_view_proj) == 64);
    assert!(offset_of!(CameraUniforms, view) == 128);
    assert!(offset_of!(CameraUniforms, camera_pos_fov) == 192);
    assert!(offset_of!(CameraUniforms, viewport_params) == 208);
    assert!(offset_of!(CameraUniforms, clip_and_proj) == 224);
    assert!(offset_of!(CameraUniforms, model_turntable) == 240);

    assert!(size_of::<LightGpu>() == 64);
    assert!(size_of::<LightGpu>() % 16 == 0);
    assert!(offset_of!(LightGpu, position_or_dir) == 0);
    assert!(offset_of!(LightGpu, color_intensity) == 16);
    assert!(offset_of!(LightGpu, area_tangent_height) == 32);
    assert!(offset_of!(LightGpu, flags_and_meta) == 48);

    assert!(size_of::<LightRigUniforms>() == 528);
    assert!(size_of::<LightRigUniforms>() % 16 == 0);
    assert!(size_of::<LightRigUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(LightRigUniforms, key_light_view_proj) == 0);
    assert!(offset_of!(LightRigUniforms, lights) == 64);
    assert!(offset_of!(LightRigUniforms, hdri_params) == 320);
    assert!(offset_of!(LightRigUniforms, shadow_params) == 336);
    assert!(offset_of!(LightRigUniforms, rig_counts) == 352);
    assert!(offset_of!(LightRigUniforms, canvas_key_tint) == 368);
    assert!(offset_of!(LightRigUniforms, canvas_shadow_tint) == 384);
    assert!(offset_of!(LightRigUniforms, hemi_sky_intensity) == 400);
    assert!(offset_of!(LightRigUniforms, hemi_ground_enabled) == 416);
    assert!(offset_of!(LightRigUniforms, blocker_params) == 432);
    assert!(offset_of!(LightRigUniforms, gobo_proj) == 448);
    assert!(offset_of!(LightRigUniforms, gobo_params) == 512);

    assert!(size_of::<MaterialUniforms>() == 96);
    assert!(size_of::<MaterialUniforms>() % 16 == 0);
    assert!(size_of::<MaterialUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(MaterialUniforms, base_color_roughness) == 0);
    assert!(offset_of!(MaterialUniforms, surface_params) == 16);
    assert!(offset_of!(MaterialUniforms, sss_scatter_color) == 32);
    assert!(offset_of!(MaterialUniforms, material_flags) == 48);
    assert!(offset_of!(MaterialUniforms, params0) == 64);
    assert!(offset_of!(MaterialUniforms, params1) == 80);

    assert!(size_of::<PostProcessUniforms>() == 128);
    assert!(size_of::<PostProcessUniforms>() % 16 == 0);
    assert!(size_of::<PostProcessUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(PostProcessUniforms, backdrop_color_alpha) == 0);
    assert!(offset_of!(PostProcessUniforms, value_notan_params) == 16);
    assert!(offset_of!(PostProcessUniforms, terminator_color_squint) == 32);
    assert!(offset_of!(PostProcessUniforms, modes_packed) == 48);
    assert!(offset_of!(PostProcessUniforms, resolution_info) == 64);
    assert!(offset_of!(PostProcessUniforms, ref_params0) == 80);
    assert!(offset_of!(PostProcessUniforms, ref_params1) == 96);
    assert!(offset_of!(PostProcessUniforms, ref_modes) == 112);

    assert!(size_of::<DualQuat>() == 32);
    assert!(size_of::<DualQuat>() % 16 == 0);
    assert!(offset_of!(DualQuat, real) == 0);
    assert!(offset_of!(DualQuat, dual) == 16);

    assert!(size_of::<SkinningUniforms>() == 2064);
    assert!(size_of::<SkinningUniforms>() % 16 == 0);
    assert!(size_of::<SkinningUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(SkinningUniforms, joint_dual_quats) == 0);
    assert!(offset_of!(SkinningUniforms, skin_meta) == 2048);

    assert!(size_of::<GizmoLightGpu>() == 64);
    assert!(size_of::<GizmoLightGpu>() % 16 == 0);
    assert!(offset_of!(GizmoLightGpu, world_pos_radius) == 0);
    assert!(offset_of!(GizmoLightGpu, color_alpha) == 16);
    assert!(offset_of!(GizmoLightGpu, aim_dir_intensity) == 32);
    assert!(offset_of!(GizmoLightGpu, kind_state) == 48);

    assert!(size_of::<GizmoUniforms>() == 272);
    assert!(size_of::<GizmoUniforms>() % 16 == 0);
    assert!(size_of::<GizmoUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(GizmoUniforms, gizmos) == 0);
    assert!(offset_of!(GizmoUniforms, gizmo_meta) == 256);

    assert!(size_of::<GuideUniforms>() == 32);
    assert!(size_of::<GuideUniforms>() % 16 == 0);
    assert!(size_of::<GuideUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(GuideUniforms, guide_meta) == 0);
    assert!(offset_of!(GuideUniforms, guide_params) == 16);

    assert!(size_of::<SlotTransformUniforms>() == 144);
    assert!(size_of::<SlotTransformUniforms>() % 16 == 0);
    assert!(size_of::<SlotTransformUniforms>() <= WEBGPU_MIN_UNIFORM_SIZE_LIMIT);
    assert!(offset_of!(SlotTransformUniforms, model_matrix) == 0);
    assert!(offset_of!(SlotTransformUniforms, normal_matrix) == 64);
    assert!(offset_of!(SlotTransformUniforms, slot_flags) == 128);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uniform_abi_alignment() {
        assert_eq!(size_of::<CameraUniforms>(), 256);
        assert_eq!(size_of::<LightGpu>(), 64);
        assert_eq!(size_of::<LightRigUniforms>(), 528);
        assert_eq!(size_of::<MaterialUniforms>(), 96);
        assert_eq!(size_of::<PostProcessUniforms>(), 128);
        assert_eq!(size_of::<DualQuat>(), 32);
        assert_eq!(size_of::<SkinningUniforms>(), 2064);
        assert_eq!(size_of::<GizmoLightGpu>(), 64);
        assert_eq!(size_of::<GizmoUniforms>(), 272);
        assert_eq!(size_of::<GuideUniforms>(), 32);
        assert_eq!(size_of::<SlotTransformUniforms>(), 144);

        assert_eq!(offset_of!(LightRigUniforms, lights), 64);
        assert_eq!(offset_of!(LightRigUniforms, hdri_params), 320);
        assert_eq!(offset_of!(LightRigUniforms, hemi_sky_intensity), 400);
        assert_eq!(offset_of!(LightRigUniforms, blocker_params), 432);
        assert_eq!(offset_of!(LightRigUniforms, gobo_proj), 448);
        assert_eq!(offset_of!(LightRigUniforms, gobo_params), 512);
        assert_eq!(offset_of!(MaterialUniforms, params0), 64);
        assert_eq!(offset_of!(MaterialUniforms, params1), 80);
        assert_eq!(offset_of!(PostProcessUniforms, resolution_info), 64);
        assert_eq!(offset_of!(PostProcessUniforms, ref_params0), 80);
        assert_eq!(offset_of!(PostProcessUniforms, ref_params1), 96);
        assert_eq!(offset_of!(PostProcessUniforms, ref_modes), 112);
        assert_eq!(offset_of!(DualQuat, real), 0);
        assert_eq!(offset_of!(DualQuat, dual), 16);
        assert_eq!(offset_of!(SkinningUniforms, joint_dual_quats), 0);
        assert_eq!(offset_of!(SkinningUniforms, skin_meta), 2048);
        assert_eq!(offset_of!(GizmoUniforms, gizmo_meta), 256);
        assert_eq!(offset_of!(GuideUniforms, guide_meta), 0);
        assert_eq!(offset_of!(GuideUniforms, guide_params), 16);
        assert_eq!(offset_of!(SlotTransformUniforms, model_matrix), 0);
        assert_eq!(offset_of!(SlotTransformUniforms, normal_matrix), 64);
        assert_eq!(offset_of!(SlotTransformUniforms, slot_flags), 128);
    }

    #[test]
    fn default_skinning_has_identity_dual_quats() {
        let skin = SkinningUniforms::default();
        assert_eq!(skin.joint_dual_quats.len(), MAX_JOINTS);
        assert_eq!(skin.joint_dual_quats[0], IDENTITY_DUAL_QUAT);
        assert_eq!(skin.joint_dual_quats[MAX_JOINTS - 1], IDENTITY_DUAL_QUAT);
        assert_eq!(skin.skin_meta[1], RIG_TIER_STATIC_TURNTABLE);
    }
}
